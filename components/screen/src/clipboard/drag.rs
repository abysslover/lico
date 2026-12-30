//! What the person drags onto the window (M29-P14): the receiving side of the XDND protocol, on a thread and a connection of its own.
//!
//! winit answers a drag itself but takes only `file://` lists: a picture dragged out of a web page is refused by it (measured with Chrome: no list, no `image/png`, the bytes
//! of the picture as `application/octet-stream`). So the window names a PROXY (`XdndProxy`, part of the protocol): a small window of ours that gets the messages of a drag in its
//! place. The thread answers every one of them, asks for ONE form of what is dragged when the person lets go (by the transfer code of the clipboard: one deadline, the
//! incremental protocol, a limit) and gives the caller a value. It reads nothing before the person lets go, and it never acts on what it reads.
//!
//! GTK 4 (measured with 4.14) asks for the proxy at the first movement over a window and forgets it at the second: from there on it speaks to the window itself, so winit answers it
//! and the files arrive as winit's events. The caller takes those too, and `files` makes of them what this module makes of a list.
//!
//! The order of the forms: local files; a PNG; bytes that are a picture by their header; text.

use super::*;
use crate::fit::{fit, SOURCE_MAX};
use lico_host_fs::picture_head::{picture_head, starts_like_a_picture};
use lico_host_fs::safe_open::{open_chosen, read_checked};
use std::io::{Read as _, Seek as _};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use x11rb::protocol::xproto::{ClientMessageEvent, PropMode};
use x11rb::wrapper::ConnectionExt as _;

/// The version of the protocol that is spoken (5: the answer to a drop says whether it was taken).
const VERSION: u32 = 5;
/// The most forms of one drag that are looked at, and the most files of one drop.
const TYPES_MAX: usize = 256;
pub const FILES_MAX: usize = 32;

pub use crate::fit::Image;

/// What was dropped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dropped {
    /// Files of this machine in the order of the source, and what the only one of them shows.
    Files { paths: Vec<PathBuf>, shows: Shows },
    Picture(Image),
    Text(String),
}

/// What a file that was dropped alone is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shows {
    /// No picture, or one that cannot be read.
    Nothing,
    /// A picture within the limits, already read (and made smaller when it was over them).
    Picture(Image),
    /// A picture over the limits that could not be made smaller.
    TooLarge,
}

/// What the source gave, not looked at yet: that is done after the source got its answer, so it does not wait for it.
enum Given {
    Files(Vec<PathBuf>),
    Picture(Vec<u8>),
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Signal {
    /// Something that can be read is held over the window.
    Over,
    /// It went away again.
    Left,
    /// The person let go over the window.
    Let(Result<Dropped, ClipError>),
}

struct Names {
    aware: Atom,
    proxy: Atom,
    enter: Atom,
    position: Atom,
    leave: Atom,
    drop: Atom,
    status: Atom,
    finished: Atom,
    list: Atom,
    copy: Atom,
    uris: Atom,
    png: Atom,
    bytes: Atom,
    text: [Atom; 4],
}

/// The one form to ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    Files(Atom),
    Picture(Atom),
    Text(Atom),
}

/// The drag that is over the window.
struct Drag {
    source: u32,
    forms: Vec<Form>,
}

/// Listens for drags over `toplevel` until that window is gone or `tell` answers false. `takes` is the caller's word on whether the window has a place for a drop just now: the
/// source shows the person the one or the other pointer.
pub fn listen(display: Option<&str>, toplevel: u32, limits: &ReadLimits, takes: &Arc<AtomicBool>, tell: &dyn Fn(Signal) -> bool) -> Result<(), ClipError> {
    let (conn, num) = x11rb::connect(display).map_err(|e| ClipError::new("no_display", e.to_string()))?;
    let root = conn.setup().roots[num].root;
    let win = conn.generate_id().map_err(xe)?;
    let aux = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE).override_redirect(1);
    conn.create_window(0, win, root, -10, -10, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &aux).map_err(xe)?;
    let now = Instant::now();
    let mut session = Session { conn, win, selection: 0, property: 0, incr: 0, time: x11rb::CURRENT_TIME, start: now, deadline: now };
    session.selection = session.atom(b"XdndSelection")?;
    session.property = session.atom(b"LICO_DROP")?;
    session.incr = session.atom(b"INCR")?;
    let a = |name: &[u8]| session.atom(name);
    let names = Names {
        aware: a(b"XdndAware")?,
        proxy: a(b"XdndProxy")?,
        enter: a(b"XdndEnter")?,
        position: a(b"XdndPosition")?,
        leave: a(b"XdndLeave")?,
        drop: a(b"XdndDrop")?,
        status: a(b"XdndStatus")?,
        finished: a(b"XdndFinished")?,
        list: a(b"XdndTypeList")?,
        copy: a(b"XdndActionCopy")?,
        uris: a(b"text/uri-list")?,
        png: a(b"image/png")?,
        bytes: a(b"application/octet-stream")?,
        text: [a(b"UTF8_STRING")?, a(b"text/plain;charset=utf-8")?, a(b"text/plain")?, STRING],
    };
    let conn = &session.conn;
    conn.change_property32(PropMode::REPLACE, win, names.aware, AtomEnum::ATOM, &[VERSION]).map_err(xe)?;
    conn.change_property32(PropMode::REPLACE, win, names.proxy, AtomEnum::WINDOW, &[win]).map_err(xe)?; // the proxy names itself: a name left behind by a dead program does not
    let watch = x11rb::protocol::xproto::ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY);
    conn.change_window_attributes(toplevel, &watch).map_err(xe)?.check().map_err(xe)?;
    conn.change_property32(PropMode::REPLACE, toplevel, names.proxy, AtomEnum::WINDOW, &[win]).map_err(xe)?.check().map_err(xe)?;
    let mut drag: Option<Drag> = None;
    loop {
        let event = match session.conn.wait_for_event().map_err(xe)? {
            Event::DestroyNotify(e) if e.window == toplevel => return Ok(()),
            Event::ClientMessage(e) if e.format == 32 => e,
            _ => continue,
        };
        let data = event.data.as_data32();
        if event.type_ == names.enter {
            let forms = forms(&session.offered(&names, &data)?, &names);
            drag = Some(Drag { source: data[0], forms });
            continue;
        }
        let Some(held) = drag.as_ref().filter(|d| d.source == data[0]) else { continue }; // a message of a drag that did not come in
        let named = event.window; // an answer names the window the message named: GTK names the real one, Chrome the proxy, and each drops an answer that names the other
        let takes_it = !held.forms.is_empty() && takes.load(Ordering::Relaxed);
        let goes_on = if event.type_ == names.position {
            session.answer(held.source, names.status, [named, u32::from(takes_it), 0, 0, if takes_it { names.copy } else { x11rb::NONE }])?;
            held.forms.is_empty() || tell(Signal::Over)
        } else if event.type_ == names.leave {
            drag = None;
            tell(Signal::Left)
        } else if event.type_ == names.drop {
            let got = if takes_it { Some(session.drop_read(&held.forms, data[2], limits)) } else { None };
            let taken = matches!(got, Some(Ok(_)));
            session.answer(held.source, names.finished, [named, u32::from(taken), if taken { names.copy } else { x11rb::NONE }, 0, 0])?;
            drag = None;
            tell(got.map_or(Signal::Left, |given| Signal::Let(given.and_then(looked_at))))
        } else {
            true
        };
        if !goes_on {
            return Ok(());
        }
    }
}

/// The forms of a drag that can be used, the best one first.
fn forms(offered: &[Atom], names: &Names) -> Vec<Form> {
    let has = |a: &Atom| offered.contains(a);
    let mut found = Vec::new();
    found.extend(Some(names.uris).filter(has).map(Form::Files));
    found.extend([names.png, names.bytes].into_iter().filter(has).map(Form::Picture));
    found.extend(names.text.iter().copied().find(has).map(Form::Text));
    found
}

/// The local files of a `text/uri-list` (RFC 2483): lines, `#` is a remark; `file:///path` and `file://host/path` are files, anything else (a web address) is not.
pub fn local_files(list: &[u8]) -> Vec<PathBuf> {
    use lico_os::unix::ffi::OsStringExt;
    let file = |line: &[u8]| {
        let rest = line.strip_prefix(b"file://")?;
        let path = &rest[rest.iter().position(|b| *b == b'/')?..];
        Some(PathBuf::from(std::ffi::OsString::from_vec(unescape(path))))
    };
    list.split(|b| matches!(b, b'\r' | b'\n' | 0)).filter(|l| !l.starts_with(b"#")).filter_map(file).take(FILES_MAX).collect()
}

fn unescape(path: &[u8]) -> Vec<u8> {
    let hex = |b: Option<&u8>| b.and_then(|b| (*b as char).to_digit(16)).map(|d| d as u8);
    let mut out = Vec::with_capacity(path.len());
    let mut at = 0;
    while at < path.len() {
        match (path[at], hex(path.get(at + 1)), hex(path.get(at + 2))) {
            (b'%', Some(high), Some(low)) => {
                out.push(high << 4 | low);
                at += 3;
            }
            (byte, _, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    out
}

/// Files that were let go, and what the one of them shows when there is one. It reads that file: not for the thread of a window.
pub fn files(paths: Vec<PathBuf>) -> Dropped {
    let shows = if let [one] = &paths[..] { picture_file(one).unwrap_or(Shows::Nothing) } else { Shows::Nothing };
    Dropped::Files { paths, shows }
}

/// The file as a picture, or nothing: it is not one or cannot be read. The caller still has its path. A film or a disk image is told by its first bytes and not read.
fn picture_file(path: &std::path::Path) -> Option<Shows> {
    let mut opened = open_chosen(path).ok()?;
    let mut first = Vec::new();
    (&opened.file).take(12).read_to_end(&mut first).ok()?;
    if !starts_like_a_picture(&first) {
        return None;
    }
    if opened.size > SOURCE_MAX as u64 {
        return Some(Shows::TooLarge);
    }
    opened.file.rewind().ok()?;
    match fit(read_checked(opened, SOURCE_MAX as u64).ok()?) {
        Ok(image) => Some(Shows::Picture(image)),
        Err(e) => (e.reason == "too_large").then_some(Shows::TooLarge),
    }
}

fn looked_at(given: Given) -> Result<Dropped, ClipError> {
    match given {
        Given::Files(paths) => Ok(files(paths)),
        Given::Picture(bytes) => fit(bytes).map(Dropped::Picture),
        Given::Text(text) => Ok(Dropped::Text(text)),
    }
}

impl Session {
    /// The forms the source offers: three in the message itself, more in a property of the source.
    fn offered(&self, names: &Names, data: &[u32; 5]) -> Result<Vec<Atom>, ClipError> {
        if data[1] & 1 == 0 {
            return Ok(data[2..].iter().copied().filter(|a| *a != x11rb::NONE).collect());
        }
        let reply = self.conn.get_property(false, data[0], names.list, AtomEnum::ATOM, 0, TYPES_MAX as u32).map_err(xe)?.reply();
        Ok(reply.ok().and_then(|r| r.value32().map(Iterator::collect)).unwrap_or_default()) // the source went away: a drag that offers nothing
    }

    fn answer(&self, source: u32, kind: Atom, data: [u32; 5]) -> Result<(), ClipError> {
        self.conn.send_event(false, source, EventMask::NO_EVENT, ClientMessageEvent::new(32, source, kind, data)).map_err(xe)?;
        self.conn.flush().map_err(xe)
    }

    /// The first form that gives something, within one deadline for all of them.
    fn drop_read(&mut self, forms: &[Form], time: u32, limits: &ReadLimits) -> Result<Given, ClipError> {
        self.time = time;
        self.start = Instant::now();
        self.deadline = self.start + limits.deadline;
        let mut last = ClipError::new("empty", "the source gave nothing");
        for form in forms {
            match self.read_form(*form, limits) {
                Ok(Some(found)) => return Ok(found),
                Ok(None) => {}
                Err(e) if e.reason == "empty" || e.reason == "bad_image" => last = e,
                Err(e) => return Err(e),
            }
        }
        Err(last)
    }

    fn read_form(&self, form: Form, limits: &ReadLimits) -> Result<Option<Given>, ClipError> {
        let (target, max) = match form {
            Form::Files(a) | Form::Text(a) => (a, limits.text_max),
            Form::Picture(a) => (a, limits.image_max),
        };
        if !self.ask(target)? {
            return Ok(None);
        }
        let value = self.take(max)?.value;
        Ok(match form {
            Form::Files(_) => {
                let paths = local_files(&value);
                (!paths.is_empty()).then_some(Given::Files(paths))
            }
            Form::Picture(_) => {
                match picture_head(&value) {
                    Err(e) if e.reason != "too_large" => return Err(e.into()), // no picture: the next form may give something
                    _ => Some(Given::Picture(value)),
                }
            }
            Form::Text(_) => (!value.is_empty()).then(|| Given::Text(String::from_utf8_lossy(&value).into_owned())),
        })
    }
}

#[cfg(test)]
#[path = "../../../../tests/components/screen/unit/clipboard/drag_tests.rs"]
mod tests;

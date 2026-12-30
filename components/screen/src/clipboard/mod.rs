//! The clipboard reader (plan M02-P04, S04a; XF-04): what the owner of a selection (`CLIPBOARD` or `PRIMARY`) holds, as text or as a PNG.
//!
//! `read_selection` returns a VALUE and never prints and never touches the window: it opens a connection of its own to the X server with a
//! helper window of its own, asks the owner for `TARGETS` first, converts the one target the wanted kind can use (text: `UTF8_STRING`, and
//! `STRING` as `gui/clip.rs` does; image: `image/png` only) and reads the property. A property over the server's maximum request size arrives
//! by the incremental protocol (INCR): the property is deleted to get the next chunk, a chunk of size 0 ends it, the total is counted against
//! the limit as it arrives, and ONE deadline covers the whole read (connect, TARGETS and every chunk). What is over the limit is refused, and the rest of
//! that transfer is taken unread, so that the owner is not left in the middle of it. It keeps no global state, so the window
//! (S05) and the job (`job.rs`, S04a; S07 through `helper::run_job`) call it alike. The job is `lico clipboard read` and, hidden, the job
//! `clipboard_read` of the helper process.
//!
//! `read_picture` is the picture a chat is given (M29-P16): the same read of `image/png`, up to the size a dropped picture may have, and then `fit`, so a picture over
//! the limits arrives smaller where `read_selection` refuses it.
//!
//! Failures have a machine-readable reason: `empty` (no owner, no data, or the owner refuses), `timeout`, `too_large` (over the limit, or a
//! picture over `png_head::MAX_SIDE` pixels on a side: refused, never cut), `unsupported_format` (the owner lists targets but none the wanted kind can
//! use), `bad_image` (the bytes are not a PNG), `no_display`, `x_error`.

pub mod drag;
pub mod image_file;
pub mod job;
pub mod write;
pub use image_file::{pick_image_target, read_image_to_file, ImageAtoms, StreamedWriter, TempClipImage};
#[cfg(test)]
#[path = "../../../../tests/components/screen/unit/clipboard/write_tests.rs"]
mod write_tests;
#[cfg(test)]
#[path = "../../../../tests/components/screen/unit/clipboard/tests.rs"]
mod tests;
#[cfg(test)]
#[path = "../../../../tests/components/screen/unit/clipboard/tests_x.rs"]
mod tests_x;
#[cfg(any(test, feature = "testing"))]
pub mod x_support;

use crate::fit::{fit, Image};
use lico_host_fs::png_head::{png_size, PngFault};
#[cfg(unix)]
use std::os::unix::io::AsRawFd;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{Atom, AtomEnum, ConnectionExt, CreateWindowAux, EventMask, Property, WindowClass};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

/// The most bytes of a `TARGETS` answer that are read (a list of atoms; far more than any owner offers).
const TARGETS_MAX: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    Clipboard,
    Primary,
}

impl Selection {
    pub fn name(self) -> &'static str {
        match self {
            Selection::Clipboard => "clipboard",
            Selection::Primary => "primary",
        }
    }
    fn atom_name(self) -> &'static [u8] {
        match self {
            Selection::Clipboard => b"CLIPBOARD",
            Selection::Primary => b"PRIMARY",
        }
    }
}

/// What the caller wants: text, an image, or an image when the owner offers one and else text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    Text,
    Image,
    Auto,
}

/// What a read may take: the most bytes of a text and of an image, and the time for the whole read.
#[derive(Clone, Copy, Debug)]
pub struct ReadLimits {
    pub text_max: usize,
    pub image_max: usize,
    pub deadline: Duration,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Clip {
    Text(String),
    /// The bytes of a PNG whose signature and header were checked, and its size from the header.
    Png { bytes: Vec<u8>, width: u32, height: u32 },
}

/// A clip and how it arrived.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Read {
    pub clip: Clip,
    /// The chunks of an incremental transfer (0: the whole property came in one reply). Read by the tests as the evidence that INCR was taken.
    pub incr_chunks: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipError {
    pub reason: &'static str,
    pub detail: String,
}

impl ClipError {
    pub fn new(reason: &'static str, detail: impl Into<String>) -> ClipError {
        ClipError { reason, detail: detail.into() }
    }
}

/// A picture the header refuses is refused by the clipboard in the same words.
impl From<PngFault> for ClipError {
    fn from(fault: PngFault) -> ClipError {
        ClipError { reason: fault.reason, detail: fault.detail }
    }
}

/// The atoms the choice of a target needs.
#[derive(Clone, Copy, Debug)]
pub struct Atoms {
    pub utf8: Atom,
    pub png: Atom,
}

/// The target the owner is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Png,
    Text(Atom),
}

const STRING: Atom = 31; // the predefined atom STRING

/// Which target to ask for, from the list the owner offers; `unsupported_format` when it lists targets and none of them can be used.
pub fn pick(want: Want, offered: &[Atom], atoms: &Atoms) -> Result<Pick, ClipError> {
    let has = |a: Atom| offered.contains(&a);
    let text = || [atoms.utf8, STRING].into_iter().find(|a| has(*a)).map(Pick::Text);
    let found = match want {
        Want::Image => has(atoms.png).then_some(Pick::Png),
        Want::Text => text(),
        Want::Auto => has(atoms.png).then_some(Pick::Png).or_else(text),
    };
    found.ok_or_else(|| {
        let wanted = match want {
            Want::Text => "text (UTF8_STRING)",
            Want::Image => "image/png",
            Want::Auto => "image/png or text",
        };
        ClipError::new("unsupported_format", format!("the owner offers {} targets, none of them {wanted}", offered.len()))
    })
}

/// The bytes of an incremental transfer, counted against a limit as they arrive.
#[derive(Debug)]
pub struct Collector {
    limit: usize,
    bytes: Vec<u8>,
}

impl Collector {
    pub fn new(limit: usize) -> Collector {
        Collector { limit, bytes: Vec::new() }
    }
    /// Adds a chunk; over the limit (the total so far plus the chunk) is `too_large`, never a cut.
    pub fn push(&mut self, chunk: &[u8]) -> Result<(), ClipError> {
        if chunk.len() > self.limit - self.bytes.len() {
            return Err(ClipError::new("too_large", format!("more than {} bytes", self.limit)));
        }
        self.bytes.extend_from_slice(chunk);
        Ok(())
    }
    pub fn into_bytes(mut self) -> Vec<u8> {
        self.bytes.shrink_to_fit();
        self.bytes
    }
}

// ---- the server ------------------------------------------------------------------------------------------------------------

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

extern "C" {
    fn poll(fds: *mut PollFd, nfds: std::ffi::c_ulong, timeout: i32) -> i32;
}

const POLLIN: i16 = 1;

pub(super) fn xe(e: impl std::fmt::Display) -> ClipError {
    ClipError::new("x_error", e.to_string())
}

pub(super) fn timeout_error(since: Instant, deadline: Instant) -> ClipError {
    ClipError::new("timeout", format!("the owner did not finish within {} ms", deadline.saturating_duration_since(since).as_millis()))
}

/// What one transfer gave.
struct Taken {
    value: Vec<u8>,
    chunks: u32,
}

pub(super) struct Session {
    pub(super) conn: RustConnection,
    pub(super) win: u32,
    selection: Atom,
    pub(super) property: Atom,
    pub(super) incr: Atom,
    /// The time the request carries: a drop says its own, a paste has none (`CURRENT_TIME`).
    time: u32,
    start: Instant,
    deadline: Instant,
}

impl Session {
    /// The next event, or `timeout` at the deadline of the whole read.
    pub(super) fn event(&self) -> Result<Event, ClipError> {
        loop {
            if let Some(event) = self.conn.poll_for_event().map_err(xe)? {
                return Ok(event);
            }
            let now = Instant::now();
            if now >= self.deadline {
                return Err(timeout_error(self.start, self.deadline));
            }
            let wait = (self.deadline - now).as_micros().div_ceil(1000).clamp(1, i32::MAX as u128) as i32;
            #[cfg(unix)]
            let raw_fd = self.conn.stream().as_raw_fd();
            #[cfg(not(unix))]
            let raw_fd = 0;
            let mut fd = PollFd { fd: raw_fd, events: POLLIN, revents: 0 };
            unsafe { poll(&mut fd, 1, wait) }; // woken by the connection or by the deadline; the loop looks at both
        }
    }

    /// Asks the owner to convert the selection to `target` into our property; `false` when the owner refuses.
    pub(super) fn ask(&self, target: Atom) -> Result<bool, ClipError> {
        self.conn.convert_selection(self.win, self.selection, target, self.property, self.time).map_err(xe)?;
        self.conn.flush().map_err(xe)?;
        loop {
            if let Event::SelectionNotify(e) = self.event()? {
                if e.requestor == self.win && e.selection == self.selection && e.target == target {
                    return Ok(e.property != x11rb::NONE);
                }
            }
        }
    }

    /// Reads the property the owner set (and deletes it), in one reply or, when the owner announces INCR, chunk by chunk; at most `max` bytes.
    fn take(&self, max: usize) -> Result<Taken, ClipError> {
        let long_length = (max / 4 + 2) as u32; // room for one byte over the limit, so that "over" can be told from "exactly"
        let first = self.conn.get_property(true, self.win, self.property, AtomEnum::ANY, 0, long_length).map_err(xe)?.reply().map_err(xe)?;
        if first.type_ == x11rb::NONE {
            return Err(ClipError::new("empty", "the owner set no data"));
        }
        if first.type_ != self.incr {
            if first.bytes_after > 0 || first.value.len() > max {
                return Err(ClipError::new("too_large", format!("more than {max} bytes")));
            }
            return Ok(Taken { value: first.value, chunks: 0 });
        }
        // the incremental transfer: the property was deleted by the read above, which is the owner's cue to send the first chunk
        let mut got = Collector::new(max);
        let mut chunks = 0;
        loop {
            match self.event()? {
                Event::PropertyNotify(e) if e.window == self.win && e.atom == self.property && e.state == Property::NEW_VALUE => {
                    let left = (max - got.bytes.len()) as u32;
                    let reply = self.conn.get_property(true, self.win, self.property, AtomEnum::ANY, 0, left / 4 + 2).map_err(xe)?.reply().map_err(xe)?;
                    if reply.type_ == x11rb::NONE {
                        continue; // the owner changed its mind about the property; wait for the next value
                    }
                    if reply.value.is_empty() && reply.bytes_after == 0 {
                        return Ok(Taken { value: got.into_bytes(), chunks });
                    }
                    if reply.bytes_after > 0 || got.push(&reply.value).is_err() {
                        self.take_the_rest();
                        return Err(ClipError::new("too_large", format!("more than {max} bytes")));
                    }
                    chunks += 1;
                }
                _ => {}
            }
        }
    }

    /// A transfer in chunks that is over the limit is taken to its end and thrown away, chunk by chunk and unread, within the deadline of the read. An owner that
    /// is left in the middle of its transfer may answer nobody any more (measured with xclip: every later paste ran into its deadline).
    pub(super) fn take_the_rest(&self) {
        loop {
            // the cue of the next chunk; a property that is not there is deleted without an event
            if self.conn.delete_property(self.win, self.property).is_err() || self.conn.flush().is_err() {
                return;
            }
            loop {
                match self.event() {
                    Ok(Event::PropertyNotify(e)) if e.window == self.win && e.atom == self.property && e.state == Property::NEW_VALUE => break,
                    Ok(_) => {}
                    Err(_) => return, // the deadline, or the server
                }
            }
            // length 0: the size of the chunk is told and none of it is copied
            let Some(chunk) = self.conn.get_property(false, self.win, self.property, AtomEnum::ANY, 0, 0).ok().and_then(|cookie| cookie.reply().ok()) else { return };
            if chunk.type_ != x11rb::NONE && chunk.bytes_after == 0 {
                let _ = self.conn.delete_property(self.win, self.property).map(|_| self.conn.flush()); // the empty chunk: the end
                return;
            }
        }
    }

    pub(super) fn targets(&self) -> Result<Option<Vec<Atom>>, ClipError> {
        let targets = self.atom(b"TARGETS")?;
        if !self.ask(targets)? {
            return Ok(None);
        }
        let taken = match self.take(TARGETS_MAX) {
            Ok(t) => t,
            Err(e) if e.reason == "empty" => return Ok(None),
            Err(e) => return Err(e),
        };
        Ok(Some(taken.value.chunks_exact(4).map(|c| u32::from_ne_bytes([c[0], c[1], c[2], c[3]])).collect()))
    }

    pub(super) fn atom(&self, name: &[u8]) -> Result<Atom, ClipError> {
        Ok(self.conn.intern_atom(false, name).map_err(xe)?.reply().map_err(xe)?.atom)
    }

    /// Converts to `pick` and reads it, within `max` bytes.
    fn fetch(&self, pick: Pick, atoms: &Atoms, limits: &ReadLimits) -> Result<Option<Read>, ClipError> {
        let (target, max) = match pick {
            Pick::Png => (atoms.png, limits.image_max),
            Pick::Text(a) => (a, limits.text_max),
        };
        if !self.ask(target)? {
            return Ok(None); // the owner refuses this form
        }
        let taken = self.take(max)?;
        let clip = match pick {
            Pick::Png => {
                let (width, height) = png_size(&taken.value)?;
                Clip::Png { bytes: taken.value, width, height }
            }
            Pick::Text(_) if taken.value.is_empty() => return Err(ClipError::new("empty", "the clipboard holds an empty text")),
            Pick::Text(_) => Clip::Text(String::from_utf8_lossy(&taken.value).into_owned()),
        };
        Ok(Some(Read { clip, incr_chunks: taken.chunks }))
    }
}

/// A connection of its own with a helper window, the atoms of a read, and the word that `selection` has an owner. The deadline of the whole read begins here.
pub(super) fn open(display: Option<&str>, selection: Selection, limits: &ReadLimits) -> Result<(Session, Atoms), ClipError> {
    let start = Instant::now();
    let deadline = start + limits.deadline;
    let (conn, num) = x11rb::connect(display).map_err(|e| ClipError::new("no_display", e.to_string()))?;
    let root = conn.setup().roots[num].root;
    let win = conn.generate_id().map_err(xe)?;
    // the property changes of our own window are the cue of every chunk of an incremental transfer
    let aux = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
    conn.create_window(0, win, root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &aux).map_err(xe)?;
    let mut session = Session { conn, win, selection: 0, property: 0, incr: 0, time: x11rb::CURRENT_TIME, start, deadline };
    session.selection = session.atom(selection.atom_name())?;
    session.property = session.atom(b"LICO_CLIP")?;
    session.incr = session.atom(b"INCR")?;
    let atoms = Atoms { utf8: session.atom(b"UTF8_STRING")?, png: session.atom(b"image/png")? };
    let owner = session.conn.get_selection_owner(session.selection).map_err(xe)?.reply().map_err(xe)?.owner;
    if owner == x11rb::NONE {
        return Err(ClipError::new("empty", format!("nobody owns the {} selection", selection.name())));
    }
    Ok((session, atoms))
}

/// Reads what the owner of `selection` holds, as `want` says. `display` is the display name (`None`: `$DISPLAY`).
pub fn read_selection(display: Option<&str>, selection: Selection, want: Want, limits: &ReadLimits) -> Result<Read, ClipError> {
    #[cfg(windows)]
    {
        let _ = display;
        return read_selection_windows(selection, want, limits);
    }
    #[cfg(not(windows))]
    {
        let (session, atoms) = open(display, selection, limits)?;
        match session.targets()? {
            Some(offered) if !offered.is_empty() => {
                let pick = pick(want, &offered, &atoms)?;
                session.fetch(pick, &atoms, limits)?.ok_or_else(|| ClipError::new("empty", "the owner refused the target it offers"))
            }
            Some(_) => Err(ClipError::new("empty", "the owner offers no targets")),
            None => {
                // an owner that does not answer TARGETS: ask for the wanted forms in turn (an image first when any will do)
                let tries: &[Pick] = match want {
                    Want::Text => &[Pick::Text(atoms.utf8), Pick::Text(STRING)],
                    Want::Image => &[Pick::Png],
                    Want::Auto => &[Pick::Png, Pick::Text(atoms.utf8), Pick::Text(STRING)],
                };
                for pick in tries {
                    if let Some(read) = session.fetch(*pick, &atoms, limits)? {
                        return Ok(read);
                    }
                }
                Err(ClipError::new("empty", "the owner does not list its targets and refuses every form asked for"))
            }
        }
    }
}

/// The picture of the CLIPBOARD for a chat (M29-P16): the PNG its owner holds, read up to `limits.image_max` and made to fit as a dropped one is (`fit`). One over
/// 3 MiB or 8000 pixels on a side comes back smaller, so the pixels of the whole picture are held meanwhile: never the work of a window's own thread.
pub fn read_picture(display: Option<&str>, limits: &ReadLimits) -> Result<Image, ClipError> {
    #[cfg(windows)]
    {
        let _ = display;
        return fit(win_image_png(limits.image_max)?);
    }
    #[cfg(not(windows))]
    {
        let (session, atoms) = open(display, Selection::Clipboard, limits)?;
        match session.targets()? {
            Some(offered) if offered.is_empty() => return Err(ClipError::new("empty", "the owner offers no targets")),
            Some(offered) => drop(pick(Want::Image, &offered, &atoms)?),
            None => {} // an owner that does not list its targets is asked all the same
        }
        if !session.ask(atoms.png)? {
            return Err(ClipError::new("empty", "the owner refused the picture"));
        }
        fit(session.take(limits.image_max)?.value)
    }
}

#[cfg(windows)]
pub(super) fn win_clip_err(code: &'static str) -> ClipError {
    let reason = if code == "unsupported" { "unsupported_format" } else { code };
    ClipError::new(reason, format!("Windows clipboard: {reason}"))
}

#[cfg(windows)]
fn win_image_png(limit: usize) -> Result<Vec<u8>, ClipError> {
    match lico_os::clipboard::read_image(limit).map_err(win_clip_err)? {
        lico_os::clipboard::WinImage::Png(bytes) => Ok(bytes),
        lico_os::clipboard::WinImage::Rgba { width, height, pixels } => {
            let mut png = lico_png::PngEncoder::new(Vec::new(), width, height).map_err(|e| ClipError::new("bad_image", e.to_string()))?;
            let mut row = vec![0u8; width as usize * 3];
            for line in pixels.chunks_exact(width as usize * 4) {
                for (dst, px) in row.chunks_exact_mut(3).zip(line.chunks_exact(4)) {
                    let a = u32::from(px[3]);
                    for i in 0..3 {
                        dst[i] = ((u32::from(px[i]) * a + 255 * (255 - a) + 127) / 255) as u8;
                    }
                }
                png.push_row(&row).map_err(|e| ClipError::new("bad_image", e.to_string()))?;
            }
            let bytes = png.finish().map_err(|e| ClipError::new("bad_image", e.to_string()))?;
            if bytes.len() > limit {
                return Err(ClipError::new("too_large", "encoded clipboard image exceeds limit"));
            }
            Ok(bytes)
        }
    }
}

#[cfg(windows)]
fn read_selection_windows(selection: Selection, want: Want, limits: &ReadLimits) -> Result<Read, ClipError> {
    if selection == Selection::Primary {
        return Err(ClipError::new("empty", "Windows has no PRIMARY selection"));
    }
    let read_img = || -> Result<Read, ClipError> {
        let bytes = win_image_png(limits.image_max)?;
        let (width, height) = png_size(&bytes)?;
        Ok(Read { clip: Clip::Png { bytes, width, height }, incr_chunks: 0 })
    };
    let read_txt = || -> Result<Read, ClipError> {
        let text = lico_os::clipboard::read_text(limits.text_max).map_err(win_clip_err)?;
        Ok(Read { clip: Clip::Text(text), incr_chunks: 0 })
    };
    match want {
        Want::Text => read_txt(),
        Want::Image => read_img(),
        Want::Auto => match read_img() {
            Ok(r) => Ok(r),
            Err(e) if e.reason == "empty" || e.reason == "unsupported_format" => read_txt(),
            Err(e) => Err(e),
        },
    }
}

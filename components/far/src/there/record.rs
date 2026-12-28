//! A conversation record that is held: `<state>/lico/kept/KIND/NAME.jsonl`, a regular file of this user with one name, closed to everybody else, in a folder that is. The
//! lock on it is the system's: it is gone when this program ends, however it ends. It serves requests until its input closes, or until nothing was said for a while: a
//! connection that was cut without a word must not keep the lock.

use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use lico_os::unix::fs::{DirBuilderExt, FileExt, MetadataExt, OpenOptionsExt};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use lico_util::flags::{O_NOFOLLOW, O_NONBLOCK};
use lico_util::sha256::Sha256;

use super::paths::{closed, kept_folder};
use super::write_failed;

/// The most bytes of the note beside a record.
const NOTE_MAX: usize = 2048;
/// The most bytes of one request line.
const LINE_MAX: usize = 64;
const PIECE: usize = 1 << 20;

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

extern "C" {
    fn flock(fd: i32, operation: i32) -> i32;
    fn poll(fds: *mut PollFd, count: std::ffi::c_ulong, millis: i32) -> i32;
}

const LOCK_EX: i32 = 2;
const LOCK_NB: i32 = 4;
const ELOOP: i32 = 40;
const POLLIN: i16 = 1;

fn say(text: &str) {
    super::say(&format!("LICO_REC {text}"));
}

fn leave(code: &str) -> ! {
    say(&format!("err {code}"));
    std::process::exit(0)
}

fn failed(e: std::io::Error) -> ! {
    leave(if e.kind() == ErrorKind::NotFound { "record_not_found" } else { write_failed(&e) })
}

enum How {
    /// Read as it is, without a lock.
    Look,
    /// Locked, waiting at most these seconds for whoever holds it.
    Hold { create: bool, wait: u64 },
}

/// Takes the lock, or leaves with `record_held` when another keeps it for the whole wait. The wait is the system's own: it ends the moment the holder lets go.
fn lock(file: &File, wait: u64) {
    let done = Arc::new(AtomicBool::new(false));
    if wait > 0 {
        let late = done.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(wait));
            if !late.swap(true, Ordering::SeqCst) {
                leave("record_held");
            }
        });
    }
    let how = if wait > 0 { LOCK_EX } else { LOCK_EX | LOCK_NB };
    while unsafe { flock(file.as_raw_fd(), how) } != 0 {
        let e = std::io::Error::last_os_error();
        match e.kind() {
            ErrorKind::Interrupted => {}
            ErrorKind::WouldBlock | ErrorKind::PermissionDenied => leave("record_held"),
            _ => leave(write_failed(&e)),
        }
    }
    if done.swap(true, Ordering::SeqCst) {
        std::thread::sleep(Duration::from_secs(5)); // the wait was over first: its answer is the one that is given
    }
}

struct Place {
    folder: PathBuf,
    record: PathBuf,
}

impl Place {
    fn there(&self) -> bool {
        std::fs::symlink_metadata(&self.record).is_ok()
    }

    fn beside(&self, end: &str) -> PathBuf {
        self.record.with_extension(end)
    }

    /// The record opened, every check made: a refusal ends the program.
    fn open(&self, how: How) -> std::io::Result<(File, u64)> {
        let seen = std::fs::symlink_metadata(&self.folder)?;
        if !seen.is_dir() || !closed(&seen) {
            leave("record_refused");
        }
        let mut options = OpenOptions::new();
        options.read(true).mode(0o600).custom_flags(O_NOFOLLOW | O_NONBLOCK);
        if let How::Hold { create, .. } = how {
            options.append(true).create(create);
        }
        let file = options.open(&self.record).map_err(|e| if e.raw_os_error() == Some(ELOOP) { leave("record_refused") } else { e })?;
        let seen = file.metadata()?;
        if !seen.is_file() || !closed(&seen) || seen.nlink() != 1 {
            leave("record_refused");
        }
        let How::Hold { wait, .. } = how else { return Ok((file, seen.len())) };
        lock(&file, wait);
        let seen = file.metadata()?;
        if seen.nlink() != 1 {
            leave("record_held"); // its holder removed it before it let go
        }
        Ok((file, seen.len()))
    }
}

fn gone(path: PathBuf) -> std::io::Result<()> {
    std::fs::remove_file(path).or_else(|e| if e.kind() == ErrorKind::NotFound { Ok(()) } else { Err(e) })
}

fn remove(place: &Place, wait: u64) -> std::io::Result<()> {
    let held = if place.there() { Some(place.open(How::Hold { create: false, wait })?) } else { None };
    if held.is_some() {
        std::fs::remove_file(&place.record)?;
    }
    gone(place.beside("about"))?;
    gone(place.beside("about.new"))
}

/// The requests as they come on standard input.
struct Asked {
    from: std::mem::ManuallyDrop<File>,
    kept: Vec<u8>,
    quiet: i32,
}

impl Asked {
    /// Reads on; the program ends when the other side has gone, or said nothing for `quiet`.
    fn more(&mut self) {
        let mut one = PollFd { fd: self.from.as_raw_fd(), events: POLLIN, revents: 0 };
        loop {
            match unsafe { poll(&mut one, 1, self.quiet) } {
                n if n > 0 => break,
                0 => std::process::exit(0),
                _ if std::io::Error::last_os_error().kind() == ErrorKind::Interrupted => {}
                _ => std::process::exit(0),
            }
        }
        let mut part = [0u8; 1 << 16];
        match self.from.read(&mut part) {
            Ok(n) if n > 0 => self.kept.extend_from_slice(&part[..n]),
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            _ => std::process::exit(0),
        }
    }

    fn line(&mut self) -> String {
        loop {
            if let Some(end) = self.kept.iter().position(|b| *b == b'\n') {
                let line = String::from_utf8_lossy(&self.kept[..end]).into_owned();
                self.kept.drain(..=end);
                return line;
            }
            if self.kept.len() > LINE_MAX {
                std::process::exit(0);
            }
            self.more();
        }
    }

    fn body(&mut self, bytes: usize) -> Vec<u8> {
        while self.kept.len() < bytes {
            self.more();
        }
        let rest = self.kept.split_off(bytes);
        std::mem::replace(&mut self.kept, rest)
    }
}

/// The first `size` bytes of the record, a piece at a time.
fn pieces(file: &File, size: u64, mut each: impl FnMut(&[u8])) -> std::io::Result<u64> {
    let mut piece = vec![0u8; PIECE.min(size as usize)];
    let mut at = 0;
    while at < size {
        let want = piece.len().min((size - at) as usize);
        match file.read_at(&mut piece[..want], at) {
            Ok(0) => break,
            Ok(n) => {
                each(&piece[..n]);
                at += n as u64;
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(at)
}

fn add(file: &mut File, size: u64, data: &[u8]) -> std::io::Result<()> {
    file.write_all(data).and_then(|()| file.sync_all()).inspect_err(|_| {
        if file.set_len(size).is_err() {
            std::process::exit(0); // half a line stands there and cannot be taken back: the record is let go
        }
    })
}

/// The note, written whole under another name and then put in the place of the old one.
fn note(place: &Place, data: &[u8]) -> std::io::Result<()> {
    let new = place.beside("about.new");
    gone(new.clone())?;
    let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).custom_flags(O_NOFOLLOW).open(&new)?;
    file.write_all(data)?;
    file.sync_all()?;
    std::fs::rename(new, place.beside("about"))
}

/// Holds the record (or only looks at it) and serves what is asked until the other side leaves.
fn serve(place: &Place, what: &str, top: u64, quiet: u64) -> ! {
    let made = !place.there();
    let how = match what {
        "look" => How::Look,
        _ => How::Hold { create: what == "hold", wait: 0 },
    };
    if what == "hold" {
        if let Err(e) = DirBuilder::new().recursive(true).mode(0o700).create(&place.folder) {
            failed(e);
        }
    }
    let (mut file, size) = place.open(how).unwrap_or_else(|e| failed(e));
    if size > top {
        leave("record_full");
    }
    let mut bytes = Vec::with_capacity(size as usize);
    let mut size = pieces(&file, size, |piece| bytes.extend_from_slice(piece)).unwrap_or_else(|e| failed(e));
    say(&format!("ok {} {size}", u8::from(made)));
    let mut out = std::io::stdout().lock();
    if out.write_all(&bytes).and_then(|()| out.flush()).is_err() {
        std::process::exit(0);
    }
    drop((out, bytes));
    let from = std::mem::ManuallyDrop::new(unsafe { File::from_raw_fd(0) });
    let mut asked = Asked { from, kept: Vec::new(), quiet: i32::try_from(quiet.saturating_mul(1000)).unwrap_or(i32::MAX) };
    loop {
        let line = asked.line();
        let words: Vec<&str> = line.split_ascii_whitespace().collect();
        let number = words.get(1).filter(|w| w.bytes().all(|b| b.is_ascii_digit())).and_then(|w| w.parse::<u64>().ok());
        let done = match (words.as_slice(), number) {
            (["w"], _) => continue,
            (["a", _], Some(n)) if n <= top => {
                let data = asked.body(n as usize);
                if size + n > top {
                    say("err record_full");
                    continue;
                }
                add(&mut file, size, &data).map(|()| size += n)
            }
            (["c", _], Some(n)) if n <= size => file.set_len(n).and_then(|()| file.sync_all()).map(|()| size = n),
            (["n", _], Some(n)) if n <= NOTE_MAX as u64 => {
                let data = asked.body(n as usize);
                note(place, &data)
            }
            (["h"], _) => {
                let mut sum = Sha256::new();
                match pieces(&file, size, |piece| sum.update(piece)) {
                    Ok(_) => {
                        say(&format!("ok {}", sum.finish_hex()));
                        continue;
                    }
                    Err(e) => Err(e),
                }
            }
            _ => std::process::exit(0),
        };
        match done {
            Ok(()) => say("ok"),
            Err(e) => say(&format!("err {}", write_failed(&e))),
        }
    }
}

/// `hold`, `open` and `look` take the most bytes of a record and the seconds of silence after which it is let go; `remove` and `held` the seconds to wait for a holder.
pub fn run(what: &str, kind: &str, name: &str, numbers: &[usize]) -> Option<()> {
    let folder = kept_folder(kind);
    let place = Place { record: folder.join(format!("{name}.jsonl")), folder };
    match (what, numbers) {
        ("hold" | "open" | "look", [top, quiet]) => serve(&place, what, *top as u64, *quiet as u64),
        ("remove", [wait]) => match remove(&place, *wait as u64) {
            Ok(()) => say("ok"),
            Err(e) => say(&format!("err {}", write_failed(&e))),
        },
        ("held", [wait]) => {
            if !place.there() {
                leave("record_not_found");
            }
            match place.open(How::Hold { create: false, wait: *wait as u64 }) {
                Ok(_) => say("ok"),
                Err(e) => say(&format!("err {}", write_failed(&e))),
            }
        }
        _ => return None,
    }
    Some(())
}

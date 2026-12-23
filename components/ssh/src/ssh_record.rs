//! A conversation record kept in the home of another computer (M30-P01): the work was done there, so its record lives there, and this computer writes it over SSH.
//!
//! One connection is held for as long as the record is in use. Its far end is the script `FAR`, which Lico sends each time: it makes the folder
//! `<state>/lico/kept/<kind>` (open to its owner only) under the home there, opens `<name>.jsonl` (never through a link, a regular file of that user, closed to
//! everybody else), takes an exclusive lock on it and answers with the bytes it holds. Then it serves requests until its input closes: add bytes at the end (written
//! and synced before the answer), cut the file to a length, say the SHA-256 of the file. The lock is the system's: it is gone when the script ends, however it ends.
//!
//! A connection that was cut without a word (a computer that slept or lost its network) must not hold the lock for hours, so this side says a short word every
//! `Timing::word_secs` while it holds the record, and the far end leaves after `Timing::quiet_secs` without any. Whatever is said to the far end is written by a
//! thread of its own, so a connection that takes nothing more stops no caller: the answer does not come in time, and the connection is ended.
//!
//! Beside a record lies a small note (`<name>.about`, M30-P02) that the holder writes whole: what a list of the records there tells of each (`ssh_kept`). The
//! removal of a record takes its note with it.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use lico_core::core::Shared;

use crate::ssh::ssh_base_command;
use crate::ssh_remote::{made, run_made, sanitize_ssh_env, shell_quote};

extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

/// How long the far end may take, and how the held connection is kept known to be alive.
#[derive(Clone, Copy, Debug)]
pub struct Timing {
    /// The connection and the first answer (the bytes of the record).
    pub start_secs: u64,
    /// One request (add, cut, hash).
    pub answer_secs: u64,
    /// This side says a word this often while nothing else is asked.
    pub word_secs: u64,
    /// The far end leaves, and frees the lock, after this long without a word.
    pub quiet_secs: u64,
}

pub const TIMING: Timing = Timing { start_secs: 15, answer_secs: 10, word_secs: 20, quiet_secs: 75 };
/// The most bytes of the note beside a record (the far end has the same number).
pub const NOTE_MAX: usize = 2048;
/// What is read past before the far end's first line (a login script there may print something).
const NOISE_MAX: usize = 64 * 1024;

const FAR: &str = r#"
import errno, fcntl, hashlib, os, select, signal, stat, sys
what, kind, name = sys.argv[1], sys.argv[2], sys.argv[3]
out = sys.stdout.buffer
def say(text):
    out.write(b'LICO_REC ' + text.encode() + b'\n')
    out.flush()
def leave(code):
    say('err ' + code)
    sys.exit(0)
def code_of(e):
    return 'remote_full' if e.errno in (errno.ENOSPC, errno.EDQUOT) else 'remote_failed'
base = os.environ.get('XDG_STATE_HOME') or os.path.join(os.path.expanduser('~'), '.local', 'state')
folder = os.path.join(base, 'lico', 'kept', kind)
path = os.path.join(folder, name + '.jsonl')
def late(*_):
    leave('record_held')
def opened(flags, wait=0, hold=True):
    seen = os.lstat(folder)
    if not stat.S_ISDIR(seen.st_mode) or seen.st_uid != os.geteuid() or seen.st_mode & 0o077:
        leave('record_refused')
    try:
        fd = os.open(path, flags | (os.O_RDWR | os.O_APPEND if hold else os.O_RDONLY) | os.O_NOFOLLOW | os.O_CLOEXEC, 0o600)
    except OSError as e:
        if e.errno == errno.ELOOP:
            leave('record_refused')
        raise
    seen = os.fstat(fd)
    if not stat.S_ISREG(seen.st_mode) or seen.st_uid != os.geteuid() or seen.st_mode & 0o077 or seen.st_nlink != 1:
        leave('record_refused')
    if not hold:
        return fd, seen.st_size
    try:
        if wait:
            signal.signal(signal.SIGALRM, late)
            signal.alarm(wait)
            fcntl.flock(fd, fcntl.LOCK_EX)
            signal.alarm(0)
        else:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError as e:
        if e.errno in (errno.EWOULDBLOCK, errno.EACCES):
            leave('record_held')
        raise
    seen = os.fstat(fd)
    if seen.st_nlink != 1:
        leave('record_held')
    return fd, seen.st_size
if what == 'remove':
    try:
        if os.path.lexists(path):
            fd, _ = opened(0, int(sys.argv[4]))
            os.unlink(path)
        for beside in ('.about', '.about.new'):
            try:
                os.unlink(path[:-6] + beside)
            except FileNotFoundError:
                pass
        say('ok')
    except OSError as e:
        leave(code_of(e))
    sys.exit(0)
if what == 'held':
    try:
        if not os.path.lexists(path):
            leave('record_not_found')
        opened(0, int(sys.argv[4]))
        say('ok')
    except OSError as e:
        leave(code_of(e))
    sys.exit(0)
top, quiet = int(sys.argv[4]), int(sys.argv[5])
try:
    made = not os.path.lexists(path)
    if what in ('open', 'look'):
        if made:
            leave('record_not_found')
        fd, size = opened(0, hold=what == 'open')
    else:
        os.makedirs(folder, mode=0o700, exist_ok=True)
        fd, size = opened(os.O_CREAT)
    if size > top:
        leave('record_full')
    held = b''
    while len(held) < size:
        part = os.pread(fd, min(size - len(held), 1 << 20), len(held))
        if not part:
            break
        held += part
    size = len(held)
except FileNotFoundError:
    leave('record_not_found')
except OSError as e:
    leave(code_of(e))
say('ok %d %d' % (made, size))
out.write(held)
out.flush()
del held
buf = b''
note_top = 2048
def more():
    global buf
    if not select.select([0], [], [], quiet)[0]:
        sys.exit(0)
    part = os.read(0, 1 << 16)
    if not part:
        sys.exit(0)
    buf += part
def line():
    global buf
    while b'\n' not in buf:
        if len(buf) > 64:
            sys.exit(0)
        more()
    got, _, buf = buf.partition(b'\n')
    return got.decode('ascii', 'replace').split()
def body(n):
    global buf
    while len(buf) < n:
        more()
    got, buf = buf[:n], buf[n:]
    return got
while True:
    ask = line()
    try:
        if ask == ['w']:
            continue
        if len(ask) == 2 and ask[0] == 'a' and ask[1].isdigit() and int(ask[1]) <= top:
            data = body(int(ask[1]))
            if size + len(data) > top:
                say('err record_full')
                continue
            try:
                done = 0
                while done < len(data):
                    done += os.write(fd, data[done:])
                os.fsync(fd)
            except OSError as e:
                try:
                    os.ftruncate(fd, size)
                except OSError:
                    sys.exit(0)
                say('err ' + code_of(e))
                continue
            size += len(data)
            say('ok')
        elif len(ask) == 2 and ask[0] == 'c' and ask[1].isdigit() and int(ask[1]) <= size:
            os.ftruncate(fd, int(ask[1]))
            os.fsync(fd)
            size = int(ask[1])
            say('ok')
        elif len(ask) == 2 and ask[0] == 'n' and ask[1].isdigit() and int(ask[1]) <= note_top:
            data = body(int(ask[1]))
            side = path[:-6] + '.about'
            try:
                os.unlink(side + '.new')
            except FileNotFoundError:
                pass
            nfd = os.open(side + '.new', os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW | os.O_CLOEXEC, 0o600)
            try:
                done = 0
                while done < len(data):
                    done += os.write(nfd, data[done:])
                os.fsync(nfd)
            finally:
                os.close(nfd)
            os.rename(side + '.new', side)
            say('ok')
        elif ask == ['h']:
            sum, at = hashlib.sha256(), 0
            while at < size:
                part = os.pread(fd, min(size - at, 1 << 20), at)
                if not part:
                    break
                sum.update(part)
                at += len(part)
            say('ok ' + sum.hexdigest())
        else:
            sys.exit(0)
    except OSError as e:
        say('err ' + code_of(e))
"#;

/// A name the far end takes: a kind of record (`local`) or the number of a session, never a path.
pub fn valid_record_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-') && !name.starts_with('-')
}

fn shell_line(args: &str) -> String {
    format!("umask 077; command -v python3 >/dev/null 2>&1 || {{ echo 'LICO_REC err remote_python_missing'; exit 0; }}; exec python3 -I -c {} {args}", shell_quote(FAR))
}

/// The words the far end may refuse with; anything else it says is `remote_failed`.
fn refusal(code: &str) -> &'static str {
    match code.trim() {
        "remote_python_missing" => "remote_python_missing",
        "record_refused" => "record_refused",
        "record_held" => "record_held",
        "record_full" => "record_full",
        "record_not_found" => "record_not_found",
        "remote_full" => "remote_full",
        _ => "remote_failed",
    }
}

enum Said {
    Start { created: bool, bytes: Vec<u8> },
    Ok(String),
    Err(&'static str),
}

/// Reads what the far end says, for as long as it says anything; the channel closes when it ends.
fn listen(pipe: std::process::ChildStdout, top: u64, said: Sender<Said>) {
    let mut from = BufReader::new(pipe);
    let mut noise = 0usize;
    let mut started = false;
    loop {
        let mut line = Vec::new();
        match (&mut from).take(NOISE_MAX as u64).read_until(b'\n', &mut line) {
            Ok(n) if n > 0 && line.ends_with(b"\n") => {}
            _ => return,
        }
        let text = String::from_utf8_lossy(&line);
        let Some(rest) = text.trim_end().strip_prefix("LICO_REC ") else {
            noise += line.len();
            if started || noise > NOISE_MAX {
                return;
            }
            continue;
        };
        let words: Vec<&str> = rest.split(' ').collect();
        let next = match (started, words.as_slice()) {
            (_, ["err", code]) => Said::Err(refusal(code)),
            (false, ["ok", made, size]) => {
                let (Ok(made), Ok(size)) = (made.parse::<u8>(), size.parse::<u64>()) else { return };
                if size > top {
                    return;
                }
                let mut bytes = vec![0u8; size as usize];
                if from.read_exact(&mut bytes).is_err() {
                    return;
                }
                started = true;
                Said::Start { created: made == 1, bytes }
            }
            (true, ["ok"]) => Said::Ok(String::new()),
            (true, ["ok", word]) => Said::Ok(word.to_string()),
            _ => return,
        };
        if said.send(next).is_err() {
            return;
        }
    }
}

/// Writes what is asked to the far end, and the word when nothing was asked for a while; it ends when the record is let go or the far end takes no more.
fn speak(mut pipe: ChildStdin, asked: Receiver<Vec<u8>>, word: Duration) {
    loop {
        let bytes = match asked.recv_timeout(word) {
            Ok(bytes) => bytes,
            Err(RecvTimeoutError::Timeout) => b"w\n".to_vec(),
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if pipe.write_all(&bytes).and_then(|()| pipe.flush()).is_err() {
            return;
        }
    }
}

/// A record of the other computer, held: nobody else can write it until this is dropped.
pub struct Held {
    child: Child,
    /// To the thread that writes to the far end (`speak`); none once the connection is ended, which closes the far end's input.
    to: Option<Sender<Vec<u8>>>,
    said: Receiver<Said>,
    timing: Timing,
}

/// What `hold` found there.
pub struct Found {
    pub held: Held,
    /// Every byte of the record as it is.
    pub bytes: Vec<u8>,
    /// The record was not there and is new.
    pub created: bool,
}

/// Opens (or makes) the record `<state>/lico/kept/<kind>/<name>.jsonl` in the home of `host` and holds it; `top` is the most bytes it may hold.
pub fn hold(shared: &Shared, host: &str, kind: &str, name: &str, top: u64) -> Result<Found, &'static str> {
    hold_within(shared, host, kind, name, top, TIMING)
}

/// Holds the record only when it is there: one that is not is `record_not_found`, and nothing is made (M30-P02: a conversation opened by its name).
pub fn hold_existing(shared: &Shared, host: &str, kind: &str, name: &str, top: u64) -> Result<Found, &'static str> {
    held_as("open", shared, host, kind, name, top, TIMING)
}

/// Reads the record as it is and holds nothing (M30-P06): no lock is taken, so whoever holds it writes on, nobody is kept from holding it, and nothing is made or
/// changed there. What is read while its holder writes may end in half a line. One that is not there is `record_not_found`.
pub fn look(shared: &Shared, host: &str, kind: &str, name: &str, top: u64) -> Result<Vec<u8>, &'static str> {
    held_as("look", shared, host, kind, name, top, TIMING).map(|found| found.bytes)
}

pub fn hold_within(shared: &Shared, host: &str, kind: &str, name: &str, top: u64, timing: Timing) -> Result<Found, &'static str> {
    held_as("hold", shared, host, kind, name, top, timing)
}

fn held_as(verb: &str, shared: &Shared, host: &str, kind: &str, name: &str, top: u64, timing: Timing) -> Result<Found, &'static str> {
    if !valid_record_name(kind) || !valid_record_name(name) {
        return Err("bad_request");
    }
    let mut cmd: Command = ssh_base_command(shared, host, timing.start_secs.clamp(1, 5))?;
    sanitize_ssh_env(&mut cmd);
    cmd.arg(format!("sh -c {}", shell_quote(&shell_line(&format!("{verb} {kind} {name} {top} {}", timing.quiet_secs)))))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);
    let mut child = cmd.spawn().map_err(|_| "ssh_unreachable")?;
    let (pipe_in, pipe_out) = (child.stdin.take(), child.stdout.take());
    let (said_tx, said) = std::sync::mpsc::channel();
    let (to, asked) = std::sync::mpsc::channel();
    let mut held = Held { child, to: Some(to), said, timing };
    let (Some(pipe_in), Some(pipe_out)) = (pipe_in, pipe_out) else { return Err("ssh_unreachable") };
    let word = Duration::from_secs(timing.word_secs.max(1));
    std::thread::Builder::new().name("ssh-record-listen".into()).spawn(move || listen(pipe_out, top, said_tx)).map_err(|_| "busy")?;
    std::thread::Builder::new().name("ssh-record-speak".into()).spawn(move || speak(pipe_in, asked, word)).map_err(|_| "busy")?;
    let (created, bytes) = match held.said.recv_timeout(Duration::from_secs(timing.start_secs)) {
        Ok(Said::Start { created, bytes }) => (created, bytes),
        Ok(Said::Err(code)) => return Err(code),
        Ok(Said::Ok(_)) => return Err("remote_failed"),
        Err(RecvTimeoutError::Timeout) => return Err("ssh_unreachable"),
        // it ended without a word: `ssh` itself says 255 when it could not connect
        Err(RecvTimeoutError::Disconnected) => return Err(if held.ended_as_unreachable() { "ssh_unreachable" } else { "remote_failed" }),
    };
    Ok(Found { held, bytes, created })
}

impl Held {
    fn ended_as_unreachable(&mut self) -> bool {
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => return status.code() == Some(255),
                Ok(None) if std::time::Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
                _ => return true,
            }
        }
    }

    /// One request and its answer. An answer that does not come ends the connection: what was asked may or may not have been done there, and the record is no longer held.
    fn ask(&mut self, request: Vec<u8>) -> Result<String, &'static str> {
        let sent = self.to.as_ref().is_some_and(|to| to.send(request).is_ok());
        let answer = if sent { self.said.recv_timeout(Duration::from_secs(self.timing.answer_secs)).ok() } else { None };
        match answer {
            Some(Said::Ok(word)) => Ok(word),
            Some(Said::Err(code)) => Err(code),
            Some(Said::Start { .. }) | None => {
                self.end();
                Err("ssh_unreachable")
            }
        }
    }

    /// Adds the bytes at the end of the record; they are on the disk there when this answers `Ok`.
    pub fn add(&mut self, bytes: &[u8]) -> Result<(), &'static str> {
        let mut request = format!("a {}\n", bytes.len()).into_bytes();
        request.extend_from_slice(bytes);
        self.ask(request).map(|_| ())
    }

    /// Cuts the record to `len` bytes.
    pub fn cut(&mut self, len: u64) -> Result<(), &'static str> {
        self.ask(format!("c {len}\n").into_bytes()).map(|_| ())
    }

    /// Writes the note beside the record (`<name>.about`, owner-only, at most `NOTE_MAX` bytes), whole: what `ssh_kept::list` tells of a record that nobody holds.
    pub fn note(&mut self, bytes: &[u8]) -> Result<(), &'static str> {
        if bytes.len() > NOTE_MAX {
            return Err("too_large");
        }
        let mut request = format!("n {}\n", bytes.len()).into_bytes();
        request.extend_from_slice(bytes);
        self.ask(request).map(|_| ())
    }

    /// The SHA-256 of the record as it is on the disk there, in lower-case hex.
    pub fn sha256(&mut self) -> Result<String, &'static str> {
        let word = self.ask(b"h\n".to_vec())?;
        if word.len() == 64 && word.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            Ok(word)
        } else {
            Err("remote_failed")
        }
    }

    /// Closes the connection; the far end sees its input close and leaves, and the lock is free.
    fn end(&mut self) {
        self.to.take();
        let deadline = std::time::Instant::now() + Duration::from_millis(500);
        while matches!(self.child.try_wait(), Ok(None)) && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        if matches!(self.child.try_wait(), Ok(None)) {
            unsafe {
                kill(-(self.child.id() as i32), 9);
            }
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.end();
    }
}

/// A removal that is made ready with the host's settings and run later: it may wait for the far end, so it is run where nobody waits for its answer.
pub struct Removal {
    cmd: Command,
    wait_secs: u64,
}

/// Makes the removal of the record there ready. A record that is not there is removed. One that another holds is waited for, for `wait_secs` at the most (the wait
/// is the far system's own: the removal goes on the moment the holder lets go), and is `record_held` after that; with `0` it is refused at once.
pub fn removal(shared: &Shared, host: &str, kind: &str, name: &str, wait_secs: u64) -> Result<Removal, &'static str> {
    if !valid_record_name(kind) || !valid_record_name(name) {
        return Err("bad_request");
    }
    let wait_secs = wait_secs.min(600);
    let cmd = made(shared, host, &shell_line(&format!("remove {kind} {name} {wait_secs}")), false, TIMING.answer_secs + wait_secs)?;
    Ok(Removal { cmd, wait_secs })
}

impl Removal {
    pub fn run(self) -> Result<(), &'static str> {
        done(self.cmd, TIMING.answer_secs + self.wait_secs)
    }
}

/// A command that the far end answers with one word, run within `secs`: `ok`, or what it refused with.
fn done(cmd: Command, secs: u64) -> Result<(), &'static str> {
    let (_, said) = run_made(cmd, None, 4096, secs).map_err(|code| if code == "remote_timeout" { "ssh_unreachable" } else { code })?;
    for line in said.lines() {
        match line.strip_prefix("LICO_REC ").map(|rest| rest.split(' ').collect::<Vec<_>>()).as_deref() {
            Some(["ok"]) => return Ok(()),
            Some(["err", code]) => return Err(refusal(code)),
            _ => {}
        }
    }
    Err("remote_failed")
}

/// Whether another holds the record there now (0.0.9, M30-P10): `Ok(true)` when a session of some computer has it open. A holder is waited for, for `wait_secs` at the
/// most and by the far system's own wait (a session of this computer that has just ended lets go within that time); with `0` it is said at once. Nothing is made,
/// written or removed there, and the record is let go of before the answer comes. A record that is not there is `record_not_found`; the whole has `secs`.
pub fn held(shared: &Shared, host: &str, kind: &str, name: &str, wait_secs: u64, secs: u64) -> Result<bool, &'static str> {
    if !valid_record_name(kind) || !valid_record_name(name) {
        return Err("bad_request");
    }
    let wait_secs = wait_secs.min(secs);
    match done(made(shared, host, &shell_line(&format!("held {kind} {name} {wait_secs}")), false, secs)?, secs) {
        Ok(()) => Ok(false),
        Err("record_held") => Ok(true),
        Err(code) => Err(code),
    }
}

/// `removal` and its run, at once.
pub fn remove(shared: &Shared, host: &str, kind: &str, name: &str, wait_secs: u64) -> Result<(), &'static str> {
    removal(shared, host, kind, name, wait_secs)?.run()
}

#[cfg(test)]
#[path = "ssh_record_tests.rs"]
pub(crate) mod tests;

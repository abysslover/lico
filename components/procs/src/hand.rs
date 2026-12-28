//! How the programs of a host go on while the host becomes another build of its own program (M31-P12). The host replaces itself in place (`execve`): the pid stays, the children stay its
//! children, and what it leaves open stays open. Three things have to be right for that, and they are here.
//!
//! The parent-death signal follows the THREAD that made a child, and an `execve` ends every thread but its own (measured on Linux 6.8: a child made by another thread was killed, one made by the
//! calling thread went on). So the thread that spawns is the one that replaces the program, and because it is the main thread afterwards, it is the main thread from the start (`run_as_spawner`).
//!
//! A line of a program must not be cut in two by the change. A thread that reads a program stops only between two lines, and one that writes to it only after the last line it was given
//! (`pipes`, `Gate`, `LAST`). They stop for good, with what they hold still open: the change ends them.
//!
//! The descriptors that go over are named by their number, and lose their close-on-exec only for the change itself (`renew`, `adopt`). What is said beside them is in memory and in no file
//! (`carry`, `carried`): it holds the keys of the tool connection.

use std::fs::File;
use std::io::{self, Read, Seek, Write};
use lico_os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd, RawFd};
use lico_os::unix::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

const POLLIN: i16 = 1;
const F_GETFD: i32 = 1;
const F_SETFD: i32 = 2;
const CLOEXEC: i32 = 1;
const MFD_CLOEXEC: u32 = 1;

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

extern "C" {
    fn poll(fds: *mut PollFd, count: u64, timeout_ms: i32) -> i32;
    fn fcntl(fd: i32, cmd: i32, arg: i32) -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn memfd_create(name: *const std::ffi::c_char, flags: u32) -> i32;
}

/// The calling thread stops here for good: the process is about to become another one, or to end.
pub fn rest() -> ! {
    loop {
        std::thread::park();
    }
}

// ---------------------------------------------------------------- the gates

/// Something that is open and is shut once. A thread that waits for a descriptor waits for the gate with it.
pub struct Gate {
    shut: AtomicBool,
    inside: AtomicUsize,
    pipe: OnceLock<Option<(File, File)>>,
}

/// The doors of the host: no new connection is taken once this is shut. What waits at a listener stays there and is taken by the next build.
pub static DOORS: Gate = Gate::new();
/// The pipes of the programs: a reader stops at the end of the line it is in.
pub static PIPES: Gate = Gate::new();

impl Default for Gate {
    fn default() -> Self {
        Gate::new()
    }
}

impl Gate {
    pub const fn new() -> Gate {
        Gate { shut: AtomicBool::new(false), inside: AtomicUsize::new(0), pipe: OnceLock::new() }
    }

    fn pipe(&self) -> Option<&(File, File)> {
        self.pipe.get_or_init(|| pipe().ok()).as_ref()
    }

    pub fn is_shut(&self) -> bool {
        self.shut.load(Ordering::SeqCst)
    }

    /// Shuts the gate; every wait at it ends. False when the system gave no pipe for it: nobody can be told, and nothing was shut.
    pub fn shut(&self) -> bool {
        let Some((_, mut write)) = self.pipe().map(|(r, w)| (r, w)) else { return false };
        self.shut.store(true, Ordering::SeqCst);
        write.write_all(b".").is_ok() // never read: the pipe stays readable for every waiter
    }

    /// Waits until `fd` has something to read or was closed at its other end (true), or the gate is shut (false: also when both are so).
    pub fn wait(&self, fd: RawFd) -> bool {
        loop {
            if self.is_shut() {
                return false;
            }
            let Some((gate, _)) = self.pipe() else { return true }; // no gate can be shut either: the caller blocks in its own read
            let mut both = [PollFd { fd, events: POLLIN, revents: 0 }, PollFd { fd: gate.as_raw_fd(), events: POLLIN, revents: 0 }];
            // SAFETY: two valid entries for the whole call.
            let n = unsafe { poll(both.as_mut_ptr(), 2, -1) };
            if n > 0 && both[1].revents == 0 {
                return true;
            }
            if n < 0 && io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                return true;
            }
        }
    }
}

/// One piece of work that began while its gate was open; it is over when this is let go.
pub struct Pass(&'static Gate);

impl Drop for Pass {
    fn drop(&mut self) {
        self.0.inside.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Gate {
    /// Begins a piece of work, or says that the gate is shut (none). Whoever shut it counts every piece that was let in: one that is not counted yet when it looks sees the gate shut.
    pub fn enter(&'static self) -> Option<Pass> {
        self.inside.fetch_add(1, Ordering::SeqCst);
        let pass = Pass(self);
        (!self.is_shut()).then_some(pass)
    }

    /// `wait` and then `enter`: the work that `fd` brings.
    pub fn next(&'static self, fd: RawFd) -> Option<Pass> {
        self.wait(fd).then(|| self.enter()).flatten()
    }

    /// How many pieces of work are not over.
    pub fn inside(&self) -> usize {
        self.inside.load(Ordering::SeqCst)
    }
}

fn pipe() -> io::Result<(File, File)> {
    if cfg!(windows) {
        return Err(io::ErrorKind::Unsupported.into()); // no gate: a host is not replaced in place here, and every reader waits in its own read
    }
    let (read, write) = io::pipe()?;
    Ok((File::from(OwnedFd::from(read)), File::from(OwnedFd::from(write))))
}

fn readable_within(fd: RawFd, wait: Duration) -> bool {
    let mut one = PollFd { fd, events: POLLIN, revents: 0 };
    // SAFETY: one valid entry for the whole call.
    unsafe { poll(&mut one, 1, wait.as_millis().min(60_000) as i32) > 0 }
}

// ---------------------------------------------------------------- the pipes of one program

/// The line that ends what a writer is given: it is not written; the writer has come to rest when it reads it.
pub const LAST: &str = "\0";
/// How long the rest of a line may take once the gate is shut.
pub const LINE_WAIT: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, PartialEq, Debug)]
enum At {
    Work,
    Rest,
    Gone,
}

/// Where one thread is: at work, at rest (what it held is whole and open), or gone.
struct Place(Mutex<At>, Condvar);

impl Place {
    fn new() -> Arc<Place> {
        Arc::new(Place(Mutex::new(At::Work), Condvar::new()))
    }
    fn set(&self, at: At) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = at;
        self.1.notify_all();
    }
    fn rests_by(&self, until: Instant) -> bool {
        let mut at = self.0.lock().unwrap_or_else(|e| e.into_inner());
        while *at == At::Work {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            at = self.1.wait_timeout(at, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        *at == At::Rest
    }
}

/// The two pipes of a program as the host remembers them beside the threads that use them.
#[derive(Clone)]
pub struct Pipes {
    /// The numbers of the descriptors (the program's input, its output). They are this program's as long as the thread that owns each is at work or at rest.
    pub input: RawFd,
    pub output: RawFd,
    writer: Arc<Place>,
    reader: Arc<Place>,
}

impl Pipes {
    /// Whether the reader has come to rest between two lines (`PIPES` is shut); false when it has not by then, or when the program ended.
    pub fn read_out(&self, until: Instant) -> bool {
        self.reader.rests_by(until)
    }
    /// Whether the writer has written all it was given and come to rest (it was given `LAST`).
    pub fn written_out(&self, until: Instant) -> bool {
        self.writer.rests_by(until)
    }
}

/// The program's output, for the thread that reads it.
pub struct Output {
    file: File,
    between: bool,
    place: Arc<Place>,
}

/// The program's input, for the thread that writes to it.
pub struct Input {
    file: File,
    place: Arc<Place>,
}

/// The two ends for the threads of a program that was just started, or that came over from the build before.
pub fn pipes(input: impl Into<OwnedFd>, output: impl Into<OwnedFd>) -> (Pipes, Input, Output) {
    let (input, output) = (File::from(input.into()), File::from(output.into()));
    let (writer, reader) = (Place::new(), Place::new());
    let pipes = Pipes { input: input.as_raw_fd(), output: output.as_raw_fd(), writer: writer.clone(), reader: reader.clone() };
    (pipes, Input { file: input, place: writer }, Output { file: output, between: true, place: reader })
}

impl Input {
    /// Writes one line with its end. `LAST` is not written: the thread rests here from then on.
    pub fn line(&mut self, line: &str) -> io::Result<()> {
        if line == LAST {
            self.place.set(At::Rest);
            rest();
        }
        self.file.write_all(line.as_bytes())?;
        self.file.write_all(b"\n")
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        self.place.set(At::Gone);
    }
}

impl Read for Output {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let fd = self.file.as_raw_fd();
        let n = if PIPES.wait(fd) {
            self.file.read(buf)?
        } else if self.between {
            self.place.set(At::Rest);
            rest();
        } else if readable_within(fd, LINE_WAIT) {
            self.file.read(&mut buf[..1])? // to the end of the line and not a byte further
        } else {
            0 // the rest of the line does not come: the program is ended by its reader and brought back
        };
        if n > 0 {
            self.between = buf[n - 1] == b'\n';
        }
        Ok(n)
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        self.place.set(At::Gone);
    }
}

// ---------------------------------------------------------------- the children

/// Waits for the end of a child of this process by its number, whichever build started it: its exit code, 128 and the signal that ended it, or none when it is no child of this process.
pub fn reap(pid: u32) -> Option<i32> {
    let mut status = 0;
    loop {
        // SAFETY: a plain system call that writes one number.
        let got = unsafe { waitpid(pid as i32, &mut status, 0) };
        if got == pid as i32 {
            let signal = status & 0x7f;
            return Some(if signal == 0 { (status >> 8) & 0xff } else { 128 + signal });
        }
        if io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
            return None;
        }
    }
}

/// The children of this process now, as `/proc` says them.
pub fn children() -> Vec<u32> {
    let mut all = Vec::new();
    for task in std::fs::read_dir("/proc/self/task").into_iter().flatten().flatten() {
        let said = std::fs::read_to_string(task.path().join("children")).unwrap_or_default();
        all.extend(said.split_whitespace().filter_map(|pid| pid.parse::<u32>().ok()));
    }
    all
}

// ---------------------------------------------------------------- the change

fn close_on_exec(fd: RawFd, on: bool) -> bool {
    // SAFETY: plain system calls on a number; one that is not open is an error and changes nothing.
    unsafe {
        let flags = fcntl(fd, F_GETFD, 0);
        flags >= 0 && fcntl(fd, F_SETFD, if on { flags | CLOEXEC } else { flags & !CLOEXEC }) >= 0
    }
}

/// Becomes `command`, with the descriptors `keep` open in it. Returns only when it could not.
pub(crate) fn become_another(mut command: Command, keep: &[RawFd]) -> io::Error {
    for fd in keep {
        close_on_exec(*fd, false);
    }
    let error = command.exec();
    for fd in keep {
        close_on_exec(*fd, true);
    }
    error
}

/// The descriptor `fd` that the build before left open, closed on the next `exec` again; none when it is not open.
pub fn adopt(fd: RawFd) -> Option<OwnedFd> {
    // SAFETY: the number is open (just asked) and was left to this process by the build before it, which says each number once.
    (fd > 2 && close_on_exec(fd, true)).then(|| unsafe { OwnedFd::from_raw_fd(fd) })
}

/// `bytes` in memory behind a descriptor, for the next build to read; no file holds them.
pub fn carry(bytes: &[u8]) -> io::Result<RawFd> {
    // SAFETY: the name is a string with an end; the descriptor that comes back is owned by nobody else.
    let fd = unsafe { memfd_create(c"lico-hand-over".as_ptr(), MFD_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut file = unsafe { File::from_raw_fd(fd) };
    file.write_all(bytes)?;
    Ok(file.into_raw_fd())
}

/// What `carry` was given, and the memory is let go.
pub fn carried(fd: RawFd) -> io::Result<Vec<u8>> {
    let mut file = File::from(adopt(fd).ok_or(io::ErrorKind::NotFound)?);
    file.rewind()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

//! A cage for a program whose source was changed on purpose. The measure of `solid.rs` builds and runs a component with one small fault in it, and a fault in a check is
//! exactly what lets a test do what the check was there to stop: remove a folder that is not its own, or send a signal to every process of the person (`kill(-1)`).
//! So nothing built from a changed source runs outside this cage:
//!
//!   - it writes only under the folders named with `--write`, and to a few devices (Landlock; reading is not limited);
//!   - a signal, or a limit set on another process, reaches only the processes that were started inside the cage (seccomp asks this program, which answers by the line
//!     of parents of the target); a signal to all (`-1`) is refused; asking whether a process is there (signal 0) is allowed;
//!   - after `--limit` seconds, or when the one who started the cage is gone, everything started inside is ended; when the program ends, what it left behind is ended too.
//!
//! The cage does not make a process or network space of its own: this needs rights a person does not have on every machine. What it does not keep in: a connection to
//! a socket of the machine. The caller gives the program an environment that names no such socket (`solid_run::Caged`).
//!
//!   xtask cage [--write DIR]... [--limit SECONDS] -- PROGRAM [ARG...]
//!
//! Ends as the program ended (128 + N for signal N); 124 when the limit ended it; 97, with a line that begins `cage:`, when the cage itself could not be made or kept,
//! in which case nothing the program printed says anything. Linux on x86_64, a kernel with Landlock (5.13) and seccomp notifications (5.5).

use std::io::{self, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixDatagram;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

pub const NO_END: i32 = 124;
pub const BROKEN: i32 = 97;

// The calls that are asked about, by their numbers on x86_64.
pub const KILL: i64 = 62;
pub const RT_SIGQUEUEINFO: i64 = 129;
pub const TKILL: i64 = 200;
pub const TGKILL: i64 = 234;
pub const RT_TGSIGQUEUEINFO: i64 = 297;
pub const PRLIMIT64: i64 = 302;
pub const PIDFD_SEND_SIGNAL: i64 = 424;
const ASKED: [i64; 7] = [KILL, RT_SIGQUEUEINFO, TKILL, TGKILL, RT_TGSIGQUEUEINFO, PRLIMIT64, PIDFD_SEND_SIGNAL];

const DEVICES: [&str; 7] = ["/dev/null", "/dev/zero", "/dev/full", "/dev/tty", "/dev/ptmx", "/dev/random", "/dev/urandom"];
/// The far ends of the terminals a test opens.
const DEVICE_FOLDER: &str = "/dev/pts";
const READ: u64 = (1 << 0) | (1 << 2) | (1 << 3);
const FILE_RIGHTS: u64 = (1 << 0) | (1 << 1) | (1 << 2) | (1 << 14);

const X86_64: u32 = 0xC000_003E;
const X32: u32 = 0x4000_0000;
const NOTIFY: u32 = 0x7FC0_0000;
const ALLOW: u32 = 0x7FFF_0000;
const END_IT: u32 = 0x8000_0000;
const RECEIVE: u64 = 0xC050_2100;
const ANSWER: u64 = 0xC018_2101;
const GO_ON: u32 = 1;

const SYS_SECCOMP: i64 = 317;
const SYS_LANDLOCK_CREATE_RULESET: i64 = 444;
const SYS_LANDLOCK_ADD_RULE: i64 = 445;
const SYS_LANDLOCK_RESTRICT_SELF: i64 = 446;
const PR_SET_PDEATHSIG: i32 = 1;
const PR_SET_CHILD_SUBREAPER: i32 = 36;
const PR_SET_NO_NEW_PRIVS: i32 = 38;
const SIGKILL: i32 = 9;
const WNOHANG: i32 = 1;
const EPERM: i32 = 1;
const ENOENT: i32 = 2;
const EINTR: i32 = 4;
const O_PATH: i32 = 0o10_000_000;
const SOL_SOCKET: i32 = 1;
const SCM_RIGHTS: i32 = 1;
const MSG_CMSG_CLOEXEC: i32 = 0x4000_0000;

extern "C" {
    fn syscall(number: i64, ...) -> i64;
    fn prctl(option: i32, a2: u64, a3: u64, a4: u64, a5: u64) -> i32;
    fn setsid() -> i32;
    fn kill(pid: i32, signal: i32) -> i32;
    fn getppid() -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn poll(fds: *mut PollFd, count: u64, timeout: i32) -> i32;
    fn ioctl(fd: i32, request: u64, ...) -> i32;
    fn sendmsg(fd: i32, message: *const Message, flags: i32) -> isize;
    fn recvmsg(fd: i32, message: *mut Message, flags: i32) -> isize;
}

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

#[repr(C, packed)]
struct PathBeneath {
    rights: u64,
    parent: i32,
}

#[repr(C)]
struct Step {
    code: u16,
    yes: u8,
    no: u8,
    k: u32,
}

#[repr(C)]
struct Program {
    len: u16,
    steps: *const Step,
}

#[repr(C)]
struct Piece {
    base: *mut u8,
    len: usize,
}

#[repr(C)]
struct Message {
    name: *mut u8,
    name_len: u32,
    pieces: *mut Piece,
    count: usize,
    control: *mut Passed,
    control_len: usize,
    flags: i32,
}

/// One descriptor, as it is passed over a socket.
#[repr(C)]
struct Passed {
    len: usize,
    level: i32,
    kind: i32,
    fd: i32,
    fill: i32,
}

#[repr(C)]
#[derive(Default)]
struct Question {
    ident: u64,
    caller: u32,
    flags: u32,
    number: i32,
    machine: u32,
    at: u64,
    args: [u64; 6],
}

#[repr(C)]
struct Answer {
    ident: u64,
    value: i64,
    error: i32,
    flags: u32,
}

fn checked(what: &str, got: i64) -> Result<i64, String> {
    if got < 0 { Err(format!("{what}: {}", io::Error::last_os_error())) } else { Ok(got) }
}

fn set(what: &str, option: i32, value: u64) -> Result<(), String> {
    checked(what, unsafe { prctl(option, value, 0, 0, 0) } as i64).map(|_| ())
}

/// The rules of `only write under these folders and to the devices; everything can be read and run`, not yet in force.
fn rules_to_write_under(folders: &[PathBuf]) -> Result<OwnedFd, String> {
    let version = checked("Landlock", unsafe { syscall(SYS_LANDLOCK_CREATE_RULESET, std::ptr::null::<u64>(), 0usize, 1u32) })?;
    let every: u64 = (1 << match version { 1 => 13, 2 => 14, 3 | 4 => 15, _ => 16 }) - 1;
    let rules = checked("Landlock", unsafe { syscall(SYS_LANDLOCK_CREATE_RULESET, &every as *const u64, 8usize, 0u32) })?;
    let rules = unsafe { OwnedFd::from_raw_fd(rules as i32) };
    let allow = |path: &Path, rights: u64| -> Result<(), String> {
        let held = std::fs::OpenOptions::new().read(true).custom_flags(O_PATH).open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let rule = PathBeneath { rights: rights & every, parent: held.as_raw_fd() };
        checked(&format!("Landlock rule for {}", path.display()), unsafe { syscall(SYS_LANDLOCK_ADD_RULE, rules.as_raw_fd(), 1i32, &rule as *const PathBeneath, 0u32) }).map(|_| ())
    };
    allow(Path::new("/"), READ)?;
    for folder in folders {
        allow(folder, every)?;
    }
    if Path::new(DEVICE_FOLDER).is_dir() {
        allow(Path::new(DEVICE_FOLDER), every)?;
    }
    for device in DEVICES.iter().map(Path::new).filter(|d| d.exists()) {
        allow(device, FILE_RIGHTS)?;
    }
    Ok(rules)
}

/// From now on this process and what it starts ask before each call of `ASKED`. The descriptor the questions come on.
fn ask_before_a_signal() -> Result<OwnedFd, String> {
    let step = |code, k, yes, no| Step { code, yes, no, k };
    // a call of another machine kind ends the process, and so do the x32 numbers
    let mut steps = vec![step(0x20, 4, 0, 0), step(0x15, X86_64, 1, 0), step(0x06, END_IT, 0, 0), step(0x20, 0, 0, 0), step(0x35, X32, 0, 1), step(0x06, END_IT, 0, 0)];
    for (i, number) in ASKED.iter().enumerate() {
        steps.push(step(0x15, *number as u32, (ASKED.len() - i) as u8, 0));
    }
    steps.extend([step(0x06, ALLOW, 0, 0), step(0x06, NOTIFY, 0, 0)]);
    let program = Program { len: steps.len() as u16, steps: steps.as_ptr() };
    let got = checked("seccomp", unsafe { syscall(SYS_SECCOMP, 1u32, 8u32, &program as *const Program) })?;
    Ok(unsafe { OwnedFd::from_raw_fd(got as i32) })
}

fn pass(over: &UnixDatagram, fd: RawFd) -> Result<(), String> {
    let (mut word, mut passed) = ([b'l'], Passed { len: 20, level: SOL_SOCKET, kind: SCM_RIGHTS, fd, fill: 0 });
    let mut piece = Piece { base: word.as_mut_ptr(), len: 1 };
    let message = Message { name: std::ptr::null_mut(), name_len: 0, pieces: &mut piece, count: 1, control: &mut passed, control_len: std::mem::size_of::<Passed>(), flags: 0 };
    checked("the listener", unsafe { sendmsg(over.as_raw_fd(), &message, 0) } as i64).map(|_| ())
}

fn taken(from: &UnixDatagram) -> Result<OwnedFd, String> {
    let (mut word, mut passed) = ([0u8], Passed { len: 0, level: 0, kind: 0, fd: -1, fill: 0 });
    let mut piece = Piece { base: word.as_mut_ptr(), len: 1 };
    let mut message = Message { name: std::ptr::null_mut(), name_len: 0, pieces: &mut piece, count: 1, control: &mut passed, control_len: std::mem::size_of::<Passed>(), flags: 0 };
    checked("the listener", unsafe { recvmsg(from.as_raw_fd(), &mut message, MSG_CMSG_CLOEXEC) } as i64)?;
    if passed.kind != SCM_RIGHTS || passed.fd < 0 {
        return Err("the program was not started".to_string());
    }
    Ok(unsafe { OwnedFd::from_raw_fd(passed.fd) })
}

/// (parent, group) of a process or a thread; none when it is not there.
fn stat(pid: i32) -> Option<(i32, i32)> {
    let text = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
    let text = String::from_utf8_lossy(&text);
    let mut fields = text.rsplit_once(')')?.1.split_whitespace().skip(1);
    Some((fields.next()?.parse().ok()?, fields.next()?.parse().ok()?))
}

/// Was this process started inside the cage: is the keeper above it in the line of its parents (what loses its parent is given to the keeper).
pub fn inside(mut pid: i32, keeper: i32) -> bool {
    for _ in 0..128 {
        match stat(pid) {
            Some((parent, _)) if parent == keeper => return true,
            Some((parent, _)) if parent > 0 => pid = parent,
            _ => return false,
        }
    }
    false
}

fn everyone() -> Vec<i32> {
    std::fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.parse().ok()).collect()
}

pub fn all_inside(keeper: i32) -> Vec<i32> {
    everyone().into_iter().filter(|pid| inside(*pid, keeper)).collect()
}

fn named_by(caller: i32, descriptor: i32) -> Option<i32> {
    let text = std::fs::read_to_string(format!("/proc/{caller}/fdinfo/{descriptor}")).ok()?;
    text.lines().find_map(|l| l.strip_prefix("Pid:"))?.trim().parse().ok()
}

/// May the call go on. `args` are the six arguments as the kernel gives them.
pub fn allowed(number: i64, caller: i32, args: &[u64; 6], keeper: i32) -> bool {
    let target = args[0] as u32 as i32;
    let signal = match number {
        KILL | TKILL | RT_SIGQUEUEINFO | PIDFD_SEND_SIGNAL => Some(args[1] as u32),
        TGKILL | RT_TGSIGQUEUEINFO => Some(args[2] as u32),
        _ => None,
    };
    if signal == Some(0) {
        return true; // no signal is sent: the question is whether the process is there
    }
    if number == PIDFD_SEND_SIGNAL {
        return named_by(caller, target).is_some_and(|pid| inside(pid, keeper));
    }
    if number == KILL && target < -1 {
        // a group: every process of it must be of the cage
        let members: Vec<i32> = everyone().into_iter().filter(|pid| stat(*pid).is_some_and(|(_, group)| Some(group) == target.checked_neg())).collect();
        return !members.is_empty() && members.iter().all(|pid| inside(*pid, keeper));
    }
    if target == 0 {
        return matches!(number, KILL | PRLIMIT64); // the caller's own group, or the caller itself
    }
    target > 0 && inside(target, keeper)
}

fn answer(listener: RawFd, keeper: i32) -> Result<(), String> {
    let mut asked = Question::default();
    if unsafe { ioctl(listener, RECEIVE, &mut asked as *mut Question) } < 0 {
        let e = io::Error::last_os_error();
        // the asker was ended meanwhile
        return if matches!(e.raw_os_error(), Some(ENOENT | EINTR)) { Ok(()) } else { Err(format!("a question: {e}")) };
    }
    let yes = allowed(asked.number as i64, asked.caller as i32, &asked.args, keeper);
    let said = Answer { ident: asked.ident, value: 0, error: if yes { 0 } else { -EPERM }, flags: if yes { GO_ON } else { 0 } };
    if unsafe { ioctl(listener, ANSWER, &said as *const Answer) } < 0 {
        let e = io::Error::last_os_error();
        if e.raw_os_error() != Some(ENOENT) {
            return Err(format!("an answer: {e}"));
        }
    }
    Ok(())
}

/// Answers the questions until the program ends or the limit does. How the cage ends.
fn keep(listener: RawFd, child: i32, limit: Option<f64>) -> Result<i32, String> {
    let (keeper, starter) = (std::process::id() as i32, unsafe { getppid() });
    let until = limit.map(|seconds| Instant::now() + Duration::from_secs_f64(seconds));
    loop {
        if until.is_some_and(|end| Instant::now() > end) || unsafe { getppid() } != starter {
            return Ok(NO_END);
        }
        let mut waiting = PollFd { fd: listener, events: 1, revents: 0 };
        if unsafe { poll(&mut waiting, 1, 100) } > 0 {
            answer(listener, keeper)?;
        }
        loop {
            let mut status = 0;
            // the keeper is given what loses its parent, and takes its end too
            match unsafe { waitpid(-1, &mut status, WNOHANG) } {
                0 => break,
                pid if pid < 0 => return Ok(BROKEN),
                pid if pid == child => return Ok(if status & 0x7f == 0 { (status >> 8) & 0xff } else { 128 + (status & 0x7f) }),
                _ => {}
            }
        }
    }
}

fn end_all(keeper: i32) {
    for _ in 0..50 {
        let left = all_inside(keeper);
        if left.is_empty() {
            return;
        }
        for pid in left {
            unsafe { kill(pid, SIGKILL) };
        }
        std::thread::sleep(Duration::from_millis(20));
        while unsafe { waitpid(-1, std::ptr::null_mut(), WNOHANG) } > 0 {}
    }
}

/// Runs `command` in the cage; how it ended (see the head of this file). Call from a process with one thread.
pub fn run(command: &[String], write: &[PathBuf], limit: Option<f64>) -> Result<i32, String> {
    set("the keeper takes what loses its parent", PR_SET_CHILD_SUBREAPER, 1)?;
    let rules = rules_to_write_under(write)?;
    let (ours, theirs) = UnixDatagram::pair().map_err(|e| e.to_string())?;
    let mut program = Command::new(&command[0]);
    program.args(&command[1..]);
    let enter = move || -> Result<(), String> {
        checked("a session of its own", unsafe { setsid() } as i64)?; // a signal to "my group" stays in the cage
        set("end with the keeper", PR_SET_PDEATHSIG, SIGKILL as u64)?;
        set("no new rights", PR_SET_NO_NEW_PRIVS, 1)?;
        checked("Landlock", unsafe { syscall(SYS_LANDLOCK_RESTRICT_SELF, rules.as_raw_fd(), 0u32) })?;
        let listener = ask_before_a_signal()?;
        pass(&theirs, listener.as_raw_fd())
    };
    unsafe {
        program.pre_exec(move || {
            enter().map_err(|why| {
                let _ = io::stderr().write_all(format!("cage: {why}\n").as_bytes());
                io::Error::from_raw_os_error(EPERM)
            })
        });
    }
    let child = program.spawn().map_err(|e| format!("{}: {e}", command[0]))?;
    drop(program);
    let listener = taken(&ours)?;
    let ended = keep(listener.as_raw_fd(), child.id() as i32, limit);
    end_all(std::process::id() as i32);
    ended
}

pub fn main(args: &[String]) -> i32 {
    let (mut write, mut limit, mut rest) = (Vec::new(), None, args);
    loop {
        match rest {
            [end, _, ..] if end == "--" => break,
            [name, folder, more @ ..] if name == "--write" => {
                write.push(PathBuf::from(folder));
                rest = more;
            }
            [name, seconds, more @ ..] if name == "--limit" && seconds.parse::<f64>().is_ok_and(|s| s.is_finite() && s >= 0.0) => {
                limit = seconds.parse().ok();
                rest = more;
            }
            _ => {
                eprintln!("usage: xtask cage [--write DIR]... [--limit SECONDS] -- PROGRAM [ARG...]");
                return 2;
            }
        }
    }
    run(&rest[1..], &write, limit).unwrap_or_else(|why| {
        eprintln!("cage: {why}");
        BROKEN
    })
}

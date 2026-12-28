//! A network folder whose other side can stop answering (M31-P07w): a file system of a few empty folders on a real mount of this kernel, spoken by hand over `/dev/fuse`.

use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};

/// After `stop` whoever looks at the folder waits, and can be neither woken nor killed, until `go` or the end.
pub struct SilentMount {
    at: PathBuf,
    flow: Arc<Flow>,
}

struct Flow {
    goes: Mutex<bool>,
    changed: Condvar,
    asked: AtomicUsize,
}

impl Flow {
    fn set(&self, goes: bool) {
        *self.goes.lock().unwrap() = goes;
        self.changed.notify_all();
    }

    fn wait(&self) {
        let mut goes = self.goes.lock().unwrap();
        if !*goes {
            self.asked.fetch_add(1, Ordering::SeqCst);
        }
        while !*goes {
            goes = self.changed.wait(goes).unwrap();
        }
    }
}

impl SilentMount {
    /// Whether this machine lets a person make a mount of their own.
    pub fn possible() -> bool {
        Command::new("fusermount3").arg("-V").output().is_ok() && File::options().read(true).write(true).open("/dev/fuse").is_ok()
    }

    /// Mounts at `at`; `folders` are named from there, a folder before what is in it.
    pub fn new(at: &Path, folders: &[&str]) -> SilentMount {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let handed = theirs.as_raw_fd();
        let mut command = Command::new("fusermount3");
        command.args(["-o", "fsname=silent,subtype=silent", "--"]).arg(at).env("_FUSE_COMMFD", handed.to_string());
        // SAFETY: `fcntl` may be called between fork and exec; it lets the child keep its end of the pair.
        unsafe {
            command.pre_exec(move || if libc::fcntl(handed, libc::F_SETFD, 0) == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) });
        }
        assert!(command.status().unwrap().success(), "fusermount3");
        let device = handed_over(&ours);
        let flow = Arc::new(Flow { goes: Mutex::new(true), changed: Condvar::new(), asked: AtomicUsize::new(0) });
        let mut names = vec![String::new()];
        names.extend(folders.iter().map(|f| f.to_string()));
        let flowing = flow.clone();
        std::thread::spawn(move || serve(device, &names, &flowing));
        SilentMount { at: at.into(), flow }
    }

    pub fn stop(&self) {
        self.flow.set(false);
    }

    pub fn go(&self) {
        self.flow.set(true);
    }

    /// Lets it answer again when it goes out of scope. A host that waits for the folder cannot be killed, so a test makes one of these after each host: it then goes before the host is stopped.
    pub fn answers_at_the_end(&self) -> impl Drop + '_ {
        struct Going<'a>(&'a SilentMount);
        impl Drop for Going<'_> {
            fn drop(&mut self) {
                self.0.go();
            }
        }
        Going(self)
    }

    /// How many questions had to wait.
    pub fn asked(&self) -> usize {
        self.flow.asked.load(Ordering::SeqCst)
    }
}

impl Drop for SilentMount {
    fn drop(&mut self) {
        let _ = Command::new("fusermount3").args(["-u", "-z", "--"]).arg(&self.at).status();
        self.go();
    }
}

/// The file descriptor `fusermount3` sends through the pair.
fn handed_over(ours: &UnixStream) -> File {
    let mut byte = [0u8; 1];
    let mut control = [0u64; 8];
    let mut part = libc::iovec { iov_base: byte.as_mut_ptr().cast(), iov_len: 1 };
    // SAFETY: the message points at buffers that live until the call returns, and the descriptor read from it is owned by nobody else.
    unsafe {
        let mut message: libc::msghdr = std::mem::zeroed();
        message.msg_iov = &mut part;
        message.msg_iovlen = 1;
        message.msg_control = control.as_mut_ptr().cast();
        message.msg_controllen = std::mem::size_of_val(&control) as _;
        assert!(libc::recvmsg(ours.as_raw_fd(), &mut message, libc::MSG_CMSG_CLOEXEC) >= 0, "no descriptor");
        let head = libc::CMSG_FIRSTHDR(&message);
        assert!(!head.is_null() && (*head).cmsg_type == libc::SCM_RIGHTS, "no descriptor");
        File::from_raw_fd(libc::CMSG_DATA(head).cast::<i32>().read_unaligned())
    }
}

/// The node of a folder is its place in `names`, from 1.
fn serve(mut device: File, names: &[String], flow: &Flow) {
    let mut got = vec![0u8; 1 << 20];
    while let Ok(size) = device.read(&mut got) {
        let number = |at: usize| u64::from_le_bytes(got[at..at + 8].try_into().unwrap());
        let (code, unique, node) = (number(0) >> 32, number(8), number(16) as usize);
        if code != INIT {
            flow.wait();
        }
        if let Some((error, body)) = answer(names, code, node, &got[40..size]) {
            let mut reply = ((16 + body.len()) as u32).to_le_bytes().to_vec();
            reply.extend((-error).to_le_bytes());
            reply.extend(unique.to_le_bytes());
            reply.extend(body);
            let _ = device.write_all(&reply); // the one who asked may have gone
        }
    }
}

const INIT: u64 = 26;

fn long(parts: &[u64]) -> Vec<u8> {
    parts.iter().flat_map(|n| n.to_le_bytes()).collect()
}

fn short(parts: &[u32]) -> Vec<u8> {
    parts.iter().flat_map(|n| n.to_le_bytes()).collect()
}

fn attributes(node: usize) -> Vec<u8> {
    // SAFETY: both only return a number.
    let (user, group) = unsafe { (libc::getuid(), libc::getgid()) };
    [long(&[node as u64, 0, 0, 0, 0, 0]), short(&[0, 0, 0, libc::S_IFDIR | 0o755, 2, user, group, 0, 4096, 0])].concat()
}

/// The error and the body of an answer; `None` for what is not answered.
fn answer(names: &[String], code: u64, node: usize, body: &[u8]) -> Option<(i32, Vec<u8>)> {
    let folder = names.get(node.wrapping_sub(1)).map_or("", String::as_str);
    Some(match code {
        // 7.31
        INIT => (0, [short(&[7, 31, 65536, 0, 12 | 10 << 16, 65536, 1, 0]), vec![0; 32]].concat()),
        2 | 42 => return None, // FORGET, BATCH_FORGET
        // LOOKUP; the kernel is told to remember nothing
        1 => {
            let name = String::from_utf8_lossy(body.split(|b| *b == 0).next().unwrap_or_default()).into_owned();
            let path = if folder.is_empty() { name } else { format!("{folder}/{name}") };
            match names.iter().position(|n| *n == path) {
                Some(at) => (0, [long(&[at as u64 + 1, 0, 0, 0, 0]), attributes(at + 1)].concat()),
                None => (libc::ENOENT, Vec::new()),
            }
        }
        3 => (0, [long(&[0, 0]), attributes(node)].concat()), // GETATTR
        27 => (0, long(&[0, 0])),                             // OPENDIR
        // READDIR
        28 => {
            let offset = u64::from_le_bytes(body[8..16].try_into().unwrap()) as usize;
            let inside = names.iter().enumerate().skip(1).filter(|(_, n)| n.rsplit_once('/').map_or("", |(parent, _)| parent) == folder);
            let mut out = Vec::new();
            for (place, (at, name)) in inside.enumerate().skip(offset) {
                let own = name.rsplit('/').next().unwrap().as_bytes();
                out.extend(long(&[at as u64 + 1, place as u64 + 1]));
                out.extend(short(&[own.len() as u32, 4]));
                out.extend(own);
                out.resize(out.len().next_multiple_of(8), 0);
            }
            (0, out)
        }
        25 | 29 | 34 => (0, Vec::new()), // FLUSH, RELEASEDIR, ACCESS
        _ => (libc::ENOSYS, Vec::new()),
    })
}

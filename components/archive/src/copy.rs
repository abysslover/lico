//! The copying of the archive of conversations (`M25-P29`): a byte range from a source file into an archive file, one 1 MiB buffer at a time, hashed on the way, at a limited average speed, with
//! the kernel told to drop the pages it has read and written so that the page cache does not grow with the size of the archive (a big copy once filled the cache of the whole host and the
//! session was killed by `systemd-oomd`). Also the three small calls of the system this needs: free space, the advice on pages, and the lock of one pass at a time.

use std::ffi::{c_char, CString};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use lico_os::unix::ffi::OsStrExt;
use lico_os::unix::io::AsRawFd;
use std::path::Path;
use std::time::{Duration, Instant};

use super::sha256::Sha256;

/// The first and the last this many bytes of a file are its fingerprints.
pub const FINGERPRINT: u64 = 64 * 1024;
const BUFFER: usize = 1 << 20;
/// Pages are written out and dropped after this many bytes.
const DROP_EVERY: u64 = 32 << 20;

#[repr(C)]
struct StatVfs {
    bsize: u64,
    frsize: u64,
    blocks: u64,
    bfree: u64,
    bavail: u64,
    files: u64,
    ffree: u64,
    favail: u64,
    fsid: u64,
    flag: u64,
    namemax: u64,
    spare: [i32; 6],
}

extern "C" {
    fn posix_fadvise(fd: i32, offset: i64, len: i64, advice: i32) -> i32;
    fn statvfs(path: *const c_char, buf: *mut StatVfs) -> i32;
    fn flock(fd: i32, op: i32) -> i32;
}

const POSIX_FADV_DONTNEED: i32 = 4;
const LOCK_EX: i32 = 2;
const LOCK_NB: i32 = 4;

/// Bytes a person can still write on the disk that holds `path` (the free space left to an ordinary user), or `None` when the system does not say.
pub fn free_bytes(path: &Path) -> Option<u64> {
    let c = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut v: StatVfs = unsafe { std::mem::zeroed() };
    (unsafe { statvfs(c.as_ptr(), &mut v) } == 0).then(|| v.bavail.saturating_mul(v.frsize.max(1)))
}

/// Tells the kernel that the cached pages of `file` are not needed again.
pub fn drop_pages(file: &File) {
    unsafe { posix_fadvise(file.as_raw_fd(), 0, 0, POSIX_FADV_DONTNEED) };
}

/// Takes the lock of one pass at a time on `file` without waiting: `false` when another pass holds it. The system gives the lock back when the process ends, however it ends.
pub fn try_lock(file: &File) -> bool {
    unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) == 0 }
}

/// Holds the average speed of a whole pass at `rate` bytes a second (0 is no limit) by sleeping after each buffer.
pub struct Pace {
    rate: u64,
    start: Instant,
    bytes: u64,
}

impl Pace {
    pub fn new(rate: u64) -> Pace {
        Pace { rate, start: Instant::now(), bytes: 0 }
    }

    pub fn took(&mut self, n: usize) {
        self.bytes += n as u64;
        if self.rate > 0 {
            let due = Duration::from_secs_f64(self.bytes as f64 / self.rate as f64);
            if let Some(wait) = due.checked_sub(self.start.elapsed()) {
                std::thread::sleep(wait);
            }
        }
    }
}

/// Copies the bytes `from..to` of `src` to the current end of `dst` and returns their SHA-256. A source that is shorter than `to` is an error (it shrank while it was copied).
pub fn copy_range(src: &mut File, dst: &mut File, from: u64, to: u64, pace: &mut Pace) -> std::io::Result<String> {
    src.seek(SeekFrom::Start(from))?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; BUFFER];
    let (mut left, mut since) = (to.saturating_sub(from), 0u64);
    while left > 0 {
        let want = buffer.len().min(left as usize);
        let got = src.read(&mut buffer[..want])?;
        if got == 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "the source is shorter than it was"));
        }
        dst.write_all(&buffer[..got])?;
        hash.update(&buffer[..got]);
        left -= got as u64;
        since += got as u64;
        pace.took(got);
        if since >= DROP_EVERY {
            dst.sync_data()?;
            drop_pages(dst);
            drop_pages(src);
            since = 0;
        }
    }
    dst.sync_all()?;
    drop_pages(dst);
    drop_pages(src);
    Ok(hash.finish_hex())
}

/// The hash of `len` bytes of `file` from `at` (a short file gives the hash of what there is).
fn hash_at(file: &mut File, at: u64, len: u64) -> std::io::Result<String> {
    file.seek(SeekFrom::Start(at))?;
    let mut bytes = Vec::with_capacity(len as usize);
    file.take(len).read_to_end(&mut bytes)?;
    let mut hash = Sha256::new();
    hash.update(&bytes);
    Ok(hash.finish_hex())
}

/// The fingerprints of the first `size` bytes of `file`: the hash of the first and of the last 64 KiB (all of it when it is shorter).
pub fn fingerprints(file: &mut File, size: u64) -> std::io::Result<(String, String)> {
    let part = size.min(FINGERPRINT);
    Ok((hash_at(file, 0, part)?, hash_at(file, size - part, part)?))
}

/// Whether the file at `path` has this size and this SHA-256.
pub fn holds(path: &Path, size: u64, sha256: &str, pace: &mut Pace) -> std::io::Result<bool> {
    let mut file = File::open(path)?;
    if file.metadata()?.len() != size {
        return Ok(false);
    }
    let (mut hash, mut buffer) = (Sha256::new(), vec![0u8; BUFFER]);
    loop {
        let got = file.read(&mut buffer)?;
        if got == 0 {
            break;
        }
        hash.update(&buffer[..got]);
        pace.took(got);
    }
    drop_pages(&file);
    Ok(hash.finish_hex() == sha256)
}

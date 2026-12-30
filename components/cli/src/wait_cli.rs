//! `lico wait file|change|process` (M31-P10, M34-P13): a command that ends when something happens, for an agent to run in the background in place of `sleep` and of asking again and again. It takes no
//! processor time while it waits: the kernel wakes it (inotify/pidfd on Unix; `FindFirstChangeNotificationW` and `OpenProcess` wait handles on Windows). Nothing here asks the host.

use lico_os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const USAGE: &str = "usage: lico wait file PATH... [--limit SECONDS]      until all of them are there\n       lico wait change PATH... [--limit SECONDS]    until one of them is written, made or taken away\n       lico wait process PID... [--limit SECONDS]    until all of them have ended\nRun it in the background: its end tells you. Exit 0: it happened; 124: the limit came first.";

/// The exit of `timeout`, for a limit that came first.
const LATE: i32 = 124;
const MOST: usize = 64;

fn failed(what: &str) -> String {
    format!("{what}: {}", std::io::Error::last_os_error())
}

/// What tells two states of a file apart; none when it is not there.
fn state(path: &Path) -> Option<(u64, u64, i64, i64)> {
    std::fs::metadata(path).ok().map(|m| (m.ino(), m.size(), m.mtime(), m.mtime_nsec()))
}

/// Remaining milliseconds until `until`, capped at `max_ms`, or `None` when the deadline has passed.
#[cfg_attr(not(windows), allow(dead_code))]
fn remaining_ms(until: Option<Instant>, infinite: u32, max_ms: u32) -> Option<u32> {
    match until {
        None => Some(infinite),
        Some(at) => at.checked_duration_since(Instant::now()).map(|left| {
            left.as_millis().saturating_add(1).min(u128::from(max_ms)) as u32
        }),
    }
}

/// Nearest existing ancestor directory of `path`, or `path` itself when it is already a root directory.
#[cfg_attr(not(windows), allow(dead_code))]
fn nearest_existing_dir(path: &Path) -> Option<&Path> {
    path.ancestors()
        .skip(1)
        .find(|dir| !dir.as_os_str().is_empty() && dir.is_dir())
        .or_else(|| path.is_dir().then_some(path))
}

#[cfg(unix)]
mod imp {
    use super::{failed, state};
    use lico_os::unix::ffi::OsStrExt;
    use std::collections::HashMap;
    use std::ffi::CString;
    use std::os::raw::{c_char, c_int, c_long, c_short, c_ulong};
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    #[repr(C)]
    struct PollFd {
        fd: c_int,
        events: c_short,
        revents: c_short,
    }

    extern "C" {
        fn inotify_init1(flags: c_int) -> c_int;
        fn inotify_add_watch(fd: c_int, path: *const c_char, mask: u32) -> c_int;
        fn poll(fds: *mut PollFd, count: c_ulong, timeout: c_int) -> c_int;
        fn read(fd: c_int, buf: *mut u8, count: usize) -> isize;
        fn close(fd: c_int) -> c_int;
        fn syscall(number: c_long, ...) -> c_long;
    }

    const POLLIN: c_short = 1;
    const PIDFD_OPEN: c_long = 434;
    /// Close on exec, and a read that never waits.
    const INOTIFY_FLAGS: c_int = 0o2000000 | 0o4000;
    /// Written, its times or rights changed, closed after writing, moved from or to, made, taken away (also the watched folder itself).
    const EVENTS: u32 = 0x2 | 0x4 | 0x8 | 0x40 | 0x80 | 0x100 | 0x200 | 0x400 | 0x800;

    /// A descriptor that is closed with it.
    struct Fd(c_int);

    impl Drop for Fd {
        fn drop(&mut self) {
            unsafe { close(self.0) };
        }
    }

    /// Sleeps until one of the descriptors has something, or the limit comes (false).
    fn sleep_on(fds: &[&Fd], until: Option<Instant>) -> Result<bool, String> {
        loop {
            let left = match until {
                None => -1,
                Some(at) => match at.checked_duration_since(Instant::now()) {
                    None => return Ok(false),
                    Some(left) => left.as_millis().saturating_add(1).min(c_int::MAX as u128) as c_int,
                },
            };
            let mut all: Vec<PollFd> = fds.iter().map(|fd| PollFd { fd: fd.0, events: POLLIN, revents: 0 }).collect();
            match unsafe { poll(all.as_mut_ptr(), all.len() as c_ulong, left) } {
                n if n > 0 => return Ok(true),
                0 => {}
                _ if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted => {}
                _ => return Err(failed("poll")),
            }
        }
    }

    struct Files {
        fd: Fd,
    }

    impl Files {
        fn new() -> Result<Files, String> {
            let fd = unsafe { inotify_init1(INOTIFY_FLAGS) };
            if fd < 0 { Err(failed("inotify")) } else { Ok(Files { fd: Fd(fd) }) }
        }

        fn watch(&self, path: &Path) -> bool {
            CString::new(path.as_os_str().as_bytes()).is_ok_and(|p| unsafe { inotify_add_watch(self.fd.0, p.as_ptr(), EVENTS) } >= 0)
        }

        /// Watches the path when it is there, and the nearest folder above it that is there, where it (or the next folder towards it) will be made.
        fn follow(&self, path: &Path) -> Result<(), String> {
            let _ = path.exists() && self.watch(path);
            loop {
                let above = path.ancestors().skip(1).find(|dir| dir.is_dir()).unwrap_or(Path::new("/"));
                if !self.watch(above) {
                    if above.is_dir() {
                        return Err(failed(&above.to_string_lossy()));
                    }
                    continue; // it went away between the two looks
                }
                if path.ancestors().skip(1).find(|dir| dir.is_dir()) == Some(above) || above == Path::new("/") {
                    return Ok(());
                }
            }
        }

        fn drain(&self) {
            let mut buf = [0u8; 4096];
            while unsafe { read(self.fd.0, buf.as_mut_ptr(), buf.len()) } > 0 {}
        }

        /// Sleeps until `done` says what happened; it is asked after the watches are set, so that nothing between the look and the sleep is missed.
        fn until<T>(&self, paths: &[PathBuf], limit: Option<Instant>, mut done: impl FnMut() -> Option<T>) -> Result<Option<T>, String> {
            loop {
                for path in paths {
                    self.follow(path)?;
                }
                if let Some(it) = done() {
                    return Ok(Some(it));
                }
                if !sleep_on(&[&self.fd], limit)? {
                    return Ok(None);
                }
                self.drain();
            }
        }
    }

    pub fn wait_file(paths: &[PathBuf], limit: Option<Instant>) -> Result<Option<String>, String> {
        let files = Files::new()?;
        if files.until(paths, limit, || paths.iter().all(|p| p.exists()).then_some(()))?.is_none() {
            return Ok(None);
        }
        // the one that was made a moment ago is still being written: a short wait for the writer to close it
        let _ = sleep_on(&[&files.fd], Some(Instant::now() + Duration::from_millis(50)));
        Ok(Some(paths.iter().map(|p| format!("there: {}", p.display())).collect::<Vec<_>>().join("\n")))
    }

    pub fn wait_change(paths: &[PathBuf], limit: Option<Instant>) -> Result<Option<String>, String> {
        let files = Files::new()?;
        let before: HashMap<&PathBuf, _> = paths.iter().map(|p| (p, state(p))).collect();
        files.until(paths, limit, || paths.iter().find(|p| state(p) != before[p]).map(|p| format!("{}: {}", if p.exists() { "changed" } else { "gone" }, p.display())))
    }

    pub fn wait_process(pids: &[i32], limit: Option<Instant>) -> Result<Option<String>, String> {
        for &pid in pids {
            let fd = unsafe { syscall(PIDFD_OPEN, c_long::from(pid), 0 as c_long) } as c_int;
            if fd < 0 {
                if std::io::Error::last_os_error().raw_os_error() == Some(3) {
                    continue; // no such process: it has ended
                }
                return Err(failed(&format!("process {pid}")));
            }
            if !sleep_on(&[&Fd(fd)], limit)? {
                return Ok(None);
            }
        }
        Ok(Some(pids.iter().map(|pid| format!("ended: {pid}")).collect::<Vec<_>>().join("\n")))
    }
}

#[cfg(windows)]
mod imp {
    use super::{failed, nearest_existing_dir, remaining_ms, state};
    use std::collections::{HashMap, HashSet};
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    const SYNCHRONIZE: u32 = 0x0010_0000;
    const INFINITE: u32 = 0xFFFF_FFFF;
    const WAIT_OBJECT_0: u32 = 0;
    const WAIT_TIMEOUT: u32 = 0x0000_0102;
    const WAIT_FAILED: u32 = 0xFFFF_FFFF;
    const INVALID_HANDLE_VALUE: isize = -1;
    const ERROR_INVALID_PARAMETER: i32 = 87;
    /// File/dir name, attributes, size, last-write, creation, and security changes.
    const NOTIFY_FILTER: u32 = 0x0001 | 0x0002 | 0x0004 | 0x0008 | 0x0010 | 0x0040 | 0x0100;

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn WaitForSingleObject(handle: isize, ms: u32) -> u32;
        fn WaitForMultipleObjects(count: u32, handles: *const isize, wait_all: i32, ms: u32) -> u32;
        fn FindFirstChangeNotificationW(path: *const u16, watch_subtree: i32, filter: u32) -> isize;
        fn FindNextChangeNotification(handle: isize) -> i32;
        fn FindCloseChangeNotification(handle: isize) -> i32;
        fn CloseHandle(handle: isize) -> i32;
    }

    struct ProcessHandle(isize);

    impl Drop for ProcessHandle {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }

    struct ChangeWatch(isize);

    impl ChangeWatch {
        fn open(dir: &Path) -> Result<Self, String> {
            let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
            let handle = unsafe { FindFirstChangeNotificationW(wide.as_ptr(), 0, NOTIFY_FILTER) };
            if handle == INVALID_HANDLE_VALUE || handle == 0 {
                Err(failed(&dir.to_string_lossy()))
            } else {
                Ok(Self(handle))
            }
        }
    }

    impl Drop for ChangeWatch {
        fn drop(&mut self) {
            unsafe { FindCloseChangeNotification(self.0) };
        }
    }

    struct Files {
        watches: HashMap<PathBuf, ChangeWatch>,
    }

    impl Files {
        fn new() -> Self {
            Self { watches: HashMap::new() }
        }

        /// Watches the nearest existing ancestor directory of each path (`<= paths.len() <= MAXIMUM_WAIT_OBJECTS`).
        fn sync_watches(&mut self, paths: &[PathBuf]) -> Result<(), String> {
            let mut needed = HashSet::new();
            for path in paths {
                loop {
                    let above = nearest_existing_dir(path)
                        .or_else(|| path.parent().filter(|p| !p.as_os_str().is_empty()))
                        .unwrap_or(path);
                    let key = above.to_path_buf();
                    if !self.watches.contains_key(&key) {
                        match ChangeWatch::open(above) {
                            Ok(watch) => {
                                self.watches.insert(key.clone(), watch);
                            }
                            Err(err) => {
                                if above.is_dir() || nearest_existing_dir(path).is_none() {
                                    return Err(err);
                                }
                                continue; // `above` disappeared between the two looks
                            }
                        }
                    }
                    let now = nearest_existing_dir(path);
                    if now == Some(above) || now.is_none() {
                        needed.insert(key);
                        break;
                    }
                }
            }
            self.watches.retain(|dir, _| needed.contains(dir));
            Ok(())
        }

        /// Sleeps in the kernel until a watched directory changes, or returns `Ok(false)` when `until` expires.
        fn sleep(&mut self, until: Option<Instant>) -> Result<bool, String> {
            let keys: Vec<PathBuf> = self.watches.keys().cloned().collect();
            let handles: Vec<isize> = keys.iter().map(|k| self.watches[k].0).collect();
            if handles.is_empty() {
                return Ok(false);
            }
            loop {
                let Some(ms) = remaining_ms(until, INFINITE, INFINITE - 1) else {
                    return Ok(false);
                };
                let res = unsafe { WaitForMultipleObjects(handles.len() as u32, handles.as_ptr(), 0, ms) };
                if res == WAIT_TIMEOUT {
                    if until.is_some_and(|at| Instant::now() >= at) {
                        return Ok(false);
                    }
                    continue;
                }
                if res == WAIT_FAILED || res < WAIT_OBJECT_0 || (res - WAIT_OBJECT_0) as usize >= handles.len() {
                    return Err(failed("WaitForMultipleObjects"));
                }
                let first = (res - WAIT_OBJECT_0) as usize;
                for (idx, key) in keys.iter().enumerate() {
                    let signaled = idx == first || unsafe { WaitForSingleObject(handles[idx], 0) } == WAIT_OBJECT_0;
                    if signaled && unsafe { FindNextChangeNotification(handles[idx]) } == 0 {
                        self.watches.remove(key);
                    }
                }
                return Ok(true);
            }
        }

        /// Sleeps until `done` reports a result; `done` runs after watches are armed so nothing between check and wait is missed.
        fn until<T>(&mut self, paths: &[PathBuf], limit: Option<Instant>, mut done: impl FnMut() -> Option<T>) -> Result<Option<T>, String> {
            loop {
                self.sync_watches(paths)?;
                if let Some(it) = done() {
                    return Ok(Some(it));
                }
                if !self.sleep(limit)? {
                    return Ok(None);
                }
            }
        }
    }

    pub fn wait_file(paths: &[PathBuf], limit: Option<Instant>) -> Result<Option<String>, String> {
        let mut files = Files::new();
        if files.until(paths, limit, || paths.iter().all(|p| p.exists()).then_some(()))?.is_none() {
            return Ok(None);
        }
        // the one that was made a moment ago is still being written: a short wait for the writer to close it
        let settle = Instant::now() + Duration::from_millis(50);
        let _ = files.sleep(Some(limit.map_or(settle, |at| at.min(settle))));
        Ok(Some(paths.iter().map(|p| format!("there: {}", p.display())).collect::<Vec<_>>().join("\n")))
    }

    pub fn wait_change(paths: &[PathBuf], limit: Option<Instant>) -> Result<Option<String>, String> {
        let mut files = Files::new();
        let before: HashMap<&PathBuf, _> = paths.iter().map(|p| (p, state(p))).collect();
        files.until(paths, limit, || paths.iter().find(|p| state(p) != before[p]).map(|p| format!("{}: {}", if p.exists() { "changed" } else { "gone" }, p.display())))
    }

    pub fn wait_process(pids: &[i32], limit: Option<Instant>) -> Result<Option<String>, String> {
        for &pid in pids {
            let raw = unsafe { OpenProcess(SYNCHRONIZE, 0, pid as u32) };
            if raw == 0 {
                if std::io::Error::last_os_error().raw_os_error() == Some(ERROR_INVALID_PARAMETER) {
                    continue; // no such process: it has ended
                }
                return Err(failed(&format!("process {pid}")));
            }
            let handle = ProcessHandle(raw);
            loop {
                let ms = remaining_ms(limit, INFINITE, INFINITE - 1).unwrap_or(0);
                match unsafe { WaitForSingleObject(handle.0, ms) } {
                    WAIT_OBJECT_0 => break,
                    WAIT_TIMEOUT => {
                        if limit.is_some_and(|at| Instant::now() >= at) {
                            return Ok(None);
                        }
                    }
                    _ => return Err(failed(&format!("process {pid}"))),
                }
            }
        }
        Ok(Some(pids.iter().map(|pid| format!("ended: {pid}")).collect::<Vec<_>>().join("\n")))
    }
}

/// The words after `lico wait`: what is said on the standard output and the exit, or what was wrong with them.
pub fn run(args: &[String]) -> Result<(String, i32), String> {
    let mut args = args.to_vec();
    let mut limit = None;
    if let Some(at) = args.iter().position(|a| a == "--limit") {
        let seconds = args.get(at + 1).and_then(|s| s.parse::<u64>().ok()).ok_or_else(|| USAGE.to_string())?;
        limit = Instant::now().checked_add(Duration::from_secs(seconds));
        args.drain(at..=at + 1);
    }
    let Some((what, names)) = args.split_first().filter(|(_, names)| (1..=MOST).contains(&names.len()) && !names.iter().any(|n| n.is_empty() || n.starts_with("--"))) else {
        return Err(USAGE.to_string());
    };
    let here = std::env::current_dir().map_err(|e| e.to_string())?;
    let paths = || names.iter().map(|n| here.join(n)).collect::<Vec<PathBuf>>();
    let happened = match what.as_str() {
        "file" => imp::wait_file(&paths(), limit)?,
        "change" => imp::wait_change(&paths(), limit)?,
        "process" => {
            let pids: Option<Vec<i32>> = names.iter().map(|n| n.parse().ok().filter(|pid| *pid > 0)).collect();
            imp::wait_process(&pids.ok_or_else(|| USAGE.to_string())?, limit)?
        }
        _ => return Err(USAGE.to_string()),
    };
    Ok(happened.map_or(("the limit came first".to_string(), LATE), |said| (said, 0)))
}

#[cfg(test)]
#[path = "../../../tests/components/cli/unit/wait_cli_tests.rs"]
mod tests;

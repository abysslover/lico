//! Zero-polling Linux `inotify` watcher for the owner's `gh` `hosts.yml` file (`M33-P79`).
//!
//! Blocks in `poll([inotify_fd, stop_pipe_r], -1)` (infinite timeout -> 0 wake-ups/sec when idle)
//! and invokes `on_change` whenever `hosts.yml` is created, written, moved, or deleted (or when
//! the `gh` config directory itself appears or is replaced).

use std::path::PathBuf;

/// Handle keeping the background `hosts.yml` watcher alive; dropping stops and joins it.
pub struct GhWatch {
    #[cfg(target_os = "linux")]
    stop_w: std::os::raw::c_int,
    #[cfg(target_os = "linux")]
    thread: Option<std::thread::JoinHandle<()>>,
}

/// Starts watching the owner's `hosts.yml` path and invokes `on_change` on updates.
/// Returns `None` on non-Linux platforms or if `inotify` cannot be initialized.
pub fn start(owner_hosts: PathBuf, on_change: impl Fn() + Send + 'static) -> Option<GhWatch> {
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (owner_hosts, on_change);
        None
    }
    #[cfg(target_os = "linux")]
    {
        linux::start(owner_hosts, on_change)
    }
}

#[cfg(target_os = "linux")]
impl Drop for GhWatch {
    fn drop(&mut self) {
        unsafe { linux::close_fd(self.stop_w) };
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::GhWatch;
    use lico_os::unix::ffi::OsStrExt;
    use std::collections::HashMap;
    use std::ffi::CString;
    use std::os::raw::{c_char, c_int, c_short, c_ulong};
    use std::path::{Path, PathBuf};

    #[repr(C)]
    struct PollFd {
        fd: c_int,
        events: c_short,
        revents: c_short,
    }

    #[repr(C)]
    struct InotifyEvent {
        wd: c_int,
        mask: u32,
        cookie: u32,
        len: u32,
    }

    extern "C" {
        fn inotify_init1(flags: c_int) -> c_int;
        fn inotify_add_watch(fd: c_int, path: *const c_char, mask: u32) -> c_int;
        fn pipe2(fds: *mut c_int, flags: c_int) -> c_int;
        fn poll(fds: *mut PollFd, count: c_ulong, timeout: c_int) -> c_int;
        fn read(fd: c_int, buf: *mut u8, count: usize) -> isize;
        fn close(fd: c_int) -> c_int;
    }

    const POLLIN: c_short = 1;
    const O_NONBLOCK: c_int = 0o4000;
    const O_CLOEXEC: c_int = 0o2000000;
    const IN_CLOSE_WRITE: u32 = 0x0000_0008;
    const IN_MOVED_FROM: u32 = 0x0000_0040;
    const IN_MOVED_TO: u32 = 0x0000_0080;
    const IN_CREATE: u32 = 0x0000_0100;
    const IN_DELETE: u32 = 0x0000_0200;
    const IN_DELETE_SELF: u32 = 0x0000_0400;
    const IN_MOVE_SELF: u32 = 0x0000_0800;
    const IN_Q_OVERFLOW: u32 = 0x0000_4000;
    const IN_IGNORED: u32 = 0x0000_8000;
    const WATCH_MASK: u32 = IN_CLOSE_WRITE
        | IN_MOVED_FROM
        | IN_MOVED_TO
        | IN_CREATE
        | IN_DELETE
        | IN_DELETE_SELF
        | IN_MOVE_SELF;

    pub(super) unsafe fn close_fd(fd: c_int) {
        let _ = close(fd);
    }

    struct Fd(c_int);

    impl Fd {
        fn raw(&self) -> c_int {
            self.0
        }
    }

    impl Drop for Fd {
        fn drop(&mut self) {
            unsafe { close(self.0) };
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Kind {
        Parent,
        GhDir,
    }

    fn add_watch(ifd: c_int, path: &Path) -> Option<c_int> {
        let c = CString::new(path.as_os_str().as_bytes()).ok()?;
        let wd = unsafe { inotify_add_watch(ifd, c.as_ptr(), WATCH_MASK) };
        (wd >= 0).then_some(wd)
    }

    fn refresh_watches(ifd: c_int, gh_dir: &Path, watches: &mut HashMap<c_int, Kind>) {
        if let Some(parent) = gh_dir.parent().filter(|p| p.is_dir()) {
            if let Some(wd) = add_watch(ifd, parent) {
                watches.insert(wd, Kind::Parent);
            }
        }
        if gh_dir.is_dir() {
            if let Some(wd) = add_watch(ifd, gh_dir) {
                watches.insert(wd, Kind::GhDir);
            }
        }
    }

    fn drain_events(ifd: c_int, gh_dir: &Path, file_name: &[u8], watches: &mut HashMap<c_int, Kind>) -> (bool, bool) {
        let mut buf = [0u8; 4096];
        let mut sync = false;
        let mut rewatch = false;
        let dir_name = gh_dir.file_name().map(OsStrExt::as_bytes);
        let hdr = std::mem::size_of::<InotifyEvent>();
        loop {
            let n = unsafe { read(ifd, buf.as_mut_ptr(), buf.len()) };
            if n <= 0 {
                break;
            }
            let n = n as usize;
            let mut off = 0usize;
            while off + hdr <= n {
                let ev = unsafe { std::ptr::read_unaligned(buf.as_ptr().add(off) as *const InotifyEvent) };
                let name_end = (off + hdr).saturating_add(ev.len as usize).min(n);
                let raw_name = &buf[off + hdr..name_end];
                let name = match raw_name.iter().position(|b| *b == 0) {
                    Some(nul) => &raw_name[..nul],
                    None => raw_name,
                };
                off = name_end;

                if ev.mask & IN_Q_OVERFLOW != 0 {
                    sync = true;
                    rewatch = true;
                    continue;
                }
                let kind = watches.get(&ev.wd).copied();
                if ev.mask & IN_IGNORED != 0 {
                    watches.remove(&ev.wd);
                    rewatch = true;
                    sync = true;
                    continue;
                }
                let self_changed = ev.mask & (IN_DELETE_SELF | IN_MOVE_SELF) != 0;
                match kind {
                    Some(Kind::GhDir) => {
                        if name == file_name || self_changed {
                            sync = true;
                        }
                        if self_changed {
                            rewatch = true;
                        }
                    }
                    Some(Kind::Parent) => {
                        if dir_name == Some(name) || self_changed {
                            rewatch = true;
                            sync = true;
                        }
                    }
                    None => {}
                }
            }
        }
        (sync, rewatch)
    }

    pub(super) fn start(owner_hosts: PathBuf, on_change: impl Fn() + Send + 'static) -> Option<GhWatch> {
        let gh_dir = owner_hosts.parent()?.to_path_buf();
        let file_name = owner_hosts.file_name()?.as_bytes().to_vec();
        let ifd = unsafe { inotify_init1(O_NONBLOCK | O_CLOEXEC) };
        if ifd < 0 {
            return None;
        }
        let inotify = Fd(ifd);
        let mut pipe_fds = [-1 as c_int; 2];
        if unsafe { pipe2(pipe_fds.as_mut_ptr(), O_NONBLOCK | O_CLOEXEC) } != 0 {
            return None;
        }
        let stop_r = Fd(pipe_fds[0]);
        let stop_w = pipe_fds[1];

        let mut watches = HashMap::new();
        refresh_watches(inotify.raw(), &gh_dir, &mut watches);

        let thread = std::thread::Builder::new()
            .name("gh-hosts-watch".into())
            .spawn(move || {
                let mut fds = [
                    PollFd { fd: inotify.raw(), events: POLLIN, revents: 0 },
                    PollFd { fd: stop_r.raw(), events: POLLIN, revents: 0 },
                ];
                loop {
                    fds[0].revents = 0;
                    fds[1].revents = 0;
                    let rc = unsafe { poll(fds.as_mut_ptr(), 2, -1) };
                    if rc < 0 {
                        if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                            continue;
                        }
                        break;
                    }
                    if fds[1].revents != 0 {
                        break;
                    }
                    if fds[0].revents & POLLIN != 0 {
                        let (sync, rewatch) = drain_events(inotify.raw(), &gh_dir, &file_name, &mut watches);
                        if rewatch {
                            refresh_watches(inotify.raw(), &gh_dir, &mut watches);
                        }
                        if sync {
                            on_change();
                        }
                    }
                }
            })
            .ok();

        match thread {
            Some(handle) => Some(GhWatch { stop_w, thread: Some(handle) }),
            None => {
                unsafe { close_fd(stop_w) };
                None
            }
        }
    }
}

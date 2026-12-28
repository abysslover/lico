//! Windows system calls answering Unix POSIX / `/proc` operations.
#![allow(clippy::all, non_snake_case, clippy::missing_safety_doc)]
use std::ffi::{c_char, c_void, OsStr};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::Mutex;

pub type H = isize;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FileTime {
    pub lo: u32,
    pub hi: u32,
}
#[repr(C)]
struct Entry {
    size: u32,
    usage: u32,
    pid: u32,
    heap: usize,
    module: u32,
    threads: u32,
    parent: u32,
    pri: i32,
    flags: u32,
    exe: [u16; 260],
}
#[repr(C)]
struct MemoryStatusEx {
    length: u32,
    load: u32,
    total_phys: u64,
    avail_phys: u64,
    total_page: u64,
    avail_page: u64,
    total_virt: u64,
    avail_virt: u64,
    avail_ext_virt: u64,
}
#[repr(C)]
struct ProcessMemoryCountersEx {
    cb: u32,
    page_fault_count: u32,
    peak_working_set: usize,
    working_set: usize,
    quota_peak_paged: usize,
    quota_paged: usize,
    quota_peak_nonpaged: usize,
    quota_nonpaged: usize,
    pagefile_usage: usize,
    peak_pagefile_usage: usize,
    private_usage: usize,
}
#[repr(C)]
struct Overlapped {
    a: usize,
    b: usize,
    lo: u32,
    hi: u32,
    ev: H,
}

#[link(name = "kernel32")]
extern "system" {
    pub fn CloseHandle(h: H) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> H;
    fn TerminateProcess(h: H, code: u32) -> i32;
    fn WaitForSingleObject(h: H, ms: u32) -> u32;
    fn GetExitCodeProcess(h: H, code: *mut u32) -> i32;
    fn GetProcessTimes(h: H, a: *mut FileTime, b: *mut FileTime, c: *mut FileTime, d: *mut FileTime) -> i32;
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> H;
    fn Process32FirstW(h: H, e: *mut Entry) -> i32;
    fn Process32NextW(h: H, e: *mut Entry) -> i32;
    fn LockFileEx(h: H, flags: u32, r: u32, lo: u32, hi: u32, o: *mut Overlapped) -> i32;
    fn UnlockFileEx(h: H, r: u32, lo: u32, hi: u32, o: *mut Overlapped) -> i32;
    fn CreateFileMappingW(h: H, a: *const c_void, prot: u32, hi: u32, lo: u32, name: *const u16) -> H;
    fn MapViewOfFile(h: H, access: u32, hi: u32, lo: u32, len: usize) -> *mut u8;
    fn UnmapViewOfFile(p: *const u8) -> i32;
    fn GetActiveProcessorCount(group: u16) -> u32;
    fn CreateJobObjectW(a: *const c_void, name: *const u16) -> H;
    fn SetInformationJobObject(h: H, class: i32, info: *const c_void, len: u32) -> i32;
    fn AssignProcessToJobObject(job: H, process: H) -> i32;
    pub(crate) fn GetCurrentProcess() -> H;
    fn GlobalMemoryStatusEx(buf: *mut MemoryStatusEx) -> i32;
    fn K32GetProcessMemoryInfo(process: H, counters: *mut ProcessMemoryCountersEx, cb: u32) -> i32;
    fn QueryFullProcessImageNameW(process: H, flags: u32, buf: *mut u16, size: *mut u32) -> i32;
    fn GetDriveTypeW(root: *const u16) -> u32;
}
#[link(name = "bcrypt")]
extern "system" {
    fn BCryptGenRandom(alg: H, buf: *mut u8, len: u32, flags: u32) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(hwnd: H, op: *const u16, file: *const u16, params: *const u16, dir: *const u16, show: i32) -> H;
}
#[link(name = "ws2_32")]
extern "system" {
    fn WSAIoctl(s: usize, code: u32, i: *const c_void, il: u32, o: *mut c_void, ol: u32, got: *mut u32, a: *mut c_void, b: *mut c_void) -> i32;
}
#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(p: H, access: u32, t: *mut H) -> i32;
    fn GetTokenInformation(t: H, class: i32, buf: *mut c_void, len: u32, got: *mut u32) -> i32;
    pub(crate) fn EqualSid(a: *const c_void, b: *const c_void) -> i32;
}
extern "C" {
    fn _localtime64_s(out: *mut [i32; 9], t: *const i64) -> i32;
    fn _mkgmtime64(tm: *mut [i32; 9]) -> i64;
}

/// Wine compatibility shim is strictly gated to debug builds and NEVER enabled in release binaries.
#[inline]
pub(crate) fn wine_trial() -> bool {
    #[cfg(debug_assertions)]
    {
        std::env::var_os("LICO_TRIAL_WINE").is_some()
    }
    #[cfg(not(debug_assertions))]
    {
        false
    }
}

pub fn random(buf: &mut [u8]) {
    assert_eq!(unsafe { BCryptGenRandom(0, buf.as_mut_ptr(), buf.len() as u32, 2) }, 0, "the system gives no random bytes");
}

/// Handles of children, kept so that the end of one can be waited for by its number after its `Child` is gone.
static HELD: Mutex<Vec<(u32, H)>> = Mutex::new(Vec::new());
pub fn hold(pid: u32) {
    let h = unsafe { OpenProcess(0x0010_0000 | 0x1000, 0, pid) };
    if h != 0 {
        HELD.lock().unwrap().push((pid, h));
    }
}

/// Everything this process starts from now on ends with it.
pub fn end_children_with_me() {
    let mut info = [0u64; 18]; // JOBOBJECT_EXTENDED_LIMIT_INFORMATION, 144 bytes on x86-64; LimitFlags at byte 16
    info[2] = 0x2000; // KILL_ON_JOB_CLOSE
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if SetInformationJobObject(job, 9, info.as_ptr().cast(), 144) == 0 || AssignProcessToJobObject(job, GetCurrentProcess()) == 0 {
            eprintln!("lico: the programs may outlive the host ({})", std::io::Error::last_os_error());
        }
    }
}

pub fn start_time(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(0x1000 | 0x0010_0000, 0, pid);
        if h == 0 {
            return None;
        }
        let mut t = [FileTime { lo: 0, hi: 0 }; 4];
        let p = t.as_mut_ptr();
        let ok = GetProcessTimes(h, p, p.add(1), p.add(2), p.add(3)) != 0 && WaitForSingleObject(h, 0) == 0x102;
        CloseHandle(h);
        ok.then(|| ((t[0].hi as u64) << 32 | t[0].lo as u64).to_string())
    }
}

/// `(avail_kb, total_kb)` of physical memory on this machine (replaces `/proc/meminfo`).
pub fn machine_memory_kb() -> Option<(u64, u64)> {
    unsafe {
        let mut st: MemoryStatusEx = std::mem::zeroed();
        st.length = std::mem::size_of::<MemoryStatusEx>() as u32;
        if GlobalMemoryStatusEx(&mut st) == 0 || st.total_phys == 0 {
            return None;
        }
        Some((st.avail_phys / 1024, st.total_phys / 1024))
    }
}

/// `(private_kb, rss_kb)` of `pid` (replaces `/proc/<pid>/status` `RssAnon`/`VmRSS`).
pub fn process_memory_kb(pid: u32) -> Option<(u64, u64)> {
    unsafe {
        let h = if pid == std::process::id() { GetCurrentProcess() } else { OpenProcess(0x1000 | 0x0010, 0, pid) };
        if h == 0 {
            return None;
        }
        let mut c: ProcessMemoryCountersEx = std::mem::zeroed();
        c.cb = std::mem::size_of::<ProcessMemoryCountersEx>() as u32;
        let ok = K32GetProcessMemoryInfo(h, &mut c, c.cb) != 0;
        if pid != std::process::id() {
            CloseHandle(h);
        }
        ok.then(|| ((c.private_usage / 1024) as u64, (c.working_set / 1024) as u64))
    }
}

/// Thread count of `pid` (replaces `/proc/<pid>/status` `Threads:`).
pub fn process_threads(pid: u32) -> Option<u32> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(2, 0);
        if snap == -1 {
            return None;
        }
        let mut e: Entry = std::mem::zeroed();
        e.size = std::mem::size_of::<Entry>() as u32;
        let mut more = Process32FirstW(snap, &mut e);
        let mut found = None;
        while more != 0 {
            if e.pid == pid {
                found = Some(e.threads);
                break;
            }
            more = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
        found
    }
}

/// Full executable path of `pid` (for foreground agent detection / process inspection).
pub fn process_image_name(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(0x1000, 0, pid);
        if h == 0 {
            return None;
        }
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0;
        CloseHandle(h);
        ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// Whether `path` resides on a local (non-network) drive (replaces `/proc/self/mountinfo` check).
pub fn is_local_drive(path: &Path) -> bool {
    let s = path.to_string_lossy();
    let trimmed = s.strip_prefix(r"\\?\").unwrap_or(&s);
    if trimmed.starts_with(r"\\") || trimmed.starts_with("UNC\\") {
        return false;
    }
    let bytes = trimmed.as_bytes();
    if bytes.len() < 2 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' {
        return false;
    }
    let root: Vec<u16> = format!("{}:\\", bytes[0] as char).encode_utf16().chain([0]).collect();
    let kind = unsafe { GetDriveTypeW(root.as_ptr()) };
    matches!(kind, 2 | 3 | 6) // DRIVE_REMOVABLE | DRIVE_FIXED | DRIVE_RAMDISK (not DRIVE_REMOTE=4)
}

/// Opens a validated `http://` or `https://` URL in the person's default Windows browser without invoking cmd.exe.
pub fn open_url(url: &str) -> Result<(), &'static str> {
    let wide = |s: &str| OsStr::new(s).encode_wide().chain([0]).collect::<Vec<u16>>();
    let op = wide("open");
    let target = wide(url);
    let r = unsafe { ShellExecuteW(0, op.as_ptr(), target.as_ptr(), std::ptr::null(), std::ptr::null(), 1) };
    if r > 32 { Ok(()) } else { Err("option_unavailable") }
}

/// `(pid, parent, exe_name)` of every running process.
pub fn processes() -> Vec<(u32, u32, String)> {
    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(2, 0);
        if snap == -1 {
            return out;
        }
        let mut e: Entry = std::mem::zeroed();
        e.size = std::mem::size_of::<Entry>() as u32;
        let mut more = Process32FirstW(snap, &mut e);
        while more != 0 {
            let n = e.exe.iter().position(|c| *c == 0).unwrap_or(260);
            out.push((e.pid, e.parent, String::from_utf16_lossy(&e.exe[..n])));
            more = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
    }
    out
}

fn end(pid: u32) -> bool {
    unsafe {
        let h = OpenProcess(1, 0, pid);
        h != 0 && {
            let ok = TerminateProcess(h, 137) != 0;
            CloseHandle(h);
            ok
        }
    }
}

#[no_mangle]
pub extern "C" fn kill(pid: i32, sig: i32) -> i32 {
    let one = pid.unsigned_abs();
    if sig == 0 {
        return if start_time(one).is_some() { 0 } else { -1 };
    }
    if sig == 18 || sig == 19 {
        return 0;
    }
    let mut list = vec![one];
    if pid < 0 {
        let all = processes();
        let mut i = 0;
        while i < list.len() {
            let p = list[i];
            list.extend(all.iter().filter(|(c, parent, _)| *parent == p && *c != p && *c != 0).map(|x| x.0).filter(|c| !list.contains(c)).collect::<Vec<_>>());
            i += 1;
        }
    }
    if list.into_iter().map(end).fold(false, |a, b| a | b) { 0 } else { -1 }
}

#[no_mangle]
pub unsafe extern "C" fn waitpid(pid: i32, status: *mut i32, _options: i32) -> i32 {
    let held = {
        let mut l = HELD.lock().unwrap();
        l.iter().position(|x| x.0 == pid as u32).map(|i| l.remove(i).1)
    };
    let h = held.unwrap_or_else(|| OpenProcess(0x0010_0000 | 0x1000, 0, pid as u32));
    if h == 0 {
        return -1;
    }
    WaitForSingleObject(h, u32::MAX);
    let mut code = 0;
    GetExitCodeProcess(h, &mut code);
    CloseHandle(h);
    *status = ((code & 0xff) << 8) as i32;
    pid
}

#[no_mangle]
pub unsafe extern "C" fn flock(fd: i32, op: i32) -> i32 {
    let mut o = Overlapped { a: 0, b: 0, lo: 0, hi: 0x4000_0000, ev: 0 };
    if op & 8 != 0 {
        return UnlockFileEx(fd as H, 0, 1, 0, &mut o) - 1;
    }
    LockFileEx(fd as H, (op & 2) as u32 | u32::from(op & 4 != 0), 0, 1, 0, &mut o) - 1
}

#[no_mangle]
pub unsafe extern "C" fn mmap(_: *mut u8, len: usize, _: i32, _: i32, fd: i32, offset: i64) -> *mut u8 {
    let m = CreateFileMappingW(fd as H, std::ptr::null(), 2, 0, 0, std::ptr::null());
    if m == 0 {
        return -1isize as *mut u8;
    }
    let p = MapViewOfFile(m, 4, (offset >> 32) as u32, offset as u32, len);
    CloseHandle(m);
    if p.is_null() { -1isize as *mut u8 } else { p }
}

#[no_mangle]
pub unsafe extern "C" fn munmap(p: *mut u8, _: usize) -> i32 {
    UnmapViewOfFile(p) - 1
}
#[no_mangle]
pub extern "C" fn madvise(_: *mut u8, _: usize, _: i32) -> i32 { 0 }
#[no_mangle]
pub unsafe extern "C" fn mincore(_: *mut u8, len: usize, v: *mut u8) -> i32 {
    std::ptr::write_bytes(v, 1, len.div_ceil(4096));
    0
}
#[no_mangle]
pub extern "C" fn sysconf(name: i32) -> i64 {
    match name {
        30 => 4096,
        2 => 100,
        84 => unsafe { GetActiveProcessorCount(0xffff) as i64 },
        _ => -1,
    }
}
#[repr(C)]
pub struct Tm {
    f: [i32; 9],
    gmtoff: i64,
    zone: *const c_char,
}
#[no_mangle]
pub unsafe extern "C" fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm {
    if _localtime64_s(&mut (*out).f, t) != 0 {
        return std::ptr::null_mut();
    }
    let mut f = (*out).f;
    (*out).gmtoff = _mkgmtime64(&mut f) - *t;
    (*out).zone = std::ptr::null();
    out
}
macro_rules! says { ($($n:ident = $v:expr),*) => { $( #[no_mangle] pub extern "C" fn $n() -> i64 { $v } )* } }
says!(
    getuid = 1000, geteuid = 1000, getpgrp = 0, prctl = 0, setpriority = 0, nice = 0,
    posix_fadvise = 0, fcntl = 0, setrlimit = -1, getrlimit = -1, statvfs = -1,
    memfd_create = -1, pipe = -1, inotify_init1 = -1, inotify_add_watch = -1,
    syscall = -1, setsid = 0, poll = -1
);

/// The user of a process: the bytes of `TOKEN_USER`, whose first word points at the user's SID within them.
pub(crate) fn user_of(process: H) -> Option<Vec<u64>> {
    unsafe {
        let mut t = 0;
        if OpenProcessToken(process, 8, &mut t) == 0 {
            return None;
        }
        let (mut buf, mut got) = (vec![0u64; 32], 0);
        let ok = GetTokenInformation(t, 1, buf.as_mut_ptr().cast(), 256, &mut got) != 0;
        CloseHandle(t);
        ok.then_some(buf)
    }
}

/// The program at the other end of the local socket `fd` runs as the user of this one. Whatever the system does not answer is a no.
pub fn peer_is_mine(fd: i32) -> bool {
    if wine_trial() {
        return true;
    }
    unsafe {
        let (mut pid, mut got) = (0u32, 0u32);
        if WSAIoctl(fd as usize, 0x5800_0100, std::ptr::null(), 0, (&mut pid as *mut u32).cast(), 4, &mut got, std::ptr::null_mut(), std::ptr::null_mut()) != 0 {
            return false; // SIO_AF_UNIX_GETPEERPID
        }
        let p = OpenProcess(0x1000, 0, pid);
        if p == 0 {
            return false;
        }
        let (theirs, mine) = (user_of(p), user_of(GetCurrentProcess()));
        CloseHandle(p);
        matches!((theirs, mine), (Some(a), Some(b)) if EqualSid(a[0] as *const c_void, b[0] as *const c_void) != 0)
    }
}

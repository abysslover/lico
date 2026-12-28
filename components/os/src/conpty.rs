//! A terminal of Windows (ConPTY): its two pipes, its size, and the program in it.
#![allow(clippy::all)]
use crate::sys::{CloseHandle, H};
use std::ffi::{c_void, OsStr, OsString};
use std::fs::File;
use std::io;
use std::os::windows::{ffi::OsStrExt, io::FromRawHandle};
use std::sync::Mutex;
#[repr(C)] #[derive(Clone, Copy)] struct Coord { x: i16, y: i16 }
#[repr(C)] struct Startup { cb: u32, r: [usize; 3], n: [u32; 8], w: [u16; 2], p: usize, h: [H; 3], list: *mut c_void }
#[repr(C)] struct Info { process: H, thread: H, pid: u32, tid: u32 }
#[link(name = "kernel32")]
extern "system" {
    fn CreatePipe(r: *mut H, w: *mut H, a: *const c_void, size: u32) -> i32;
    fn CreatePseudoConsole(size: Coord, i: H, o: H, flags: u32, out: *mut H) -> i32;
    fn ResizePseudoConsole(h: H, size: Coord) -> i32;
    fn ClosePseudoConsole(h: H);
    fn GetStdHandle(n: u32) -> H;
    fn SetStdHandle(n: u32, h: H) -> i32;
    fn InitializeProcThreadAttributeList(l: *mut c_void, n: u32, f: u32, size: *mut usize) -> i32;
    fn UpdateProcThreadAttribute(l: *mut c_void, f: u32, attr: usize, v: *const c_void, size: usize, p: *mut c_void, r: *mut usize) -> i32;
    fn CreateProcessW(app: *const u16, line: *mut u16, a: *const c_void, b: *const c_void, inherit: i32, flags: u32, env: *const c_void, dir: *const u16, s: *const Startup, i: *mut Info) -> i32;
}
pub struct Console { h: Mutex<Option<H>> }
fn hr(code: i32) -> io::Result<()> { if code < 0 { Err(io::Error::from_raw_os_error(code & 0xffff)) } else { Ok(()) } }
fn ok(b: i32) -> io::Result<()> { if b == 0 { Err(io::Error::last_os_error()) } else { Ok(()) } }
/// The console, the end to write keys to, the end to read the screen from.
pub fn open(cols: u16, rows: u16) -> io::Result<(Console, File, File)> {
    unsafe {
        let (mut ir, mut iw, mut or, mut ow, mut h) = (0, 0, 0, 0, 0);
        ok(CreatePipe(&mut ir, &mut iw, std::ptr::null(), 0))?;
        ok(CreatePipe(&mut or, &mut ow, std::ptr::null(), 1 << 16))?;
        let made = hr(CreatePseudoConsole(Coord { x: cols as i16, y: rows as i16 }, ir, ow, 0, &mut h));
        CloseHandle(ir); CloseHandle(ow);
        let (keys, screen) = (File::from_raw_handle(iw as _), File::from_raw_handle(or as _));
        made?;
        Ok((Console { h: Mutex::new(Some(h)) }, keys, screen))
    }
}
fn wide(s: &OsStr) -> Vec<u16> { s.encode_wide().chain([0]).collect() }
fn quoted(line: &mut Vec<u16>, arg: &OsStr) {
    let text = arg.to_string_lossy();
    if !line.is_empty() { line.push(32); }
    if !text.is_empty() && !text.contains([' ', '\t', '"']) { return line.extend(arg.encode_wide()); }
    let mut out = String::from("\""); let mut slashes = 0;
    for c in text.chars() {
        match c { '\\' => slashes += 1, '"' => { out.push_str(&"\\".repeat(slashes * 2 + 1)); slashes = 0; out.push(c); continue } _ => { out.push_str(&"\\".repeat(slashes)); slashes = 0; } }
        if c != '\\' { out.push(c); }
    }
    out.push_str(&"\\".repeat(slashes * 2)); out.push('"');
    line.extend(out.encode_utf16());
}
impl Console {
    pub fn resize(&self, cols: u16, rows: u16) -> io::Result<()> { match *self.h.lock().unwrap() { Some(h) => hr(unsafe { ResizePseudoConsole(h, Coord { x: cols as i16, y: rows as i16 }) }), None => Ok(()) } }
    /// Ends the console; the reader of its screen comes to the end.
    pub fn close(&self) { let h = self.h.lock().unwrap().take(); if let Some(h) = h { unsafe { ClosePseudoConsole(h) } } }
    /// Starts what `command` says in the console. The names Windows itself needs are given with those of the command.
    pub fn spawn(&self, command: &std::process::Command) -> io::Result<u32> {
        let console = self.h.lock().unwrap().ok_or(io::ErrorKind::BrokenPipe)?;
        let mut line = Vec::new();
        quoted(&mut line, command.get_program());
        for a in command.get_args() { quoted(&mut line, a); }
        if crate::sys::wine_trial() {
            let asked = String::from_utf16_lossy(&line); // wine gives a new program no handles of its console: they are opened by name
            line = format!("cmd.exe /c \"{asked} <CONIN$ >CONOUT$ 2>CONOUT$\"").encode_utf16().collect();
        }
        line.push(0);
        let mut env: std::collections::BTreeMap<String, (OsString, OsString)> = std::env::vars_os().filter(|(k, _)| !k.to_string_lossy().starts_with("LICO")).map(|(k, v)| (k.to_string_lossy().to_uppercase(), (k, v))).collect();
        for (k, v) in command.get_envs() { let key = k.to_string_lossy().to_uppercase(); match v { Some(v) => { env.insert(key, (k.into(), v.into())); } None => { env.remove(&key); } } }
        let mut block: Vec<u16> = Vec::new();
        for (k, v) in env.values() { block.extend(k.encode_wide()); block.push(61); block.extend(v.encode_wide()); block.push(0); }
        block.push(0);
        let dir = command.get_current_dir().map(|d| wide(d.as_os_str()));
        unsafe {
            let mut size = 0; InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &mut size);
            let mut list = vec![0u64; size.div_ceil(8)]; let l = list.as_mut_ptr().cast();
            ok(InitializeProcThreadAttributeList(l, 1, 0, &mut size))?;
            ok(UpdateProcThreadAttribute(l, 0, 0x0002_0016, console as *const c_void, 8, std::ptr::null_mut(), std::ptr::null_mut()))?;
            let mut s: Startup = std::mem::zeroed(); s.cb = std::mem::size_of::<Startup>() as u32; s.list = l; if !crate::sys::wine_trial() { s.n[7] = 0x100; s.h = [-1; 3]; } // USESTDHANDLES with none: the console's own are taken
            let mut i: Info = std::mem::zeroed();
            let trial = crate::sys::wine_trial(); // wine hands the standard handles of this process on although none is asked for
            let kept = [-10i32, -11, -12].map(|n| (n as u32, GetStdHandle(n as u32)));
            if trial { for (n, _) in kept { SetStdHandle(n, 0); } }
            let made = ok(CreateProcessW(std::ptr::null(), line.as_mut_ptr(), std::ptr::null(), std::ptr::null(), 0, 0x0008_0000 | 0x400, block.as_ptr().cast(), dir.as_ref().map_or(std::ptr::null(), |d| d.as_ptr()), &s, &mut i));
            if trial { for (n, h) in kept { SetStdHandle(n, h); } }
            made?;
            crate::sys::hold(i.pid);
            CloseHandle(i.process); CloseHandle(i.thread);
            Ok(i.pid)
        }
    }
}
impl Drop for Console { fn drop(&mut self) { self.close() } }

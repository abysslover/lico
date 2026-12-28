//! The names of std for Unix with what Windows has for them (experiment).
#![allow(clippy::all)]
pub mod fd {
    use std::os::windows::io::{AsRawHandle, AsRawSocket, FromRawHandle, FromRawSocket, IntoRawHandle, IntoRawSocket, OwnedHandle, OwnedSocket};
    /// A handle or a socket as a number: both keep to 32 bits in Windows, for programs of both widths.
    pub type RawFd = i32;
    pub trait AsRawFd { fn as_raw_fd(&self) -> RawFd; }
    pub trait FromRawFd { unsafe fn from_raw_fd(fd: RawFd) -> Self; }
    pub trait IntoRawFd { fn into_raw_fd(self) -> RawFd; }
    #[derive(Debug)]
    pub enum OwnedFd { File(OwnedHandle), Socket(OwnedSocket) }
    #[derive(Debug, Clone, Copy)]
    pub struct BorrowedFd<'a>(#[allow(dead_code)] RawFd, std::marker::PhantomData<&'a ()>);
    pub trait AsFd { fn as_fd(&self) -> BorrowedFd<'_>; }
    #[link(name = "ws2_32")]
    extern "system" { fn getsockopt(s: usize, level: i32, name: i32, v: *mut i32, len: *mut i32) -> i32; }
    fn is_socket(fd: RawFd) -> bool { let (mut v, mut l) = (0, 4); super::unix::net::ready(); unsafe { getsockopt(fd as usize, 0xffff, 0x1008, &mut v, &mut l) == 0 } }
    impl OwnedFd {
        pub fn try_clone(&self) -> std::io::Result<OwnedFd> { Ok(match self { OwnedFd::File(h) => OwnedFd::File(h.try_clone()?), OwnedFd::Socket(s) => OwnedFd::Socket(s.try_clone()?) }) }
        fn handle(self) -> OwnedHandle { match self { OwnedFd::File(h) => h, OwnedFd::Socket(s) => unsafe { OwnedHandle::from_raw_handle(s.into_raw_socket() as _) } } }
        fn socket(self) -> OwnedSocket { match self { OwnedFd::Socket(s) => s, OwnedFd::File(h) => unsafe { OwnedSocket::from_raw_socket(h.into_raw_handle() as _) } } }
    }
    impl AsRawFd for OwnedFd { fn as_raw_fd(&self) -> RawFd { match self { OwnedFd::File(h) => h.as_raw_handle() as isize as i32, OwnedFd::Socket(s) => s.as_raw_socket() as i32 } } }
    impl FromRawFd for OwnedFd { unsafe fn from_raw_fd(fd: RawFd) -> Self { if is_socket(fd) { OwnedFd::Socket(OwnedSocket::from_raw_socket(fd as _)) } else { OwnedFd::File(OwnedHandle::from_raw_handle(fd as isize as _)) } } }
    impl IntoRawFd for OwnedFd { fn into_raw_fd(self) -> RawFd { match self { OwnedFd::File(h) => h.into_raw_handle() as isize as i32, OwnedFd::Socket(s) => s.into_raw_socket() as i32 } } }
    macro_rules! handles { ($($t:ty),*) => { $(
        impl AsRawFd for $t { fn as_raw_fd(&self) -> RawFd { self.as_raw_handle() as isize as i32 } }
        impl From<$t> for OwnedFd { fn from(x: $t) -> Self { OwnedFd::File(x.into()) } }
        impl From<OwnedFd> for $t { fn from(x: OwnedFd) -> Self { x.handle().into() } }
    )* } }
    handles!(std::fs::File, std::process::ChildStdin, std::process::ChildStdout, std::process::ChildStderr, std::io::PipeReader, std::io::PipeWriter);
    impl From<OwnedFd> for std::process::Stdio { fn from(x: OwnedFd) -> Self { x.handle().into() } }
    impl FromRawFd for std::fs::File { unsafe fn from_raw_fd(fd: RawFd) -> Self { std::fs::File::from_raw_handle(fd as isize as _) } }
    impl IntoRawFd for std::fs::File { fn into_raw_fd(self) -> RawFd { self.into_raw_handle() as isize as i32 } }
    macro_rules! sockets { ($($t:ty),*) => { $(
        impl AsRawFd for $t { fn as_raw_fd(&self) -> RawFd { self.as_raw_socket() as i32 } }
        impl FromRawFd for $t { unsafe fn from_raw_fd(fd: RawFd) -> Self { <$t>::from_raw_socket(fd as _) } }
        impl IntoRawFd for $t { fn into_raw_fd(self) -> RawFd { self.into_raw_socket() as i32 } }
        impl From<$t> for OwnedFd { fn from(x: $t) -> Self { OwnedFd::Socket(x.into()) } }
        impl From<OwnedFd> for $t { fn from(x: OwnedFd) -> Self { x.socket().into() } }
    )* } }
    sockets!(std::net::TcpStream, std::net::TcpListener);
    macro_rules! ours { ($($t:ident),*) => { $(
        impl AsRawFd for super::unix::net::$t { fn as_raw_fd(&self) -> RawFd { self.0.as_raw_fd() } }
        impl FromRawFd for super::unix::net::$t { unsafe fn from_raw_fd(fd: RawFd) -> Self { Self(FromRawFd::from_raw_fd(fd)) } }
        impl IntoRawFd for super::unix::net::$t { fn into_raw_fd(self) -> RawFd { self.0.into_raw_fd() } }
        impl From<super::unix::net::$t> for OwnedFd { fn from(x: super::unix::net::$t) -> Self { x.0.into() } }
        impl From<OwnedFd> for super::unix::net::$t { fn from(x: OwnedFd) -> Self { Self(x.into()) } }
    )* } }
    ours!(UnixStream, UnixListener);
    impl AsRawFd for std::io::Stdin { fn as_raw_fd(&self) -> RawFd { self.as_raw_handle() as isize as i32 } }
    impl AsRawFd for std::io::Stdout { fn as_raw_fd(&self) -> RawFd { self.as_raw_handle() as isize as i32 } }
    impl AsRawFd for std::io::Stderr { fn as_raw_fd(&self) -> RawFd { self.as_raw_handle() as isize as i32 } }
    impl<T: AsRawFd> AsRawFd for std::sync::Arc<T> { fn as_raw_fd(&self) -> RawFd { (**self).as_raw_fd() } }
    impl<T: AsRawFd> AsFd for T { fn as_fd(&self) -> BorrowedFd<'_> { BorrowedFd(self.as_raw_fd(), std::marker::PhantomData) } }
}
pub mod linux {
    pub mod net {
        pub trait SocketAddrExt: Sized {
            fn from_abstract_name<N: AsRef<[u8]>>(name: N) -> std::io::Result<Self>;
            fn as_abstract_name(&self) -> Option<&[u8]>;
        }
        impl SocketAddrExt for crate::unix::net::SocketAddr {
            fn from_abstract_name<N: AsRef<[u8]>>(name: N) -> std::io::Result<Self> {
                let dir = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| std::env::temp_dir().into())).join("by_name");
                std::fs::create_dir_all(&dir)?;
                let said: String = name.as_ref().iter().map(|b| if b.is_ascii_alphanumeric() || *b == b'-' { *b as char } else { '_' }).collect();
                Self::from_pathname(dir.join(said))
            }
            fn as_abstract_name(&self) -> Option<&[u8]> { None }
        }
    }
    pub mod fs { pub use crate::unix::fs::MetadataExt; }
}
pub mod unix {
    pub mod io { pub use super::super::fd::*; }
    pub mod ffi {
        use std::ffi::{OsStr, OsString};
        pub trait OsStrExt { fn from_bytes(b: &[u8]) -> &Self; fn as_bytes(&self) -> &[u8]; }
        impl OsStrExt for OsStr {
            fn from_bytes(b: &[u8]) -> &Self { OsStr::new(std::str::from_utf8(b).unwrap_or("\u{fffd}")) }
            fn as_bytes(&self) -> &[u8] { self.as_encoded_bytes() }
        }
        pub trait OsStringExt { fn from_vec(b: Vec<u8>) -> Self; fn into_vec(self) -> Vec<u8>; }
        impl OsStringExt for OsString {
            fn from_vec(b: Vec<u8>) -> Self { String::from_utf8_lossy(&b).into_owned().into() }
            fn into_vec(self) -> Vec<u8> { self.into_encoded_bytes() }
        }
    }
    pub mod process {
        use std::process::{Command, ExitStatus};
        pub trait CommandExt {
            unsafe fn pre_exec<F: FnMut() -> std::io::Result<()> + Send + Sync + 'static>(&mut self, f: F) -> &mut Command;
            fn exec(&mut self) -> std::io::Error;
            fn process_group(&mut self, pgroup: i32) -> &mut Command;
            fn arg0<S: AsRef<std::ffi::OsStr>>(&mut self, arg: S) -> &mut Command;
        }
        impl CommandExt for Command {
            unsafe fn pre_exec<F: FnMut() -> std::io::Result<()> + Send + Sync + 'static>(&mut self, _: F) -> &mut Command { apart(self) }
            fn exec(&mut self) -> std::io::Error { match self.status() { Ok(s) => std::process::exit(s.code().unwrap_or(1)), Err(e) => e } }
            fn process_group(&mut self, _: i32) -> &mut Command { apart(self) }
            fn arg0<S: AsRef<std::ffi::OsStr>>(&mut self, _: S) -> &mut Command { self }
        }
        pub trait ExitStatusExt { fn signal(&self) -> Option<i32>; fn from_raw(raw: i32) -> Self; }
        impl ExitStatusExt for ExitStatus { fn signal(&self) -> Option<i32> { None } fn from_raw(raw: i32) -> Self { std::os::windows::process::ExitStatusExt::from_raw((raw >> 8) as u32) } }
        /// A group of its own, and no console window.
        fn apart(c: &mut Command) -> &mut Command { std::os::windows::process::CommandExt::creation_flags(c, 0x0800_0200) }
    }
    pub mod fs {
        use std::fs::{DirBuilder, File, FileType, Metadata, OpenOptions, Permissions};
        use std::io;
        pub fn symlink<P: AsRef<std::path::Path>, Q: AsRef<std::path::Path>>(to: P, at: Q) -> io::Result<()> { if to.as_ref().is_dir() { std::os::windows::fs::symlink_dir(to, at) } else { std::os::windows::fs::symlink_file(to, at) } }
        pub trait OpenOptionsExt { fn mode(&mut self, m: u32) -> &mut Self; fn custom_flags(&mut self, f: i32) -> &mut Self; }
        impl OpenOptionsExt for OpenOptions { fn mode(&mut self, _: u32) -> &mut Self { self } fn custom_flags(&mut self, f: i32) -> &mut Self { std::os::windows::fs::OpenOptionsExt::custom_flags(self, 0x0200_0000 | if f & 0o400000 != 0 { 0x0020_0000 } else { 0 }) } }
        pub trait DirBuilderExt { fn mode(&mut self, m: u32) -> &mut Self; }
        impl DirBuilderExt for DirBuilder { fn mode(&mut self, _: u32) -> &mut Self { self } }
        pub trait PermissionsExt { fn mode(&self) -> u32; fn set_mode(&mut self, m: u32); fn from_mode(m: u32) -> Self; }
        impl PermissionsExt for Permissions {
            fn mode(&self) -> u32 { if self.readonly() { 0o500 } else { 0o700 } }
            fn set_mode(&mut self, _: u32) {}
            fn from_mode(_: u32) -> Self { let mut p = std::env::current_exe().and_then(std::fs::metadata).expect("this program").permissions(); p.set_readonly(false); p }
        }
        macro_rules! meta { ($($n:ident: $t:ty = $f:expr),*) => {
            pub trait MetadataExt { $( fn $n(&self) -> $t; )* }
            impl MetadataExt for Metadata { $( fn $n(&self) -> $t { let f: fn(&Metadata) -> $t = $f; f(self) } )* }
        } }
        use std::os::windows::fs::MetadataExt as Win;
        fn secs(t: u64) -> i64 { (t / 10_000_000) as i64 - 11_644_473_600 }
        fn nanos(t: u64) -> i64 { (t % 10_000_000 * 100) as i64 }
        meta!(dev: u64 = |_| 1, ino: u64 = |m| Win::creation_time(m), mode: u32 = |m| if m.is_dir() { 0o040700 } else if m.is_symlink() { 0o120700 } else { 0o100700 }, nlink: u64 = |_| 1, uid: u32 = |_| 1000, gid: u32 = |_| 1000,
            rdev: u64 = |_| 0, size: u64 = |m| m.len(), atime: i64 = |m| secs(Win::last_access_time(m)), atime_nsec: i64 = |m| nanos(Win::last_access_time(m)), mtime: i64 = |m| secs(Win::last_write_time(m)),
            mtime_nsec: i64 = |m| nanos(Win::last_write_time(m)), ctime: i64 = |m| secs(Win::last_write_time(m)), ctime_nsec: i64 = |m| nanos(Win::last_write_time(m)), blksize: u64 = |_| 4096, blocks: u64 = |m| m.len().div_ceil(512));
        pub trait FileExt {
            fn read_at(&self, b: &mut [u8], o: u64) -> io::Result<usize>;
            fn read_exact_at(&self, b: &mut [u8], o: u64) -> io::Result<()>;
            fn write_at(&self, b: &[u8], o: u64) -> io::Result<usize>;
            fn write_all_at(&self, b: &[u8], o: u64) -> io::Result<()>;
        }
        impl FileExt for File {
            fn read_at(&self, b: &mut [u8], o: u64) -> io::Result<usize> { std::os::windows::fs::FileExt::seek_read(self, b, o) }
            fn read_exact_at(&self, mut b: &mut [u8], mut o: u64) -> io::Result<()> { while !b.is_empty() { let n = self.read_at(b, o)?; if n == 0 { return Err(io::ErrorKind::UnexpectedEof.into()); } b = &mut b[n..]; o += n as u64; } Ok(()) }
            fn write_at(&self, b: &[u8], o: u64) -> io::Result<usize> { std::os::windows::fs::FileExt::seek_write(self, b, o) }
            fn write_all_at(&self, mut b: &[u8], mut o: u64) -> io::Result<()> { while !b.is_empty() { let n = self.write_at(b, o)?; b = &b[n..]; o += n as u64; } Ok(()) }
        }
        pub trait FileTypeExt { fn is_socket(&self) -> bool; fn is_fifo(&self) -> bool; fn is_block_device(&self) -> bool; fn is_char_device(&self) -> bool; }
        impl FileTypeExt for FileType { fn is_socket(&self) -> bool { false } fn is_fifo(&self) -> bool { false } fn is_block_device(&self) -> bool { false } fn is_char_device(&self) -> bool { false } }
    }
    pub mod net {
        use std::io::{self, Read, Write};
        use std::net::{TcpListener, TcpStream};
        use std::os::windows::io::{AsRawSocket, FromRawSocket};
        use std::path::{Path, PathBuf};
        use std::time::Duration;
        #[derive(Debug, Clone)] pub struct SocketAddr(Option<PathBuf>);
        /// The stream of std over a local socket: reading, writing, times and closing are the same for every kind of socket.
        #[derive(Debug)] pub struct UnixStream(pub(crate) TcpStream);
        #[derive(Debug)] pub struct UnixListener(pub(crate) TcpListener);
        #[derive(Debug)] pub struct Incoming<'a>(&'a UnixListener);
        #[repr(C)] struct Name { family: u16, path: [u8; 108] }
        #[link(name = "ws2_32")]
        extern "system" {
            fn WSAStartup(v: u16, d: *mut [u64; 64]) -> i32;
            fn WSASocketW(af: i32, kind: i32, proto: i32, info: *const u8, group: u32, flags: u32) -> usize;
            fn bind(s: usize, n: *const Name, len: i32) -> i32;
            fn connect(s: usize, n: *const Name, len: i32) -> i32;
            fn listen(s: usize, n: i32) -> i32;
            fn accept(s: usize, n: *mut Name, len: *mut i32) -> usize;
        }
        pub fn ready() { static ONE: std::sync::Once = std::sync::Once::new(); ONE.call_once(|| unsafe { WSAStartup(0x0202, &mut [0; 64]); }); }
        fn socket() -> io::Result<usize> { ready(); let s = unsafe { WSASocketW(1, 1, 0, std::ptr::null(), 0, 0x81) }; if s == usize::MAX { Err(io::Error::last_os_error()) } else { Ok(s) } }
        /// ONLY for a trial under wine 9 (debug builds only), which has no local sockets: a loopback port, whose number stands in the file. Never in a release build.
        fn wine() -> bool { crate::sys::wine_trial() }
        fn zero(r: i32) -> io::Result<()> { if r == 0 { Ok(()) } else { Err(io::Error::last_os_error()) } }
        impl SocketAddr {
            pub fn from_pathname<P: AsRef<Path>>(p: P) -> io::Result<Self> { Ok(SocketAddr(Some(p.as_ref().into()))) }
            pub fn as_pathname(&self) -> Option<&Path> { self.0.as_deref() }
            pub fn is_unnamed(&self) -> bool { self.0.is_none() }
            fn name(&self) -> io::Result<Name> {
                let text = self.0.as_ref().and_then(|p| p.to_str()).ok_or(io::ErrorKind::InvalidInput)?.as_bytes();
                let mut n = Name { family: 1, path: [0; 108] };
                n.path.get_mut(..text.len()).filter(|_| text.len() < 108).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "the path of the socket is too long"))?.copy_from_slice(text);
                Ok(n)
            }
        }
        fn waits(r: io::Result<usize>) -> io::Result<usize> { r.map_err(|e| if e.kind() == io::ErrorKind::TimedOut { io::ErrorKind::WouldBlock.into() } else { e }) }
        impl UnixStream {
            pub fn connect<P: AsRef<Path>>(p: P) -> io::Result<Self> { Self::connect_addr(&SocketAddr::from_pathname(p)?) }
            pub fn connect_addr(a: &SocketAddr) -> io::Result<Self> { if wine() { let port = std::fs::read_to_string(a.as_pathname().ok_or(io::ErrorKind::InvalidInput)?)?.parse::<u16>().map_err(io::Error::other)?; return TcpStream::connect(("127.0.0.1", port)).map(UnixStream); } let n = a.name()?; let s = UnixStream(unsafe { TcpStream::from_raw_socket(socket()? as _) }); zero(unsafe { connect(s.0.as_raw_socket() as usize, &n, 110) })?; Ok(s) }
            pub fn pair() -> io::Result<(Self, Self)> {
                static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                let p = std::env::temp_dir().join(format!("lico-pair-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
                let l = UnixListener::bind(&p)?; let a = Self::connect(&p); let b = l.accept(); let _ = std::fs::remove_file(&p); Ok((a?, b?.0))
            }
            pub fn try_clone(&self) -> io::Result<Self> { self.0.try_clone().map(UnixStream) }
            pub fn set_read_timeout(&self, t: Option<Duration>) -> io::Result<()> { self.0.set_read_timeout(t) }
            pub fn set_write_timeout(&self, t: Option<Duration>) -> io::Result<()> { self.0.set_write_timeout(t) }
            pub fn read_timeout(&self) -> io::Result<Option<Duration>> { self.0.read_timeout() }
            pub fn set_nonblocking(&self, on: bool) -> io::Result<()> { self.0.set_nonblocking(on) }
            pub fn shutdown(&self, how: std::net::Shutdown) -> io::Result<()> { self.0.shutdown(how) }
            pub fn peer_addr(&self) -> io::Result<SocketAddr> { Ok(SocketAddr(None)) }
            pub fn local_addr(&self) -> io::Result<SocketAddr> { Ok(SocketAddr(None)) }
            pub fn take_error(&self) -> io::Result<Option<io::Error>> { self.0.take_error() }
        }
        impl UnixListener {
            pub fn bind<P: AsRef<Path>>(p: P) -> io::Result<Self> { Self::bind_addr(&SocketAddr::from_pathname(p)?) }
            pub fn bind_addr(a: &SocketAddr) -> io::Result<Self> { if wine() { let l = TcpListener::bind(("127.0.0.1", 0))?; std::fs::write(a.as_pathname().ok_or(io::ErrorKind::InvalidInput)?, l.local_addr()?.port().to_string())?; return Ok(UnixListener(l)); } let n = a.name()?; let l = UnixListener(unsafe { TcpListener::from_raw_socket(socket()? as _) }); let s = l.0.as_raw_socket() as usize; zero(unsafe { bind(s, &n, 110) })?; zero(unsafe { listen(s, 128) })?; Ok(l) }
            pub fn accept(&self) -> io::Result<(UnixStream, SocketAddr)> { let s = unsafe { accept(self.0.as_raw_socket() as usize, std::ptr::null_mut(), std::ptr::null_mut()) }; if s == usize::MAX { return Err(io::Error::last_os_error()); } Ok((UnixStream(unsafe { TcpStream::from_raw_socket(s as _) }), SocketAddr(None))) }
            pub fn incoming(&self) -> Incoming<'_> { Incoming(self) }
            pub fn set_nonblocking(&self, on: bool) -> io::Result<()> { self.0.set_nonblocking(on) }
            pub fn local_addr(&self) -> io::Result<SocketAddr> { Ok(SocketAddr(None)) }
            pub fn try_clone(&self) -> io::Result<Self> { self.0.try_clone().map(UnixListener) }
        }
        impl Iterator for Incoming<'_> { type Item = io::Result<UnixStream>; fn next(&mut self) -> Option<Self::Item> { Some(self.0.accept().map(|s| s.0)) } }
        impl Read for UnixStream {
            fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
                match (&self.0).read(b) {
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => Err(e),
                    other => waits(other),
                }
            }
        }
        impl Write for UnixStream { fn write(&mut self, b: &[u8]) -> io::Result<usize> { waits((&self.0).write(b)) } fn flush(&mut self) -> io::Result<()> { Ok(()) } }
        impl Read for &UnixStream {
            fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
                match (&self.0).read(b) {
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => Err(e),
                    other => waits(other),
                }
            }
        }
        impl Write for &UnixStream { fn write(&mut self, b: &[u8]) -> io::Result<usize> { waits((&self.0).write(b)) } fn flush(&mut self) -> io::Result<()> { Ok(()) } }
        impl From<UnixStream> for std::process::Stdio { fn from(s: UnixStream) -> Self { super::super::fd::OwnedFd::from(s).into() } }
    }
}

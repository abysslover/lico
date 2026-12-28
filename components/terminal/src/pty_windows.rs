//! The terminal of Windows (ConPTY) with the shape of `pty.rs` (experiment).
use std::fs::File;
use std::io::{self, Read, Write};
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

#[derive(Debug, PartialEq)]
pub enum ReadResult { Data(usize), #[allow(dead_code)] Wait, End }
#[derive(Debug, PartialEq)]
pub enum WriteError { #[allow(dead_code)] Timeout, Closed }
pub struct Master { console: lico_os::conpty::Console, keys: Mutex<File>, screen: File }
pub struct Started(u32);
impl Started { pub fn id(&self) -> u32 { self.0 } }

pub fn open_pair(cols: u16, rows: u16) -> io::Result<(Master, ())> {
    let (console, keys, screen) = lico_os::conpty::open(cols, rows)?;
    Ok((Master { console, keys: Mutex::new(keys), screen }, ()))
}
impl Master {
    pub fn adopt(_: i32) -> Option<Master> { None }
    pub fn number(&self) -> i32 { -1 }
    pub fn set_size(&self, cols: u16, rows: u16) -> io::Result<()> { self.console.resize(cols, rows) }
    pub fn foreground_group(&self) -> Option<i32> { None }
    /// The read itself waits: the console's screen ends when the console is closed.
    pub fn wait_readable(&self, _: i32) -> bool { true }
    pub fn read(&self, buf: &mut [u8]) -> ReadResult { match (&self.screen).read(buf) { Ok(0) | Err(_) => ReadResult::End, Ok(n) => ReadResult::Data(n) } }
    pub fn write(&self, bytes: &[u8], _: Duration) -> Result<(), WriteError> { self.keys.lock().unwrap_or_else(|e| e.into_inner()).write_all(bytes).map_err(|_| WriteError::Closed) }
    pub fn close(&self) { self.console.close() }
    pub fn start(&self, command: &Command) -> io::Result<Started> { let pid = self.console.spawn(command)?; lico_procs::note_provider(pid); Ok(Started(pid)) }
}

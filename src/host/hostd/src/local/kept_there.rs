//! The record of a Local LLM conversation whose work is done on another computer (M30-P01). It is kept in the home of that computer,
//! `<state>/lico/kept/local/<session>.jsonl`, and this module is the place the component `lico-local` writes it through (`lico_convo::Store`), over the one
//! connection that holds it (`lico_ssh::ssh_record`).
//!
//! A record that an earlier Lico kept on this computer (`registry/local/<session>.jsonl`) is moved there at the first start: copied, compared with what the other
//! computer reads back from its own disk (SHA-256), and only then removed here. A copy that cannot be compared changes nothing here.
//!
//! A connection that ended is made again at the next thing to write, once. The record must then be as this conversation left it (the same length; a line whose
//! answer never came is cut off again), or nothing more is written to it: another Lico wrote it since.
//!
//! When a session is deleted its record there goes too, on a thread of its own: nobody waits for another computer to answer. A computer that cannot be reached
//! then keeps the record, and the host says so in its own log.

use lico_convo::{Error, Store, MAX_FILE_BYTES};
use lico_ssh::ssh_record::{self, Found, Held};
use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::core::Shared;
use crate::session::Session;

/// The kind of the record: the folder `kept/local` there, as `registry/local` here.
const KIND: &str = "local";
/// The bytes of one request while an earlier record is copied there.
const PIECE: usize = 256 * 1024;
/// How long the removal of a record waits for the session's own connection to let go of it.
const REMOVAL_WAIT_SECS: u64 = 30;
/// The same wait when a start that made the record did not become a session.
const DISCARD_WAIT_SECS: u64 = 5;

/// The record there, held for one session.
pub(super) struct Kept {
    shared: Arc<Shared>,
    host: String,
    name: String,
    /// None after the connection ended; the next thing to write makes it again.
    held: Option<Held>,
    /// What the record held when it was opened, until the component takes it.
    first: Option<(Vec<u8>, bool)>,
    /// The bytes known to be in the record.
    len: u64,
    /// The bytes of an add whose answer never came: they are at the end of the record there, or they are not.
    doubt: Option<Vec<u8>>,
}

/// What `open` gives.
pub(super) struct Opened {
    pub kept: Kept,
    /// This start made the record and moved nothing into it: if the start does not become a session, the record is not left there (`discard`).
    pub fresh: bool,
    /// What the person is told, when something was done besides opening the record.
    pub notes: Vec<String>,
}

/// Holds the record of the session `id` in the home of `host`, and brings an earlier record of it from this computer there.
pub(super) fn open(shared: &Arc<Shared>, host: &str, id: &str) -> Result<Opened, &'static str> {
    let Found { mut held, mut bytes, created } = ssh_record::hold(shared, host, KIND, id, MAX_FILE_BYTES)?;
    let here = shared.cfg.registry_dir.join(KIND).join(format!("{id}.jsonl"));
    let (mut fresh, mut notes) = (created, Vec::new());
    match earlier(&here) {
        Earlier::None => {}
        Earlier::Unreadable => notes.push(format!("[an earlier record of this conversation on this computer cannot be read, and was left as it is; the conversation is kept on {host}]")),
        // nothing in it, or the other computer holds all of it already (a move that was stopped before its last step)
        Earlier::Bytes(old) if bytes.starts_with(&old) => forget(&here),
        Earlier::Bytes(old) if old.starts_with(&bytes) => {
            if let Err(code) = copy_rest(&mut held, &old, bytes.len()) {
                let _ = held.cut(bytes.len() as u64);
                drop(held);
                if created {
                    discard(shared, host, id);
                }
                return Err(code);
            }
            forget(&here);
            notes.push(format!("[the record of this conversation was moved to {host}, where its work is done]"));
            (bytes, fresh) = (old, false);
        }
        Earlier::Bytes(_) => notes.push(format!("[an earlier record of this conversation on this computer is not the one kept on {host}, and was left as it is]")),
    }
    let len = bytes.len() as u64;
    let kept = Kept { shared: shared.clone(), host: host.to_string(), name: id.to_string(), held: Some(held), first: Some((bytes, fresh)), len, doubt: None };
    Ok(Opened { kept, fresh, notes })
}

enum Earlier {
    None,
    Unreadable,
    Bytes(Vec<u8>),
}

/// The record an earlier Lico kept on this computer.
fn earlier(path: &Path) -> Earlier {
    match std::fs::symlink_metadata(path) {
        Err(_) => Earlier::None,
        Ok(seen) if !seen.is_file() || seen.len() > MAX_FILE_BYTES => Earlier::Unreadable,
        Ok(_) => std::fs::read(path).map_or(Earlier::Unreadable, Earlier::Bytes),
    }
}

/// Adds `old[from..]` to the record there and compares what the other computer then reads from its disk with `old`.
fn copy_rest(held: &mut Held, old: &[u8], from: usize) -> Result<(), &'static str> {
    for piece in old[from..].chunks(PIECE) {
        held.add(piece)?;
    }
    if held.sha256()? == lico_archive::sha256::hex_of(old) {
        Ok(())
    } else {
        Err("remote_failed")
    }
}

/// The record here is removed: every byte of it is in the record there.
fn forget(here: &Path) {
    if let Err(e) = std::fs::remove_file(here) {
        eprintln!("lico-host: the earlier record {} was moved and could not be removed: {e}", here.display());
    }
}

/// A start made the record there and did not become a session: the record is not left behind.
pub(super) fn discard(shared: &Shared, host: &str, id: &str) {
    if let Err(code) = ssh_record::remove(shared, host, KIND, id, DISCARD_WAIT_SECS) {
        eprintln!("lico-host: the new record of {id} on {host} was not removed: {code}");
    }
}

/// A start that could not open the record there: the line for the person (none when the computer simply does not answer) and the protocol's word.
pub(super) fn refusal(host: &str, code: &'static str) -> (Option<String>, &'static str) {
    let (why, word) = match code {
        "remote_python_missing" => return (Some(format!("[{host} has no python3, which Lico needs to keep the conversation there]")), code),
        "record_refused" => ("the folder or the file is open to others, or is not a plain file", "record_unreadable"),
        "record_held" => ("another Lico has this conversation open, or the connection to it was just lost (try again in a minute)", code),
        "record_full" => ("it is full", "too_large"),
        "remote_full" => ("the disk there is full", code),
        "remote_failed" => ("that computer could not open it", code),
        _ => return (None, code),
    };
    (Some(format!("[the conversation record on {host} cannot be opened: {why}]")), word)
}

/// What the other computer refused with, as the record's own errors.
fn error_of(code: &str) -> Error {
    match code {
        "record_full" => Error::Full,
        "record_held" => Error::Held,
        "record_refused" => Error::NotOwnerOnly,
        "remote_full" => Error::NoRoom,
        _ => Error::Away,
    }
}

impl Kept {
    /// The record is held: over the connection it had, or over a new one, and then it holds exactly `len` bytes again.
    fn connected(&mut self) -> Result<&mut Held, Error> {
        if self.held.is_none() {
            let Found { mut held, bytes, created } = ssh_record::hold(&self.shared, &self.host, KIND, &self.name, MAX_FILE_BYTES).map_err(error_of)?;
            let there = bytes.len() as u64;
            let doubted = self.doubt.as_deref().is_some_and(|line| there == self.len + line.len() as u64 && bytes.ends_with(line));
            if doubted {
                held.cut(self.len).map_err(error_of)?;
            } else if there != self.len {
                drop(held);
                if created {
                    discard(&self.shared, &self.host, &self.name);
                }
                return Err(Error::Changed);
            }
            self.doubt = None;
            self.held = Some(held);
        }
        self.held.as_mut().ok_or(Error::Away)
    }
}

impl Store for Kept {
    fn load(&mut self) -> Result<(Vec<u8>, bool), Error> {
        self.first.take().ok_or(Error::Away)
    }

    fn cut(&mut self, len: u64) -> Result<(), Error> {
        let known = self.len;
        let held = self.connected()?;
        // the other computer cuts a line it could not write whole by itself, so only a shorter length is asked for
        if len < known {
            held.cut(len).map_err(error_of)?;
            self.len = len;
        }
        Ok(())
    }

    fn add(&mut self, bytes: &[u8]) -> Result<(), Error> {
        for _ in 0..2 {
            match self.connected()?.add(bytes) {
                Ok(()) => {
                    self.len += bytes.len() as u64;
                    return Ok(());
                }
                // no answer: the connection is over, and the bytes are there or they are not; a new connection finds out
                Err("ssh_unreachable") => (self.held, self.doubt) = (None, Some(bytes.to_vec())),
                Err(code) => return Err(error_of(code)),
            }
        }
        Err(Error::Away)
    }
}

/// The sessions that are asked to go and whose record is on another computer: the session and the computer (from `leaving` to `left`).
static LEAVING: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// A session is about to be closed or deleted: where its record is, when that is another computer.
pub(crate) fn leaving(s: &Session) {
    let host = s.settings.target.as_ref().and_then(|t| t.ssh_host.clone());
    let mut all = LEAVING.lock().unwrap();
    all.retain(|(id, _)| *id != s.id);
    if let Some(host) = host {
        all.push((s.id.clone(), host));
    }
}

/// The session was deleted: its record on the other computer goes too. The removal waits there until the session's own connection lets go of the record.
pub(crate) fn left(shared: &Shared, session: &str) {
    let host = {
        let mut all = LEAVING.lock().unwrap();
        all.iter().position(|(id, _)| id == session).map(|at| all.swap_remove(at).1)
    };
    let Some(host) = host else { return };
    let told = |code: &str| eprintln!("lico-host: the record of {session} on {host} was not removed: {code}");
    match ssh_record::removal(shared, &host, KIND, session, REMOVAL_WAIT_SECS) {
        Ok(removal) => {
            let (session, host) = (session.to_string(), host.clone());
            let run = move || {
                if let Err(code) = removal.run() {
                    eprintln!("lico-host: the record of {session} on {host} was not removed: {code}");
                }
            };
            if std::thread::Builder::new().name("kept-record-removal".into()).spawn(run).is_err() {
                told("busy");
            }
        }
        Err(code) => told(code),
    }
}

#[cfg(test)]
#[path = "kept_there_tests.rs"]
mod tests;

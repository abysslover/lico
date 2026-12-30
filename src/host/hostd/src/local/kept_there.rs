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
//! Beside the record the host keeps a small note (`<name>.about`, written at each start): the title, the model server of that computer, the model and the folder, and no
//! other word of the conversation. With it a conversation is opened again by its name alone (M30-P02): from its card in the Chats tab, by a Lico that has no session of
//! it. Such a session holds the record under the name it was given, never makes one, and shows what the record held. A session that made its own record is told its
//! name too once it is there, so that a record deleted from elsewhere is said to be gone and the conversation does not silently begin again empty.
//!
//! No file of this computer holds a line of such a conversation (the owner's answer of 2026-12-23): the lines its tab shows are kept in the memory of the host
//! (`Session::lines_in_memory`), and after a restart of the host the next start shows the conversation again from the record there, whole and with the time of each
//! saying. A log that an earlier Lico kept of it on this computer goes at the first start that read the record there with the conversation in it; its lines stay on
//! the screen from memory.
//!
//! When a session is deleted its record there goes too, for every Lico that opened the conversation, on a thread of its own. Before that, and only for a session that
//! is not running here (one that runs holds its record itself), the other computer is asked whether a session of another Lico holds the record now (M30-P10): one
//! that is held is not deleted (`record_held`, the session stays as it was), and when that computer cannot say within 5 s the session is deleted here, the answer
//! of the deletion says that the record stays there (`kept_there`), and nothing is removed there after it.

use lico_convo::{Error, Store, MAX_FILE_BYTES};
use lico_driver::Target;
use lico_ssh::ssh_record::{self, Found, Held, NOTE_MAX};
use serde_json::{json, Map, Value};
use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::core::Shared;
use crate::session::{Session, State};

/// The kind of the record: the folder `kept/local` there, as `registry/local` here.
const KIND: &str = "local";
/// The bytes of one request while an earlier record is copied there.
const PIECE: usize = 256 * 1024;
/// How long the removal of a record waits for the session's own connection to let go of it.
const REMOVAL_WAIT_SECS: u64 = 30;
/// The same wait when a start that made the record did not become a session.
const DISCARD_WAIT_SECS: u64 = 5;
/// What the question before a deletion waits for the other computer at the most (the window that asked for the deletion waits 8 s for the host), and how long of
/// it for a holder to let go: a session of this computer that was closed a moment ago still holds its record until its connection has ended.
const HELD_SECS: u64 = 5;
const HELD_WAIT_SECS: u64 = 2;
/// The most characters of the title in the note beside a record.
const TITLE_MAX: usize = 200;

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
    /// An earlier record of this conversation on this computer was left as it is (it cannot be read, or it is not the one kept there): the lines this computer
    /// keeps of the conversation stay too.
    pub left_here: bool,
}

/// Holds the record `name` in the home of `host` and writes the note `about` beside it. A session's own record (`existing` false, the name is the session's number) is
/// made when it is not there, and an earlier record of it on this computer is brought there; a record a session was given by its name (`existing`) must be there.
pub(super) fn open(shared: &Arc<Shared>, host: &str, name: &str, existing: bool, about: &[u8]) -> Result<Opened, &'static str> {
    if existing {
        let Found { mut held, bytes, .. } = ssh_record::hold_existing(shared, host, KIND, name, MAX_FILE_BYTES)?;
        told(&mut held, about, name, host);
        let len = bytes.len() as u64;
        return Ok(Opened { kept: Kept { shared: shared.clone(), host: host.to_string(), name: name.to_string(), held: Some(held), first: Some((bytes, false)), len, doubt: None }, fresh: false, notes: Vec::new(), left_here: false });
    }
    let (id, Found { mut held, mut bytes, created }) = (name, ssh_record::hold(shared, host, KIND, name, MAX_FILE_BYTES)?);
    let here = shared.cfg.registry_dir.join(KIND).join(format!("{id}.jsonl"));
    let (mut fresh, mut notes, mut left_here) = (created, Vec::new(), false);
    match earlier(&here) {
        Earlier::None => {}
        Earlier::Unreadable => {
            left_here = true;
            notes.push(format!("[an earlier record of this conversation on this computer cannot be read, and was left as it is; the conversation is kept on {host}]"));
        }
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
        Earlier::Bytes(_) => {
            left_here = true;
            notes.push(format!("[an earlier record of this conversation on this computer is not the one kept on {host}, and was left as it is]"));
        }
    }
    told(&mut held, about, id, host);
    let len = bytes.len() as u64;
    let kept = Kept { shared: shared.clone(), host: host.to_string(), name: id.to_string(), held: Some(held), first: Some((bytes, fresh)), len, doubt: None };
    Ok(Opened { kept, fresh, notes, left_here })
}

/// A session found after a restart of the host. When its conversation is kept on another computer and no file of this computer holds a line of it, its lines are kept
/// in memory from now on, and the tab says where the conversation is until it is looked at (`looked_at`) or a start shows it from the record there. A log that an
/// earlier Lico kept (`clean` false: or what a restart set aside of one) stays until a start read the record.
fn recovered(s: &mut Session, clean: bool) {
    let Some(host) = s.settings.target.as_ref().and_then(|t| t.ssh_host.clone()).filter(|_| lico_driver::local_kind(s.provider)) else { return };
    if !clean || s.last_seq() >= 0 {
        return;
    }
    s.lines_in_memory();
    s.unshown = true;
    if s.codex_thread.is_some() || s.auto_title.is_some() {
        crate::program::of_kind("codex").note(s, &format!("[this conversation is kept on {host}: what was said is read from there when this tab is opened]"));
    }
}

/// What a look read, as a place of the record component: read once; the cut of an unfinished end (its holder may be writing it) happens to the copy in memory.
struct Read(Option<Vec<u8>>);

impl Store for Read {
    fn load(&mut self) -> Result<(Vec<u8>, bool), Error> {
        Ok((self.0.take().unwrap_or_default(), false))
    }

    fn cut(&mut self, _len: u64) -> Result<(), Error> {
        Ok(())
    }

    fn add(&mut self, _bytes: &[u8]) -> Result<(), Error> {
        Ok(())
    }
}

/// The tab of `session` is looked at (M30-P06). When its conversation is kept on another computer and is not on the screen (the host was started again since), the
/// record is read there on a thread of its own and shown, whole and with its times, before the person types anything. The record is not held for it: the
/// conversation can be opened from another computer meanwhile, and a start that later finds more in the record shows the rest. One look at a time. A look that
/// fails says why once; the next look tries again and says nothing more, and typing or Ctrl+R shows the conversation as before. A session that was told no name of
/// a record there and has none there is one of an earlier Lico: its record is still on this computer and is shown from here (the next start moves it), and when
/// there is none here either the look says nothing, since the start makes the record.
fn looked_at(shared: &Arc<Shared>, session: &Arc<Mutex<Session>>, s: &mut Session) {
    if !s.unshown || s.looked.busy || s.purged {
        return;
    }
    let Some(host) = s.settings.target.as_ref().and_then(|t| t.ssh_host.clone()).filter(|_| lico_driver::local_kind(s.provider)) else { return };
    s.looked.busy = true;
    let (shared, session, told, name) = (shared.clone(), session.clone(), s.codex_thread.is_some(), s.codex_thread.clone().unwrap_or_else(|| s.id.clone()));
    let look = move || {
        let bytes = match ssh_record::look(&shared, &host, KIND, &name, MAX_FILE_BYTES) {
            Err("record_not_found") if !told => match earlier(&shared.cfg.registry_dir.join(KIND).join(format!("{name}.jsonl"))) {
                Earlier::Bytes(old) => Ok(Some(old)),
                _ => Ok(None),
            },
            other => other.map(Some),
        };
        let read = bytes.and_then(|bytes| bytes.map(|bytes| lico_convo::Convo::open_in(Box::new(Read(Some(bytes)))).map_err(|_| "record_refused")).transpose());
        let mut s = session.lock().unwrap();
        s.looked.busy = false;
        if s.purged || !s.unshown {
            return; // a start showed the conversation meanwhile
        }
        match read {
            Ok(None) => {}
            Ok(Some((convo, _))) => {
                let turns = super::turns_of(convo.messages(), convo.times());
                if !turns.is_empty() {
                    crate::chats::show_whole(&mut s, &name, &turns);
                }
                (s.unshown, s.looked.shown, s.looked.failed) = (false, Some(convo.messages().len()), false);
            }
            Err(code) if !s.looked.failed => {
                s.looked.failed = true;
                let line = refusal(&host, code).0.unwrap_or_else(|| format!("[{host} does not answer: what was said is shown when the conversation goes on (type, or press Ctrl+R)]"));
                crate::program::of_kind("codex").note(&mut s, &line);
            }
            Err(_) => {}
        }
    };
    if std::thread::Builder::new().name("kept-look".into()).spawn(look).is_err() {
        s.looked.busy = false;
    }
}

/// The note is written beside the held record. One that cannot be written is said in the host's own log and stops nothing: the record is what is kept.
fn told(held: &mut Held, about: &[u8], name: &str, host: &str) {
    if let Err(code) = held.note(about) {
        eprintln!("lico-host: the note beside the record of {name} on {host} was not written: {code}");
    }
}

/// The note beside a record: what a Lico needs to open the conversation again (the model server of that computer, the model, the folder), and its title. No other word
/// of the conversation, and no key. A note that would be too long is written without its title.
pub(super) fn about(target: &Target, title: Option<&str>, cwd: Option<&str>) -> Vec<u8> {
    let mut note = json!({"v": 1, "endpoint": target.addr.to_string(), "api": target.api.word(), "model": target.model});
    let more = [
        ("context_tokens", (target.context_tokens > 0).then(|| Value::from(target.context_tokens))),
        ("cwd", cwd.map(Value::from)),
        ("vision", target.vision.map(Value::from)),
        ("effort", target.effort.clone().map(Value::from)),
        ("enable_thinking", target.enable_thinking.map(Value::from)),
        ("response_format", target.response_format.clone().map(Value::from)),
    ];
    for (key, value) in more {
        if let Some(value) = value {
            note[key] = value;
        }
    }
    let plain = note.to_string().into_bytes();
    if let Some(title) = title.map(str::trim).filter(|t| !t.is_empty()) {
        note["title"] = json!(title.chars().take(TITLE_MAX).collect::<String>());
        let titled = note.to_string().into_bytes();
        if titled.len() <= NOTE_MAX {
            return titled;
        }
    }
    plain
}

/// A `session.create` that names a conversation kept on another computer (`ssh_host`, `resume_id`) and no model server: the request, completed with what the note beside
/// the record there says (the model server, the model, the folder, the title), where the request does not say it itself. Every other request is not this part's
/// (`None`). What the note says is trusted no more than a request: the hub that asked checks the completed request as it checks any (`ipc::completed_create`), and
/// one it does not take is a record of a `record_format` this Lico cannot open by its name alone. A record that is not there is `record_not_found`.
fn completed(shared: &Shared, request: &Map<String, Value>) -> Option<Result<Map<String, Value>, &'static str>> {
    let word = |key: &str| request.get(key).and_then(Value::as_str).filter(|v| !v.is_empty());
    let (Some(_), Some(host), Some(name), false) = (word("kind").filter(|k| lico_driver::local_kind(k)), word("ssh_host"), word("resume_id"), request.contains_key("endpoint")) else {
        return None;
    };
    Some(completed_from(shared, request, host, name))
}

fn completed_from(shared: &Shared, request: &Map<String, Value>, host: &str, name: &str) -> Result<Map<String, Value>, &'static str> {
    if !crate::settings_record::valid_ssh_host(host) {
        return Err("bad_request");
    }
    let kept = lico_ssh::ssh_kept::one_of(shared, host, KIND, name).map_err(|code| refusal(host, code).1)?.ok_or("record_not_found")?;
    let about = kept.about.unwrap_or_default();
    let mut whole = request.clone();
    for (key, said) in [("endpoint", "endpoint"), ("api", "api"), ("model", "model"), ("context_tokens", "context_tokens"), ("vision", "vision"), ("effort", "effort"), ("enable_thinking", "enable_thinking"), ("response_format", "response_format"), ("cwd", "cwd"), ("name", "title")] {
        // a title that is no name a session may have is left out: the conversation is opened without it
        let said = about.get(said).filter(|v| !v.is_null() && (key != "name" || v.as_str().is_some_and(crate::wire::valid_name)));
        if let (false, Some(value)) = (whole.contains_key(key), said) {
            whole.insert(key.to_string(), value.clone());
        }
    }
    Ok(whole)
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
        "remote_unsupported" => return (Some(format!("[{host} cannot run the small program that keeps the conversation there (Linux on Intel, AMD or ARM)]")), code),
        "record_refused" => ("the folder or the file is open to others, or is not a plain file", "record_unreadable"),
        "record_held" => ("another Lico has this conversation open, or the connection to it was just lost (try again in a minute)", code),
        "record_full" => ("it is full", "too_large"),
        "record_not_found" => return (Some(format!("[the conversation kept on {host} is no longer there: it was deleted from another Lico, or that computer keeps its files in another place now]")), code),
        "remote_full" => ("the disk there is full", code),
        "folder_missing" => ("the home folder there is missing (is its disk mounted?)", code),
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

/// The sessions that are asked to go and whose record is on another computer: the session, the computer and the name of the record (from `leaving` to `left`).
static LEAVING: Mutex<Vec<(String, String, String)>> = Mutex::new(Vec::new());

/// The name of the record of a session that works on another computer: the one it was given or told (`provider_session`), else its own number.
pub(super) fn record_name(s: &Session) -> String {
    s.codex_thread.clone().unwrap_or_else(|| s.id.clone())
}

/// A session is about to be closed or deleted: where its record is, when that is another computer.
fn leaving(s: &Session) {
    let host = s.settings.target.as_ref().and_then(|t| t.ssh_host.clone());
    let mut all = LEAVING.lock().unwrap();
    all.retain(|(id, _, _)| *id != s.id);
    if let Some(host) = host {
        all.push((s.id.clone(), host, record_name(s)));
    }
}

/// The sessions whose record stays on its computer, as the answer of their deletion said: nothing is removed there after it.
static STAYS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// A session is about to be deleted (no lock is held), and its record on another computer would go with it. One that is not running here is asked about there: a record
/// that a session of another Lico holds now refuses the deletion, and a computer that cannot say is named in the answer, with the record left where it is.
fn asked_before_purge(shared: &Shared, session: &Mutex<Session>) -> Result<Option<(&'static str, Value)>, &'static str> {
    let (id, host, name) = {
        let s = session.lock().unwrap();
        STAYS.lock().unwrap().retain(|id| *id != s.id); // a deletion that was asked for before and did not happen said nothing that still holds
        let Some(host) = s.settings.target.as_ref().and_then(|t| t.ssh_host.clone()) else { return Ok(None) };
        if s.state == State::Running {
            return Ok(None); // its own connection holds the record: no other can
        }
        (s.id.clone(), host, record_name(&s))
    };
    match ssh_record::held(shared, &host, KIND, &name, HELD_WAIT_SECS, HELD_SECS) {
        Ok(false) | Err("record_not_found") => Ok(None),
        Ok(true) => Err("record_held"),
        Err(code) => {
            STAYS.lock().unwrap().push(id);
            Ok(Some(("kept_there", json!({"ssh_host": host, "error": code}))))
        }
    }
}

/// The session was deleted: its record on the other computer goes too. The removal waits there until the session's own connection lets go of the record.
fn left(shared: &Shared, session: &str) {
    let found = {
        let mut all = LEAVING.lock().unwrap();
        all.iter().position(|(id, _, _)| id == session).map(|at| all.swap_remove(at))
    };
    let stays = {
        let mut all = STAYS.lock().unwrap();
        all.iter().position(|id| id == session).map(|at| all.swap_remove(at)).is_some()
    };
    let Some((_, host, name)) = found else { return };
    if stays {
        return; // the person was told that it stays there: it is not removed behind that word when the computer answers again
    }
    let told = |code: &str| eprintln!("lico-host: the record {name} of {session} on {host} was not removed: {code}");
    match ssh_record::removal(shared, &host, KIND, &name, REMOVAL_WAIT_SECS) {
        Ok(removal) => {
            let (session, host, name) = (session.to_string(), host.clone(), name.clone());
            let run = move || {
                if let Err(code) = removal.run() {
                    eprintln!("lico-host: the record {name} of {session} on {host} was not removed: {code}");
                }
            };
            if std::thread::Builder::new().name("kept-record-removal".into()).spawn(run).is_err() {
                told("busy");
            }
        }
        Err(code) => told(code),
    }
}

/// What the record kept on another computer takes of the life of a session, as a part of the host (`hooks`). The adapter registers it itself (`local::register`), so
/// no module of the host names the adapter for it (M30-P08): the kernel and the hubs say what happened, and this part answers for the sessions that are its own.
pub(super) struct KeptRecord;

impl crate::hooks::Part for KeptRecord {
    fn check_removal(&self, _: &Shared, s: &Session, _: Option<&str>, _: bool) -> Result<bool, &'static str> {
        leaving(s); // where the record is: the session itself is gone when `removed` is said
        Ok(false)
    }

    fn before_purge(&self, shared: &Arc<Shared>, session: &Arc<Mutex<Session>>) -> Result<Option<(&'static str, Value)>, &'static str> {
        asked_before_purge(shared, session)
    }

    fn removed(&self, shared: &Shared, session: &str, _: bool) {
        left(shared, session);
    }

    fn recovered(&self, s: &mut Session, clean: bool) {
        recovered(s, clean);
    }

    fn looked_at(&self, shared: &Arc<Shared>, session: &Arc<Mutex<Session>>, s: &mut Session) {
        looked_at(shared, session, s);
    }

    fn complete_create(&self, shared: &Shared, request: &Map<String, Value>) -> Option<Result<Map<String, Value>, &'static str>> {
        completed(shared, request)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/local/kept_there_tests.rs"]
mod tests;

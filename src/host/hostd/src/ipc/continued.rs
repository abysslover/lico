//! `session.continue` (M25-P19): a conversation goes on in a new session of another program, from Lico's own record of it.
//!
//! The person asks (the window, the command line, the protocol; no tool of an agent does: the set an agent holds is not touched). The host reads the source session's own record, which
//! it keeps whole, and makes it one file (`continuation::build`); it creates a **new** session of the other program with the same name and folder; it stores the file in that session's
//! own handoff folder and sends the first input as the person's, which names the old session's number, the file and the person's last request and asks the first answer to begin with
//! the one-time code that is inside the file. A thread then watches the new session's record once: when the program's first words begin with the code the record gets the line
//! `[continued yes]`, when they begin otherwise `[continued no]`; no line is written when the turn failed or nothing came within the wait (no verdict is made up). The host says what it saw,
//! never "understood". `again` sends the same to the session a continuation made, with a new file and a new code, for the person who saw `Not read`.
//!
//! Read at the size of a file: the newest part of the record is kept (`FILE_CAP`), the file says how much older was left out. At most `READERS` records are read at once and at most `WATCHERS`
//! sessions are waited for; the links (which new session came from which old one) are kept in memory only, so a restart of the host forgets which sessions may be sent again.

use serde_json::json;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::continuation::{self, Head, Times, Verdict};
use crate::core::{self, Reply, Shared};
use crate::session::{obj, Origin, State};
use crate::transfer;

/// The most of the record put in the file: the newest part, as the text the window shows it.
const FILE_CAP: usize = 8 << 20;
/// The most raw bytes read for it: records fold (a run of tool lines is one line), so more is read than is kept.
const RAW_CAP: usize = crate::contexts_before::RAW_CAP;
/// Records read at a time, newest page first.
const PAGE: i64 = 1000;
/// Reads of a record at once, and sessions waited for at once.
const READERS: usize = 2;
const WATCHERS: usize = 16;
/// How long a first answer is waited for, and how often the new session's record is looked at.
const WAIT: Duration = Duration::from_secs(15 * 60);
const TICK: Duration = Duration::from_millis(250);
/// The most the watcher keeps of the new session's own words while it waits for the first answer.
const WATCH_BYTES: usize = 4 << 20;
/// Which new sessions came from which old ones, newest last, so that a continuation can be sent again.
const MAX_LINKS: usize = 64;

static READING: AtomicUsize = AtomicUsize::new(0);
static WATCHING: AtomicUsize = AtomicUsize::new(0);
static LINKS: Mutex<Vec<Link>> = Mutex::new(Vec::new());

struct Link {
    new: String,
    from: String,
    kind: &'static str,
}

/// What the request needs of the source session, taken in one look.
pub(super) struct Source {
    pub(super) id: String,
    pub(super) label: String,
    pub(super) provider: &'static str,
    pub(super) folder: Option<String>,
    /// Where the file of the conversation is kept (M33-P30).
    pub(super) project: Option<PathBuf>,
    pub(super) name: Option<String>,
    pub(super) mode: &'static str,
    pub(super) oldest: i64,
    pub(super) last: i64,
    view: crate::session::LogView,
}

fn program(kind: &str) -> Option<&'static str> {
    ["claude", "codex", "agy"].into_iter().find(|p| *p == kind)
}

pub(super) fn source_of(shared: &Shared, id: &str) -> Result<Source, &'static str> {
    let found = core::find(shared, id).ok_or("unknown_session")?;
    let s = found.lock().unwrap();
    if s.purged {
        return Err("unknown_session");
    }
    let provider = program(s.provider).or((s.provider == "local").then_some("local")).ok_or("option_unavailable")?; // a terminal, the browser: nothing of theirs is continued
    Ok(Source {
        id: s.id.clone(),
        label: transfer::session_label(&s),
        provider,
        folder: s.settings.cwd.clone(),
        project: transfer::project_of(&s),
        name: s.settings.name.clone(),
        mode: s.mode,
        oldest: s.oldest(),
        last: s.last_seq(),
        view: s.log_view(),
    })
}

/// The records of the source, newest page first until the raw bound, oldest first in the answer. The first sequence read comes with them.
pub(super) fn read_records(source: &Source) -> Result<(Vec<(i64, Vec<u8>)>, i64), &'static str> {
    let _reading = transfer::take(&READING, READERS).ok_or("busy")?;
    let floor = source.oldest.max(0);
    let (mut pages, mut bytes, mut until) = (Vec::new(), 0usize, source.last + 1);
    while until > floor && bytes < RAW_CAP {
        let from = (until - PAGE).max(floor);
        let page = source.view.read(from, until, PAGE as usize).map_err(|_| "busy")?;
        bytes += page.iter().map(|r| r.1.len()).sum::<usize>();
        pages.push(page);
        until = from;
    }
    Ok((pages.into_iter().rev().flatten().collect(), until.max(floor)))
}

/// The recorded and the estimated times of the sequences `first..=last` of a session, paged as the `stamps` request is (at most `MAX_REPLY` runs a call).
pub(super) fn times_of(shared: &Shared, id: &str, first: i64, last: i64) -> Result<(Vec<(i64, u64)>, Vec<(i64, u64)>), &'static str> {
    let found = core::find(shared, id).ok_or("unknown_session")?;
    let (mut runs, mut approx): (BTreeMap<i64, u64>, BTreeMap<i64, u64>) = (BTreeMap::new(), BTreeMap::new());
    let mut from = first;
    for _ in 0..1000 {
        let answer = found.lock().unwrap().stamps(from, last + 1);
        let full = answer.runs.len() + answer.approx.len() >= crate::stamps::MAX_REPLY;
        let reached = answer.runs.iter().chain(answer.approx.iter()).map(|r| r.0).max();
        runs.extend(answer.runs);
        approx.extend(answer.approx);
        match reached {
            Some(at) if full && at + 1 > from => from = at + 1,
            _ => break,
        }
    }
    Ok((runs.into_iter().collect(), approx.into_iter().collect()))
}

/// The new session this request sends again to, when it asked for that: one this host made from `source` for `kind` and that still exists.
fn claimed(shared: &Shared, again: &str, source: &str, kind: &'static str) -> Result<String, &'static str> {
    let linked = LINKS.lock().unwrap().iter().any(|l| l.new == again && l.from == source && l.kind == kind);
    if !linked {
        return Err("bad_request");
    }
    let found = core::find(shared, again).ok_or("unknown_session")?;
    let s = found.lock().unwrap();
    if s.purged {
        return Err("unknown_session");
    }
    match s.state {
        State::Disconnected => Err("session_disconnected"),
        State::Exited => Err("session_exited"),
        State::Running => Ok(s.id.clone()),
    }
}

/// A place among the sessions waited for, given back when it is dropped.
struct Waiting;

impl Waiting {
    fn take() -> Option<Waiting> {
        WATCHING.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| (n < WATCHERS).then_some(n + 1)).ok().map(|_| Waiting)
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        WATCHING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Wait for the first answer of session `id` and write what the host saw into its record, once. `cursor` is the last sequence before the first input was sent.
fn watch(shared: Arc<Shared>, id: String, code: String, mut cursor: i64, place: Waiting) {
    let spawned = std::thread::Builder::new().name("continued".into()).spawn(move || {
        let _place = place;
        let (end, mut seen, mut size): (Instant, Vec<(i64, Vec<u8>)>, usize) = (Instant::now() + WAIT, Vec::new(), 0);
        while Instant::now() < end {
            std::thread::sleep(TICK);
            let Some(found) = core::find(&shared, &id) else { return };
            let mut s = found.lock().unwrap();
            if s.purged {
                return;
            }
            for record in s.window_after(cursor) {
                cursor = record.0;
                size += record.1.len();
                seen.push(record);
            }
            match continuation::verdict(&seen, &code) {
                Verdict::Waiting if size > WATCH_BYTES => return,
                Verdict::Waiting => {}
                Verdict::Yes => return s.append(b"[continued yes]".to_vec()),
                Verdict::No => return s.append(b"[continued no]".to_vec()),
                Verdict::Failed => return,
            }
        }
    });
    if let Err(error) = spawned {
        eprintln!("lico-host: continued: no thread to wait for the first answer ({:?})", error.kind());
    }
}

/// Continue session `source` in a new session of `kind` (or, with `again`, in the one an earlier request made).
pub(super) fn run(shared: &Arc<Shared>, source: &str, kind: &str, again: Option<&str>) -> Reply {
    let kind = program(kind).ok_or("bad_request")?;
    let from = source_of(shared, source)?;
    program(from.provider).ok_or("option_unavailable")?; // a local model's conversation goes on where the session is ended for it (`renewed.rs`)
    if from.provider == kind {
        return Err("bad_request"); // the picture screen offers the other programs only; in the same program a session is renewed (`renewed.rs`)
    }
    let target = again.map(|id| claimed(shared, id, &from.id, kind)).transpose()?;
    let place = Waiting::take().ok_or("busy")?;
    let (records, first) = read_records(&from)?;
    let (runs, approx) = times_of(shared, &from.id, first, from.last)?;
    let (code, now) = (lico_util::random::random_hex(4), crate::session::now_secs() as i64);
    let offset = lico_util::time::utc_offset(now);
    let head = Head { id: &from.id, label: &from.label, provider: from.provider, folder: from.folder.as_deref(), oldest: first.max(from.oldest), code: &code, offset, outside: false };
    let built = continuation::build(&head, &records, &Times { runs: &runs, approx: &approx }, FILE_CAP);
    drop((records, runs, approx));
    if built.shown == 0 {
        return Err("no_conversation_yet"); // nothing but the host's own notes: there is no conversation to carry on
    }
    let settings = crate::kept::Settings { cwd: from.folder.clone(), name: from.name.clone(), ..crate::kept::Settings::default() };
    deliver(shared, &head, from.project.as_deref(), built, kind, target, settings, from.mode, now, place)
}

/// The home of the program that holds a conversation: the home of the account named (an account of that program, or its own `native-...` entry), else the one the host gives the program itself.
pub(super) fn home_for(shared: &Shared, program: &str, account: Option<&str>) -> Option<PathBuf> {
    let own = |shared: &Shared| if program == "agy" { crate::records::check::default_homes().agy } else { crate::native::home(shared, program) };
    match account {
        None => own(shared),
        Some(native) if crate::native::provider_of(native) == Some(program) => own(shared),
        Some(account) => {
            let accounts = crate::accounts::of(shared).lock().unwrap();
            (accounts.get(account)?.provider == program).then(|| accounts.homes(account).map(|h| h.provider_home).filter(|h| h.is_absolute()))?
        }
    }
}

/// Continue a conversation that began outside Lico (`M25-P20`) in a new session of `kind`: the program's own record of it is read (`records`), made one file and sent as above. There is no
/// session of Lico to name and nothing is linked: it cannot be sent again. `conversation` has `program`, `id` and, when the host's own folder or title are not wanted, `account`, `folder`, `name`.
pub(super) fn outside(shared: &Arc<Shared>, conversation: &serde_json::Map<String, serde_json::Value>, kind: &str) -> Reply {
    let kind = program(kind).ok_or("bad_request")?;
    let text = |key: &str| conversation.get(key).and_then(serde_json::Value::as_str);
    let from = program(text("program").unwrap_or("")).ok_or("bad_request")?;
    if from == kind {
        return Err("bad_request"); // the picture screen offers the other programs only
    }
    let id = text("id").ok_or("bad_request")?;
    let home = home_for(shared, from, text("account")).ok_or("unknown_account")?;
    let place = Waiting::take().ok_or("busy")?;
    let found = {
        let _reading = transfer::take(&READING, READERS).ok_or("busy")?;
        lico_records::read(from, &home, id, RAW_CAP / 2).map_err(|refusal| {
            eprintln!("lico-host: continued: the conversation of {from} was not read: {}", refusal.words());
            refusal.code()
        })?
    };
    let (records, runs) = lico_records::to_records(&found);
    let (code, now) = (lico_util::random::random_hex(4), crate::session::now_secs() as i64);
    let offset = lico_util::time::utc_offset(now);
    let name = text("name").map_or_else(|| crate::records::name_of(&found), str::to_string);
    // The folder the person names is checked by the creation of the session (and refused by name); the one the record names is used only when it is still there.
    let folder = text("folder").map(str::to_string).or_else(|| found.folder.clone().filter(|f| std::path::Path::new(f).is_absolute() && std::fs::metadata(f).is_ok_and(|m| m.is_dir())));
    let head = Head { id: &found.id, label: &name, provider: found.program, folder: folder.as_deref(), oldest: i64::try_from(found.left_out).unwrap_or(i64::MAX), code: &code, offset, outside: true };
    let built = continuation::build(&head, &records, &Times { runs: &runs, approx: &[] }, FILE_CAP);
    drop((records, runs));
    if built.shown == 0 {
        return Err("no_conversation_yet");
    }
    let settings = crate::kept::Settings { cwd: folder.clone(), name: Some(name.clone()), ..crate::kept::Settings::default() };
    let project = crate::project_file::project_of(folder.as_deref(), None);
    deliver(shared, &head, project.as_deref(), built, kind, None, settings, "auto", now, place)
}

/// The new session, the file in the project of the conversation (or in the session's own handoff folder), the first input as the person's, and the thread that waits for the first answer: the part both kinds of source share.
#[allow(clippy::too_many_arguments)]
fn deliver(shared: &Arc<Shared>, head: &Head, project: Option<&std::path::Path>, built: continuation::Built, kind: &'static str, target: Option<String>, settings: crate::kept::Settings, mode: &'static str, now: i64, place: Waiting) -> Reply {
    let (new, made) = match target {
        Some(id) => (id, false),
        None => {
            let created = crate::new_session::session_create(shared, kind, 0, 0, shared.cfg.payload, None, mode, settings)?;
            (created.get("session").and_then(|v| v.as_str()).ok_or("busy")?.to_string(), true)
        }
    };
    let undo = |new: &str| {
        if made {
            if let Some(generation) = core::find(shared, new).map(|f| f.lock().unwrap().generation) {
                let _ = core::session_purge(shared, new, generation as i64);
            }
        }
    };
    let at = lico_util::time::civil(now, head.offset);
    let (date, time) = (format!("{:04}{:02}{:02}", at.year, at.month, at.day), format!("{:02}{:02}{:02}", at.hour, at.minute, at.second));
    let title = crate::project_file::title(head.label, head.label);
    let path = match crate::handoff::put(&shared.cfg.handoff_dir, &crate::handoff::Origin { project, title: &title }, &new, &date, &time, transfer::id7(head.id), "continuation", built.text.as_bytes()) {
        Ok(path) => path,
        Err(error) => {
            eprintln!("lico-host: continued: the file was not stored ({:?})", error.kind());
            undo(&new);
            return Err("busy");
        }
    };
    crate::handoff::sweep(&shared.cfg.handoff_dir, now as u64);
    let text = continuation::first_input(head, &path.to_string_lossy(), built.last_request.as_deref());
    let Some(found) = core::find(shared, &new) else { return Err("unknown_session") };
    let (cursor, generation) = {
        let s = found.lock().unwrap();
        (s.last_seq(), s.generation)
    };
    let sent = crate::input::send(shared, &new, None, &format!("c-{}", lico_util::random::random_hex(8)), &text, Origin::Person, None);
    if let Err(code) = sent {
        crate::project_file::take_back(&path);
        undo(&new);
        return Err(code);
    }
    if made && !head.outside {
        let mut links = LINKS.lock().unwrap();
        links.push(Link { new: new.clone(), from: head.id.to_string(), kind });
        let extra = links.len().saturating_sub(MAX_LINKS);
        links.drain(..extra);
    }
    watch(shared.clone(), new.clone(), head.code.to_string(), cursor, place);
    eprintln!("lico-host: continued from={} to={new} program={kind} records={} left_out={} again={} outside={}", head.id, built.shown, built.left_out, !made, head.outside);
    lico_util::heap::trim_heap();
    Ok(obj(json!({"session": new, "generation": generation, "from": head.id, "kind": kind, "path": path.to_string_lossy(), "records": built.shown, "left_out": built.left_out, "pending": true, "again": !made, "outside": head.outside})))
}

#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/ipc/continued_tests.rs"]
mod tests;

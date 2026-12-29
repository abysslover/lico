//! A conversation near its limit goes on by itself in an empty context (M33-P17, the owner's card 7: no compaction). When an answer ends and the session rests, its program is changed for a new one, and the
//! end of the conversation is kept in a file of the host; it goes with the next message, whoever writes it, so that no turn is spent on it and nothing is asked. The rules are `continuation::smooth` (pure).
//!
//! Claude Code also asks between two steps of a turn (`claude::between`, M33-P41): a long piece of work is stopped there before the program would make its conversation shorter, and goes on in the empty one.
//!
//! Nothing is lost by it: the record and the program's own file of the earlier conversation stay; a session with a question or a goal waits for its end, and one with
//! background work goes on in the program that runs, where that work and the news of its end stay (Claude and Codex, M33-P24; agy waits); the login is the same.

use std::collections::HashSet;
use std::io::{Read, Write};
use lico_os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use super::bots_ops::state_dir;
use crate::continuation::smooth;
use crate::core::{self, Shared};
use crate::session::Session;

/// The largest hand-over that is read back.
const MOST: u64 = 1 << 20;
/// The sessions whose new program did not start: not tried again by this host.
static REFUSED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// The hand-over went to the program `pid`: the end of its turn removes it, and another program of the session (it was closed before that turn, its mode was changed) is told again. On the disk, so that
/// the next build of the host knows it too. A turn of a command alone (`/context`) leaves the hand-over for the next words.
pub(super) fn given(shared: &Shared, session: &str, pid: u32) {
    if let Some(mark) = place(shared, session).map(|p| p.with_extension("given")) {
        let _ = std::fs::write(mark, pid.to_string());
    }
}

fn has(place: &Path, pid: u32) -> bool {
    std::fs::read_to_string(place.with_extension("given")).is_ok_and(|said| said == pid.to_string())
}

fn remove(place: &Path) {
    let _ = std::fs::remove_file(place);
    let _ = std::fs::remove_file(place.with_extension("given"));
}

/// Where the hand-over of `session` stands until a turn of the new conversation has ended.
pub(crate) fn place(shared: &Shared, session: &str) -> Option<PathBuf> {
    let simple = !session.is_empty() && session.bytes().all(|b| b.is_ascii_alphanumeric());
    simple.then(|| state_dir(shared).ok().map(|state| state.join("openings").join(session))).flatten()
}

fn keep(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    use lico_os::unix::fs::DirBuilderExt;
    let folder = path.parent().ok_or(std::io::ErrorKind::NotFound)?;
    match std::fs::DirBuilder::new().mode(0o700).create(folder) {
        Err(error) if error.kind() != std::io::ErrorKind::AlreadyExists => return Err(error),
        _ => {}
    }
    let next = path.with_extension("new");
    let _ = std::fs::remove_file(&next);
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&next)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    std::fs::rename(&next, path)
}

fn kept(path: &std::path::Path) -> Option<String> {
    let mut text = String::new();
    std::fs::OpenOptions::new().read(true).custom_flags(lico_util::flags::O_NOFOLLOW).open(path).ok()?.take(MOST).read_to_string(&mut text).ok()?;
    (!text.is_empty()).then_some(text)
}

/// A turn of `session` is over: the hand-over it was given is no longer needed, and a conversation that is near its limit goes on in an empty context.
pub(crate) fn turn_over(shared: &Shared, session: &str) {
    let Some(place) = place(shared, session) else { return };
    let Some(found) = core::find(shared, session) else { return };
    let pid = found.lock().unwrap().agent_pid;
    if has(&place, pid) {
        remove(&place);
        found.lock().unwrap().begins_anew = false;
    }
    if !due(shared, session, &found) {
        return;
    }
    let Some(host) = crate::notify::host() else { return };
    std::thread::spawn(move || go_on(&host, &found, &place, false)); // the thread that says the end of a turn reads the program that is to be ended
}

/// From how many tokens on the session goes on, when it holds as many with `more`, and the person lets it.
fn full(shared: &Shared, session: &str, more: u64) -> Option<u64> {
    let state = state_dir(shared).ok()?;
    let (used, window) = crate::tokens::fill(session)?;
    let point = smooth::begins_at(crate::tokens::compacts_at(session), window, crate::guard::context_limits(state).limit);
    let goes_on = used + more >= point && super::goes_on_by_itself(shared) && !REFUSED.lock().unwrap().as_ref().is_some_and(|r| r.contains(session));
    goes_on.then_some(point)
}

/// What one more step may add before the program itself would make the conversation shorter.
const ONE_STEP: u64 = 15_000;

/// Between two steps of a turn (M33-P41): whether it is to end here. `Some(false)`: near the limit, with room for one more step.
pub(crate) fn between_steps(shared: &Shared, s: &Session, more: u64) -> Option<bool> {
    full(shared, &s.id, more).filter(|point| *point >= smooth::LEAST && smooth::may_be_cut(s) && crate::hooks::refuse_input(s).is_ok())?;
    let (used, _) = crate::tokens::fill(&s.id)?;
    Some(crate::tokens::compacts_at(&s.id).is_some_and(|at| used + more + ONE_STEP >= at))
}

/// The turn was ended between two steps: its work goes on in an empty context, and when that cannot be, in the conversation it was in. The session waits for one of the two (`going_on`).
pub(crate) fn turn_cut(shared: &Shared, session: &str) {
    let (Some(place), Some(found)) = (place(shared, session), core::find(shared, session)) else { return };
    let pid = found.lock().unwrap().agent_pid;
    if has(&place, pid) {
        remove(&place);
        found.lock().unwrap().begins_anew = false;
    }
    match crate::notify::host() {
        Some(host) => drop(std::thread::spawn(move || go_on(&host, &found, &place, true))),
        None => super::renewed::goes_on_as_it_was(&found),
    }
}

fn due(shared: &Shared, session: &str, found: &Arc<Mutex<Session>>) -> bool {
    full(shared, session, 0).is_some()
        && crate::chats::helpers::at_work(session) == 0 // (the workers of a swarm and the sub-agents of agy end with the program)
        && { let s = found.lock().unwrap(); smooth::rests(&s) && crate::hooks::refuse_input(&s).is_ok() }
}

fn go_on(shared: &Arc<Shared>, found: &Arc<Mutex<Session>>, place: &std::path::Path, cut: bool) {
    let done = super::renewed::by_itself(shared, found, cut, &|text| keep(place, text), &|| remove(place));
    if cut && !matches!(done, Ok(Some(_))) {
        super::renewed::goes_on_as_it_was(found);
    }
    if let Err(code) = done {
        let session = found.lock().unwrap().id.clone();
        eprintln!("lico-host: did not go on by itself session={session} cause={code}");
        REFUSED.lock().unwrap().get_or_insert_with(HashSet::new).insert(session);
    }
}

/// The hand-over stands before the first message of the new conversation. A command is one only when it begins the text, so it goes with the next words; a message into a turn that runs has it already.
pub(crate) fn with_opening(shared: &Shared, session: &str, text: &str, llm: Option<String>) -> Option<String> {
    let Some(place) = place(shared, session).filter(|_| !text.trim_start().starts_with('/')) else { return llm };
    let Some(opening) = kept(&place) else { return llm };
    let free = core::find(shared, session).and_then(|found| { let s = found.lock().unwrap(); (!s.busy && !s.going_on).then_some(s.agent_pid) });
    let Some(pid) = free.filter(|pid| !has(&place, *pid)) else { return llm };
    given(shared, session, pid);
    Some(format!("{opening}\n{}", llm.as_deref().unwrap_or(text)))
}

/// What was written while the conversation was changed goes to the new one: the hand-over stands before the first of it, unless the program has it already.
pub(super) fn to_the_first_that_waits(shared: &Shared, s: &mut Session) {
    let Some(place) = place(shared, &s.id).filter(|place| !has(place, s.agent_pid)) else { return };
    let Some((_, first)) = s.waiting.iter_mut().find(|(_, said)| !said.trim_start().starts_with('/')) else { return };
    let Some(opening) = kept(&place) else { return };
    *first = format!("{opening}\n{first}");
    given(shared, &s.id, s.agent_pid);
}

/// The program of `session` was started and is about to get what waited: the first of it is the first message of the new conversation, when one stands there.
pub(crate) fn opens(shared: &Shared, session: &str) {
    if let Some(found) = core::find(shared, session) {
        to_the_first_that_waits(shared, &mut found.lock().unwrap());
    }
}

/// The hand-over `text` waits for the first message of `session`, whose program is about to begin an empty conversation.
pub(super) fn waits(shared: &Shared, session: &str, text: &str) -> Result<(), &'static str> {
    keep(&place(shared, session).ok_or("busy")?, text).map_err(|_| "busy")
}

/// Whether one waits there: the session has begun its new conversation already.
pub(super) fn waiting(shared: &Shared, session: &str) -> bool {
    place(shared, session).is_some_and(|p| p.exists())
}

/// A session that was closed before the first message of its new conversation begins that one again, and not the full one before it.
pub(super) fn resuming(shared: &Shared, session: &str) {
    if place(shared, session).is_some_and(|p| p.exists()) {
        if let Some(found) = core::find(shared, session) {
            found.lock().unwrap().begins_anew = true;
        }
    }
}

/// The session was deleted.
pub(crate) fn removed(shared: &Shared, session: &str) {
    if let Some(place) = place(shared, session) {
        remove(&place);
    }
}

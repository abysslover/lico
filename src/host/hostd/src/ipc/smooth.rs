//! A conversation near its limit goes on by itself in an empty context (M33-P17, the owner's card 7: no compaction). When an answer ends and the session rests, its program is changed for a new one, and the
//! end of the conversation is kept in a file of the host; it goes with the next message, whoever writes it, so that no turn is spent on it and nothing is asked. The rules are `continuation::smooth` (pure).
//!
//! Claude Code also asks between two steps of a turn (`claude::between`, M33-P41): a long piece of work is stopped there before the program would make its conversation shorter, and goes on in the empty one.
//!
//! Nothing is lost by it: the record and the program's own file of the earlier conversation stay; a session with a question or a goal waits for its end, and one with
//! background work goes on in the program that runs, where that work and the news of its end stay (Claude and Codex, M33-P24; agy in a short context, M36-P08); the login is the same.

use std::collections::HashSet;
use std::io::{Read, Write};
use lico_os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use super::session_move::state_dir;
use crate::continuation::smooth;
use crate::core::{self, Shared};
use crate::session::{Session, State};

#[path = "smooth_late.rs"]
pub(super) mod late;

/// The largest hand-over that is read back.
const MOST: u64 = 1 << 20;
/// The sessions whose new program did not start: not tried again by this host.
static REFUSED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// What stands beside the words of a hand-over, by its ending, and the ending under which it is kept while another hand-over is tried (`Made::stands`): the program the words went to (`given`), and other
/// words for the one program that goes on as it is (`same`). The words themselves begin with a line of the host: the number of the last record that they know.
/// Every writer of what stands there holds the lock of the session (`s`): a press, the word of the program and the beginning of a turn can come in one moment.
const BESIDE: [(&str, &str); 3] = [("", "before"), ("given", "was"), ("same", "for")];

fn beside(place: &Path, ending: &str) -> PathBuf {
    if ending.is_empty() { place.to_path_buf() } else { place.with_extension(ending) }
}

/// The hand-over went to the program of `s`: the first turn that it begins removes it (`turn_began`), and another program of the session (it was closed before that turn, its mode was changed) is told again.
/// On the disk, so that the next build of the host knows it too. A turn of a command alone (`/context`) leaves the hand-over for the next words. The words for the one program that goes on as it is (`same`) stay
/// with it until then: it may refuse the input that had them (`refused`).
pub(crate) fn given(shared: &Shared, s: &mut Session) {
    let Some(place) = place(shared, &s.id).filter(|place| place.exists()) else { return };
    let _ = std::fs::write(place.with_extension("given"), s.agent_pid.to_string());
    the_old_are_over(&place, s);
}

/// The new conversation has come. An input that waits still and has the words of the hand-over before this one (the person pressed again before a turn of it began) goes to it without them.
fn the_old_are_over(place: &Path, s: &mut Session) {
    if let Some((_, old)) = stand(&place.with_extension("before")) {
        for (_, said) in &mut s.waiting {
            if let Some(rest) = said.strip_prefix(&old) { *said = rest.trim_start_matches('\n').to_string(); }
        }
    }
    forget(place);
}

/// The program refused the input that had the words: they are given with the next one.
pub(crate) fn refused(shared: &Shared, s: &Session) {
    let Some(place) = place(shared, &s.id) else { return };
    for ending in ["given", "was"] {
        if went(&place, ending, s.agent_pid) { let _ = std::fs::remove_file(place.with_extension(ending)); }
    }
}

/// Whether the words under `ending` went to the program `pid`.
fn went(place: &Path, ending: &str, pid: u32) -> bool {
    std::fs::read_to_string(place.with_extension(ending)).is_ok_and(|said| said == pid.to_string())
}

fn has(place: &Path, pid: u32) -> bool { went(place, "given", pid) }

/// What was kept for a change that comes to nothing is for nobody.
fn forget(place: &Path) {
    for (_, kept) in BESIDE { let _ = std::fs::remove_file(beside(place, kept)); }
}

fn remove(place: &Path) {
    for (now, _) in BESIDE { let _ = std::fs::remove_file(beside(place, now)); }
    forget(place);
}

/// Where the hand-over of `session` stands until a turn of the new conversation has begun.
pub(crate) fn place(shared: &Shared, session: &str) -> Option<PathBuf> {
    let simple = !session.is_empty() && session.bytes().all(|b| b.is_ascii_alphanumeric());
    simple.then(|| state_dir(shared).ok().map(|state| state.join("openings").join(session))).flatten()
}

/// The words of a hand-over that is made and stands nowhere yet: they are on the disk, under a name of their own.
pub(super) struct Made {
    next: PathBuf,
    place: PathBuf,
}

/// Writes the words `text`, which know the record up to the line `known`. It takes the time of the disk, so the session is not held for it.
pub(super) fn made(shared: &Shared, session: &str, known: i64, text: &str) -> Result<Made, &'static str> {
    static MADE: AtomicU64 = AtomicU64::new(0);
    let place = place(shared, session).ok_or("busy")?;
    let made = Made { next: place.with_extension(format!("new{}", MADE.fetch_add(1, Ordering::Relaxed))), place };
    written(&made.next, &format!("{known}\n{text}")).map_err(|_| "busy")?;
    Ok(made)
}

impl Made {
    /// From here on they are the words for the first message of the new conversation, which the program is about to be asked for or a new one begins. What stood there is kept beside them, for a change that comes
    /// to nothing (`put_back`); the words of an emptying that is not confirmed are none of that: the conversation they are for did not come.
    pub(super) fn stands(self, s: &Session) -> Result<(), &'static str> {
        let place = &self.place;
        late::forgotten(place);
        if s.emptying.is_none() {
            forget(place);
            if place.exists() {
                let kept = place.with_extension("before");
                std::fs::hard_link(place, &kept).or_else(|_| std::fs::copy(place, &kept).map(drop)).map_err(|_| "busy")?;
                for (now, kept) in &BESIDE[1..] { let _ = std::fs::rename(beside(place, now), beside(place, kept)); }
            }
        }
        for (now, _) in &BESIDE[1..] { let _ = std::fs::remove_file(beside(place, now)); }
        std::fs::rename(&self.next, place).map_err(|_| "busy")
    }
}

impl Drop for Made {
    fn drop(&mut self) { let _ = std::fs::remove_file(&self.next); }
}

/// The change came to nothing: what stood there before it stands there again.
pub(super) fn put_back(shared: &Shared, s: &Session) {
    let Some(place) = place(shared, &s.id) else { return };
    for (now, kept) in BESIDE {
        let _ = std::fs::remove_file(beside(&place, now));
        let _ = std::fs::rename(beside(&place, kept), beside(&place, now));
    }
}

/// The program of `s` goes on as it is, and reads `text` in the place of the words that stand there: those are for a program that is started later, which has nothing of the work that runs now.
pub(super) fn for_the_same(shared: &Shared, s: &Session, text: &str) {
    if let Some(place) = place(shared, &s.id) { let _ = written(&place.with_extension("same"), &format!("{}\n{text}", s.agent_pid)); }
}

/// The program of `s` goes on in a conversation that is short now (M36-P08): its words learn what was said since they were made.
pub(super) fn was_shortened(shared: &Shared, s: &mut Session, since: Option<&str>) {
    let Some(place) = place(shared, &s.id) else { return };
    if let Some((since, words)) = since.zip(words_for(&place, s)) { for_the_same(shared, s, &format!("{words}{since}")); }
    the_old_are_over(&place, s);
}

/// The words that stand there for the program of `s`, which is given them now.
pub(super) fn taken(shared: &Shared, s: &mut Session) -> Option<String> {
    let words = place(shared, &s.id).filter(|place| !has(place, s.agent_pid)).and_then(|place| words_for(&place, s))?;
    given(shared, s);
    Some(words)
}

/// The words that stand there, and the last record they know (none: a build of the host before M36-P02 wrote them).
fn stand(place: &Path) -> Option<(Option<i64>, String)> {
    let text = kept(place)?;
    let known = text.split_once('\n').and_then(|(first, words)| Some((first.parse().ok()?, words.to_string())));
    Some(known.map_or((None, text), |(known, words)| (Some(known), words)))
}

/// The words for the program of `s`. One that is started later is told what was said after they were made too, as it is when they are read: by then it is known what comes to it as an input
/// (`Session::waiting`) and what was let go of with the program before it. When they went to that one already, what was said to it in its new conversation is gone with it, and is told as well.
fn words_for(place: &Path, s: &Session) -> Option<String> {
    let same = kept(&place.with_extension("same")).and_then(|said| said.split_once('\n').filter(|(of, _)| *of == s.agent_pid.to_string()).map(|(_, text)| text.to_string()));
    let went_before = place.with_extension("given").exists() && !has(place, s.agent_pid);
    same.or_else(|| {
        let (known, words) = stand(place)?;
        Some(known.and_then(|known| super::renewed::in_place::left_behind(s, known, went_before)).map_or(words.clone(), |since| format!("{words}{since}")))
    })
}

fn written(path: &Path, text: &str) -> std::io::Result<()> {
    use lico_os::unix::fs::DirBuilderExt;
    let folder = path.parent().ok_or(std::io::ErrorKind::NotFound)?;
    match std::fs::DirBuilder::new().mode(0o700).create(folder) {
        Err(error) if error.kind() != std::io::ErrorKind::AlreadyExists => return Err(error),
        _ => {}
    }
    let _ = std::fs::remove_file(path);
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

fn kept(path: &std::path::Path) -> Option<String> {
    let mut text = String::new();
    std::fs::OpenOptions::new().read(true).custom_flags(lico_util::flags::O_NOFOLLOW).open(path).ok()?.take(MOST).read_to_string(&mut text).ok()?;
    (!text.is_empty()).then_some(text)
}

/// A turn of `session` has begun, or is over: when it is one of the conversation that some words were given to, that one has the hand-over and what was said to it, and is the one that a later start takes up. A turn
/// that is not brought to its end is not forgotten with that (M36-P02). The words are the ones that stand, or, when another hand-over is tried just now, the ones kept beside it.
pub(crate) fn turn_began(shared: &Shared, session: &str) {
    let Some(place) = place(shared, session).filter(|place| place.exists()) else { return };
    let Some(found) = core::find(shared, session) else { return };
    let pid = {
        let mut s = found.lock().unwrap();
        if !has(&place, s.agent_pid) && !went(&place, "was", s.agent_pid) { return; }
        s.begins_anew = false;
        s.agent_pid
    };
    crate::registry::save(shared); // (first: a host that ends between the two finds the number of the new conversation)
    lets_go(&place, &found.lock().unwrap(), pid);
}

/// The words went to the program `pid`, a turn of it has begun, and the registry knows that. Nobody held the session while that was written: when it stands at the beginning of a new conversation again since (it was
/// closed and opened, or emptied once more), the words are for that one, and stay.
fn lets_go(place: &Path, s: &Session, pid: u32) {
    if s.begins_anew { return; }
    if has(place, pid) { remove(place) } else if went(place, "was", pid) { forget(place) }
}

/// A turn of `session` is over: a conversation that is near its limit goes on in an empty context.
pub(crate) fn turn_over(shared: &Shared, session: &str) {
    turn_began(shared, session); // (one may end with no word of its beginning)
    let Some(found) = core::find(shared, session).filter(|found| found.lock().unwrap().emptying.is_none()) else { return };
    if !due(shared, session, &found) {
        return;
    }
    let Some(host) = crate::notify::host() else { return };
    std::thread::spawn(move || go_on(&host, &found, false)); // the thread that says the end of a turn reads the program that is to be ended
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
    turn_began(shared, session);
    let Some(found) = core::find(shared, session) else { return };
    match crate::notify::host() {
        Some(host) => drop(std::thread::spawn(move || go_on(&host, &found, true))),
        None => super::renewed::goes_on_as_it_was(&found),
    }
}

fn due(shared: &Shared, session: &str, found: &Arc<Mutex<Session>>) -> bool {
    full(shared, session, 0).is_some()
        && { let s = found.lock().unwrap(); smooth::rests(&s) && super::shorter::lets_go_on(&s) && crate::hooks::refuse_input(&s).is_ok() }
}

fn go_on(shared: &Arc<Shared>, found: &Arc<Mutex<Session>>, cut: bool) {
    let done = super::renewed::by_itself(shared, found, cut);
    if cut && !matches!(done, Ok(Some(_))) {
        super::renewed::goes_on_as_it_was(found);
    }
    if let Err(code) = done {
        let session = found.lock().unwrap().id.clone();
        eprintln!("lico-host: did not go on by itself session={session} cause={code}");
        if code == super::shorter::FAILED { return; } // (the next turn may end better)
        REFUSED.lock().unwrap().get_or_insert_with(HashSet::new).insert(session);
    }
}

/// The hand-over stands before the first message of the new conversation (`given`, when the program took it). A command is one only when it begins the text, so it goes with the next words; a message into a turn that
/// runs has it already.
pub(crate) fn opening(shared: &Shared, s: &Session, text: &str) -> Option<String> {
    if s.busy || s.going_on || s.emptying.is_some() || text.trim_start().starts_with('/') { return None; }
    let place = place(shared, &s.id).filter(|place| place.exists() && !has(place, s.agent_pid))?;
    words_for(&place, s)
}

/// What was written while the conversation was changed goes to the new one: the hand-over stands before the first of it, unless the program has it already.
pub(super) fn to_the_first_that_waits(shared: &Shared, s: &mut Session) {
    let Some(place) = place(shared, &s.id).filter(|place| !has(place, s.agent_pid)) else { return };
    let Some(at) = s.waiting.iter().position(|(_, said)| !said.trim_start().starts_with('/')) else { return };
    let (Some(opening), Some((_, words))) = (words_for(&place, s), stand(&place)) else { return };
    the_old_are_over(&place, s);
    let first = &mut s.waiting[at].1;
    if !first.starts_with(&words) { *first = format!("{opening}\n{first}"); } // (it has them when a program ended that was given it and began no turn)
    given(shared, s);
}

/// The program of `session` was started and is about to get what waited: the first of it is the first message of the new conversation, when one stands there.
pub(crate) fn opens(shared: &Shared, session: &str) {
    if let Some(found) = core::find(shared, session) {
        to_the_first_that_waits(shared, &mut found.lock().unwrap());
    }
}

/// Whether words stand there: the session has begun its new conversation already.
pub(super) fn waiting(shared: &Shared, session: &str) -> bool {
    place(shared, session).is_some_and(|p| p.exists())
}

/// The last record that the words know which stand there.
pub(super) fn known(shared: &Shared, session: &str) -> Option<i64> { stand(&place(shared, session)?)?.0 }

/// A program is started for a session that had none (`hooks::to_open`), whichever way it lost it: it was closed, its mode was changed, its program or the host ended, or its work went on in another session. The
/// words on the disk alone decide which conversation begins. When some stand there, no turn of the new one has begun, and it begins once more; when none do, the session goes on in the one it holds.
pub(crate) fn starts_again(shared: &Shared, s: &mut Session) {
    if s.state != State::Disconnected || s.going_on || s.renewing { return; }
    s.begins_anew = waiting(shared, &s.id);
    if !s.begins_anew { return; }
    crate::tokens::forget_fill(&s.id); // (what the one before it held)
    if let Some(place) = place(shared, &s.id) { forget(&place); } // (no change is open any more)
    s.needs_no_compact();
    super::renewed::stands_anew(shared, s); // (the host may have ended before the line stood there, or the program before it said that it is empty, M36-P02)
}

/// The session was deleted.
pub(crate) fn removed(shared: &Shared, session: &str) {
    let Some(place) = place(shared, session) else { return };
    remove(&place);
    late::forgotten(&place);
    let unfinished = |name: &str| name.strip_prefix(session).is_some_and(|rest| rest.starts_with(".new"));
    for one in place.parent().and_then(|folder| std::fs::read_dir(folder).ok()).into_iter().flatten().flatten() {
        if one.file_name().to_str().is_some_and(unfinished) { let _ = std::fs::remove_file(one.path()); } // (of a host that ended while it wrote them)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/ipc/smooth_tests.rs"]
mod tests;

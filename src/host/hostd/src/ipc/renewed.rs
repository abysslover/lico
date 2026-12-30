//! `session.renew` (M31-P07v): a session goes on in an empty context. Its program is ended and started again with no conversation to take up, or empties the one it is in, and is told the end of the earlier one in the form of the
//! owner's start script (`continuation::handoff`). The session stays the one it was: its number, name, folder, account, model, mode, Bot and cards; the earlier conversation stays in the program's own
//! files and is remembered as this session's (`Session::earlier`): it is no card of its own in Chats and no session of its own (the owner's rule, `tests/stage/tests/all/talks/goes_on/one_conversation.rs`). Claude that has something under way goes on in the program that runs, and only its conversation is emptied (`in_place`, M36-P02). Of the others, and of a session that is off, what the program ran in the background is lost, which is why a conversation can also be compacted instead (`doc/runbooks/session_exit_and_restart.md`). Near the limit
//! the same happens by itself, when nothing would be lost by it (`by_itself`, M33-P17).
//!
//! Nothing is ended before the hand-over is made, and nothing that Lico holds for the session is let go (M36-P01): inputs that wait, answers it owes and replies that were held back go to the new
//! program behind the hand-over, and what comes meanwhile waits. When the new program does not start, the earlier conversation goes on with all of it, or, where that does not start either, the session
//! is closed on it and the next start gets all of it. A program is there when it said so (`opens_up`), not when it was started. The person can close the session meanwhile: the change ends as a closed session.
//!
//! With a `kind` (M33-P09) the conversation goes on in another program, a local model included: a new session of the same name and folder begins with the same words, takes the place of the earlier one
//! in the list, and only then the earlier one is closed. A session that nobody named gets the name of its project (`continuation::naming`), both ways.

use std::path::{Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::json;

use super::continued::{read_records, source_of, times_of, Source};
use crate::continuation::handoff::{asked_for_a_swarm, last, leads, output_of, recent, unfinished, unfinished_since, words, Handoff, Interrupted, Last, Swarm, Way, BY_ITSELF};
use crate::continuation::naming::session_name;
use crate::continuation::{self, Head, Times};
use crate::contexts::{begun_by, Begins};
use crate::core::{self, Reply, Shared};
use crate::kept::{Earlier, Settings};
use crate::program::Emptied;
use crate::session::{obj, tasks::Task, Session, State};

mod elsewhere;
pub(crate) mod in_place;
pub(crate) mod shorter;
use elsewhere::elsewhere;
pub(super) use elsewhere::preflight_cwd;

/// The documents a folder may have, and whether their beginning is shown: the ones that say where the work stands.
const DOCUMENTS: [(&str, bool); 7] = [("AGENTS.md", false), ("CLAUDE.md", false), ("README.md", false), ("goal.txt", true), ("continue.md", true), ("STATE.md", true), ("PLAN.md", true)];
const FILE_CAP: usize = 8 << 20;
/// How long a new program may take to say that it is there (`opens_up`), and one that takes the earlier conversation up again. agy gives its own start up earlier; the window waits for the answer a little longer
/// than both.
pub(super) const OPEN_WAIT: Duration = Duration::from_secs(25);
const BACK_WAIT: Duration = Duration::from_secs(10);
/// How much of the last sayings a local model is told: the most, and what a server that does not say how much it holds is told.
const LOCAL_CHARS: usize = 14_000;
const LOCAL_UNKNOWN: usize = 4_000;

/// The documents of `folder` that are plain files, with the beginning of the ones that say where the work stands.
fn documents(folder: Option<&str>) -> Vec<(String, Option<String>)> {
    use std::io::Read;
    let Some(folder) = folder.map(Path::new).filter(|f| lico_reach::answers(f, lico_reach::PATIENCE)) else { return Vec::new() };
    let beginning = |path: &Path| {
        let mut bytes = Vec::new();
        std::fs::File::open(path).ok()?.take(4 * continuation::handoff::EXCERPT_CHARS as u64).read_to_end(&mut bytes).ok()?;
        Some(String::from_utf8_lossy(&bytes).trim_end_matches('\u{fffd}').to_string()).filter(|t| !t.trim().is_empty())
    };
    let there = |name: &str| std::fs::symlink_metadata(folder.join(name)).is_ok_and(|m| m.is_file());
    DOCUMENTS.iter().filter(|(name, _)| there(name)).map(|(name, shown)| (name.to_string(), shown.then(|| beginning(&folder.join(name))).flatten())).collect()
}

/// The model and what else a new conversation would not know: the program would begin it with its own defaults.
fn keep_model(s: &mut Session) {
    match s.provider {
        "claude" if s.settings.model.is_none() => s.settings.model = s.model.clone().filter(|m| lico_offered::id_ok(m)),
        "codex" if s.settings.model.is_none() => s.settings.model = s.model.clone().filter(|m| lico_offered::id_ok(m)), // (every turn carries it)
        _ => {}
    }
}

/// agy begins a conversation on the model and the effort of its own settings: the ones the session ran on are chosen again. A refusal is said in the record (`choices`) and changes nothing else.
fn choose_again(shared: &Arc<Shared>, found: &Arc<Mutex<Session>>, on: &(Option<String>, Option<String>)) {
    let (id, now, generation) = { let s = found.lock().unwrap(); (s.id.clone(), super::choices::current(&s), s.generation as i64) };
    let other = |was: &Option<String>, is: &Option<String>| was.clone().filter(|was| is.as_ref() != Some(was));
    let model = other(&on.0, &now.0);
    let effort = if model.is_some() { on.1.clone() } else { other(&on.1, &now.1) }; // (another model begins on an effort of its own)
    if model.is_some() || effort.is_some() {
        if let Err(code) = super::choices::choose(shared, &id, generation, model.as_deref(), effort.as_deref(), None) {
            eprintln!("lico-host: renewed: the model was not chosen again session={id} cause={code}");
        }
    }
}

/// The name the session keeps, or the one of its project when nobody named it. A session with no folder of its own, or in the home of the person, belongs to no project.
fn name_for(shared: &Shared, source: &Source) -> Option<String> {
    if source.name.is_some() {
        return source.name.clone();
    }
    let folder = source.folder.as_deref().filter(|f| std::env::var("HOME").map_or(true, |home| Path::new(&home) != Path::new(f)))?;
    let (mut known, mut open) = (Vec::new(), Vec::new());
    for session in shared.sessions.read().unwrap().iter() {
        let s = session.lock().unwrap();
        let Some(name) = s.settings.name.clone().filter(|_| !s.purged && s.id != source.id) else { continue };
        if s.state == State::Running {
            open.push(name.clone());
        }
        known.extend(s.settings.cwd.clone().map(|cwd| (cwd, name)));
    }
    session_name(folder, &known, &open)
}

/// What is handed over, made while the earlier program still runs.
struct Told {
    source: Source,
    name: Option<String>,
    end: Last,
    path: PathBuf,
    held: Option<u64>,
    documents: Vec<(String, Option<String>)>,
    /// What runs in the background, one line each.
    tasks: Vec<String>,
    /// The swarm that the conversation is (agy), and whether a worker of it is at work.
    swarm: Option<Swarm>,
    swarm_works: bool,
    /// Whether the record ended with unfinished work (a failed turn or an unanswered input).
    unfinished: Interrupted,
}

/// Whether the session left unfinished work behind, including anything appended after `all` was read.
fn failed_now(all: &Told, s: &Session) -> bool {
    unfinished_since(all.unfinished, &s.window_after(all.source.last)).any()
}

/// The swarm of the conversation, in the words of a hand-over.
fn swarm_now(shared: &Shared, session: &str, records: &[(i64, Vec<u8>)]) -> (Option<Swarm>, bool) {
    let Some((account, conversation)) = core::find(shared, session).and_then(|s| { let s = s.lock().unwrap(); (s.provider == "agy").then(|| (s.account.clone(), s.codex_thread.clone())) }) else { return (None, false) };
    let found = conversation.and_then(|c| crate::chats::swarm_of(shared, &crate::chats_port::HostAccountsPort, account.as_deref(), &c));
    let Some(found) = found else { return (None, false) };
    let works = found.workers.iter().any(|w| w.works);
    let line = |w: &crate::chats::Worker| {
        let mut line = format!("{} ({}), {}", w.name, if w.model.is_empty() { "your model" } else { &w.model }, if w.works { "at work" } else { "waited" });
        for (what, text) in [("its work", &w.work), ("its last words", &w.said)] {
            if !text.is_empty() {
                line.push_str(&format!("; {what}: {text}"));
            }
        }
        line
    };
    let board = found.board.as_deref().and_then(Path::to_str).map(str::to_string);
    (Some(Swarm { workers: found.workers.iter().map(line).collect(), title: found.title, goal: found.goal, asked: asked_for_a_swarm(records), board }), works)
}

fn told(shared: &Arc<Shared>, session: &str, short: bool) -> Result<Told, &'static str> {
    told_in(shared, session, short, None)
}

fn told_in(shared: &Arc<Shared>, session: &str, short: bool, target_dir: Option<&str>) -> Result<Told, &'static str> {
    let running = core::find(shared, session).ok_or("unknown_session")?.lock().unwrap().tasks.running().to_vec();
    let mut source = source_of(shared, session)?;
    let (records, first) = read_records(&source)?;
    let end = if short { recent(&records, BY_ITSELF) } else { last(&records) };
    if end.said.is_empty() {
        return Err("no_conversation_yet");
    }
    let (runs, approx) = times_of(shared, &source.id, first, source.last)?;
    let now = crate::session::now_secs() as i64;
    let offset = lico_util::time::utc_offset(now);
    let head = Head { id: &source.id, label: &source.label, provider: source.provider, folder: source.folder.as_deref(), oldest: first.max(source.oldest), code: "", offset, outside: false };
    let tasks = running.iter().map(|task| task_line(task, output_of(&records, &task.id), offset)).collect();
    let whole = continuation::build(&head, &records, &Times { runs: &runs, approx: &approx }, FILE_CAP);
    let (swarm, swarm_works) = swarm_now(shared, session, &records);
    let unfinished = unfinished(&records);
    drop((records, runs, approx));
    let at = lico_util::time::civil(now, offset);
    let (date, time) = (format!("{:04}{:02}{:02}", at.year, at.month, at.day), format!("{:02}{:02}{:02}", at.hour, at.minute, at.second));
    let title = crate::project_file::title(&source.label, &source.label);
    let target_project = target_dir.and_then(|d| crate::project_file::project_of(Some(d), None));
    let origin = crate::handoff::Origin { project: target_project.as_deref().or(source.project.as_deref()), title: &title };
    let path = crate::handoff::put(&shared.cfg.handoff_dir, &origin, &source.id, &date, &time, crate::transfer::id7(&source.id), "record", whole.text.as_bytes()).map_err(|error| {
        eprintln!("lico-host: renewed: the record was not stored ({:?})", error.kind());
        "busy"
    })?;
    crate::handoff::sweep(&shared.cfg.handoff_dir, now as u64);
    if let Some(dir) = target_dir {
        source.folder = Some(dir.to_string());
    }
    let held = crate::tokens::fill(&source.id).map(|(used, _)| used);
    let documents = documents(source.folder.as_deref());
    Ok(Told { name: name_for(shared, &source), source, end, path, held, documents, tasks, swarm, swarm_works, unfinished })
}

fn task_line(task: &Task, output: Option<String>, offset: i64) -> String {
    let at = lico_util::time::civil(task.since as i64, offset);
    let output = output.map_or(String::new(), |path| format!("; its output: {path}"));
    format!("{} ({}, since {:02}:{:02}): {}{output}", task.id, task.kind, at.hour, at.minute, task.what)
}

/// `session.renew`: the session goes on in an empty context, or, when `kind` names another program, in a new session of that program (`target`: the server and the model of a local one).
pub(super) fn run(shared: &Arc<Shared>, session: &str, generation: i64, kind: Option<&str>, target: Settings) -> Reply {
    crate::held::refuse_resume(shared, session)?;
    crate::put_away::refuse_resume(shared, session)?;
    let found = core::find(shared, session).ok_or("unknown_session")?;
    let provider = {
        let mut s = found.lock().unwrap();
        may_change(&s, generation)?;
        if s.state == State::Exited {
            return Err("session_exited");
        }
        if s.provider != "local" && s.codex_thread.is_none() {
            return Err("no_conversation_yet");
        }
        s.renewing = true;
        s.provider
    };
    let _pressed = Pressed { found: found.clone(), _under_way: UnderWay::begins() };
    match kind.unwrap_or(provider) {
        "local" => elsewhere(shared, session, generation, "local", target),
        kind if kind == provider => here(shared, &found, session, generation),
        kind => elsewhere(shared, session, generation, kind, Settings::default()),
    }
}

/// How many changes of a program are under way: a new build of the host waits for them (`renew`, M36-P01).
static UNDER_WAY: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn under_way() -> bool { UNDER_WAY.load(Ordering::SeqCst) > 0 }

struct UnderWay;

impl UnderWay {
    fn begins() -> UnderWay {
        UNDER_WAY.fetch_add(1, Ordering::SeqCst);
        UnderWay
    }
}

impl Drop for UnderWay {
    fn drop(&mut self) { UNDER_WAY.fetch_sub(1, Ordering::SeqCst); }
}

/// The change that was asked for, from the moment it is taken on until it is over, whichever way that is (`Session::renewing`): whatever else would change the session meanwhile sees it.
struct Pressed {
    found: Arc<Mutex<Session>>,
    _under_way: UnderWay,
}

impl Drop for Pressed {
    fn drop(&mut self) {
        let Ok(mut s) = self.found.lock() else { return };
        s.renewing = false;
        s.closes &= s.going_on; // (the close was told to this change)
    }
}

/// One change is made at a time.
fn may_change(s: &Session, generation: i64) -> Result<(), &'static str> {
    core::check_generation(s, Some(generation))?;
    if s.going_on || s.renewing { Err("busy") } else { Ok(()) }
}

/// Whether the change that was taken on may go on: the person may have closed or deleted the session since, and that stays so.
fn still_wanted(s: &Session) -> Result<(), &'static str> {
    if s.purged { return Err("unknown_session"); }
    if s.closes { return Err("session_disconnected"); }
    Ok(())
}

/// What is handed over (`first`: read already, after the input it is given with), and the session, held at a moment when nothing was said that is not in it: what came while the record was read is read too.
fn told_now<'a>(shared: &Arc<Shared>, found: &'a Arc<Mutex<Session>>, generation: i64, short: bool, target_dir: Option<&str>, mut first: Option<(Told, Option<u64>)>) -> Result<(Told, MutexGuard<'a, Session>), &'static str> {
    let mut left = TIMES;
    loop {
        let (all, seen) = match first.take() {
            Some(read) => read,
            None => {
                let (id, seen) = { let s = found.lock().unwrap(); (s.id.clone(), s.last_input()) };
                (told_in(shared, &id, short, target_dir)?, seen)
            }
        };
        let s = found.lock().unwrap();
        still_wanted(&s)?;
        core::check_generation(&s, Some(generation))?; // (it may have been started again while the record was read)
        if s.going_on { return Err("busy"); }
        left -= 1;
        if left == 0 || s.last_input() == seen {
            return Ok((all, s));
        }
    }
}

/// What waits for the program is given to the next one as inputs: the last turns that it is told do not name it, or it would be done twice (M36-P08).
fn without_what_waits(s: &Session, end: &mut Last) {
    if s.waiting.is_empty() { return; }
    let rest = last(&in_place::without_what_comes(s.window_after(-1), &s.waiting.iter().map(|(_, text)| text.as_str()).collect::<Vec<_>>()));
    if !rest.said.is_empty() { *end = rest; }
}

/// Cross-folder renew for `session.move` (`mode: "renew"` or `"auto"` fallback): fresh conversation in `new_cwd` with full handoff.
pub(super) fn move_renew(shared: &Arc<Shared>, session: &str, generation: i64, new_cwd: String) -> Reply {
    crate::held::refuse_resume(shared, session)?;
    crate::put_away::refuse_resume(shared, session)?;
    let found = core::find(shared, session).ok_or("unknown_session")?;
    let provider = {
        let mut s = found.lock().unwrap();
        may_change(&s, generation)?;
        if s.state == State::Exited { return Err("session_exited"); }
        if s.provider != "local" && s.codex_thread.is_none() { return Err("no_conversation_yet"); }
        s.renewing = true;
        s.provider
    };
    let _pressed = Pressed { found: found.clone(), _under_way: UnderWay::begins() };
    if provider == "local" {
        elsewhere::elsewhere_in(shared, session, generation, "local", Settings::default(), Some(new_cwd))
    } else {
        here_in(shared, &found, session, generation, Some(new_cwd))
    }
}

/// The same session in an empty context: its program is started again with no conversation, or, for Claude that has something under way, goes on in an empty one (`in_place`), and agy that has in a short one
/// (`shorter`). Claude answers nothing when no turn was cut: the words stand before the next message (card 59). The others read them in a turn of their own.
fn here(shared: &Arc<Shared>, found: &Arc<Mutex<Session>>, session: &str, generation: i64) -> Reply {
    here_in(shared, found, session, generation, None)
}

fn here_in(shared: &Arc<Shared>, found: &Arc<Mutex<Session>>, session: &str, generation: i64, new_cwd: Option<String>) -> Reply {
    if new_cwd.is_none() && !in_place::stays(&found.lock().unwrap()) {
        elsewhere::preflight_cwd(shared, found)?;
    }
    let quietly = new_cwd.is_none() && { let s = found.lock().unwrap(); s.provider == "claude" || s.emptying.is_some() || in_place::stays(&s) };
    let (all, mut s, ran, failed) = if quietly {
        match in_place::pressed(shared, found, session, generation)? {
            in_place::Pressed::Done(said) => return Ok(said),
            in_place::Pressed::Anew(all, s, ran, failed) => (all, s, ran, failed),
        }
    } else {
        let first = new_cwd.as_deref().map(|d| {
            let (id, seen) = { let s = found.lock().unwrap(); (s.id.clone(), s.last_input()) };
            told_in(shared, &id, false, Some(d)).map(|all| (all, seen))
        }).transpose()?;
        let (mut all, s) = told_now(shared, found, generation, false, new_cwd.as_deref(), first)?;
        without_what_waits(&s, &mut all.end);
        let failed = failed_now(&all, &s) || all.swarm_works && s.state != State::Running;
        (all, s, false, failed)
    };
    let (hidden, mut before) = (s.tab_closed, leave(&mut s, all.swarm_works));
    before.ran |= ran;
    if let Some(ref dir) = new_cwd {
        s.settings.cwd = Some(dir.clone());
    }
    if quietly {
        s.begins_anew = true; // (as in `by_itself`)
    } else {
        let cut = before.cut || before.goal.as_ref().is_some_and(|goal| goal.active());
        s.told = Some((format!("c-{}", lico_util::random::random_hex(8)), spoken(&all, Way::Press, cut, failed, false)));
    }
    drop(s);
    let generation = follows(shared, found, before, Some(&all), failed)?;
    if let Some(ref dir) = new_cwd {
        let mut s = found.lock().unwrap();
        crate::program::of_kind(s.provider).note(&mut s, &format!("[moved to {dir}]"));
    }
    let Told { source, end, path, held, .. } = &all;
    let name = found.lock().unwrap().settings.name.clone();
    if hidden {
        core::open_tab(shared, found); // (one that is dismissed from here on stays so)
    }
    crate::registry::save(shared);
    eprintln!("lico-host: renewed session={session} program={} sayings={} held={}", source.provider, end.said.len(), held.unwrap_or(0));
    lico_util::heap::trim_heap();
    Ok(answer(&source.id, generation, path, source.provider, name))
}

/// A session that nobody named takes the name of its project with a press. One that it was given meanwhile stays, and so does the wish for none.
fn named(s: &mut Session, all: &Told) {
    if all.source.name.is_none() && s.settings.name.is_none() { s.settings.name = all.name.clone(); }
}

/// A new program takes the place of the one that was left (`leave`), with the words that wait for it (`Session::told`, or on the disk), and with all that waited meanwhile. When none comes the session is where
/// it was. `pressed`: what a person's press hands over.
fn follows(shared: &Arc<Shared>, found: &Arc<Mutex<Session>>, mut before: Before, pressed: Option<&Told>, failed: bool) -> Result<u64, &'static str> {
    let mut s = match begins(shared, found, &before) {
        Ok(s) => s,
        Err(code) => {
            back(shared, found, before);
            crate::registry::save(shared);
            return Err(code);
        }
    };
    if s.codex_thread.is_none() {
        stays(&mut s, before.earlier.take()); // Claude names a conversation with its first answer: until then the session is the one of the earlier one, and can be closed and opened
    }
    if let Some(all) = pressed { named(&mut s, all); }
    s.begins_context(Begins::HandedOver);
    if s.told.is_some() {
        opens(shared, &mut s);
    } else {
        s.needs_no_compact();
        if before.cut || failed {
            goes_on(&mut s);
        }
        super::smooth::to_the_first_that_waits(shared, &mut s);
    }
    crate::input::changed(&mut s);
    if let Some(goal) = &before.goal {
        crate::program::of_kind(before.provider).carry_goal(&mut s, goal); // (after the words: a goal at work begins a turn of its own when none runs)
    }
    Ok(s.generation)
}

/// The words that wait for the new program (`Session::told`) are its first input, before all that was written meanwhile. The hand-over of an earlier change that no turn has read stands in front of them.
fn opens(shared: &Shared, s: &mut Session) {
    let Some((id, text)) = s.told.take() else { return };
    let (lead, text) = match text.split_once('\n') {
        Some((lead, rest)) if lead.starts_with('/') => (Some(lead.to_string()), rest.to_string()),
        _ => (None, text),
    };
    s.record_opening(&id, &text);
    s.waiting.insert(0, (id, text));
    super::smooth::to_the_first_that_waits(shared, s);
    if let Some(lead) = lead {
        s.waiting[0].1 = format!("{lead}\n{}", s.waiting[0].1);
    }
    s.needs_no_compact();
}

/// A session that is off goes on in an empty context with the work that another session gives it (M33-P51): as `here`, with no turn of its own. The words of the hand-over stand before the message that `give`
/// sends. A conversation with nothing in it is opened as it is.
pub(super) fn with_work(shared: &Arc<Shared>, session: &str, give: &dyn Fn() -> Reply) -> Reply {
    let _under_way = UnderWay::begins();
    let found = core::find(shared, session).ok_or("unknown_session")?;
    let generation = { let s = found.lock().unwrap(); if s.state != State::Disconnected { return Err("busy") }; may_change(&s, s.generation as i64)?; s.generation as i64 };
    if super::smooth::waiting(shared, session) {
        return Err("no_conversation_yet"); // it stands at the beginning of its new conversation already, and the words wait there
    }
    let all = told(shared, session, true)?;
    let words = super::smooth::made(shared, session, all.source.last, &spoken(&all, Way::Given, false, false, false))?;
    let Told { source, end, held, swarm_works, .. } = &all;
    let (mut before, hidden) = {
        let mut s = found.lock().unwrap();
        may_change(&s, generation)?;
        words.stands(&s)?;
        let before = leave(&mut s, *swarm_works);
        s.begins_anew = true;
        (before, s.tab_closed)
    };
    match begins(shared, &found, &before) {
        Ok(mut s) => {
            named(&mut s, &all);
            if s.codex_thread.is_none() {
                stays(&mut s, before.earlier.take()); // (as in `by_itself`)
            }
            s.begins_context(Begins::HandedOver);
            s.needs_no_compact();
            super::smooth::to_the_first_that_waits(shared, &mut s);
            crate::input::changed(&mut s);
        }
        Err(code) => {
            back(shared, &found, before); // it is closed on its earlier conversation, which knows all of it
            return Err(code);
        }
    }
    if hidden {
        core::open_tab(shared, &found);
    }
    let said = give()?;
    if let Some(goal) = &before.goal {
        crate::program::of_kind(source.provider).carry_goal(&mut found.lock().unwrap(), goal);
    }
    crate::registry::save(shared);
    eprintln!("lico-host: renewed with work session={session} program={} sayings={} held={}", source.provider, end.said.len(), held.unwrap_or(0));
    lico_util::heap::trim_heap();
    Ok(said)
}

/// What a change began with: it is given to the new program, or put back when none comes.
struct Before {
    provider: &'static str,
    /// A program ran, whether a turn (or a worker of a swarm) was ended with it, and the generation before `leave`.
    ran: bool, cut: bool, prev_generation: u64,
    earlier: Option<String>,
    /// The person's choice of the model; and what the session ran on.
    chosen: Option<String>,
    on: (Option<String>, Option<String>),
    model: Option<String>,
    cwd: Option<String>,
    /// (Codex; the program has it with the earlier conversation only)
    goal: Option<lico_offered::Goal>,
}

/// The program of the session ends, and the session leaves its conversation. From here on what is said to it waits (`Session::going_on`), and what it owes stays owed.
fn leave(s: &mut Session, swarm_works: bool) -> Before {
    let ran = s.state == State::Running;
    if !ran && !s.keeps_waiting {
        s.drop_waiting(); // (as in every start of a session that was closed: it is in the record)
    }
    let on = super::choices::current(s);
    (s.cut, s.going_on) = (s.cut || in_place::works(s) || swarm_works && ran, true);
    let (cut, goal) = (s.cut, s.offered.said.goal.take());
    if ran {
        crate::lifecycle::end_program(s);
    }
    let (chosen, model, cwd) = (s.settings.model.clone(), s.model.clone(), s.settings.cwd.clone());
    keep_model(s);
    let prev_generation = s.generation;
    (s.went_on_from, s.generation) = (prev_generation, prev_generation + 1); // every target of the old execution is stale from now on; only what is written for it is not
    Before { provider: s.provider, ran, cut, prev_generation, earlier: leaves(s), chosen, on, model, cwd, goal }
}

/// The program starts with no conversation, on the model and the effort the session ran on. The session is given back as it was looked at last, with a program that is there: it is told its words before
/// anything else can happen to it.
fn begins<'a>(shared: &Arc<Shared>, found: &'a Arc<Mutex<Session>>, before: &Before) -> Result<MutexGuard<'a, Session>, &'static str> {
    let started = start(shared, found, before.provider);
    if before.provider == "claude" {
        found.lock().unwrap().settings.model = before.chosen.clone(); // the choice of the session stays what the person made it; the conversation goes on with the model it runs on (M31-P03)
    }
    started?;
    opens_up(found, OPEN_WAIT, &|| Ok(()))?;
    match before.provider {
        "agy" => choose_again(shared, found, &before.on),
        _ => found.lock().unwrap().model = before.model.clone(),
    }
    let s = found.lock().unwrap();
    is_there(&s)?;
    crate::tokens::forget_fill(&s.id);
    Ok(s)
}

/// A session that the person closed while its program was changed has none, whatever was started since.
fn is_there(s: &Session) -> Result<(), &'static str> {
    if s.closes { return Err("session_disconnected"); }
    if s.state != State::Running { return Err("busy"); }
    Ok(())
}

/// Waits until the program that was started has said that it is there: one that ends as soon as it began was started too, and nothing is given to it or ended for it. A start of Codex waits by itself, and
/// a local model is in the host. Claude that says nothing for so long is taken for one that is there; agy has no conversation then. `wanted` says why it is not waited for any more.
pub(super) fn opens_up(found: &Arc<Mutex<Session>>, within: Duration, wanted: &dyn Fn() -> Result<(), &'static str>) -> Result<(), &'static str> {
    let end = Instant::now() + within;
    loop {
        wanted()?;
        {
            let s = found.lock().unwrap();
            is_there(&s)?;
            let late = Instant::now() >= end;
            match s.provider {
                "claude" | "agy" if !s.opened && !late => {}
                "agy" if !s.opened => return Err("busy"),
                _ => return Ok(()),
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// No new program came of it: the session is in the conversation it was in, with its goal, and goes on there with all that waits. Where that one does not start either, the session is closed on it and
/// holds everything for the next start. One that the person closed meanwhile is closed.
fn back(shared: &Arc<Shared>, found: &Arc<Mutex<Session>>, before: Before) {
    let end = |s: &mut Session| if s.state == State::Running { crate::lifecycle::end_program(s) };
    let goes_on = {
        let mut s = found.lock().unwrap();
        end(&mut s); // (one that says nothing, or that came for a session that is closed)
        stays(&mut s, before.earlier);
        if s.told.take().is_none() { super::smooth::put_back(shared, &s); } // (words that were to be told stood in the session alone; the registry says that a session with such words is in the conversation before)
        if !before.ran { s.generation = before.prev_generation; } // no process ran at `prev_generation`, so rolling back restores it cleanly
        (s.model, s.settings.cwd, s.offered.said.goal, s.begins_anew) = (before.model, before.cwd, before.goal, super::smooth::waiting(shared, &s.id)); // (it may have stood at the beginning of a new one)
        before.ran && !s.closes && !s.purged
    };
    let runs = goes_on && start_again(shared, found, before.provider).and_then(|()| opens_up(found, BACK_WAIT, &|| Ok(()))).is_ok();
    let mut s = found.lock().unwrap();
    if !runs || s.closes {
        end(&mut s);
        s.set_state(State::Disconnected);
    }
    if before.cut && !s.closes {
        goes_on_first(&mut s);
    }
    crate::input::changed(&mut s);
}

/// The session leaves its conversation for a new one. It is remembered before the program starts: the number of the new one may be written down at any moment from then on, and one written without the other
/// would part the two when Lico ends just then (M33-P51).
fn leaves(s: &mut Session) -> Option<String> {
    let earlier = s.codex_thread.take();
    s.went_on(earlier.clone());
    earlier
}

/// It is in its `earlier` conversation still, or again.
fn stays(s: &mut Session, earlier: Option<String>) {
    s.codex_thread = earlier;
    s.went_on(None); // (what it holds is none it went on from)
}

fn start(shared: &Arc<Shared>, found: &Arc<Mutex<Session>>, provider: &str) -> Result<(), &'static str> {
    match lico_driver::get(provider) {
        Some(driver) => core::start_driver(&driver, shared, found),
        None => core::start_provider(shared, found),
    }
}

/// The same, in the conversation the session holds.
fn start_again(shared: &Arc<Shared>, found: &Arc<Mutex<Session>>, provider: &str) -> Result<(), &'static str> {
    match lico_driver::get(provider) {
        Some(driver) => core::start_driver(&driver, shared, found),
        None => crate::program::of_kind(provider).restart_after_change(&crate::program::handle(shared), found),
    }
}

/// The words of the hand-over. `same`: the program goes on, and with it what runs in the background.
fn spoken(all: &Told, way: Way, cut: bool, failed: bool, same: bool) -> String { hand_over(all, way, cut, failed, same, false) }

/// The ones that stand on the disk while the program goes on: they are for one that is started later, and what ran ended with this one (M36-P02).
fn for_a_later_one(all: &Told, way: Way, cut: bool, failed: bool) -> String { hand_over(all, way, cut, failed, false, true) }

fn hand_over(all: &Told, way: Way, cut: bool, failed: bool, same: bool, lost: bool) -> String {
    let Told { source, name, end, path, held, documents, tasks, swarm, .. } = all;
    let (label, held) = (name.as_deref().unwrap_or(&source.label), *held);
    let text = words(&crate::transfer_words::hhmm_now(), &Handoff { name: label, provider: source.provider, moved: None, folder: source.folder.as_deref(), held, documents, record: path.to_str(), cut, failed, tasks: if same { tasks } else { &[] }, ended: if same { &[] } else { tasks }, goal: None, swarm: swarm.as_ref(), way, same, lost }, end);
    leads(swarm.as_ref(), source.provider).filter(|_| !same).map_or(text.clone(), |lead| format!("{lead}\n{text}")) // (a conversation that goes on is in its mode)
}

/// The word that lets a program go on whose turn was ended. It is no line of the record: the person sees the work go on.
fn go_on_word() -> (String, String) {
    let text = format!("[from lico | {} | go on]\nGo on with the work from where it stopped.", crate::transfer_words::hhmm_now());
    (format!("g-{}", lico_util::random::random_hex(8)), text)
}

/// In the new context, unless something else is waiting for it: the hand-over says already that the work is not done.
fn goes_on(s: &mut Session) {
    if s.waiting.is_empty() {
        s.waiting.push(go_on_word());
    }
}

/// In the conversation it was in, before anything else that waits: nothing else tells it to.
fn goes_on_first(s: &mut Session) {
    s.waiting.insert(0, go_on_word());
}

/// The host becomes its next build, and what its sessions and programs are is being written down: a change that waited for a program hears nothing any more and changes nothing. The new build goes on with it where
/// it stands (`after_a_new_build`).
fn handed_over() -> bool { crate::renew::OVER.load(Ordering::SeqCst) }

/// A turn was ended between two steps and no new context came of it: the work goes on in the conversation it was in.
pub(super) fn goes_on_as_it_was(found: &Arc<Mutex<Session>>) {
    let mut s = found.lock().unwrap();
    if s.going_on && !handed_over() {
        goes_on_first(&mut s);
        crate::input::changed(&mut s); // (a program that is gone gets it with its next start)
    }
}

/// How long Codex may take to begin an empty thread, and how often what is handed over is read again because something was said meanwhile.
const EMPTIES: Duration = Duration::from_secs(60);
const TIMES: usize = 3;

/// As `by_itself` for Codex while something runs in the background (M33-P24): it begins an empty thread in the process that runs. The line of the new context is recorded the moment it is empty, before anything of
/// the new conversation, and the words go with the next message. The session is held, and given up for the wait.
fn in_its_process(shared: &Shared, found: &Arc<Mutex<Session>>, mut s: MutexGuard<Session>) -> Result<(), &'static str> {
    keep_model(&mut s); // (every turn of the new thread carries it)
    let asked = crate::program::of_kind(s.provider).begin_anew(&mut s, Box::new(|s| {
        crate::tokens::forget_fill(&s.id);
        s.begins_anew = true;
        s.begins_context(Begins::HandedOver);
    }));
    s.going_on = asked.is_ok();
    let asked = asked.inspect_err(|_| super::smooth::put_back(shared, &s))?;
    drop(s);
    let done = match asked.recv_timeout(EMPTIES) {
        Ok(Emptied::Yes) => Ok(()),
        _ => Err("option_unavailable"),
    };
    let mut s = found.lock().unwrap();
    if done.is_err() && handed_over() { return Err("stopping"); }
    match done {
        Ok(()) => super::smooth::to_the_first_that_waits(shared, &mut s),
        Err(_) => super::smooth::put_back(shared, &s),
    }
    crate::input::changed(&mut s);
    done
}

/// The session goes on by itself (M33-P17): as `here`, but only when it rests, with no turn of its own, and what is written meanwhile waits (`Session::going_on`). The words of the hand-over are given back:
/// they go with the next message. With `cut` a turn was ended between two steps for it (M33-P41): the session waits already, an answer it owes stays owed, and the work goes on at once. `Ok(None)`: something began while the record was read, and the end of that turn asks again. When the new program does not start, the earlier conversation is taken up again.
pub(super) fn by_itself(shared: &Arc<Shared>, found: &Arc<Mutex<Session>>, cut: bool) -> Result<Option<Duration>, &'static str> {
    let _under_way = UnderWay::begins();
    let stays = |s: &Session| in_place::stays(s) || s.provider == "codex" && s.background > 0;
    let (id, seen, mut same) = { let s = found.lock().unwrap(); (s.id.clone(), (s.next_seq, s.generation), stays(&s)) };
    let began = Instant::now();
    let (Told { source, end, held, tasks, .. }, text, mut s) = loop {
        let all = told(shared, &id, true)?;
        let text = spoken(&all, Way::ByItself, cut, false, same);
        let words = super::smooth::made(shared, &id, all.source.last, &if same { for_a_later_one(&all, Way::ByItself, cut, false) } else { text.clone() })?;
        let s = found.lock().unwrap();
        let rests = continuation::smooth::rests(&s) && crate::input::unseen(&s) == 0 && shorter::lets_go_on(&s) && (s.next_seq, s.generation) == seen;
        let waits = cut && s.going_on && s.state == State::Running && !s.purged && s.generation == seen.1;
        if !rests && !waits { return Ok(None); }
        if same || !stays(&s) {
            words.stands(&s)?; // (before anything is ended)
            break (all, text, s);
        }
        same = true;
    };
    let said = |how: &str| eprintln!("lico-host: went on by itself{how} session={id} program={} background={} sayings={} chars={} held={} ms={}", source.provider, tasks.len(), end.said.len(), text.chars().count(), held.unwrap_or(0), began.elapsed().as_millis());
    if same {
        let codex = source.provider == "codex";
        if codex { super::smooth::for_the_same(shared, &s, &text); } // (it reads them with its next message)
        let done = if !codex { in_place::by_itself(shared, found, s, source.last, &text) } else { in_its_process(shared, found, s) };
        crate::registry::save(shared);
        said(if done.is_ok() { " in its program" } else { " not in its program" });
        return done.map(|()| Some(began.elapsed()));
    }
    s.going_on = true;
    let before = leave(&mut s, false);
    s.begins_anew = true; // (the words stand on the disk: whatever ends here now, the next start opens the new conversation with them)
    drop(s);
    follows(shared, found, before, None, false)?;
    let took = began.elapsed();
    crate::registry::save(shared);
    said("");
    lico_util::heap::trim_heap();
    Ok(Some(took))
}

fn answer(session: &str, generation: u64, path: &Path, kind: &str, name: Option<String>) -> serde_json::Map<String, serde_json::Value> {
    let mut said = obj(json!({"session": session, "generation": generation, "path": path.to_string_lossy(), "kind": kind}));
    if let Some(name) = name {
        said.insert("name".into(), json!(name));
    }
    said
}

/// The line of the new context, unless it stands there already: behind the last record that the words know (they stand on the disk still, so no turn of the new conversation has begun). A turn of a conversation
/// before that one, whole or not, says nothing about it.
pub(super) fn stands_anew(shared: &Shared, s: &mut Session) {
    let begins = |(_, line): &(i64, Vec<u8>)| begun_by(line).is_some();
    let there = match super::smooth::known(shared, &s.id) {
        Some(known) => s.window_after(known).iter().any(begins),
        None => {
            // words of a build before M36-P02, which do not say it: something was answered since the last line, or nothing was
            let (records, mut words) = (s.window_after(-1), false);
            let answered = |(_, line): &(i64, Vec<u8>)| {
                words |= line.starts_with(b">> ") && !line.starts_with(b">> /"); // (a command alone is no word of it)
                words && line == b"[turn completed]"
            };
            records.iter().rposition(begins).is_some_and(|at| !records[at..].iter().any(answered))
        }
    };
    if !there { s.begins_context(Begins::HandedOver); }
}

/// A build of the host before this one ended while the program of the session was changed (`Session::take_over`, M36-P01). A new program that is there gets its words; without one the session is in the
/// conversation it was in, as after a change that failed. What waits goes to the program, or to the next one.
pub(crate) fn after_a_new_build(shared: &Arc<Shared>, found: &Arc<Mutex<Session>>) {
    let mut s = found.lock().unwrap();
    if !s.going_on {
        return;
    }
    let last = s.earlier.last().filter(|e| e.provider == s.provider).map(|e| e.conversation.clone());
    if s.state != State::Running || s.closes {
        if s.state == State::Running {
            crate::lifecycle::end_program(&mut s);
        }
        s.drop_program_approvals();
        s.leads_back();
        s.emptying = None; // (the words on the disk say which conversation its next start begins, `smooth::starts_again`)
        if s.cut && !s.closes {
            goes_on_first(&mut s);
        }
    } else if s.emptying.is_some() {
        return in_place::waits_on(&mut s); // (its program says to this build that it is empty)
    } else if s.told.is_some() {
        if s.codex_thread.is_none() {
            stays(&mut s, last);
        }
        s.begins_context(Begins::HandedOver);
        opens(shared, &mut s);
    } else if s.begins_anew {
        stands_anew(shared, &mut s);
        if s.codex_thread.is_none() {
            stays(&mut s, last);
        }
        if s.cut {
            goes_on(&mut s);
        }
        super::smooth::to_the_first_that_waits(shared, &mut s);
    } else {
        super::smooth::put_back(shared, &s); // it never left its conversation: the words for a new one are for nobody
        if s.cut {
            goes_on_first(&mut s);
        }
    }
    crate::input::changed(&mut s);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_new_conversation_goes_on_with_the_model_the_session_ran_on() {
        for provider in ["claude", "codex"] {
            let mut s = Session::new("s8a8a8a8a".into(), false, &std::env::temp_dir(), 500, 20);
            (s.provider, s.model) = (provider, Some("big-1".into()));
            keep_model(&mut s);
            assert_eq!(s.settings.model.as_deref(), Some("big-1"), "{provider}: what the start and every turn carry");
            s.model = Some("small".into());
            keep_model(&mut s);
            assert_eq!(s.settings.model.as_deref(), Some("big-1"), "{provider}: the choice of the person stays");
        }
    }
}

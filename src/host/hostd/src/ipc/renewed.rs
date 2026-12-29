//! `session.renew` (M31-P07v): a session goes on in an empty context. Its program is ended and started again with no conversation to take up, and is told the end of the earlier one in the form of the
//! owner's start script (`continuation::handoff`). The session stays the one it was: its number, name, folder, account, model, mode, Bot and cards; the earlier conversation stays in the program's own
//! files and is remembered as this session's (`Session::earlier`): it is no card of its own in Chats and no session of its own (the owner's rule, `tests/stage/tests/all/talks/goes_on/one_conversation.rs`). What the program ran in the background ends with it, which is why a conversation can also be compacted instead (`doc/runbooks/session_exit_and_restart.md`). Near the limit
//! the same happens by itself, when nothing would be lost by it (`by_itself`, M33-P17).
//!
//! Nothing is ended before the hand-over is made; when the new program does not start, the session is left closed on its earlier conversation, which a resume brings back.
//!
//! With a `kind` (M33-P09) the conversation goes on in another program, a local model included: a new session of the same name and folder begins with the same words, takes the place of the earlier one
//! in the list, and only then the earlier one is closed. A session that nobody named gets the name of its project (`continuation::naming`), both ways.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;

use super::continued::{read_records, source_of, times_of, Source};
use crate::continuation::handoff::{asked_for_a_swarm, last, leads, output_of, recent, words, Handoff, Last, Swarm, BY_ITSELF};
use crate::continuation::naming::session_name;
use crate::continuation::{self, Head, Times};
use crate::core::{self, Reply, Shared};
use crate::kept::{Earlier, Settings};
use crate::program::Emptied;
use crate::session::{obj, tasks::Task, Origin, Session, State};

/// The documents a folder may have, and whether their beginning is shown: the ones that say where the work stands.
const DOCUMENTS: [(&str, bool); 7] = [("AGENTS.md", false), ("CLAUDE.md", false), ("README.md", false), ("goal.txt", true), ("continue.md", true), ("STATE.md", true), ("PLAN.md", true)];
const FILE_CAP: usize = 8 << 20;
/// How long a program of a driver kind may take to open its new conversation before the model is put back.
const OPEN_WAIT: Duration = Duration::from_secs(10);
/// How much of the last sayings a local model is told: the most, and what a server that does not say how much it holds is told.
const LOCAL_CHARS: usize = 14_000;
const LOCAL_UNKNOWN: usize = 4_000;
/// The line that stands where the new context begins; the chat shows it and not the words of the hand-over.
const BEGINS: &str = "[new context] The conversation goes on from here with an empty context; its last turns were handed over.";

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

/// agy begins a conversation on the model of its own settings: the one the session ran on is chosen again. A refusal is said in the record (`choices`) and changes nothing else.
fn choose_again(shared: &Arc<Shared>, found: &Arc<Mutex<Session>>, id: &str, model: Option<String>) {
    let end = Instant::now() + OPEN_WAIT;
    while found.lock().unwrap().codex_thread.is_none() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    let (now, generation) = { let s = found.lock().unwrap(); (s.model.clone(), s.generation as i64) };
    if let Some(model) = model.filter(|m| now.as_ref() != Some(m)) {
        if let Err(code) = super::choices::choose(shared, id, generation, Some(&model), None, None) {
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

fn told(shared: &Arc<Shared>, session: &str, by_itself: bool) -> Result<Told, &'static str> {
    let running = core::find(shared, session).ok_or("unknown_session")?.lock().unwrap().tasks.running().to_vec();
    let source = source_of(shared, session)?;
    let (records, first) = read_records(&source)?;
    let end = if by_itself { recent(&records, BY_ITSELF) } else { last(&records) };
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
    drop((records, runs, approx));
    let at = lico_util::time::civil(now, offset);
    let (date, time) = (format!("{:04}{:02}{:02}", at.year, at.month, at.day), format!("{:02}{:02}{:02}", at.hour, at.minute, at.second));
    let title = crate::project_file::title(&source.label, &source.label);
    let origin = crate::handoff::Origin { project: source.project.as_deref(), title: &title };
    let path = crate::handoff::put(&shared.cfg.handoff_dir, &origin, &source.id, &date, &time, crate::transfer::id7(&source.id), "record", whole.text.as_bytes()).map_err(|error| {
        eprintln!("lico-host: renewed: the record was not stored ({:?})", error.kind());
        "busy"
    })?;
    crate::handoff::sweep(&shared.cfg.handoff_dir, now as u64);
    let held = crate::tokens::fill(&source.id).map(|(used, _)| used);
    let documents = documents(source.folder.as_deref());
    Ok(Told { name: name_for(shared, &source), source, end, path, held, documents, tasks, swarm, swarm_works })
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
        let s = found.lock().unwrap();
        core::check_generation(&s, Some(generation))?;
        if s.state == State::Exited {
            return Err("session_exited");
        }
        if s.provider != "local" && s.codex_thread.is_none() {
            return Err("no_conversation_yet");
        }
        s.provider
    };
    match kind.unwrap_or(provider) {
        "local" => elsewhere(shared, session, generation, "local", target),
        kind if kind == provider => here(shared, &found, session, generation),
        kind => elsewhere(shared, session, generation, kind, Settings::default()),
    }
}

/// The same session, its program started again with no conversation.
fn here(shared: &Arc<Shared>, found: &Arc<Mutex<Session>>, session: &str, generation: i64) -> Reply {
    let all = told(shared, session, false)?;
    let Told { source, name, end, path, held, documents, tasks, swarm, .. } = &all;
    begin(shared, found, generation, &all, false, &|cut, generation| {
        let label = name.as_deref().unwrap_or(&source.label);
        let text = words(&crate::transfer_words::hhmm_now(), &Handoff { name: label, provider: source.provider, moved: None, folder: source.folder.as_deref(), held: *held, documents, record: path.to_str(), cut, tasks: &[], ended: tasks, goal: None, swarm: swarm.as_ref(), by_itself: false, given: false }, end);
        crate::input::send_led(shared, &source.id, &format!("c-{}", lico_util::random::random_hex(8)), leads(swarm.as_ref(), source.provider), &text)?;
        Ok(answer(&source.id, generation, path, source.provider, name.clone()))
    })
}

/// A session that is off goes on in an empty context with the work that another session gives it (M33-P51): as `here`, with no turn of its own. The words of the hand-over stand before the message that `give`
/// sends. A conversation with nothing in it is opened as it is.
pub(super) fn with_work(shared: &Arc<Shared>, session: &str, give: &dyn Fn() -> Reply) -> Reply {
    let found = core::find(shared, session).ok_or("unknown_session")?;
    let generation = { let s = found.lock().unwrap(); if s.state != State::Disconnected { return Err("busy") }; s.generation as i64 };
    if super::smooth::waiting(shared, session) {
        return Err("no_conversation_yet"); // it stands at the beginning of its new conversation already, and the words wait there
    }
    let all = told(shared, session, true)?;
    super::smooth::waits(shared, session, &spoken(&all, false, true))?;
    let begun = std::cell::Cell::new(false);
    let done = begin(shared, &found, generation, &all, true, &|_, _| { begun.set(true); give() });
    if !begun.get() {
        super::smooth::removed(shared, session); // it is closed on its earlier conversation, which knows all of it
    }
    done
}

/// The program of the session starts again with no conversation, the line of the new context is written, and `say` gives it its first words (whether a turn was cut, and the generation). `quiet`: these are not Lico's own.
fn begin(shared: &Arc<Shared>, found: &Arc<Mutex<Session>>, generation: i64, all: &Told, quiet: bool, say: &dyn Fn(bool, u64) -> Reply) -> Reply {
    let Told { source, name, end, held, swarm_works, .. } = all;
    let (cut, earlier, chosen, model, goal) = {
        let mut s = found.lock().unwrap();
        core::check_generation(&s, Some(generation))?; // it may have been closed or started again while the record was read
        let goal = s.offered.said.goal.take(); // (Codex; the program has it with the earlier conversation only)
        let cut = s.busy || *swarm_works || goal.as_ref().is_some_and(|goal| goal.active());
        if s.state == State::Running {
            crate::lifecycle::end_program(&mut s);
        }
        let (chosen, model) = (s.settings.model.clone(), s.model.clone());
        keep_model(&mut s);
        s.waiting.clear(); // (it was for the conversation that ends here; its words are in the record)
        s.generation += 1; // every target of the old execution is stale from now on
        (cut, leaves(&mut s), chosen, model, goal)
    };
    let started = start(shared, found, source.provider);
    if source.provider == "claude" {
        found.lock().unwrap().settings.model = chosen; // the choice of the session stays what the person made it; the conversation goes on with the model it runs on (M31-P03)
    }
    if let Err(code) = started {
        let mut s = found.lock().unwrap();
        stays(&mut s, earlier);
        s.set_state(State::Disconnected);
        return Err(code);
    }
    crate::tokens::forget_fill(&source.id);
    match source.provider {
        "agy" => choose_again(shared, found, &source.id, model),
        _ => found.lock().unwrap().model = model,
    }
    core::open_tab(shared, found);
    let mut s = found.lock().unwrap();
    s.settings.name = name.clone();
    s.begins_anew |= quiet;
    if quiet && s.codex_thread.is_none() {
        stays(&mut s, earlier); // (as in `by_itself`: Claude names a conversation with its first answer)
    }
    s.append(BEGINS.as_bytes().to_vec());
    let generation = s.generation;
    drop(s);
    let said = say(cut, generation)?;
    if let Some(goal) = goal {
        crate::program::of_kind(source.provider).carry_goal(&mut found.lock().unwrap(), &goal); // (after the words: a goal at work begins a turn of its own when none runs)
    }
    crate::registry::save(shared);
    eprintln!("lico-host: renewed session={} program={} sayings={} held={}", source.id, source.provider, end.said.len(), held.unwrap_or(0));
    lico_util::heap::trim_heap();
    Ok(said)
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

/// The words for a conversation that goes on by itself, or (`given`) with the work of another session: they stand before the next message.
fn spoken(all: &Told, cut: bool, given: bool) -> String {
    let Told { source, name, end, path, held, documents, tasks, swarm, .. } = all;
    let (label, held) = (name.as_deref().unwrap_or(&source.label), *held);
    let text = words(&crate::transfer_words::hhmm_now(), &Handoff { name: label, provider: source.provider, moved: None, folder: source.folder.as_deref(), held, documents, record: path.to_str(), cut, tasks: if given { &[] } else { tasks }, ended: if given { tasks } else { &[] }, goal: None, swarm: swarm.as_ref(), by_itself: !given, given }, end);
    leads(swarm.as_ref(), source.provider).map_or(text.clone(), |lead| format!("{lead}\n{text}"))
}

/// The word that lets a program go on whose turn was ended between two steps, unless something else is waiting for it. It is no line of the record: the person sees the work go on.
fn goes_on(s: &mut Session) {
    if s.waiting.is_empty() {
        let text = format!("[from lico | {} | go on]\nGo on with the work from where it stopped.", crate::transfer_words::hhmm_now());
        s.wait(&format!("g-{}", lico_util::random::random_hex(8)), text);
    }
}

/// A turn was ended between two steps and no new context came of it: the work goes on in the conversation it was in.
pub(super) fn goes_on_as_it_was(found: &Arc<Mutex<Session>>) {
    let mut s = found.lock().unwrap();
    s.going_on = false;
    if s.state == State::Running && !s.busy {
        goes_on(&mut s);
        crate::input::hand_over(&mut s);
    }
}

/// How long the program may take to empty its conversation while no turn of its own runs, and how often it is asked when one came before it.
const EMPTIES: Duration = Duration::from_secs(60);
const TIMES: usize = 3;

/// Asks the program to empty its conversation. The moment it is empty the line of the new context is recorded, before anything of the new conversation.
fn emptied(shared: &Arc<Shared>, s: &mut Session, text: &str) -> Result<Receiver<Emptied>, &'static str> {
    let shared = shared.clone();
    crate::program::of_kind(s.provider).begin_anew(s, text, Box::new(move |s, inside| {
        crate::tokens::forget_fill(&s.id);
        if !std::mem::replace(&mut s.begins_anew, true) {
            s.append(BEGINS.as_bytes().to_vec()); // (once, also when the words are given again)
        }
        if inside {
            super::smooth::given(&shared, &s.id, s.agent_pid);
        }
    }))
}

/// As `by_itself` while something runs in the background (M33-P24): the program stays and empties its conversation, and the words are put into the new one at once, without a turn, because the end of a
/// task can come before the next message. `make` gives the words again when a turn of the program's own came between.
fn in_place(shared: &Arc<Shared>, found: &Arc<Mutex<Session>>, cut: bool, mut told: Receiver<Emptied>, make: &dyn Fn() -> Result<String, &'static str>) -> Result<(), &'static str> {
    let mut times = 1;
    let done = loop {
        match told.recv_timeout(EMPTIES) {
            Ok(Emptied::Yes) => break Ok(()),
            Ok(Emptied::AfterATurn) if times < TIMES => {
                times += 1;
                match make().and_then(|text| emptied(shared, &mut found.lock().unwrap(), &text)) {
                    Ok(again) => told = again,
                    Err(_) => break Ok(()), // it was told all but its last turn, which the record holds
                }
            }
            Ok(Emptied::AfterATurn) => break Ok(()),
            Err(RecvTimeoutError::Timeout) if found.lock().unwrap().busy => {}
            Ok(Emptied::No) | Err(_) => break Err("option_unavailable"),
        }
    };
    let mut s = found.lock().unwrap();
    if cut && done.is_err() {
        return done; // (`goes_on_as_it_was`)
    }
    s.going_on = false;
    if cut {
        goes_on(&mut s);
    }
    if done.is_ok() {
        super::smooth::to_the_first_that_waits(shared, &mut s);
    }
    if !s.waiting.is_empty() {
        crate::input::hand_over(&mut s);
    }
    done
}

/// The session goes on by itself (M33-P17): as `here`, but only when it rests, with no turn of its own, and what is written meanwhile waits (`Session::going_on`). The words of the hand-over are given back:
/// they go with the next message. With `cut` a turn was ended between two steps for it (M33-P41): the session waits already, an answer it owes stays owed, and the work goes on at once. `Ok(None)`: something began while the record was read, and the end of that turn asks again. When the new program does not start, the earlier conversation is taken up again.
pub(super) fn by_itself(shared: &Arc<Shared>, found: &Arc<Mutex<Session>>, cut: bool, keep: &dyn Fn(&str) -> std::io::Result<()>, drop_kept: &dyn Fn()) -> Result<Option<Duration>, &'static str> {
    let (id, seen) = { let s = found.lock().unwrap(); (s.id.clone(), (s.next_seq, s.generation)) };
    let make = || -> Result<(Told, String), &'static str> {
        let all = told(shared, &id, true)?;
        let text = spoken(&all, cut, false);
        keep(&text).map_err(|_| "busy")?; // (it stands on the disk before anything is ended)
        Ok((all, text))
    };
    let (Told { source, end, held, tasks, .. }, text) = make()?;
    let began = Instant::now();
    let goal;
    let (earlier, chosen, model) = {
        let mut s = found.lock().unwrap();
        let rests = continuation::smooth::rests(&s) && crate::chats::helpers::at_work(&id) == 0 && (s.next_seq, s.generation) == seen;
        let waits = cut && s.going_on && s.state == State::Running && !s.purged && s.generation == seen.1;
        if !rests && !waits {
            drop_kept();
            return Ok(None);
        }
        s.going_on = true;
        if s.background > 0 || s.busy {
            keep_model(&mut s); // (Codex: every turn of the new thread carries it)
            let asked = emptied(shared, &mut s, &text);
            s.going_on = cut || asked.is_ok();
            drop(s);
            let done = asked.and_then(|told| in_place(shared, found, cut, told, &|| make().map(|made| made.1)));
            if done.is_err() {
                drop_kept();
            }
            crate::registry::save(shared);
            eprintln!("lico-host: went on by itself in its program session={id} background={} sayings={} chars={} held={} ms={} done={}", tasks.len(), end.said.len(), text.chars().count(), held.unwrap_or(0), began.elapsed().as_millis(), done.is_ok());
            return done.map(|()| Some(began.elapsed()));
        }
        let owed = cut.then(|| std::mem::take(&mut s.peer_turn));
        crate::lifecycle::end_program(&mut s);
        if let Some(owed) = owed {
            s.peer_turn = owed; // (the end of a program lets go of what it was asked)
        }
        let (chosen, model) = (s.settings.model.clone(), s.model.clone());
        goal = s.offered.said.goal.take();
        keep_model(&mut s);
        s.went_on_from = s.generation;
        s.generation += 1;
        (leaves(&mut s), chosen, model)
    };
    let mut started = start(shared, found, source.provider);
    if source.provider == "claude" {
        found.lock().unwrap().settings.model = chosen;
    }
    if started.is_ok() {
        crate::tokens::forget_fill(&source.id);
        match source.provider {
            "agy" => choose_again(shared, found, &source.id, model),
            _ => found.lock().unwrap().model = model,
        }
    } else {
        drop_kept();
        stays(&mut found.lock().unwrap(), earlier.clone());
        let again = start(shared, found, source.provider);
        if again.is_err() {
            found.lock().unwrap().set_state(State::Disconnected); // closed on its earlier conversation, which a resume brings back
        }
        started = again.and(started);
    }
    let mut s = found.lock().unwrap();
    if let (true, Err(code)) = (cut, started) {
        return Err(code); // (`goes_on_as_it_was`)
    }
    s.going_on = false;
    if let Err(code) = started {
        crate::input::hand_over(&mut s); // to the earlier conversation, which goes on
        return Err(code);
    }
    if s.codex_thread.is_none() {
        stays(&mut s, earlier); // Claude names a conversation with its first answer: until then the session is the one of the earlier one, and can be closed and opened
    }
    s.begins_anew = true;
    s.append(BEGINS.as_bytes().to_vec());
    if let Some(goal) = goal {
        crate::program::of_kind(source.provider).carry_goal(&mut s, &goal); // (it is paused or stopped: one at work is no rest)
    }
    if cut {
        goes_on(&mut s);
    }
    super::smooth::to_the_first_that_waits(shared, &mut s);
    if !s.waiting.is_empty() {
        crate::input::hand_over(&mut s);
    }
    drop(s);
    let took = began.elapsed();
    crate::registry::save(shared);
    eprintln!("lico-host: went on by itself session={} program={} sayings={} chars={} held={} ms={}", source.id, source.provider, end.said.len(), text.chars().count(), held.unwrap_or(0), took.as_millis());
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

/// The record of `source`, each line with the time it was written; nothing when it cannot be read (the hand-over names the file that holds it).
fn lines_above(shared: &Shared, source: &Source) -> Vec<(Vec<u8>, Option<u64>)> {
    let Ok((records, first)) = read_records(source) else { return Vec::new() };
    let (runs, approx) = times_of(shared, &source.id, first, source.last).unwrap_or_default();
    let mut times: Vec<(i64, u64)> = runs.into_iter().chain(approx).collect();
    times.sort_unstable();
    records.into_iter().map(|(seq, line)| (line, times[..times.partition_point(|t| t.0 <= seq)].last().map(|t| t.1))).collect()
}

/// A new session of `kind` takes the place of this one, which is closed when the new one has been told. Whatever fails before that leaves the earlier session as it was.
fn elsewhere(shared: &Arc<Shared>, session: &str, generation: i64, kind: &str, target: Settings) -> Reply {
    if shared.cfg.registry_dir.parent().is_some_and(|state| lico_bots::bots::of_session(state, session).is_some()) {
        return Err("bot_pinned"); // a pinned Bot is its session
    }
    let found = core::find(shared, session).ok_or("unknown_session")?;
    let mut chosen = target;
    if kind == "local" && chosen.target.is_none() {
        let s = found.lock().unwrap();
        if s.provider != "local" {
            return Err("bad_request"); // which server and which model is the person's to say
        }
        (chosen.target, chosen.model, chosen.effort) = (s.settings.target.clone(), s.settings.model.clone(), s.settings.effort.clone());
    }
    let Told { source, name, mut end, path, held, mut documents, tasks, swarm, swarm_works, .. } = told(shared, session, false)?;
    if let Some(target) = chosen.target.as_mut().filter(|_| source.provider != "local") {
        target.pane_host = lico_driver::PaneHost::Local; // the folder is of this computer, wherever the model runs
    }
    let mut record = path.to_str();
    if let Some(target) = &chosen.target {
        let room = match target.context_tokens as usize {
            0 => LOCAL_UNKNOWN,
            holds => (holds / 2).min(LOCAL_CHARS),
        };
        end.fit(room);
        documents.retain(|(_, beginning)| room >= LOCAL_UNKNOWN && beginning.is_some());
        record = None; // it opens no file
    }
    (chosen.cwd, chosen.name) = (source.folder.clone(), name.clone());
    let made = crate::new_session::session_create(shared, kind, 0, 0, shared.cfg.payload, None, source.mode, chosen)?;
    let new = made.get("session").and_then(|v| v.as_str()).ok_or("busy")?.to_string();
    let begun = core::find(shared, &new).ok_or("unknown_session")?;
    let undo = |code: &'static str| {
        let generation = begun.lock().unwrap().generation as i64;
        let _ = core::session_purge(shared, &new, generation);
        code
    };
    let (cut, repo, goal) = {
        let s = found.lock().unwrap();
        let goal = s.offered.said.goal.clone();
        (s.busy || swarm_works || goal.as_ref().is_some_and(|goal| goal.active()), s.settings.worktree_repo.is_some(), goal)
    };
    let label = name.as_deref().unwrap_or(&source.label);
    let text = words(&crate::transfer_words::hhmm_now(), &Handoff { name: label, provider: source.provider, moved: Some(kind), folder: source.folder.as_deref(), held, documents: &documents, record, cut, tasks: &[], ended: &tasks, goal: goal.as_ref().map(|goal| (goal.whole.as_str(), goal.active())), swarm: swarm.as_ref().filter(|_| kind != "local"), by_itself: false, given: false }, &end);
    let above = lines_above(shared, &source);
    let now = {
        let from = { let s = found.lock().unwrap(); (s.earlier.clone(), Earlier { provider: s.provider.to_string(), account: s.account.clone(), conversation: s.codex_thread.clone().unwrap_or_else(|| s.id.clone()) }, s.auto_title.clone()) };
        let mut s = begun.lock().unwrap();
        s.went_on_from_all(from.0.into_iter().chain([from.1]).collect());
        s.auto_title = s.auto_title.take().or(from.2);
        for (line, at) in above {
            s.append_at(line, at); // the earlier conversation stands above the line, as in a session that goes on in the same program (M33-P34)
        }
        s.append(BEGINS.as_bytes().to_vec());
        s.generation
    };
    crate::input::send(shared, &new, None, &format!("c-{}", lico_util::random::random_hex(8)), &text, Origin::Host, None).map_err(undo)?;
    super::decisions::hand_over(shared, &source.id, &new);
    let _ = crate::place::place(shared, &new, Some(&source.id)); // (the tab stands where the earlier one stood)
    found.lock().unwrap().waiting.clear();
    if let Err(code) = crate::lifecycle::session_close_opts(shared, &source.id, generation, repo.then_some("keep"), false, true) {
        eprintln!("lico-host: renewed: the earlier session was not closed session={} cause={code}", source.id); // both are there: the person sees it and closes it
    }
    crate::registry::save(shared);
    eprintln!("lico-host: renewed from={} to={new} program={kind} sayings={} held={}", source.id, end.said.len(), held.unwrap_or(0));
    lico_util::heap::trim_heap();
    Ok(answer(&new, now, &path, kind, name))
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

//! `session.renew` (M31-P07v): a session goes on in an empty context. Its program is ended and started again with no conversation to take up, and is told the end of the earlier one in the form of the
//! owner's start script (`continuation::handoff`). The session stays the one it was: its number, name, folder, account, model, mode, Bot and cards; the earlier conversation stays in the program's own
//! files and in the Chats list. What the program ran in the background ends with it, which is why a conversation can also be compacted instead (`doc/runbooks/session_exit_and_restart.md`).
//!
//! Nothing is ended before the hand-over is made; when the new program does not start, the session is left closed on its earlier conversation, which a resume brings back.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;

use super::continued::{read_records, source_of, times_of};
use crate::continuation::handoff::{last, words, Handoff};
use crate::continuation::{self, Head, Times};
use crate::core::{self, Reply, Shared};
use crate::session::{obj, Origin, Session, State};

/// The documents a folder may have, and whether their beginning is shown: the ones that say where the work stands.
const DOCUMENTS: [(&str, bool); 7] = [("AGENTS.md", false), ("CLAUDE.md", false), ("README.md", false), ("goal.txt", true), ("continue.md", true), ("STATE.md", true), ("PLAN.md", true)];
const FILE_CAP: usize = 8 << 20;
/// How long a program of a driver kind may take to open its new conversation before the model is put back.
const OPEN_WAIT: Duration = Duration::from_secs(10);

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

pub(super) fn run(shared: &Arc<Shared>, session: &str, generation: i64) -> Reply {
    crate::held::refuse_resume(shared, session)?;
    crate::put_away::refuse_resume(shared, session)?;
    let found = core::find(shared, session).ok_or("unknown_session")?;
    {
        let s = found.lock().unwrap();
        core::check_generation(&s, Some(generation))?;
        if s.state == State::Exited {
            return Err("session_exited");
        }
        if s.codex_thread.is_none() {
            return Err("no_conversation_yet");
        }
    }
    let source = source_of(shared, session)?;
    let (records, first) = read_records(&source)?;
    let end = last(&records);
    if end.said.is_empty() {
        return Err("no_conversation_yet");
    }
    let (runs, approx) = times_of(shared, &source.id, first, source.last)?;
    let now = crate::session::now_secs() as i64;
    let offset = lico_util::time::utc_offset(now);
    let head = Head { id: &source.id, label: &source.label, provider: source.provider, folder: source.folder.as_deref(), oldest: first.max(source.oldest), code: "", offset, outside: false };
    let whole = continuation::build(&head, &records, &Times { runs: &runs, approx: &approx }, FILE_CAP);
    drop((records, runs, approx));
    let at = lico_util::time::civil(now, offset);
    let (date, time) = (format!("{:04}{:02}{:02}", at.year, at.month, at.day), format!("{:02}{:02}{:02}", at.hour, at.minute, at.second));
    let path = crate::handoff::store(&shared.cfg.handoff_dir, &source.id, &date, &time, crate::transfer::id7(&source.id), "record", whole.text.as_bytes()).map_err(|error| {
        eprintln!("lico-host: renewed: the record was not stored ({:?})", error.kind());
        "busy"
    })?;
    crate::handoff::sweep(&shared.cfg.handoff_dir, now as u64);
    let held = crate::tokens::fill(&source.id).map(|(used, _)| used);
    let documents = documents(source.folder.as_deref());

    let (cut, earlier, chosen, model) = {
        let mut s = found.lock().unwrap();
        core::check_generation(&s, Some(generation))?; // it may have been closed or started again while the record was read
        let cut = s.busy;
        if s.state == State::Running {
            crate::lifecycle::end_program(&mut s);
        }
        let (chosen, model) = (s.settings.model.clone(), s.model.clone());
        keep_model(&mut s);
        s.waiting.clear(); // (it was for the conversation that ends here; its words are in the record)
        s.generation += 1; // every target of the old execution is stale from now on
        (cut, s.codex_thread.take(), chosen, model)
    };
    let started = match lico_driver::get(source.provider) {
        Some(driver) => core::start_driver(&driver, shared, &found),
        None => core::start_provider(shared, &found),
    };
    if source.provider == "claude" {
        found.lock().unwrap().settings.model = chosen; // the choice of the session stays what the person made it; the conversation goes on with the model it runs on (M31-P03)
    }
    if let Err(code) = started {
        let mut s = found.lock().unwrap();
        s.codex_thread = earlier;
        s.set_state(State::Disconnected);
        return Err(code);
    }
    crate::tokens::forget_fill(&source.id);
    match source.provider {
        "agy" => choose_again(shared, &found, &source.id, model),
        _ => found.lock().unwrap().model = model,
    }
    core::open_tab(shared, &found);
    let text = words(&crate::transfer_words::hhmm_now(), &Handoff { name: &source.label, provider: source.provider, folder: source.folder.as_deref(), held, documents: &documents, record: path.to_str(), cut }, &end);
    let generation = {
        let mut s = found.lock().unwrap();
        s.append("[new context] The conversation goes on from here with an empty context; its last turns were handed over.".as_bytes().to_vec());
        s.generation
    };
    crate::input::send(shared, &source.id, None, &format!("c-{}", lico_util::random::random_hex(8)), &text, Origin::Host, None)?;
    crate::registry::save(shared);
    eprintln!("lico-host: renewed session={} program={} sayings={} held={}", source.id, source.provider, end.said.len(), held.unwrap_or(0));
    lico_util::heap::trim_heap();
    Ok(obj(json!({"session": source.id, "generation": generation, "path": path.to_string_lossy()})))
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

//! `session.choices` and `session.choose` (M25-P14): the model and the effort of a live session, the same two operations for Claude, Codex and agy.
//!
//! `choices` says what the session runs on now and what its program offers; `choose` changes the model and/or the effort of a session that is idle. The lists and their checks are
//! the component `lico-offered` (a leaf); this file is what ties them to a session: the state it must be in, how each program is told, and what is kept.
//!
//! - **Claude** is told by two control requests on the pipe it already has (`set_model`, `apply_flag_settings`) and the host waits for the answers; the choice is kept in the session's
//!   settings, so a restart or a resume starts with it. A session that is disconnected takes the choice into its settings and the next start applies it.
//! - **Codex** has the choice carried by every following `turn/start` (`codex.rs`): the host keeps it in `offered` and says nothing to the program now.
//! - **agy** is told by `session/set_config_option` (one request for the model, one for the effort) through the driver link; the program's refusal (a level a model does not offer)
//!   is the program's own words, cleaned and put in the transcript, and the answer is `option_unavailable`.
//!
//! While a turn runs, or an approval waits, a choice is checked and kept (`Session::choice`, the reply's `chosen_next`), and is carried out when the turn ends (`turn_over`, M33-P05): a model
//! changed under a running turn is not defined for the three programs. The later choice takes the place of the earlier one, and choosing what the session has takes it away.

use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

use crate::core::{check_generation, find, Reply, Shared};
use lico_offered::{self as offered, Model};
use crate::session::{obj, Session, State};

/// What went wrong with a request to the program: the host could not send it (a code), or the program refused it (its words).
enum Failure {
    Code(&'static str),
    Words(String),
}

/// What the lists may need that the session does not hold, asked before its lock is taken (a program is asked once and the answer kept, and no session lock is held while it is): what the
/// host asked the program for itself when no live session of it has said (`offered_probe`), and for Claude the help text.
#[derive(Default)]
struct Outside {
    help: Option<crate::folders::Help>,
    asked: Vec<Model>,
}

/// Where the lists of the session come from, in this order: `program` (what its own program said: a live session, and agy always), `asked` (what the host asked the program for itself),
/// `help` (for Claude, the aliases of its help text), `none` (nothing said). The reply names it, so that a person or a test sees which of the three stands.
fn source(s: &Session, outside: &Outside) -> &'static str {
    if s.offered.ready || s.provider == "agy" {
        "program"
    } else if !outside.asked.is_empty() {
        "asked"
    } else if outside.help.is_some() {
        "help"
    } else {
        "none"
    }
}

fn lists(s: &Session, outside: &Outside) -> Vec<Model> {
    match (source(s, outside), &outside.help) {
        ("asked", _) => outside.asked.clone(),
        ("help", Some(h)) => offered::from_claude(&h.models, &h.efforts),
        _ => s.offered.models.clone(),
    }
}

const LOCAL_EFFORTS: [&str; 5] = ["none", "low", "medium", "high", "xhigh"];

/// What the session runs on now, as an id of the list: Claude's chosen alias (or the program's own choice), the others the program's word.
pub(super) fn current(s: &Session) -> (Option<String>, Option<String>) {
    match s.provider {
        "claude" => (Some(s.settings.model.clone().unwrap_or_else(|| offered::DEFAULT.to_string())), s.settings.effort.clone().or_else(|| s.offered.effort.clone())),
        "codex" => (s.settings.model.clone().or_else(|| s.model.clone()), s.settings.effort.clone().or_else(|| s.offered.effort.clone())),
        "local" => (s.model.clone().or_else(|| s.settings.model.clone()), s.settings.effort.clone()),
        _ => (s.offered.model.clone(), s.offered.effort.clone()),
    }
}

/// A turn that has not ended: it runs, or it waits for an approval.
pub(super) fn in_turn(s: &Session) -> bool {
    s.state == State::Running && (s.busy || !s.approvals.is_empty())
}

fn body(s: &Session, models: &[Model], ready: bool, source: &str, roles: Option<Value>) -> Reply {
    let (model, effort) = current(s);
    let busy = in_turn(s);
    let efforts: Vec<String> = if s.provider == "local" {
        LOCAL_EFFORTS.iter().map(|e| (*e).to_string()).collect()
    } else {
        offered::union(models)
    };
    let listed: Vec<Value> = models.iter().map(|m| json!({"id": m.id, "name": m.name, "efforts": m.efforts})).collect();
    let mut reply = json!({
        "session": s.id, "generation": s.generation, "provider": s.provider, "ready": ready, "source": source, "busy": busy,
        "model": model, "effort": effort, "models": listed, "efforts": efforts,
    });
    let commands: Vec<Value> = s.offered.said.commands.iter().map(|c| json!({"insert": c.insert, "about": c.about, "hint": c.hint})).collect();
    if !commands.is_empty() {
        reply["commands"] = json!(commands); // what may be written after `/` (M31-P07y)
    }
    if let Some(on) = ultracode(s) {
        reply["ultracode"] = json!(on);
    }
    if let Some(next) = s.choice.entry() {
        reply["chosen_next"] = next; // chosen while a turn runs, and not in use before it ends
    }
    if let Some(roles) = roles {
        reply["roles"] = roles; // an agy session: the planner and the executor of an Orchestrator, as the settings of its home name them (`ipc/roles.rs`)
    }
    Ok(obj(reply))
}

/// Whether Claude's orchestration is on; none when the program does not offer it. A program that does not run has not said: what the person chose stands.
fn ultracode(s: &Session) -> Option<bool> {
    let running = s.state == State::Running;
    (s.provider == "claude").then(|| if running { s.offered.said.ultracode } else { Some(s.settings.ultracode).filter(|on| *on || s.offered.said.ultracode.is_some()) }).flatten()
}

/// A session that has these two operations: a provider session of Claude, Codex, agy, or a live/disconnected `local` session that accepts effort switches.
fn eligible(s: &Session) -> Result<(), &'static str> {
    if !matches!(s.provider, "claude" | "codex" | "agy" | "local") {
        return Err("option_unavailable");
    }
    if s.state == State::Exited {
        return Err("session_exited");
    }
    Ok(())
}

/// The question to a program that is not running for a session: its models, from the program the host is set up with (`offered_probe::models`; a double in the tests).
type Ask<'a> = &'a dyn Fn(&str, &std::path::Path, &[String]) -> Vec<Model>;

/// What is asked outside the session for its lists. Only a session that is not connected is given the host's question: a running session has a program that is about to say it itself
/// (the answer comes within a moment of the start), and agy always says it itself.
fn outside(shared: &Shared, found: &Arc<Mutex<Session>>, ask: Ask) -> Outside {
    let (provider, own, running) = {
        let s = found.lock().unwrap();
        (s.provider, s.offered.ready, s.state == State::Running)
    };
    let (program, args) = match provider {
        "claude" => (&shared.cfg.claude, &shared.cfg.claude_args),
        "codex" => (&shared.cfg.codex, &shared.cfg.codex_args),
        _ => return Outside::default(),
    };
    let asked = if own || running { Vec::new() } else { ask(provider, program, args) };
    Outside { help: (provider == "claude" && !own && asked.is_empty()).then(|| crate::folders::claude_help(shared)), asked }
}

pub fn choices(shared: &Shared, session: &str) -> Reply {
    let found = find(shared, session).ok_or("unknown_session")?;
    let outside = outside(shared, &found, &crate::offered_probe::models);
    let roles = super::roles::listed(shared, &found); // read before the lock of the session is taken: it is a file
    let s = found.lock().unwrap();
    eligible(&s)?;
    if s.provider == "local" {
        return body(&s, &[], true, "program", None);
    }
    let models = lists(&s, &outside);
    let ready = s.provider == "claude" || s.offered.ready || !outside.asked.is_empty();
    body(&s, &models, ready, source(&s, &outside), roles)
}

/// One request to the program of the session, and the wait for its answer; no session lock is held while it waits (the reader of the program needs it to deliver the answer).
fn ask(found: &Arc<Mutex<Session>>, what: &str, value: &str) -> Result<Value, Failure> {
    let (token, rx) = offered::waiter();
    let sent = {
        let mut s = found.lock().unwrap();
        if s.provider == "claude" {
            crate::program::of_kind("claude").control(&mut s, &token, what, value)
        } else {
            match s.driver.as_mut() {
                Some(link) => link.choose(&token, what, value),
                None => Err("session_disconnected"),
            }
        }
    };
    if let Err(code) = sent {
        offered::forget(&token);
        return Err(Failure::Code(code));
    }
    offered::wait(&token, &rx).map_err(Failure::Words)
}

fn refused(found: &Arc<Mutex<Session>>, what: &str, failure: Failure) -> &'static str {
    match failure {
        Failure::Code(code) => code,
        Failure::Words(words) => {
            let mut s = found.lock().unwrap();
            let line = format!("[{what} not changed] {}", if words.is_empty() { "no reason given" } else { &words });
            s.append(line.into_bytes()); // what the program said is clean (`offered::answer`); the person sees why
            "option_unavailable"
        }
    }
}

/// The model the program says it runs on after a switch (Claude's answer to `set_model`), when it is a name of the rule of a model; anything else is not put in the header.
fn resolved(answer: Option<&Value>) -> Option<String> {
    answer.and_then(|a| a.get("model")).and_then(Value::as_str).filter(|r| offered::id_ok(r)).map(str::to_string)
}

pub fn choose(shared: &Arc<Shared>, session: &str, generation: i64, model: Option<&str>, effort: Option<&str>, orchestrates: Option<bool>) -> Reply {
    let found = find(shared, session).ok_or("unknown_session")?;
    let outside = outside(shared, &found, &crate::offered_probe::models);
    {
        let mut s = found.lock().unwrap();
        check_generation(&s, Some(generation))?;
        eligible(&s)?;
        crate::held::refuse_if_held(s.provider, s.codex_thread.as_deref())?; // another process drives this conversation: a change of model or effort is a word to its program (M25-P30)
        if in_turn(&s) {
            let models = lists(&s, &outside);
            checked(&s, &models, s.choice.model.clone().or(current(&s).0).as_deref(), model, effort, orchestrates)?;
            let (now_model, now_effort) = current(&s);
            s.choice.choose((now_model.as_ref(), now_effort.as_ref()), &models, model, effort);
            if let Some(on) = orchestrates {
                let now = ultracode(&s);
                s.choice.ultracode = offered::unless_now(on, now.as_ref());
            }
            drop(s);
            return choices(shared, session);
        }
    }
    carry_out(shared, &found, &outside, model, effort, orchestrates)?;
    choices(shared, session)
}

/// Whether the session may have what is asked for; `now` is the model an effort alone is for.
fn checked(s: &Session, models: &[Model], now: Option<&str>, model: Option<&str>, effort: Option<&str>, orchestrates: Option<bool>) -> Result<(), &'static str> {
    if s.provider == "local" {
        if model.is_some() {
            return Err("option_unavailable");
        }
        let Some(e) = effort else { return Err("bad_request"); };
        if !LOCAL_EFFORTS.contains(&e) {
            return Err("option_unavailable");
        }
    } else if orchestrates.is_some() && ultracode(s).is_none() {
        return Err("option_unavailable");
    } else if orchestrates.is_none() || model.is_some() || effort.is_some() {
        offered::check(s.provider == "claude", models, now, model, effort)?;
    }
    Ok(())
}

/// The switch itself, asked of the program where one runs, kept in the settings, and written in the transcript.
fn carry_out(shared: &Shared, found: &Arc<Mutex<Session>>, outside: &Outside, model: Option<&str>, effort: Option<&str>, orchestrates: Option<bool>) -> Result<(), &'static str> {
    let (provider, connected) = {
        let s = found.lock().unwrap();
        checked(&s, &lists(&s, outside), current(&s).0.as_deref(), model, effort, orchestrates)?;
        let connected = s.state == State::Running;
        if !connected && s.provider == "agy" {
            return Err("session_disconnected"); // a program that is not running has no setting to change, and the next one starts with its own
        }
        (s.provider, connected)
    };
    let mut done: Vec<String> = Vec::new();
    match provider {
        "claude" => {
            if let Some(m) = model {
                let answer = if connected { Some(ask(found, "model", m).map_err(|f| refused(found, "model", f))?) } else { None };
                let mut s = found.lock().unwrap();
                s.settings.model = (m != offered::DEFAULT).then(|| m.to_string());
                if let Some(resolved) = resolved(answer.as_ref()) {
                    s.model = Some(resolved);
                }
                done.push(format!("[model: {m}]"));
            }
            if let Some(e) = effort {
                if connected {
                    ask(found, "effort", e).map_err(|f| refused(found, "effort", f))?;
                }
                found.lock().unwrap().settings.effort = Some(e.to_string());
                done.push(format!("[effort: {e}]"));
            }
            if let Some(on) = orchestrates {
                let word = if on { "on" } else { "off" };
                if connected {
                    ask(found, "ultracode", word).map_err(|f| refused(found, "ultracode", f))?;
                }
                let mut s = found.lock().unwrap();
                (s.settings.ultracode, s.offered.said.ultracode) = (on, Some(on));
                done.push(format!("[ultracode: {word}]"));
            }
        }
        "codex" => {
            let mut s = found.lock().unwrap();
            let models = lists(&s, outside);
            s.choose_for_turns(&models, model, effort);
            done.extend([("model", model), ("effort", effort)].into_iter().filter_map(|(what, value)| Some(format!("[{what}: {}]", value?))));
        }
        "local" => {
            if let Some(e) = effort {
                let mut s = found.lock().unwrap();
                if connected {
                    if let Some(link) = s.driver.as_mut() {
                        link.choose("", "effort", e)?;
                    }
                }
                s.settings.effort = Some(e.to_string());
                if let Some(t) = s.settings.target.as_mut() {
                    t.effort = Some(e.to_string());
                }
                done.push(format!("[effort: {e}]"));
            }
        }
        _ => {
            // agy: the model first (its answer may move the level), then the level; each is the program's own switch, and what it answered is what the session runs on
            if let Some(m) = model {
                ask(found, "model", m).map_err(|f| refused(found, "model", f))?;
                done.push(format!("[model: {m}]"));
            }
            if let Some(e) = effort {
                ask(found, "effort", e).map_err(|f| refused(found, "effort", f))?;
                done.push(format!("[effort: {e}]"));
            }
        }
    }
    {
        let mut s = found.lock().unwrap();
        for line in done {
            s.append(line.into_bytes());
        }
    }
    crate::registry::save(shared);
    Ok(())
}

/// The turn of `session` is over: what was chosen while it ran is carried out. A program that is asked answers on the thread that reads it, which is the one that says the turn is over, so the
/// asking has a thread of its own. An agy session that goes on with a prompt that waited is at its next turn: the choice waits for the end of that one. (Codex has its own place, `codex/after_turn.rs`:
/// before the inputs that waited are sent.)
pub(crate) fn turn_over(shared: &Shared, session: &str) {
    let Some(found) = find(shared, session) else { return };
    let provider = {
        let mut s = found.lock().unwrap();
        if s.choice.is_empty() || s.choosing || s.state != State::Running || (s.provider == "agy" && in_turn(&s)) {
            return;
        }
        s.choosing = true;
        s.provider
    };
    match crate::notify::host() {
        Some(host) if provider != "local" => drop(std::thread::spawn(move || what_waited(&host, &found))),
        _ => what_waited(shared, &found),
    }
}

/// Carries out what waited, each choice on its own: one that is refused is said in the transcript and does not stop the next.
fn what_waited(shared: &Shared, found: &Arc<Mutex<Session>>) {
    let waits = found.lock().unwrap().choice.clone();
    let outside = Outside::default(); // the session is running: its program has said what it offers
    let refused = |what: &str, did: Result<(), &'static str>| {
        if let Err(code) = did {
            let mut s = found.lock().unwrap();
            eprintln!("lico-host: choices: {what} was not changed after the turn session={} cause={code}", s.id);
            s.append(format!("[{what} not changed] what was chosen while the turn ran was not taken: choose it again").into_bytes());
        }
    };
    if let Some(m) = &waits.model {
        refused("model", carry_out(shared, found, &outside, Some(m), None, None));
    }
    if let Some(e) = &waits.effort {
        refused("effort", carry_out(shared, found, &outside, None, Some(e), None));
    }
    if let Some(on) = waits.ultracode {
        refused("ultracode", carry_out(shared, found, &outside, None, None, Some(on)));
    }
    if waits.planner.is_some() || waits.executor.is_some() {
        refused("roles", super::roles::write_both(shared, found, waits.planner.as_deref(), waits.executor.as_deref()));
    }
    let mut s = found.lock().unwrap();
    s.choice.done(&waits);
    s.choosing = false;
}

#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/ipc/choices_tests.rs"]
mod tests;

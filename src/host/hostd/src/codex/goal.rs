//! `/goal` and `/persistent` in a conversation of Codex (`M31-P13`). They are calls of its server and not words to the agent: a goal that the usage limit stopped is lifted only by the person's call, never
//! by the agent. A goal that is active starts turns by itself, so what those turns may do is said to the program before the goal is set to work.

use lico_offered::{goal_word, persistent_models, Goal, GoalWord, PERSISTENT};
use serde_json::{json, Value};

use super::{codex_mut, codex_ref, offers, record, rpc, thread_params, turn_settings, words, Pending};
use crate::core::Shared;
use crate::session::{InputState, Session};

/// What the host asked the program of the goal, and what is to be done with the answer.
pub(super) enum Step {
    AtOpen, // the goal of a conversation that is about to be opened
    Held, // it was at work and is paused for the opening
    Back, // the conversation was not opened: the goal is as it was
    On, // it is set to work, or paused, beside something else
    Asked(String, bool), // the person's command (its request id); `true`: nothing changes by it, so the record says where the goal stands
    Settings(Option<String>, String), // what the next turns run with: the request it answers, and a line for the record
}

impl Step {
    pub(super) fn words(&self) -> Vec<&str> {
        match self {
            Step::AtOpen => vec!["goal", "open"],
            Step::Held => vec!["goal", "held"],
            Step::Back => vec!["goal", "back"],
            Step::On => vec!["goal", "on"],
            Step::Asked(request, tell) => vec!["goal", if *tell { "tell" } else { "asked" }, request],
            Step::Settings(None, line) => vec!["goal", "settings", line],
            Step::Settings(Some(request), line) => vec!["goal", "settings", line, request],
        }
    }

    pub(super) fn of(words: &[String]) -> Option<Step> {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        Some(match words[..] {
            ["open"] => Step::AtOpen,
            ["held"] => Step::Held,
            ["back"] => Step::Back,
            ["on"] => Step::On,
            [how @ ("tell" | "asked"), request] => Step::Asked(request.to_string(), how == "tell"),
            ["settings", line] => Step::Settings(None, line.to_string()),
            ["settings", line, request] => Step::Settings(Some(request.to_string()), line.to_string()),
            _ => return None,
        })
    }
}

/// What the turns that the program starts by itself run with: the mode of the session, and the model and the effort that were chosen.
fn tell_settings(s: &mut Session, thread: &str, step: Step, request: Option<&str>) -> Result<(), &'static str> {
    let ((policy, sandbox), (model, effort)) = (turn_settings(s.mode), offers::chosen(s));
    let mut params = json!({"threadId": thread, "approvalPolicy": policy, "sandboxPolicy": sandbox});
    for (key, value) in [("model", model), ("effort", effort)] {
        if let Some(value) = value {
            params[key] = json!(value);
        }
    }
    call(s, "thread/settings/update", params, step, request)
}

fn call(s: &mut Session, method: &str, params: Value, step: Step, request: Option<&str>) -> Result<(), &'static str> {
    rpc(codex_mut(&mut s.codex).ok_or("session_disconnected")?, method, params, Pending::Goal(step), request.map(str::to_string))
}

/// `change` of the goal, by the person (`user`: the one that lifts a stop at the usage limit) or by the host around an opening.
fn set(s: &mut Session, thread: &str, change: Value, by_person: bool, step: Step, request: Option<&str>) -> Result<(), &'static str> {
    let mut params = json!({"threadId": thread, "origin": if by_person { "user" } else { "automatic" }});
    params.as_object_mut().unwrap().extend(change.as_object().cloned().unwrap_or_default());
    call(s, "thread/goal/set", params, step, request)
}

/// A line of the person that is one of the two commands is carried out here; none: it goes to the agent as it stands.
pub(super) fn take(s: &mut Session, request_id: &str, line: &str) -> Option<Result<(), &'static str>> {
    let word = goal_word(line)?;
    let thread = s.codex_thread.clone()?;
    Some(carry_out(s, &thread, request_id, line, word))
}

fn carry_out(s: &mut Session, thread: &str, request_id: &str, line: &str, word: GoalWord) -> Result<(), &'static str> {
    let known = s.offered.said.goal.clone();
    let state = known.as_ref().map(|goal| goal.state);
    let mine = Some(request_id);
    // `true`: nothing will change, so the record says where the goal stands
    let answer = |tell: bool| Step::Asked(request_id.to_string(), tell);
    let has_own_goal = matches!(word, GoalWord::Set(_)) && known.is_none() && !has_mode(s);
    if has_own_goal || matches!(word, GoalWord::Edit(_)) || (word == GoalWord::Resume && known.is_some()) {
        tell_settings(s, thread, Step::Settings(None, String::new()), None)?;
    }
    match word {
        GoalWord::Resume | GoalWord::Pause if known.is_none() => call(s, "thread/goal/get", json!({"threadId": thread}), answer(true), mine), // a goal that was reached is not begun anew by it
        GoalWord::Show => call(s, "thread/goal/get", json!({"threadId": thread}), answer(true), mine),
        GoalWord::Clear => call(s, "thread/goal/clear", json!({"threadId": thread, "origin": "user"}), answer(known.is_none()), mine),
        GoalWord::Resume => set(s, thread, json!({"status": "active"}), true, answer(state == Some("active")), mine),
        GoalWord::Pause => set(s, thread, json!({"status": "paused"}), true, answer(state == Some("paused")), mine),
        GoalWord::Edit(to) => set(s, thread, json!({"objective": to, "status": "active"}), true, answer(false), mine),
        GoalWord::Persist(on) => persist(s, thread, on, mine),
        // a goal is there already: the words go to the agent, and the goal goes on
        GoalWord::Set(_) if known.is_some() => {
            words(s, request_id, line, Vec::new())?;
            if state != Some("active") {
                set(s, thread, json!({"status": "active"}), true, Step::On, None)?;
            }
            Ok(())
        }
        // as its terminal does it: a model that has the persistent mode is put in it and given the line; any other has a goal of its own
        GoalWord::Set(_) if has_mode(s) => {
            persist(s, thread, true, None)?;
            words(s, request_id, line, Vec::new())
        }
        GoalWord::Set(to) => set(s, thread, json!({"objective": to, "status": "active"}), true, answer(false), mine),
    }
}

fn model_of(s: &Session) -> Option<String> {
    s.settings.model.clone().or_else(|| s.model.clone())
}

fn has_mode(s: &Session) -> bool {
    model_of(s).is_some_and(|m| persistent_models(&s.offered.models).contains(&m.as_str()))
}

/// The persistent mode is an effort of the model: kept as one that the person chose, so every turn carries it.
fn persist(s: &mut Session, thread: &str, on: bool, request: Option<&str>) -> Result<(), &'static str> {
    let model = model_of(s);
    let is_on = s.settings.effort.as_ref().or(s.offered.effort.as_ref()).is_some_and(|e| e == PERSISTENT);
    let said = if on && !has_mode(s) {
        let have = persistent_models(&s.offered.models).join(", ");
        if have.is_empty() { "no model of this Codex has the persistent mode".to_string() } else { format!("this model does not have the persistent mode; {have} has it: choose it with the button of the model, and write /persistent again") }
    } else if on {
        s.settings.effort = Some(PERSISTENT.to_string());
        format!("on ({} {PERSISTENT}): the agent keeps at the work until it is done; /persistent off ends it", model.unwrap_or_default())
    } else if is_on {
        let to = s.offered.said.default_of(model.as_deref()).filter(|e| e != PERSISTENT).unwrap_or_else(|| "medium".to_string());
        let said = format!("off (effort {to})");
        s.settings.effort = Some(to);
        said
    } else {
        "it is off".to_string()
    };
    crate::flags::mark_dirty();
    let said = if request.is_none() && is_on { String::new() } else { format!("[persistent] {said}") };
    tell_settings(s, thread, Step::Settings(request.map(str::to_string), said), request)
}

/// The person ended the turn: a goal that stays active would begin the next one at once.
pub(super) fn stop(s: &mut Session, thread: &str) -> Result<(), &'static str> {
    if s.offered.said.goal.as_ref().is_some_and(Goal::active) { set(s, thread, json!({"status": "paused"}), true, Step::On, None) } else { Ok(()) }
}

/// What the program says of the goal now; the record tells a change and nothing else. While a conversation is being opened the goal is held by the host and nothing is told.
pub(super) fn said(s: &mut Session, goal: &Value) {
    let now = Goal::of(goal);
    let before = std::mem::replace(&mut s.offered.said.goal, now.clone());
    if before == now || codex_ref(&s.codex).is_some_and(|link| link.goal_waits) {
        return;
    }
    crate::flags::mark_dirty();
    let words = match (&now, &before) {
        (Some(goal), _) => goal.told(),
        (None, Some(was)) if goal["status"] == "complete" => format!("[goal] reached: {}", was.objective),
        (None, _) => "[goal] taken away".to_string(),
    };
    record(s, &words);
}

/// A conversation is opened again. Its thread starts read-only (`thread_params`), and a goal that is at work begins its first turn before the settings of the session arrive (measured with 0.180.0), so a goal
/// at work is paused first and set to work again when the settings are told.
pub(super) fn open(s: &mut Session, thread: &str) -> Result<(), &'static str> {
    call(s, "thread/goal/get", json!({"threadId": thread}), Step::AtOpen, None)
}

fn resume(s: &mut Session, thread: &str, cwd: &str) {
    let params = thread_params(s.mode, cwd, Some(thread));
    if let Some(link) = codex_mut(&mut s.codex) {
        let _ = rpc(link, "thread/resume", params, Pending::ThreadResume, None);
    }
}

/// The conversation is open: a goal that was paused for it goes on, but not in a conversation over the person's limit, which the host never sets to work by itself.
pub(super) fn opened(shared: &Shared, s: &mut Session, thread: &str) {
    if !codex_ref(&s.codex).is_some_and(|link| link.goal_waits) {
        return;
    }
    if shared.cfg.registry_dir.parent().is_some_and(|state| crate::guard::over_limit(state, &s.id)) {
        if let Some(link) = codex_mut(&mut s.codex) { link.goal_waits = false; }
        record(s, "[goal] paused, because the conversation is over your limit (/goal resume goes on)");
        return;
    }
    let _ = tell_settings(s, thread, Step::Settings(None, String::new()), None).and_then(|()| set(s, thread, json!({"status": "active"}), false, Step::On, None));
}

/// The goal of the earlier conversation in the new one of the same session, which the program begins with none (M33-P40): whole, and at work, paused or stopped as it was.
pub(super) fn carry(s: &mut Session, goal: &Goal) {
    let Some(thread) = s.codex_thread.clone() else { return };
    let told = if goal.active() { tell_settings(s, &thread, Step::Settings(None, String::new()), None) } else { Ok(()) };
    if let Err(code) = told.and_then(|()| set(s, &thread, goal.carried(), false, Step::On, None)) {
        record(s, &format!("[error] the goal was not taken along ({code}): {}", goal.objective));
    }
}

/// The program would not open the conversation. `true`: a goal that was paused for it is set back first, and the end is told when that is answered.
pub(super) fn not_opened(s: &mut Session) -> bool {
    let Some(thread) = s.codex_thread.clone() else { return false };
    codex_ref(&s.codex).is_some_and(|link| link.goal_waits) && set(s, &thread, json!({"status": "active"}), false, Step::Back, None).is_ok()
}

pub(super) fn answered(s: &mut Session, step: Step, result: &Value, failed: Option<String>, cwd: &str) {
    let goal = result.get("goal").unwrap_or(&Value::Null);
    match (step, failed) {
        (Step::AtOpen, _) => {
            let Some(thread) = s.codex_thread.clone() else { return };
            s.offered.said.goal = Goal::of(goal); // a program that knows no goals answers with an error: there is none
            let at_work = s.offered.said.goal.as_ref().is_some_and(Goal::active);
            if at_work && set(s, &thread, json!({"status": "paused"}), false, Step::Held, None).is_ok() {
                if let Some(link) = codex_mut(&mut s.codex) { link.goal_waits = true; }
            } else {
                resume(s, &thread, cwd);
            }
        }
        (Step::Held, _) => {
            if let Some(thread) = s.codex_thread.clone() { resume(s, &thread, cwd); }
        }
        (Step::Back, _) => {
            if let Some(link) = codex_mut(&mut s.codex) { link.refused = true; }
        }
        (Step::On, failed) => {
            if failed.is_none() { said(s, goal); }
            if let Some(link) = codex_mut(&mut s.codex) { link.goal_waits = false; }
            if let Some(reason) = failed { record(s, &format!("[error] the goal: {reason}")); }
        }
        (Step::Asked(request, tell), None) => {
            taken(s, &request, InputState::Observed);
            said(s, goal);
            if tell {
                let words = s.offered.said.goal.as_ref().map_or("[goal] there is none (/goal and what is to be reached sets one)".to_string(), Goal::told);
                record(s, &words);
            }
        }
        (Step::Asked(request, _), Some(reason)) => {
            taken(s, &request, InputState::Failed);
            record(s, &format!("[error] the goal: {reason}"));
        }
        (Step::Settings(request, line), failed) => {
            // a program that does not know the call is given the settings with the next turn all the same (`start_turn`)
            if let Some(request) = request { taken(s, &request, InputState::Observed); }
            if !line.is_empty() { record(s, &line); }
            if let Some(reason) = failed { record(s, &format!("[error] the settings are told with your next message: {reason}")); }
        }
    }
}

/// The program carried out a command that begins no turn: nothing that is said later is an answer to it.
fn taken(s: &mut Session, request: &str, to: InputState) {
    s.peer_turn.merge_steered_turn();
    s.advance_input(request, to);
}

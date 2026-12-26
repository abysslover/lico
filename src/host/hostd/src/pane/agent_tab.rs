//! Talk with an agent that a person started in a terminal tab (M31-P13, the owner's words of 2026-12-26: a session took a Codex in the tab `t2` for unreachable, and what it typed there stood in the
//! box and was never sent). Such a program is no session of the host. The tool `sessions` lists it under `terminals`, `send` to its tab (`t2`) types the text under the same header another session
//! gets and presses Enter once the text stands in its box (`lico_terminal`, `terminal.input`), and `history` of the tab is its screen. Only a tab in which Claude, Codex or agy runs is talked with:
//! a text of `send` is never typed into a shell, which would run it. The person's two switches hold here as everywhere: the panes of the person, and the talk between sessions.

use super::*;
use crate::transfer_words::{defused, header, hhmm_now, session_label};

/// The longest text, in bytes: with its header it is within one input of a terminal.
const MOST: usize = 60 * 1024;

/// The terminal tab a call of `send` or `history` names, none when it names a session.
fn tab(arguments: &Map<String, Value>) -> Option<&str> {
    ["to", "session"].iter().find_map(|key| arguments.get(*key)).and_then(Value::as_str).map(str::trim).filter(|to| tab_kind(to) == Some(Pane::Terminal))
}

pub(crate) fn named(arguments: &Map<String, Value>) -> bool {
    tab(arguments).is_some()
}

/// The terminals in which an agent runs, as `terminal.list` tells them.
fn running(shared: &Arc<Shared>) -> Vec<Value> {
    let listed = call(shared, "terminal.list", Map::new()).map_or(Value::Null, Value::Object);
    listed["terminals"].as_array().into_iter().flatten().filter(|t| t["agent"].is_string()).cloned().collect()
}

/// What `sessions` says of them; none while the person has the panes switched off.
pub(crate) fn rows(shared: &Arc<Shared>) -> Vec<Value> {
    if !crate::host_settings::agent_panes_enabled(&crate::host_settings::settings_path(&shared.cfg.handoff_dir)) {
        return Vec::new();
    }
    running(shared).iter().map(|t| json!({"id": t["tab"], "kind": t["agent"], "folder": t["cwd"], "title": t["title"]})).collect()
}

/// `send` and `history` of a terminal tab.
pub(crate) fn run(shared: &Arc<Shared>, caller: &str, name: &str, arguments: &Map<String, Value>) -> Result<Answer, String> {
    counted(window(), caller, Instant::now())?;
    switched_on(shared, caller)?;
    if !crate::notify::talk_allowed(shared) {
        return Err("not_allowed: the person is asked about every message between sessions, and there is no such question for a terminal tab; tell the person what you want to say there".into());
    }
    let tab = tab(arguments).unwrap_or_default();
    let Some(program) = running(shared).into_iter().find(|t| t["tab"] == json!(tab)).and_then(|t| t["agent"].as_str().map(str::to_string)) else {
        return Err(format!("no_agent: no Claude, Codex or agy runs in the terminal {tab} now; `sessions` lists under `terminals` those that do"));
    };
    audit(caller, name, tab);
    if name == "history" {
        return read(shared, tab);
    }
    let text = lico_text::leads::agent_text(arguments.get("text").and_then(Value::as_str).unwrap_or_default()).text;
    if crate::wire::shows_nothing(&text) {
        return Err("bad_request: send needs `text` (not empty, and not only characters that draw nothing)".into());
    }
    if text.len() > MOST {
        return Err(format!("too_large: at most {} KiB go into a terminal; write the text to a file and send its path", MOST >> 10));
    }
    let (label, hops) = crate::core::find(shared, caller).map_or((caller.to_string(), 0), |found| {
        let s = found.lock().unwrap_or_else(|p| p.into_inner());
        (session_label(&s), s.incoming_hops)
    });
    if hops + 1 > crate::call_limits::MAX_HOPS {
        return Err(crate::call_limits::refusal(shared, caller, "chain_depth"));
    }
    let head = header(Some((&label, caller)), &hhmm_now(), "text", &lico_util::size::size_text(text.len()));
    call(shared, "terminal.input", request(json!({"tab": tab, "text": format!("{head}\n{}\r", defused(text.trim_end()))})))?;
    of(shared).note(tab, &who(shared, caller), "typed", Instant::now());
    Ok(Answer::Text(json!({"sent": true, "to": tab, "receiver": program, "message": format!("The text stood in the box of the program and Enter was pressed. Its answer does not come here: `history` with session `{tab}` shows its screen.")}).to_string()))
}

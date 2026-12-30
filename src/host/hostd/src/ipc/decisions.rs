//! The tool `decision` of a session and the telling of the person's answers (M27-P02): the glue between the board (a leaf), the tool's own logic (`tools_decision`, a leaf) and the sessions of the host.
//! A part of the `ipc` module, as `bots_ops` is, so that the cycle of the hubs does not grow.
//!
//! The project of a call is **the host's finding**, never an argument: the folder the calling session runs in gives it (`lico_board::project`), so a session cannot name another project's board.
//! A session that runs in no folder (the Bots place) or on another machine has no project here and is not offered the tool.

use serde_json::{Map, Value};
use std::path::Path;
use std::sync::Arc;

use super::session_move::{remote, state_dir};

use crate::core::{self, Shared};

/// Who a card belongs to: the lineage of the session. Today a lineage is one session; the rotation of a session over the person's limit (P12) makes it the chain of a session and its successors, and
/// only this function changes.
pub(crate) fn lineage_of(session: &str) -> String {
    session.to_string()
}

/// The session that takes the notices of a lineage. Today a lineage is one session and this is the identity; the rotation of P12 makes it the newest live session of the chain.
pub(super) fn session_of(lineage: &str) -> String {
    lineage.to_string()
}

/// The folder the session runs in on this machine, or none (the Bots place, another machine, an unknown session).
pub(super) fn folder_of(shared: &Shared, session: &str) -> Option<String> {
    let found = core::find(shared, session)?;
    let s = found.lock().unwrap();
    if remote(shared, &s) {
        return None;
    }
    s.settings.cwd.clone()
}

/// The work of `from` goes on in `to`, in the same folder (`M33-P09`): what it asked and is not finished is the new session's, and the answer comes to it.
pub(super) fn hand_over(shared: &Shared, from: &str, to: &str) {
    let (Some(folder), Ok(state)) = (folder_of(shared, from), state_dir(shared)) else { return };
    let boards = lico_board::boards_for(state);
    let moved = lico_board::project::for_folder(state, Path::new(&folder)).and_then(|project| {
        if !boards.path(&project.id).exists() {
            return Ok(0);
        }
        boards.with(&project.id, |b| b.hand_over(&lineage_of(from), &lineage_of(to)))
    });
    match moved {
        Ok(0) => {}
        Ok(cards) => eprintln!("lico-host: renewed: decisions handed over from={from} to={to} cards={cards}"),
        Err(error) => eprintln!("lico-host: renewed: the decisions were not handed over ({})", error.code()),
    }
}

/// Whether the tool `decision` is offered to the session: it runs in a folder of this machine.
pub(crate) fn offered(shared: &Shared, session: &str) -> bool {
    folder_of(shared, session).is_some()
}

/// The tool `decision`: the card actions of `tools_decision` on the board of the caller's project.
pub(crate) fn tool(shared: &Arc<Shared>, caller: &str, arguments: &Map<String, Value>) -> Result<String, String> {
    let state = state_dir(shared).map_err(str::to_string)?;
    let folder = folder_of(shared, caller).ok_or("this session has no project: it runs in no folder of this machine")?;
    let project = lico_board::project::for_folder(state, Path::new(&folder)).map_err(|e| e.code().to_string())?;
    let lineage = lineage_of(caller);
    let answer = lico_board::boards_for(state).with(&project.id, |b| Ok(lico_board::tools_decision::run(b, &lineage, arguments))).map_err(|e| e.code().to_string())?;
    if let (true, true, Some(found)) = (answer.is_ok(), matches!(arguments.get("action").and_then(Value::as_str), Some("ask" | "replace")), core::find(shared, caller)) {
        found.lock().unwrap().peer_turn.told_of_dashboard = false; // it knows the way: a later question in the text is a new one (M31-P15)
    }
    answer
}

/// The text of a person's input to `session` with the line of the answers that wait put before it, when there are any that this session (this generation) has not been shown: once for each session and
/// generation, kept as events of the board so that a restart does not repeat it. `llm` is the text another listener already made of it. Nothing is sent when nothing waits, and the person's own words are
/// shown as typed (only the text the program reads carries the line). Called for a person's input only.
pub(crate) fn with_waiting_line(shared: &Shared, session: &str, origin: crate::session::Origin, text: &str, llm: Option<String>) -> Option<String> {
    if origin != crate::session::Origin::Person || text.trim_start().starts_with('/') {
        return llm; // a command is one only when it begins the text: the line goes with the next words (M31-P13)
    }
    let Some(folder) = folder_of(shared, session) else { return llm };
    let Ok(state) = state_dir(shared) else { return llm };
    let Ok(project) = lico_board::project::for_folder(state, Path::new(&folder)) else { return llm };
    let boards = lico_board::boards_for(state);
    if !boards.path(&project.id).exists() {
        return llm;
    }
    let generation = core::find(shared, session).map_or(0, |f| f.lock().unwrap().generation);
    let key = format!("{session}/{generation}");
    let Ok(waiting) = boards.with(&project.id, |b| b.waiting_not_shown(&key, lico_board::decision_tell::MAX_WAITING)) else { return llm };
    if waiting.is_empty() {
        return llm;
    }
    let line = lico_board::decision_tell::waiting_text(&crate::transfer::hhmm_now(), &waiting);
    Some(format!("{line}\n{}", llm.as_deref().unwrap_or(text)))
}

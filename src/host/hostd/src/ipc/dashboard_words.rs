//! The Dashboard is where the person decides, and an agent knows it (M31-P15). What it is told when its program starts is `lico_board::asked_in_text::start_words`; here is what happens when a turn
//! ends with a question for the person in the text and no card: the host tells the agent once to put it on the Dashboard.
//!
//! **Once**, until the person writes to the session or the agent makes a card (`PeerTurn::told_of_dashboard`), so that it can never go round in a circle. Never for a turn that answered another session
//! (its question is for that session), for one that was stopped or failed, for a session at work again or waiting at a request, for one that has an open card already, and never in a conversation over
//! the person's limit, which the host does not wake.

use super::session_move::state_dir;
use super::decisions::{folder_of, lineage_of};
use crate::core::{self, Shared};
use crate::session::State;
use lico_board::asked_in_text;
use std::path::Path;

/// A turn of `session` is over.
pub(crate) fn turn_over(shared: &Shared, session: &str) {
    let offered = crate::hooks::offers_tool(shared, session, "decision");
    turn_over_with(shared, session, offered);
}

pub(crate) fn turn_over_with(shared: &Shared, session: &str, offered: bool) {
    let Some(found) = core::find(shared, session) else { return };
    let asked = {
        let mut s = found.lock().unwrap();
        let said = s.peer_turn.take_said();
        let rests = s.state == State::Running && (!s.busy || s.resting) && s.approvals.is_empty() && !s.purged && !s.peer_turn.told_of_dashboard;
        rests && said.is_some_and(|text| asked_in_text::asks(&text))
    };
    if !asked || !offered {
        return;
    }
    let Ok(state) = state_dir(shared) else { return };
    if crate::guard::over_limit(state, session) || has_open_card(shared, state, session) {
        return;
    }
    found.lock().unwrap().peer_turn.told_of_dashboard = true;
    crate::input::notice(shared, session, "dashboard", asked_in_text::reminder());
}

/// Whether a card of this session waits for the person. A board that cannot be read is no reason to wake an agent.
fn has_open_card(shared: &Shared, state: &Path, session: &str) -> bool {
    let Some(folder) = folder_of(shared, session) else { return true };
    let Ok(project) = lico_board::project::for_folder(state, Path::new(&folder)) else { return true };
    let boards = lico_board::boards_for(state);
    if !boards.path(&project.id).exists() {
        return false;
    }
    let mine = lineage_of(session);
    boards.with(&project.id, |b| b.card_list(Some("open"), 0, i64::MAX)).map_or(true, |cards| cards.iter().any(|c| c.asker == mine))
}

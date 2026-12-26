//! `session.archive` (`M31-P07o`): the person puts a conversation away or takes it out again. An archived one is shown and not gone on with: no input reaches it, its program is not started, and
//! `session.create` opens it only to be read (`start: false`). A session of Lico that runs it is closed first, as `session.close` closes it, unless a turn is at work. What is archived is known by
//! `chats::archived`; this file is what the host does with its own sessions.

use std::sync::Arc;

use serde_json::json;

use crate::chats::archived;
use crate::core::{find, Reply, Shared};
use crate::session::{obj, State};

/// `on`: put the conversation away; else take it out.
pub fn archive(shared: &Arc<Shared>, provider: &str, conversation: &str, on: bool) -> Reply {
    let state = shared.cfg.registry_dir.parent().ok_or("settings_failed")?;
    if on {
        let sessions = shared.sessions.read().unwrap().clone();
        let mut open = Vec::new();
        for found in &sessions {
            let s = found.lock().unwrap();
            if s.purged || s.provider != provider || archived::conversation(&s) != conversation {
                continue;
            }
            if s.state == State::Running && s.busy {
                return Err("busy"); // nothing at work is cut
            }
            let told = s.codex_thread.is_some() || lico_driver::get(s.provider).is_some();
            open.push((s.id.clone(), s.generation, s.state, told, s.has_conversation()));
        }
        let bots = lico_bots::bots::load(state).unwrap_or_default();
        if bots.iter().any(|bot| open.iter().any(|(id, ..)| *id == bot.session)) {
            return Err("bot_pinned"); // a pinned Bot always lives
        }
        for (id, generation, _, told, spoken) in open.iter().filter(|(_, _, state, ..)| matches!(state, State::Running | State::Disconnected)) {
            // a session in which nothing was said has no tab to be brought back from Chats, so a close that hides its tab is refused; here it is not lost: its card stays in the archive (M31-P07x)
            // (the program of Claude Code tells its own id with the first turn: until then there is nothing to close by, and the program is ended here)
            if *told {
                crate::lifecycle::session_close_opts(shared, id, *generation as i64, Some("keep"), false, *spoken)?;
            }
            if let Some(found) = find(shared, id).filter(|_| !(*told && *spoken)) {
                let mut s = found.lock().unwrap();
                if !told && s.state == State::Running {
                    crate::lifecycle::end_program(&mut s);
                    crate::program::of_kind(s.provider).note(&mut s, "[session closed]");
                }
                s.tab_closed = true;
                crate::flags::mark_dirty();
            }
            crate::guard::record(id, None); // the memory guard does not bring it back
        }
    }
    archived::set(state, provider, conversation, on)?;
    Ok(obj(json!({"provider": provider, "provider_session": conversation, "archived": on})))
}

/// Refuses to start the program of a session that shows an archived conversation.
pub fn refuse_resume(shared: &Shared, session: &str) -> Result<(), &'static str> {
    match find(shared, session) {
        Some(found) if archived::shown(&found.lock().unwrap()) => Err("archived"),
        _ => Ok(()),
    }
}

//! `session.archive` (`M31-P07o`): the person puts a conversation away or takes it out again. An archived one is shown and not gone on with: no input reaches it, its program is not started, and
//! `session.create` opens it only to be read (`start: false`). A session of Lico that runs it is closed first, as `session.close` closes it, unless a turn is at work and `force` is false. What is
//! archived is known by `chats::archived`; this file is what the host does with its own sessions.

use std::sync::Arc;

use serde_json::json;

use crate::chats::archived;
use crate::core::{find, Reply, Shared};
use crate::session::{obj, State};

/// `on`: put the conversation away; else take it out.
/// `force`: when `on` is true, stop a running turn instead of returning `busy`.
pub fn archive(shared: &Arc<Shared>, provider: &str, conversation: &str, on: bool, force: bool) -> Reply {
    let mut matched = Vec::new();
    let result = archive_inner(shared, provider, conversation, on, force, &mut matched);
    let session = (!matched.is_empty()).then(|| matched.join(","));
    log_archive(provider, conversation, session.as_deref(), on, force, &result);
    result
}

/// Archives or unarchives by Lico session id, resolving `(provider, provider_session)` on the host.
pub fn archive_session(shared: &Arc<Shared>, session: &str, on: bool, force: bool) -> Reply {
    let (provider, conversation) = {
        let found = find(shared, session).ok_or("unknown_session")?;
        let s = found.lock().unwrap();
        if s.purged {
            return Err("unknown_session");
        }
        if !matches!(s.provider, "claude" | "codex" | "agy") {
            return Err("bad_request");
        }
        (s.provider, archived::conversation(&s).to_string())
    };
    archive(shared, provider, &conversation, on, force)
}

fn archive_inner(shared: &Arc<Shared>, provider: &str, conversation: &str, on: bool, force: bool, matched: &mut Vec<String>) -> Reply {
    let state = shared.cfg.registry_dir.parent().ok_or("settings_failed")?;
    let sessions = shared.sessions.read().unwrap().clone();
    let mut open = Vec::new();
    for found in &sessions {
        let s = found.lock().unwrap();
        if s.purged || s.provider != provider || archived::conversation(&s) != conversation {
            continue;
        }
        matched.push(s.id.clone());
        if on {
            if s.state == State::Running && s.busy && !force {
                return Err("busy"); // nothing at work is cut unless forced
            }
            let told = s.codex_thread.is_some() || lico_driver::get(s.provider).is_some();
            open.push((s.id.clone(), s.generation, s.state, told, s.has_conversation()));
        }
    }
    if on {
        for (id, generation, _, told, spoken) in open.iter().filter(|(_, _, state, ..)| matches!(state, State::Running | State::Disconnected)) {
            // a session in which nothing was said has no tab to be brought back from Chats, so a close that hides its tab is refused; here it is not lost: its card stays in the archive (M31-P07x)
            // (the program of Claude Code tells its own id with the first turn: until then there is nothing to close by, and the program is ended here)
            if *told {
                crate::lifecycle::session_close_opts(shared, id, *generation as i64, Some("keep"), false, *spoken)?;
            }
            if let Some(found) = find(shared, id) {
                let mut s = found.lock().unwrap();
                if !told && s.state == State::Running {
                    crate::lifecycle::end_program(&mut s);
                    crate::program::of_kind(s.provider).note(&mut s, "[session closed]");
                }
                if !s.waiting.is_empty() || s.keeps_waiting || s.gone_over {
                    s.drop_waiting(); // queued inputs for a stopped turn must not linger in an archived session
                }
                if !s.tab_closed {
                    s.tab_closed = true;
                    crate::flags::mark_dirty();
                }
            }
            crate::guard::record(id, None); // the memory guard does not bring it back
        }
    }
    archived::set(state, provider, conversation, on)?;
    Ok(obj(json!({"provider": provider, "provider_session": conversation, "archived": on})))
}

/// Formats one concise, secret-free audit line for `host.log` whenever `session.archive` runs.
pub(crate) fn format_archive_audit(
    ts: u64,
    provider: &str,
    conversation: &str,
    session: Option<&str>,
    archived: bool,
    force: bool,
    result: &Reply,
) -> String {
    let outcome = match result {
        Ok(_) => "ok",
        Err(code) => code,
    };
    let sid = session.filter(|s| !s.is_empty()).unwrap_or("-");
    let conv = if conversation.is_empty() { "-" } else { conversation };
    format!("lico-host: archive_audit ts={ts} op=session.archive provider={provider} provider_session={conv} session={sid} archived={archived} force={force} result={outcome}")
}

/// Writes one concise archive audit line to `host.log` (stderr).
fn log_archive(provider: &str, conversation: &str, session: Option<&str>, archived: bool, force: bool, result: &Reply) {
    eprintln!("{}", format_archive_audit(crate::session::now_secs(), provider, conversation, session, archived, force, result));
}

/// Refuses to start the program of a session that shows an archived conversation.
pub fn refuse_resume(shared: &Shared, session: &str) -> Result<(), &'static str> {
    match find(shared, session) {
        Some(found) if archived::shown(&found.lock().unwrap()) => Err("archived"),
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/put_away_tests.rs"]
mod tests;

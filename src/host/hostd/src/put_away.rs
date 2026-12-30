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
mod tests {
    use super::*;
    use crate::test_shared::{world, ONE, TWO};
    use std::sync::Mutex;

    static ARCHIVE_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn busy_session_refuses_without_force_and_stops_cleanly_with_force() {
        let _guard = ARCHIVE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let w = world(&[ONE, TWO]);
        let state = w.shared.cfg.registry_dir.parent().unwrap().to_path_buf();
        archived::open(&state);

        // Session ONE: running & busy with a provider conversation id, queued waiting input, active peer_turn, and approval.
        w.with(ONE, |s| {
            s.provider = "claude";
            s.codex_thread = Some("conv-busy-1".into());
            s.set_state(State::Running);
            s.set_busy(true);
            s.wait("r-wait", "queued stop message".into());
            s.keeps_waiting = true;
            s.peer_turn.begin_call("caller", Some("call-1".into()), 1);
            s.peer_turn.on_record_question();
            s.add_approval(1, "run: ls".into());
            s.append(b"hi".to_vec());
        });

        // Without force: refused as busy, nothing stopped or archived.
        assert_eq!(archive(&w.shared, "claude", "conv-busy-1", true, false).unwrap_err(), "busy");
        assert!(!archived::is("claude", "conv-busy-1"));
        w.with(ONE, |s| {
            assert!(s.state == State::Running);
            assert!(s.busy);
            assert!(!s.tab_closed);
            assert_eq!(s.waiting.len(), 1);
        });

        // With force: stops program, clears busy/waiting/peer_turn/approvals, hides tab, writes archived.json.
        let reply = archive(&w.shared, "claude", "conv-busy-1", true, true).unwrap();
        assert_eq!(reply["archived"], json!(true));
        assert!(archived::is("claude", "conv-busy-1"));
        assert!(state.join("archived.json").exists());
        w.with(ONE, |s| {
            assert!(s.state == State::Disconnected);
            assert!(!s.busy);
            assert!(s.tab_closed);
            assert!(s.waiting.is_empty() && !s.keeps_waiting && !s.gone_over);
            assert!(s.peer_turn.owes_nothing() && s.peer_turn.turns.is_empty());
            assert!(s.approvals.is_empty());
        });
        assert_eq!(refuse_resume(&w.shared, ONE), Err("archived"));

        // Session TWO: running & busy before first turn id (`!told`, uses session id as conversation).
        w.with(TWO, |s| {
            s.provider = "claude";
            s.codex_thread = None;
            s.set_state(State::Running);
            s.set_busy(true);
            s.wait("r-wait-2", "pending".into());
        });
        assert_eq!(archive(&w.shared, "claude", TWO, true, false).unwrap_err(), "busy");
        archive(&w.shared, "claude", TWO, true, true).unwrap();
        assert!(archived::is("claude", TWO));
        w.with(TWO, |s| {
            assert!(s.state == State::Disconnected);
            assert!(!s.busy);
            assert!(s.tab_closed);
            assert!(s.waiting.is_empty());
        });

        // Unarchive clears archived.json state.
        archive(&w.shared, "claude", "conv-busy-1", false, false).unwrap();
        assert!(!archived::is("claude", "conv-busy-1"));
        assert_eq!(refuse_resume(&w.shared, ONE), Ok(()));
        archive(&w.shared, "claude", TWO, false, false).unwrap();
    }

    #[test]
    fn pinned_bot_is_still_refused_even_when_force_is_true() {
        let _guard = ARCHIVE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let w = world(&[ONE]);
        let state = w.shared.cfg.registry_dir.parent().unwrap().to_path_buf();
        archived::open(&state);
        w.with(ONE, |s| {
            s.provider = "agy";
            s.codex_thread = Some("conv-bot-1".into());
            s.set_state(State::Running);
            s.set_busy(true);
        });
        std::fs::write(
            state.join("bots.json"),
            json!({"bots": [{"bot": "0123456789ab", "dir": "/work/demo", "session": ONE, "program": "agy", "created_at": 1, "paused": false, "origin": null, "pinned_at": 1, "former": []}]}).to_string(),
        )
        .unwrap();

        assert_eq!(archive(&w.shared, "agy", "conv-bot-1", true, true).unwrap_err(), "bot_pinned");
        assert!(!archived::is("agy", "conv-bot-1"));
        w.with(ONE, |s| assert!(s.state == State::Running && s.busy));
    }

    #[test]
    fn archive_audit_line_identifies_session_and_force_without_user_text() {
        let ok = Ok(obj(json!({"provider": "agy", "provider_session": "conv-1", "archived": true})));
        assert_eq!(
            format_archive_audit(1_760_000_100, "agy", "conv-1", Some("s0123456789abcdef"), true, true, &ok),
            "lico-host: archive_audit ts=1760000100 op=session.archive provider=agy provider_session=conv-1 session=s0123456789abcdef archived=true force=true result=ok"
        );
        assert_eq!(
            format_archive_audit(1_760_000_101, "agy", "conv-1", Some("s0123456789abcdef"), true, false, &Err("busy")),
            "lico-host: archive_audit ts=1760000101 op=session.archive provider=agy provider_session=conv-1 session=s0123456789abcdef archived=true force=false result=busy"
        );
        assert_eq!(
            format_archive_audit(1_760_000_102, "claude", "c-1", None, false, false, &ok),
            "lico-host: archive_audit ts=1760000102 op=session.archive provider=claude provider_session=c-1 session=- archived=false force=false result=ok"
        );
    }

    #[test]
    fn archive_session_resolves_provider_and_conversation_from_session_id() {
        let w = world(&[ONE]);
        w.with(ONE, |s| {
            s.provider = "agy";
            s.codex_thread = Some("conv-agy-1".into());
            s.state = State::Disconnected;
        });
        let rep = archive_session(&w.shared, ONE, true, false).unwrap();
        assert_eq!((rep["provider"].as_str(), rep["provider_session"].as_str(), rep["archived"].as_bool()), (Some("agy"), Some("conv-agy-1"), Some(true)));
        assert!(w.with(ONE, |s| s.tab_closed));
        assert_eq!(archive_session(&w.shared, "s0000000000000000", true, false).unwrap_err(), "unknown_session");
    }
}

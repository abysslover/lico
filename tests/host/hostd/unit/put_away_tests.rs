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

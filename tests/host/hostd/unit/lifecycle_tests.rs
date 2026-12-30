use super::*;

/// A close while the change that was asked for still opens the other program is an ordinary close, and the change is told of it; without a change nothing is left to be told.
#[test]
fn a_close_while_a_change_was_asked_for_is_told_to_the_change() {
    use crate::test_shared::{world, ONE, TWO};
    let w = world(&[ONE, TWO]);
    for (id, renewing) in [(ONE, true), (TWO, false)] {
        let generation = w.with(id, |s| { (s.provider, s.codex_thread, s.renewing) = ("codex", Some("c".into()), renewing); s.generation as i64 });
        if renewing {
            assert_eq!(session_close_opts(&w.shared, id, generation, Some("remove"), false, false).unwrap_err(), "busy", "a program is starting in that folder");
            assert_eq!(crate::core::session_resume(&w.shared, id, generation).unwrap_err(), "busy");
        }
        session_close_opts(&w.shared, id, generation, None, false, false).unwrap();
        w.with(id, |s| assert!(s.state == State::Disconnected && s.closes == renewing));
    }
}

#[test]
fn resume_audit_line_identifies_caller_trigger_and_ids_without_secrets() {
    let ok = Ok(obj(json!({"session": "s0123456789abcdef", "generation": 2})));
    let line = format_resume_audit(1_760_000_000, "session.resume", "s0123456789abcdef", Some("c-uuid-1"), false, false, Some("gui:card"), &ok);
    assert_eq!(line, "lico-host: resume_audit ts=1760000000 op=session.resume session=s0123456789abcdef resume_id=c-uuid-1 latest=false caller=gui via=card result=ok");
    let http_line = format_resume_audit(1_760_000_001, "session.create", "", Some("c-uuid-2"), false, true, None, &Err("archived"));
    assert_eq!(http_line, "lico-host: resume_audit ts=1760000001 op=session.create session=- resume_id=c-uuid-2 latest=false caller=http via=- result=archived");
    let cli_line = format_resume_audit(1_760_000_002, "session.create", "", None, true, false, Some("cli"), &ok);
    assert_eq!(cli_line, "lico-host: resume_audit ts=1760000002 op=session.create session=s0123456789abcdef resume_id=- latest=true caller=cli via=- result=ok");
    let guard_line = format_resume_audit(1_760_000_003, "session.resume", "s1", None, false, false, Some("host:guard"), &ok);
    assert_eq!(guard_line, "lico-host: resume_audit ts=1760000003 op=session.resume session=s0123456789abcdef resume_id=- latest=false caller=host via=guard result=ok");
}

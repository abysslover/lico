use super::*;
use crate::test_support::{world, ONE, TWO};

#[test]
fn resolves_agent_mentions_case_insensitively_with_korean_particles_and_quotes() {
    let w = world(&[ONE, TWO]);
    w.with(ONE, |s| {
        s.provider = "claude";
        s.text_mode = true;
        s.settings.name = Some("Pri-Lico".into());
    });
    w.with(TWO, |s| {
        s.provider = "codex";
        s.text_mode = true;
        s.settings.name = Some("Pri-Avatar".into());
    });
    let (targets, body) = parse_leading_mentions(&w.shared, Some(ONE), "@pri-avatar 오늘 서울 날씨 알려줘").unwrap();
    assert_eq!(targets, vec![TWO.to_string()]);
    assert_eq!(body, "오늘 서울 날씨 알려줘");

    let inline = find_inline_mentions(&w.shared, Some(ONE), "Pri-Lico야 이 내용을 @Pri-Avatar에게 전달해줘");
    assert_eq!(inline, vec![TWO.to_string()]);
}

#[test]
fn builds_recent_context_from_durable_log_skipping_peer_turns_and_tool_noise() {
    let w = world(&[ONE, TWO]);
    w.with(ONE, |s| {
        s.provider = "claude";
        s.text_mode = true;
        s.append(b"[session started] model=claude-sonnet".to_vec());
        s.append(b">> 8\xeb\x8b\xa8\xea\xb3\x84 \xea\xb2\x80\xc2\xa0\xea\xb2\xb0\xea\xb3\xbc \xec\xa0\x95\xeb\xa6\xac".to_vec());
        s.append(b"$ git status".to_vec());
        s.append(b"> clean".to_vec());
        s.append(b"[exit 0]".to_vec());
        s.append(b"BCN:1\xea\xb3\xbc SLM-EMR \xec\x8a\xb9\xec\x9d\xb8\xec\x9d\x84 \xeb\xb0\x98\xec\x98\x81\xed\x96\x88\xec\x8a\xb5\xeb\x8b\x88\xeb\x8b\xa4.".to_vec());
        s.append(b"[turn completed]".to_vec());
        s.append(b"[peer turn started]".to_vec());
        s.append(b">> secret hidden peer turn".to_vec());
        s.append(b"hidden peer answer".to_vec());
        s.append(b"[turn completed]".to_vec());
    });
    let ctx = build_recent_context(&w.shared, ONE, 8, 16 * 1024);
    assert!(ctx.contains("User: ") && ctx.contains("Assistant: BCN:1"), "{ctx}");
    assert!(!ctx.contains("git status") && !ctx.contains("secret hidden peer turn"), "{ctx}");
}

#[test]
fn resolves_created_session_base_name_without_made_by_suffix() {
    let w = world(&[ONE, TWO]);
    w.with(ONE, |s| {
        s.provider = "claude";
        s.text_mode = true;
        s.settings.name = Some("Claude-Left".into());
    });
    w.with(TWO, |s| {
        s.provider = "claude";
        s.text_mode = true;
        s.settings.name = Some("Claude-Right - made by Claude-Left".into());
    });
    assert_eq!(resolve_session_token(&w.shared, Some(ONE), "Claude-Right").as_deref(), Some(TWO));
    assert_eq!(resolve_agent_target(&w.shared, ONE, "@Claude-Right").as_deref(), Ok(TWO));
    assert_eq!(resolve_agent_target(&w.shared, ONE, "Claude-Right").as_deref(), Ok(TWO));
    assert_eq!(resolve_explicit_named_peer(&w.shared, ONE, "Claude-Right").map(|(id, _)| id).as_deref(), Some(TWO));
}

#[test]
fn a_session_is_found_by_what_a_header_of_the_host_shows_of_it() {
    let near = "s1111112222222222"; // (begins as TWO does, but for the last sign of what a header shows)
    let w = world(&[ONE, TWO, near]);
    w.with(TWO, |s| s.settings.name = Some("Bee".into()));
    let shown = crate::transfer::id7(TWO);
    let ask = |to: &str| resolve_agent_target(&w.shared, ONE, to);
    assert_eq!(ask(&TWO[..8]).as_deref(), Ok(TWO));
    assert_eq!(ask(shown), Err("several_sessions"), "two that run begin so: none is guessed");
    w.with(near, |s| s.state = State::Exited);
    for to in [shown.to_string(), format!("Bee ({shown})"), format!("@Bee ({shown})"), format!("old name ({shown})")] {
        assert_eq!(ask(&to).as_deref(), Ok(TWO), "{to}: the one that runs");
    }
    assert_eq!(ask(crate::transfer::id7(ONE)).as_deref(), Ok(ONE), "the caller itself: the send says so");
    w.with(near, |s| s.purged = true);
    assert_eq!(ask(&near[..8]), Err("unknown_session"), "a deleted session is nobody");
    for to in [&TWO[..6], "s999999", "1111111", "(s)", "()", ")", "s11111/"] {
        assert_eq!(ask(to), Err("unknown_session"), "{to}");
    }
}

#[test]
fn a_name_that_two_sessions_have_names_neither_and_the_answer_says_so() {
    let w = world(&[ONE, TWO, "s2222222222222222"]);
    for id in [TWO, "s2222222222222222"] {
        w.with(id, |s| s.settings.name = Some("Bee".into()));
    }
    assert_eq!(resolve_agent_target(&w.shared, ONE, "Bee"), Err("several_sessions"));
}

#[test]
fn builds_recent_context_preserving_voice_turns_after_peer_turns_and_host_notices() {
    let w = world(&[ONE, TWO]);
    w.with(ONE, |s| {
        s.provider = "claude";
        s.text_mode = true;
        s.append(b"[peer turn started]".to_vec());
        s.append(b">> hidden peer question".to_vec());
        s.append(b"hidden peer answer".to_vec());
        s.append(b"[voice]".to_vec());
        s.append(b">> dictated summary check".to_vec());
        s.append(b"Checked the summary.".to_vec());
        s.append(b"[host notice]".to_vec());
        s.append(b">> [from lico | 10:00 | info]".to_vec());
        s.append(b"[voice]".to_vec());
        s.append(b">> follow up by voice".to_vec());
        s.append(b"On it.".to_vec());
    });
    let ctx = build_recent_context(&w.shared, ONE, 8, 16 * 1024);
    assert!(ctx.contains("User: dictated summary check"), "{ctx}");
    assert!(ctx.contains("Assistant: Checked the summary."), "{ctx}");
    assert!(ctx.contains("User: follow up by voice"), "{ctx}");
    assert!(!ctx.contains("hidden peer question") && !ctx.contains("from lico"), "{ctx}");
}

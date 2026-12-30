use super::*;
use lico_host_guard::handoff::mode_of;
use crate::test_support::{world, ONE, THREE, TWO};

#[test]
fn call_room_reuses_pair_persists_0600_and_supports_say_hangup_close_and_reopen() {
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
    let started = op_start(&w.shared, ONE, TWO, Some("오늘 날씨 확인 부탁해")).unwrap();
    let cid = started["call"]["call_id"].as_str().unwrap().to_string();
    assert_eq!(started["call"]["title"], "Pri-Lico / Pri-Avatar");
    assert_eq!(started["call"]["status"], "active");
    assert_eq!(started["call"]["round"], 1);
    assert_eq!(started["call"]["owner_authorized"], true);
    let delivered = w.delivered(TWO).unwrap();
    assert!(delivered.starts_with("[lico call 'Pri-Lico / Pri-Avatar' ("), "{delivered}");
    assert!(delivered.contains("| round 1 | OWNER-AUTHORIZED]"), "{delivered}");
    assert!(delivered.contains("[host verification:"), "{delivered}");
    assert!(delivered.contains("오늘 날씨 확인 부탁해"), "{delivered}");

    let calls_file = w.shared.cfg.registry_dir.join("calls.json");
    assert_eq!(mode_of(&calls_file), 0o600);

    let hung = op_hangup(&w.shared, &cid).unwrap();
    assert_eq!(hung["call"]["status"], "paused");

    let closed = op_close(&w.shared, &cid).unwrap();
    assert_eq!(closed["closed"], true);
    assert_eq!(op_list(&w.shared, false).unwrap()["calls"].as_array().unwrap().len(), 0);
    assert_eq!(op_list(&w.shared, true).unwrap()["calls"].as_array().unwrap().len(), 1);

    // Reversing (TWO, ONE) reuses & reopens the exact same canonical Call Room!
    let reopened = op_start(&w.shared, TWO, ONE, None).unwrap();
    assert_eq!(reopened["call"]["call_id"], cid);
    assert_eq!(reopened["call"]["status"], "idle");
}

#[test]
fn strip_call_done_removes_full_and_clipped_markers_and_settles_transfer_room() {
    let clipped_weather = ">> 오늘 서울 날씨(2026년 11월 13일, 한국시간): 조회 시점 현재 흐림, 약 12°C입니다. 오늘 낮 예보는 약 14~17°C, 밤에는 약 10~11°C이며 대체로 흐리겠습니다. 출처: 날씨 조회 도구(web weather)의 서울 실시간/시간별 예보. 조회 결과에 원문 URL이 제공되지 않아 출처 링크는 첨부할 수 없습니다. [call done";
    assert_eq!(
        strip_call_done_display_line(clipped_weather).as_deref(),
        Some(">> 오늘 서울 날씨(2026년 11월 13일, 한국시간): 조회 시점 현재 흐림, 약 12°C입니다. 오늘 낮 예보는 약 14~17°C, 밤에는 약 10~11°C이며 대체로 흐리겠습니다. 출처: 날씨 조회 도구(web weather)의 서울 실시간/시간별 예보. 조회 결과에 원문 URL이 제공되지 않아 출처 링크는 첨부할 수 없습니다.")
    );
    assert_eq!(strip_call_done_display_line(">> [call done]"), None);
    assert_eq!(strip_call_done("plain text without marker"), ("plain text without marker".to_string(), false));
    assert_eq!(strip_call_done("답변 완료했습니다. [CALL DONE]\n"), ("답변 완료했습니다.".to_string(), true));

    let w = world(&[ONE, TWO]);
    w.with(ONE, |s| { s.provider = "codex"; s.settings.name = Some("Codex-L".into()); });
    w.with(TWO, |s| { s.provider = "claude"; s.settings.name = Some("Claude-L".into()); });
    let (cid, _) = crate::call_room::record_session_transfer(&w.shared, ONE, TWO, "서울 날씨 흐림 12도 [call done]", 1, true).unwrap();
    let detail = op_get(&w.shared, &cid).unwrap();
    assert_eq!(detail["call"]["active"], false);
    assert_eq!(detail["call"]["entries"][0]["text"], "서울 날씨 흐림 12도");
}

#[test]
fn a_message_that_was_under_way_when_the_person_hung_up_does_not_open_the_call_again() {
    let w = world(&[ONE, TWO]);
    for id in [ONE, TWO] {
        w.with(id, |s| s.provider = "codex");
    }
    let sent = |text: &str| crate::call_room::record_session_transfer(&w.shared, ONE, TWO, text, 1, false).unwrap().0;
    let cid = sent("first");
    op_hangup(&w.shared, &cid).unwrap();
    sent("allowed before the hang-up, written after it");
    let call = op_get(&w.shared, &cid).unwrap()["call"].clone();
    assert_eq!((&call["paused"], &call["active"]), (&json!(true), &json!(false)), "{call}");
    assert!(call["entries"].to_string().contains("written after it"), "it was sent, so it is shown");
    assert!(crate::call_room::refuse_hung_up(&w.shared, ONE, TWO).is_err());
    w.with(ONE, |s| s.peer_turn.person_since_hang_up = true);
    sent("the person wrote to it");
    assert_eq!(op_get(&w.shared, &cid).unwrap()["call"]["paused"], false);
}

#[test]
fn what_goes_on_in_another_session_takes_what_was_allowed_with_it_and_nothing_more() {
    let w = world(&[ONE, TWO, THREE]);
    let cid = crate::call_room::record_session_transfer(&w.shared, ONE, TWO, "a question", 1, false).unwrap().0;
    for id in [ONE, TWO, THREE] {
        w.with(id, |s| s.pending.keeps.clear());
    }
    let asks = |id: &str| w.with(id, |s| s.pending.keeps.clone());
    w.with(ONE, |s| s.pending.keeps.push(("history", TWO.into()))); // (allowed for one tool, and by no call)
    let new = "s3333333333333333";
    crate::call_room::goes_on_in(&w.shared, TWO, new);
    assert_eq!(asks(ONE), [("history", new.to_string())], "what the person allowed holds for the one that goes on");
    assert!(asks(TWO).is_empty() && asks(THREE).is_empty(), "and nobody is allowed anything that the person was not asked for");
    let call = op_get(&w.shared, &cid).unwrap()["call"].clone();
    assert!(call.to_string().contains(new) && !call.to_string().contains(TWO), "{call}");
}

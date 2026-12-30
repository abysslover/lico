use super::*;

fn room(id: &str, a: &str, b: &str, active: bool, updated_at: u64) -> CallSummaryItem {
    CallSummaryItem {
        call_id: id.into(), title: format!("{a} / {b}"), session_a: a.into(), session_b: b.into(), provider_a: "claude".into(), provider_b: "codex".into(),
        label_a: a.into(), label_b: b.into(), status: "idle".into(), active, paused: false, owner_authorized: true, round: 0, entry_count: 0, updated_at,
        last_speaker: String::new(), last_preview: String::new(),
    }
}

#[test]
fn a_session_in_a_room_has_that_room_and_one_in_none_has_none() {
    let state = CallsSidebarState { summaries: vec![room("c1", "s1", "s2", false, 10)] };
    assert_eq!(state.room_of("s1").map(|c| c.call_id.as_str()), Some("c1"));
    assert_eq!(state.room_of("s2").map(|c| c.call_id.as_str()), Some("c1"), "both sessions of the room carry the mark");
    assert!(state.room_of("s3").is_none());
}

#[test]
fn with_two_rooms_the_running_one_wins_then_the_newer() {
    let state = CallsSidebarState { summaries: vec![room("old", "s1", "s2", false, 10), room("new", "s1", "s3", false, 20), room("live", "s1", "s4", true, 5)] };
    assert_eq!(state.room_of("s1").map(|c| c.call_id.as_str()), Some("live"));
    let idle = CallsSidebarState { summaries: vec![room("old", "s1", "s2", false, 10), room("new", "s1", "s3", false, 20)] };
    assert_eq!(idle.room_of("s1").map(|c| c.call_id.as_str()), Some("new"));
}

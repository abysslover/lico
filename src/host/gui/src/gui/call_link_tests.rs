use super::*;
use crate::gui::scroll_oracle::app;
use crate::gui::sidebar_calls::CallSummaryItem;
use crate::gui::ui::Row;

const W: usize = 1200;
const H: usize = 700;

fn call(id: &str, a: &str, b: &str, updated_at: u64) -> CallSummaryItem {
    CallSummaryItem {
        call_id: id.into(), title: format!("{a} / {b}"), session_a: a.into(), session_b: b.into(), provider_a: "claude".into(), provider_b: "codex".into(), label_a: format!("name of {a}"),
        label_b: format!("name of {b}"), status: "idle".into(), active: false, paused: false, owner_authorized: false, round: 1, entry_count: 2, updated_at, last_speaker: String::new(),
        last_preview: String::new(),
    }
}

fn spot(peer: &str, minute: i32, size: &str) -> Spot {
    Spot { peer: Some(peer.into()), minute, size: size.into() }
}

#[test]
fn a_header_says_who_wrote_when_and_how_much() {
    assert_eq!(spot_of(">> [from session 'Pri-Director' (s012abc) | 09:31 | message | 5.6 KiB]"), Some(spot("s012abc", 571, "5.6 KiB")));
    assert_eq!(spot_of(">> [peer reply from 'worker / codex' (s012abc) | 23:59 | 24 B | call c0a1b2c round 3]"), Some(spot("s012abc", 1439, "24 B")));
    let said = |size: &str| Spot { peer: None, minute: 842, size: size.into() };
    assert_eq!(person_spot(">> [Owner (@B via A) | 14:02]"), Some(said(VIA)));
    assert_eq!(person_spot(">> [Owner | 14:02]"), Some(said("")), "said in the Call tab: another message of the same minute");
    assert_eq!(person_spot(">> [see | this]"), None);
    assert_eq!(spot_of(">> [\u{21c4} call 'A / B' (c0a1b2c) | 14:02 | @B (s999999)]"), Some(said(VIA)));
    assert_eq!(spot_of(">> [lico call 'A / B' (c0a1b2c) | from 'A' (s012abc) | 14:02 | round 1 | OWNER-AUTHORIZED]"), Some(said(VIA)));
    assert_eq!(spot_of(">> [lico call 'A / B' (c0a1b2c) | from 'Owner' (c0a1b2c) | 14:02 | round 1 | OWNER-AUTHORIZED]"), Some(said("")));
    for line in [">> hello", "[from session 'x' (s012abc) | 09:31 | message | 5 B]", ">> [from the person | 09:31 | message | 5 B]", ">> [from session 'x' (zzz) | 09:31 | message | 5 B]"] {
        assert_eq!(spot_of(line), None, "{line}");
    }
}

#[test]
fn the_message_is_the_one_of_that_session_with_the_size_and_the_nearest_time() {
    let heads = [
        (1, spot("saaaaaa", 600, "5 B")),
        (4, spot("sbbbbbb", 600, "9 B")),
        (7, spot("saaaaaa", 601, "9 B")),
        (9, spot("saaaaaa", 700, "3.0 KiB")),
        (12, spot("saaaaaa", 1439, "9 B")),
    ];
    let at = |peer: &str, minute, size: &str| nearest(&spot(peer, minute, size), &heads);
    assert_eq!(at("saaaaaa", 600, "5 B"), Some(1));
    assert_eq!(at("saaaaaa", 600, "9 B"), Some(7), "the size decides between two of the same minute or the next");
    assert_eq!(at("sbbbbbb", 600, "5 B"), Some(4), "never one of the other session");
    assert_eq!(at("saaaaaa", 720, "3.0 KiB"), Some(9), "a message that waited for the end of a turn is dated later in the chat");
    assert_eq!(at("saaaaaa", 1, "9 B"), Some(12), "over midnight");
    assert_eq!(at("saaaaaa", 699, "1 B"), Some(9), "no size fits: the nearest time");
    assert_eq!(at("scccccc", 600, "5 B"), None);
    assert_eq!(nearest(&spot("saaaaaa", 600, "5 B"), &[(1, spot("saaaaaa", 600, "5 B")), (3, spot("saaaaaa", 600, "5 B"))]), Some(3), "of two alike the later");
}

/// The chat of session `s1111110` with a long message of another session and a short one after it.
fn chat() -> crate::gui::App {
    let mut a = app(1.0, false);
    a.session = "s11111100000000aa".into();
    a.ui.rows = vec![Row { session: a.session.clone(), provider: "claude".into(), state: "running".into(), generation: 1, ..Default::default() }];
    for (i, text) in ["[peer turn started]", ">> [from session 'B' (s222222) | 10:00 | message | 3.0 KiB]", ">> the long text", "what is done for it", "[turn completed]", ">> a word of the person", "an answer"].iter().enumerate() {
        a.push_line(i as i64 + 1, text.to_string());
    }
    a.ui.sidebar.calls.summaries = vec![
        call("c0000001aaaaaaaaa", "s11111100000000aa", "s22222200000000bb", 5),
        call("c0000002aaaaaaaaa", "s33333300000000cc", "s11111100000000aa", 9),
        call("c0000003aaaaaaaaa", "s22222200000000bb", "s33333300000000cc", 11),
    ];
    let mut buf = vec![0u32; W * H];
    a.compose(&mut buf, W, H, 0).expect("a frame");
    a
}

#[test]
fn a_click_on_the_line_of_another_session_opens_their_call_and_no_other_line_does() {
    let mut a = chat();
    assert!(!a.try_jump_call_from_line(5) && !a.try_jump_call_from_line(6), "the person's words and the answer are no links");
    assert!(a.ui.calls.active_call.is_none());
    assert!(a.try_jump_call_from_line(1));
    assert_eq!(a.ui.calls.active_call.as_deref(), Some("c0000001aaaaaaaaa"), "the call between these two, though another one is newer");
    assert!(!a.try_jump_call_from_line(1), "a line of the Call tab itself is no link");
    let mut a = chat();
    a.ui.sidebar.calls.summaries.remove(0);
    assert!(!a.try_jump_call_from_line(1) && a.ui.calls.active_call.is_none(), "no call of the two is kept: the click keeps its other meaning");
}

#[test]
fn the_pointer_is_a_hand_only_over_a_line_whose_call_is_there() {
    let marks = chat().call_marks();
    assert_eq!(marks, ["c000000", "s222222", "c000000", "s333333"]);
    assert!(names_a_call(">> [from session 'B' (s222222) | 10:00 | message | 3.0 KiB]", &marks));
    assert!(names_a_call("\u{25b8} >> [peer reply from 'B' (s999999) | 10:00 | 24 B | call c000000 round 1]  / 3 lines", &marks));
    assert!(!names_a_call(">> [from session 'B' (s999999) | 10:00 | message | 3.0 KiB]", &marks));
    assert!(!names_a_call("the session (s222222) said", &marks), "only a header");
}

#[test]
fn the_calls_of_a_session_have_the_name_of_the_other_one_the_newest_first() {
    let a = chat();
    assert_eq!(a.calls_of("s11111100000000aa"), [("c0000002aaaaaaaaa".to_string(), "name of s33333300000000cc".to_string()), ("c0000001aaaaaaaaa".into(), "name of s22222200000000bb".into())]);
    assert!(a.calls_of("s99999900000000dd").is_empty());
}

#[test]
fn the_message_that_was_clicked_stands_at_the_top_and_is_marked() {
    let mut a = chat();
    assert!(a.try_jump_call_from_line(1));
    let lines: Vec<(i64, String)> = (0..60)
        .flat_map(|n| {
            let head = if n == 20 { ">> [from session 'B / codex' (s222222) | 10:00 | message | 3.0 KiB]".to_string() } else { format!(">> [from session 'B / codex' (s222222) | 09:{n:02} | message | 7 B]") };
            [head, format!(">> message {n}"), ">> its end".to_string()]
        })
        .enumerate()
        .map(|(i, text)| (i as i64 + 1, text))
        .collect();
    a.view.as_mut().expect("a view").lines = lines.into_iter().collect();
    a.go_to_message();
    assert_eq!(a.ui.sel, Some((60, 62)), "the whole of the message");
    let mut buf = vec![0u32; W * H];
    a.compose(&mut buf, W, H, 0).expect("a frame");
    let shown: Vec<usize> = a.ui.hit_lines.iter().map(|l| l.2).collect();
    assert!(shown.contains(&60) && shown.contains(&62), "{shown:?}");
    assert!(shown.iter().filter(|i| **i < 60).count() <= 3, "nothing much of what was before it: {shown:?}");
}

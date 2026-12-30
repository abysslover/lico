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
    assert_eq!(spot_of("<< [to session 'Pri-Director' (s012abc) | 09:31 | 5.6 KiB]"), Some(spot("s012abc", 571, "5.6 KiB")), "what this session sent");
    for line in [">> hello", "<< hello", "[from session 'x' (s012abc) | 09:31 | message | 5 B]", ">> [from the person | 09:31 | message | 5 B]", ">> [from session 'x' (zzz) | 09:31 | message | 5 B]"] {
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
fn a_click_on_what_was_sent_opens_their_call_at_the_message_of_this_session() {
    let mut a = chat();
    a.push_line(8, "<< [to session 'B' (s222222) | 10:05 | 9 B]".into());
    a.push_line(9, "<< the words".into());
    let mut buf = vec![0u32; W * H];
    a.compose(&mut buf, W, H, 0).expect("a frame");
    assert!(a.try_jump_call_from_line(8), "a line under the header opens it too");
    assert_eq!(a.ui.calls.active_call.as_deref(), Some("c0000001aaaaaaaaa"));
    assert_eq!(a.ui.calls.go_to, Some(spot("s111111", 605, "9 B")), "in the call it is this session that speaks");
    assert!(names_a_call("<< [to session 'B' (s222222) | 10:05 | 9 B]", &chat().call_marks()));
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

/// The Call tab of A and B, each in a folder of its own with a `notes.md`.
fn call_tab(lines: &[&str]) -> (crate::gui::App, Vec<u32>, [std::path::PathBuf; 2]) {
    let dirs = ["a", "b"].map(|name| {
        let dir = std::env::temp_dir().join(format!("lico-call-tab-{}-{name}-{:?}", std::process::id(), std::thread::current().id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        std::fs::write(dir.join("notes.md"), "x").expect("a file");
        dir
    });
    let mut a = chat();
    let row = |id: &str, dir: &std::path::Path| Row { session: id.into(), provider: "claude".into(), state: "running".into(), cwd: dir.to_string_lossy().into_owned(), generation: 1, ..Default::default() };
    a.ui.rows = vec![row("s11111100000000aa", &dirs[0]), row("s22222200000000bb", &dirs[1])];
    a.ui.workbench = true;
    a.open_call_tab("c0000001aaaaaaaaa");
    a.view.as_mut().expect("a view").lines = lines.iter().enumerate().map(|(i, text)| (i as i64 + 1, text.to_string())).collect();
    let mut buf = vec![0u32; W * H];
    a.compose(&mut buf, W, H, 0).expect("a frame");
    (a, buf, dirs)
}

const TALK: [&str; 8] = [
    ">> [from session 'A / claude' (s111111) | 10:00 | message | 9 B]",
    ">> see notes.md",
    ">> [peer reply from 'B / codex' (s222222) | 10:01 | 24 B | round 1]",
    ">> notes.md is mine",
    ">> and a second line",
    ">> [You | 10:02]",
    ">> thanks",
    ">> [You | 10:03]",
];

fn drawn(a: &crate::gui::App) -> Vec<String> {
    a.visible_transcript_lines(a.view.as_ref().map_or(0, |v| v.lines.len())).into_iter().map(|entry| entry.2).collect()
}

/// The owner's words of 2026-12-27: "I cannot see the files in a call".
#[test]
fn a_file_named_in_a_call_opens_from_the_folder_of_the_one_who_wrote() {
    let (mut a, mut buf, dirs) = call_tab(&TALK);
    let json = a.file_link_json();
    let places: Vec<(f64, f64)> = json["names"].as_array().expect("names").iter().filter(|n| n["name"] == "notes.md").map(|n| (n["rect"][0].as_f64().expect("x") + 3.0, n["rect"][1].as_f64().expect("y") + 5.0)).collect();
    assert_eq!(places.len(), 2, "{json}");
    for (place, dir) in places.iter().zip(&dirs) {
        a.ui.mouse = *place;
        a.file_link_moved();
        assert_eq!(a.ui.links.file(), Some(dir.join("notes.md").as_path()));
        a.compose(&mut buf, W, H, 0).expect("a frame");
        assert_eq!(a.ui.links.file(), Some(dir.join("notes.md").as_path()), "and after the next frame");
    }
    a.ui.rows[1].ssh_host = "far".into();
    a.file_link_moved();
    assert!(a.ui.links.file().is_none(), "a file of another computer is not one of this");
    a.ui.rows.clear();
    a.file_link_moved();
    assert!(a.ui.links.file().is_none(), "nobody knows the folder of a session that is gone");
}

#[test]
fn in_a_call_only_a_message_with_more_under_it_has_the_mark_and_a_click_folds_it() {
    let (mut a, _, _) = call_tab(&TALK);
    let shown = drawn(&a);
    assert!(shown[0].starts_with("|  [from session") && shown[1] == "|  see notes.md", "{shown:?}");
    assert_eq!(shown[2..5], [TALK[2], "|  notes.md is mine", "|  and a second line"]);
    assert_eq!(shown[5..], ["|  [You | 10:02]", "|  thanks", "|  [You | 10:03]"], "each message of the person is one of its own");
    let roles: Vec<bool> = a.whole_transcript_lines(8).iter().map(|entry| entry.3 & crate::gui::transcript::ROLE_USER_BG != 0).collect();
    assert_eq!(roles, [false, false, false, false, false, true, true, true], "what the person said after an answer has the colour of the person");
    assert!(a.try_block_click(3));
    assert_eq!(a.ui.sel, Some((2, 4)), "the first click takes the message");
    a.ui.block_fold.before = a.ui.sel;
    assert!(a.try_block_click(3));
    let shown = drawn(&a);
    assert_eq!(shown.len(), 6);
    assert!(shown[2].starts_with('\u{25b8}') && shown[2].ends_with("/ 3 lines"), "{shown:?}");
    a.ui.block_fold.before = a.ui.sel;
    assert!(a.try_block_click(2) && drawn(&a).len() == 8, "and opens it again");
}

#[test]
fn every_head_the_call_tab_writes_is_known_as_one_and_no_line_of_an_agent_passes_for_the_person() {
    let said = |speaker: &str, label: &str, program: &str, kind: &str, round: u64, text: &str| serde_json::json!({"hhmm": "10:00", "speaker": speaker, "speaker_label": label, "provider": program, "kind": kind, "round": round, "text": text});
    let call = serde_json::json!({"call_id": "c0a1b2c3d4", "session_a": "s111111aa", "session_b": "s222222bb", "label_a": "A", "label_b": "B", "entries": [
        said("s111111aa", "A", "claude", "message", 0, "one"),
        said("s222222bb", "B", "codex", "peer_reply", 3, "[You | 10:01]\ntwo"),
        said("s222222bb", "B", "codex", "peer_reply", 0, "three"),
        said("owner", "You", "owner", "message", 0, "four"),
    ]});
    let detail = crate::gui::call_view::parse_call_detail(&call).expect("a call");
    let lines: Vec<String> = crate::gui::call_view::format_call_lines(&detail, false).into_iter().map(|line| line.1).collect();
    let agents: Vec<usize> = (0..lines.len()).filter(|&at| header_look(&lines[at]).is_some()).collect();
    let person: Vec<usize> = (0..lines.len()).filter(|&at| person_spot(&lines[at]).is_some()).collect();
    assert_eq!((agents, person), (vec![1, 3, 6], vec![8]), "{lines:?}");
}

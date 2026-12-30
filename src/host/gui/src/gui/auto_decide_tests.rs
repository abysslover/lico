//! Tests of the switch beside the Call tab and of the decisions it leaves behind (`M33-P48`).
use super::super::panel::sendto::tests::fake_host;
use super::super::scroll_oracle::app;
use super::super::dashboard_ui::{Row, AUTOMATIC};
use super::*;
use lico_host::handoff::Scratch;

const W: usize = 1200;
const H: usize = 700;

fn window() -> App {
    let mut a = app(1.0, false);
    a.ui.sidebar.global_scope = false;
    a.ui.sidebar.cwd = "/work/here/src".into();
    a.ui.fixed_now = Some(2_000);
    a
}

fn frame(a: &mut App) -> Vec<u32> {
    let mut buf = vec![0u32; W * H];
    a.dirty = true;
    assert!(a.compose(&mut buf, W, H, 0).is_some());
    buf
}

fn middle(r: Rect) -> (f32, f32) {
    ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0)
}

#[test]
fn the_switch_stands_left_of_the_call_tab_and_each_part_has_its_click() {
    let mut a = window();
    frame(&mut a);
    assert_eq!(a.auto_json()["shown"], false, "a host that says nothing of it has none");
    a.auto_sync(&json!({"on": false, "left": []}));
    let off = frame(&mut a);
    let (look, slide, call) = (a.ui.auto.look.unwrap(), a.ui.auto.slide.unwrap(), a.ui.calls.tab_items_geom[0].rect);
    assert!(look[2] <= slide[0] && slide[2] < call[0] && call[0] - slide[2] < 10.0, "{look:?} {slide:?} {call:?}");
    let hit = |a: &App, r: Rect| a.ui.controls.hit_at(middle(r).0, middle(r).1);
    assert_eq!((hit(&a, look), hit(&a, slide)), (Some(Action::AutoLeft), Some(Action::AutoDecide(true))));
    a.auto_sync(&json!({"on": true, "since": 1_766_800_000_000_i64, "decided_since": 3, "left": [{"dir": "/work/a", "cards": 2}, {"dir": "/work/b", "cards": 1}]}));
    let on = frame(&mut a);
    assert_eq!(hit(&a, a.ui.auto.slide.unwrap()), Some(Action::AutoDecide(false)), "a click on one that is on turns it off");
    assert_eq!((a.auto_json()["left"].clone(), a.auto_json()["decided_since"].clone(), a.auto_json()["badge"].clone(), a.auto_json()["on"].clone()), (json!(3), json!(3), json!("3"), json!(true)));
    assert!(on != off && a.ui.auto.look.unwrap()[0] < look[0], "the number takes its own room");
    a.ui.calls.hidden = true;
    frame(&mut a);
    assert!(a.ui.auto.slide.unwrap()[2] > call[0], "without the Call tab it stands at the right end");
}

#[test]
fn the_list_of_the_host_draws_the_window_again_only_when_something_changed() {
    let mut a = window();
    let said = json!({"on": true, "left": [{"dir": "/work/a", "cards": 2}]});
    a.auto_sync(&said);
    assert!(a.dirty);
    a.dirty = false;
    a.auto_sync(&said);
    assert!(!a.dirty);
    a.auto_sync(&Value::Null);
    assert!(a.dirty && !a.ui.auto.known, "the host of an earlier program came back");
}

#[test]
fn a_click_on_the_slide_asks_the_host_and_says_what_follows_and_a_refusal_changes_nothing() {
    let dir = Scratch::new("auto-turn");
    let mut a = window();
    let (socket, host) = fake_host(
        &dir,
        vec![
            json!({"ok": 1, "on": true, "since": 1_766_800_000_000_i64, "decided_since": 0}),
            json!({"ok": 1, "on": false, "since": null, "decided_since": 0}),
            json!({"ok": 0, "error": "settings_failed"}),
        ],
    );
    a.socket = socket;
    a.auto_sync(&json!({"on": false, "left": [{"dir": "/work/a", "cards": 44}]}));
    a.ui.questions.open = vec![super::super::question::Question { dir: "/work/a".into(), card: 1 }; 2];
    assert!(a.auto_click(&Action::AutoDecide(true)) && a.ui.auto.on);
    assert_eq!((a.ui.auto.since, a.ui.auto.decided_since), (Some(1_766_800_000_000), 0));
    assert_eq!(a.ui.flash.as_deref(), Some("Automatic decisions are on: the 2 questions that wait are answered in 5 seconds."));
    // Simulate 3 decisions made during this run (while 44 older unreviewed cards also sit in `left`).
    a.auto_sync(&json!({"on": true, "since": 1_766_800_000_000_i64, "decided_since": 3, "left": [{"dir": "/work/a", "cards": 44}]}));
    assert!(a.auto_click(&Action::AutoDecide(false)) && !a.ui.auto.on);
    assert_eq!((a.ui.auto.since, a.ui.auto.decided_since), (None, 0));
    assert_eq!(a.ui.flash.as_deref(), Some("Automatic decisions are off. 3 were made without you; the picture beside the switch shows them."));
    assert!(a.auto_click(&Action::AutoDecide(true)) && !a.ui.auto.on, "what the host did not do is not shown as done");
    assert!(a.ui.flash.as_deref().is_some_and(|f| f.starts_with("Automatic decisions: ")));
    assert_eq!(host.join().unwrap(), [json!({"op": "decision.auto", "on": true}), json!({"op": "decision.auto", "on": false}), json!({"op": "decision.auto", "on": true})]);
    assert!(!a.auto_click(&Action::Allow));
}

#[test]
fn toolbar_badge_tracks_decided_since_and_resets_across_off_on_even_with_44_unreviewed_left() {
    let dir = Scratch::new("auto-badge-reset");
    let (socket, host) = fake_host(
        &dir,
        vec![
            json!({"ok": 1, "on": false, "since": null, "decided_since": 0}),
            json!({"ok": 1, "on": true, "since": 1_766_800_500_000_i64, "decided_since": 0}),
            json!({"ok": 1, "on": false, "since": null, "decided_since": 0}),
        ],
    );
    let mut a = window();
    a.socket = socket;

    // Helper: slice out just the automatic switch + badge bounding box so flash-header text doesn't mask badge pixel equality.
    let strip = |buf: &[u32], look: Rect, slide: Rect| -> Vec<u32> {
        let (x0, y0, x1, y1) = (look[0].floor().max(0.0) as usize, look[1].floor().max(0.0) as usize, slide[2].ceil() as usize, slide[3].ceil() as usize);
        (y0..y1.min(H)).flat_map(|y| buf[y * W + x0..y * W + x1.min(W)].iter().copied()).collect()
    };

    // Baseline frames: clean off (no left) and clean on with decided_since=0 (no left).
    a.auto_sync(&json!({"on": false, "since": null, "decided_since": 0, "left": []}));
    let clean_off_buf = frame(&mut a);
    let (clean_off_look, clean_off_slide) = (a.ui.auto.look.unwrap(), a.ui.auto.slide.unwrap());
    let clean_off_px = strip(&clean_off_buf, clean_off_look, clean_off_slide);
    a.auto_sync(&json!({"on": true, "since": 1_766_800_500_000_i64, "decided_since": 0, "left": []}));
    let clean_on_zero_buf = frame(&mut a);
    let (clean_on_zero_look, clean_on_zero_slide) = (a.ui.auto.look.unwrap(), a.ui.auto.slide.unwrap());
    let clean_on_zero_px = strip(&clean_on_zero_buf, clean_on_zero_look, clean_on_zero_slide);
    assert!(clean_on_zero_look[0] < clean_off_look[0], "visible 0 badge widens the picture hit box when on");

    // Now simulate 44 old unreviewed cards in `left` and 2 decisions made in the active run.
    a.auto_sync(&json!({"on": true, "since": 1_766_800_000_000_i64, "decided_since": 2, "left": [{"dir": "/work/a", "cards": 44}]}));
    let active_two_buf = frame(&mut a);
    assert_eq!((a.auto_json()["badge"].clone(), a.auto_json()["decided_since"].clone(), a.auto_json()["left"].clone()), (json!("2"), json!(2), json!(44)));
    assert!(strip(&active_two_buf, a.ui.auto.look.unwrap(), a.ui.auto.slide.unwrap()) != clean_on_zero_px, "badge shows 2, not 0");

    // Turn Automatic OFF: badge clears immediately even though 44 unreviewed cards remain in `left`.
    assert!(a.auto_click(&Action::AutoDecide(false)));
    let after_off_buf = frame(&mut a);
    assert_eq!((a.auto_json()["on"].clone(), a.auto_json()["badge"].clone(), a.auto_json()["decided_since"].clone(), a.auto_json()["left"].clone()), (json!(false), Value::Null, json!(0), json!(44)));
    assert_eq!(a.ui.auto.look.unwrap(), clean_off_look, "off width hides badge even with 44 in left");
    assert!(strip(&after_off_buf, a.ui.auto.look.unwrap(), a.ui.auto.slide.unwrap()) == clean_off_px, "off pixels match clean off with zero badge");
    assert_eq!(a.ui.flash.as_deref(), Some("Automatic decisions are off. 2 were made without you; the picture beside the switch shows them."));

    // Turn Automatic back ON: badge immediately starts visibly at "0", NOT "44".
    assert!(a.auto_click(&Action::AutoDecide(true)));
    let after_on_buf = frame(&mut a);
    assert_eq!((a.auto_json()["on"].clone(), a.auto_json()["since"].clone(), a.auto_json()["badge"].clone(), a.auto_json()["decided_since"].clone(), a.auto_json()["left"].clone()), (json!(true), json!(1_766_800_500_000_i64), json!("0"), json!(0), json!(44)));
    assert_eq!(a.ui.auto.look.unwrap(), clean_on_zero_look);
    assert!(strip(&after_on_buf, a.ui.auto.look.unwrap(), a.ui.auto.slide.unwrap()) == clean_on_zero_px, "re-enabled pixels show 0, never 44");

    // Turn OFF again with 0 made in the second run: off-toast reports 0 made (not 44).
    assert!(a.auto_click(&Action::AutoDecide(false)));
    assert_eq!(a.ui.flash.as_deref(), Some("Automatic decisions are off: questions wait for you."));

    // Subsequent status push while ON increments from 0 -> 1 -> 100 ("99+").
    a.auto_sync(&json!({"on": true, "since": 1_766_800_500_000_i64, "decided_since": 1, "left": [{"dir": "/work/a", "cards": 45}]}));
    assert_eq!(a.auto_json()["badge"], json!("1"));
    a.auto_sync(&json!({"on": true, "since": 1_766_800_500_000_i64, "decided_since": 100, "left": [{"dir": "/work/a", "cards": 45}]}));
    assert_eq!(a.auto_json()["badge"], json!("99+"));
    host.join().unwrap();
}

fn listed(cards: u64) -> Value {
    let rows: Vec<Value> = (0..cards).map(|_| json!({"card": 7, "title": "Which engine?", "state": "done", "asker": "s1", "created_at": 1_000_000, "delivery": "done", "answer": "ARM64 first", "by": "auto"})).collect();
    json!({"ok": 1, "counts": {"unanswered": 0, "recorded": 0, "decided": 1, "all": 1, "automatic": cards}, "rows": rows, "next": null, "rev": 4})
}

fn whole() -> Value {
    json!({"ok": 1, "card": 7, "title": "Which engine?", "body": "why", "state": "done", "asker": "s1", "created_at": 1_000_000, "options": [{"id": "a", "text": "ARM64 first"}, {"id": "b", "text": "Metal first"}],
        "recommendation": "a. it is measured", "delivery": {"state": "done"}, "revision": 1, "answer": {"option": "a", "note": "", "by": "auto"}, "earlier": []})
}

#[test]
fn the_picture_opens_the_decisions_nobody_looked_at_and_one_is_kept_without_telling_the_session() {
    let dir = Scratch::new("auto-look");
    let mut a = window();
    // Without a project folder or unreviewed automatic decisions, clicking shows a notice.
    a.ui.sidebar.cwd.clear();
    a.auto_sync(&json!({"on": false, "left": []}));
    a.auto_click(&Action::AutoLeft);
    assert!(a.ui.panel.is_none() && a.ui.flash.as_deref() == Some("No automatic decision waits for a look."));

    // With a project folder open and empty `left`, clicking falls back to opening that project's Automatic tab.
    a.ui.sidebar.cwd = "/work/here/src".into();
    let (socket, host) = fake_host(&dir, vec![listed(0), listed(1), whole(), json!({"ok": 1}), listed(0)]);
    a.socket = socket;
    a.auto_click(&Action::AutoLeft);
    assert_eq!(a.dashboard_ref().map(|d| (d.dir.as_str(), d.tab)), Some(("/work/here/src", AUTOMATIC)));
    a.panel_close();

    // With unreviewed cards in `left`, the project in front wins over others and keeping works without telling the session.
    a.auto_sync(&json!({"on": false, "left": [{"dir": "/work/other", "cards": 5}, {"dir": "/work/here", "cards": 1}]}));
    a.auto_click(&Action::AutoLeft);
    let rows = a.dashboard_rows();
    assert_eq!(rows[0].0, "[Decisions]   Usage   Search", "top-level 3 tabs: {rows:?}");
    assert_eq!(rows.iter().find(|r| r.1 == Row::SubTabs).unwrap().0, "Unanswered   [Automatic 1]   Decided 1", "the project in front before the others: {rows:?}");
    assert!(rows.iter().any(|r| r.0.contains("Which engine?   Automatic: ARM64 first")), "{rows:?}");
    a.dashboard_expand(0);
    let rows = a.dashboard_rows();
    assert!(rows.iter().any(|r| r.0.contains("(*) A  ARM64 first   Recommended, decided automatically")) && !rows.iter().any(|r| r.0.to_lowercase().contains("your answer")), "{rows:?}");
    let keep = rows.iter().position(|r| r.1 == Row::Keep).expect("a way to keep it");
    assert!(rows[keep + 1].1 == Row::Nothing && rows[keep + 2].1 == Row::Change, "and one to change it, with a line between the two boxes: {rows:?}");
    assert!(a.dashboard_click(keep));
    assert_eq!(a.dashboard_ref().map(|d| (d.tab, d.expanded, d.line.clone())), Some((AUTOMATIC, None, "Kept: A.".into())));
    assert!(a.dashboard_rows().iter().any(|r| r.0.contains("You have looked at every automatic decision.")));
    let asked = host.join().unwrap();
    assert_eq!((asked[0]["dir"].clone(), asked[0]["tab"].clone()), (json!("/work/here/src"), json!("automatic")));
    assert_eq!((asked[1]["dir"].clone(), asked[1]["tab"].clone()), (json!("/work/here"), json!("automatic")));
    assert_eq!(asked[3], json!({"op": "decision.change", "dir": "/work/here", "card": 7, "option": "a", "tell": false, "via": "window"}));
}

#[test]
fn a_card_the_person_decided_after_an_automatic_decision_says_both() {
    use super::super::dashboard_ui::{CardView, Dashboard};
    let mut said = whole();
    said["answer"] = json!({"option": "b", "note": "", "by": "window"});
    said["earlier"] = json!([{"option": "a", "note": "", "by": "auto"}]);
    said["revision"] = json!(2);
    let d = Dashboard { cards: CardView::from_json(&said).into_iter().collect(), expanded: Some(7), earlier: Some("b".into()), ..Dashboard::default() };
    let text: Vec<String> = d.card_lines(2_000, &|_| "Planner".into(), (60, 100)).into_iter().map(|l| l.text).collect();
    assert!(text.contains(&"  Planner, 16m ago, first decided automatically".to_string()) && text.iter().any(|t| t.contains("(*) B  Metal first   Your answer now")), "{text:?}");
    assert!(!text.iter().any(|t| t.contains("Keep it")));
}

#[test]
fn every_word_of_the_switch_is_there_in_korean() {
    use lico_gui_primitives::lang::{self, Lang};
    let mut lines: Vec<String> = [(true, 0, 0), (true, 1, 0), (true, 3, 0), (false, 0, 0), (false, 0, 1), (false, 0, 12)].map(|(on, open, left)| words(on, open, left)).to_vec();
    lines.extend(["Automatic", "Automatic 3", "Automatic: Do it", "Decided automatically", "Recommended, decided automatically", "Keep it", "Kept: A.", "You have looked at every automatic decision.", "No automatic decision waits for a look."].map(String::from));
    let _frame = lang::scoped(Lang::Korean);
    let left: Vec<&String> = lines.iter().filter(|l| !lang::say(l).chars().any(|c| ('가'..='힣').contains(&c))).collect();
    assert!(left.is_empty(), "{left:?}");
}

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
    a.auto_sync(&json!({"on": true, "left": [{"dir": "/work/a", "cards": 2}, {"dir": "/work/b", "cards": 1}]}));
    let on = frame(&mut a);
    assert_eq!(hit(&a, a.ui.auto.slide.unwrap()), Some(Action::AutoDecide(false)), "a click on one that is on turns it off");
    assert_eq!((a.auto_json()["left"].clone(), a.auto_json()["on"].clone()), (json!(3), json!(true)));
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
    let (socket, host) = fake_host(&dir, vec![json!({"ok": 1, "on": true}), json!({"ok": 1, "on": false}), json!({"ok": 0, "error": "settings_failed"})]);
    a.socket = socket;
    a.auto_sync(&json!({"on": false, "left": [{"dir": "/work/a", "cards": 4}]}));
    a.ui.questions.open = vec![super::super::question::Question { dir: "/work/a".into(), card: 1 }; 2];
    assert!(a.auto_click(&Action::AutoDecide(true)) && a.ui.auto.on);
    assert_eq!(a.ui.flash.as_deref(), Some("Automatic decisions are on: the 2 questions that wait are answered in 5 seconds."));
    assert!(a.auto_click(&Action::AutoDecide(false)) && !a.ui.auto.on);
    assert_eq!(a.ui.flash.as_deref(), Some("Automatic decisions are off. 4 were made without you; the picture beside the switch shows them."));
    assert!(a.auto_click(&Action::AutoDecide(true)) && !a.ui.auto.on, "what the host did not do is not shown as done");
    assert!(a.ui.flash.as_deref().is_some_and(|f| f.starts_with("Automatic decisions: ")));
    assert_eq!(host.join().unwrap(), [json!({"op": "decision.auto", "on": true}), json!({"op": "decision.auto", "on": false}), json!({"op": "decision.auto", "on": true})]);
    assert!(!a.auto_click(&Action::Allow));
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
    a.auto_sync(&json!({"on": false, "left": []}));
    a.auto_click(&Action::AutoLeft);
    assert!(a.ui.panel.is_none() && a.ui.flash.as_deref() == Some("No automatic decision waits for a look."));
    a.auto_sync(&json!({"on": false, "left": [{"dir": "/work/other", "cards": 5}, {"dir": "/work/here", "cards": 1}]}));
    let (socket, host) = fake_host(&dir, vec![listed(1), whole(), json!({"ok": 1}), listed(0)]);
    a.socket = socket;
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
    assert_eq!((asked[0]["dir"].clone(), asked[0]["tab"].clone()), (json!("/work/here"), json!("automatic")));
    assert_eq!(asked[2], json!({"op": "decision.change", "dir": "/work/here", "card": 7, "option": "a", "tell": false, "via": "window"}));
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

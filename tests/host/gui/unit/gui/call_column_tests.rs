use super::*;
use crate::gui::scroll_oracle::app;
use crate::gui::sidebar_calls::CallSummaryItem;

const W: usize = 1200;
const H: usize = 700;

fn call(id: &str, a: &str, b: &str, updated_at: u64, active: bool) -> CallSummaryItem {
    CallSummaryItem {
        call_id: id.into(), title: format!("{a} / {b}"), session_a: a.into(), session_b: b.into(), provider_a: "claude".into(), provider_b: "codex".into(), label_a: format!("name of {a}"),
        label_b: format!("name of {b}"), status: "idle".into(), active, paused: false, owner_authorized: false, round: 1, entry_count: 2, updated_at, last_speaker: String::new(), last_preview: String::new(),
    }
}

fn row(id: &str, provider: &str, name: &str, last: u64) -> Row {
    Row { session: id.into(), provider: provider.into(), name: name.into(), state: "running".into(), generation: 1, last_active_at: last, ..Default::default() }
}

const A: &str = "saaaaaa000000001";
const B: &str = "sbbbbbb000000002";
const C: &str = "scccccc000000003";

/// A window with three sessions of agents and a terminal, the first in front; no call yet.
fn window() -> App {
    let mut a = app(1.0, false);
    a.ui.rows = vec![row(A, "claude", "Pri-Lico", 10), row(B, "codex", "Pri-Lico-Critique", 30), row(C, "agy", "검토 담당", 20), row("sddddddd00000004", "shell", "bash", 40)];
    a.session = A.into();
    a
}

fn frame(a: &mut App, w: usize) {
    let mut buf = vec![0u32; w * H];
    a.dirty = true;
    assert!(a.compose(&mut buf, w, H, 0).is_some());
}

fn sessions() -> Vec<(String, String)> {
    window().ui.rows.iter().map(|r| (r.session.clone(), r.name())).collect()
}

#[test]
fn a_session_is_named_by_its_longest_name_also_with_a_korean_ending_quoted_or_by_its_id() {
    let named = |text: &str| named_in(text, &sessions());
    assert_eq!(named("@Pri-Lico look at this"), [A]);
    assert_eq!(named("@Pri-Lico-Critique look at this"), [B], "not the shorter name it begins with");
    assert_eq!(named("@pri-lico에게 물어봐 @Pri-Lico-Critique는 답해줘"), [A, B]);
    assert_eq!(named("(@Pri-Lico), then @Pri-Lico-Critique."), [A, B]);
    assert_eq!(named("@\"검토 담당\" 봐 주세요"), [C]);
    assert_eq!(named("@검토 담당 봐 주세요"), [C], "a name with a space needs no quotes when it is written out");
    assert_eq!(named("@sbbbbbb and @Pri-Lico-Critique again"), [B], "once");
    for none in ["Pri-Lico without the sign", "mail@Pri-Lico", "@Pri-Licorice", "@", "@nobody 한"] {
        assert!(named(none).is_empty(), "{none}");
    }
}

#[test]
fn the_tab_is_there_with_no_call_and_a_press_opens_the_page_that_says_how_to_call() {
    let mut a = window();
    frame(&mut a, W);
    let tab = a.ui.calls.tab_items_geom.first().expect("the tab without any call").clone();
    assert_eq!((a.ui.calls.tab_items_geom.len(), tab.label.as_str(), tab.selected), (1, "Relay", false));
    assert!(tab.rect[2] > W as f32 - 200.0, "at the right end of the row: {:?}", tab.rect);
    let [x, y] = [(tab.rect[0] + tab.rect[2]) / 2.0, (tab.rect[1] + tab.rect[3]) / 2.0];
    assert_eq!(a.ui.controls.hit_at(x, y), Some(Action::CallTab(String::new())));
    a.open_call_page();
    assert_eq!(a.ui.calls.active_call.as_deref(), Some(HOME));
    let said: Vec<String> = a.view.as_ref().unwrap().lines.iter().map(|(_, l)| l.clone()).collect();
    assert!(said.iter().any(|l| l.starts_with("Write @ in the box")) && said.iter().any(|l| l.starts_with("No session has talked")), "{said:?}");
    frame(&mut a, W);
    assert!(a.ui.calls.tab_items_geom[0].selected);
    let names: Vec<String> = a.ui.calls.column.iter().filter_map(|(l, _)| if let Line::Session { name, inside: false, .. } = l { Some(name.clone()) } else { None }).collect();
    assert_eq!(names, ["Pri-Lico-Critique", "검토 담당", "Pri-Lico"], "the agents, the one used last first; a terminal is no agent");
    // back to a conversation: the tab stays
    a.close_call_tab(HOME);
    assert_eq!(a.pending_show.as_ref().map(|(id, _)| id.as_str()), Some(A), "the conversation it was opened from goes to the front");
    frame(&mut a, W);
    assert_eq!((a.ui.calls.active_call.as_deref(), a.ui.calls.tab_items_geom.len()), (None, 1));
}

#[test]
fn a_press_on_the_tab_opens_the_call_of_the_conversation_in_front_and_the_column_says_who_is_in_it() {
    let mut a = window();
    a.ui.sidebar.calls.summaries = vec![call("c1", A, B, 5, true), call("c2", B, C, 9, false), call("c3", A, "sgone", 7, false)];
    frame(&mut a, W);
    assert_eq!(a.ui.calls.tab_items_geom[0].label, "Relay \u{25cf}", "one of the calls runs");
    a.open_call_page();
    assert_eq!(a.ui.calls.active_call.as_deref(), Some("c1"));
    let lines = a.call_column_lines(40);
    let calls: Vec<(&str, bool, bool)> = lines.iter().filter_map(|l| if let Line::Call { id, active, shown, .. } = l { Some((id.as_str(), *active, *shown)) } else { None }).collect();
    assert_eq!(calls, [("c1", true, true), ("c2", false, false), ("c3", false, false)], "the one that runs, then the newest");
    let inside: Vec<(&str, &str)> = lines.iter().filter_map(|l| if let Line::Session { id, about, inside: true, .. } = l { Some((id.as_str(), about.as_str())) } else { None }).collect();
    assert_eq!(inside, [(A, "claude / idle"), (B, "codex / idle")]);
    a.open_call_tab("c3");
    assert!(a.call_column_lines(40).iter().any(|l| matches!(l, Line::Session { name, about, .. } if name == "name of sgone" && about == "codex / not here any more")));
}

#[test]
fn the_column_says_how_many_more_there_are_and_leaves_room_for_the_names() {
    let mut a = window();
    a.ui.sidebar.calls.summaries = (0..30).map(|i| call(&format!("c{i}"), A, B, i, false)).collect();
    a.open_call_tab("c29");
    for most in [8, 12, 20, 60] {
        let lines = a.call_column_lines(most);
        let tall: usize = lines.iter().map(|l| if matches!(l, Line::Session { .. }) { 2 } else { 1 }).sum();
        assert!(tall <= most, "{tall} of {most}: {lines:?}");
        let shown = lines.iter().filter(|l| matches!(l, Line::Call { .. })).count();
        let more = lines.iter().find_map(|l| if let Line::More(n) = l { Some(*n) } else { None });
        if most == 20 {
            assert_eq!((shown + more.unwrap(), lines.iter().filter(|l| matches!(l, Line::Session { .. })).count()), (30, 2));
        }
        if most == 60 {
            assert_eq!((shown, more), (30, None));
        }
    }
}

#[test]
fn a_narrow_window_has_no_column_and_a_wide_one_puts_the_messages_beside_it() {
    let mut a = window();
    a.open_call_page();
    frame(&mut a, W);
    let right = a.ui.calls.column.iter().map(|(_, r)| r[2]).fold(0.0, f32::max);
    assert!(right > 0.0);
    a.ui.sidebar.calls.summaries = vec![call("c1", A, B, 5, false)];
    a.open_call_tab("c1");
    frame(&mut a, W);
    assert!(a.ui.calls.jump_a_rect.is_none() && a.ui.calls.jump_b_rect.is_none() && a.ui.calls.hangup_rect.is_some(), "the column has the way to the two");
    frame(&mut a, 900);
    assert!(a.ui.calls.column.is_empty() && a.ui.calls.jump_b_rect.is_some(), "no column: the buttons");
    a.open_call_tab(HOME);
    assert_eq!(a.call_column_w(700, 1.0), COLUMN as usize);
    assert_eq!(a.call_column_w(600, 1.0), 0);
    assert_eq!(a.call_column_w(1200, 2.0), 0, "in units of the scale");
    a.close_call_tab(HOME);
    assert_eq!(a.call_column_w(700, 1.0), 0, "only beside a call");
}

#[test]
fn a_press_on_a_name_writes_it_and_the_first_message_says_who_talks_with_whom() {
    let mut a = window();
    a.open_call_page();
    a.write_call_name(B);
    a.write_call_name(C);
    assert_eq!(a.ed.text(), "@Pri-Lico-Critique @\"검토 담당\" ");
    let two = |x: &str, y: &str| Ok((x.to_string(), y.to_string()));
    assert_eq!(a.who_is_called(a.ed.text()), two(B, C));
    assert_eq!(a.who_is_called("@Pri-Lico-Critique 봐줘"), two(A, B), "with the conversation the person came from");
    assert!(a.who_is_called("@Pri-Lico 봐줘").unwrap_err().starts_with("Name a second"), "a session does not call itself");
    assert!(a.who_is_called("봐줘").unwrap_err().starts_with("Nobody is named"));
    assert!(a.who_is_called("@Pri-Lico @Pri-Lico-Critique @\"검토 담당\"").unwrap_err().starts_with("Name two"));
}

#[test]
fn what_was_written_stays_in_the_box_when_nobody_is_named_or_the_call_is_refused() {
    let mut a = window();
    a.open_call_page();
    a.ed.put("hello");
    a.begin_call_with();
    assert_eq!((a.ed.text(), a.ui.flash.as_deref()), ("hello", Some("Nobody is named yet: write @ and choose a name.")));
    a.ed.clear();
    a.call_begun("@Pri-Lico-Critique hello".into(), &json!({"ok": 0, "error": "not running"}));
    assert_eq!(a.ed.text(), "@Pri-Lico-Critique hello");
    assert!(a.ui.flash.as_deref().unwrap().starts_with("Not sent to the Relay Room"));
}

#[test]
fn the_telephone_hides_the_tab_and_an_open_call_with_it_and_brings_it_back() {
    let mut a = window();
    a.open_call_page();
    a.toggle_call_tab();
    frame(&mut a, W);
    assert!(a.ui.calls.hidden && a.ui.calls.active_call.is_none() && a.ui.calls.tab_items_geom.is_empty());
    a.ui.sidebar.calls.summaries = vec![call("c1", A, B, 5, false)];
    a.open_call_tab("c1"); // (by a line of a conversation)
    frame(&mut a, W);
    assert_eq!(a.ui.calls.tab_items_geom.len(), 1, "a call that is in front has its tab");
    a.close_call_tab("c1");
    a.toggle_call_tab();
    frame(&mut a, W);
    assert!(!a.ui.calls.hidden && a.ui.calls.tab_items_geom.len() == 1);
    let right: Vec<_> = a.toolbar_entries().into_iter().filter(|b| b.at_right).collect();
    assert_eq!(right.iter().map(|b| b.id).collect::<Vec<_>>(), ["words", "call_tab", "voice", "fold_answers", "chat_verbosity", "theme"]);
    assert_eq!((right[1].id, right[1].active, right[1].gap_before, right[1].icon), ("call_tab", true, true, Some(crate::gui::ui::icons::Icon::Relay)), "call_tab uses Relay icon after a group gap");
    assert_eq!((right[2].id, right[2].active, right[2].icon), ("voice", false, Some(crate::gui::ui::icons::Icon::Phone)), "voice uses Phone icon beside Relay");
}

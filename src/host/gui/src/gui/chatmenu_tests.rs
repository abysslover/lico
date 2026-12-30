use super::super::scroll_oracle::app;
use super::super::ui::Row;
use super::*;

const W: usize = 1400;
const H: usize = 900;

fn labels(items: &[Item]) -> Vec<String> {
    items.iter().map(|i| i.label.clone()).collect()
}

#[test]
fn the_menu_has_the_model_and_the_effort_each_with_what_runs_a_rename_line_and_one_that_resets() {
    let list = items("Opus", "high");
    assert_eq!(labels(&list), ["Model: Opus", "Effort: high", "Rename", "Reset session..."]);
    assert_eq!(list.iter().map(|i| i.kind).collect::<Vec<_>>(), [Kind::Model, Kind::Effort, Kind::Rename, Kind::Reset]);
}

#[test]
fn a_value_that_is_not_known_leaves_the_name_alone_and_a_long_one_is_cut_with_dots() {
    assert_eq!(labels(&items("", "")), ["Model", "Effort", "Rename", "Reset session..."]);
    assert_eq!(labels(&items("  ", "medium")), ["Model", "Effort: medium", "Rename", "Reset session..."], "spaces are no value");
    let long = "m".repeat(60);
    let cut = &items(&long, "")[0].label;
    assert!(cut.starts_with("Model: mmm") && cut.ends_with("..."), "{cut}");
    assert_eq!(cut.chars().count(), "Model: ".len() + VALUE_CHARS, "the value takes {VALUE_CHARS} characters with the dots");
    assert_eq!(items(&"m".repeat(VALUE_CHARS), "")[0].label, format!("Model: {}", "m".repeat(VALUE_CHARS)), "one that fits is not cut");
    assert_eq!(items("젬마 4", "")[0].label, "Model: 젬마 4", "characters, not bytes");
}

#[test]
fn the_selection_steps_over_the_two_lines_and_stops_at_the_ends() {
    assert_eq!((step(2, 0, true), step(2, 1, true), step(2, 1, false), step(2, 0, false)), (1, 1, 0, 0));
    assert_eq!((step(0, 0, true), step(0, 0, false)), (0, 0), "no lines is no move");
}

#[test]
fn a_line_opens_its_own_row_of_the_window() {
    assert_eq!((group_of(Kind::Model), group_of(Kind::Effort)), (Group::Model, Group::Effort));
}

/// A frame of the window with one session of `provider` open, so that the chat has a place.
fn chat(provider: &str, state: &str) -> crate::gui::App {
    let mut a = app(1.0, false);
    a.ui.rows = vec![Row { session: "session-s0".into(), provider: provider.into(), state: state.into(), generation: 1, model: "Opus".into(), effort: "high".into(), ..Default::default() }];
    let mut buf = vec![0u32; W * H];
    a.compose(&mut buf, W, H, 0).expect("a frame");
    a
}

fn right_at(a: &mut crate::gui::App, x: f64, y: f64) -> bool {
    a.ui.mouse = (x, y);
    a.chatmenu_button(ElementState::Pressed, MouseButton::Right)
}

/// A point in the middle of the chat: right of the list, under the tabs, above the input box.
fn in_chat(a: &crate::gui::App) -> (f64, f64) {
    let top = a.ui.composed.as_ref().expect("a frame").top as f64;
    (900.0, top + 120.0)
}

#[test]
fn a_right_click_in_the_chat_of_an_agent_session_opens_the_menu_at_the_pointer_with_what_the_row_knows() {
    for provider in ["claude", "codex", "agy"] {
        let mut a = chat(provider, "running");
        let (x, y) = in_chat(&a);
        assert!(right_at(&mut a, x, y), "{provider}");
        let menu = a.ui.chatmenu.as_ref().expect("the menu");
        assert_eq!((menu.at, labels(&menu.items), menu.sel), (((x as f32), (y as f32)), vec!["Model: Opus".to_string(), "Effort: high".to_string(), "Rename".to_string(), "Move to folder...".to_string(), "Reset session...".to_string()], 0), "{provider}");
    }
    let mut a = chat("claude", "running");
    a.ui.rows[0].chosen_model = "sonnet".into();
    let (x, y) = in_chat(&a);
    right_at(&mut a, x, y);
    assert_eq!(a.ui.chatmenu.as_ref().unwrap().items[0].label, "Model: sonnet", "what was chosen wins over what the program last reported");
}

#[test]
fn a_local_model_has_the_lines_that_are_not_about_a_program_and_the_last_one_opens_the_dialog() {
    let mut a = chat("local", "running");
    let (x, y) = in_chat(&a);
    assert!(right_at(&mut a, x, y));
    assert_eq!(labels(&a.ui.chatmenu.as_ref().unwrap().items), ["Rename", "Move to folder...", "Reset session..."]);
    a.session = "session-s0".into();
    a.chatmenu_run(2);
    assert!(a.context_asked().is_some() && a.ui.chatmenu.is_none(), "one line, one dialog");
}

#[test]
fn move_to_folder_is_hidden_for_pinned_bots_remote_and_worktree_sessions_and_opens_migrate_when_eligible() {
    let mut a = chat("claude", "running");
    a.ui.rows[0].bot = "bot-1".into();
    let (x, y) = in_chat(&a);
    assert!(right_at(&mut a, x, y));
    assert_eq!(labels(&a.ui.chatmenu.as_ref().unwrap().items), ["Model: Opus", "Effort: high", "Rename", "Reset session..."]);

    let mut a = chat("claude", "running");
    a.ui.rows[0].ssh_host = "srv".into();
    let (x, y) = in_chat(&a);
    assert!(right_at(&mut a, x, y));
    assert_eq!(labels(&a.ui.chatmenu.as_ref().unwrap().items), ["Model: Opus", "Effort: high", "Rename", "Reset session..."]);

    let mut a = chat("claude", "running");
    a.ui.rows[0].worktree_repo = "/work/repo".into();
    let (x, y) = in_chat(&a);
    assert!(right_at(&mut a, x, y));
    assert_eq!(labels(&a.ui.chatmenu.as_ref().unwrap().items), ["Model: Opus", "Effort: high", "Rename", "Reset session..."]);

    let mut a = chat("claude", "running");
    a.ui.rows[0].cwd = "/work/old".into();
    let (x, y) = in_chat(&a);
    assert!(right_at(&mut a, x, y));
    a.chatmenu_run(3);
    assert_eq!(a.ui.panel.as_ref().map(|p| p.step), Some(crate::gui::panel::Step::Migrate));
}

#[test]
fn a_terminal_an_ended_session_and_an_open_screen_get_no_menu() {
    for (provider, state) in [("terminal", "running"), ("", "running"), ("claude", "exited"), ("local", "exited")] {
        let mut a = chat(provider, state);
        let (x, y) = in_chat(&a);
        assert!(!right_at(&mut a, x, y) && a.ui.chatmenu.is_none(), "{provider} {state}");
    }
    let mut a = chat("claude", "running");
    a.panel_open(crate::gui::panel::Step::Keys);
    let mut buf = vec![0u32; W * H];
    a.compose(&mut buf, W, H, 0);
    let (x, y) = in_chat(&a);
    assert!(!right_at(&mut a, x, y) && a.ui.chatmenu.is_none(), "a screen is open");
    let mut a = chat("claude", "running");
    a.ui.menu_open = Some(1);
    let (x, y) = in_chat(&a);
    assert!(!right_at(&mut a, x, y) && a.ui.chatmenu.is_none(), "a menu of the bar is open");
}

#[test]
fn a_right_click_outside_the_chat_opens_nothing_the_list_the_tabs_and_the_input_box() {
    let mut a = chat("claude", "running");
    let top = a.ui.composed.as_ref().unwrap().top as f64;
    assert!(!right_at(&mut a, 20.0, top + 120.0) && a.ui.chatmenu.is_none(), "the list on the left");
    assert!(!right_at(&mut a, 900.0, 2.0) && a.ui.chatmenu.is_none(), "above the text");
    let r = a.ed.rect.expect("the input box is drawn");
    assert!(!right_at(&mut a, ((r[0] + r[2]) / 2.0) as f64, ((r[1] + r[3]) / 2.0) as f64) && a.ui.chatmenu.is_none(), "the input box");
}

#[test]
fn a_second_right_click_moves_the_menu_and_another_button_closes_it() {
    let mut a = chat("claude", "running");
    let (x, y) = in_chat(&a);
    right_at(&mut a, x, y);
    assert!(right_at(&mut a, x + 40.0, y + 30.0));
    assert_eq!(a.ui.chatmenu.as_ref().unwrap().at, ((x + 40.0) as f32, (y + 30.0) as f32), "it opens again where the pointer is now");
    a.ui.mouse = (x, y);
    assert!(a.chatmenu_button(ElementState::Pressed, MouseButton::Middle), "the press was the menu's: it closed it");
    assert!(a.ui.chatmenu.is_none());
    assert!(!a.chatmenu_button(ElementState::Pressed, MouseButton::Middle), "with no menu open the middle button is not ours");
    right_at(&mut a, x, y);
    assert!(!a.chatmenu_button(ElementState::Released, MouseButton::Right) && a.ui.chatmenu.is_some(), "a release is nothing");
}

#[test]
fn a_left_click_elsewhere_closes_the_menu_and_goes_no_further_and_with_no_menu_it_is_not_ours() {
    let mut a = chat("claude", "running");
    assert!(!a.chatmenu_click(None), "no menu: not ours");
    let (x, y) = in_chat(&a);
    right_at(&mut a, x, y);
    assert!(a.chatmenu_click(None) && a.ui.chatmenu.is_none() && a.ui.panel.is_none(), "closed, and nothing opened");
}

#[test]
fn a_click_on_a_line_closes_the_menu_and_opens_the_window_on_that_row() {
    for (line, group) in [(0, Group::Model), (1, Group::Effort)] {
        let mut a = chat("claude", "running");
        a.socket = "/nonexistent/lico.sock".into();
        let (x, y) = in_chat(&a);
        right_at(&mut a, x, y);
        assert!(a.chatmenu_click(Some(Action::ChatMenuItem(line))));
        assert!(a.ui.chatmenu.is_none(), "the menu is gone");
        let panel = a.ui.panel.as_ref().expect("the window opened");
        assert_eq!(panel.step, crate::gui::panel::Step::Choices);
        assert_eq!(panel.choices.as_ref().map(|c| c.group), Some(group), "line {line}");
    }
}

#[test]
fn the_hover_moves_the_selection_only_over_a_line_that_exists_and_says_so_only_when_it_changed() {
    let mut a = chat("claude", "running");
    assert!(!a.chatmenu_hover(1), "no menu");
    let (x, y) = in_chat(&a);
    right_at(&mut a, x, y);
    assert!(a.chatmenu_hover(1) && a.ui.chatmenu.as_ref().unwrap().sel == 1);
    assert!(!a.chatmenu_hover(1), "no change");
    assert!(!a.chatmenu_hover(5) && a.ui.chatmenu.as_ref().unwrap().sel == 1, "there is no sixth line");
}

#[test]
fn a_frame_draws_the_menu_inside_the_window_and_makes_each_line_a_target() {
    let mut a = chat("claude", "running");
    let (x, y) = (1395.0, 895.0); // the far corner: the menu is moved in to fit
    let top = a.ui.composed.as_ref().unwrap().top as f64;
    assert!(y > top);
    a.ui.mouse = (x - 600.0, y - 700.0);
    a.chatmenu_button(ElementState::Pressed, MouseButton::Right);
    a.ui.chatmenu.as_mut().unwrap().at = (x as f32, y as f32);
    let mut buf = vec![0u32; W * H];
    a.compose(&mut buf, W, H, 0);
    let menu = a.ui.chatmenu.as_ref().unwrap();
    assert_eq!(menu.rects.len(), 5);
    assert!(menu.rect[0] >= 0.0 && menu.rect[2] <= W as f32 && menu.rect[1] >= 0.0 && menu.rect[3] <= H as f32, "kept inside the window: {:?}", menu.rect);
    assert!(menu.rects[0][3] <= menu.rects[1][1] + 0.5, "the lines are one under the other");
    let at = |r: &Rect| buf[((r[1] + r[3]) / 2.0) as usize * W + (r[2] - 6.0) as usize];
    assert_eq!((at(&menu.rects[0]), at(&menu.rects[1])), (0xFF28_4260, 0xFF16_202D), "the selected line is lit, the other is not");
    for (i, r) in menu.rects.iter().enumerate() {
        assert_eq!(a.ui.controls.hit_at((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0), Some(Action::ChatMenuItem(i)));
    }
    let dump = a.chatmenu_json();
    assert_eq!((dump["open"].clone(), dump["items"].as_array().map(Vec::len)), (json!(true), Some(5)));
    assert_eq!(dump["items"][0]["label"], "Model: Opus");
    a.chatmenu_close();
    assert_eq!(a.chatmenu_json(), json!({"open": false}));
}

#[test]
fn any_other_popup_that_is_open_gets_the_click_and_the_chat_gets_no_menu() {
    type Open = fn(&mut crate::gui::App);
    let others: [(&str, Open); 3] = [
        ("the Directories menu", |a| a.ui.sidebar.dirmenu = Some(super::super::dirmenu::DirMenu { at: (0.0, 0.0), target: Default::default(), items: Vec::new(), sel: 0, rect: [0.0; 4], rects: Vec::new(), files: false, since: std::time::Instant::now() })),
        ("the popup of the host", |a| a.ui.sidebar.host_popup_open = true),
        ("the popup of the navigation", |a| a.ui.sidebar.nav.popup_open = true),
    ];
    for (name, open) in others {
        let mut a = chat("claude", "running");
        open(&mut a);
        let (x, y) = in_chat(&a);
        assert!(!right_at(&mut a, x, y) && a.ui.chatmenu.is_none(), "{name} is open");
    }
}

#[test]
fn the_list_of_mentions_gets_the_click_and_the_chat_gets_no_menu() {
    let mut a = chat("claude", "running");
    a.ui.rows.push(Row { session: "session-s1".into(), provider: "codex".into(), state: "running".into(), generation: 1, ..Default::default() });
    a.ed.put("@");
    assert!(a.mention_candidates().is_some(), "the list of mentions is open (the test's own premise)");
    let (x, y) = in_chat(&a);
    assert!(!right_at(&mut a, x, y) && a.ui.chatmenu.is_none(), "the list of mentions is open");
}

#[test]
fn a_right_click_on_something_the_chat_makes_clickable_is_not_the_menus() {
    let mut a = chat("claude", "running");
    let (x, y) = in_chat(&a);
    let (fx, fy) = (x as f32, y as f32);
    a.ui.controls.target([fx - 5.0, fy - 5.0, fx + 5.0, fy + 5.0], Action::Allow);
    assert!(!right_at(&mut a, x, y) && a.ui.chatmenu.is_none(), "a target of the chat keeps its own click");
    assert!(right_at(&mut a, x + 40.0, y), "beside the target the menu opens");
}

#[test]
fn the_rename_line_opens_the_field_window_of_f2_for_the_session_with_the_name_it_has() {
    let mut a = chat("claude", "running");
    let (x, y) = in_chat(&a);
    right_at(&mut a, x, y);
    a.chatmenu_run(2);
    let panel = a.ui.panel.as_ref().expect("the rename window opened");
    assert_eq!(panel.step, crate::gui::panel::Step::Rename);
    assert_eq!(panel.ask.as_ref().map(|k| k.act), Some(crate::gui::panel::confirm::Act::Rename));
    assert!(a.ui.chatmenu.is_none(), "the menu closed first");
}

#[test]
fn the_menu_of_a_card_says_what_archiving_does_and_offers_nothing_of_it_where_it_cannot_be_done() {
    let labels = |archived, runs, busy| card_items(archived, runs, busy).into_iter().map(|i| i.label).collect::<Vec<_>>();
    assert_eq!(labels(None, false, false), ["Continue in..."], "a record on another computer, or one that is gone");
    assert_eq!(labels(Some(false), false, false), ["Continue in...", "Archive (read only)"]);
    assert_eq!(labels(Some(false), true, false), ["Continue in...", "Archive (ends its program)"]);
    assert_eq!(labels(Some(false), true, true), ["Continue in...", "Archive (stops current work)"]);
    assert_eq!(labels(Some(true), false, false), ["Continue in...", "Take out of the archive"]);
}

#[test]
fn archiving_a_busy_card_from_its_menu_opens_confirmation_instead_of_sending_immediately() {
    let mut a = chat("agy", "running");
    a.ui.rows[0].activity = "working".into();
    a.ui.rows[0].name = "worker-1".into();
    a.socket = "/nonexistent/must-not-connect.sock".into();
    a.ui.chatmenu = Some(ChatMenu {
        at: (40.0, 40.0),
        items: card_items(Some(false), true, true),
        card: Some("session-s0".into()),
        filed: Some(("agy".into(), "conv-1".into(), false, "worker-1".into())),
        ..ChatMenu::default()
    });
    a.chatmenu_run(1);
    assert!(a.ui.chatmenu.is_none());
    let panel = a.ui.panel.as_ref().expect("confirmation modal opened");
    assert_eq!(panel.step, crate::gui::panel::Step::Confirm);
    let ask = panel.ask.as_ref().expect("ask populated");
    assert_eq!(ask.act, crate::gui::panel::confirm::Act::Archive);
    assert_eq!((ask.detail.as_str(), ask.session.as_str(), ask.title.as_str()), ("agy", "conv-1", "worker-1"));
}

#[test]
fn the_calls_of_the_session_are_a_line_of_the_menu_that_asks_which_when_there_are_several() {
    let call = |id: &str, other: &str, updated_at| crate::gui::sidebar_calls::CallSummaryItem {
        call_id: id.into(), title: String::new(), session_a: "session-s0".into(), session_b: other.into(), provider_a: "claude".into(), provider_b: "agy".into(), label_a: "Mine".into(), label_b: other.into(),
        status: "idle".into(), active: false, paused: false, owner_authorized: false, round: 0, entry_count: 0, updated_at, last_speaker: String::new(), last_preview: String::new(),
    };
    for (state, before) in [("running", 5), ("exited", 0)] {
        let mut a = chat("claude", state);
        a.ui.sidebar.calls.summaries = vec![call("c1", "Bee", 1), call("c2", "Cat", 2)];
        let (x, y) = in_chat(&a);
        assert!(right_at(&mut a, x, y), "{state}: an ended session has its calls, too");
        let lines = labels(&a.ui.chatmenu.as_ref().expect("the menu").items);
        assert_eq!((lines.len(), lines.last().map(String::as_str)), (before + 1, Some("Calls with other sessions")), "{state}");
        a.chatmenu_run(before);
        assert_eq!(labels(&a.ui.chatmenu.as_ref().expect("which one").items), ["\u{21c4} Cat", "\u{21c4} Bee"], "the newest first");
        a.chatmenu_run(1);
        assert_eq!(a.ui.calls.active_call.as_deref(), Some("c1"));
    }
    let mut a = chat("claude", "running");
    a.ui.sidebar.calls.summaries = vec![call("c1", "Bee", 1)];
    let (x, y) = in_chat(&a);
    assert!(right_at(&mut a, x, y));
    a.chatmenu_run(5);
    assert!(a.ui.chatmenu.is_none() && a.ui.calls.active_call.as_deref() == Some("c1"), "the only one opens at once");
}

/// The owner's picture of 2026-12-27: with an agent at work every menu that was opened stayed on the screen, moved up with the lines that were kept from the frame before.
#[test]
fn a_menu_that_was_closed_leaves_nothing_of_itself_when_lines_came_meanwhile() {
    let mut a = chat("claude", "running");
    let mut buf = vec![0u32; W * H];
    let mut next = 1;
    let mut say = |a: &mut crate::gui::App, buf: &mut [u32]| {
        a.push_line(next, format!("line {next} of the answer"));
        next += 1;
        a.compose(buf, W, H, 1).expect("a frame");
    };
    (0..60).for_each(|_| say(&mut a, &mut buf));
    let before = a.ui.stats.kept_rows;
    say(&mut a, &mut buf);
    assert!(a.ui.stats.kept_rows > before, "the lines of the frame before are used again: the case of the fault");
    let (x, y) = in_chat(&a);
    for step in 0..3 {
        assert!(right_at(&mut a, x + 40.0 * f64::from(step), y + 60.0 * f64::from(step)));
        a.compose(&mut buf, W, H, 1).expect("a frame");
        (0..3).for_each(|_| say(&mut a, &mut buf));
    }
    a.chatmenu_close();
    say(&mut a, &mut buf);
    a.ui.composed = None;
    let mut afresh = vec![0u32; W * H];
    a.compose(&mut afresh, W, H, 0).expect("a frame");
    assert!(buf == afresh, "the window looks as if no menu had ever been open");
}

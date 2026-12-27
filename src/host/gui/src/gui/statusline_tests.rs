//! The status at the bottom and the border of the conversation (`M24-P11f`).

use super::*;
use crate::gui::scroll_oracle::app;
use crate::gui::ui::{display_cols, Row};

const W: usize = 1400;
const H: usize = 900;

fn running(provider: &str, account: &str, activity: &str, mode: &str) -> Row {
    Row { session: "session-s0".into(), provider: provider.into(), account: account.into(), state: "running".into(), activity: activity.into(), mode: mode.into(), ..Default::default() }
}

#[test]
fn the_state_part_says_state_mode_and_issue_and_not_what_is_on_the_screen_already_and_the_border_is_six_units() {
    assert_eq!(state_part(&running("claude", "work", "idle", "auto")), "idle | mode auto", "no provider (the tab has its picture) and no account");
    assert_eq!(state_part(&running("claude", "work", "idle", "default")), "idle | mode asks");
    assert_eq!(state_part(&running("claude", "work", "idle", "")), "idle", "a mode the host did not report is not said");
    let mut b = running("claude", "work", "idle", "auto");
    b.background = 2;
    assert_eq!(state_part(&b), "idle | BG: 2 | mode auto", "a session that is idle and still has two tasks in the background says so (M31-P07r)");
    assert_eq!(state_forms(&b), ["idle | BG: 2 | mode auto", "idle | BG: 2"], "a narrow strip keeps it");
    let mut r = running("codex", "home", "working", "default");
    r.issue = "login needed".into();
    r.busy_since = 963;
    assert_eq!(state_part(&r), "working | mode asks | account: login needed", "how long it works is said under the conversation; the issue last");
    assert_eq!(state_part(&running("local", "", "idle", "auto")), "idle", "a local session has no provider mode");
    let mut far = running("codex", "home", "idle", "auto");
    far.ssh_host = "lab".into();
    assert_eq!(state_forms(&far), ["ssh: lab | idle | mode auto", "idle"], "a session on another computer says which");
    assert_eq!((edge(true, 1.0), edge(true, 2.0), edge(false, 2.0)), (6.0, 12.0, 0.0), "a rule of 2 and a margin of 4, none without the bars");
    assert_eq!(rule_rows(100.0, 1.5), [100.0, 103.0]);
}

#[test]
fn a_strip_too_narrow_for_the_whole_state_takes_a_shorter_form_so_that_the_folder_keeps_its_room() {
    let mut r = running("claude", "work", "idle", "auto");
    r.issue = "login".into();
    assert_eq!(state_forms(&r), ["idle | mode auto | account: login", "idle | account: login"], "the issue is never left out");
    assert_eq!(state_forms(&running("codex", "home", "idle", "")), ["idle"], "forms that come out the same are one");
    let forms = ["idle | a long part | mode auto", "idle | mode auto", "idle"].map(String::from);
    let cols = |f: &str| f.chars().count() + SEP_COLS;
    // the whole form takes `cols(forms[0])` columns, the next one fewer: each edge in columns, with and without notices after it
    assert_eq!(pick_form(&forms, 0, cols(&forms[0])), forms[0]);
    assert_eq!(pick_form(&forms, 0, cols(&forms[0]) - 1), forms[1]);
    assert_eq!(pick_form(&forms, 0, cols(&forms[1]) - 1), forms[2]);
    assert_eq!(pick_form(&forms, 0, 0), forms[2], "the shortest when none fits");
    assert_eq!(pick_form(&forms, 30, cols(&forms[1]) + 30), forms[1], "the notices take their columns first");
    assert_eq!(pick_form(&forms, 30, cols(&forms[1]) + 29), forms[2]);
    assert_eq!(pick_form(&[], 0, 100), "", "no session, no state");
}

#[test]
fn only_a_conversation_of_a_window_with_bars_and_a_workbench_has_no_top_line() {
    let mut a = app(1.0, false);
    assert!(a.status_at_bottom(false), "a conversation");
    assert!(!a.status_at_bottom(true), "a panel (the start page is one) keeps its title");
    a.ui.menu = false;
    assert!(!a.status_at_bottom(false), "a window without the bars says its state at the top, as before");
    a.ui.menu = true;
    a.ui.workbench = false;
    assert!(!a.status_at_bottom(false));
    // a browser tab and the Call Room have the top line for their own (the terminal tab: `terminal/view_tests.rs`)
    let mut browser = app(1.0, false);
    (browser.session, browser.ui.browser.prompt) = (String::new(), Some(false));
    assert!(browser.browser_active() && !browser.status_at_bottom(false), "a browser tab");
    let mut room = app(1.0, false);
    room.ui.calls.active_call = Some("c1".into());
    assert!(!room.status_at_bottom(false), "the Call Room");
}

/// The first line of the conversation of a session, drawn once at `scale`, with the window's size.
fn conversation(scale: f32) -> (crate::gui::App, Vec<u32>) {
    let mut a = app(scale, false);
    a.ui.rows = vec![running("claude", "work", "idle", "auto")];
    for (seq, text) in [(1, "alpha line"), (2, "beta line"), (3, "gamma line")] {
        a.push_line(seq, text.to_string());
    }
    let mut buf = vec![0u32; W * H];
    assert!(a.compose(&mut buf, W, H, 0).is_some(), "nothing was drawn");
    (a, buf)
}

#[test]
fn a_conversation_starts_under_the_border_with_no_line_of_status_and_the_start_page_keeps_its_title() {
    for scale in [1.0f32, 1.5, 2.0] {
        let (a, buf) = conversation(scale);
        let at = format!("scale {scale}");
        let line_h = a.line_h();
        let bars = super::super::toolbar::bar_heights(true, scale, line_h).1;
        let tabs = super::super::tabs::height_px(a.tabs_shown(), scale, line_h);
        let chat_top = bars + tabs + edge(true, scale);
        let first = a.ui.hit_lines.first().copied().unwrap_or_else(|| panic!("a line was drawn ({at})"));
        assert!((first.0 - chat_top).abs() < 0.01, "the first line of the conversation is the first row under the border: {} against {chat_top} ({at})", first.0);
        let buffer = &a.view.as_ref().expect("a view").buffer;
        assert!(buffer.lines[0].text().contains("alpha line"), "line 0 of the text is the conversation's, not a status ({at}): {:?}", buffer.lines[0].text());
        assert!(a.ui.header.starts_with("claude | work | model not reported | idle | mode: auto"), "the dump's `header` keeps the text of the status ({at}): {}", a.ui.header);
        // the rule: two rows in its tone from the list's edge to the window's, the margin under it in the ground, the bar above it not in its tone
        let list_w = a.effective_list_w(scale);
        let (rule0, rule1) = (bars + tabs, bars + tabs + 2.0 * scale);
        for x in [list_w + 20, W - 20] {
            assert_eq!(buf[(rule0 as usize) * W + x], 0xFF3A_4B63, "the rule's first row at column {x} ({at})");
            assert_eq!(buf[(rule1 as usize - 1) * W + x], 0xFF3A_4B63, "the rule's last row ({at})");
            assert_eq!(buf[(rule1 as usize) * W + x], crate::gui::theme::tone(crate::gui::BACKGROUND), "the margin under the rule is the chat's ground ({at})");
            assert_ne!(buf[(rule0 as usize - 1) * W + x], 0xFF3A_4B63, "the tab bar above the rule is not in its tone ({at})");
        }
        assert_ne!(buf[(rule0 as usize) * W + 5], 0xFF3A_4B63, "the list on the left has no rule of the chat's ({at})");
        // a window with no session is the start page: a panel, with its title as the first line
        let mut start = app(scale, false);
        start.session = String::new();
        let mut b2 = vec![0u32; W * H];
        assert!(start.compose(&mut b2, W, H, 0).is_some());
        assert_eq!(start.view.as_ref().expect("a view").buffer.lines[0].text(), "select a session", "the start page keeps the title of its panel ({at})");
    }
    // a window without the bars has no border: the first line is at the top, the header line, and no rule is drawn over it
    let mut bare = app(1.0, false);
    bare.ui.menu = false;
    bare.ui.rows = vec![running("claude", "work", "idle", "auto")];
    let mut buf = vec![0u32; W * H];
    assert!(bare.compose(&mut buf, W, H, 0).is_some());
    let top = bare.ui.composed.as_ref().expect("a frame").top as usize;
    assert_eq!(top, 0, "nothing stands over the text of a window without the bars");
    assert!([0, 1].iter().all(|row| buf[(top + row) * W + W - 20] != 0xFF3A_4B63), "no rule without the bars");
}

#[test]
fn the_strip_says_the_state_first_then_the_notices_and_a_session_the_host_does_not_list_says_so() {
    let (mut a, _) = conversation(1.0);
    let g = &a.ui.telemetry_geom;
    assert!(g.shown, "the strip of a conversation is drawn");
    assert_eq!((g.status_text.as_str(), g.notice_text.as_str()), ("idle | mode auto", ""));
    a.ui.host_notice = Some("The host was replaced; reconnecting...".into());
    a.ui.flash = Some("Copied 3 lines".into());
    let mut buf = vec![0u32; W * H];
    assert!(a.compose(&mut buf, W, H, 1).is_some());
    assert_eq!(a.ui.telemetry_geom.notice_text, "The host was replaced; reconnecting... | Copied 3 lines", "the host's notice and then the message, as the top line had them");
    let shown = a.telemetry_json()["status_text"].as_str().unwrap_or_default().to_string();
    assert_eq!(shown, "idle", "the notices take their columns first, the state takes a shorter form");
    a.ui.rows.clear();
    assert!(a.compose(&mut buf, W, H, 1).is_some());
    let g = &a.ui.telemetry_geom;
    assert!(g.shown && g.status_text == "session-s0 | not listed", "a session the host does not list: {:?}", g.status_text);
    assert!(g.cwd_rect.is_none() && g.cwd_text.is_empty() && g.model_text.is_empty(), "it says that and nothing else: no folder, no model");
    a.session = String::new();
    assert!(a.status_forms().is_empty(), "no session, no state");
}

/// The pixels in the strip's band that are exactly `ink`.
fn ink_pixels(a: &crate::gui::App, buf: &[u32], ink: u32) -> usize {
    let r = a.ui.telemetry_geom.rect.expect("the strip's rectangle");
    (r[1] as usize..r[3] as usize).flat_map(|y| (0..W).map(move |x| (y, x))).filter(|&(y, x)| buf[y * W + x] == ink).count()
}

#[test]
fn the_state_is_in_the_light_ink_and_the_notices_after_it_in_the_warm_one() {
    let (mut a, buf) = conversation(1.0);
    assert!(ink_pixels(&a, &buf, 0xFFD6_DEE8) > 0, "the state is in the light ink");
    assert_eq!(ink_pixels(&a, &buf, 0xFFFF_C86B), 0, "no notice, no warm ink");
    a.ui.flash = Some("Copied 3 lines".into());
    let mut buf = vec![0u32; W * H];
    assert!(a.compose(&mut buf, W, H, 1).is_some());
    assert!(ink_pixels(&a, &buf, 0xFFFF_C86B) > 0, "a notice is in the warm ink");
}

#[test]
fn the_strip_gives_each_part_its_columns_and_the_state_takes_the_longest_form_that_is_left() {
    assert_eq!(display_cols(SEP), SEP_COLS, "the separator of the strip is as wide as the number says");
    let forms = ["claude | Work | idle | mode auto".to_string(), "claude | Work | idle".to_string(), "idle".to_string()];
    assert_eq!(forms.iter().map(|f| display_cols(f)).collect::<Vec<_>>(), [32, 20, 4]);
    let listed = Some([15, 14]); // the model and the tokens: 29 columns, 2 separators of 5 and 20 for the folder keep 59 of the strip
    let at = |px: f32, notices: &[&str], parts: Option<[usize; 2]>| {
        let notices: Vec<String> = notices.iter().map(|n| n.to_string()).collect();
        strip_form(&forms, &notices, px, 1.0, 10.0, parts).to_string()
    };
    // the strip keeps 12 pixels at its ends: a width of 12 + 10 * columns holds `columns`; the whole form takes 32 + a separator after the 59: 96 columns
    assert_eq!((at(972.0, &[], listed), at(971.0, &[], listed)), (forms[0].clone(), forms[1].clone()));
    assert_eq!((at(852.0, &[], listed), at(851.0, &[], listed)), (forms[1].clone(), forms[2].clone()), "the form without the mode: 20 + 5 after the 59");
    // a notice of 3 columns and its separator take 8 before the state does
    assert_eq!((at(1052.0, &["abc"], listed), at(1051.0, &["abc"], listed)), (forms[0].clone(), forms[1].clone()));
    // a session the host does not list has no parts and no folder
    assert_eq!((at(382.0, &[], None), at(381.0, &[], None)), (forms[0].clone(), forms[1].clone()));
    assert_eq!((at(262.0, &[], None), at(261.0, &[], None)), (forms[1].clone(), forms[2].clone()));
    // the margins and the columns follow the scale: at 2 the strip keeps 24 pixels and a column is 20
    let scaled = |px: f32| strip_form(&forms, &[], px, 2.0, 20.0, listed).to_string();
    assert_eq!((scaled(1944.0), scaled(1943.0)), (forms[0].clone(), forms[1].clone()));
}

#[test]
fn the_transcript_fills_the_rows_down_to_the_prompt_and_an_open_search_bar_is_the_first_line() {
    let mut a = app(1.0, false);
    a.ui.rows = vec![running("claude", "work", "idle", "auto")];
    for seq in 1..=200 {
        a.push_line(seq, format!("line number {seq}"));
    }
    let mut buf = vec![0u32; W * H];
    assert!(a.compose(&mut buf, W, H, 0).is_some());
    let lh = a.line_h();
    let (last, caret) = (a.ui.hit_lines.last().copied().expect("lines were drawn"), a.ed.caret.expect("the input box has a caret"));
    let gap = caret[1] - last.1;
    assert!((0.0..lh).contains(&gap), "no row is left empty between the last line and the prompt (the row of the top line is the conversation's now): {gap} against {lh}");
    // the rows: 44 under the border at 18 pixels, less the hint line, the path bar, the strip, the prompt and one more that is left free: 39 (the line of the header
    // held one of them before this phase: 38)
    assert_eq!(a.ui.hit_lines.len(), 39, "the rows of a conversation");
    // the search bar stands in front of the transcript as line 0, with its band, and the lines follow it
    a.ui.search.open = true;
    assert!(a.compose(&mut buf, W, H, 1).is_some());
    assert_eq!(a.ui.hit_lines.len(), 38, "the search bar takes a row of them");
    let buffer = &a.view.as_ref().expect("a view").buffer;
    assert!(buffer.lines[0].text().trim_start().starts_with("Find in conversation"), "the first line is the search bar and nothing of the status is in front of it: {:?}", buffer.lines[0].text());
    let first = a.ui.hit_lines[0];
    let chat_top = first.0 - lh;
    assert!(buffer.lines.len() > 2, "the transcript follows");
    assert_eq!(buf[(chat_top as usize + 2) * W + a.effective_list_w(1.0) + 20], 0xFF1E_2836, "the band of the search bar is on its line, the first one");
}

#[test]
fn a_view_with_a_line_of_its_own_at_the_top_keeps_its_rows() {
    // a window without the bars has the header line at the top: 50 rows at 18 pixels, less the header, the hint line, the prompt and the one that is left free: 45,
    // as before this phase
    let mut a = app(1.0, false);
    a.ui.menu = false;
    a.ui.rows = vec![running("claude", "work", "idle", "auto")];
    for seq in 1..=200 {
        a.push_line(seq, format!("line number {seq}"));
    }
    let mut buf = vec![0u32; W * H];
    assert!(a.compose(&mut buf, W, H, 0).is_some());
    assert_eq!(a.ui.hit_lines.len(), 45, "the rows of a conversation with its header line");
    assert!(a.view.as_ref().expect("a view").buffer.lines[0].text().starts_with("claude | work | "), "the header is the first line");
}

#[test]
fn the_strip_under_a_call_room_does_not_say_the_state_that_the_room_keeps_in_its_own_line() {
    let mut a = app(1.0, false);
    a.ui.rows = vec![running("claude", "work", "idle", "auto")];
    a.ui.calls.active_call = Some("c1".into());
    a.ui.host_notice = Some("The host was replaced; reconnecting...".into());
    let mut buf = vec![0u32; W * H];
    assert!(a.compose(&mut buf, W, H, 0).is_some());
    let g = &a.ui.telemetry_geom;
    assert!(g.shown, "the strip stands under a Call Room as well");
    assert_eq!((g.status_text.as_str(), g.notice_text.as_str()), ("", ""), "the line of the Call Room has the state and the notices, not the strip");
}

/// The seconds of the window, without what a tick asks the host (nobody reads the other end of this socket, and it fills).
fn ticks(a: &mut App, n: usize) {
    for _ in 0..n {
        a.ui.ticks += 1;
        a.host_notice_tick();
    }
}

#[test]
fn a_host_that_does_not_answer_is_said_with_the_seconds_and_no_more_once_it_answers() {
    let (mut a, _) = conversation(1.0);
    (0..5).for_each(|_| a.host_silence_tick());
    assert_eq!(a.notice_list(), Vec::<String>::new(), "a slow answer is no news");
    a.dirty = false;
    (0..4).for_each(|_| a.host_silence_tick());
    assert!(a.notice_list()[0].starts_with("Lico's host has not answered for 9 s. Nothing is lost"), "{:?}", a.notice_list());
    assert!(a.dirty, "each second is drawn");
    a.on_status(r#"{"ok":1,"sessions":[]}"#);
    assert_eq!(a.notice_list(), Vec::<String>::new());
}

#[test]
fn the_news_of_a_restart_goes_away_after_a_while_and_a_loss_is_shown_longer_and_what_the_person_must_do_stays() {
    let (mut a, _) = conversation(1.0);
    a.host_did("Restarted the host (new build abc, was def); resumed 9 sessions; 2 turns were interrupted and go on by themselves.".into());
    a.ui.flash = Some("Copied 3 lines".into());
    ticks(&mut a, 19);
    assert_eq!(a.notice_list().len(), 2, "it is still news");
    a.dirty = false;
    ticks(&mut a, 1);
    assert_eq!(a.notice_list(), ["Copied 3 lines"], "the news is gone and the other message stays");
    assert!(a.dirty, "the frame without it is drawn");

    a.host_did("Restarted the host (new build abc, was def); resumed 8 sessions; 1 could not be resumed (no account).".into());
    ticks(&mut a, 59);
    assert!(a.ui.host_notice.is_some(), "a loss is shown longer");
    ticks(&mut a, 1);
    assert_eq!(a.ui.host_notice, None);

    a.host_did("The host ended and a new one answers (new build).".into());
    a.host_says("The new host cannot be reached; close the window and run `lico gui` again.".into());
    ticks(&mut a, 200);
    assert!(a.ui.host_notice.is_some(), "a line that asks for something does not take over the end of the one before it");
}

#[test]
fn an_effort_that_nobody_chose_stands_beside_the_model_only_where_there_is_room_for_the_state() {
    let texts = |width: usize, own: bool| {
        let (mut a, _) = conversation(1.0);
        (a.ui.rows[0].model, a.ui.rows[0].effort, a.ui.rows[0].effort_own) = ("claude-large-5-20261001".into(), "high".into(), own);
        let mut buf = vec![0u32; width * H];
        assert!(a.compose(&mut buf, width, H, 1).is_some());
        (a.ui.telemetry_geom.model_text.clone(), a.ui.telemetry_geom.status_text.clone())
    };
    let wide = texts(2000, true);
    assert_eq!(wide.0, "claude-large-5-20261001 (High)");
    let narrow = (900..2000).step_by(10).map(|w| (texts(w, true), texts(w, false))).find(|(own, chosen)| own.1 != chosen.1).expect("a width at which the effort would cost a part of the state");
    assert_eq!(narrow.0 .0, "claude-large-5-20261001", "the state goes first");
    assert_eq!(narrow.1 .0, "claude-large-5-20261001 (High)", "what the person chose is always said");
}

#[test]
fn a_notice_and_a_long_title_leave_the_grid_of_a_terminal_the_size_it_has() {
    let (mut a, _) = conversation(1.0);
    a.session.clear();
    a.on_terminal_async(lico_gui_terminal::TermJob::Open, serde_json::json!({"ok": 1, "tab": "t1", "cwd": "/w", "cols": 80, "rows": 24}));
    assert!(a.terminal_active());
    let mut buf = vec![0u32; W * H];
    assert!(a.compose(&mut buf, W, H, 1).is_some());
    let grid = a.terminal_json()["grid"].clone();
    assert!(grid[1].as_u64() > Some(5), "{grid}");
    a.ui.flash = Some("Copied 1 line.".into());
    a.ui.terminal.tabs[0].screen.title = "a very long title of a program ".repeat(20);
    assert!(a.compose(&mut buf, W, H, 1).is_some());
    assert_eq!(a.terminal_json()["grid"], grid, "a second row would make the program inside draw all of itself again");
    assert_eq!(a.terminal_status_row(200), "Copied 1 line.");
    assert_eq!(a.terminal_status_row(6), "Copied");
    assert_eq!(a.terminal_json()["status"], "Copied 1 line.");
    a.ui.flash = None;
    assert!(a.terminal_status_row(200).starts_with("Ctrl+Shift+C copy"));
    // what an agent did there and the key that stops it are never cut away by a long title
    a.ui.pane_cues = vec![crate::gui::pane_cue::PaneCue { tab: "t1".into(), by: "Work".into(), did: "typed".into() }];
    let header = a.header_text();
    let row = a.terminal_header_row(&header, 80);
    assert!(row.starts_with("terminal | a very") && row.ends_with(" | Work typed (Ctrl+Alt+Esc stops agents)"), "{row}");
    assert_eq!(row.chars().count(), 80);
    assert_eq!(a.terminal_header_row("terminal | shell", 80), "terminal | shell", "a header without the cue");
}

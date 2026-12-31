//! The top rows of the window (`M24-P11g`): the menu bar and the tabs of the left column are one row high, and the row of icons is as high as the two rows under the tabs at the left, so that the lines across the window are level.

use super::*;
use crate::gui::scroll_oracle::app;
use crate::gui::sidebar_chats::calc_chats_ps;

const TAB_LINE: u32 = 0xFF2B_3646;
const BLOCK_LINE: u32 = 0xFF2B_3440;
const BAND: u32 = 0xFF16_1D27;
const W: usize = 1800;
const H: usize = 900;

#[test]
fn the_rows_are_the_text_button_and_the_icon_side_with_the_gaps_between() {
    for s in [1.0f32, 1.25, 1.5, 2.0, 3.0] {
        let lh = 18.0 * s;
        let rows = top_rows(s, lh);
        assert_eq!(rows.first, lh + 6.0 * s, "the tabs' row and the menu bar: a line of text and 3 units above and below");
        assert_eq!(rows.row, lh + s, "a row of the second block is the height of a text button");
        assert_eq!(rows.gap, 2.0 * s);
        assert_eq!(rows.second, 2.0 * rows.row + 3.0 * rows.gap, "two rows and a gap above, between and below");
        assert_eq!(rows.second, icon_side(s, 18.0) + 6.0 * s, "the icon's side, and 3 units above and below it");
    }
    assert_eq!(bar_heights(true, 1.0, 18.0), (24.0, 68.0));
    assert_eq!(bar_heights(true, 2.0, 18.0), (48.0, 136.0));
    assert_eq!(bar_heights(false, 1.0, 18.0), (0.0, 0.0), "no menu, no bars");
    assert_eq!(bar_heights(true, 0.5, 18.0), bar_heights(true, 1.0, 18.0), "a scale under 1 is 1");
}

#[test]
fn the_chats_list_starts_under_the_second_block_and_the_page_holds_the_cards_that_fit() {
    // 24 is the tabs' bottom at scale 1, the second block is 44 high and the list starts 2 under it (70); a card is 22 high; the page footer takes 2 lines and 4 more
    assert_eq!(calc_chats_ps(24.0, 308.0, 18.0, 1.0, false), 9, "198 pixels hold nine cards");
    assert_eq!(calc_chats_ps(24.0, 307.0, 18.0, 1.0, false), 8, "197 do not");
    assert_eq!(calc_chats_ps(24.0, 331.0, 18.0, 1.0, true), 9, "an ssh host's folder row takes a line and 5 more");
    assert_eq!(calc_chats_ps(24.0, 330.0, 18.0, 1.0, true), 8);
    assert_eq!(calc_chats_ps(48.0, 616.0, 36.0, 2.0, false), 9, "at scale 2: the tabs end at 48, the list at 48 + 88 + 4 = 140, the footer takes 76, a card is 44 high: 396 pixels");
    assert_eq!(calc_chats_ps(48.0, 615.0, 36.0, 2.0, false), 8);
}

/// A window of `W` x `H` at `scale` with the sidebar on tab `tab`, drawn once.
fn drawn(scale: f32, tab: u8) -> (App, Vec<u32>) {
    let mut app = app(scale, false);
    app.ui.sidebar.tab = tab;
    let mut buf = vec![0u32; W * H];
    assert!(app.compose(&mut buf, W, H, 0).is_some(), "nothing was drawn");
    (app, buf)
}

fn near(a: f32, b: f32, what: &str) {
    assert!((a - b).abs() < 0.01, "{what}: {a} against {b}");
}

#[test]
fn the_lines_across_the_top_of_the_window_are_level_at_every_scale_in_both_tabs() {
    for scale in [1.0f32, 1.25, 1.5, 2.0] {
        for tab in [0u8, 1] {
            let (app, buf) = drawn(scale, tab);
            let at = format!("scale {scale}, tab {tab}");
            let lh = app.line_h() * scale;
            let rows = top_rows(scale, lh);
            let sb = &app.ui.sidebar.geom;
            let menu = app.ui.menu_geom.titles.first().copied().unwrap_or_else(|| panic!("a menu title ({at})"));
            let icon = app.ui.toolbar_geom.rects.first().copied().unwrap_or_else(|| panic!("an icon ({at})"));
            let dir_tab = sb.dir_tab_rect.unwrap_or_else(|| panic!("the Directories tab ({at})"));
            // the first row: the menu bar and the tabs end on one line
            near(menu[3], rows.first, &format!("the menu bar's bottom ({at})"));
            near(dir_tab[3] + 1.0, rows.first, &format!("the tabs' bottom ({at})"));
            // the two rows at the left
            let (first, second) = if tab == 0 { (sb.back_rect, sb.host_rect) } else { (sb.host_rect, sb.filter_rect) };
            let (first, second) = (first.unwrap_or_else(|| panic!("the first row ({at})")), second.unwrap_or_else(|| panic!("the second row ({at})")));
            near(first[1], rows.first + rows.gap, &format!("the first row's top ({at})"));
            near(first[3] - first[1], rows.row, &format!("the first row's height ({at})"));
            near(second[1], first[3] + rows.gap, &format!("the second row's top ({at})"));
            near(second[3] - second[1], rows.row, &format!("the second row's height ({at})"));
            let left_bottom = second[3] + rows.gap;
            // the icons: the same block at the right, the icon centred in it
            near(icon[1], rows.first + 3.0 * scale, &format!("the icon's top ({at})"));
            near(icon[3] - icon[1], icon_side(scale, app.line_h()), &format!("the icon's side ({at})"));
            let right_bottom = icon[3] + 3.0 * scale;
            near(left_bottom, right_bottom, &format!("the second block's bottom, left against right ({at})"));
            near(right_bottom, bar_heights(true, scale, app.line_h()).1, &format!("the bars' height ({at})"));
            near(right_bottom, rows.first + rows.second, &format!("the block ({at})"));
            // the two lines are drawn, one pixel each, from the left edge to the right edge
            let list_w = app.effective_list_w(scale);
            let (x_left, x_right) = (5usize, list_w + 300);
            for (y, colour, what) in [(rows.first as usize - 1, TAB_LINE, "under the tabs and the menu bar"), ((rows.first + rows.second) as usize - 1, BLOCK_LINE, "under the second block")] {
                for x in [x_left, x_right] {
                    assert_eq!(buf[y * W + x], colour, "the line {what} at row {y}, column {x} ({at})");
                }
            }
            // the band of the second block at the left starts on the tabs' line and reaches the block's own line: the rows stand on its tone, the gaps too
            for (y, what) in [(rows.first as usize, "the first row of the band, under the tabs"), ((rows.first + rows.gap + rows.row) as usize, "the gap between the two rows"), ((rows.first + rows.second) as usize - 2, "the last row of the band, over its line")] {
                assert_eq!(buf[y * W + 1], BAND, "{what} at row {y} ({at})");
            }
        }
    }
}

#[test]
fn the_rows_under_the_second_block_start_below_its_line() {
    for scale in [1.0f32, 2.0] {
        let (app, _) = drawn(scale, 0);
        let rows = top_rows(scale, app.line_h() * scale);
        let sb = &app.ui.sidebar.geom;
        let filter = sb.filter_rect.expect("the filter row");
        near(filter[1], rows.first + rows.second + 2.0 * scale, &format!("the filter row of the Directories tab is 2 units under the block's line (scale {scale})"));
    }
}

#[test]
fn the_first_chat_card_starts_two_units_under_the_second_block() {
    use crate::gui::sidebar_chats::ChatEntry;
    for scale in [1.0f32, 2.0] {
        let mut app = app(scale, false);
        app.ui.sidebar.tab = 1;
        app.ui.sidebar.chats.items = vec![ChatEntry {
            provider: "claude".into(), provider_session: "p1".into(), account: None, account_label: None, ssh_host: None, cwd: None, global: true, title: "A question".into(),
            updated_at: 1_795_000_000, open_session: None, open_state: None, running_elsewhere: false, subagents: 0, deleted: false, archived: false,
        }];
        app.ui.sidebar.chats.total = 1;
        let mut buf = vec![0u32; W * H];
        assert!(app.compose(&mut buf, W, H, 0).is_some());
        let rows = top_rows(scale, app.line_h() * scale);
        let card = app.ui.sidebar.chats.entries_geom.first().unwrap_or_else(|| panic!("a card was drawn (scale {scale})")).rect;
        near(card[1], rows.first + rows.second + 2.0 * scale, &format!("the first card's top (scale {scale})"));
    }
}

// --- a button is its name, not its place in the row (`M28-P09`) ---------------------------------------------------
// The row is not the same in every frame: Copy is a button only while something is marked, and it stands before the theme. Before `M28-P09` a box, a press and the pointer were tied to a button
// by its place, read against the row as it is now: with words just marked and no frame drawn since, the view said the theme's box was Copy's and a press on the theme copied; and a press on the
// drawn Copy button with words marked in the input box unmarked them first, so that the place was the theme's, and changed the look of the window.

/// A press of the left button at the middle of `r`, as the window gets it.
fn press(app: &mut App, r: [f32; 4]) {
    use winit::event::{DeviceId, ElementState, MouseButton, WindowEvent};
    app.ui.mouse = (f64::from((r[0] + r[2]) / 2.0), f64::from((r[1] + r[3]) / 2.0));
    app.toolbar_hover_moved();
    assert!(app.ui_window_event(&WindowEvent::MouseInput { device_id: DeviceId::dummy(), state: ElementState::Pressed, button: MouseButton::Left }));
}

/// A window with the words `some words` in the input box, nothing drawn yet, and the texts it gave to the clipboard (no clipboard of the machine is touched).
fn with_words() -> (App, std::sync::mpsc::Receiver<crate::gui::ui::clip::Job>) {
    let mut app = app(1.0, false);
    let (tx, rx) = std::sync::mpsc::channel();
    app.ui.clip_tx = Some(tx);
    app.ed.set("some words".into());
    (app, rx)
}

fn box_in_view(app: &App, id: &str) -> serde_json::Value {
    let view = app.toolbar_json();
    let button = view["buttons"].as_array().expect("buttons").iter().find(|b| b["id"] == id).unwrap_or_else(|| panic!("the button {id}")).clone();
    button["rect"].clone()
}

#[test]
fn a_button_the_last_frame_did_not_draw_has_no_box_and_a_press_on_the_theme_stays_the_themes() {
    let (mut app, copied) = with_words();
    let mut buf = vec![0u32; W * H];
    assert!(app.compose(&mut buf, W, H, 0).is_some());
    let theme = app.ui.toolbar_geom.rect_of("theme").expect("the theme was drawn");
    assert_eq!(app.ui.toolbar_geom.rect_of("copy"), None, "nothing is marked: no Copy button");
    app.ed.select_all(); // Copy is a button now, and the frame on the screen is still the one without it
    assert!(app.toolbar_entries().iter().any(|b| b.id == "copy"));
    assert!(box_in_view(&app, "copy").is_null(), "the view gives no box to a button that is not on the screen: {}", box_in_view(&app, "copy"));
    assert_eq!(box_in_view(&app, "theme"), serde_json::json!(theme), "and the theme keeps its own");
    press(&mut app, theme);
    assert_eq!(app.toolbar_json()["hover"], "Theme: light", "the word beside the buttons is of the button under the pointer (the theme, which now says light), not of Copy");
    assert_eq!(app.ui.theme.choice, crate::gui::theme::Choice::Light, "the press on the theme's box changed the look");
    assert_eq!((app.ui.copied, copied.try_recv().is_ok()), (0, false), "and copied nothing");
    assert!(!app.ed.has_selection(), "a press on a button that is not Copy unmarks the words, as it always did");
    app.ed.select_all();
    assert!(app.compose(&mut buf, W, H, 0).is_some());
    let copy = app.ui.toolbar_geom.rect_of("copy").expect("the next frame draws Copy");
    assert_eq!(app.ui.toolbar_geom.rect_of("theme"), Some(theme), "the theme stays at the right edge");
    assert!(copy[2] <= theme[0], "Copy stands to the left of it: {copy:?} against {theme:?}");
    assert_eq!(app.ui.toolbar_geom.ids.len(), app.ui.toolbar_geom.rects.len(), "one name for each box");
}

#[test]
fn a_press_on_the_copy_button_copies_the_words_marked_in_the_input_box_and_leaves_them_marked() {
    let (mut app, copied) = with_words();
    app.ed.select_all();
    let mut buf = vec![0u32; W * H];
    assert!(app.compose(&mut buf, W, H, 0).is_some());
    let copy = app.ui.toolbar_geom.rect_of("copy").expect("Copy was drawn");
    press(&mut app, copy);
    assert_eq!(app.ui.copied, 1, "one copy");
    assert!(matches!(copied.try_recv().expect("a text for the clipboard").source, crate::gui::ui::clip::Source::Text(t) if t == "some words"));
    assert_eq!(app.ui.theme.choice, crate::gui::theme::Choice::Dark, "the look of the window is not touched");
    assert!(app.ed.has_selection(), "the words stay marked, as after Copy of the Edit menu");
    // another button unmarks them, as it always did; the Copy button of the frame on the screen is then no button any more and a press on its box does nothing
    let theme = app.ui.toolbar_geom.rect_of("theme").expect("the theme");
    press(&mut app, theme);
    assert!(!app.ed.has_selection() && app.ui.theme.choice == crate::gui::theme::Choice::Light);
    press(&mut app, copy);
    assert_eq!((app.ui.copied, app.ui.theme.choice), (1, crate::gui::theme::Choice::Light), "no copy and no other button's press");
}

#[test]
fn files_toolbar_keeps_theme_at_14px_and_fits_all_panel_buttons_at_20px() {
    use crate::gui::panel::{files_ui::{Explorer, FileItem}, Step};
    let mut app = app(1.0, false);
    let mut ex = Explorer::new(None, Vec::new(), "/tmp".into());
    ex.entries = (1..=60).map(|i| FileItem { name: format!("f{i}.txt"), kind: "file".into(), size: 1, is_html: false, external: false, modified: None }).collect();
    app.panel_open(Step::Files);
    app.ui.panel.as_mut().unwrap().files = Some(ex);
    let mut buf = vec![0u32; 1200 * 800];
    assert!(app.compose(&mut buf, 1200, 800, 0).is_some());
    for btn in app.toolbar_entries() {
        assert!(app.ui.toolbar_geom.rect_of(btn.id).is_some(), "14px missing {}", btn.id);
    }
    let acc_14 = app.ui.toolbar_geom.rect_of("accounts").unwrap();
    // 13 icons (including 6 right-edge icons and 3 center icons) + 6 text buttons compress `icon_fit` to 24.0 px at 1200x800
    assert!(acc_14[3] - acc_14[1] >= 24.0, "{acc_14:?}");

    app.apply_font_px(20);
    assert!(app.compose(&mut buf, 1200, 800, 0).is_some());
    assert_eq!(app.ui.toolbar_geom.rect_of("theme"), None, "20px drops right-edge icons first");
    assert_eq!(app.ui.toolbar_geom.rect_of("words"), None, "20px drops words with right-edge icons");
    assert_eq!(app.ui.toolbar_geom.rect_of("chat_verbosity"), None, "20px drops chat_verbosity with theme");
    assert_eq!(app.ui.toolbar_geom.rect_of("call_tab"), None, "20px drops relay tab with theme");
    assert_eq!(app.ui.toolbar_geom.rect_of("voice"), None, "20px drops voice with theme");
    assert_eq!(app.ui.toolbar_geom.rect_of("fold_answers"), None, "20px drops fold_answers with theme");
    for btn in app.toolbar_entries().into_iter().filter(|b| !b.at_right) {
        let r = app.ui.toolbar_geom.rect_of(btn.id).unwrap_or_else(|| panic!("20px missing {}", btn.id));
        assert!(r[2] <= 1200.0, "{} exceeded 1200: {r:?}", btn.id);
    }
    let acc_20 = app.ui.toolbar_geom.rect_of("accounts").unwrap();
    assert_eq!((acc_20[2] - acc_20[0], acc_20[3] - acc_20[1]), (25.0, 25.0));
}

#[test]
fn search_sits_on_the_right_before_call_tab_with_a_group_gap_and_stays_aligned_across_widths() {
    for width in [1400usize, 1200, 900, 680] {
        let mut app = app(1.0, false);
        let mut buf = vec![0u32; width * H];
        assert!(app.compose(&mut buf, width, H, 0).is_some());
        let rect = |id: &str| app.ui.toolbar_geom.rect_of(id).unwrap_or_else(|| panic!("width {width} missing {id}"));
        let (browser, terminal, dashboard, ncue, dcue, words, call_tab, voice, fold, verbosity, theme) = (
            rect("new_browser"),
            rect("new_terminal"),
            rect("dashboard"),
            rect("ncue"),
            rect("dcue"),
            rect("words"),
            rect("call_tab"),
            rect("voice"),
            rect("fold_answers"),
            rect("chat_verbosity"),
            rect("theme"),
        );
        // External tools stay on the left, [Dashboard, ncue, dcue] trio in the middle, Search right-aligned just before Relay tab and Voice
        assert!(browser[2] < terminal[0] && terminal[2] < dashboard[0] && dashboard[2] < ncue[0] && ncue[2] < dcue[0], "w={width}: left+center order");
        assert!(dcue[2] < words[0], "w={width}: words right of dcue ({dcue:?} vs {words:?})");
        assert!(words[2] < call_tab[0] && call_tab[2] < voice[0] && voice[2] < fold[0] && fold[2] < verbosity[0] && verbosity[2] < theme[0], "w={width}: right cluster order");
        if width >= 1400 {
            let trio_mid = (dashboard[0] + dcue[2]) * 0.5;
            assert!((trio_mid - width as f32 * 0.5).abs() <= 2.0, "w={width}: [dashboard, ncue, dcue] centered ({trio_mid} vs {})", width as f32 * 0.5);
        } else if width >= 1200 {
            let trio_mid = (dashboard[0] + dcue[2]) * 0.5;
            assert!((trio_mid - width as f32 * 0.5).abs() <= 10.0, "w={width}: [dashboard, ncue, dcue] near center without overlapping left tools ({trio_mid} vs {})", width as f32 * 0.5);
        }
        // Clear visual gap separating words from call_tab (> normal intra-group spacing at normal widths; compresses cleanly without overlap when ultra-narrow)
        let search_to_call = call_tab[0] - words[2];
        let intra_right = voice[0] - call_tab[2];
        let intra_tools = terminal[0] - browser[2];
        if width >= 900 {
            assert!(search_to_call > intra_right + 1.0 && search_to_call > intra_tools + 1.0, "w={width}: search_to_call={search_to_call} intra_right={intra_right} intra_tools={intra_tools}");
        } else {
            assert!(search_to_call >= intra_right, "w={width}: search_to_call={search_to_call} intra_right={intra_right}");
        }
        // Theme stays flush at right edge without clipping
        let edge = width as f32 - 4.0;
        assert!((theme[2] - edge).abs() <= 1.0, "w={width}: theme right edge {} vs {edge}", theme[2]);
        // Hover & click hitboxes match painted rect of words
        let (wx, wy) = (f64::from(words[0] + words[2]) * 0.5, f64::from(words[1] + words[3]) * 0.5);
        app.ui.mouse = (wx, wy);
        assert!(app.toolbar_hover_moved());
        assert_eq!(app.toolbar_json()["hover"], "Search words");
        assert_eq!(app.ui.controls.hit_at(wx as f32, wy as f32), Some(crate::gui::controls::Action::Toolbar("words")));
    }
}

#[test]
fn accounts_sits_beside_robot_new_session_with_no_gap_and_sidebar_has_two_tabs() {
    let (mut app, _) = drawn(1.0, 0);
    let rect = |id: &str| app.ui.toolbar_geom.rect_of(id).unwrap_or_else(|| panic!("missing {id}"));
    let (accounts, new_session, browser, terminal) = (rect("accounts"), rect("new_session"), rect("new_browser"), rect("new_terminal"));
    assert_eq!(app.ui.toolbar_geom.rect_of("new_bot"), None, "new_bot is retired");
    assert!(accounts[2] < new_session[0] && new_session[2] < browser[0]);
    let acc_to_new = new_session[0] - accounts[2];
    let new_to_browser = browser[0] - new_session[2];
    let intra_tools = terminal[0] - browser[2];
    assert!((acc_to_new - intra_tools).abs() <= 1.0, "accounts and new_session have normal intra-group spacing: {acc_to_new} vs {intra_tools}");
    assert!(new_to_browser > acc_to_new + 1.0, "group gap sits before new_browser, not between accounts and new_session: {new_to_browser} vs {acc_to_new}");

    let sb = app.sidebar_json();
    assert_eq!(sb["tab_labels"], serde_json::json!(["Directories", "Chats"]));
    assert!(sb.get("bots_tab_rect").is_none());
    app.sidebar_select_tab(2);
    assert_eq!(app.ui.sidebar.tab, 1, "tab index clamps to Chats");
    assert_eq!(app.sidebar_json()["tab"], "chats");
}

use super::*;
use crate::gui::scroll_oracle::app;
use crate::gui::sidebar_chats::ChatEntry;
use crate::gui::ui::Row;
use lico_gui_primitives::lang::Lang;

const W: usize = 1600;
const H: usize = 900;
const NOW: u64 = 2_000_000_000;

fn chat(session: &str, open: Option<&str>, state: Option<&str>) -> ChatEntry {
    ChatEntry {
        provider: "claude".into(), provider_session: session.into(), account: Some("a1".into()), account_label: Some("work".into()), ssh_host: None, cwd: None, global: true,
        title: "A question".into(), updated_at: NOW - 600, open_session: open.map(String::from), open_state: state.map(String::from), running_elsewhere: false, subagents: 2, deleted: false, archived: false,
    }
}

/// A window with three chats: one that runs (900 MiB, 120k), one whose tab is closed and one that is in no tab.
fn window(scale: f32) -> (App, Vec<u32>) {
    let mut a = app(scale, false);
    a.ui.fixed_now = Some(NOW);
    a.ui.sidebar.tab = 1;
    a.ui.sidebar.chats.items = vec![chat("p1", Some("s1"), Some("running")), chat("p2", Some("s2"), Some("disconnected")), chat("p3", None, None)];
    a.ui.sidebar.chats.total = 3;
    a.ui.rows = vec![Row { session: "s1".into(), provider: "claude".into(), state: "running".into(), max_rss_kb: 100 * 1024, rss_kb: 900 * 1024, processes: 3, fill: Some((120_000, Some(1_000_000))), ..Default::default() }];
    let mut buf = vec![0u32; W * H];
    assert!(a.compose(&mut buf, W, H, 0).is_some());
    (a, buf)
}

/// The pointer comes to (x, y) and the next frame is drawn; what is said, and where.
fn at(a: &mut App, buf: &mut [u32], x: f32, y: f32) -> (Vec<String>, Option<Rect>) {
    a.ui.mouse = (f64::from(x), f64::from(y));
    a.hover_tip_moved();
    assert!(a.compose(buf, W, H, 1).is_some());
    (a.ui.tip.lines.clone(), a.ui.tip.rect)
}

fn middle(r: Rect) -> (f32, f32) {
    ((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5)
}

fn apart(a: Rect, b: Rect) -> bool {
    a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1]
}

#[test]
fn the_disc_and_the_square_of_a_card_both_say_the_memory_and_the_context_beside_the_card() {
    for scale in [1.0f32, 1.5, 2.0] {
        let (mut a, mut buf) = window(scale);
        let card = &a.ui.sidebar.chats.entries_geom[0];
        let (rect, disc, square) = (card.rect, card.card.layout.glyph, card.card.layout.context);
        assert!(square[2] > square[0], "the square is drawn (scale {scale})");
        for (what, mark) in [("the disc", disc), ("the square", square)] {
            let (x, y) = middle(mark);
            let (lines, tip) = at(&mut a, &mut buf, x, y);
            assert_eq!(lines, ["Memory 900 MiB, 3 processes", "Context 120k"], "{what} at scale {scale}");
            let tip = tip.unwrap();
            assert!(tip[0] >= rect[2] && tip[0] < rect[2] + 12.0 * scale && tip[1] <= rect[3] && tip[3] >= rect[1], "beside its card: {tip:?} against {rect:?}");
        }
    }
}

#[test]
fn the_other_parts_of_a_card_say_what_they_are_and_its_title_says_the_whole_of_it() {
    let (mut a, mut buf) = window(1.0);
    let cards: Vec<_> = a.ui.sidebar.chats.entries_geom.iter().map(|g| g.card.layout).collect();
    let mut said = |r: Rect| at(&mut a, &mut buf, middle(r).0, middle(r).1).0;
    assert_eq!(said(cards[0].icon), ["Claude", "work"], "the picture: the program and the account");
    assert_eq!(said(cards[0].count), ["2 sub-agents"]);
    assert_eq!(said(cards[1].glyph), ["The tab is closed; a click opens it again"]);
    for part in [cards[0].title, cards[0].time, cards[2].glyph] {
        assert_eq!(said(part), ["A question"], "the title, the time and where a chat of no tab has no mark");
    }
    assert!(said([W as f32 - 300.0, 500.0, W as f32 - 298.0, 502.0]).is_empty(), "nothing is under the pointer");
}

#[test]
fn every_picture_of_the_toolbar_says_its_name_and_its_use_inside_the_window_and_never_over_itself() {
    for scale in [1.0f32, 2.0] {
        let (mut a, mut buf) = window(scale);
        let pictures: Vec<(&'static str, String)> = a.toolbar_entries().into_iter().filter(|b| b.icon.is_some()).map(|b| (b.id, b.label)).collect();
        assert!(pictures.len() >= 11);
        for (id, label) in pictures {
            let r = a.ui.controls.hits.iter().find(|h| h.action == Action::Toolbar(id)).unwrap_or_else(|| panic!("{id} is drawn")).rect;
            let (x, y) = middle(r);
            let (lines, tip) = at(&mut a, &mut buf, x, y);
            let tip = tip.unwrap_or_else(|| panic!("{id} says nothing"));
            assert!(lines.len() >= 2 && lines[0] == label && lines[1] == use_of(id) && !lines[1].is_empty(), "{id}: {lines:?}");
            assert!(tip[0] >= 0.0 && tip[1] >= 0.0 && tip[2] <= W as f32 && tip[3] <= H as f32 && apart(tip, r), "{id}: {tip:?} against {r:?}");
        }
    }
}

#[test]
fn every_button_that_is_only_a_sign_says_what_it_does_and_one_with_a_word_does_not() {
    let id = || "s1".to_string();
    let signs = [
        Action::CloseTab(id()), Action::CloseBrowserTab(id()), Action::CloseTerminalTab(id()), Action::BotSwitch(id()), Action::AutoDecide(true), Action::AutoDecide(false), Action::AutoLeft, Action::TabScroll(-1), Action::TabScroll(1), Action::SidebarNavBack, Action::SidebarNavForward,
        Action::SidebarBookmarkToggle, Action::SidebarBookmarkRemove(0), Action::SidebarDotfiles, Action::SidebarRefresh, Action::SidebarNewHere, Action::SidebarFilterClear, Action::SidebarPage(-1),
        Action::SidebarPage(1), Action::WindowMax, Action::SignIn(id()), Action::Files(FileSpot::Back), Action::Files(FileSpot::Forward), Action::Files(FileSpot::Up),
    ];
    let _frame = lang::scoped(Lang::Korean);
    for sign in &signs {
        for maximized in [false, true] {
            let said = word_of(sign, maximized);
            assert!(!said[0].is_empty(), "{sign:?}");
            for line in said.iter().filter(|l| !l.is_empty()) {
                assert!(lang::say(line).chars().any(|c| ('가'..='힣').contains(&c)), "{line} has no Korean");
            }
        }
    }
    assert_ne!(word_of(&Action::WindowMax, false), word_of(&Action::WindowMax, true));
    assert_eq!(word_of(&Action::Allow, false), ["", ""]);
}

#[test]
fn every_line_of_the_pictures_has_its_korean_words() {
    let a = app(1.0, false);
    let mut lines: Vec<String> = a.toolbar_entries().iter().filter(|b| b.icon.is_some()).map(|b| use_of(b.id).to_string()).collect();
    lines.extend(["1 sub-agent", "2 sub-agents", "The tab is closed; a click opens it again", "The session ended", "Web page", "Terminal", "Local LLM"].map(String::from));
    lines.extend(["The account new sessions run on", "The account is signed in", "Load the page again", "Less than 5% of the quota is left", "Less than 20% of the quota is left", "20% of the quota or more is left"].map(String::from));
    let _frame = lang::scoped(Lang::Korean);
    let left: Vec<&String> = lines.iter().filter(|l| !lang::say(l).chars().any(|c| ('가'..='힣').contains(&c))).collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn the_box_goes_with_the_pointer_and_leaves_the_window_as_it_was() {
    let (mut a, mut buf) = window(1.0);
    let before = buf.clone();
    let (x, y) = middle(a.ui.sidebar.chats.entries_geom[0].card.layout.glyph);
    assert!(at(&mut a, &mut buf, x, y).1.is_some());
    assert_ne!(before, buf);
    let (lines, rect) = at(&mut a, &mut buf, W as f32 - 300.0, 500.0);
    assert!(lines.is_empty() && rect.is_none());
    assert!(before == buf, "every pixel is again what it was");
    at(&mut a, &mut buf, x, y);
    assert!(a.hover_tip_gone() && !a.hover_tip_gone(), "the pointer left the window: once");
    assert!(a.compose(&mut buf, W, H, 1).is_some());
    assert!(before == buf);
}

#[test]
fn a_menu_over_the_thing_says_nothing_of_what_is_under_it() {
    let (mut a, mut buf) = window(1.0);
    a.menu_open_at(0);
    assert!(a.compose(&mut buf, W, H, 1).is_some());
    let item = a.ui.controls.hits.iter().find(|h| matches!(h.action, Action::Item(..))).expect("a line of the menu").rect;
    let (x, y) = middle(item);
    assert!(at(&mut a, &mut buf, x, y).0.is_empty(), "a line of a menu has its words");
}

#[test]
fn the_box_stands_whole_inside_the_window_and_beside_its_thing() {
    let window = (800.0, 600.0);
    assert_eq!(place([0.0, 100.0, 200.0, 140.0], Side::Right, (150.0, 40.0), 3.0, window), [203.0, 100.0, 353.0, 140.0]);
    assert_eq!(place([0.0, 580.0, 200.0, 600.0], Side::Right, (150.0, 40.0), 3.0, window)[3], 597.0, "the last card: up as far as it must");
    assert_eq!(place([100.0, 10.0, 130.0, 40.0], Side::Under, (150.0, 40.0), 3.0, window), [100.0, 43.0, 250.0, 83.0]);
    assert_eq!(place([770.0, 10.0, 800.0, 40.0], Side::Under, (150.0, 40.0), 3.0, window), [647.0, 43.0, 797.0, 83.0], "at the right edge: to the left");
    assert_eq!(place([100.0, 570.0, 130.0, 600.0], Side::Under, (150.0, 40.0), 3.0, window), [100.0, 527.0, 250.0, 567.0], "at the bottom: over it");
    let narrow = place([0.0, 100.0, 700.0, 140.0], Side::Right, (150.0, 40.0), 3.0, window);
    assert!(narrow[2] <= 800.0 && apart(narrow, [0.0, 100.0, 700.0, 140.0]), "no room at the right: under it");
}

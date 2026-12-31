use super::*;
use crate::gui::browser_view::BTab;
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
        let pictures: Vec<(&'static str, String, &'static str)> = a.toolbar_entries().into_iter().filter(|b| b.icon.is_some()).map(|b| (b.id, b.label.clone(), use_of(&b))).collect();
        assert!(pictures.len() >= 10);
        for (id, label, what) in pictures {
            let r = a.ui.controls.hits.iter().find(|h| h.action == Action::Toolbar(id)).unwrap_or_else(|| panic!("{id} is drawn")).rect;
            let (x, y) = middle(r);
            let (lines, tip) = at(&mut a, &mut buf, x, y);
            let tip = tip.unwrap_or_else(|| panic!("{id} says nothing"));
            assert!(lines.len() >= 2 && lines[0] == label && lines[1] == what && !lines[1].is_empty(), "{id}: {lines:?}");
            assert!(tip[0] >= 0.0 && tip[1] >= 0.0 && tip[2] <= W as f32 && tip[3] <= H as f32 && apart(tip, r), "{id}: {tip:?} against {r:?}");
        }
    }
}

#[test]
fn every_button_that_is_only_a_sign_says_what_it_does_and_one_with_a_word_does_not() {
    let id = || "s1".to_string();
    let signs = [
        Action::CloseTab(id()), Action::CloseBrowserTab(id()), Action::CloseTerminalTab(id()), Action::CloseDashboardTab, Action::CloseSearchTab, Action::AutoDecide(true), Action::AutoDecide(false), Action::AutoLeft, Action::TabScroll(-1), Action::TabScroll(1), Action::SidebarNavBack, Action::SidebarNavForward,
        Action::SidebarBookmarkToggle, Action::SidebarBookmarkRemove(0), Action::SidebarDotfiles, Action::SidebarRefresh, Action::SidebarNewHere, Action::SidebarFilterClear, Action::SidebarPage(-1),
        Action::SidebarPage(1), Action::LanguageBox, Action::SignIn(id()), Action::Files(FileSpot::Back), Action::Files(FileSpot::Forward), Action::Files(FileSpot::Up),
        Action::Files(FileSpot::OpenExternal), Action::PathReveal, Action::LimitsClick("Claude".into()),
    ];
    let _frame = lang::scoped(Lang::Korean);
    for sign in &signs {
        let said = word_of(sign);
        assert!(!said[0].is_empty(), "{sign:?}");
        for line in said.iter().filter(|l| !l.is_empty()) {
            assert!(lang::say(line).chars().any(|c| ('가'..='힣').contains(&c)), "{line} has no Korean");
        }
    }
    assert_eq!(word_of(&Action::Allow), ["", ""]);
}

#[test]
fn every_line_of_the_pictures_has_its_korean_words() {
    let mut a = app(1.0, false);
    let of = |a: &super::super::App| -> Vec<String> { a.toolbar_entries().iter().filter(|b| b.icon.is_some()).map(|b| use_of(b).to_string()).collect() };
    let mut lines = of(&a);
    a.ui.show_events = true; // the speech bubble has another use then
    lines.extend(of(&a));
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

const LONG: &str = "Project-Critique 대화 검색을 거의 실시간으로 만드는 일과 그 시험, 그리고 탭의 전체 이름을 보이는 일";

/// The title of the tab `session`: right of its picture and left of its cross.
fn title_of(a: &App, session: &str) -> (f32, f32) {
    let t = a.ui.tabs_geom.items.iter().find(|t| t.session == session).expect("the tab is on the strip");
    ((t.picture_rect[2] + t.close_rect[0]) * 0.5, (t.rect[1] + t.rect[3]) * 0.5)
}

#[test]
fn a_tab_says_its_whole_name_anywhere_on_it_under_the_tab_and_inside_the_window() {
    let _korean = lang::scoped(Lang::Korean); // a name stays as it was given
    for scale in [1.0f32, 1.5, 2.0] {
        for name in ["Terminal", LONG] {
            let (mut a, mut buf) = window(scale);
            a.ui.rows[0].name = name.into();
            assert!(a.compose(&mut buf, W, H, 1).is_some());
            let tab = a.ui.tabs_geom.items[0].clone();
            assert_eq!(tab.label == name, name != LONG, "the strip cuts only the long one: {}", tab.label);
            for (x, y) in [title_of(&a, "s1"), middle(tab.picture_rect)] {
                let (lines, tip) = at(&mut a, &mut buf, x, y);
                let named = lines.iter().position(|l| l == "Claude").expect("the program stands under the name");
                assert_eq!(lines[..named].join(" "), name, "scale {scale}: {lines:?}");
                assert_eq!(lines.len(), named + 3, "and then the memory and the context: {lines:?}");
                let tip = tip.unwrap();
                assert!(apart(tip, tab.rect) && tip[1] >= tab.rect[3] && tip[0] >= 0.0 && tip[2] <= W as f32 && tip[3] <= H as f32, "{tip:?} against {:?}", tab.rect);
            }
            let (x, y) = middle(tab.close_rect);
            assert_eq!(at(&mut a, &mut buf, x, y).0.len(), 2, "the cross says what the cross does");
        }
    }
}

#[test]
fn a_name_of_many_lines_ends_after_three_with_an_ellipsis() {
    let (mut a, mut buf) = window(1.0);
    a.ui.rows[0].name = "one two three ".repeat(40);
    assert!(a.compose(&mut buf, W, H, 1).is_some());
    let (x, y) = title_of(&a, "s1");
    let lines = at(&mut a, &mut buf, x, y).0;
    assert_eq!(lines.iter().position(|l| l == "Claude"), Some(3), "{lines:?}");
    assert!(lines[2].ends_with('…'));
}

#[test]
fn a_pressed_tab_says_nothing_until_the_pointer_has_left_it_and_a_dragged_one_nothing_at_all() {
    let (mut a, mut buf) = window(1.0);
    let (x, y) = title_of(&a, "s1");
    assert!(at(&mut a, &mut buf, x, y).1.is_some());
    assert!(a.hover_tip_pressed() && !a.hover_tip_pressed(), "the box goes with the press");
    assert_eq!(at(&mut a, &mut buf, x + 2.0, y), (Vec::new(), None), "still on the tab");
    at(&mut a, &mut buf, W as f32 - 300.0, 500.0);
    assert!(at(&mut a, &mut buf, x, y).1.is_some(), "it came back");
    a.ui.numbered = vec!["s1".into(), "s2".into()]; // the only tab is not dragged
    a.tab_drag_arm("s1", x, y);
    a.ui.tab_drag.as_mut().expect("a press on a tab holds it").moving = true;
    assert_eq!(at(&mut a, &mut buf, x, y), (Vec::new(), None), "dragged");
}

#[test]
fn the_tab_of_a_page_and_of_a_terminal_say_their_whole_title_and_what_they_are() {
    let (mut a, mut buf) = window(1.0);
    let title = "A page with a title that is much longer than its tab";
    a.ui.browser.tabs.push(BTab { id: "b1".into(), local: false, row: json!({"title": title}), seq: 0, frame_seq: 0, png: Vec::new(), image: None, decoded_seq: 0, watching: false, rearm: false, sent: None, inflight: false, inbox: Default::default(), painted: 0, put_url: String::new(), waiting: false });
    assert_eq!(a.lines_of_tab(&Action::BrowserTab("b1".into())), [(Mark::Name, title.to_string()), (Mark::None, "Web page".to_string())]);
    a.ui.browser.tabs[0].row = json!({"title": "", "url": "https://example.org/a/long/address/of/a/page"});
    assert_eq!(a.lines_of_tab(&Action::BrowserTab("b1".into()))[0].1, "https://example.org/a/long/address/of/a/page");
    assert_eq!(a.lines_of_tab(&Action::BrowserTab("the empty one".into())), words(&["Web page"]));
    assert!(a.compose(&mut buf, W, H, 1).is_some());
    let r = a.ui.controls.hits.iter().find(|h| h.action == Action::BrowserTab("b1".into())).expect("its tab is drawn").rect;
    assert_eq!(at(&mut a, &mut buf, r[0] + 30.0, (r[1] + r[3]) * 0.5).0.last().map(String::as_str), Some("Web page"));
    a.on_terminal_async(lico_gui_terminal::TermJob::Open, json!({"ok": 1, "tab": "t1", "cwd": "/work/me/a-folder-with-a-long-name", "cols": 80, "rows": 24}));
    a.ui.terminal.tabs[0].screen.title = title.into();
    assert_eq!(a.lines_of_tab(&Action::TerminalTab("t1".into())), [(Mark::Name, title.to_string()), (Mark::Name, "/work/me/a-folder-with-a-long-name".to_string()), (Mark::None, "Terminal".to_string())]);
}

/// The contexts of a session, as the status of a host names them (M33-P59).
fn counted(a: &mut App) -> [String; 2] {
    let status = json!({"provider": "claude", "contexts": {"number": 2, "provider": "claude", "account": "a1", "since": NOW - 60, "models": ["m-2"], "before": [{"number": 1, "provider": "codex", "account": null, "since": NOW - 120, "until": NOW - 60, "models": ["m-1"]}]}});
    a.ui.rows[0].contexts = Row::of_status(&status).unwrap().contexts;
    a.ui.labels.insert("a1".into(), "work".into());
    let back = |ago| crate::gui::ui::back_at(NOW, NOW - ago);
    [format!("Context #2, Claude, work, m-2, since {}", back(60)), format!("#1, Codex, m-1, {} - {}", back(120), back(60))]
}

#[test]
fn a_tab_a_card_and_the_marks_say_which_context_of_the_session_goes_on_and_who_answered_before() {
    let (mut a, mut buf) = window(1.0);
    let [now, before] = counted(&mut a);
    a.ui.rows[0].name = "Lead".into();
    assert!(a.compose(&mut buf, W, H, 1).is_some());
    let (x, y) = title_of(&a, "s1");
    assert_eq!(at(&mut a, &mut buf, x, y).0, ["Lead", &now, &before, "Memory 900 MiB, 3 processes", "Context 120k"], "the name of the tab is what it was");
    let layout = a.ui.sidebar.chats.entries_geom[0].card.layout;
    let (x, y) = middle(layout.title);
    assert_eq!(at(&mut a, &mut buf, x, y).0, ["A question", &now, &before], "the card");
    let (x, y) = middle(layout.glyph);
    assert_eq!(at(&mut a, &mut buf, x, y).0, ["Memory 900 MiB, 3 processes", "Context 120k", &now, &before], "its marks");
    a.ui.rows[0].state = "disconnected".into();
    let (x, y) = middle(layout.title);
    assert_eq!(at(&mut a, &mut buf, x, y).0, ["A question", &now, &before], "a session that does not run has them too");
}

#[test]
fn hovering_an_archived_card_or_its_date_shows_exact_local_timestamp_in_english_and_korean() {
    let (mut a, mut buf) = window(1.0);
    let ts: u64 = 1_798_240_663;
    a.ui.sidebar.chats.items[2].archived = true;
    a.ui.sidebar.chats.items[2].updated_at = ts;
    assert!(a.compose(&mut buf, W, H, 1).is_some());
    let layout = a.ui.sidebar.chats.entries_geom[2].card.layout;
    let exact = super::chatcard::exact_time_local(ts).unwrap();
    for part in [layout.title, layout.time] {
        let (x, y) = middle(part);
        assert_eq!(at(&mut a, &mut buf, x, y).0, ["A question", "Archived: a click opens it to be read", &format!("Last spoken: {exact}")]);
    }
    a.ui.language = Lang::Korean;
    let (x, y) = middle(layout.time);
    assert_eq!(at(&mut a, &mut buf, x, y).0, ["A question", "보관됨: 누르면 읽기용으로 엽니다", &format!("마지막 대화: {exact}")]);
}

#[test]
fn multi_section_card_tooltip_paints_tinted_bands_stripes_and_dividers_in_dark_and_light() {
    use lico_gui_primitives::theme::{self, Choice, Mode};
    let px = |buf: &[u32], x: f32, y: f32| buf[y as usize * W + x as usize];
    for (choice, mode) in [(Choice::Dark, Mode::Dark), (Choice::Light, Mode::Light)] {
        let (mut a, mut buf) = window(1.0);
        a.ui.theme.choice = choice;
        counted(&mut a);
        a.ui.sidebar.chats.items[0].archived = true;
        a.ui.sidebar.chats.items[0].updated_at = 1_798_240_663;
        let name = talktip::name_of(&a.ui.sidebar.chats.items[0]);
        a.talk_told(&name, &json!({"ok": 1, "items": [{"provider": "claude", "account": "a1", "provider_session": "p1", "said": [{"person": true, "text": "Hi"}, {"person": false, "text": "Hello"}]}]}));
        assert!(a.compose(&mut buf, W, H, 1).is_some());
        let card = a.ui.sidebar.chats.entries_geom[0].clone();
        let (mx, my) = middle(card.card.layout.title);
        let (lines, rect) = at(&mut a, &mut buf, mx, my);
        let rect = rect.expect("tooltip rect");
        assert!(rect[0] >= card.rect[2] && rect[0] >= 0.0 && rect[1] >= 0.0 && rect[2] <= W as f32 && rect[3] <= H as f32, "{mode:?}: {rect:?}");
        assert_eq!(lines.len(), 7, "{mode:?}: {lines:?}");

        let sample_x = rect[2] - 3.0;
        let stripe_x = rect[0] + 1.0;
        let lh = a.line_h();
        let pad = 7.0;
        let gap = 4.0;
        // Band line start indices: Header(0), Meta(1..3), Context(3..5), UserSaid(5), AgentSaid(6)
        let ys = [
            rect[1] + 2.0,
            rect[1] + pad * 0.5 + lh + gap + 4.0,
            rect[1] + pad * 0.5 + 3.0 * lh + 2.0 * gap + 4.0,
            rect[1] + pad * 0.5 + 5.0 * lh + 3.0 * gap + 4.0,
            rect[1] + pad * 0.5 + 6.0 * lh + 4.0 * gap + 4.0,
        ];
        let expected = [
            Section::Header.style(),
            Section::Meta.style(),
            Section::Context.style(),
            Section::UserSaid.style(),
            Section::AgentSaid.style(),
        ];
        let mut seen_bgs = Vec::new();
        for (i, (y, style)) in ys.iter().zip(expected.iter()).enumerate() {
            let bg = px(&buf, sample_x, *y);
            assert_eq!(bg, theme::tone_with(mode, style.bg), "{mode:?} band {i} bg");
            seen_bgs.push(bg);
            let stripe = px(&buf, stripe_x, *y);
            match style.stripe {
                Some(col) => {
                    assert_eq!(stripe, theme::tone_with(mode, col), "{mode:?} band {i} stripe");
                    assert_ne!(stripe, bg, "{mode:?} band {i} stripe differs from bg");
                }
                None => assert_eq!(stripe, bg, "{mode:?} header has no stripe"),
            }
        }
        // All 5 bands have distinct background colors.
        for i in 0..seen_bgs.len() {
            for j in (i + 1)..seen_bgs.len() {
                assert_ne!(seen_bgs[i], seen_bgs[j], "{mode:?} band {i} vs {j} bg collision");
            }
        }
        // Check 1px horizontal divider between Header and Meta (and between every pair of bands).
        let div_color = theme::tone_with(mode, DIVIDER);
        let div_ys = [
            (rect[1] + pad * 0.5 + lh + (gap - 1.0) * 0.5).round(),
            (rect[1] + pad * 0.5 + 3.0 * lh + gap + (gap - 1.0) * 0.5).round(),
            (rect[1] + pad * 0.5 + 5.0 * lh + 2.0 * gap + (gap - 1.0) * 0.5).round(),
            (rect[1] + pad * 0.5 + 6.0 * lh + 3.0 * gap + (gap - 1.0) * 0.5).round(),
        ];
        for (i, dy) in div_ys.iter().enumerate() {
            assert_eq!(px(&buf, sample_x, *dy), div_color, "{mode:?} divider {i} at y={dy}");
        }
    }
}

#[test]
fn health_tooltip_paints_severity_tinted_bands_and_merges_warn_with_memory() {
    use crate::gui::ui::memrow;
    let px = |buf: &[u32], x: f32, y: f32| buf[y as usize * W + x as usize];
    let limits = memrow::limits();
    let cases = [
        (100, Level::Ok, Section::Health(Level::Ok).style()),
        (limits.warn_mb, Level::Orange, Section::Health(Level::Orange).style()),
        (limits.limit_mb, Level::Red, Section::Health(Level::Red).style()),
    ];
    let mut bgs = Vec::new();
    for (max_mb, lvl, mem_style) in cases {
        let (mut a, mut buf) = window(1.0);
        a.ui.rows[0].max_rss_kb = max_mb * 1024;
        a.ui.rows[0].fill = Some((120_000, Some(1_000_000)));
        assert!(a.compose(&mut buf, W, H, 1).is_some());
        let card = a.ui.sidebar.chats.entries_geom[0].clone();
        let (mx, my) = middle(card.card.layout.glyph);
        let (lines, rect) = at(&mut a, &mut buf, mx, my);
        let rect = rect.expect("health tooltip rect");
        assert!(rect[0] >= card.rect[2] && rect[1] >= 0.0 && rect[3] <= H as f32 && apart(rect, card.rect));
        let sample_x = rect[2] - 3.0;
        let stripe_x = rect[0] + 1.0;
        let mem_bg = px(&buf, sample_x, rect[1] + 2.0);
        assert_eq!(mem_bg, mem_style.bg, "{lvl:?} memory bg");
        assert_eq!(px(&buf, stripe_x, rect[1] + 2.0), mem_style.stripe.unwrap(), "{lvl:?} memory stripe");
        bgs.push(mem_bg);
        let lh = a.line_h();
        let pad = 7.0;
        if lvl == Level::Ok {
            // Memory Ok + Context Ok merge into a single contiguous band with no divider.
            assert_eq!(lines.len(), 2);
            assert_eq!(rect[3] - rect[1], (2.0 * lh + pad).ceil());
        } else {
            // Memory(lvl) + Warn(lvl) merge into one band; Context(Ok) sits below a 1px divider.
            assert_eq!(lines.len(), 3);
            let gap = 4.0;
            assert_eq!(rect[3] - rect[1], (3.0 * lh + pad + gap).ceil());
            let div_y = (rect[1] + pad * 0.5 + 2.0 * lh + (gap - 1.0) * 0.5).round();
            assert_eq!(px(&buf, sample_x, div_y), DIVIDER, "{lvl:?} divider between warn and ok context");
            assert_eq!(px(&buf, sample_x, div_y + 2.0), Section::Health(Level::Ok).style().bg, "{lvl:?} context ok band");
        }
    }
    assert_ne!(bgs[0], bgs[1]);
    assert_ne!(bgs[1], bgs[2]);
    assert_ne!(bgs[0], bgs[2]);
}

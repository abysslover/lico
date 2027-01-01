//! `M33-P21`: the tab `Usage`: how the days become weeks and months, what the lines say, what is asked of the host and what a press on a span does. The host here is a few lines that answer.

use serde_json::{json, Value};

use super::super::controls::Action;
use super::super::dashboard_ui::Row;
use super::super::numbers_view::{cache_write, cached_read, tier_totals, total_with_cache, uncached_read, written, CACHE_TOGGLE, CLOSE, MODES, PROG_FILTER, SPANS};
use super::super::panel::sendto::tests::fake_host;
use super::super::scroll_oracle::app;
use super::*;
use lico_host::handoff::Scratch;

fn day(name: &str, claude: [u64; 3], codex: u64) -> Value {
    json!({"day": name, "used": {"claude": claude, "codex": [codex, 0, 0]}})
}

/// 2026-12-27 is a Sunday: the last day of the week that began on the 21st.
fn answer() -> Value {
    json!({"ok": 1, "rev": 7, "today": "2026-12-27", "counting": null,
           "days": [day("2026-12-27", [1_000, 90_000, 500], 0), day("2026-12-21", [2_000, 0, 0], 300), day("2026-12-20", [4_000, 0, 0], 0), day("2026-11-30", [8_000, 0, 0], 0)],
           "sessions": {"open": 12, "working": 3, "ended": 1340, "archived": 25}, "index": {"building": false, "held": 1203, "of": 1220, "built": 5}})
}

fn numbers(span: usize) -> Numbers {
    let mut n = Numbers { span, ..Numbers::default() };
    n.absorb(&answer());
    n
}

fn claude(n: &Numbers) -> Vec<(String, u64)> {
    n.columns().unwrap().into_iter().map(|c| (c.name, work(&c.used[0]))).collect()
}

#[test]
fn the_days_become_weeks_from_monday_and_months_and_a_day_without_work_has_its_place() {
    let days = claude(&numbers(0));
    assert_eq!((days.len(), days[27].clone(), days[26].clone(), days[0].clone()), (28, ("12-27".into(), 1_500), ("12-26".into(), 0), ("11-30".into(), 8_000)), "from the first day that was counted");
    let weeks = claude(&numbers(1));
    assert_eq!(weeks.iter().map(|w| (w.0.as_str(), w.1)).collect::<Vec<_>>(), [("11-30", 8_000), ("12-07", 0), ("12-14", 4_000), ("12-21", 3_500)]);
    assert_eq!(claude(&numbers(2)), [("2026-11".to_string(), 8_000), ("2026-12".to_string(), 7_500)]);
    let sums = numbers(0).sums();
    assert_eq!(sums.map(|s| s[0]), [[1_000, 90_000, 500, 0], [3_000, 90_000, 500, 0], [7_000, 90_000, 500, 0]], "today, the week, the month");
}

#[test]
fn cache_write_is_absorbed_and_tier_totals_split_all_four_billing_tiers() {
    let reply = json!({
        "ok": 1, "rev": 2, "today": "2026-12-27", "counting": null,
        "days": [{
            "day": "2026-12-27",
            "used": {"claude": [1_500, 40_000, 200], "codex": [300, 5_000, 50], "agy": [100, 0, 20]},
            "cache_write": {"claude": 1_200}
        }]
    });
    let mut n = Numbers::default();
    assert_eq!((n.mode, n.show_cached, n.program), (0, true, None));
    n.absorb(&reply);
    let cols = n.columns().unwrap();
    let cl = &cols[0].used[0];
    assert_eq!((work(cl), uncached_read(cl), cache_write(cl), cached_read(cl), written(cl), total_with_cache(cl)), (1_700, 300, 1_200, 40_000, 200, 41_700));
    assert_eq!(tier_totals(&cols[0].used, None), [270, 1_200, 700, 45_000], "Output, Cache write, Input, Cached read across all programs");
    assert_eq!(tier_totals(&cols[0].used, Some(0)), [200, 1_200, 300, 40_000], "Claude only");
    let dumped = n.json(None, &[]);
    assert_eq!((&dumped["mode"], &dumped["show_cached"], &dumped["program"]), (&json!("By tier"), &json!(true), &Value::Null));
}

#[test]
fn a_number_is_told_in_few_signs() {
    let said = [0, 999, 1_000, 9_949, 9_950, 999_499, 999_500, 34_000_000, 999_499_999, 999_500_000, 5_600_000_000].map(short);
    assert_eq!(said, ["0", "999", "1.0k", "9.9k", "10k", "999k", "1.0M", "34M", "999M", "1.0B", "5.6B"]);
    assert_eq!([7, 1_203, 12_034_567].map(grouped), ["7", "1,203", "12,034,567"]);
}

#[test]
fn the_lines_say_what_the_picture_shows_and_the_first_carries_the_picture_of_all() {
    let lines = numbers(1).lines(6, true);
    let text: Vec<&str> = lines.iter().map(|l| l.text.trim_end()).collect();
    assert_eq!(text[..2], ["  Conversations   12 open (3 at work)   1340 ended   25 put away", "  Search index   1,203 of 1,220 conversations"]);
    assert_eq!((text[4], &lines[4].row), ("  Day   [Week]   Month", &Row::Spans));
    assert_eq!(text[6..9], ["  12-21   Claude 3.5k   Codex 300", "  12-14   Claude 4.0k", "  12-07"], "the newest first");
    assert_eq!(text[12..15], ["  Today   Claude 1.5k", "  This week   Claude 3.5k   Codex 300", "  This month   Claude 7.5k   Codex 300"]);
    let Look::Numbers(view) = &lines[0].look else { panic!("the picture is on the first line") };
    assert_eq!((view.lines, view.focused, view.columns.as_ref().unwrap().len()), (lines.len(), true, 4));
    assert!(lines[1..].iter().all(|l| l.look == Look::Under));
    let none = Numbers { counting: Some((1, 4)), ..Numbers::default() }.lines(6, false);
    assert_eq!(none[5].text, "  Reading the records of the programs: 25%", "before the first count is done");
}

#[test]
fn the_tab_asks_the_host_for_the_numbers_and_the_cross_and_the_spans_are_not_tabs() {
    let dir = Scratch::new("dash-usage");
    let cards = json!({"ok": 1, "tab": "x", "counts": {"unanswered": 1, "recorded": 0, "decided": 4, "all": 5}, "rows": [], "next": null, "rev": 1});
    let (socket, host) = fake_host(&dir, vec![cards.clone(), answer(), cards]);
    let mut a = app(1.0, false);
    a.socket = socket;
    a.ui.sidebar.global_scope = false;
    a.ui.sidebar.ssh_host = None;
    a.ui.sidebar.cwd = "/work/repo".into();
    a.dashboard_toggle();
    assert_eq!(a.dashboard_ref().unwrap().shown_tabs(), [0, 2, 3], "card sub-tabs inside Decisions");
    assert_eq!(super::super::dashboard_ui::Dashboard::main_tabs(), [super::super::reports_view::MAIN_DECISIONS, NUMBERS, super::super::reports_view::SEARCH]);
    assert!(a.board_click(&Action::BoardTab(NUMBERS)));
    let d = a.dashboard_ref().unwrap();
    assert_eq!((d.tab, d.numbers.sessions, d.numbers.asking), (NUMBERS, Some([12, 3, 1340, 25]), false));
    assert_eq!(a.dashboard_rows()[0].0, "Decisions 1   [Usage]   Search");
    a.ui.toolbar_geom.board = vec![("tab", 0, [0.0, 0.0, 50.0, 9.0]), ("column", 0, [0.0, 10.0, 20.0, 90.0]), ("column", 1, [20.0, 10.0, 40.0, 90.0])];
    let mut moved = |x: f64| (a.ui.mouse = (x, 50.0), a.numbers_hover_moved()).1;
    assert_eq!([moved(5.0), moved(15.0), moved(25.0), moved(60.0), moved(70.0)], [true, false, true, true, false], "drawn again only for another column");
    a.board_click(&Action::BoardTab(SPANS + 2));
    assert_eq!(a.dashboard_ref().unwrap().numbers.span, 2, "the months");
    a.numbers_span(None, 1);
    assert_eq!(a.dashboard_ref().unwrap().numbers.span, 0, "round to the days");
    assert_eq!((a.dashboard_ref().unwrap().numbers.mode, a.dashboard_ref().unwrap().numbers.show_cached, a.dashboard_ref().unwrap().numbers.program), (0, true, None));
    a.board_click(&Action::BoardTab(MODES + 1));
    assert_eq!(a.dashboard_ref().unwrap().numbers.mode, 1, "By program");
    a.board_click(&Action::BoardTab(CACHE_TOGGLE));
    assert!(!a.dashboard_ref().unwrap().numbers.show_cached, "Cached hidden");
    a.board_click(&Action::BoardTab(CACHE_TOGGLE));
    assert!(a.dashboard_ref().unwrap().numbers.show_cached, "Cached shown again");
    a.board_click(&Action::BoardTab(MODES));
    assert_eq!(a.dashboard_ref().unwrap().numbers.mode, 0, "back to By tier");
    a.board_click(&Action::BoardTab(PROG_FILTER));
    assert_eq!(a.dashboard_ref().unwrap().numbers.program, Some(0), "Claude");
    a.board_click(&Action::BoardTab(PROG_FILTER));
    assert_eq!(a.dashboard_ref().unwrap().numbers.program, Some(1), "Codex");
    a.board_click(&Action::BoardTab(PROG_FILTER));
    assert_eq!(a.dashboard_ref().unwrap().numbers.program, None, "All");
    a.dashboard_tab(0);
    a.board_click(&Action::BoardTab(CLOSE));
    assert!(a.ui.panel.is_none(), "the cross closes the screen");
    let asked = host.join().unwrap();
    assert_eq!(asked[1], json!({"op": "numbers.read"}));
    assert_eq!((asked.len(), &asked[2]["tab"]), (3, &json!("unanswered")), "back at the cards their list is read again");
}

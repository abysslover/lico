//! Unit tests for the 3-tab Dashboard (`Decisions | Usage | Search`), live `automatic -> attended`
//! counter reset, Decision analytics & drill-down, Indexed Conversation Reports (`Search`), and
//! pixel painting in English & Korean.

use serde_json::{json, Value};

use super::super::board_ui::Look;
use super::super::controls::Action;
use super::super::dashboard_ui::Dashboard;
use super::super::numbers_ui::NUMBERS;
use super::super::panel::sendto::tests::fake_host;
use super::super::panel::Step;
use super::super::reports_view::{
    DEC_BAR_BASE, DEC_BY, DEC_DETAILS, DEC_ITEM_BASE, DEC_NEXT, DEC_PERIODS, DEC_PREV, MAIN_DECISIONS, SEARCH, SEARCH_PERIODS, SEARCH_WORDS, TALK_ITEM_BASE,
};
use super::super::scroll_oracle::app;
use super::*;
use lico_gui_primitives::lang::Lang;
use lico_host::handoff::Scratch;

const W: usize = 1200;
const H: usize = 760;

fn open_window(socket: &str) -> App {
    let mut a = app(1.0, false);
    a.socket = socket.into();
    a.ui.sidebar.global_scope = false;
    a.ui.sidebar.ssh_host = None;
    a.ui.sidebar.cwd = "/work/repo".into();
    a.ui.fixed_now = Some(2_000);
    a
}

fn cards_reply(unanswered: u64, decided: u64) -> Value {
    json!({
        "ok": 1,
        "tab": "unanswered",
        "counts": {"unanswered": unanswered, "recorded": 0, "decided": decided, "all": unanswered + decided, "automatic": 0},
        "rows": [{"card": 1, "title": "Choose layout", "state": "open", "tab": "unanswered", "asker": "s1", "created_at": 1_000_000, "updated_at": 1_000_001, "delivery": ""}],
        "next": null,
        "rev": 3
    })
}

fn sample_report(auto_on: bool, auto_since: Option<i64>, auto_count: u64, has_more: bool) -> Value {
    json!({
        "ok": 1,
        "today": "2026-12-27",
        "period": "day",
        "bucket": null,
        "decisions": {
            "auto_on": auto_on,
            "auto_since": auto_since,
            "auto_since_count": auto_count,
            "today": {"manual": 3, "automatic": 2},
            "week": {"manual": 8, "automatic": 5},
            "month": {"manual": 21, "automatic": 11},
            "total": {"manual": 64, "automatic": 19},
            "days": [
                ["2026-12-27", 3, 2],
                ["2026-12-25", 2, 1],
                ["2026-12-21", 3, 2],
                ["2026-11-30", 5, 1]
            ],
            "period_total": 5,
            "offset": 0,
            "has_more": has_more,
            "items": [
                {
                    "project_dir": "/work/repo",
                    "card": 12,
                    "title": "Ship the release?",
                    "option": "a",
                    "by": "window",
                    "at": 1_766_800_000_000_i64,
                    "state": "answered",
                    "asker": "s1"
                },
                {
                    "project_dir": "/work/repo",
                    "card": 11,
                    "title": "Use default timeout?",
                    "option": "b",
                    "by": "auto",
                    "at": 1_766_790_000_000_i64,
                    "state": "done",
                    "asker": "s2"
                }
            ]
        },
        "conversations": {
            "ready": true,
            "total_indexed": 420,
            "counts": {"day": 4, "week": 19, "month": 63, "all": 420},
            "period_total": 4,
            "period_sayings": 128,
            "by_provider": {"claude": 2, "codex": 1, "agy": 1, "local": 0},
            "by_folder": [{"folder": "/work/repo", "count": 3}, {"folder": "/work/other", "count": 1}],
            "days": [["2026-12-27", 4], ["2026-12-26", 6], ["2026-12-21", 9]],
            "offset": 0,
            "has_more": false,
            "items": [
                {
                    "provider": "claude",
                    "provider_session": "ps-1",
                    "account": null,
                    "title": "Dashboard analytics review",
                    "folder": "/work/repo",
                    "at": 1_766_800_000_u64,
                    "sayings": 42,
                    "gone": false
                },
                {
                    "provider": "codex",
                    "provider_session": "ps-gone",
                    "account": null,
                    "title": "Deleted scratch talk",
                    "folder": "/work/repo",
                    "at": 1_766_790_000_u64,
                    "sayings": 7,
                    "gone": true
                }
            ]
        }
    })
}

fn full_card(id: i64) -> Value {
    json!({
        "ok": 1,
        "card": id,
        "title": format!("Card {id}"),
        "body": "Full details",
        "state": "answered",
        "asker": "s1",
        "created_at": 1_000_000,
        "options": [{"id": "a", "text": "Yes"}, {"id": "b", "text": "No"}],
        "delivery": {"state": "told"},
        "revision": 1,
        "answer": {"option": "a", "note": "looks good", "by": "window"}
    })
}

fn frame(a: &mut App) -> Vec<u32> {
    let mut buf = vec![0u32; W * H];
    a.dirty = true;
    assert!(a.compose(&mut buf, W, H, 0).is_some());
    buf
}

#[test]
fn three_top_level_tabs_have_exact_order_and_unanswered_badge_on_decisions() {
    let dir = Scratch::new("rep-tabs");
    let usage = json!({"ok": 1, "rev": 1, "today": "2026-12-27", "counting": null, "days": [], "sessions": {"open": 1, "working": 0, "ended": 2, "archived": 0}, "index": {"building": false, "held": 2, "of": 2, "built": 0}});
    let rep = sample_report(false, None, 0, false);
    let (socket, host) = fake_host(&dir, vec![cards_reply(2, 3), cards_reply(2, 3), usage, rep, cards_reply(2, 3)]);
    let mut a = open_window(&socket);
    a.dashboard_toggle();
    assert_eq!(Dashboard::main_tabs(), [MAIN_DECISIONS, NUMBERS, SEARCH]);
    let lines = a.dashboard_drawn().unwrap();
    let Look::Tabs(tabs) = &lines[0].look else { panic!("expected top-level Look::Tabs") };
    let summary: Vec<(&str, usize, u64, bool)> = tabs.iter().map(|t| (t.name.as_str(), t.at, t.count, t.active)).collect();
    assert_eq!(summary, [("Decisions", MAIN_DECISIONS, 2, true), ("Usage", NUMBERS, 0, false), ("Search", SEARCH, 0, false)]);
    assert_eq!(lines[0].text, "[Decisions 2]   Usage   Search");

    // Switch sub-tab inside Decisions to Decided (2), then to Usage, Search, and back to Decisions -> remembers Decided (2).
    assert!(a.board_click(&Action::BoardTab(2)));
    assert_eq!(a.dashboard_ref().unwrap().card_tab_idx, 2);
    assert!(a.board_click(&Action::BoardTab(NUMBERS)));
    assert_eq!(a.dashboard_rows()[0].0, "Decisions 2   [Usage]   Search");
    assert!(a.board_click(&Action::BoardTab(SEARCH)));
    assert_eq!(a.dashboard_rows()[0].0, "Decisions 2   Usage   [Search]");
    assert!(a.board_click(&Action::BoardTab(MAIN_DECISIONS)));
    let d = a.dashboard_ref().unwrap();
    assert_eq!((d.tab, d.card_tab_idx), (2, 2));
    let asked = host.join().unwrap();
    assert_eq!(asked[2]["op"], json!("numbers.read"));
    assert_eq!(asked[3]["op"], json!("reports.read"));
    assert_eq!(asked[4]["tab"], json!("decided"));
}

#[test]
fn automatic_to_attended_resets_live_counter_immediately_to_zero() {
    let dir = Scratch::new("rep-auto-reset");
    let (socket, host) = fake_host(
        &dir,
        vec![
            cards_reply(1, 2),
            json!({"ok": 1, "on": false, "since": null, "decided_since": 0}),
            json!({"ok": 1, "on": true, "since": 1_766_800_123_000_i64, "decided_since": 0}),
        ],
    );
    let mut a = open_window(&socket);
    a.auto_sync(&json!({"on": true, "since": 1_766_800_000_000_i64, "decided_since": 4, "left": [{"dir": "/work/repo", "cards": 4}]}));
    assert_eq!(a.live_auto_state(), (true, Some(1_766_800_000_000), 4));
    assert!(Reports::auto_badge(true, Some(1_766_800_000_000), 4).starts_with("Auto 4 (since "));

    a.dashboard_toggle();
    let before: Vec<String> = a.dashboard_rows().into_iter().map(|r| r.0).collect();
    assert!(before.iter().any(|l| l.contains("Auto 4 (since ")), "{before:?}");

    // Switching automatic -> attended resets immediately to 0 without waiting for a poll.
    assert!(a.auto_click(&Action::AutoDecide(false)));
    assert_eq!((a.ui.auto.on, a.ui.auto.since, a.ui.auto.decided_since), (false, None, 0));
    assert_eq!(a.live_auto_state(), (false, None, 0));
    let d = a.dashboard_ref().unwrap();
    assert_eq!((d.reports.auto_on, d.reports.auto_since, d.reports.auto_since_count), (false, None, 0));
    let after: Vec<String> = a.dashboard_rows().into_iter().map(|r| r.0).collect();
    assert!(after.iter().any(|l| l.contains("Auto 0 (Attended)")), "{after:?}");

    // Even if a stale payload sends decided_since > 0 while on == false, it clamps to 0 / None.
    a.auto_sync(&json!({"on": false, "since": 1_766_800_000_000_i64, "decided_since": 9, "left": [{"dir": "/work/repo", "cards": 4}]}));
    assert_eq!(a.live_auto_state(), (false, None, 0));

    // Switching attended -> automatic applies authoritative since and starts both badges at 0 (not 4).
    assert!(a.auto_click(&Action::AutoDecide(true)));
    assert_eq!(a.live_auto_state(), (true, Some(1_766_800_123_000), 0));
    assert_eq!(a.auto_json()["badge"], json!("0"));
    let back_on: Vec<String> = a.dashboard_rows().into_iter().map(|r| r.0).collect();
    assert!(back_on.iter().any(|l| l.contains("Auto 0 (since ")), "{back_on:?}");
    host.join().unwrap();
}

#[test]
fn decision_period_switching_and_chart_column_bucketing() {
    let dir = Scratch::new("rep-periods");
    let rep = sample_report(true, Some(1_766_800_000_000), 2, false);
    let (socket, host) = fake_host(&dir, vec![cards_reply(1, 2), rep.clone(), rep.clone(), rep.clone(), rep]);
    let mut a = open_window(&socket);
    a.dashboard_toggle();

    for (idx, period) in ["day", "week", "month", "all"].iter().enumerate() {
        assert!(a.board_click(&Action::BoardTab(DEC_PERIODS + idx)));
        let d = a.dashboard_ref().unwrap();
        assert_eq!(d.reports.dec_period, idx);
        let cols = d.reports.decision_columns();
        assert!(!cols.is_empty(), "period={period}");
        if idx == 0 {
            let last = cols.last().unwrap();
            assert_eq!((last.bucket.as_str(), last.manual, last.automatic), ("2026-12-27", 3, 2));
        } else if idx == 1 {
            let last = cols.last().unwrap();
            assert_eq!((last.bucket.as_str(), last.manual, last.automatic), ("2026-12-21", 8, 5));
        } else if idx == 2 {
            assert_eq!(cols.iter().map(|c| (c.label.as_str(), c.manual, c.automatic)).collect::<Vec<_>>(), [("2026-11", 5, 1), ("2026-12", 8, 5)]);
        }
    }
    let asked = host.join().unwrap();
    let periods: Vec<&str> = asked[1..].iter().map(|r| r["period"].as_str().unwrap()).collect();
    assert_eq!(periods, ["day", "week", "month", "all"]);
}

#[test]
fn details_button_and_bar_click_open_drilldown_filter_paginate_and_open_card() {
    let dir = Scratch::new("rep-drill");
    let rep_more = sample_report(false, None, 0, true);
    let mut rep_page2 = sample_report(false, None, 0, false);
    rep_page2["decisions"]["offset"] = json!(50);
    let (socket, host) = fake_host(
        &dir,
        vec![
            cards_reply(1, 2),
            rep_more.clone(), // DEC_DETAILS open
            rep_more.clone(), // DEC_BY manual
            rep_page2,        // DEC_NEXT
            rep_more.clone(), // DEC_PREV
            rep_more,         // DEC_BAR_BASE click
            full_card(12),    // DEC_ITEM_BASE click -> decision.get
        ],
    );
    let mut a = open_window(&socket);
    a.dashboard_toggle();

    assert!(a.board_click(&Action::BoardTab(DEC_DETAILS)));
    assert!(a.dashboard_ref().unwrap().reports.dec_details && a.dashboard_ref().unwrap().reports.dec_drill);
    assert!(a.board_click(&Action::BoardTab(DEC_BY + 1)));
    assert!(a.board_click(&Action::BoardTab(DEC_NEXT)));
    assert!(a.board_click(&Action::BoardTab(DEC_PREV)));

    // Click the newest bar column and verify bucket drill-down.
    let col_count = a.dashboard_ref().unwrap().reports.decision_columns().len();
    assert!(col_count > 0);
    assert!(a.board_click(&Action::BoardTab(DEC_BAR_BASE + col_count - 1)));
    assert_eq!(a.dashboard_ref().unwrap().reports.dec_bucket.as_deref(), Some("2026-12-27"));

    // Click drilled-down item 0 -> calls decision.get and expands card 12.
    assert!(a.board_click(&Action::BoardTab(DEC_ITEM_BASE)));
    assert_eq!(a.dashboard_ref().unwrap().expanded, Some(12));
    assert_eq!(a.dashboard_ref().unwrap().earlier.as_deref(), Some("a"));

    // Back to list and toggle Details off -> returns to summary + live cards.
    a.dashboard_back();
    assert!(a.board_click(&Action::BoardTab(DEC_DETAILS)));
    let r = &a.dashboard_ref().unwrap().reports;
    assert!(!r.dec_details && !r.dec_drill && r.dec_bucket.is_none());

    let asked = host.join().unwrap();
    assert_eq!(asked[2]["by"], json!("manual"));
    assert_eq!(asked[3]["offset"], json!(50));
    assert_eq!(asked[4]["offset"], json!(0));
    assert_eq!(asked[5]["bucket"], json!("2026-12-27"));
    assert_eq!(asked[6], json!({"op": "decision.get", "dir": "/work/repo", "card": 12}));
}

#[test]
fn search_tab_reports_period_switching_conversation_open_and_words_bridge() {
    let dir = Scratch::new("rep-search");
    let rep = sample_report(false, None, 0, false);
    let ok = json!({"ok": 0, "error": "unknown"});
    let (socket, host) = fake_host(&dir, vec![cards_reply(0, 1), rep.clone(), rep.clone(), ok.clone(), ok.clone(), ok]);
    let mut a = open_window(&socket);
    a.dashboard_toggle();

    assert!(a.board_click(&Action::BoardTab(SEARCH)));
    let d = a.dashboard_ref().unwrap();
    assert_eq!((d.tab, d.reports.conv_total_indexed, d.reports.search_period_sayings, d.reports.conv_items.len()), (SEARCH, 420, 128, 2));
    assert!(a.dashboard_rows().iter().any(|r| r.0.contains("Indexed conversations 420")));

    // Switch Search period to Weekly.
    assert!(a.board_click(&Action::BoardTab(SEARCH_PERIODS + 1)));
    assert_eq!(a.dashboard_ref().unwrap().reports.search_period, 1);

    // Clicking a `gone: true` item flashes cleanly without closing panel or calling host.
    assert!(a.board_click(&Action::BoardTab(TALK_ITEM_BASE + 1)));
    assert_eq!(a.ui.flash.as_deref(), Some("Deleted: there is nothing to open."));
    assert!(a.dashboard_ref().is_some());

    // `Search words...` bridge opens Step::Words cleanly.
    assert!(a.board_click(&Action::BoardTab(SEARCH_WORDS)));
    assert!(matches!(a.ui.panel.as_ref().map(|p| &p.step), Some(Step::Words)));

    // Clicking a live item closes panel and invokes session.create with via="gui:search".
    a.panel_open(Step::Dashboard);
    if let Some(p) = a.ui.panel.as_mut() {
        let mut dash = Dashboard { dir: "/work/repo".into(), tab: SEARCH, ..Dashboard::default() };
        dash.reports.absorb(&rep);
        p.dashboard = Some(dash);
    }
    assert!(a.board_click(&Action::BoardTab(TALK_ITEM_BASE)));
    assert!(a.ui.panel.is_none());

    let asked = host.join().unwrap();
    assert_eq!(asked[1]["op"], json!("reports.read"));
    assert_eq!(asked[2]["period"], json!("week"));
    let create = asked.iter().find(|r| r["op"] == "session.create").unwrap_or_else(|| panic!("no session.create in {asked:?}"));
    assert_eq!(
        (create["kind"].as_str(), create["resume_id"].as_str(), create["cwd"].as_str(), create["via"].as_str()),
        (Some("claude"), Some("ps-1"), Some("/work/repo"), Some("gui:search"))
    );
}

#[test]
fn paint_smoke_for_summary_drill_search_and_korean_translations() {
    let dir = Scratch::new("rep-paint");
    let rep = sample_report(true, Some(1_766_800_000_000), 3, true);
    let (socket, host) = fake_host(&dir, vec![cards_reply(2, 4), rep.clone(), rep.clone(), rep]);
    let mut a = open_window(&socket);
    a.dashboard_toggle();
    a.reports_ask(false);

    for lang in [Lang::English, Lang::Korean] {
        a.ui.language = lang;
        // 1. Decisions summary view
        frame(&mut a);
        let j = a.dashboard_json();
        let main_tabs = j["main_tabs"].as_array().unwrap();
        assert_eq!(main_tabs.len(), 3);
        let mut rects: Vec<[f64; 4]> = main_tabs.iter().map(|t| [0, 1, 2, 3].map(|i| t["rect"][i].as_f64().unwrap())).collect();
        rects.push([0, 1, 2, 3].map(|i| j["close"][i].as_f64().unwrap()));
        for pair in rects.windows(2) {
            assert!(pair[0][2] <= pair[1][0], "main tabs overlap: {rects:?}");
        }
        assert!(!j["reports"]["bars"].as_array().unwrap().is_empty(), "expected summary bars");
        assert!(!j["reports"]["controls"].as_array().unwrap().is_empty(), "expected summary controls");

        // Verify hover detection over first bar.
        let bar0 = j["reports"]["bars"][0]["rect"].as_array().unwrap();
        a.ui.mouse = ((bar0[0].as_f64().unwrap() + bar0[2].as_f64().unwrap()) / 2.0, (bar0[1].as_f64().unwrap() + bar0[3].as_f64().unwrap()) / 2.0);
        assert!(a.reports_hover_moved());
        assert!(!a.reports_hover_moved());
        a.ui.mouse = (0.0, 0.0);
        assert!(a.reports_hover_moved());
    }

    // 2. Decisions Details drill-down view
    assert!(a.board_click(&Action::BoardTab(DEC_DETAILS)));
    frame(&mut a);
    assert_eq!(a.dashboard_json()["reports"]["dec_drill"], json!(true));

    // 3. Search view (English & Korean)
    assert!(a.board_click(&Action::BoardTab(SEARCH)));
    for lang in [Lang::English, Lang::Korean] {
        a.ui.language = lang;
        frame(&mut a);
        let j = a.dashboard_json();
        assert_eq!(j["main_tab"], json!("search"));
        assert!(!j["reports"]["bars"].as_array().unwrap().is_empty(), "expected search bars");
        assert!(!j["reports"]["controls"].as_array().unwrap().is_empty(), "expected search controls");
    }
    host.join().unwrap();
}

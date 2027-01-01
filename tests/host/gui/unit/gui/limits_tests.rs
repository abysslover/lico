use super::super::scroll_oracle::app;
use super::*;

const W: usize = 1400;
const H: usize = 900;
const NOW: u64 = 1_000_000;

fn status() -> Value {
    json!({"limits": [
        {"provider": "claude", "usage": {"updated_at": 5, "weekly_remaining_pct": 87, "weekly_resets_at": NOW + 2 * 86_400 + 5 * 3_600}},
        {"provider": "claude", "account": "a1", "label": "claude_initial", "usage": {"updated_at": 4, "weekly_remaining_pct": 90}},
        {"provider": "codex", "usage": null},
        {"provider": "codex", "account": "c1", "label": "codex_initial", "usage": {"updated_at": 1, "short_remaining_pct": 0, "short_resets_at": NOW + 600, "weekly_remaining_pct": 20}},
        {"provider": "agy", "usage": {"updated_at": 1, "short_remaining_pct": 3, "short_resets_at": NOW - 1, "weekly_remaining_pct": 86}},
        {"provider": "local", "usage": null},
    ]})
}

fn text(limits: &[Limit], cols: usize) -> String {
    line(limits, NOW, cols).into_iter().map(|(text, _)| text).collect()
}

#[test]
fn each_program_stands_once_with_what_was_said_last_and_without_the_names_of_accounts() {
    let all = of(&status());
    let whole = "Claude 5h:-- Wk:87% (2d5h) | Codex 5h:0% (10m) Wk:20% | Agy 5h:reset Wk:86% | Local 5h:-- Wk:--";
    assert_eq!(text(&all, whole.len()), whole);
    assert_eq!(text(&all, whole.len() - 1), "Claude 5h:-- Wk:87% | Codex 5h:0% Wk:20% | Agy 5h:reset Wk:86% | Local 5h:-- Wk:--");
    assert_eq!(text(&all, 10), "Claude Wk:87% | Codex 5h:0% | Agy Wk:86% | Local 5h:--", "the window that has the least left; one that began anew is not that");
    let levels = |l: &Limit| parts(l, NOW, Say::All).iter().map(|(_, level)| level.word()).collect::<Vec<_>>();
    assert_eq!(all.iter().map(levels).collect::<Vec<_>>(), [vec!["unknown", "ok"], vec!["critical", "low"], vec!["ok", "ok"], vec!["unknown", "unknown"]]);
    assert_eq!([9, 10, 24, 25].map(Level::of), [Level::Critical, Level::Low, Level::Low, Level::Ok]);
    assert_eq!((of(&json!({})).len(), text(&[], 50)), (0, String::new()));
}

#[test]
fn the_line_stands_at_the_right_end_of_the_window_in_its_colours_and_the_hints_end_before_it() {
    let mut a = app(1.0, false);
    a.ui.fixed_now = Some(NOW);
    let frame = |a: &mut App| {
        let mut buf = vec![0u32; W * H];
        assert!(a.compose(&mut buf, W, H, 0).is_some());
        buf
    };
    frame(&mut a);
    assert_eq!((a.ui.limits.rect, a.ui.limits.text.as_str()), (None, ""), "nothing is said until the host said it");
    a.dirty = false;
    a.limits_said(&status());
    assert!(std::mem::take(&mut a.dirty));
    a.limits_said(&status());
    assert!(!a.dirty, "the same word in the same minute");
    a.ui.fixed_now = Some(NOW + 60);
    a.limits_said(&status());
    assert!(a.dirty, "the times go on");
    let buf = frame(&mut a);
    let [x0, y0, x1, y1] = a.ui.limits.rect.unwrap();
    assert!(x1 as usize <= W && x1 as usize > W - 20 && y1 as usize == H, "{:?}", a.ui.limits.rect);
    let red = |p: &u32| (p >> 16 & 255) > 180 && (p >> 8 & 255) < 140;
    assert!((y0 as usize..H).any(|y| buf[y * W + x0 as usize..(y + 1) * W].iter().any(red)), "what is used up is red");
    let ends = (y0 as usize..H).filter_map(|y| (0..x0 as usize).rev().find(|x| buf[y * W + x] != buf[y * W + x0 as usize - 1])).max().unwrap();
    assert!(ends + 8 < x0 as usize, "the hints end at {ends}, the limits begin at {x0}");
}

#[test]
fn quota_popover_toggles_switches_dismisses_and_formats_per_account_resets() {
    let mut a = app(1.0, false);
    a.ui.fixed_now = Some(NOW);
    let multi = json!({"limits": [
        {"provider": "claude", "account": "a1", "label": "work_acct", "usage": {"updated_at": 10, "short_remaining_pct": 42, "short_resets_at": NOW + 3_720, "weekly_remaining_pct": 87, "weekly_resets_at": NOW + 2 * 86_400 + 5 * 3_600}},
        {"provider": "claude", "account": "a2", "label": "personal_acct", "usage": {"updated_at": 8, "short_remaining_pct": 95, "weekly_remaining_pct": 12}},
        {"provider": "codex", "usage": {"updated_at": 5, "short_remaining_pct": 0, "short_resets_at": NOW + 600, "weekly_remaining_pct": 20}},
        {"provider": "agy", "usage": {"updated_at": 1, "short_remaining_pct": 3, "short_resets_at": NOW - 1, "weekly_remaining_pct": 86}},
    ]});
    a.limits_said(&multi);
    let frame = |a: &mut App| {
        let mut buf = vec![0u32; W * H];
        assert!(a.compose(&mut buf, W, H, 0).is_some());
    };
    frame(&mut a);
    assert_eq!(a.limits_json()["popover"]["open"], json!(false));
    assert_eq!(a.ui.limits.seg_rects.len(), 3);

    // Click Claude segment -> opens popover with both accounts and exact local reset time + countdown
    let claude_rect = a.ui.limits.seg_rects.iter().find(|(w, _)| w == "Claude").unwrap().1;
    let hit_claude = a.ui.controls.hit_at((claude_rect[0] + claude_rect[2]) * 0.5, (claude_rect[1] + claude_rect[3]) * 0.5);
    assert_eq!(hit_claude, Some(Action::LimitsClick("Claude".into())));
    assert!(a.limits_click(&hit_claude));
    frame(&mut a);
    let pop = a.limits_json()["popover"].clone();
    assert_eq!(pop["open"], json!(true));
    assert_eq!(pop["who"], json!("Claude"));
    let pop_rect = a.ui.limits.popover_rect.unwrap();
    assert!(pop_rect[0] >= 4.0 && pop_rect[2] <= W as f32 - 4.0 && pop_rect[1] >= 4.0 && pop_rect[3] <= claude_rect[1]);
    let rows = pop["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["label"], json!("work_acct"));
    assert_eq!(rows[0]["short"], json!(format!("5h: 42% reset {} (1h02m)", back_at(NOW, NOW + 3_720))));
    assert_eq!(rows[0]["week"], json!(format!("Wk: 87% reset {} (2d5h)", back_at(NOW, NOW + 2 * 86_400 + 5 * 3_600))));
    assert_eq!(rows[1]["label"], json!("personal_acct"));
    assert_eq!(rows[1]["week_level"], json!("low"));

    // Click inside popover -> consumed, stays open
    let hit_inside = a.ui.controls.hit_at((pop_rect[0] + pop_rect[2]) * 0.5, (pop_rect[1] + pop_rect[3]) * 0.5);
    assert_eq!(hit_inside, Some(Action::LimitsPopover));
    assert!(a.limits_click(&hit_inside));
    assert!(a.ui.limits.is_open());

    // Click Codex segment -> switches popover to Codex with Default fallback label
    let codex_rect = a.ui.limits.seg_rects.iter().find(|(w, _)| w == "Codex").unwrap().1;
    let hit_codex = a.ui.controls.hit_at((codex_rect[0] + codex_rect[2]) * 0.5, (codex_rect[1] + codex_rect[3]) * 0.5);
    assert_eq!(hit_codex, Some(Action::LimitsClick("Codex".into())));
    assert!(a.limits_click(&hit_codex));
    frame(&mut a);
    let pop = a.limits_json()["popover"].clone();
    assert_eq!(pop["who"], json!("Codex"));
    assert_eq!(pop["rows"][0]["label"], json!("Default"));
    assert_eq!(pop["rows"][0]["short_level"], json!("critical"));

    // Click Codex again -> closes popover
    assert!(a.limits_click(&hit_codex));
    assert!(!a.ui.limits.is_open());

    // Backdrop click closes popover and consumes click
    assert!(a.limits_click(&hit_claude));
    assert!(a.ui.limits.is_open());
    assert!(a.limits_click(&None));
    assert!(!a.ui.limits.is_open());

    // Escape closes popover before stopping a working turn or leaving the session
    a.ui.rows = vec![crate::gui::ui::Row { session: "s1".into(), state: "running".into(), busy_since: NOW - 5, ..Default::default() }];
    a.session = "s1".into();
    assert!(a.limits_click(&hit_claude));
    assert!(a.ui.limits.is_open());
    a.on_escape(false);
    assert!(!a.ui.limits.is_open());
    assert_eq!(a.session, "s1", "escape dismissed popover without leaving the session");
}

#[test]
fn parses_reset_credits_fields_for_codex_agy_and_claude() {
    let exp = NOW + 5 * 86_400;
    let data = json!({"limits": [
        {
            "provider": "Codex",
            "account": "c1",
            "label": "Work",
            "usage": {
                "updated_at": 10,
                "weekly_remaining_pct": 80,
                "weekly_resets_at": NOW + 86_400,
                "short_remaining_pct": 50,
                "short_resets_at": NOW + 3_600,
                "reset_credits_available": 2,
                "reset_credits_claimable": 1,
                "reset_credits_next_id": "RateLimitResetCredit_1",
                "reset_credits_expires_at": exp,
                "reset_credits_can_consume": true
            }
        },
        {
            "provider": "agy",
            "account": "g1",
            "label": "Main",
            "usage": {
                "updated_at": 9,
                "weekly_remaining_pct": 60,
                "reset_credits_available": 3,
                "reset_credits_can_consume": false
            }
        },
        {
            "provider": "claude",
            "account": "a1",
            "label": "Personal",
            "usage": {
                "updated_at": 8,
                "weekly_remaining_pct": 70
            }
        }
    ]});
    let accts = accounts_of(&data);
    assert_eq!(accts.len(), 3);

    // Codex with credits + expiry + consume enabled
    assert_eq!(accts[0].who, "Codex");
    assert_eq!(accts[0].provider_id, "codex");
    assert_eq!(accts[0].account_id.as_deref(), Some("c1"));
    assert_eq!(accts[0].reset_available, Some(2));
    assert_eq!(accts[0].reset_claimable, Some(1));
    assert_eq!(accts[0].reset_next_id.as_deref(), Some("RateLimitResetCredit_1"));
    assert_eq!(accts[0].reset_expires_at, Some(exp));
    assert!(accts[0].reset_can_consume);

    // AGY banked resets reported via reset_credits_available, non-consumable
    assert_eq!(accts[1].who, "Agy");
    assert_eq!(accts[1].provider_id, "agy");
    assert_eq!(accts[1].account_id.as_deref(), Some("g1"));
    assert_eq!(accts[1].reset_available, Some(3));
    assert_eq!(accts[1].reset_claimable, None);
    assert_eq!(accts[1].reset_next_id, None);
    assert_eq!(accts[1].reset_expires_at, None);
    assert!(!accts[1].reset_can_consume);

    // Claude with unknown reset credits (None)
    assert_eq!(accts[2].who, "Claude");
    assert_eq!(accts[2].provider_id, "claude");
    assert_eq!(accts[2].account_id.as_deref(), Some("a1"));
    assert_eq!(accts[2].reset_available, None);
    assert!(!accts[2].reset_can_consume);

    // Formatted Resets line
    let (codex_txt, _) = fmt_reset_credits(accts[0].reset_available, accts[0].reset_expires_at);
    assert_eq!(codex_txt, format!("Resets: 2 (exp {})", short_date(exp)));
    let (zero_txt, _) = fmt_reset_credits(Some(0), None);
    assert_eq!(zero_txt, "Resets: 0");
    let (none_txt, _) = fmt_reset_credits(None, None);
    assert_eq!(none_txt, "Resets: --");
}

#[test]
fn two_click_reset_confirmation_arms_and_clears_on_close_or_switch() {
    let mut a = app(1.0, false);
    a.ui.fixed_now = Some(NOW);
    a.limits_said(&json!({"limits": [
        {"provider": "codex", "account": "c1", "label": "Work", "usage": {"updated_at": 10, "short_remaining_pct": 15, "reset_credits_available": 2, "reset_credits_next_id": "cred_1", "reset_credits_can_consume": true}},
        {"provider": "agy", "account": "g1", "label": "AgyMain", "usage": {"updated_at": 9, "short_remaining_pct": 80, "reset_credits_available": 1, "reset_credits_can_consume": false}}
    ]}));

    // Open Codex popover
    assert!(a.limits_click(&Some(Action::LimitsClick("Codex".into()))));
    assert_eq!(a.ui.limits.confirm_reset, None);

    // 1st click arms confirmation without consuming or opening browser
    let reset_action = Some(Action::LimitsReset("codex".into(), Some("c1".into())));
    assert!(a.limits_click(&reset_action));
    assert_eq!(a.ui.limits.confirm_reset, Some(("codex".into(), Some("c1".into()))));
    assert!(!a.ui.limits.busy_reset);

    // Switching provider clears confirmation
    assert!(a.limits_click(&Some(Action::LimitsClick("Agy".into()))));
    assert_eq!(a.ui.limits.confirm_reset, None);

    // Switch back, arm again, and clear on backdrop click
    assert!(a.limits_click(&Some(Action::LimitsClick("Codex".into()))));
    assert!(a.limits_click(&reset_action));
    assert!(a.ui.limits.confirm_reset.is_some());
    assert!(a.limits_click(&None));
    assert!(!a.ui.limits.is_open());
    assert_eq!(a.ui.limits.confirm_reset, None);

    // Arm again and clear via close() (Escape path)
    assert!(a.limits_click(&Some(Action::LimitsClick("Codex".into()))));
    assert!(a.limits_click(&reset_action));
    assert!(a.ui.limits.confirm_reset.is_some());
    assert!(a.ui.limits.close());
    assert_eq!(a.ui.limits.confirm_reset, None);
}

#[test]
fn popover_hits_reset_refresh_and_url_without_overlap_at_normal_and_narrow_widths() {
    let mut a = app(1.0, false);
    a.ui.fixed_now = Some(NOW);
    a.limits_said(&json!({"limits": [
        {"provider": "codex", "account": "c1", "label": "Work", "usage": {
            "updated_at": 10,
            "short_remaining_pct": 12,
            "short_resets_at": NOW + 3_600,
            "weekly_remaining_pct": 40,
            "weekly_resets_at": NOW + 86_400,
            "reset_credits_available": 2,
            "reset_credits_expires_at": NOW + 5 * 86_400,
            "reset_credits_can_consume": true
        }}
    ]}));
    assert!(a.limits_click(&Some(Action::LimitsClick("Codex".into()))));

    let rects_overlap = |r1: Rect, r2: Rect| r1[0] < r2[2] && r2[0] < r1[2] && r1[1] < r2[3] && r2[1] < r1[3];

    for (w, h) in [(W, H), (260usize, 420usize)] {
        let mut buf = vec![0u32; w * h];
        assert!(a.compose(&mut buf, w, h, 0).is_some());
        let pop = a.ui.limits.popover_rect.expect("popover rect present");
        assert!(pop[0] >= 0.0 && pop[1] >= 0.0 && pop[2] <= w as f32 && pop[3] <= h as f32, "popover {pop:?} fits in {w}x{h}");

        let reset_hit = a.ui.controls.hits.iter().rev().find(|hit| matches!(hit.action, Action::LimitsReset(ref p, ref ac) if p == "codex" && ac.as_deref() == Some("c1"))).expect("reset button hit");
        let refresh_hit = a.ui.controls.hits.iter().rev().find(|hit| hit.action == Action::LimitsRefresh("Codex".into())).expect("refresh button hit");
        let url_hit = a.ui.controls.hits.iter().rev().find(|hit| hit.action == Action::LimitsOpenUrl("Codex".into())).expect("open url button hit");

        for r in [reset_hit.rect, refresh_hit.rect, url_hit.rect] {
            assert!(r[0] >= pop[0] && r[1] >= pop[1] && r[2] <= pop[2] && r[3] <= pop[3], "btn {r:?} inside popover {pop:?} at {w}x{h}");
            assert!(r[2] > r[0] && r[3] > r[1], "non-empty btn {r:?} at {w}x{h}");
        }
        assert!(!rects_overlap(refresh_hit.rect, url_hit.rect), "footer buttons must not overlap at {w}x{h}: {:?} vs {:?}", refresh_hit.rect, url_hit.rect);
        assert!(!rects_overlap(reset_hit.rect, refresh_hit.rect), "reset and refresh must not overlap at {w}x{h}");
        assert!(!rects_overlap(reset_hit.rect, url_hit.rect), "reset and url must not overlap at {w}x{h}");

        // Verify topmost hit-testing matches every button center
        for hit in [reset_hit, refresh_hit, url_hit] {
            let cx = (hit.rect[0] + hit.rect[2]) * 0.5;
            let cy = (hit.rect[1] + hit.rect[3]) * 0.5;
            assert_eq!(a.ui.controls.hit_at(cx, cy), Some(hit.action.clone()), "center hit at {w}x{h}");
        }
    }
}

#[test]
fn quota_reset_and_refresh_handlers_update_limits_and_flash_all_outcomes() {
    let mut a = app(1.0, false);
    a.ui.fixed_now = Some(NOW);
    a.ui.limits.busy_refresh = true;

    let updated = json!([
        {"provider": "codex", "account": "c1", "label": "Work", "usage": {"updated_at": 20, "short_remaining_pct": 100, "weekly_remaining_pct": 100, "reset_credits_available": 1, "reset_credits_can_consume": true}}
    ]);
    a.on_quota_refresh_done("Codex", json!({"ok": 1, "limits": updated}));
    assert!(!a.ui.limits.busy_refresh);
    assert_eq!(a.ui.flash.as_deref(), Some("Quota refreshed."));
    assert_eq!(a.ui.limits.accounts[0].reset_available, Some(1));

    a.ui.limits.busy_refresh = true;
    a.on_quota_refresh_done("Codex", json!({"ok": 0, "error": "timeout"}));
    assert!(!a.ui.limits.busy_refresh);
    assert_eq!(a.ui.flash.as_deref(), Some("Quota refresh failed."));

    for (outcome, expected) in [
        ("reset", "Reset applied."),
        ("alreadyRedeemed", "Already redeemed."),
        ("nothingToReset", "Nothing to reset right now."),
        ("noCredit", "No reset credits available."),
    ] {
        a.ui.limits.busy_reset = true;
        a.ui.limits.confirm_reset = Some(("codex".into(), Some("c1".into())));
        let next_limits = json!([
            {"provider": "codex", "account": "c1", "label": "Work", "usage": {"updated_at": 30, "short_remaining_pct": 100, "reset_credits_available": 0, "reset_credits_can_consume": false}}
        ]);
        a.on_quota_reset_done("codex", Some("c1"), json!({"ok": 1, "outcome": outcome, "limits": next_limits}));
        assert!(!a.ui.limits.busy_reset);
        assert_eq!(a.ui.limits.confirm_reset, None);
        assert_eq!(a.ui.flash.as_deref(), Some(expected));
        assert_eq!(a.ui.limits.accounts[0].reset_available, Some(0));
    }

    a.ui.limits.busy_reset = true;
    a.ui.limits.confirm_reset = Some(("claude".into(), Some("a1".into())));
    a.on_quota_reset_done("claude", Some("a1"), json!({"ok": 0, "error": "provider_reset_unsupported"}));
    assert!(!a.ui.limits.busy_reset);
    assert_eq!(a.ui.limits.confirm_reset, None);
    assert_eq!(a.ui.flash.as_deref(), Some("Direct reset is not exposed by this provider CLI yet."));

    // Confirm Korean translations exist for all new strings without U+00B7
    let _ko = lang::scoped(lang::Lang::Korean);
    for key in [
        "Resets:", "Refresh", "Refreshing...", "Reset now", "Confirm reset?", "Resetting...",
        "No reset credits", "Reset applied.", "Already redeemed.", "Nothing to reset right now.",
        "No reset credits available.", "Direct reset is not exposed by this provider CLI yet.",
        "Quota refreshed.", "Quota refresh failed.",
    ] {
        let tr = lang::say(key);
        assert_ne!(tr.as_ref(), key, "missing Korean translation for {key:?}");
        assert!(!tr.chars().any(|c| c as u32 == 0xB7), "U+00B7 found in Korean translation for {key:?}");
    }
}

#[test]
fn agy_third_party_windows_render_in_status_bar_popover_and_tick_minutes() {
    let agy_status = |short_reset: u64, tp_short_pct: u8, tp_week_pct: u8| {
        json!({"limits": [
            {"provider": "agy", "account": "g1", "label": "agy_main", "usage": {
                "updated_at": 10,
                "short_remaining_pct": 94,
                "short_resets_at": short_reset,
                "weekly_remaining_pct": 12,
                "weekly_resets_at": NOW + 3 * 86_400 + 22 * 3_600,
                "third_party_short_remaining_pct": tp_short_pct,
                "third_party_short_resets_at": NOW + 2 * 3_600 + 10 * 60,
                "third_party_weekly_remaining_pct": tp_week_pct,
                "third_party_weekly_resets_at": NOW + 86_400 + 4 * 3_600
            }}
        ]})
    };

    // 1. Status bar: Say::All, Say::NoTimes, Say::Least, and partial 3P window
    let all = of(&agy_status(NOW + 4 * 3_600 + 5 * 60, 45, 70));
    let full = "Agy 5h:94% (4h05m) Wk:12% (3d22h) 3P 5h:45% (2h10m) 3P Wk:70% (1d4h)";
    assert_eq!(text(&all, full.len()), full);
    assert_eq!(text(&all, full.len() - 1), "Agy 5h:94% Wk:12% 3P 5h:45% 3P Wk:70%");
    assert_eq!(text(&all, 10), "Agy Wk:12%");
    let tp_lowest = of(&agy_status(NOW + 4 * 3_600, 8, 70));
    assert_eq!(text(&tp_lowest, 10), "Agy 3P 5h:8%");
    assert_eq!(parts(&tp_lowest[0], NOW, Say::All)[2].1, Level::Critical);

    let tp_week_only = of(&json!({"limits": [{"provider": "agy", "usage": {
        "updated_at": 1, "short_remaining_pct": 90, "weekly_remaining_pct": 80, "third_party_weekly_remaining_pct": 55
    }}]}));
    assert_eq!(text(&tp_week_only, 100), "Agy 5h:90% Wk:80% 3P Wk:55%");

    // 2. Clicking Agy segment opens popover with separate Gemini & 3P sections and zero button overlap
    let mut a = app(1.0, false);
    a.ui.fixed_now = Some(NOW);
    a.limits_said(&agy_status(NOW + 4 * 3_600 + 5 * 60, 45, 70));
    let rects_overlap = |r1: Rect, r2: Rect| r1[0] < r2[2] && r2[0] < r1[2] && r1[1] < r2[3] && r2[1] < r1[3];

    for (w, h) in [(W, H), (260usize, 420usize)] {
        let mut buf = vec![0u32; w * h];
        assert!(a.compose(&mut buf, w, h, 0).is_some());
        if !a.ui.limits.is_open() {
            let agy_rect = a.ui.limits.seg_rects.iter().find(|(who, _)| who == "Agy").unwrap().1;
            let hit = a.ui.controls.hit_at((agy_rect[0] + agy_rect[2]) * 0.5, (agy_rect[1] + agy_rect[3]) * 0.5);
            assert_eq!(hit, Some(Action::LimitsClick("Agy".into())));
            assert!(a.limits_click(&hit));
            assert!(a.compose(&mut buf, w, h, 0).is_some());
        }
        let pop = a.ui.limits.popover_rect.expect("popover rect present");
        assert!(pop[0] >= 0.0 && pop[1] >= 0.0 && pop[2] <= w as f32 && pop[3] <= h as f32, "popover {pop:?} fits in {w}x{h}");
        let refresh_hit = a.ui.controls.hits.iter().rev().find(|hit| hit.action == Action::LimitsRefresh("Agy".into())).expect("refresh button");
        let url_hit = a.ui.controls.hits.iter().rev().find(|hit| hit.action == Action::LimitsOpenUrl("Agy".into())).expect("url button");
        for r in [refresh_hit.rect, url_hit.rect] {
            assert!(r[0] >= pop[0] && r[1] >= pop[1] && r[2] <= pop[2] && r[3] <= pop[3], "btn {r:?} inside {pop:?} at {w}x{h}");
        }
        assert!(!rects_overlap(refresh_hit.rect, url_hit.rect), "buttons overlap at {w}x{h}");
    }
    let pop_json = a.limits_json()["popover"].clone();
    assert_eq!(pop_json["open"], json!(true));
    assert_eq!(pop_json["who"], json!("Agy"));
    let row = &pop_json["rows"][0];
    assert_eq!(row["short"], json!(format!("5h: 94% reset {} (4h05m)", back_at(NOW, NOW + 4 * 3_600 + 5 * 60))));
    assert_eq!(row["third_short"], json!(format!("5h: 45% reset {} (2h10m)", back_at(NOW, NOW + 2 * 3_600 + 10 * 60))));
    assert_eq!(row["third_short_level"], json!("ok"));
    assert_eq!(row["third_week"], json!(format!("Wk: 70% reset {} (1d4h)", back_at(NOW, NOW + 86_400 + 4 * 3_600))));
    assert_eq!(row["third_week_level"], json!("ok"));

    // 3. Minute tick marks dirty when only third_party_*_resets_at has a countdown
    let mut b = app(1.0, false);
    b.ui.fixed_now = Some(NOW);
    let only_tp_timer = json!({"limits": [{"provider": "agy", "usage": {
        "updated_at": 1, "short_remaining_pct": 100, "weekly_remaining_pct": 100,
        "third_party_short_remaining_pct": 50, "third_party_short_resets_at": NOW + 3_600
    }}]});
    b.limits_said(&only_tp_timer);
    b.dirty = false;
    b.limits_said(&only_tp_timer);
    assert!(!b.dirty);
    b.ui.fixed_now = Some(NOW + 60);
    b.limits_said(&only_tp_timer);
    assert!(b.dirty, "minute tick must refresh 3P countdown");

    // 4. Korean translation exists for 3P header without U+00B7
    let _ko = lang::scoped(lang::Lang::Korean);
    let tr = lang::say("3P (Claude / GPT)");
    assert_eq!(tr.as_ref(), "서드파티 (Claude / GPT)");
    assert!(!tr.chars().any(|c| c as u32 == 0xB7));
}

#[test]
fn clicking_provider_opens_cached_popover_immediately_without_refresh_and_manual_refresh_sets_busy() {
    let mut a = app(1.0, false);
    a.ui.fixed_now = Some(NOW);
    a.socket = "/nonexistent/lico_test.sock".into();
    a.limits_said(&json!({"limits": [
        {"provider": "agy", "account": "g1", "label": "agy_main", "usage": {
            "updated_at": NOW - 300,
            "short_remaining_pct": 88,
            "weekly_remaining_pct": 72,
            "third_party_weekly_remaining_pct": 55
        }}
    ]}));

    // Clicking Agy segment opens popover immediately with cached data and zero refresh RPC
    let seq_before = a.ui.async_seq;
    assert!(a.limits_click(&Some(Action::LimitsClick("Agy".into()))));
    assert!(a.ui.limits.is_open());
    assert!(!a.ui.limits.busy_refresh, "click must not trigger Refreshing... on cached popover");
    assert_eq!(a.ui.async_seq, seq_before, "click must not spawn a host quota.refresh call");
    assert_eq!(a.ui.flash, None);
    let pop = a.limits_json()["popover"].clone();
    assert_eq!(pop["who"], json!("Agy"));
    assert_eq!(pop["updated_at"], json!(NOW - 300));
    assert_eq!(pop["rows"][0]["updated_at"], json!(NOW - 300));

    // Cache age formatting in English and Korean (zero U+00B7)
    assert_eq!(fmt_updated_age(0, NOW), None);
    assert_eq!(fmt_updated_age(NOW - 10, NOW).as_deref(), Some("Cached (just now)"));
    assert_eq!(fmt_updated_age(NOW - 300, NOW).as_deref(), Some("Cached (5m ago)"));
    assert_eq!(fmt_updated_age(NOW - 7_200, NOW).as_deref(), Some("Cached (2h ago)"));
    assert_eq!(fmt_updated_age(NOW - 172_800, NOW).as_deref(), Some("Cached (2d ago)"));
    {
        let _ko = lang::scoped(lang::Lang::Korean);
        let s1 = fmt_updated_age(NOW - 10, NOW).unwrap();
        let s2 = fmt_updated_age(NOW - 300, NOW).unwrap();
        assert_eq!(s1, "캐시 (방금)");
        assert_eq!(s2, "캐시 (5분 전)");
        assert!(!s1.chars().any(|c| c as u32 == 0xB7));
        assert!(!s2.chars().any(|c| c as u32 == 0xB7));
    }

    // Explicit Refresh button dispatches quota.refresh (sync fallback when proxy is None finishes with flash)
    assert!(a.limits_click(&Some(Action::LimitsRefresh("Agy".into()))));
    assert_eq!(a.ui.async_seq, seq_before + 1, "explicit Refresh button must dispatch host quota.refresh");
    assert_eq!(a.ui.flash.as_deref(), Some("Quota refresh failed."));
    assert!(!a.ui.limits.busy_refresh);
}

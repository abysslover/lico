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

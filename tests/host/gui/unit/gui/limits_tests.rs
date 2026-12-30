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

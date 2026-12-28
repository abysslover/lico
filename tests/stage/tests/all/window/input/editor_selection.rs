//! M03-P03: prompt editor mouse/keyboard selection, copy/cut, bounded per-session undo/redo, `Ctrl+A` for Accounts, and resize reflow with scroll-anchor preservation.

use lico_stage::accounts::account;
use lico_stage::{claude_args, new_session, wait_for, Desk, Window};
use serde_json::{json, Value};

fn rect(value: &Value) -> [f64; 4] {
    [0, 1, 2, 3].map(|i| value[i].as_f64().unwrap_or_else(|| panic!("no rect: {value}")))
}

fn clipboard_utf8(window: &Window) -> String {
    wait_for(|| window.display.selection_text("CLIPBOARD").filter(|s| !s.is_empty()))
}

fn row_y(u: &Value, sid: &str) -> f64 {
    let row = u["layout"]["rows"].as_array().unwrap().iter().find(|r| r[2] == sid).unwrap_or_else(|| panic!("no row {sid} in {}", u["layout"]["rows"]));
    (row[0].as_f64().unwrap() + row[1].as_f64().unwrap()) / 2.0
}

fn max_line_height(u: &Value) -> f64 {
    u["layout"]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|ln| ln[1].as_f64().unwrap() - ln[0].as_f64().unwrap())
        .fold(0.0_f64, f64::max)
}

#[test]
fn mouse_click_drag_shift_selection_copy_cut_undo_redo_and_ctrl_a_accounts() {
    let desk = Desk::new();
    desk.set("LICO_NO_AUTO_OPEN", "1");
    desk.host(0, &claude_args(&desk.folder));
    let mut conn = desk.conn();
    let acc = account(&mut conn, "claude", "Work");
    let (s1, _) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "default"}));
    let (s2, _) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "default"}));

    let window = desk.candidate(&["--ui", "--menu"]);
    window.focus();
    window.send(&format!("show {s1}"));
    window.expect("state", Some("subscribed"));

    window.until(|u| u["selected"] == s1 && u["editor"]["rect"].is_array());
    window.type_text("alpha beta gamma");
    window.until(|u| u["editor"]["text"] == "alpha beta gamma");

    // Shift+Ctrl+Left selects "gamma" in the prompt box with highlight rects.
    window.key("ctrl+shift+Left");
    let sel_state = window.until(|u| u["editor"]["selection"] == "gamma" && u["editor"]["sel_rects"].as_array().is_some_and(|r| r.len() == 1));
    assert_eq!(sel_state["editor"]["selection_range"], json!([11, 16]));

    // Ctrl+C copies the prompt selection onto CLIPBOARD.
    window.key("ctrl+c");
    window.until(|u| u["menu"]["open"].is_null() && u["copied"] == 1 && u["header"].as_str().is_some_and(|h| h.contains("Copied selection.")));
    assert_eq!(clipboard_utf8(&window), "gamma");

    // Ctrl+C copies prompt selection again when no conversation lines are selected.
    window.key("ctrl+c");
    let copied_state = window.until(|u| u["copied"] == 2 && u["header"].as_str().is_some_and(|h| h.contains("Copied selection.")));
    assert!(copied_state["selection"].is_null());
    assert_eq!(clipboard_utf8(&window), "gamma");

    // Ctrl+X cuts prompt selection onto CLIPBOARD and records undo.
    window.key("ctrl+x");
    window.until(|u| u["editor"]["text"] == "alpha beta " && u["editor"]["selection"].is_null() && u["header"].as_str().is_some_and(|h| h.contains("Cut selection.")));
    assert_eq!(clipboard_utf8(&window), "gamma");

    // Ctrl+Z undoes the cut; Ctrl+Y and Ctrl+Shift+Z redo it.
    window.key("ctrl+z");
    window.until(|u| u["editor"]["text"] == "alpha beta gamma" && u["editor"]["can_redo"] == true);
    window.key("ctrl+y");
    window.until(|u| u["editor"]["text"] == "alpha beta ");
    window.key("ctrl+z");
    window.until(|u| u["editor"]["text"] == "alpha beta gamma");
    window.key("ctrl+shift+z");
    window.until(|u| u["editor"]["text"] == "alpha beta ");
    window.key("ctrl+z");
    let ed = window.until(|u| u["editor"]["text"] == "alpha beta gamma")["editor"].take();

    // Mouse click places caret near start; mouse drag selects across prompt text; Esc clears only prompt selection.
    let [x0, y0, x1, y1] = rect(&ed["rect"]);
    let ymid = (y0 + y1) / 2.0;
    window.click((x0 + 20.0, ymid));
    let clicked = window.until(|u| u["editor"]["cursor"].as_u64() <= Some(2) && u["editor"]["selection"].is_null());
    assert!(clicked["editor"]["cursor"].as_u64() <= Some(2));

    window.drag((x0 + 20.0, ymid), ((x0 + 130.0).min(x1 - 10.0), ymid), 2);
    let dragged = window.until(|u| u["editor"]["selection"].as_str().is_some_and(|s| s.len() >= 3) && u["editor"]["sel_rects"].as_array().is_some_and(|r| !r.is_empty()));
    assert!(!dragged["editor"]["sel_rects"].as_array().unwrap().is_empty());

    window.key("Escape");
    let cleared = window.until(|u| u["editor"]["selection"].is_null());
    assert_eq!(cleared["selected"], s1);

    // Ctrl+A MUST open Accounts (never select-all in prompt), and closing the panel preserves draft + undo stack.
    window.key("ctrl+a");
    window.until(|u| u["panel"]["open"] == true && u["panel"]["title"] == "Accounts");
    window.key("Escape");
    let restored = window.until(|u| u["panel"].is_null() && u["editor"]["text"] == "alpha beta gamma");
    assert_eq!(restored["editor"]["can_undo"], true);

    // Session switching isolates undo/redo per session.
    window.click((100.0, row_y(&restored, &s2)));
    window.until(|u| u["selected"] == s2 && u["editor"]["text"] == "" && u["editor"]["can_undo"] == false);
    window.type_text("two");
    window.until(|u| u["editor"]["text"] == "two" && u["editor"]["can_undo"] == true);
    window.key("ctrl+z");
    window.until(|u| u["editor"]["text"] == "" && u["editor"]["can_redo"] == true);

    let now = window.ui();
    window.click((100.0, row_y(&now, &s1)));
    let back = window.until(|u| u["selected"] == s1 && u["editor"]["text"] == "alpha beta gamma");
    assert_eq!(back["editor"]["can_undo"], true);
}

#[test]
fn window_resize_reflows_wrapped_lines_and_preserves_scroll_anchor() {
    let desk = Desk::new();
    desk.set("LICO_NO_AUTO_OPEN", "1");
    desk.host(0, &claude_args(&desk.folder));
    let mut conn = desk.conn();
    conn.ok(json!({"op": "settings.set", "fold_answers": false}));
    let (s1, _) = new_session(&mut conn, "claude", json!({"mode": "default"}));

    let window = desk.candidate(&["--ui", "--menu"]);
    window.focus();
    window.send(&format!("show {s1}"));
    window.expect("state", Some("subscribed"));

    let long_block: String = (0..45).map(|i| format!("line-{i:02}: {}", "wrapsegment ".repeat(12))).collect::<Vec<_>>().join("\n");
    conn.ok(json!({"op": "input", "session": s1, "generation": 1, "request_id": "r1", "text": long_block}));
    window.until(|u| u["lines_buffered"].as_u64() >= Some(45) && u["rows"].as_array().is_some_and(|r| !r.is_empty() && r[0]["state_text"] == "idle"));

    window.type_text("draft across resize");
    window.until(|u| u["editor"]["text"] == "draft across resize");

    window.key("Page_Up");
    let before = window.until(|u| {
        let scroll = u["scroll"].as_u64().unwrap_or(0);
        let buf = u["lines_buffered"].as_u64().unwrap_or(0);
        scroll > 0 && u["layout"]["lines"].as_array().is_some_and(|l| !l.is_empty()) && u["visible"][1].as_u64() == Some(buf - scroll)
    });
    let anchor_end = before["visible"][1].as_u64().unwrap();
    let scroll_before = before["scroll"].as_u64().unwrap();
    let wide_max = max_line_height(&before);
    let frames_before_narrow = before["frame"]["frames"].as_u64().unwrap();

    window.display.resize(window.id(), 860, 640);
    let narrow = window.until(|u| {
        u["layout"]["window_size"] == json!([860, 640])
            && u["frame"]["frames"].as_u64() > Some(frames_before_narrow)
            && u["layout"]["lines"].as_array().is_some_and(|l| !l.is_empty())
            && max_line_height(u) > wide_max
    });
    assert_eq!(narrow["scroll"], scroll_before);
    assert_eq!(narrow["visible"][1], anchor_end);
    assert_eq!(narrow["editor"]["text"], "draft across resize");
    assert!(max_line_height(&narrow) > wide_max);
    let frames_before_restore = narrow["frame"]["frames"].as_u64().unwrap();

    window.display.resize(window.id(), 1200, 800);
    let restored = window.until(|u| {
        u["layout"]["window_size"] == json!([1200, 800])
            && u["frame"]["frames"].as_u64() > Some(frames_before_restore)
            && u["layout"]["lines"].as_array().is_some_and(|l| !l.is_empty())
            && (max_line_height(u) - wide_max).abs() < 1e-6
    });
    assert_eq!(restored["scroll"], scroll_before);
    assert_eq!(restored["visible"][1], anchor_end);
    assert_eq!(restored["editor"]["text"], "draft across resize");
    let [rx0, ry0, rx1, ry1] = rect(&restored["editor"]["rect"]);
    assert!(rx0 < rx1 && rx1 <= 1200.0 && 0.0 < ry0 && ry0 < ry1 && ry1 <= 800.0, "editor rect={:?}", restored["editor"]["rect"]);
}

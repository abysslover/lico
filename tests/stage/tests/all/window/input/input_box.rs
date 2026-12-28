//! P02-S03: the input box of a session in a real window at scale 1 and scale 2 — editing, growth cap,
//! multi-line paste, scrolling, sent-input recall, oversize paste refusal, and per-session draft parking.

use lico_stage::accounts::account;
use lico_stage::{claude_args, host, new_session, said_by_the_person, wait_until, Desk, Folder, Start, Window};
use serde_json::{json, Value};
use std::time::Duration;

const LINES: usize = 40;

/// What an editor on another system leaves on the clipboard: CRLF line ends, tabs, accents, Hangul.
fn clipboard_text() -> String {
    (0..LINES).map(|i| format!("line {i}\tcafé 한글\r\n")).collect()
}

fn start_client(desk: &Desk) -> Window {
    desk.set("LICO_NO_AUTO_OPEN", "1");
    let client = desk.candidate(&["--ui"]);
    client.until(|u| u["frame"]["frames"].as_u64() >= Some(1));
    client.focus();
    client.quiet(Duration::from_millis(50));
    client
}

fn box_when(client: &Window, mut check: impl FnMut(&Value) -> bool) -> Value {
    client.when(|u| check(&u["editor"]).then(|| u["editor"].clone()))
}

fn height(e: &Value) -> f64 {
    e["rect"][3].as_f64().unwrap() - e["rect"][1].as_f64().unwrap()
}

/// The box is right of the list and inside the window, and the caret bar lies inside the box.
fn inside(e: &Value, list_w: f64, screen: (f64, f64)) {
    let [x0, y0, x1, y1] = [0, 1, 2, 3].map(|i| e["rect"][i].as_f64().unwrap());
    let [cx, cy, cw, ch] = [0, 1, 2, 3].map(|i| e["caret"][i].as_f64().unwrap());
    assert!(list_w <= x0 && x0 < x1 && x1 <= screen.0 && 0.0 <= y0 && y0 < y1 && y1 <= screen.1, "rect={:?} list_w={list_w} screen={screen:?}", e["rect"]);
    assert!(x0 <= cx && cx + cw <= x1 + 1.0 && y0 <= cy && cy + ch <= y1 + 1.0, "rect={:?} caret={:?}", e["rect"], e["caret"]);
}

fn run_box(scale: u32, keys: bool) {
    let folder = Folder::new();
    let host = host(&folder, Start::default().args(claude_args(&folder)));
    let mut conn = host.conn();
    let acct = account(&mut conn, "claude", "Work");
    let (s1, _) = new_session(&mut conn, "claude", json!({"account": acct, "mode": "default"}));
    let (s2, _) = new_session(&mut conn, "claude", json!({"account": acct, "mode": "default"}));

    let desk = Desk::beside(&host);
    if scale != 1 {
        desk.set("WINIT_X11_SCALE_FACTOR", scale.to_string());
    }
    let client = start_client(&desk);
    client.send(&format!("show {s1}"));
    client.expect("state", Some("subscribed"));

    let (_, _, sw, sh) = client.display.place(client.id());
    let screen = (f64::from(sw), f64::from(sh)); // twice the pixel size at scale 2
    // The rows are compared with later ones, so both sessions must stand in the list first.
    let listed = |u: &Value| [&s1, &s2].iter().all(|id| u["layout"]["rows"].as_array().is_some_and(|rows| rows.iter().any(|r| r[2] == id.as_str())));
    let state = client.until(|u| u["editor"]["rect"].is_array() && u["selected"] == s1.as_str() && listed(u));
    let list_w = state["layout"]["list_w"].as_f64().unwrap();
    let rows_before = state["layout"]["rows"].clone();
    let one = height(&state["editor"]);
    assert!(state["editor"]["text"] == "" && one > 0.0, "{}", state["editor"]);

    let settled = |text: &str, n_rows: u64, cursor: Option<u64>| -> Value {
        let want_h = (n_rows.min(8) as f64) * one;
        box_when(&client, |e| {
            e["text"] == text
                && e["rows"] == n_rows
                && e["rect"].is_array()
                && (height(e) - want_h).abs() <= 2.0
                && cursor.is_none_or(|c| e["cursor"] == c)
        })
    };

    if keys {
        client.type_text("alpha beta");
        settled("alpha beta", 1, Some(10));
        client.key("shift+Return");
        client.type_text("gamma delta");
        let e = settled("alpha beta\ngamma delta", 2, Some(22));
        inside(&e, list_w, screen);
        client.key("ctrl+Left");
        settled("alpha beta\ngamma delta", 2, Some(17)); // start of the last word
        client.key("ctrl+BackSpace");
        settled("alpha beta\ndelta", 2, Some(11)); // word before cursor and space after it
        client.key("Up");
        settled("alpha beta\ndelta", 2, Some(0));
        client.key("Delete");
        settled("lpha beta\ndelta", 2, Some(0));
        client.key("End");
        settled("lpha beta\ndelta", 2, Some(9));
        client.key("ctrl+k");
        settled("lpha betadelta", 1, Some(9)); // at EOL takes the line break; box shrinks to 1 row
        client.key("ctrl+u");
        settled("", 1, Some(0));
    }

    desk.put_on_clipboard(&clipboard_text());
    client.key("ctrl+v");
    let text: String = (0..LINES).map(|i| format!("line {i}\tcafé 한글\n")).collect();
    let end = text.len() as u64; // cursor is a byte offset
    let e = settled(&text, (LINES + 1) as u64, Some(end));
    assert_eq!(e["first"], (LINES + 1 - 8) as u64);
    inside(&e, list_w, screen);
    let after = client.ui()["layout"].take();
    assert_eq!((&after["rows"], after["list_w"].as_f64()), (&rows_before, Some(list_w)), "the session list moved");

    if keys {
        for _ in 0..10 {
            client.key("Up");
        }
        let e = box_when(&client, |e| {
            let cur = e["cursor"].as_u64().unwrap_or(0) as usize;
            let bytes = e["text"].as_str().unwrap_or("").as_bytes();
            let nl = bytes.get(..cur).map_or(0, |b| b.iter().filter(|&&c| c == b'\n').count());
            nl == LINES - 10 && e["first"] == (LINES - 10) as u64
        });
        inside(&e, list_w, screen);
        assert!(height(&e) <= 8.0 * one + 2.0 && e["recall"].is_null(), "Up inside box moves, does not recall: {e}");
        for _ in 0..10 {
            client.key("Down");
        }
        box_when(&client, |e| e["cursor"] == end && e["first"] == (LINES + 1 - 8) as u64);
    }

    client.key("Return");
    wait_until(|| !said_by_the_person(&folder).is_empty());
    assert_eq!(said_by_the_person(&folder), vec![text.clone()], "the same bytes, whole");
    let e = box_when(&client, |e| e["text"] == "" && e["sent"] == 1 && e["rows"] == 1 && (height(e) - one).abs() <= 2.0);
    assert_eq!(height(&e), one);

    wait_until(|| client.lines().iter().any(|l| l.as_str().is_some_and(|s| s.starts_with(">> line 0"))));

    if keys {
        client.key("Up");
        let e = box_when(&client, |e| e["text"] == text.as_str()); // Up on empty box recalls last sent input
        assert!(e["recall"].is_number() && e["sent"] == 1, "{e}");
        client.key("Down");
        box_when(&client, |e| e["text"] == "" && e["recall"].is_null()); // Down restores empty box

        desk.put_on_clipboard(&"z".repeat(70 * 1024));
        client.key("ctrl+v");
        let e = box_when(&client, |e| e["note"].as_str().is_some_and(|n| n.contains("Paste refused")));
        assert!(e["text"] == "" && said_by_the_person(&folder).len() == 1, "refused with reason, nothing added or sent: {e}");

        client.type_text("draft one");
        box_when(&client, |e| e["text"] == "draft one");
        let row2 = client.when(|u| u["layout"]["rows"].as_array()?.iter().find(|r| r[2] == s2.as_str()).cloned());
        client.click((100.0, (row2[0].as_f64().unwrap() + row2[1].as_f64().unwrap()) / 2.0));
        let e = client.until(|u| u["selected"] == s2.as_str() && u["editor"]["text"] == "")["editor"].take();
        assert!(e["parked"] == 1 && e["sent"] == 0, "each session keeps its own draft and history: {e}");
        let row1 = client.when(|u| u["layout"]["rows"].as_array()?.iter().find(|r| r[2] == s1.as_str()).cloned());
        client.click((100.0, (row1[0].as_f64().unwrap() + row1[1].as_f64().unwrap()) / 2.0));
        client.until(|u| u["selected"] == s1.as_str() && u["editor"]["text"] == "draft one");
    }
}

#[test]
fn the_input_box_edits_grows_scrolls_recalls_and_sends_a_long_multi_line_text_whole() {
    run_box(1, true);
}

#[test]
fn the_input_box_geometry_and_a_long_paste_at_double_scale() {
    run_box(2, false);
}

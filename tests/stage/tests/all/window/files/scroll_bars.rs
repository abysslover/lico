//! M33-P50: the scroll bars of a folder and of a Markdown file are taken with the pointer and dragged, as the one of the conversation is.

use lico_stage::accounts::account;
use lico_stage::menus::VIEW;
use lico_stage::{centre, claude_args, new_session, wait_until, Desk, Window};
use serde_json::{json, Value};
use std::path::PathBuf;

fn files(w: &Window) -> Value {
    w.ui()["panel"]["files"].clone()
}

fn rect(value: &Value) -> [f64; 4] {
    [0, 1, 2, 3].map(|i| value[i].as_f64().unwrap_or_else(|| panic!("no rect: {value}")))
}

fn shot(w: &Window, name: &str) {
    if let Some(dir) = std::env::var_os("LICO_M25_SCREENS").filter(|v| !v.is_empty()).map(PathBuf::from) {
        std::fs::create_dir_all(&dir).unwrap();
        w.shot().png(&dir.join(name));
    }
}

/// Takes the thumb at its middle and drags it to the lower end, halfway back, and past the upper end; `top` is the first line on the screen.
fn dragged(w: &Window, what: &str, top: &dyn Fn(&Value) -> u64) {
    wait_until(|| files(w)["bar"]["track"].is_array());
    let bar = files(w)["bar"].clone();
    let (track, hidden) = (rect(&bar["track"]), bar["below"].as_f64().unwrap() as u64);
    assert!(top(&files(w)) == 0 && hidden > 40, "{what}: {bar}");
    let middle = |w: &Window| centre(&files(w)["bar"]["thumb"]);
    let x = middle(w).0;
    w.drag(middle(w), (x, track[3] + 60.0), 8);
    wait_until(|| top(&files(w)) == hidden);
    shot(w, &format!("bar_{what}_end.png"));
    w.drag(middle(w), (x, (track[1] + track[3]) / 2.0), 8);
    wait_until(|| top(&files(w)).abs_diff(hidden / 2) <= hidden / 20 + 1);
    let there = top(&files(w));
    w.clicks(((track[0] + 200.0) / 2.0 + 100.0, (track[1] + track[3]) / 2.0), 5, 1);
    wait_until(|| [3, 6].contains(&top(&files(w)).saturating_sub(there))); // (three lines a notch; the pointer of a virtual display can say one notch twice)
    w.drag(middle(w), (x - 90.0, track[1] - 80.0), 8);
    wait_until(|| top(&files(w)) == 0);
    assert_eq!(files(w)["bar"]["held"], false, "{what}");
}

#[test]
fn the_bar_of_a_folder_and_of_a_page_is_dragged_from_end_to_end() {
    let desk = Desk::new();
    let work = desk.folder.folder("long");
    let page: String = (0..150).map(|n| format!("## Part {n}\n\nThe words of part {n}, and [a link](a_{n:03}.txt).\n\n")).collect();
    std::fs::write(work.join("00_Guide.md"), page).unwrap();
    for n in 0..150 {
        std::fs::write(work.join(format!("a_{n:03}.txt")), "x\n").unwrap();
    }
    desk.host(0, &claude_args(&desk.folder));
    let mut conn = desk.conn();
    let acc = account(&mut conn, "claude", "Work");
    let (sid, _) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "cwd": &work, "name": "main"}));
    let w = desk.open();
    w.until(|u| u["tabs"]["items"].as_array().is_some_and(|items| items.iter().any(|t| t["session"] == sid)));
    w.click(w.tab_body(&sid));
    w.until(|u| u["selected"] == sid);
    w.menu_click(VIEW, "Working directory files");
    w.until(|u| u["panel"]["files"]["entry_count"] == 151);

    dragged(&w, "folder", &|f| f["visible_range"][0].as_u64().unwrap());

    let f = files(&w);
    // (the page is the first of the folder: no way down through 150 names)
    let at = f["entries"].as_array().unwrap().iter().position(|e| e["name"] == "00_Guide.md").unwrap();
    for _ in 0..at + 2 {
        if files(&w)["cursor"].as_u64() == Some(at as u64) {
            break;
        }
        w.key(if files(&w)["cursor"].as_u64() < Some(at as u64) { "Down" } else { "Up" });
    }
    w.key("Return");
    w.until(|u| u["panel"]["files"]["mode"] == "preview");
    dragged(&w, "page", &|f| f["preview"]["top"].as_u64().unwrap());
    assert_eq!(files(&w)["mode"], "preview", "no link was pressed on the way");
}

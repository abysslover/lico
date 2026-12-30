//! M24-P11e / M31-P09 / M31-P13: file, folder, web-address, and titled `file://` links in conversations. Existing files/folders underline on hover and open via menu or click (at `:LINE`, binary
//! in viewer, `.html` in external browser unless `:LINE` is set); missing files do not link (or flash an error for titled links); `[title] (url)` opens in external browser or reuses a local Lico
//! browser tab; clicks away from links keep normal block selection.

use lico_stage::accounts::account;
use lico_stage::{centre, claude_args, lines, new_session, wait_until, Desk, Window};
use serde_json::{json, Value};
use std::path::Path;

fn rect(value: &Value) -> [f64; 4] {
    [0, 1, 2, 3].map(|i| value[i].as_f64().unwrap_or_else(|| panic!("no rect: {value}")))
}

fn middle(entry: &Value) -> (f64, f64) {
    let r = rect(&entry["rect"]);
    (r[0] + 4.0, (r[1] + r[3]) / 2.0)
}

fn write_opener(opener: &Path, opened: &Path) {
    lico_testkit::stand_in(opener, &format!("#!/bin/sh\nprintf '%s' \"$1\" > {}\n", opened.display()));
}

fn viewer(window: &Window, mode: &str) -> Value {
    window.when(|u| {
        let p = &u["panel"];
        (p["open"] == true && p["files"]["mode"] == mode).then(|| p["files"].clone())
    })
}

fn choose_menu(window: &Window, entry: &Value, expected: &[&str], label: &str, button: u8) {
    window.clicks(middle(entry), button, 1);
    let menu = window.when(|u| {
        let m = &u["chatmenu"];
        (m["open"] == true && m["items"][0]["rect"].is_array()).then(|| m.clone())
    });
    let labels: Vec<&str> = menu["items"].as_array().unwrap().iter().map(|i| i["label"].as_str().unwrap()).collect();
    assert_eq!(labels, expected);
    assert_ne!(window.ui()["panel"]["open"], true, "nothing opens before a line is chosen");
    let item = menu["items"].as_array().unwrap().iter().find(|i| i["label"] == label).unwrap();
    window.click(centre(&item["rect"]));
}

fn choose_file_menu(window: &Window, entry: &Value, label: &str, button: u8) {
    choose_menu(window, entry, &["Open file", "Open externally", "Open folder", "Copy path"], label, button);
}

fn choose_folder_menu(window: &Window, entry: &Value, label: &str, button: u8) {
    choose_menu(window, entry, &["Open in Lico", "Open in file manager", "Open terminal here", "Copy path"], label, button);
}

#[test]
fn a_name_that_is_there_is_underlined_under_the_pointer_and_a_click_opens_it() {
    let desk = Desk::new();
    let root = desk.folder.path().to_path_buf();
    let (notes, sub, gone, blob) = (root.join("notes.txt"), root.join("sub"), root.join("gone.txt"), root.join("blob.bin"));
    let (page, opened, opener) = (root.join("page.html"), root.join("opened.txt"), root.join("opener.sh"));
    std::fs::write(&page, "<!doctype html><h1>Hello</h1>\n").unwrap();
    write_opener(&opener, &opened);
    std::fs::write(&notes, (1..=60).map(|n| format!("row {n}\n")).collect::<String>()).unwrap();
    std::fs::create_dir(&sub).unwrap();
    std::fs::write(sub.join("inner.txt"), "inner\n").unwrap();
    std::fs::write(&blob, [0u8, 1, 2, 3, 255, 254].repeat(20)).unwrap();

    let log_dir = root.join("logs");
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), log_dir.clone().into()]);
    desk.set("LICO_OPEN_CMD", opener.as_path());
    desk.host(0, &args);

    let mut conn = desk.conn();
    let acc = account(&mut conn, "claude", "Work");
    let (sid, generation) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "name": "links"}));
    let prompts = [
        format!("see {}:12 and {} and {} please", notes.display(), sub.display(), gone.display()),
        format!("and {} and {} and {}:1 please", blob.display(), page.display(), page.display()),
    ];
    for (n, text) in prompts.iter().enumerate() {
        conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": format!("q{}", n + 1), "text": text}));
        wait_until(|| conn.session(&sid)["activity"] == "idle" && lico_stage::lines(&log_dir, &sid).iter().filter(|r| *r == "[turn completed]").count() >= n + 1);
    }

    let window = desk.open();
    window.send("load");
    let u0 = window.until(|u| u["tabs"]["items"].as_array().is_some_and(|t| t.len() == 1));
    let tab_sid = u0["tabs"]["items"][0]["session"].as_str().unwrap().to_string();
    window.click(window.tab_body(&tab_sid));
    let u = window.until(|x| x["selected"] == sid && x["links"]["names"].as_array().is_some_and(|n| n.len() >= 12));
    assert!(u["links"]["armed"] == true && u["links"]["hover"].is_null(), "{}", u["links"]);

    let last = |path: &Path, line: Option<u64>| -> Value {
        let target = path.to_str().unwrap();
        let found: Vec<Value> = window.ui()["links"]["names"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["name"] == target && line.is_none_or(|l| n["line"].as_u64() == Some(l)))
            .cloned()
            .collect();
        assert_eq!(found.len(), 2, "message and reply both name {target}: {found:?}");
        found.into_iter().last().unwrap()
    };

    assert!(last(&notes, None)["line"] == 12 && last(&gone, None)["line"].is_null());

    // Missing file is not underlined.
    window.point(middle(&last(&gone, None)));
    assert!(window.ui()["links"]["hover"].is_null(), "missing file must not be underlined");

    // Existing file underlines across its glyph span, one row under the text.
    let notes_entry = last(&notes, None);
    window.point(middle(&notes_entry));
    let hover = window.when(|x| x["links"]["hover"].is_object().then(|| x["links"]["hover"].clone()));
    assert!(hover["name"] == notes.to_str().unwrap() && hover["kind"] == "file" && hover["line"] == 12, "{hover}");
    let nr = rect(&notes_entry["rect"]);
    let under = rect(&hover["underline"][0]);
    assert!((under[0] - nr[0]).abs() <= 1.0 && (under[2] - nr[2]).abs() <= 1.0 && nr[1] < under[1] && under[1] < nr[3], "under={under:?} nr={nr:?}");

    // Folder is a link too.
    window.point(middle(&last(&sub, None)));
    let hover = window.when(|x| x["links"]["hover"].is_object().then(|| x["links"]["hover"].clone()));
    assert!(hover["name"] == sub.to_str().unwrap() && hover["kind"] == "folder", "{hover}");

    // Open file from menu -> opens preview at line 12 (0-based top=11); hover clears.
    choose_file_menu(&window, &last(&notes, None), "Open file", 1);
    let files = viewer(&window, "preview");
    assert!(files["preview"]["path"] == notes.canonicalize().unwrap().to_str().unwrap() && files["preview"]["lines_total"] == 60 && files["preview"]["top"] == 11, "{files}");
    assert!(window.ui()["links"]["hover"].is_null());

    // Escape back -> left-click folder opens 4-item folder menu; "Open in Lico" opens dir listing.
    window.key("Escape");
    window.until(|x| x["panel"]["open"] != true && x["links"]["names"].as_array().is_some_and(|n| n.len() >= 12));
    choose_folder_menu(&window, &last(&sub, None), "Open in Lico", 1);
    let files = viewer(&window, "dir");
    let entries: Vec<&str> = files["entries"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
    assert!(files["cwd"] == sub.canonicalize().unwrap().to_str().unwrap() && entries == ["inner.txt"], "{files}");
    window.key("Escape");
    window.until(|x| x["panel"]["open"] != true && x["links"]["names"].as_array().is_some_and(|n| n.len() >= 12));

    // Right-click folder -> "Open in file manager" launches external opener (`LICO_OPEN_CMD`) on `sub`.
    choose_folder_menu(&window, &last(&sub, None), "Open in file manager", 3);
    wait_until(|| opened.exists() && std::fs::read_to_string(&opened).ok().as_deref() == sub.to_str());
    let _ = std::fs::remove_file(&opened);

    // Right-click folder -> "Copy path" copies `sub` path and flashes confirmation.
    choose_folder_menu(&window, &last(&sub, None), "Copy path", 3);
    wait_until(|| window.display.selection_text("CLIPBOARD").as_deref() == sub.to_str());

    // Left-click folder -> "Open terminal here" opens a terminal tab in `sub`, then close it and return to the chat tab.
    choose_folder_menu(&window, &last(&sub, None), "Open terminal here", 1);
    let term_cwd = sub.canonicalize().unwrap().to_string_lossy().into_owned();
    let term_tab = lico_stage::wait_for(|| {
        conn.ok(json!({"op": "terminal.list"}))["terminals"]
            .as_array()?
            .iter()
            .find(|t| t["cwd"] == term_cwd)
            .and_then(|t| t["tab"].as_str())
            .map(str::to_string)
    });
    conn.ok(json!({"op": "terminal.close", "tab": term_tab}));
    conn.ok(json!({"op": "session.focus", "session": sid}));
    window.until(|x| x["selected"] == sid && x["links"]["names"].as_array().is_some_and(|n| n.len() >= 12));

    // Explicit "Open externally" on a plain text file invokes external opener (`LICO_OPEN_CMD`) instead of internal viewer.
    choose_file_menu(&window, &last(&notes, None), "Open externally", 1);
    wait_until(|| opened.exists() && std::fs::read_to_string(&opened).ok().as_deref() == notes.to_str());
    assert_ne!(window.ui()["panel"]["open"], true);
    let _ = std::fs::remove_file(&opened);

    // Right-click blob -> Open folder -> directory listing with cursor on blob.bin.
    choose_file_menu(&window, &last(&blob, None), "Open folder", 3);
    let files = viewer(&window, "dir");
    let cursor = files["cursor"].as_u64().unwrap() as usize;
    assert!(files["cwd"] == root.canonicalize().unwrap().to_str().unwrap() && files["entries"][cursor]["name"] == "blob.bin", "{files}");
    window.key("Escape");
    window.until(|x| x["panel"]["open"] != true && x["links"]["names"].as_array().is_some_and(|n| n.len() >= 12));

    // Binary file opens in viewer as binary (never handed to system opener).
    choose_file_menu(&window, &last(&blob, None), "Open file", 1);
    let files = viewer(&window, "preview");
    assert!(files["preview"]["path"] == blob.canonicalize().unwrap().to_str().unwrap() && files["preview"]["binary"] == true, "{files}");
    window.key("Escape");
    window.until(|x| x["panel"]["open"] != true && x["links"]["names"].as_array().is_some_and(|n| n.len() >= 12));

    // HTML file without line number opens in external browser; with `:1` opens in text viewer.
    let page_no_line = window.ui()["links"]["names"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["name"] == page.to_str().unwrap() && n["line"].is_null())
        .min_by(|a, b| rect(&a["rect"])[1].total_cmp(&rect(&b["rect"])[1]))
        .unwrap()
        .clone();
    choose_file_menu(&window, &page_no_line, "Open file", 1);
    wait_until(|| opened.exists() && std::fs::read_to_string(&opened).ok().as_deref() == page.to_str());
    assert_ne!(window.ui()["panel"]["open"], true);
    choose_file_menu(&window, &last(&page, Some(1)), "Open file", 1);
    assert_eq!(viewer(&window, "preview")["preview"]["path"], page.canonicalize().unwrap().to_str().unwrap());
    window.key("Escape");
    window.until(|x| x["panel"]["open"] != true && x["links"]["names"].as_array().is_some_and(|n| n.len() >= 12));

    // Click away from link on same line -> selects block, opens no viewer.
    let nr = rect(&last(&notes, None)["rect"]);
    let beside = (nr[2] + 12.0, (nr[1] + nr[3]) / 2.0);
    window.point(beside);
    assert!(window.ui()["links"]["hover"].is_null());
    window.click(beside);
    let after = window.until(|x| x["selection"].is_string());
    assert_ne!(after["panel"]["open"], true);
}

#[test]
fn a_web_address_with_a_title_opens_in_a_browser_tab_of_the_window() {
    let page = "http://localhost:8888/report";
    let desk = Desk::new();
    let root = desk.folder.path().to_path_buf();
    let (opened, opener, log_dir) = (root.join("opened.txt"), root.join("opener.sh"), root.join("logs"));
    write_opener(&opener, &opened);
    desk.fake_engine();
    desk.set("LICO_OPEN_CMD", opener.as_path());
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), log_dir.clone().into()]);
    desk.host(0, &args);

    let mut conn = desk.conn();
    let acc = account(&mut conn, "claude", "Work");
    let (sid, generation) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "name": "links"}));
    conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": "q1", "text": format!("[My report] ({page}) is ready")}));
    wait_until(|| conn.session(&sid)["activity"] == "idle" && lines(&log_dir, &sid).iter().any(|r| r == "[turn completed]"));

    let window = desk.open();
    window.send("load");

    let address = || -> (f64, f64) {
        if window.ui()["selected"] != sid {
            window.click(window.tab_body(&sid));
        }
        let u = window.until(|x| x["selected"] == sid && x["links"]["names"].as_array().is_some_and(|n| n.iter().any(|e| e["name"] == page)));
        let entry = u["links"]["names"].as_array().unwrap().iter().filter(|e| e["name"] == page).last().unwrap();
        let r = rect(&entry["rect"]);
        (r[0] - 40.0, (r[1] + r[3]) / 2.0)
    };

    window.point(address());
    let hover = window.when(|x| x["links"]["hover"].is_object().then(|| x["links"]["hover"].clone()));
    assert!(hover["name"] == page && hover["kind"] == "web", "{hover}");

    // Right-click menu offers both browsers + Copy address; external browser leaves Lico tabs empty.
    window.clicks(address(), 3, 1);
    let menu = window.when(|u| (u["chatmenu"]["open"] == true && u["chatmenu"]["items"][0]["rect"].is_array()).then(|| u["chatmenu"].clone()));
    let labels: Vec<&str> = menu["items"].as_array().unwrap().iter().map(|i| i["label"].as_str().unwrap()).collect();
    assert_eq!(labels, ["Open in Lico", "Open in your own browser", "Copy address"]);
    window.click(centre(&menu["items"][1]["rect"]));
    wait_until(|| opened.exists() && std::fs::read_to_string(&opened).ok().as_deref() == Some(page));
    assert_eq!(conn.ok(json!({"op": "browser.list"}))["tabs"], json!([]));

    // Left-click -> Open in Lico creates one local tab and reuses it the second time.
    for _ in 0..2 {
        window.click(address());
        let menu = window.when(|u| (u["chatmenu"]["open"] == true && u["chatmenu"]["items"][0]["rect"].is_array()).then(|| u["chatmenu"].clone()));
        window.click(centre(&menu["items"][0]["rect"]));
        window.until(|u| u["browser"]["shown"] == true && u["browser"]["active"].is_string());
        let tabs: Vec<(bool, String)> = conn
            .ok(json!({"op": "browser.list"}))["tabs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| (t["local"].as_bool().unwrap(), t["url"].as_str().unwrap().to_string()))
            .collect();
        assert_eq!(tabs, [(true, page.to_string())]);
    }
}

#[test]
fn a_file_that_an_answer_names_by_a_title_is_shown_as_the_title_and_opens_with_a_click() {
    let desk = Desk::new();
    let root = desk.folder.path().to_path_buf();
    let (page, notes, opened, opener, log_dir) = (root.join("index.html"), root.join("notes.md"), root.join("opened.txt"), root.join("opener.sh"), root.join("logs"));
    std::fs::write(&page, "<!doctype html><h1>Hello</h1>\n").unwrap();
    std::fs::write(&notes, "one\ntwo\n").unwrap();
    write_opener(&opener, &opened);
    desk.set("LICO_OPEN_CMD", opener.as_path());
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), log_dir.clone().into()]);
    desk.host(0, &args);

    let mut conn = desk.conn();
    let acc = account(&mut conn, "claude", "Work");
    let (sid, generation) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "name": "titles"}));
    let lines = [
        format!("- **page**: [index.html](file://{})", page.display()),
        format!("- **notes**: [the notes](file://{})", notes.display()),
        format!("- [lost](file://{}/lost.png)", root.display()),
    ];
    for (n, text) in lines.iter().enumerate() {
        conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": format!("q{}", n + 1), "text": text}));
        wait_until(|| conn.session(&sid)["activity"] == "idle" && lico_stage::lines(&log_dir, &sid).iter().filter(|r| *r == "[turn completed]").count() >= n + 1);
    }

    let window = desk.open();
    window.send("load");
    window.until(|u| u["tabs"]["items"].as_array().is_some_and(|t| t.len() == 1));
    window.click(window.tab_body(&sid));
    let titles = || -> std::collections::BTreeMap<String, Value> {
        window.ui()["links"]["names"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|n| Some((n["title"].as_str()?.to_string(), n.clone())))
            .collect()
    };
    let found = lico_stage::wait_for(|| {
        let t = titles();
        (t.len() == 3).then_some(t)
    });
    assert_eq!(found["index.html"]["name"], page.to_str().unwrap());
    assert_eq!(found["the notes"]["name"], notes.to_str().unwrap());
    assert_eq!(found["lost"]["name"], format!("{}/lost.png", root.display()));

    let open_titled = |title: &str| {
        let entry = titles()[title].clone();
        window.click(middle(&entry));
        let first_rect = window.when(|u| (u["chatmenu"]["open"] == true && u["chatmenu"]["items"][0]["rect"].is_array()).then(|| u["chatmenu"]["items"][0]["rect"].clone()));
        window.click(centre(&first_rect));
    };

    open_titled("index.html");
    wait_until(|| opened.exists() && std::fs::read_to_string(&opened).ok().as_deref() == page.to_str());
    window.click(middle(&titles()["lost"]));
    let lost_msg = format!("There is no file at {}/lost.png", root.display());
    window.until(|u| u["header"].as_str().is_some_and(|h| h.contains(&lost_msg)));
    open_titled("the notes");
    assert_eq!(viewer(&window, "preview")["preview"]["path"], notes.canonicalize().unwrap().to_str().unwrap());
}

//! M31-P07g / M33-P02: hovering a picture path in a conversation or a multi-row picture path in a decision card pops up the scaled image beside the name (hiding when leaving or when the menu
//! opens, reporting `"cannot show"` for unsupported formats); clicking opens the file menu (`Open file`, `Open folder`, `Copy path`), and Escape after opening a card's folder returns to the card.

use lico_stage::accounts::account;
use lico_stage::flows::project;
use lico_stage::http::ToolDoor;
use lico_stage::{centre, claude_args, lines, new_session, wait_until, Desk};
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

fn make_png(w: u32, h: u32) -> Vec<u8> {
    let mut enc = lico_png::PngEncoder::new(Vec::new(), w, h).unwrap();
    let row = vec![0x40u8; (w * 3) as usize];
    for _ in 0..h {
        enc.push_row(&row).unwrap();
    }
    enc.finish().unwrap()
}

fn rect(value: &Value) -> [f64; 4] {
    [0, 1, 2, 3].map(|i| value[i].as_f64().unwrap_or_else(|| panic!("no rect: {value}")))
}

#[test]
fn a_picture_is_shown_while_the_pointer_is_on_its_name_and_a_click_opens_the_menu_of_its_path() {
    let desk = Desk::new();
    let root = desk.folder.path().to_path_buf();
    let (picture, odd, opened, opener) = (root.join("shot.png"), root.join("odd.webp"), root.join("opened.txt"), root.join("opener.sh"));
    std::fs::write(&picture, make_png(1600, 800)).unwrap();
    std::fs::write(&odd, b"RIFF\0\0\0\0WEBPVP8X").unwrap();
    lico_testkit::stand_in(&opener, &format!("#!/bin/sh\nprintf '%s' \"$1\" > {}\n", opened.display()));

    let log_dir = root.join("logs");
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), log_dir.clone().into()]);
    desk.set("LICO_OPEN_CMD", opener.as_path());
    desk.host(0, &args);

    let mut conn = desk.conn();
    let acc = account(&mut conn, "claude", "Work");
    let (sid, generation) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "name": "pictures"}));
    conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": "q1", "text": format!("see {} and {} please", picture.display(), odd.display())}));
    wait_until(|| conn.session(&sid)["activity"] == "idle" && lines(&log_dir, &sid).iter().any(|r| r == "[turn completed]"));

    let window = desk.open();
    window.send("load");
    window.click(window.tab_body(&sid));
    window.until(|u| u["links"]["names"].as_array().is_some_and(|n| n.len() >= 4));

    let middle = |path: &Path| -> (f64, f64) {
        let target = path.to_str().unwrap();
        let entry = window.ui()["links"]["names"].as_array().unwrap().iter().filter(|n| n["name"] == target).last().unwrap().clone();
        let r = rect(&entry["rect"]);
        (r[0] + 4.0, (r[1] + r[3]) / 2.0)
    };

    // Hover shot.png -> popup shows 2:1 scaled picture and leaves the name unobstructed.
    let at = middle(&picture);
    window.point(at);
    let peek = window.when(|u| u["links"]["peek"]["rect"].is_array().then(|| u["links"]["peek"].clone()));
    assert!(peek["path"] == picture.to_str().unwrap() && peek["whole"] == json!([1600, 800]) && peek["why"].is_null(), "{peek}");
    let (wide, high) = (peek["shown"][0].as_f64().unwrap(), peek["shown"][1].as_f64().unwrap());
    let [x0, y0, x1, y1] = rect(&peek["rect"]);
    assert!(100.0 < wide && wide <= 1600.0 && (wide - 2.0 * high).abs() <= 2.0, "{peek}");
    assert!(!(y0 <= at.1 && at.1 <= y1) && x1 - x0 >= wide, "popup leaves the name free: {peek}");

    // Moving off the name dismisses the popup.
    window.point((at.0, (y0 + y1) / 2.0));
    window.until(|u| u["links"]["peek"]["path"] != picture.to_str().unwrap());

    // Unsupported image format explains why it cannot be shown.
    window.point(middle(&odd));
    window.until(|u| u["links"]["peek"]["why"].as_str().is_some_and(|w| w.contains("cannot show")));

    // Click opens menu without popup covering it; Copy path, Open file, Open folder all work.
    let menu_line = |label: &str| {
        window.click(middle(&picture));
        let menu = window.when(|u| (u["chatmenu"]["open"] == true && u["chatmenu"]["rect"][2].as_f64() > Some(0.0)).then(|| u["chatmenu"].clone()));
        let labels: Vec<&str> = menu["items"].as_array().unwrap().iter().map(|i| i["label"].as_str().unwrap()).collect();
        assert_eq!(labels, ["Open file", "Open folder", "Copy path"]);
        assert!(window.ui()["links"]["peek"]["rect"].is_null(), "picture does not lie over its menu");
        let item = menu["items"].as_array().unwrap().iter().find(|i| i["label"] == label).unwrap();
        window.click(centre(&item["rect"]));
        window.until(|u| u["chatmenu"]["open"] != true);
    };

    menu_line("Copy path");
    wait_until(|| window.display.selection_text("CLIPBOARD").as_deref() == picture.to_str());
    menu_line("Open file");
    wait_until(|| opened.exists() && std::fs::read_to_string(&opened).ok().as_deref() == picture.to_str());
    menu_line("Open folder");
    let files = window.when(|u| {
        let p = &u["panel"];
        (p["open"] == true && p["files"]["entries"].as_array().is_some_and(|e| !e.is_empty())).then(|| p["files"].clone())
    });
    assert_eq!(files["cwd"], root.canonicalize().unwrap().to_str().unwrap());
    let cursor = files["cursor"].as_u64().unwrap() as usize;
    assert_eq!(files["entries"][cursor]["name"], "shot.png");
}

#[test]
fn a_picture_named_in_a_decision_card_is_shown_while_the_pointer_is_on_any_row_of_its_path() {
    let desk = Desk::new();
    let root = desk.folder.path().to_path_buf();
    let stills = root.join("a_folder_with_a_long_name_".repeat(3)).join("and_another_one_below_it_".repeat(2));
    std::fs::create_dir_all(&stills).unwrap();
    let (first, second) = (stills.join("fast_bringB_622.png"), stills.join("s22_f0.png"));
    for picture in [&first, &second] {
        std::fs::write(picture, make_png(1344, 768)).unwrap();
        std::fs::set_permissions(picture, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), root.join("logs").into()]);
    desk.host(0, &args);
    let window = desk.open();

    let mut conn = desk.conn();
    let work = project(desk.folder.path(), "repo");
    let acc = account(&mut conn, "claude", "Work");
    let (sid, _) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "name": "director", "cwd": work}));
    let mcp_file = desk.state().join("tools").join(format!("{sid}.mcp.json"));
    wait_until(|| mcp_file.exists());
    let options = json!([{"id": "A", "text": "ship it", "pro": "fast", "con": "unreviewed"}, {"id": "B", "text": "wait", "pro": "safe", "con": "slow"}]).to_string();
    let body = format!("Two stills:\n{}\n{}", first.display(), second.display());
    let res = ToolDoor::of(&desk.state(), &sid).tool(
        "decision",
        json!({"action": "ask", "title": "Which still?", "body": body, "options": options, "recommend": "A. it is small", "request_id": "q1"}),
    );
    assert_ne!(res["isError"], true, "{res}");
    window.until(|u| u["panel"]["dashboard"]["solo"] == true);

    let mut last_rect = [0.0; 4];
    for picture in [&first, &second] {
        let target = picture.to_str().unwrap();
        let name = window.when(|u| u["links"]["names"].as_array()?.iter().find(|n| n["name"] == target).cloned());
        assert!(name["rows"].as_u64() > Some(1) && name["chooses"] == false, "{name}");
        last_rect = rect(&name["rect"]);
        window.point((last_rect[0] + 4.0, (last_rect[1] + last_rect[3]) / 2.0));
        let peek = window.when(|u| (u["links"]["peek"]["path"] == target && u["links"]["peek"]["rect"].is_array()).then(|| u["links"]["peek"].clone()));
        assert!(peek["whole"] == json!([1344, 768]) && peek["why"].is_null(), "{peek}");
    }

    window.click((last_rect[0] + 4.0, (last_rect[1] + last_rect[3]) / 2.0));
    let menu = window.when(|u| (u["chatmenu"]["open"] == true && u["chatmenu"]["rect"][2].as_f64() > Some(0.0)).then(|| u["chatmenu"].clone()));
    let open_folder = menu["items"].as_array().unwrap().iter().find(|i| i["label"] == "Open folder").unwrap();
    window.click(centre(&open_folder["rect"]));
    window.until(|u| u["panel"]["files"]["cwd"] == stills.canonicalize().unwrap().to_str().unwrap());
    window.key("Escape");
    window.until(|u| u["panel"]["dashboard"]["solo"] == true);
}

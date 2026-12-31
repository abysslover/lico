//! M05-P02: top-anchored Files panel layout at font_px=20, large directory listing (>500 entries, <=10,000),
//! toolbar/keyboard/wheel pagination, and multi-page text preview pagination.

use lico_stage::accounts::account;
use lico_stage::{centre, claude_args, Desk, Window};
use serde_json::{json, Value};
use std::time::Duration;

fn tool_btn(u: &Value, id: &str) -> Value {
    u["toolbar"]["buttons"].as_array().unwrap().iter().find(|b| b["id"] == id).cloned().unwrap_or_else(|| panic!("no button {id:?}"))
}

fn wheel(window: &Window, x: f64, y: f64, button: u8, clicks: u32) {
    let (wx, wy, ..) = window.display.place(window.id());
    window.display.point(x + f64::from(wx), y + f64::from(wy));
    for step in 0..clicks {
        if step > 0 {
            std::thread::sleep(Duration::from_millis(20));
        }
        window.display.button(button, true);
        std::thread::sleep(Duration::from_millis(2));
        window.display.button(button, false);
    }
}

fn entry_names(files: &Value) -> Vec<String> {
    files["spots"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["what"] == "entry")
        .map(|s| s["name"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn large_directory_pagination_toolbar_keys_wheel_and_top_row_visibility() {
    let desk = Desk::new();
    let big_dir = desk.folder.join("big_workspace");
    std::fs::create_dir_all(&big_dir).unwrap();

    // Over 500 entries + a very long filename (multi-page preview text) to test zero line-wrap clipping.
    let long_name = format!("0000_extremely_long_filename_{}end.txt", "segment_".repeat(20));
    let preview_text: String = (1..95).map(|i| format!("preview line {i:03}\n")).collect();
    std::fs::write(big_dir.join(&long_name), preview_text).unwrap();
    for i in 1..560 {
        std::fs::write(big_dir.join(format!("file_{i:04}.txt")), format!("body {i}\n")).unwrap();
    }

    desk.set("LICO_NO_AUTO_OPEN", "1");
    desk.host(0, &claude_args(&desk.folder));
    let mut conn = desk.conn();
    account(&mut conn, "claude", "Work");

    let listed = conn.ok(json!({"op": "folder.list", "cwd": big_dir}));
    assert!(listed["truncated"] == false && listed["entries"].as_array().unwrap().len() == 560, "{listed}");
    conn.ok(json!({"op": "settings.set", "last_cwd": big_dir, "last_view": "files", "font_px": 20}));

    let window = desk.open();
    let u1 = window.until(|u| {
        u["panel"]["files"]["entry_count"] == 560
            && u["toolbar"]["buttons"].as_array().is_some_and(|btns| {
                btns.iter()
                    .filter(|b| !matches!(b["id"].as_str(), Some("words" | "call_tab" | "voice" | "fold_answers" | "chat_verbosity" | "theme")))
                    .all(|b| b["rect"].is_array())
            })
    });
    let f1 = &u1["panel"]["files"];
    // At font_px=20, Files buttons come before right-edge icons which yield cleanly.
    for id in ["theme", "chat_verbosity", "fold_answers", "voice", "call_tab", "words"] {
        assert!(tool_btn(&u1, id)["rect"].is_null(), "{id} should yield: {}", u1["toolbar"]["buttons"]);
    }
    let title = &u1["menu"]["titles"][0]["rect"];
    let font_px = u1["settings"]["font_px"].as_f64().unwrap();
    let scale = (title[3].as_f64().unwrap() - title[1].as_f64().unwrap()) / (font_px + 10.0);
    let old_side = (font_px + 5.0) * scale;
    for b in &u1["toolbar"]["buttons"].as_array().unwrap()[..4] {
        let wd = b["rect"][2].as_f64().unwrap() - b["rect"][0].as_f64().unwrap();
        let ht = b["rect"][3].as_f64().unwrap() - b["rect"][1].as_f64().unwrap();
        assert!((wd - ht).abs() <= 1.0 && wd >= old_side - 1.0 && wd <= 2.0 * old_side + 1.0, "{b} old_side={old_side}");
    }
    assert!(f1["page"] == 1 && f1["total_pages"].as_u64() > Some(10), "{f1}");
    assert_eq!(u1["visible"][0], 0, "top row clipped at font_px=20: {}", u1["visible"]);
    assert!(u1["layout"]["lines"].as_array().unwrap().iter().any(|l| l[2] == 0), "line 0 hit-box missing");
    assert!(tool_btn(&u1, "prev_page")["enabled"] == false && tool_btn(&u1, "next_page")["enabled"] == true);
    let page_mark = format!("Page 1 / {}", f1["total_pages"].as_u64().unwrap());
    assert!(u1["panel"]["body"].as_array().unwrap().iter().any(|l| l.as_str().is_some_and(|s| s.contains(&page_mark))));

    // Toolbar 'Next >' advances to Page 2; '< Prev' becomes enabled.
    window.click(centre(&tool_btn(&u1, "next_page")["rect"]));
    let u2 = window.until(|u| u["panel"]["files"]["page"] == 2);
    assert!(tool_btn(&u2, "prev_page")["enabled"] == true && u2["visible"][0] == 0);

    // Keyboard ']' -> Page 3, Page_Down -> Page 4, '[' -> Page 3, '< Prev' -> Page 2, Page_Up -> Page 1.
    window.key("]");
    window.until(|u| u["panel"]["files"]["page"] == 3);
    window.key("Page_Down");
    window.until(|u| u["panel"]["files"]["page"] == 4);
    window.key("[");
    let u3 = window.until(|u| u["panel"]["files"]["page"] == 3);
    window.click(centre(&tool_btn(&u3, "prev_page")["rect"]));
    window.until(|u| u["panel"]["files"]["page"] == 2);
    window.key("Page_Up");
    let f_p1 = window.when(|u| {
        let f = &u["panel"]["files"];
        let first_spot = f["spots"].as_array()?.iter().find(|s| s["what"] == "entry").and_then(|s| s["name"].as_str());
        (f["page"] == 1 && first_spot == Some(long_name.as_str())).then(|| f.clone())
    });

    // Wheel moves the list while keeping cursor unchanged.
    let c0 = f_p1["cursor"].as_u64().unwrap();
    let first = entry_names(&f_p1);
    assert!(c0 == 0 && first[0] == long_name);
    wheel(&window, 600.0, 260.0, 5, 2);
    let moved = window.when(|u| {
        let f = &u["panel"]["files"];
        let names = entry_names(f);
        (!names.is_empty() && names[0] != long_name).then(|| f.clone())
    });
    assert_eq!(moved["cursor"], c0);
    wheel(&window, 600.0, 260.0, 4, 4);
    window.until(|u| entry_names(&u["panel"]["files"]) == first);

    // Space opens multi-page preview; Next > and wheel paginate it.
    window.key("space");
    let u_pv1 = window.until(|u| u["panel"]["files"]["mode"] == "preview");
    assert!(u_pv1["panel"]["files"]["page"] == 1 && u_pv1["panel"]["files"]["total_pages"].as_u64() >= Some(3) && u_pv1["visible"][0] == 0);
    assert!(u_pv1["panel"]["body"].as_array().unwrap().iter().any(|l| l.as_str().is_some_and(|s| s.contains("preview line 001"))));

    window.click(centre(&tool_btn(&u_pv1, "next_page")["rect"]));
    let u_pv2 = window.until(|u| u["panel"]["files"]["page"] == 2);
    let pv2_top = u_pv2["panel"]["files"]["preview"]["top"].as_u64().unwrap();
    assert!(pv2_top > 0);
    wheel(&window, 600.0, 260.0, 5, 2);
    window.until(|u| u["panel"]["files"]["preview"]["top"].as_u64() > Some(pv2_top));
}

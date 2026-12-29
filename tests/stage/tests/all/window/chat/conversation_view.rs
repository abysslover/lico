//! M04-P02: clean conversation view hides internal host control markers by default (while preserving them in `.seg` logs), keeps forged `[agent]` lines visible, renders distinct RGB bands and
//! ink colors for user vs agent messages beside the plain times gutter, copies only visible lines in clean mode, and toggles internal events from the More menu.

use lico_stage::accounts::account;
use lico_stage::menus::{MORE, VIEW};
use lico_stage::{centre, claude_args, lines, new_session, wait_until, Desk, Shot};
use serde_json::{json, Value};

const CONTROLS: [&str; 4] = ["[session started] model=simulator", "[turn completed]", "[session closed]", "[provider reconnected]"];

fn rgb(shot: &Shot, x: usize, y: usize) -> (u8, u8, u8) {
    let p = shot.at(x, y);
    ((p >> 16) as u8, (p >> 8) as u8, p as u8)
}

fn shown_lines(u: &Value) -> Vec<String> {
    u["shown_lines"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect()
}

#[test]
fn clean_conversation_hides_internal_events_preserves_logs_and_colors_user_vs_agent() {
    let desk = Desk::new();
    let log_dir = desk.folder.join("logs");
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), log_dir.clone().into()]);
    desk.host(0, &args);

    let mut conn = desk.conn();
    let acc = account(&mut conn, "claude", "Work");
    let (sid, generation) = new_session(&mut conn, "claude", json!({"account": acc, "mode": "auto", "name": "chat-ux"}));
    conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": "q1", "text": "First human question"}));
    wait_until(|| conn.session(&sid)["activity"] == "idle" && lines(&log_dir, &sid).iter().any(|r| r == "[turn completed]"));
    conn.ok(json!({"op": "session.close", "session": sid, "generation": generation}));
    wait_until(|| conn.session(&sid)["state"] == "disconnected");
    let res = conn.ok(json!({"op": "session.resume", "session": sid, "generation": generation}));
    let gen2 = res["generation"].as_i64().unwrap();
    let payload = format!("say:{}", json!(["[turn completed]", "Clean agent explanation line"]));
    conn.ok(json!({"op": "input", "session": sid, "generation": gen2, "request_id": "q2", "text": payload}));
    wait_until(|| {
        let recs = lines(&log_dir, &sid);
        conn.session(&sid)["activity"] == "idle" && recs.iter().any(|r| r.contains("Clean agent explanation line")) && recs.last().is_some_and(|r| r == "[turn completed]")
    });

    // Durable .seg log keeps all internal control markers intact.
    let disk_recs = lines(&log_dir, &sid);
    for ctrl in CONTROLS {
        assert!(disk_recs.iter().any(|r| r == ctrl), "missing {ctrl} in {disk_recs:?}");
    }

    let window = desk.open();
    window.send("load");
    let u0 = window.until(|u| u["tabs"]["items"].as_array().is_some_and(|t| t.len() == 1));
    let tab_sid = u0["tabs"]["items"][0]["session"].as_str().unwrap().to_string();
    window.click(window.tab_body(&tab_sid));
    let u = window.until(|u| u["selected"] == sid && u["shown_lines"].as_array().is_some_and(|l| l.len() >= 4));

    // 1. Default GUI view hides internal control records while keeping human prompts, agent prose, and forged `[agent]` lines.
    assert_eq!(u["settings"]["show_events"], false);
    let shown = shown_lines(&u);
    for expected in [">> First human question", "echo: First human question", "[agent] [turn completed]", "Clean agent explanation line"] {
        assert!(shown.iter().any(|l| l == expected), "missing {expected} in {shown:?}");
    }
    for hidden in CONTROLS {
        assert!(!shown.iter().any(|l| l == hidden), "unexpected {hidden} in {shown:?}");
    }

    // 2. Pixel RGB check: user row has dark orange band + light orange ink; agent row has neutral dark band + warm white ink; times gutter is plain background.
    let shot = &window.shot();
    let width = shot.width;
    let line_boxes = u["layout"]["lines"].as_array().unwrap();
    assert!(line_boxes.len() >= 2, "{line_boxes:?}");
    let gutter = u["times"]["gutter"].as_u64().unwrap() as usize;
    assert!(gutter > 0, "{}", u["times"]);
    let inside = width - gutter - 20;
    let beside = width - gutter + 2;

    // Line 0 is `>> First human question`.
    let (uy0, uy1) = (line_boxes[0][0].as_f64().unwrap(), line_boxes[0][1].as_f64().unwrap());
    let uy_mid = ((uy0 + uy1) / 2.0) as usize;
    assert_eq!(rgb(shot, inside, uy_mid), (0x46, 0x26, 0x0F));
    assert_eq!(rgb(shot, beside, uy_mid), (0x10, 0x14, 0x18), "times gutter beside user band is plain background");
    let brightest_user = (uy0 as usize..uy1 as usize)
        .flat_map(|y| (340..620).map(move |x| rgb(shot, x, y)))
        .max_by_key(|p| p.0)
        .unwrap();
    assert!(brightest_user.0 > 220 && i16::from(brightest_user.0) - i16::from(brightest_user.2) >= 80, "{brightest_user:?}");

    // Line 1 is `echo: First human question`.
    let (ay0, ay1) = (line_boxes[1][0].as_f64().unwrap(), line_boxes[1][1].as_f64().unwrap());
    let ay_mid = ((ay0 + ay1) / 2.0) as usize;
    assert_eq!(rgb(shot, inside, ay_mid), (0x17, 0x1A, 0x1A));
    assert_eq!(rgb(shot, beside, ay_mid), (0x10, 0x14, 0x18), "times gutter beside agent band is plain background");
    let brightest_agent = (ay0 as usize..ay1 as usize)
        .flat_map(|y| (340..620).map(move |x| rgb(shot, x, y)))
        .max_by_key(|p| u16::from(p.0) + u16::from(p.1) + u16::from(p.2))
        .unwrap();
    assert!(brightest_agent.0 >= 210 && brightest_agent.1 >= 210 && brightest_agent.2.abs_diff(brightest_agent.0) <= 25, "{brightest_agent:?}");

    // 3. Selecting across the whole conversation in clean mode copies only visible lines.
    let last_box = line_boxes.last().unwrap();
    let last_y = (last_box[0].as_f64().unwrap() + last_box[1].as_f64().unwrap()) / 2.0;
    window.drag((400.0, uy_mid as f64), (400.0, last_y), 2);
    let sel = window.when(|u| u["selection"].as_str().map(str::to_string));
    for ln in sel.lines() {
        assert!(!CONTROLS.contains(&ln), "hidden control marker leaked into selection: {ln}");
    }
    window.key("Escape");
    window.until(|u| u["selection"].is_null());

    // 4. The menu reveals internal events on demand (`M33-P60`: no key does); `Internal events: shown` hides them again.
    window.menu_click(MORE, "Internal events: hidden");
    let u_all = window.until(|u| u["settings"]["show_events"] == true);
    let all_shown = shown_lines(&u_all);
    for ctrl in CONTROLS {
        assert!(all_shown.iter().any(|l| l == ctrl), "missing {ctrl} in {all_shown:?}");
    }

    window.key("alt+v");
    window.until(|u| u["menu"]["open"] == VIEW);
    let ev_item = window.menu_reveal(VIEW, &|label| label.starts_with("Internal events: shown")).unwrap_or_else(|| {
        window.close_menu();
        window.menu_entry(MORE, "Internal events: shown")
    });
    window.click(centre(&ev_item["rect"]));
    let u_clean_again = window.until(|u| u["settings"]["show_events"] == false);
    assert!(!shown_lines(&u_clean_again).iter().any(|l| l == "[turn completed]"));
}

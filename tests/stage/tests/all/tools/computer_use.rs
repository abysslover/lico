//! M02-P05: private per-session virtual displays (`vdisplay`), XTEST computer-use helper (`xjob computer`),
//! and gated time-bounded real-screen control (`CU-01`..`CU-08`, `MB-03`, `SF-01`, `SF-03`, `SF-05`, `SF-06`, `XF-07`).

use super::{alone, Session, World};
use lico_png::testing::read_png;
use lico_stage::http::ToolDoor;
use lico_stage::{centre, claude_args, host, lines, new_session, proc, protocol, registered, wait_for, wait_upto, Desk, Display, Folder, Programs, Start};
use lico_util::base64::base64_decode;
use serde_json::{json, Value};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt as _, CreateWindowAux, EventMask, WindowClass};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

const WHY: &str = "to try the menu of a program that only runs there";

fn host_start(folder: &Folder, display: &str, extra_env: &[(&str, &str)]) -> Start {
    let mut start = Start::default().args(Programs::new().with(folder, "claude", &[]).args(folder)).env("DISPLAY", display);
    for (k, v) in extra_env {
        start = start.env(k, *v);
    }
    start
}

fn world_on(display: &str, extra_env: &[(&str, &str)]) -> World {
    let folder = Folder::new();
    let start = host_start(&folder, display, extra_env);
    World::of(folder, start)
}

fn call_computer(w: &World, s: &Session, args: Value) -> Value {
    w.door(s).tool("computer", args)
}

/// Maps a normal top-level X11 window on `display` (CU-08: WM-less Xvfb focus target) and reports when `Return` (`0xff0d`) arrives as a `KeyPress`.
fn spawn_return_window(display: &str) -> mpsc::Receiver<bool> {
    let display = display.to_string();
    let (ready_tx, ready_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let (conn, screen) = RustConnection::connect(Some(&display)).unwrap();
        let root = conn.setup().roots[screen].root;
        let min_kc = conn.setup().min_keycode;
        let max_kc = conn.setup().max_keycode;
        let map = conn.get_keyboard_mapping(min_kc, max_kc - min_kc + 1).unwrap().reply().unwrap();
        let per = map.keysyms_per_keycode as usize;
        let return_kc = (min_kc..=max_kc).find(|&kc| map.keysyms[(kc - min_kc) as usize * per..][..per].contains(&0xff0d)).unwrap();
        let win = conn.generate_id().unwrap();
        let aux = CreateWindowAux::new().background_pixel(0x00ff_ffff).event_mask(EventMask::KEY_PRESS | EventMask::STRUCTURE_NOTIFY);
        conn.create_window(0, win, root, 180, 140, 200, 80, 0, WindowClass::INPUT_OUTPUT, 0, &aux).unwrap().check().unwrap();
        conn.map_window(win).unwrap().check().unwrap();
        conn.flush().unwrap();
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            match conn.poll_for_event().unwrap() {
                Some(Event::MapNotify(e)) if e.window == win => {
                    let _ = ready_tx.send(());
                }
                Some(Event::KeyPress(e)) if e.event == win && e.detail == return_kc => {
                    let _ = done_tx.send(true);
                    return;
                }
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(5)),
            }
        }
        let _ = done_tx.send(false);
    });
    ready_rx.recv_timeout(Duration::from_secs(5)).expect("X11 focus window did not map");
    done_rx
}

#[test]
fn virtual_displays_are_isolated_reported_in_session_memory_cli_accessible_and_cleaned_up() {
    let real_x = Display::sized(1920, 1080);
    let w = world_on(&real_x.name, &[]);
    let s1 = w.named("alpha");
    let s2 = w.named("beta");

    let r1 = call_computer(&w, &s1, json!({"action": "look"}));
    let r2 = call_computer(&w, &s2, json!({"action": "look"}));
    assert!(r1["isError"] == false && r2["isError"] == false, "{r1} {r2}");
    let m1: Value = serde_json::from_str(r1["content"][0]["text"].as_str().unwrap()).unwrap();
    let m2: Value = serde_json::from_str(r2["content"][0]["text"].as_str().unwrap()).unwrap();
    let (d1, d2) = (m1["display"].as_str().unwrap(), m2["display"].as_str().unwrap());
    assert!(d1 != d2 && d1 != real_x.name && d2 != real_x.name, "{d1} {d2}");
    assert!(m1["screen_width"] == 1280 && m1["screen_height"] == 800 && m1["width"] == 1280 && m1["height"] == 800 && m1["scale"] == 1.0, "{m1}");
    let dec = read_png(&base64_decode(r1["content"][1]["data"].as_str().unwrap()).unwrap()).unwrap();
    assert_eq!((dec.w, dec.h), (1280, 800));

    let exp = w.cli(&["display", "--session", &s1.id]);
    assert!(exp.status.code() == Some(0) && String::from_utf8_lossy(&exp.stdout).trim() == format!("export DISPLAY='{d1}'"));
    let st_out = w.cli(&["display", "status", "--session", &s1.id]);
    assert_eq!(st_out.status.code(), Some(0));
    let st_cli: Value = serde_json::from_slice(&st_out.stdout).unwrap();
    assert_eq!(protocol::reply("display.status", &st_cli), [""; 0]);
    assert!(st_cli["running"] == true && st_cli["display"] == d1 && st_cli["memory"]["private_kb"].as_u64() > Some(0), "{st_cli}");
    let ran = w.cli(&["display", "run", "--session", &s1.id, "--", "sh", "-c", "printf \"%s\" \"$DISPLAY\""]);
    assert!(ran.status.code() == Some(0) && String::from_utf8_lossy(&ran.stdout) == d1);

    w.ok(json!({"op": "status"}));
    let row = wait_upto(Duration::from_secs(10), || {
        let st = w.ok(json!({"op": "status"}));
        assert_eq!(protocol::reply("status", &st), [""; 0]);
        let r = st["sessions"].as_array().unwrap().iter().find(|x| x["session"] == s1.id).unwrap().clone();
        (r["virtual_display"] == d1 && r["memory"]["processes"].as_u64() >= Some(2)).then_some(r)
    });
    assert!(row["memory"]["private_kb"].as_u64() >= st_cli["memory"]["private_kb"].as_u64(), "{row} vs {st_cli}");

    let got_return = spawn_return_window(d2);
    let kr = call_computer(&w, &s2, json!({"action": "key", "key": "Return"}));
    assert_eq!(kr["isError"], false, "{kr}");
    assert_eq!(got_return.recv_timeout(Duration::from_secs(5)), Ok(true));

    let cap_dir = w.folder.join("captures");
    assert!(!cap_dir.exists() || std::fs::read_dir(&cap_dir).unwrap().count() == 0);

    w.purge(&s1);
    assert_eq!(w.ok(json!({"op": "display.stop", "session": &s2.id}))["stopped"], true);
    assert_eq!(w.ok(json!({"op": "display.status", "session": &s2.id}))["running"], false);
}

#[test]
fn downscaled_1080p_coordinate_scaling_and_xjob_actions() {
    let real_x = Display::sized(1920, 1080);
    let dir = Folder::new();
    let out_png = dir.join("out.png");
    let out_s = out_png.to_str().unwrap();
    let done = proc::run(&mut alone(&["xjob", "computer", "--display", &real_x.name, "--action", "move", "--x", "1470", "--y", "816", "--out", out_s]), Duration::from_secs(15));
    assert_eq!(done.status.code(), Some(0), "{}", String::from_utf8_lossy(&done.stderr));
    let ans: Value = serde_json::from_slice(&done.stdout).unwrap();
    assert!(ans["width"] == 1920 && ans["height"] == 1080 && ans["agent"]["width"] == 1568 && ans["agent"]["height"] == 882, "{ans}");
    let (sx, sy) = (ans["screen_x"].as_i64().unwrap(), ans["screen_y"].as_i64().unwrap());
    assert!((1799..=1801).contains(&sx) && (999..=1001).contains(&sy), "{ans}");

    let bad = proc::run(&mut alone(&["xjob", "computer", "--display", &real_x.name, "--action", "click", "--x", "1568", "--y", "10", "--out", out_s]), Duration::from_secs(15));
    let bad_ans: Value = serde_json::from_slice(&bad.stdout).unwrap();
    assert!(bad.status.code() == Some(2) && bad_ans["error"] == "out_of_bounds", "{bad_ans}");
}

#[test]
fn idle_virtual_display_is_reaped_automatically() {
    let w = world_on("", &[("LICO_DISPLAY_IDLE_S", "1")]);
    let s = w.named("idle-vd");
    let ens = w.ok(json!({"op": "display.ensure", "session": &s.id}));
    assert_eq!(protocol::reply("display.ensure", &ens), [""; 0]);
    assert_eq!(w.ok(json!({"op": "display.status", "session": &s.id}))["running"], true);
    wait_upto(Duration::from_secs(6), || (w.ok(json!({"op": "display.status", "session": &s.id}))["running"] == false).then_some(()));
}

#[test]
fn real_screen_audit_log_never_records_typed_secrets_and_cli_stop_revokes() {
    let real_x = Display::sized(1920, 1080);
    let w = world_on(&real_x.name, &[]);
    let canary = "SECRET_TYPED_CANARY_8842";
    let s = w.named("auditor");
    let first: Value = serde_json::from_str(call_computer(&w, &s, json!({"action": "look", "target": "real", "why": WHY}))["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(first["status"] == "pending" && first["target"] == "real", "{first}");
    let aid = first["approval_id"].as_i64().unwrap();
    assert_eq!(w.decide_for_good(&s, aid, "allow")["error"], "bad_request");
    assert_eq!(w.decide(&s, aid, "allow")["ok"], 1);
    let typed = call_computer(&w, &s, json!({"action": "type", "target": "real", "text": canary}));
    assert_eq!(typed["isError"], false, "{typed}");
    let err_text = w.host.errors();
    assert!(err_text.contains("audit tool=computer target=real") && !err_text.contains(canary), "{err_text}");
    let stopped = w.cli(&["real-screen", "stop", "--session", &s.id]);
    assert!(stopped.status.code() == Some(0) && serde_json::from_slice::<Value>(&stopped.stdout).unwrap()["stopped"] == 1);
    let again: Value = serde_json::from_str(call_computer(&w, &s, json!({"action": "look", "target": "real", "why": WHY}))["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(again["status"], "pending");
}

#[test]
fn real_screen_is_off_by_default_gated_and_stopped_from_gui_button_and_hotkey() {
    let desk = Desk::new();
    desk.host(0, &claude_args(&desk.folder));
    let mut conn = desk.conn();
    let (sid, generation) = new_session(&mut conn, "claude", json!({"name": "desk-bot"}));
    let w = desk.open();
    let door = wait_for(|| {
        let p = desk.state().join("tools").join(format!("{sid}.mcp.json"));
        p.is_file().then(|| ToolDoor::of(&desk.state(), &sid))
    });
    assert_eq!(door.rpc("initialize", Some(json!({})), Some(1), &[]).0, 200);

    w.until(|u| u["rows"].as_array().is_some_and(|r| r.len() == 1));
    w.click(w.tab_body(&sid));
    w.until(|u| u["selected"] == sid);
    assert_eq!(w.ui()["real_screen"]["active"], false);

    let pending: Value = serde_json::from_str(door.tool("computer", json!({"action": "look", "target": "real", "why": WHY}))["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(pending["status"] == "pending" && pending["target"] == "real", "{pending}");
    let aid = pending["approval_id"].as_i64().unwrap();
    assert_eq!(conn.refused(json!({"op": "approval.answer", "session": &sid, "generation": generation, "approval_id": aid, "answer": "allow", "keep": true})), "bad_request");
    w.point((700.0, 400.0));
    let u_card = w.until(|u| u["card_ready"] == true);
    assert!(!u_card["hint"].as_str().unwrap().contains("Shift+S"), "{}", u_card["hint"]);

    w.key("y");
    let rs = w.when(|u| {
        let r = &u["real_screen"];
        (r["active"] == true && r["stop_rect"].is_array()).then(|| r.clone())
    });
    let banner = rs["banner"].as_str().unwrap();
    assert!(banner.contains("!! REAL SCREEN: 'desk-bot' is controlling this screen") && banner.contains("left"), "{banner}");

    let look_res = door.tool("computer", json!({"action": "look", "target": "real", "why": WHY}));
    let look_meta: Value = serde_json::from_str(look_res["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(look_res["isError"] == false && look_meta["target"] == "real" && look_meta["seconds_left"].as_u64() > Some(0), "{look_meta}");

    w.click(centre(&rs["stop_rect"]));
    w.until(|u| u["real_screen"]["active"] == false);
    let again: Value = serde_json::from_str(door.tool("computer", json!({"action": "look", "target": "real", "why": WHY}))["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(again["status"], "pending");

    w.until(|u| u["card_ready"] == true);
    w.key("y");
    w.until(|u| u["real_screen"]["active"] == true);
    w.key("ctrl+alt+Escape");
    w.until(|u| u["real_screen"]["active"] == false);
}

#[test]
fn a_session_of_a_project_asks_for_the_real_screen_with_a_card_of_the_dashboard() {
    let real_x = Display::sized(1920, 1080);
    let w = world_on(&real_x.name, &[]);
    let project = Folder::new();
    let dir_s = project.path().to_str().unwrap();
    let s = w.session(json!({"name": "desk", "cwd": dir_s}));

    let bare = call_computer(&w, &s, json!({"action": "look", "target": "real"}));
    assert!(bare["isError"] == true && bare["content"][0]["text"].as_str().unwrap().contains("say in `why`"), "{bare}");
    assert_eq!(call_computer(&w, &s, json!({"action": "look"}))["isError"], false);

    let active = || -> Vec<String> { w.ok(json!({"op": "status"}))["real_screen"].as_array().unwrap().iter().map(|r| r["session"].as_str().unwrap().to_string()).collect() };

    let asked: Value = serde_json::from_str(call_computer(&w, &s, json!({"action": "look", "target": "real", "why": WHY}))["content"][0]["text"].as_str().unwrap()).unwrap();
    let card = w.ok(json!({"op": "decision.get", "dir": dir_s, "card": &asked["approval_id"]}));
    assert!(asked["status"] == "pending" && card["state"] == "open" && card["body"].as_str().unwrap().contains(WHY) && w.row(&s).get("approvals").is_none(), "{asked} {card}");
    let again: Value = serde_json::from_str(call_computer(&w, &s, json!({"action": "look", "target": "real", "why": WHY}))["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(again["already_pending"] == true && again["approval_id"] == asked["approval_id"], "{again}");
    let other_args = json!({"action": "look", "target": "real", "why": "Another reason, which the person has to read first."});
    let other: Value = serde_json::from_str(call_computer(&w, &s, other_args)["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_ne!(other["approval_id"], asked["approval_id"]);
    assert_eq!(w.ok(json!({"op": "decision.get", "dir": dir_s, "card": &asked["approval_id"]}))["state"], "withdrawn");

    let opts = json!([{"id": "Y", "text": "yes", "pro": "p", "con": "c"}, {"id": "N", "text": "no", "pro": "p", "con": "c"}]).to_string();
    let fake_id = w.answer(&s, "decision", json!({"action": "ask", "title": &card["title"], "options": opts, "recommend": "Y. fine"}))["card"].clone();
    w.ok(json!({"op": "decision.answer", "dir": dir_s, "card": &fake_id, "option": "Y"}));
    assert!(active().is_empty());

    let aid = other["approval_id"].clone();
    w.ok(json!({"op": "decision.answer", "dir": dir_s, "card": &aid, "option": "Y"}));
    assert_eq!(active(), [s.id.as_str()]);
    let seen = call_computer(&w, &s, json!({"action": "look", "target": "real"}));
    assert!(seen["isError"] == false && serde_json::from_str::<Value>(seen["content"][0]["text"].as_str().unwrap()).unwrap()["target"] == "real", "{seen}");
    w.ok(json!({"op": "decision.change", "dir": dir_s, "card": &aid, "option": "N"}));
    assert!(active().is_empty());
    w.ok(json!({"op": "decision.change", "dir": dir_s, "card": &aid, "option": "Y"}));
    assert_eq!(active(), [s.id.as_str()]);
    w.ok(json!({"op": "real_screen.stop"}));
    w.ok(json!({"op": "decision.change", "dir": dir_s, "card": &aid, "option": "Y", "note": "as I said"}));
    assert!(active().is_empty());
    w.ok(json!({"op": "display.stop", "session": &s.id})); // one that dies with a killed host leaves its socket
}

#[test]
fn a_yes_to_the_real_screen_counts_after_the_host_was_replaced() {
    let real_x = Display::sized(1920, 1080);
    let folder = Folder::new();
    let project = Folder::new();
    let dir_s = project.path().to_str().unwrap();
    let (sid, asked) = {
        let mut h = host(&folder, host_start(&folder, &real_x.name, &[]));
        let mut conn = h.conn();
        let (sid, generation) = new_session(&mut conn, "claude", json!({"name": "desk", "cwd": dir_s}));
        conn.ok(json!({"op": "input", "session": &sid, "generation": generation, "request_id": "r-first", "text": "hello"}));
        wait_for(|| lines(&h.log, &sid).iter().any(|l| l.contains("echo: hello")).then_some(()));
        let door = ToolDoor::of(folder.path(), &sid);
        let asked: Value = serde_json::from_str(door.tool("computer", json!({"action": "look", "target": "real", "why": WHY}))["content"][0]["text"].as_str().unwrap()).unwrap();
        let card_id = asked["approval_id"].clone();
        wait_for(|| registered(&folder, &sid).filter(|e| e["provider_session"].as_str().is_some_and(|s| !s.is_empty())));
        drop(conn);
        h.stop();
        (sid, card_id)
    };
    let h2 = host(&folder, host_start(&folder, &real_x.name, &[]));
    let mut conn = h2.conn();
    let g = conn.session(&sid)["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "session.resume", "session": &sid, "generation": g}));
    conn.ok(json!({"op": "decision.answer", "dir": dir_s, "card": &asked, "option": "Y"}));
    let active: Vec<String> = conn.ok(json!({"op": "status"}))["real_screen"].as_array().unwrap().iter().map(|r| r["session"].as_str().unwrap().to_string()).collect();
    assert_eq!(active, [sid]);
}

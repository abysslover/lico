//! A model that runs on another computer: found there from the new-session screen and from the left side, reached through a tunnel, which ends with the session.

use super::{drawn, has_line, picks, presses, table, text, BOX, REPLY};
use lico_stage::model_server::ModelServer;
use lico_stage::{centre, claude_args, proc, wait_for, wait_until, Computers, Desk, Window};
use serde_json::{json, Value};

/// A window whose host finds the servers of `computers` in the tables of processes below `proc`.
fn window(desk: &Desk, computers: &Computers) -> Window {
    let found_in = ["--llm-proc-root".into(), desk.folder.join("proc").into_os_string()];
    desk.host(0, &[claude_args(&desk.folder), found_in.into(), computers.args()].concat());
    let window = desk.open();
    window.send("load");
    window
}

/// The new-session screen on its step `page`, once everything on it is drawn.
fn step(window: &Window, page: u64) -> Value {
    let whole = |list: &Value| list.as_array().is_some_and(|all| !all.is_empty() && all.iter().all(|one| one["rect"].is_array()));
    window.when(|u| {
        let form = &u["panel"]["form"];
        let there = form["wizard"]["page"] == page && if page == 0 { whole(&form["tiles"]) } else { form["cards"].as_array().is_some_and(|all| !all.is_empty() && all.iter().all(|card| whole(&card["items"]))) };
        there.then(|| form.clone())
    })
}

/// Opens it on the step of the servers, for a model.
fn servers(window: &Window) {
    presses(window, "new_session");
    let first = step(window, 0);
    assert_eq!(first["tiles"][3]["provider"], "local");
    window.click(centre(&first["tiles"][3]["rect"]));
}

/// The form once it has looked for servers on `computer`.
fn scanned(window: &Window, computer: Option<&str>) -> Value {
    window.when(|u| Some(u["panel"]["form"].clone()).filter(|form| form["local_host"].as_str() == computer && form["scanned"] == true))
}

fn items(form: &Value, label: &str) -> Vec<Value> {
    let card = form["cards"].as_array().unwrap().iter().find(|card| card["label"] == label || card["items"][0]["text"] == label);
    card.unwrap_or_else(|| panic!("no {label}: {form}"))["items"].as_array().unwrap().clone()
}

/// The card of the server that was found, once it is drawn (a frame after it is known).
fn server(window: &Window) -> Value {
    window.when(|u| u["panel"]["form"]["cards"].as_array()?.iter().map(|card| card["items"][0].clone()).find(|i| i["rect"].is_array() && i["text"].as_str().is_some_and(|t| t.starts_with("127.0.0.1:"))))
}

/// Starts the session of the last step and returns it once the window shows it.
fn started(window: &Window) -> Value {
    window.click(centre(&items(&step(window, 2), "Start session")[0]["rect"]));
    let mut conn = window.conn();
    let opened = wait_for(|| Some(conn.ok(json!({"op": "status"}))["sessions"][0].clone()).filter(Value::is_object));
    window.until(|u| u["panel"].is_null() && u["selected"] == opened["session"]);
    opened
}

#[test]
fn a_model_of_another_computer_is_found_there_chats_through_a_tunnel_and_the_tunnel_ends_with_the_session() {
    let desk = Desk::new();
    let computers = Computers::new(&desk.folder, &[BOX], &[BOX]);
    let home = computers.home(BOX).canonicalize().unwrap();
    let models = ModelServer::chats(&["remote-llama"], REPLY);
    let tables = desk.folder.join("proc");
    table(&tables, "127.0.0.1", &[]);
    table(&tables.join(BOX), "0.0.0.0", &[&models]);
    let window = window(&desk, &computers);

    servers(&window);
    let here = scanned(&window, None);
    assert_eq!(here["wizard"]["title"], "New session - step 2 of 3 - Local LLM server");
    let hosts = items(&step(&window, 1), "Host");
    assert_eq!(hosts.iter().map(|i| i["text"].as_str().unwrap()).collect::<Vec<_>>(), ["This machine", "ssh:gpu-box"]);
    window.click(centre(&hosts[1]["rect"]));
    scanned(&window, Some(BOX));
    let found = server(&window);
    assert!(found["hint"].as_str().unwrap().contains("ssh:gpu-box"), "one that listens everywhere there is reached at 127.0.0.1: {found}");
    window.click(centre(&items(&step(&window, 1), "Next")[0]["rect"]));
    assert_eq!(step(&window, 2)["local_host"], BOX);
    let opened = started(&window);
    assert!(opened["provider"] == "local" && opened["ssh_host"] == BOX && opened["cwd"] == text(&home), "{opened}");
    window.point((800.0, 400.0));
    let place = window.when(|u| u["path_bar"]["text"].as_str().filter(|t| t.starts_with(&format!("ssh:gpu-box:{}", home.display()))).map(str::to_string));
    assert!(place.contains("(local://ssh:gpu-box/127.0.0.1:"), "{place}");

    window.type_text("hello tunnel");
    window.key("Return");
    window.until(|u| has_line(u, REPLY));
    let asked = &models.bodies()[0];
    let told = asked["messages"][0]["content"].as_str().unwrap();
    assert!(told.contains(BOX) && told.contains(text(&home)), "the model is told where it works: {told}");
    let tools: Vec<_> = asked["tools"].as_array().into_iter().flatten().map(|tool| tool["function"]["name"].as_str().unwrap()).collect();
    assert!(!tools.is_empty() && !tools.contains(&"capture") && !tools.contains(&"computer"), "the screen of this computer is no tool there: {tools:?}");

    let tunnels = computers.tunnels();
    assert!(!tunnels.is_empty() && tunnels.iter().any(|pid| !proc::ended(*pid)), "{tunnels:?}");
    let mut conn = desk.conn();
    conn.ok(json!({"op": "session.close", "session": opened["session"], "generation": opened["generation"]}));
    wait_until(|| conn.session(opened["session"].as_str().unwrap())["state"] == "disconnected");
    wait_until(|| computers.tunnels().iter().all(|pid| proc::ended(*pid)));
}

/// Nineteen computers and this one: more than the row of the screen holds.
fn many() -> (Desk, Computers, ModelServer, Window) {
    let desk = Desk::new();
    let names: Vec<String> = (1..20).map(|n| format!("host-{n:02}")).collect();
    let computers = Computers::new(&desk.folder, &names.iter().map(String::as_str).collect::<Vec<_>>(), &["host-13", "host-14"]);
    let models = ModelServer::chats(&["remote-llama"], REPLY);
    let tables = desk.folder.join("proc");
    table(&tables, "127.0.0.1", &[]);
    table(&tables.join("host-13"), "0.0.0.0", &[&models]);
    table(&tables.join("host-14"), "127.0.0.1", &[]);
    let window = window(&desk, &computers);
    (desk, computers, models, window)
}

#[test]
fn a_computer_of_twenty_is_picked_from_the_list_and_the_arrow_keys_look_on_the_next_one() {
    let (_desk, _computers, _models, window) = many();
    servers(&window);
    scanned(&window, None);
    let popup = |fits: &dyn Fn(&Value) -> bool| window.when(|u| Some(u["panel"]["form"]["host_popup"].clone()).filter(|popup| fits(popup)));
    window.click(centre(&popup(&|p| p["button_rect"].is_array())["button_rect"]));
    let open = popup(&|p| p["open"] == true && p["items"].as_array().is_some_and(|all| !all.is_empty()));
    assert_eq!(open["items"].as_array().unwrap().len(), 12);
    window.key("Page_Down");
    let item = window.when(|u| drawn(&u["panel"]["form"]["host_popup"]["items"], |i| i["host"] == "host-13"));
    window.click(centre(&item["rect"]));
    let found = |form: &Value| form["servers"].as_array().unwrap().len();
    window.until(|u| u["panel"]["form"]["local_host"] == "host-13" && found(&u["panel"]["form"]) == 1);
    let chip = items(&scanned(&window, Some("host-13")), "Host").into_iter().find(|i| i["text"] == "ssh:host-13").unwrap();
    assert!(chip["chosen"] == true && chip["rect"].is_array(), "{chip}");

    window.key("Right");
    assert_eq!(found(&scanned(&window, Some("host-14"))), 0);
    window.key("Left");
    window.until(|u| u["panel"]["form"]["local_host"] == "host-13" && found(&u["panel"]["form"]) == 1);
    // the card of the server that is chosen already leads on to the last step
    window.click(centre(&server(&window)["rect"]));
    started(&window);
    window.type_text("hi 13");
    window.key("Return");
    window.until(|u| has_line(u, REPLY));
}

#[test]
fn what_is_looked_for_from_the_left_side_is_looked_for_on_the_computer_picked_there() {
    let (_desk, _computers, _models, window) = many();
    window.click(centre(&window.when(|u| Some(u["sidebar"]["host_rect"].clone()).filter(Value::is_array))));
    window.until(|u| u["sidebar"]["host_popup_open"] == true && u["sidebar"]["host_items"].as_array().is_some_and(|all| !all.is_empty()));
    window.key("Page_Down");
    let row = window.when(|u| drawn(&u["sidebar"]["host_items"], |i| i["host"] == "host-13"));
    window.click(centre(&row["rect"]));
    window.until(|u| u["sidebar"]["ssh_host"] == "host-13" && u["sidebar"]["loading"].is_null());

    window.menu_click(1, "Find Local LLM servers...");
    let looks = |fits: &dyn Fn(&Value) -> bool| window.when(|u| Some(u["sidebar"]["llm_find"].clone()).filter(|find| find.is_object() && fits(find)));
    let open = looks(&|f| f["open"] == true && f["rects"]["host_btn"].is_array() && f["rects"]["scan"].is_array());
    assert_eq!(open["host"], "host-13");
    window.click(centre(&open["rects"]["scan"]));
    let done = looks(&|f| f["state"] == "done");
    assert!(super::holds(&done["rows"], "remote-llama"), "{done}");
    window.click(centre(&done["rects"]["host_btn"]));
    looks(&|f| f["host_popup_open"] == true && f["rects"]["host_items"].as_array().is_some_and(|all| !all.is_empty()));
    window.key("Page_Up");
    let here = window.when(|u| drawn(&u["sidebar"]["llm_find"]["rects"]["host_items"], |i| i["host"].is_null()));
    window.click(centre(&here["rect"]));
    let switched = looks(&|f| f["host"].is_null() && f["host_popup_open"] == false);
    assert_eq!(switched["state"], "idle", "what was found there is not shown as found here");
    window.key("Escape");
    window.until(|u| u["sidebar"]["llm_find"].is_null());

    servers(&window);
    let form = window.when(|u| Some(u["panel"]["form"].clone()).filter(|f| f["local_host"] == "host-13" && f["scanned"] == true && f["servers"][0].is_string()));
    assert!(form["servers"][0].as_str().unwrap().contains("127.0.0.1:"), "{form}");
}

/// The owner's report of 2026-12-22: after a press on the tab of a chat over ssh the window was closed, and the next one opened with an older conversation of this computer.
#[test]
fn a_conversation_of_another_computer_is_in_front_again_when_the_window_is_opened_again() {
    let desk = Desk::new();
    let bench = super::bench(&desk.folder);
    let near_folder = desk.folder.folder("near").canonicalize().unwrap();
    desk.set("LICO_NO_AUTO_OPEN", "1").host(0, &[claude_args(&desk.folder), bench.computers.args()].concat());
    desk.last_in(&near_folder, json!({}));
    let mut conn = desk.conn();
    let mut made = |account: Value, folder: &str| {
        let account = conn.ok(account)["account"].take();
        conn.ok(json!({"op": "session.create", "kind": "claude", "account": account, "cwd": folder}))["session"].as_str().unwrap().to_string()
    };
    let near = made(json!({"op": "account.create", "provider": "claude", "label": "near"}), text(&near_folder));
    let far = made(json!({"op": "account.create", "provider": "claude", "label": "far", "ssh_host": BOX}), "~/projects/experiment");
    let mut kept = |session: &str| wait_for(|| Some(conn.ok(json!({"op": "status"}))["settings"].clone()).filter(|s| s["last_session"] == session));

    let window = desk.open();
    window.click(window.tab_body(&near));
    kept(&near);
    picks(&window, BOX);
    window.until(|u| u["tabs"]["folder"]["workspace"] == "gpu-box:");
    window.click(window.tab_body(&far));
    window.until(|u| u["selected"] == far.as_str());
    let kept = kept(&far);
    assert_eq!((&kept["last_view"], &kept["last_cwd"]), (&json!("session"), &json!(near_folder)), "a folder of another computer is not the remembered one of this");
    assert_eq!(super::tabs(&window.settled()), [far.as_str()]);
    drop(window);

    let again = desk.open();
    let ready = |u: &Value| u["sidebar"]["loading"].is_null() && u["tabs"]["folder"]["workspace"].is_string() && u["tabs"]["folder"]["front_waits"] != true && u["frame"]["frames"].as_u64() >= Some(2);
    let u = again.until(ready);
    assert_eq!((u["selected"].as_str(), super::tabs(&u), u["sidebar"]["ssh_host"].as_str(), u["tabs"]["folder"]["workspace"].as_str()), (Some(far.as_str()), vec![far.as_str()], Some(BOX), Some("gpu-box:")));
}

//! What the parts of the host give the kernel through `hooks`: the tools `bot` and `decision` of a session, offered by the place the session runs in (`Ipc`, M28-P07d), and the status of
//! the host as a whole, the card of a request that waits and the machine of a remote account (`HostWhole`, `Requests`, `AccountOfSession`, M28-P07e). Each test goes through the registry
//! the host starts with, so a part that is not registered, or says the wrong thing, shows here.

use crate::session::State;
use crate::transfer::tests::{world, World, ONE};
use crate::mcp::Answer;
use serde_json::{json, Map, Value};

fn args(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap()
}

#[test]
fn the_tool_bot_is_served_to_a_session_of_the_bots_place_through_the_registry() {
    let w = world(&[ONE]);
    let Ok(Answer::Text(text)) = crate::tools::run(&w.shared, ONE, "bot", &args(json!({"action": "status"}))) else { panic!("the tool bot answers a session in no folder") };
    let said: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(said["place"], "bots", "{text}");
    w.with(ONE, |s| s.settings.cwd = Some("/nowhere/at/all".into()));
    assert_eq!(crate::tools::run(&w.shared, ONE, "bot", &args(json!({"action": "status"}))).err().as_deref(), Some("unknown tool"), "a session in a folder is not offered the tool bot");
}

#[test]
fn the_tool_decision_is_offered_and_served_to_a_session_in_a_folder_and_to_no_other() {
    let w = world(&[ONE]);
    assert!(!crate::hooks::offers_tool(&w.shared, ONE, "decision"), "a session in no folder has no project to ask in");
    assert_eq!(crate::tools::run(&w.shared, ONE, "decision", &args(json!({"action": "list"}))).err().as_deref(), Some("unknown tool"));
    let folder = w.dir.0.join("work");
    std::fs::create_dir_all(&folder).unwrap();
    w.with(ONE, |s| s.settings.cwd = Some(folder.to_string_lossy().into_owned()));
    assert!(crate::hooks::offers_tool(&w.shared, ONE, "decision"));
    let Ok(Answer::Text(text)) = crate::tools::run(&w.shared, ONE, "decision", &args(json!({"action": "list"}))) else { panic!("the tool decision answers a session in a folder") };
    assert!(serde_json::from_str::<Value>(&text).is_ok() || !text.is_empty(), "{text}");
    assert!(!crate::hooks::offers_tool(&w.shared, ONE, "bot"), "the part says nothing about a tool it does not serve (the offer of the tool bot stays with the tools)");
}

#[test]
fn a_local_session_is_offered_the_tool_decision_when_it_runs_in_a_folder_and_not_otherwise() {
    let w = world(&[ONE]);
    let names = |w: &crate::transfer::tests::World| crate::local::hosttools::tool_defs(&w.shared, ONE).into_iter().map(|t| t.name).collect::<Vec<_>>();
    assert!(!names(&w).contains(&"decision".to_string()), "in no folder: {:?}", names(&w));
    let folder = w.dir.0.join("work");
    std::fs::create_dir_all(&folder).unwrap();
    w.with(ONE, |s| s.settings.cwd = Some(folder.to_string_lossy().into_owned()));
    assert!(names(&w).contains(&"decision".to_string()), "in a folder: {:?}", names(&w));
}

fn line_of(w: &World, id: &str) -> Value {
    let status = crate::core::status(&w.shared).unwrap();
    status["sessions"].as_array().unwrap().iter().find(|e| e["session"] == id).cloned().unwrap_or_else(|| panic!("no line for {id} in {status:?}"))
}

#[test]
fn the_status_of_the_host_as_a_whole_is_said_by_its_part_beside_the_sessions() {
    let w = world(&[ONE]);
    let status = crate::core::status(&w.shared).unwrap();
    for key in ["pid", "build", "sessions", "logins_running", "calls", "host_memory", "settings", "real_screen", "pane_cues"] {
        assert!(status.contains_key(key), "the status has no `{key}`: {status:?}");
    }
    assert_eq!(status["logins_running"], json!(0));
    assert_eq!(status["sessions"].as_array().unwrap().len(), 1);
    assert_eq!(status["build"], json!(crate::core::build_id()));
    let none = crate::hooks::with_parts(Vec::new(), || crate::core::status(&w.shared).unwrap());
    assert!(!none.contains_key("logins_running") && !none.contains_key("pane_cues"), "without the part the kernel says nothing of them: {none:?}");
    assert!(none.contains_key("pid") && none.contains_key("sessions"));
}

#[test]
fn a_turn_that_waits_for_the_person_is_not_stalled_and_its_card_is_on_the_line_of_the_session() {
    let w = world(&[ONE]);
    w.with(ONE, |s| {
        s.provider = "claude";
        s.state = State::Running;
        s.busy = true;
        s.busy_since = 1;
        s.last_event_at = 1;
    });
    let line = line_of(&w, ONE);
    assert_eq!(line["stalled"], json!(true), "a turn open for a long time that waits for no one is stalled: {line}");
    assert!(line.get("approvals").is_none());
    w.with(ONE, |s| s.approvals.push((7, "may I?".into())));
    let line = line_of(&w, ONE);
    assert_eq!(line["stalled"], json!(false), "a turn that waits for the person's answer is not a hang: {line}");
    assert_eq!(line["approvals"][0]["approval_id"], json!(7), "{line}");
    let without = crate::hooks::with_parts(Vec::new(), || line_of(&w, ONE));
    assert_eq!(without["stalled"], json!(true), "without the part nothing says the turn waits");
    assert!(without.get("approvals").is_none(), "and nothing puts the card on the line");
}

#[test]
fn the_machine_of_a_remote_account_is_on_the_line_of_a_session_bound_to_it() {
    let w = world(&[ONE]);
    let id = crate::accounts::of(&w.shared).lock().unwrap().create_with("claude", "remote", Some("box.example")).unwrap().id;
    w.with(ONE, |s| s.account = Some(id.clone()));
    let line = line_of(&w, ONE);
    assert_eq!(line["account"], json!(id));
    assert_eq!(line["ssh_host"], json!("box.example"), "{line}");
    w.with(ONE, |s| s.account = Some("a-local-account".into()));
    assert!(line_of(&w, ONE).get("ssh_host").is_none(), "an account the host does not know has no machine");
}

#[test]
fn the_host_does_not_stop_under_a_running_sign_in_and_its_registry_is_written_by_the_part() {
    let w = world(&[ONE]);
    assert_eq!(crate::hooks::running_logins(&w.shared), 0);
    assert_eq!(crate::hooks::with_parts(Vec::new(), || crate::hooks::running_logins(&w.shared)), 0);
    crate::hooks::save_registry(&w.shared);
    let file = w.shared.cfg.registry_dir.join("sessions.json");
    assert!(file.exists(), "the part wrote the registry: {file:?}");
    std::fs::remove_file(&file).unwrap();
    crate::hooks::with_parts(Vec::new(), || crate::hooks::save_registry(&w.shared));
    assert!(!file.exists(), "no part, no registry written");
}

#[test]
fn the_cycle_breaking_parts_are_registered_and_handle_rename_tool_works_notice_and_routing() {
    let w = world(&[ONE]);
    w.with(ONE, |s| {
        s.provider = "claude";
        s.state = State::Running;
        s.text_mode = true;
    });
    assert!(!crate::hooks::tool_works(ONE));
    let routed = crate::hooks::route_person_input(
        &w.shared,
        &crate::hooks::PersonInput { session: ONE, generation: None, request_id: "pt-rename", text: "/rename demo" },
    );
    assert!(matches!(routed, crate::hooks::PersonRoute::Handled(Ok(_))));
    assert_eq!(w.with(ONE, |s| s.settings.name.clone()).as_deref(), Some("demo"));
    crate::hooks::pending_notice(&w.shared, ONE, 9, "approved");
    let delivered = w.delivered(ONE).expect("pending notice delivered via Input part");
    assert!(delivered.contains("[from lico | ") && delivered.contains("approval 9]\napproved"), "{delivered}");
    crate::hooks::folder_removed(&w.shared, ONE);
    let refused = crate::hooks::perform(
        &w.shared,
        &crate::hooks::PerformRequest { caller: ONE, id: 1, tool: "unknown", target: "t", who: "w", text: "hi" },
    );
    assert!(refused.is_none(), "unknown tools return None from parts");
}

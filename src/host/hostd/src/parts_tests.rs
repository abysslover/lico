//! What the part of the top of the host (`Ipc`) gives the kernel through `hooks` (M28-P07d): the tools `bot` and `decision` of a session, offered by the place the session runs in.

use crate::transfer::tests::{world, ONE};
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

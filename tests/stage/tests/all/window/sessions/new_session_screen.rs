//! M02-P02-S04 in the product window: the one-page new-session screen starts a claude session in a folder
//! with its name, model, and effort, remembers them, offers the folder again, and refuses a missing folder.

use lico_stage::accounts::account;
use lico_stage::{argv, claude_args, folders_of, wait_until, Desk};
use serde_json::{json, Value};

#[test]
fn the_new_session_screen_starts_a_session_in_the_folder_with_its_name_model_and_effort_then_offers_them_again() {
    let desk = Desk::new();
    let project = desk.folder.path().canonicalize().unwrap().join("project");
    std::fs::create_dir_all(&project).unwrap();
    let project_s = project.to_string_lossy().into_owned();
    desk.host(0, &claude_args(&desk.folder));
    let mut conn = desk.conn();
    let made_account = account(&mut conn, "claude", "Work");

    let window = desk.open();
    let first = window.open_form();
    let form = &first["form"];
    assert_eq!(first["title"], "New session");
    assert_eq!(first["text_entry"], true);
    assert_eq!(form["focus"], "Folder");
    assert_eq!(form["provider"], "claude");
    assert_eq!(form["account"], made_account.as_str());
    assert_eq!(form["models"], json!(["fable", "opus", "sonnet", "haiku"]));
    assert_eq!(form["recent"], json!([]));
    assert!(form["problem"].is_null());
    assert_eq!(form["efforts"], json!(["low", "medium", "high", "xhigh", "max"]));
    assert_eq!(first["error"], "");

    window.type_text(&project_s);
    window.key("Tab"); // Name row (no recent folder offered yet)
    window.type_text("api");
    window.keys(&["Down", "Right"]); // Keep as this project's name (M33-P20)
    window.key("Down"); // Model row: default -> fable -> opus
    window.keys(&["Right", "Right"]);
    window.key("Down"); // Effort row: default -> low -> medium -> high
    window.keys(&["Right", "Right", "Right"]);

    let form = window.ui()["panel"]["form"].clone();
    assert_eq!(
        (form["folder"].as_str(), form["name"].as_str(), form["model"].as_str(), form["effort"].as_str(), form["focus"].as_str()),
        (Some(project_s.as_str()), Some("api"), Some("opus"), Some("high"), Some("Effort"))
    );
    assert!(conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().is_empty());
    assert!(!project.join(".lico").exists(), "choosing creates nothing");

    window.key("Return");
    let state = window.until(|u| u["panel"].is_null() && u["rows"].as_array().is_some_and(|r| r.len() == 1));
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(project.join(".lico/project.json")).unwrap()).unwrap();
    assert_eq!(saved, json!({"name": "api"}));

    let entry = conn.ok(json!({"op": "status"}))["sessions"][0].clone();
    assert_eq!(
        (entry["cwd"].as_str(), entry["name"].as_str(), entry["chosen_model"].as_str(), entry["chosen_effort"].as_str(), entry["scratch"].as_bool()),
        (Some(project_s.as_str()), Some("api"), Some("opus"), Some("high"), Some(false))
    );
    assert_eq!(state["selected"], entry["session"]);
    assert!(state["list_text"].as_str().unwrap_or("").contains("1 api "), "{}", state["list_text"]);

    wait_until(|| folders_of(&desk.folder, "claude").iter().any(|c| c == &project_s));
    let last_argv = argv(&desk.folder, "claude").pop().expect("claude argv");
    let m_idx = last_argv.iter().position(|a| a == "--model").expect("--model in argv");
    let e_idx = last_argv.iter().position(|a| a == "--effort").expect("--effort in argv");
    assert_eq!(last_argv[m_idx + 1], "opus");
    assert_eq!(last_argv[e_idx + 1], "high");

    // Next screen starts from what was used, offers the folder, and refuses a missing folder with the reason.
    let again = window.open_form();
    let form = &again["form"];
    assert_eq!(form["folder"], project_s.as_str());
    assert_eq!(form["name"], "");
    assert_eq!(form["model"], "opus");
    assert_eq!(form["effort"], "high");
    assert_eq!(form["recent"], json!([project_s]));
    let body = again["body"].as_array().unwrap();
    assert!(body.get(3).and_then(Value::as_str).is_some_and(|l| l.contains(&project_s)), "{body:?}");

    window.key("ctrl+u");
    window.type_text(&project.join("not_there").to_string_lossy());
    window.key("Return");
    let refused = window.ui()["panel"].clone();
    assert!(!refused.is_null());
    assert!(
        refused["body"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .any(|l| l.contains("The session was not started. That folder does not exist.")),
        "{}",
        refused["body"]
    );
    assert_eq!(conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().len(), 1);
    window.key("Escape");
    assert!(window.ui()["panel"].is_null());
    let rows_json = window.ui()["rows"].to_string();
    assert_eq!(rows_json.matches(entry["session"].as_str().unwrap()).count(), 1);
}

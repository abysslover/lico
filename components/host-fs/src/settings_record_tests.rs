//! The record of what a person chose (class L0, no file): the shared table of model names, a name stored with a hidden character, and the round trip of the fields.

use super::*;
use lico_core::wire::MAX_NAME;

/// The table of model names that the protocol rule (`tests/stage/src/protocol.rs`) is tested against as well, and the rule that a list of models of a program is cleaned by (`lico_offered::id_ok`): one rule, three readers.
#[test]
fn valid_model_and_the_id_rule_of_lico_offered_agree_with_the_shared_table_of_model_names() {
    let table: Value = serde_json::from_str(include_str!("../../../tests/fixtures/model_names.json")).unwrap();
    let names = |kind: &str| -> Vec<(String, String)> {
        table[kind].as_array().unwrap().iter().map(|e| {
            let text = e["text"].as_str().map(str::to_string).unwrap_or_else(|| e["unit"].as_str().unwrap().repeat(e["times"].as_u64().unwrap() as usize));
            (text, e["why"].as_str().unwrap().to_string())
        }).collect()
    };
    let wrong = |kind: &str, want: bool| names(kind).into_iter().filter(|(text, _)| valid_model(text) != want || lico_offered::id_ok(text) != want).map(|(_, why)| why).collect::<Vec<_>>();
    assert_eq!(wrong("valid", true), Vec::<String>::new(), "refused, but valid in the table");
    assert_eq!(wrong("invalid", false), Vec::<String>::new(), "accepted, but invalid in the table");
}

#[test]
fn a_name_stored_with_a_hidden_character_loads_without_it_and_a_folder_with_one_does_not_load() {
    let record = |fields: Value| { let mut r = json!({"scratch": true}); r.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone()); r };
    let name = |name: &str| settings_from_record(&record(json!({"name": name})), "s1");
    assert_eq!(name("a\u{200b}b\u{202e}c\u{e0041}").unwrap().name.as_deref(), Some("abc"));
    assert_eq!(name("a\u{200d}b").unwrap().name.as_deref(), Some("a\u{200d}b")); // the joiner stays
    assert!(name("a\u{85}b").is_err() && name("a\nb").is_err());                // a control character stopped the load before, and still does
    assert!(name(&"\u{200b}".repeat(5).chars().chain("x".repeat(MAX_NAME + 1).chars()).collect::<String>()).is_err());
    let folder = settings_from_record(&json!({"scratch": false, "cwd": "/work/\u{202e}p"}), "s1");
    assert_eq!(folder, Err("sessions.json has an invalid cwd for s1".to_string()));
}

/// N1 refuses what comes in; a name already stored that shows nothing loads as it was stored, as a label does.
#[test]
fn a_name_stored_before_that_shows_nothing_still_loads_as_stored() {
    let name = |name: &str| settings_from_record(&json!({"scratch": true, "name": name}), "s1");
    assert_eq!(name("\u{3164}").unwrap().name.as_deref(), Some("\u{3164}"));
    assert_eq!(name("\u{2800}\u{2800}").unwrap().name.as_deref(), Some("\u{2800}\u{2800}"));
}

#[test]
fn the_registry_fields_round_trip_and_an_older_record_is_a_scratch_session() {
    let chosen = Settings { cwd: Some("/work/project".into()), name: Some("api".into()), model: Some("opus".into()), effort: Some("high".into()), ..Settings::default() };
    let record = Value::Object(settings_record_fields(&chosen));
    assert_eq!(settings_from_record(&record, "s1").unwrap(), chosen);
    assert_eq!(record["scratch"], json!(false));
    assert_eq!(settings_from_record(&json!({"session": "s1"}), "s1").unwrap(), Settings::default());
    assert_eq!(Value::Object(settings_record_fields(&Settings::default())), json!({"scratch": true}));
    for wrong in [json!({"scratch": "yes"}), json!({"scratch": true, "cwd": "/x"}), json!({"scratch": false}), json!({"scratch": false, "cwd": "relative"}), json!({"name": 5}), json!({"chosen_effort": "High"})] {
        assert!(settings_from_record(&wrong, "s1").is_err(), "{wrong}");
    }
}

/// The fields of a worktree and of a local model, which no unit test read until the move (M28-P10-S5; three hand mutations survived): they round trip, and a half-given
/// one stops the load in the words of the registry.
#[test]
fn the_worktree_and_the_local_target_of_a_record_round_trip_and_a_half_given_one_stops_the_load() {
    let with = |more: Value| { let mut r = json!({"scratch": false, "cwd": "/work/project"}); r.as_object_mut().unwrap().extend(more.as_object().unwrap().clone()); r };
    let said = |record: &Value| settings_from_record(record, "s1").err();
    let invalid = |what: &str| Some(format!("sessions.json has an invalid {what} for s1"));

    let tree = with(json!({"worktree_repo": "/work/repo", "worktree_branch": "feat/x"}));
    let read = settings_from_record(&tree, "s1").unwrap();
    assert_eq!((read.worktree_repo.as_deref(), read.worktree_branch.as_deref()), (Some("/work/repo"), Some("feat/x")));
    assert_eq!(Value::Object(settings_record_fields(&read)), tree);
    assert_eq!(said(&with(json!({"worktree_branch": "feat/x"}))), invalid("worktree"), "a branch without its repository");
    assert_eq!(said(&with(json!({"worktree_repo": "/work/repo"}))), invalid("worktree"), "a repository without its branch");
    assert_eq!(said(&json!({"scratch": true, "worktree_repo": "/work/repo", "worktree_branch": "feat/x"})), invalid("worktree"), "a worktree without a folder");
    assert_eq!(said(&with(json!({"worktree_repo": "repo", "worktree_branch": "feat/x"}))), invalid("worktree_repo"), "a relative repository");
    assert_eq!(said(&with(json!({"worktree_repo": "/work/repo", "worktree_branch": "-x"}))), invalid("worktree_branch"), "a branch that reads as an option");

    let local = |more: Value| { let mut r = json!({"scratch": true, "chosen_model": "qwen3", "local_endpoint": "127.0.0.1:8080", "local_api": "ollama", "local_context": 1_048_576}); r.as_object_mut().unwrap().extend(more.as_object().unwrap().clone()); r };
    let read = settings_from_record(&local(json!({})), "s1").unwrap();
    let target = read.target.clone().unwrap();
    assert_eq!((target.addr.to_string().as_str(), target.api.word(), target.model.as_str(), target.context_tokens), ("127.0.0.1:8080", "ollama", "qwen3", 1_048_576));
    assert_eq!(Value::Object(settings_record_fields(&read)), local(json!({})), "the three fields of the target are written beside the model");
    assert_eq!(said(&local(json!({"local_context": 1_048_577}))), invalid("local context"), "one token over the largest window");
    assert_eq!(said(&local(json!({"local_endpoint": "10.0.0.1:8080"}))), invalid("local endpoint"), "an address that is not of this machine");
    assert_eq!(said(&local(json!({"local_endpoint": 8080}))), invalid("local endpoint"));
    assert_eq!(said(&local(json!({"local_api": "other"}))), invalid("local api"));
    assert_eq!(said(&local(json!({"chosen_model": null}))), invalid("model"), "a target without its model");

    let remote = local(json!({"local_ssh_host": "gpu-box"}));
    let read_remote = settings_from_record(&remote, "s1").unwrap();
    assert_eq!(read_remote.target.as_ref().and_then(|t| t.ssh_host.as_deref()), Some("gpu-box"));
    assert_eq!(Value::Object(settings_record_fields(&read_remote)), remote);
    assert_eq!(said(&local(json!({"local_ssh_host": "-bad"}))), invalid("local ssh host"));
    assert_eq!(said(&local(json!({"local_ssh_host": 42}))), invalid("local ssh host"));

    let rich = local(json!({
        "local_ssh_host": "gpu-box",
        "local_pane_host": "local",
        "local_vision": true,
        "local_thinking": false,
        "local_response_format": "json_object",
        "chosen_effort": "low"
    }));
    let read_rich = settings_from_record(&rich, "s1").unwrap();
    let rt = read_rich.target.as_ref().unwrap();
    assert_eq!((rt.pane_host, rt.vision, rt.enable_thinking, rt.response_format.as_deref(), rt.effort.as_deref()), (lico_driver::PaneHost::Local, Some(true), Some(false), Some("json_object"), Some("low")));
    assert_eq!(Value::Object(settings_record_fields(&read_rich)), rich);
    assert_eq!(said(&local(json!({"local_pane_host": "bad"}))), invalid("local pane host"));
    assert_eq!(said(&local(json!({"local_response_format": "xml"}))), invalid("local response format"));
    assert_eq!(said(&local(json!({"local_vision": "yes"}))), invalid("local_vision"));
}

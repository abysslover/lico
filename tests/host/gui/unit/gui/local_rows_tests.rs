use super::*;

fn servers(reply: &Value) -> Vec<Server> {
    servers_for(reply, None)
}

fn reply() -> Value {
    json!({"ok": 1, "endpoints": [
        {"address": "127.0.0.1", "port": 11434, "bind": "loopback", "kind": "ollama", "apis": ["ollama"], "auth": "none_needed", "models": ["llama3", "qwen2"], "models_total": 2, "process": "ollama"},
        {"address": "127.0.0.1", "port": 8080, "bind": "all", "kind": "openai", "auth": "key_needed", "models": [], "models_total": 0, "process": "vllm"},
        {"address": "127.0.0.1", "port": 9000, "bind": "loopback", "kind": "openai", "auth": "none_needed", "models": [], "models_total": 0},
        {"address": "192.168.1.5", "port": 11434, "bind": "specific", "kind": "ollama", "auth": "none_needed", "models": ["x"], "models_total": 1},
        {"address": "127.0.0.1", "port": 22, "bind": "loopback", "kind": "other", "models": []},
        {"address": "127.0.0.1", "port": 1234, "bind": "loopback", "kind": "openai", "auth": "none_needed", "models": ["m1", "m2", "m3"], "models_total": 3, "process": "ssh"},
        {"address": "::1", "port": 5000, "bind": "loopback", "kind": "ollama", "auth": "none_needed", "models": ["z"], "models_total": 1}
    ]})
}

#[test]
fn the_servers_of_a_scan_are_loopback_openai_or_ollama_ones_with_models_first_then_those_that_want_a_key() {
    let found = servers(&reply());
    let names: Vec<(&str, &str, usize, bool)> = found.iter().map(|s| (s.addr.as_str(), s.api.as_str(), s.models.len(), s.wants_key)).collect();
    assert_eq!(names, [("127.0.0.1:11434", "ollama", 2, false), ("[::1]:5000", "ollama", 1, false), ("127.0.0.1:8080", "openai", 0, true)]);
    assert!(found.iter().all(|s| !s.remembered));
    assert_eq!(servers(&json!({"ok": 1, "endpoints": []})), Vec::<Server>::new());
    assert_eq!(servers(&json!({"ok": 0, "error": "busy"})), Vec::<Server>::new());
    assert_eq!(servers(&Value::Null), Vec::<Server>::new());
    // a server of another machine reached by ssh is never offered, whatever it is called
    assert!(!found.iter().any(|s| s.addr.ends_with(":1234")), "an ssh row is not a local server");
}

#[test]
fn a_record_that_cannot_be_made_on_the_other_computer_is_said_in_a_whole_sentence() {
    for code in ["remote_unsupported", "record_unreadable", "record_held", "remote_full", "remote_failed"] {
        let words = record_refusal(code).unwrap();
        assert!(words.ends_with('.') && words.len() > 30 && !words.contains(code), "{code}: {words}");
    }
    assert!(record_refusal("remote_unsupported").unwrap().contains("runs on Linux"));
    assert_eq!(record_refusal("ssh_unreachable"), None, "the form has its own words for the rest");
}

#[test]
fn the_last_used_server_is_read_from_the_hosts_record_only_for_a_local_session_and_only_when_it_is_whole() {
    let last = json!({"kind": "local", "endpoint": "127.0.0.1:11434", "api": "ollama", "model": "llama3", "context_tokens": 4096});
    let s = remembered(&last).unwrap();
    assert_eq!((s.addr.as_str(), s.api.as_str(), s.models.clone(), s.remembered, s.wants_key), ("127.0.0.1:11434", "ollama", vec!["llama3".to_string()], true, false));
    for broken in [json!({"kind": "claude", "model": "x"}), json!({"kind": "local", "api": "ollama", "model": "m"}), json!({"kind": "local", "endpoint": "192.168.1.5:80", "api": "ollama", "model": "m"}), json!({"kind": "local", "endpoint": "127.0.0.1:1", "api": "grpc", "model": "m"}), json!({"kind": "local", "endpoint": "127.0.0.1:1", "api": "openai"}), Value::Null] {
        assert!(remembered(&broken).is_none(), "{broken}");
    }
}

#[test]
fn a_scan_and_the_remembered_server_are_merged_without_a_duplicate() {
    let found = servers(&reply());
    let kept = remembered(&json!({"kind": "local", "endpoint": "127.0.0.1:11434", "api": "ollama", "model": "qwen2"})).unwrap();
    let merged = merge(found.clone(), Some(&kept));
    assert_eq!(merged.len(), 3);
    assert!(merged[0].remembered && merged[0].addr == "127.0.0.1:11434" && merged[0].models == ["llama3", "qwen2"], "found: it keeps the scan's models and is marked");
    let elsewhere = remembered(&json!({"kind": "local", "endpoint": "127.0.0.1:7777", "api": "openai", "model": "mine"})).unwrap();
    let merged = merge(found.clone(), Some(&elsewhere));
    assert_eq!((merged.len(), merged[0].addr.as_str(), merged[0].remembered), (4, "127.0.0.1:7777", true), "not found by the scan: offered first, as it was");
    assert_eq!(merge(found.clone(), None), found);
    assert_eq!(merge(Vec::new(), Some(&elsewhere)).len(), 1, "without a scan the remembered server alone is offered");
}

#[test]
fn a_row_says_where_the_server_listens_what_it_is_and_what_is_missing() {
    let found = servers(&reply());
    assert_eq!(line(&found[0]), "127.0.0.1:11434  ollama, 2 models");
    assert_eq!(line(&found[2]), "127.0.0.1:8080  openai, a key is needed");
    let one = Server { addr: "127.0.0.1:1".into(), api: "openai".into(), models: vec!["a".into()], wants_key: false, remembered: true, ssh_host: None };
    assert_eq!(line(&one), "127.0.0.1:1  openai, 1 model, used last");
    assert!(empty_hint().contains("Enter") && empty_hint().contains("look for"), "{}", empty_hint());
    assert_eq!(key_note(&found[0]), None);
    let note = key_note(&found[2]).unwrap();
    assert!(note.contains("lico local-key set 127.0.0.1:8080") && !note.to_lowercase().contains("type"), "{note}");
}

#[test]
fn the_choice_says_why_it_cannot_start_and_nothing_when_it_can() {
    let found = servers(&reply());
    assert!(problem(&[], 0, "").unwrap().contains("Enter on the Server row"));
    assert_eq!(problem(&found, 0, "llama3"), None);
    assert!(problem(&found, 0, "").unwrap().contains("model"));
    assert!(problem(&found, 0, "not-listed").unwrap().contains("not listed"), "{:?}", problem(&found, 0, "not-listed"));
    let key = problem(&found, 2, "anything").unwrap();
    assert!(key.contains("lico local-key set 127.0.0.1:8080") && key.contains("scan again"), "{key}");
    assert!(problem(&found, 9, "x").is_some(), "an index beyond the list is a problem, not a panic");
    let remembered_only = Server { addr: "127.0.0.1:7777".into(), api: "openai".into(), models: vec!["mine".into()], wants_key: false, remembered: true, ssh_host: None };
    assert_eq!(problem(&[remembered_only.clone()], 0, "mine"), None);
    assert!(problem(&[remembered_only], 0, "other").is_some());
}

#[test]
fn the_server_and_the_model_move_round_and_the_first_model_follows_a_new_server() {
    assert_eq!((step(3, 0, 1), step(3, 2, 1), step(3, 0, -1), step(1, 0, 1), step(0, 0, 1), step(0, 0, -1)), (1, 0, 2, 0, 0, 0));
    let found = servers(&reply());
    assert_eq!((model_after(&found[0], "llama3", 1).as_str(), model_after(&found[0], "qwen2", 1).as_str(), model_after(&found[0], "llama3", -1).as_str(), model_after(&found[0], "gone", 1).as_str()), ("qwen2", "llama3", "qwen2", "llama3"));
    assert_eq!(model_after(&found[2], "x", 1), "", "a server that lists no model has none to offer");
}

#[test]
fn the_request_is_a_local_session_with_a_model_and_only_what_was_given_and_no_account_or_folder() {
    let found = servers(&reply());
    let r = request(&found[0], "qwen2", "  my local  ", 0, None);
    assert_eq!(r, json!({"op": "session.create", "kind": "local", "endpoint": "127.0.0.1:11434", "api": "ollama", "model": "qwen2", "name": "my local"}));
    let r = request(&found[1], "z", "", 8192, None);
    assert_eq!(r, json!({"op": "session.create", "kind": "local", "endpoint": "[::1]:5000", "api": "ollama", "model": "z", "context_tokens": 8192}));
    for key in ["account", "cwd", "mode", "effort", "worktree_branch", "ssh_host"] {
        assert!(r.get(key).is_none(), "{key}");
    }
    let with_cwd = request(&found[0], "qwen2", "", 0, Some("/work/proj"));
    assert_eq!(with_cwd["cwd"], json!("/work/proj"));
}

#[test]
fn remote_ssh_servers_normalize_wildcards_include_ssh_host_and_skip_local_key_note() {
    let rep = json!({"ok": 1, "endpoints": [
        {"address": "0.0.0.0", "port": 8000, "kind": "openai", "auth": "none_needed", "models": ["qwen-big"]},
        {"address": "127.0.0.1", "port": 8000, "kind": "openai", "auth": "none_needed", "models": ["dup"]},
        {"address": "::", "port": 11434, "kind": "ollama", "auth": "none_needed", "models": ["llama3"]},
        {"address": "192.168.1.5", "port": 9000, "kind": "openai", "auth": "none_needed", "models": ["lan"]},
        {"address": "0.0.0.0", "port": 8080, "kind": "openai", "auth": "key_needed", "models": []}
    ]});
    let found = servers_for(&rep, Some("gpu-box"));
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0].addr, "127.0.0.1:8000");
    assert_eq!(found[0].ssh_host.as_deref(), Some("gpu-box"));
    assert_eq!(found[1].addr, "[::1]:11434");
    assert!(line(&found[0]).contains("ssh:gpu-box"));
    assert_eq!(key_note(&found[0]), None);
    assert_eq!(request(&found[0], "qwen-big", "", 0, Some("~"))["ssh_host"], json!("gpu-box"));
    assert_eq!(request(&found[0], "qwen-big", "", 0, Some("~"))["cwd"], json!("~"));
    assert!(empty_hint_for(Some("gpu-box")).contains("ssh:gpu-box"));

    let last = json!({"kind": "local", "endpoint": "127.0.0.1:8000", "api": "openai", "model": "qwen-big", "ssh_host": "gpu-box"});
    let kept = remembered(&last).unwrap();
    assert_eq!(kept.ssh_host.as_deref(), Some("gpu-box"));
    assert!(remembered(&json!({"kind": "local", "endpoint": "127.0.0.1:8000", "api": "openai", "model": "qwen-big", "ssh_host": "-bad"})).is_none());
    let merged = merge(found.clone(), Some(&kept));
    assert!(merged[0].remembered && merged.len() == 2);
}

use super::*;

fn reply() -> Value {
    json!({"supported": true, "listening": 5, "probed": 4, "skipped": 1, "elapsed_ms": 321, "endpoints": [
        {"kind": "ollama", "address": "127.0.0.1", "port": 11434, "bind": "loopback", "auth": "none_needed", "models": ["llama3:8b", "mistral:7b", "phi3", "qwen2"], "models_total": 6, "process": "ollama"},
        {"kind": "openai", "address": "0.0.0.0", "port": 8000, "bind": "all", "auth": "key_needed", "models": [], "models_total": 0, "process": null},
        {"kind": "not-http", "address": "127.0.0.1", "port": 22, "bind": "loopback", "auth": "unknown", "models": [], "models_total": 0, "process": null}]})
}

fn find(hosts: Vec<Option<String>>) -> LlmFind {
    LlmFind { hosts, host_idx: 0, all_users: false, scan: Scan::Idle, at: None, cached: false, asked: None, scroll: 0, sel: 0, fold_open: false, req: 0, host_popup_open: false, host_popup_sel: 0, host_popup_top: 0, geom: Geom::default() }
}

#[test]
fn the_summary_counts_the_servers_and_the_other_ports() {
    let s = summary(&reply());
    assert_eq!(s, "2 servers found; 1 other port did not answer like one (1 not looked at: too many). 5 listening, 4 looked at, 321 ms.");
    assert!(summary(&json!({"supported": false, "reason": "proc_unreadable"})).contains("cannot be read here: this computer does not show its running programs."));
}

#[test]
fn the_keys_select_fold_choose_and_end_or_start_the_look() {
    let mut f = find(vec![None, Some("gpu-box".into()), Some("b".into())]);
    let many: Vec<Value> = (0..4).map(|n| json!({"kind": "openai", "address": "127.0.0.1", "port": 8000 + n, "bind": "loopback", "auth": "none_needed", "models": ["m"], "models_total": 1, "process": null}))
        .chain([json!({"kind": "ollama", "address": "127.0.0.1", "port": 9, "bind": "loopback", "auth": "none_needed", "models": [], "models_total": 0, "process": null})]).collect();
    f.scan = Scan::Done(json!({"supported": true, "endpoints": many}));
    assert!(!f.press(Press::AllUsers) && f.all_users);
    for _ in 0..9 {
        f.press(Press::Down);
    }
    assert_eq!(f.sel, 3, "no further than the last shown server: the folded one is not shown");
    assert!(!f.press(Press::Fold) && f.fold_open);
    assert_eq!(f.sel, 4, "opened: the first folded server is selected");
    assert!(f.scroll > 0, "the list follows the selection");
    assert!(!f.press(Press::Fold) && f.sel == 3, "closing the fold takes the selection back to a shown server");
    assert!(!f.press(Press::Up) && f.sel == 2);
    assert!(f.press(Press::Scan) && f.press(Press::Close));
    assert!(!f.press(Press::Next) && f.host() == Some("gpu-box"));
    f.press(Press::Next);
    f.press(Press::Next);
    assert_eq!(f.host(), None, "the list wraps to this machine");
    f.press(Press::Prev);
    assert_eq!(f.host(), Some("b"));
}

#[test]
fn a_kept_result_is_shown_again_for_its_own_pair_and_for_no_other() {
    let kept = vec![Kept { host: None, all_users: false, at: 1000, reply: reply() }, Kept { host: Some("gpu-box".into()), all_users: true, at: 1200, reply: json!({"supported": true, "endpoints": []}) }];
    let mut f = find(vec![None, Some("gpu-box".into())]);
    f.restore(&kept);
    assert!(matches!(f.scan, Scan::Done(_)) && f.at == Some(1000) && f.cached);
    f.all_users = true;
    f.restore(&kept);
    assert!(f.scan == Scan::Idle && f.at.is_none() && !f.cached, "all users' ports of this machine were never looked at");
    f.host_idx = 1;
    f.restore(&kept);
    assert!(matches!(f.scan, Scan::Done(_)) && f.at == Some(1200));
}

#[test]
fn llm_find_inherits_sidebar_ssh_host_and_selects_via_popup_without_scanning() {
    let mut app = super::super::scroll_oracle::app(1.0, false);
    app.ui.sidebar.ssh_host = Some("host-13".into());
    app.llm_find_open();
    let d = app.llm_json();
    assert_eq!(d["host"], json!("host-13"));
    assert_eq!(d["host_idx"], json!(1));
    assert!(app.llm_click(&Action::LlmHostPopup));
    assert!(app.llm_json()["host_popup_open"] == json!(true));
    app.ui.sidebar.llm.as_mut().unwrap().hosts = std::iter::once(None).chain((1..=19).map(|i| Some(format!("host-{i:02}")))).collect();
    assert!(app.llm_click(&Action::LlmHostItem(13)));
    let after = app.llm_json();
    assert_eq!((after["host"].clone(), after["host_popup_open"].clone(), after["state"].clone()), (json!("host-13"), json!(false), json!("idle")));
    assert!(app.llm_click(&Action::LlmHostNext));
    assert_eq!(app.llm_json()["host"], json!("host-14"));
    assert!(app.llm_click(&Action::LlmHostPrev));
    assert_eq!(app.llm_json()["host"], json!("host-13"));
}

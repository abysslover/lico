//! M12-P01 in the window: the Session menu opens the centred dialog, scans only on Enter, lists servers with models, toggles all-users, chooses an SSH host, and closes with Esc.

use super::llm_dialog_follow_up::{done_find, open_find, start_sidebar};
use super::table;
use lico_stage::model_server::{ollama_tags, openai_models, processes_at, Manner, ModelServer, Process, Routes, Socket};
use lico_stage::{claude_args, Computers, Desk};
use serde_json::json;
use std::time::Duration;

#[test]
fn the_dialog_scans_only_on_enter_lists_the_servers_and_closes() {
    let desk = Desk::new();
    let s1 = ModelServer::new(openai_models(&["tiny-llama", "qwen-small"]));
    let s2 = ModelServer::new(ollama_tags(&["llama3:8b"]));
    let s3 = ModelServer::on("127.0.0.1", Manner::Banner, Routes::new());
    let foreign = ModelServer::new(openai_models(&["not-mine"]));
    let proc_root = desk.folder.join("fake_proc");
    processes_at(
        &proc_root,
        &[
            Socket::listens("127.0.0.1", s1.port, 10),
            Socket::listens("127.0.0.1", s2.port, 11),
            Socket::listens("127.0.0.1", s3.port, 12),
            Socket::listens("127.0.0.1", foreign.port, 99),
        ],
        &[Process { pid: 7, name: "server-process", sockets: vec![10, 11, 12], readable: true }],
    );
    let mut args = claude_args(&desk.folder);
    args.extend(["--llm-proc-root".into(), proc_root.into(), "--log-dir".into(), desk.folder.join("logs").into()]);
    desk.host(0, &args);
    let w = desk.open();
    start_sidebar(&w);

    let idle = open_find(&w);
    assert!(idle["state"] == "idle" && idle["all_users"] == false && idle["rects"]["scan"].is_array() && idle["rects"]["close"].is_array(), "{idle}");
    std::thread::sleep(Duration::from_secs(1));
    assert!(s1.connections() == 0 && s2.connections() == 0 && s3.connections() == 0 && w.ui()["sidebar"]["llm_find"]["state"] == "idle");

    w.key("Return");
    let done = done_find(&w);
    assert!(done["message"].as_str().unwrap().contains("2 servers found; 1 other port did not answer like one"), "{}", done["message"]);
    let rows: Vec<&str> = done["rows"].as_array().unwrap().iter().map(|r| r.as_str().unwrap()).collect();
    assert!(rows.iter().any(|r| r.contains("tiny-llama, qwen-small") && r.contains("openai") && r.contains("(server-process)")), "{rows:?}");
    assert!(rows.iter().any(|r| r.contains("llama3:8b") && r.contains("ollama")), "{rows:?}");
    assert_eq!(foreign.connections(), 0);

    w.key("a");
    w.until(|u| u["sidebar"]["llm_find"]["all_users"] == true);
    w.key("Return");
    w.until(|u| {
        let d = &u["sidebar"]["llm_find"];
        d["state"] == "done" && d["message"].as_str().is_some_and(|m| m.contains("3 servers found"))
    });
    w.key("Escape");
    w.until(|u| u["sidebar"]["llm_find"].is_null());
    desk.conn().ok(json!({"op": "status"}));
}

#[test]
fn the_dialog_chooses_an_ssh_host_scans_it_and_says_why_an_unreachable_one_fails() {
    let desk = Desk::new();
    let server = ModelServer::new(openai_models(&["remote-llama"]));
    let computers = Computers::new(&desk.folder, &["gpu-box", "offline-box"], &["gpu-box"]);
    let proc_root = desk.folder.join("fake_proc");
    table(&proc_root, "127.0.0.1", &[]);
    table(&proc_root.join("gpu-box"), "127.0.0.1", &[&server]);
    let mut args = claude_args(&desk.folder);
    args.extend(["--llm-proc-root".into(), proc_root.into(), "--log-dir".into(), desk.folder.join("logs").into()]);
    args.extend(computers.args());
    desk.host(0, &args);
    let w = desk.open();
    start_sidebar(&w);

    let d = open_find(&w);
    let hosts = d["hosts"].as_array().unwrap();
    assert!(d["host"].is_null() && hosts.len() >= 3 && hosts[..3] == [json!(null), json!("gpu-box"), json!("offline-box")], "{hosts:?}");
    w.key("Right");
    w.until(|u| u["sidebar"]["llm_find"]["host"] == "gpu-box");
    assert!(!desk.folder.join("ssh_calls.log").exists(), "choosing a host does not call it");
    w.key("Return");
    let done = done_find(&w);
    let rows: Vec<&str> = done["rows"].as_array().unwrap().iter().map(|r| r.as_str().unwrap()).collect();
    assert!(rows.iter().any(|r| r.contains("remote-llama")) && done["message"].as_str().unwrap().contains("1 server found"), "{done}");

    w.key("Right");
    w.until(|u| u["sidebar"]["llm_find"]["host"] == "offline-box" && u["sidebar"]["llm_find"]["state"] == "idle");
    w.key("Return");
    let failed = w.when(|u| {
        let x = &u["sidebar"]["llm_find"];
        (x["state"] == "failed").then(|| x.clone())
    });
    assert!(failed["message"].as_str().unwrap().contains("could not be reached over ssh"), "{failed}");
}

//! M12-P03: full Local LLM discovery flow in one window on fake servers, fake ssh, and private Xvfb (`llm.discover` dialog + CLI + politeness invariant).

use super::llm_dialog_follow_up::{done_find, open_find, start_sidebar};
use super::table;
use lico_stage::model_server::{keyed_server, ollama_tags, openai_models, processes_at, Manner, ModelServer, Process, Route, Routes, Socket};
use lico_stage::{claude_args, Computers, Desk};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

fn normalised_endpoints(eps: &Value) -> Vec<Value> {
    eps.as_array()
        .unwrap()
        .iter()
        .map(|e| {
            let mut m = e.as_object().unwrap().clone();
            m.remove("probe_ms");
            Value::Object(m)
        })
        .collect()
}

#[test]
fn find_servers_here_and_on_an_ssh_host_from_the_dialog_and_the_command_and_probe_nothing_else() {
    let desk = Desk::new();
    let llama = ModelServer::new(openai_models(&["qwen-small", "tiny-llama"]));
    let ollama = ModelServer::new(ollama_tags(&["llama3:8b", "mistral:7b"]));
    let keyed = ModelServer::new(keyed_server());
    let banner = ModelServer::on("127.0.0.1", Manner::Banner, Routes::new());
    let page = ModelServer::new(Routes::from([("/".into(), Route::text("200 OK", "text/html", "<html>"))]));
    let others = ModelServer::new(openai_models(&["someone-elses"]));
    let remote = ModelServer::new(openai_models(&["remote-llama"]));
    let all_http = [&llama, &ollama, &keyed, &page, &others, &remote];
    let everything = [&llama, &ollama, &keyed, &banner, &page, &others, &remote];

    let computers = Computers::new(&desk.folder, &["gpu-box", "offline-box"], &["gpu-box"]);
    let proc_root = desk.folder.join("fake_proc");
    let local_servers = [&llama, &ollama, &keyed, &banner, &page];
    let mut sockets: Vec<Socket> = local_servers.iter().enumerate().map(|(i, s)| Socket::listens("127.0.0.1", s.port, 10 + i as u64)).collect();
    sockets.push(Socket::listens("127.0.0.1", others.port, 99));
    processes_at(&proc_root, &sockets, &[Process { pid: 7, name: "local-server", sockets: (10..10 + local_servers.len() as u64).collect(), readable: true }]);
    table(&proc_root.join("gpu-box"), "127.0.0.1", &[&remote]);

    let mut args = claude_args(&desk.folder);
    args.extend(["--llm-proc-root".into(), proc_root.into(), "--log-dir".into(), desk.folder.join("logs").into()]);
    args.extend(computers.args());
    desk.host(0, &args);
    {
        let w = desk.open();
        start_sidebar(&w);

        // 1. the menu opens the dialog; nothing is looked at until Enter
        let d = open_find(&w);
        assert!(d["state"] == "idle" && d["host"].is_null(), "{d}");
        std::thread::sleep(Duration::from_secs(1));
        assert!(everything.iter().all(|s| s.connections() == 0) && computers.calls().is_empty());

        // 2. this machine: the servers, where they listen, what they want; the other user's socket is not touched
        w.key("Return");
        let done = done_find(&w);
        let found: BTreeMap<u16, Value> = done["endpoints"].as_array().unwrap().iter().map(|e| (e["port"].as_u64().unwrap() as u16, e.clone())).collect();
        let e_llama = &found[&llama.port];
        assert!(
            e_llama["kind"] == "openai" && e_llama["models"] == json!(["qwen-small", "tiny-llama"]) && e_llama["bind"] == "loopback" && e_llama["process"] == "local-server",
            "{e_llama}"
        );
        assert!(found[&ollama.port]["kind"] == "ollama" && found[&keyed.port]["auth"] == "key_needed");
        assert!(found[&banner.port]["kind"] == "not-http" && found[&page.port]["kind"] == "http-other");
        assert!(done["message"].as_str().unwrap().contains("3 servers found; 2 other ports did not answer like one"), "{}", done["message"]);
        assert!(others.connections() == 0 && done["rows"].as_array().unwrap().len() == 3);

        // 3. the command and the socket agree with the dialog
        let cli_out = desk.cli(&["llm", "discover"]);
        assert_eq!(cli_out.status.code(), Some(0));
        let via_cli: Value = serde_json::from_slice(&cli_out.stdout).unwrap();
        assert_eq!(normalised_endpoints(&via_cli["endpoints"]), normalised_endpoints(&done["endpoints"]));

        // 4. all users' ports are an explicit step
        w.key("a");
        w.until(|u| u["sidebar"]["llm_find"]["all_users"] == true);
        w.key("Return");
        w.until(|u| {
            let x = &u["sidebar"]["llm_find"];
            x["state"] == "done" && x["message"].as_str().is_some_and(|m| m.contains("4 servers found"))
        });

        // 5. an ssh host: chosen, not called until Enter, its servers say where they listen
        w.key("Right");
        w.until(|u| u["sidebar"]["llm_find"]["host"] == "gpu-box" && u["sidebar"]["llm_find"]["state"] == "idle");
        assert!(computers.calls().is_empty(), "choosing a host does not call it");
        w.key("Return");
        let remote_done = done_find(&w);
        let r_eps = remote_done["endpoints"].as_array().unwrap();
        assert!(r_eps.len() == 1 && r_eps[0]["kind"] == "openai" && r_eps[0]["bind"] == "loopback" && r_eps[0]["models"] == json!(["remote-llama"]), "{remote_done}");
        let cli_remote = desk.cli(&["llm", "discover", "--ssh-host", "gpu-box", "--all-users"]);
        assert_eq!(cli_remote.status.code(), Some(0));
        let via_remote: Value = serde_json::from_slice(&cli_remote.stdout).unwrap();
        assert!(via_remote["host"] == "gpu-box" && via_remote["source"] == "remote_script" && via_remote["scope"] == "all_users", "{via_remote}");

        // 6. an unreachable host is a sentence, and the dialog closes with Esc
        w.key("Right");
        w.until(|u| u["sidebar"]["llm_find"]["host"] == "offline-box");
        w.key("Return");
        let failed = w.when(|u| {
            let x = &u["sidebar"]["llm_find"];
            (x["state"] == "failed").then(|| x.clone())
        });
        assert!(failed["message"].as_str().unwrap().contains("could not be reached over ssh"), "{failed}");
        w.key("Escape");
        w.until(|u| u["sidebar"]["llm_find"].is_null());
        desk.conn().ok(json!({"op": "status"}));
    }

    // 7. what every fake server was ever sent: the two GETs as HTTP/1.0, nothing more
    for s in all_http {
        s.was_asked_politely();
    }
    assert!(banner.connections() > 0 && banner.got().iter().all(|g| g.raw.is_empty()), "a server that speaks first was sent nothing");
    let called: BTreeSet<String> = computers.calls().into_iter().collect();
    assert_eq!(called, BTreeSet::from(["gpu-box".to_string(), "offline-box".to_string()]));
}

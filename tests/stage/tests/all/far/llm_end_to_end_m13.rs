//! M13-P04: full discovery dialog as M13 left it (folding, `via ssh`, CLI parity, cache + Refresh, long SSH alias wrapped & cached, politeness invariant).

use super::llm_dialog_follow_up::{done_find, find_ui, open_find, start_sidebar};
use super::table;
use lico_stage::model_server::{keyed_server, ollama_tags, openai_models, processes_at, Manner, ModelServer, Process, Route, Routes, Socket};
use lico_stage::{centre, claude_args, wait_until, Computers, Desk};
use serde_json::Value;
use std::collections::BTreeSet;
use std::time::Duration;

fn server_ports(eps: &Value) -> BTreeSet<u64> {
    eps.as_array()
        .unwrap()
        .iter()
        .filter(|e| matches!(e["kind"].as_str(), Some("openai" | "ollama")))
        .map(|e| e["port"].as_u64().unwrap())
        .collect()
}

#[test]
fn the_dialog_keeps_folds_and_refreshes_and_the_command_agrees_with_it() {
    let alias = format!("gpu-workstation-{}end", "very-long-host-alias-".repeat(3));
    let remote_ids: Vec<String> = (0..3).map(|n| format!("org/Very-Long-Model-Name-{n}-{}", "x".repeat(50))).collect();
    let remote_refs: Vec<&str> = remote_ids.iter().map(String::as_str).collect();

    let desk = Desk::new();
    let llama = ModelServer::new(openai_models(&["qwen-small", "tiny-llama"]));
    let ollama = ModelServer::new(ollama_tags(&["llama3:8b"]));
    let forward = ModelServer::new(openai_models(&["forwarded"]));
    let empty = ModelServer::new(openai_models(&[]));
    let keyed = ModelServer::new(keyed_server());
    let banner = ModelServer::on("127.0.0.1", Manner::Banner, Routes::new());
    let page = ModelServer::new(Routes::from([("/".into(), Route::text("200 OK", "text/html", "<html>"))]));
    let remote = ModelServer::new(openai_models(&remote_refs));
    let local_all = [&llama, &ollama, &forward, &empty, &keyed, &banner, &page];
    let everything = [&llama, &ollama, &forward, &empty, &keyed, &banner, &page, &remote];
    let all_http = [&llama, &ollama, &forward, &empty, &keyed, &page, &remote];

    let computers = Computers::new(&desk.folder, &["gpu-box", "offline-box", &alias], &["gpu-box", &alias]);
    let proc_root = desk.folder.join("fake_proc");
    let sockets: Vec<Socket> = local_all.iter().enumerate().map(|(i, s)| Socket::listens("127.0.0.1", s.port, 10 + i as u64)).collect();
    let procs = [
        Process { pid: 7, name: "llama-server", sockets: vec![10], readable: true },
        Process { pid: 8, name: "ollama", sockets: vec![11], readable: true },
        Process { pid: 9, name: "ssh", sockets: vec![12], readable: true },
        Process { pid: 10, name: "python", sockets: vec![13], readable: true },
        Process { pid: 11, name: "keyed-server", sockets: vec![14], readable: true },
        Process { pid: 12, name: "sshd-like", sockets: vec![15], readable: true },
        Process { pid: 13, name: "web", sockets: vec![16], readable: true },
    ];
    processes_at(&proc_root, &sockets, &procs);
    table(&proc_root.join(&alias), "127.0.0.1", &[&remote]);

    let mut args = claude_args(&desk.folder);
    args.extend(["--llm-proc-root".into(), proc_root.into(), "--log-dir".into(), desk.folder.join("logs").into()]);
    args.extend(computers.args());
    desk.host(0, &args);
    {
        let w = desk.open();
        start_sidebar(&w);
        let touched = || -> usize { everything.iter().map(|s| s.connections()).sum() };

        // 1. nothing before Enter; then the servers, the fold, `via ssh`
        open_find(&w);
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(touched(), 0);
        w.key("Return");
        let done = done_find(&w);
        let flags: Vec<bool> = done["items"].as_array().unwrap().iter().map(|i| i["folded"].as_bool().unwrap()).collect();
        assert_eq!(flags, [false, false, false, false]);
        let rows: Vec<&str> = done["rows"].as_array().unwrap().iter().map(|r| r.as_str().unwrap()).collect();
        assert!(rows.iter().any(|r| r.contains("via ssh") && r.contains("forwarded")) && rows.iter().any(|r| r.contains("key needed")), "{rows:?}");
        assert!(done["folded"]["count"] == 1 && done["folded"]["label"].as_str().unwrap().contains("1 more server answered but list no model"), "{}", done["folded"]);
        assert!(done["cached"] == false && done["scan_label"] == "Refresh", "{done}");

        // 2. the command gives the same servers as the dialog
        let cli_out = desk.cli(&["llm", "discover"]);
        assert_eq!(cli_out.status.code(), Some(0));
        let via_cli: Value = serde_json::from_slice(&cli_out.stdout).unwrap();
        let ports = server_ports(&via_cli["endpoints"]);
        assert!(ports == server_ports(&done["endpoints"]) && ports.len() == 5, "{ports:?}");

        // 3. closed and opened again: the kept result, no scan; the fold opens on a click; Refresh scans again
        w.key("Escape");
        w.until(|u| u["sidebar"]["llm_find"].is_null());
        let after_first = touched();
        let again = open_find(&w);
        assert!(again["state"] == "done" && again["cached"] == true && again["found"].as_str().is_some_and(|s| !s.is_empty()), "{again}");
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(touched(), after_first);
        let more_rect = w.when(|u| Some(u["sidebar"]["llm_find"]["rects"]["more"].clone()).filter(Value::is_array));
        w.click(centre(&more_rect));
        let opened = w.when(|u| {
            let x = &u["sidebar"]["llm_find"];
            (x["folded"]["open"] == true).then(|| x.clone())
        });
        let items = opened["items"].as_array().unwrap();
        assert!(items.len() == 5 && items.last().unwrap()["folded"] == true);
        let scan_rect = w.when(|u| Some(u["sidebar"]["llm_find"]["rects"]["scan"].clone()).filter(Value::is_array));
        w.click(centre(&scan_rect));
        wait_until(|| touched() > after_first);
        let fresh = w.when(|u| {
            let x = &u["sidebar"]["llm_find"];
            (x["state"] == "done" && x["cached"] == false).then(|| x.clone())
        });
        assert!(fresh["folded"]["open"] == false && fresh["items"].as_array().unwrap().len() == 4, "{fresh}");

        // 4. an ssh host with a very long name: looked at once, then shown from memory when it is chosen again
        let n_hosts = fresh["hosts"].as_array().unwrap().len();
        for _ in 0..n_hosts {
            if find_ui(&w)["host"] == alias {
                break;
            }
            w.key("Right");
        }
        assert!(find_ui(&w)["state"] == "idle" && computers.calls().is_empty());
        w.key("Return");
        let far = done_find(&w);
        let detail_joined: String = far["detail"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect::<String>().replace(' ', "");
        let place_joined: String = far["place_lines"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect::<String>().replace(' ', "");
        assert!(far["items"][0]["clipped"] == true && detail_joined.matches("Very-Long-Model-Name-").count() == 3, "{detail_joined}");
        assert!(place_joined.contains(&alias), "{place_joined}");

        w.key("Left");
        w.until(|u| u["sidebar"]["llm_find"]["host"] != alias);
        w.key("Right");
        let back = w.when(|u| {
            let x = &u["sidebar"]["llm_find"];
            (x["host"] == alias && x["state"] == "done").then(|| x.clone())
        });
        assert_eq!(back["cached"], true);
        assert_eq!(computers.calls(), [alias.as_str(); 3], "the host was asked once: the question, the helper program, the question again");
        w.key("Escape");
        w.until(|u| u["sidebar"]["llm_find"].is_null());
    }

    // 5. what every fake server was ever sent: the two GETs as HTTP/1.0, nothing more
    for s in all_http {
        s.was_asked_politely();
    }
    assert!(banner.connections() > 0 && banner.got().iter().all(|g| g.raw.is_empty()), "a server that speaks first was sent nothing");
}

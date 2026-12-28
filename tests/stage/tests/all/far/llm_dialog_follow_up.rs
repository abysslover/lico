//! M13-P02 in the window: cached results with age, Refresh, folding servers with no models, `via ssh`, two-line wrapped rows and full detail area.

use super::table;
use lico_stage::menus::SESSION;
use lico_stage::model_server::{ollama_tags, openai_models, processes_at, ModelServer, Process, Socket};
use lico_stage::{centre, claude_args, wait_until, Computers, Desk, Window};
use serde_json::Value;
use std::time::Duration;

pub(super) fn start_sidebar(w: &Window) {
    w.send("load");
    w.until(|u| u["sidebar"]["shown"] == true);
}

pub(super) fn find_ui(w: &Window) -> Value {
    w.ui()["sidebar"]["llm_find"].clone()
}

pub(super) fn open_find(w: &Window) -> Value {
    let item = w.menu_entry(SESSION, "Find Local LLM servers...");
    w.click(centre(&item["rect"]));
    w.when(|u| Some(u["sidebar"]["llm_find"].clone()).filter(|d| d["open"] == true))
}

pub(super) fn done_find(w: &Window) -> Value {
    w.when(|u| Some(u["sidebar"]["llm_find"].clone()).filter(|d| d["state"] == "done"))
}

fn rows_of(d: &Value) -> Vec<&str> {
    d["rows"].as_array().unwrap().iter().map(|r| r.as_str().unwrap()).collect()
}

fn folded_flags(d: &Value) -> Vec<bool> {
    d["items"].as_array().unwrap().iter().map(|i| i["folded"].as_bool().unwrap()).collect()
}

#[test]
fn the_last_result_is_kept_with_its_age_shown_again_without_a_scan_and_scanned_again_on_refresh() {
    let desk = Desk::new();
    let s1 = ModelServer::new(openai_models(&["tiny-llama"]));
    let s2 = ModelServer::new(ollama_tags(&["llama3:8b"]));
    let proc_root = desk.folder.join("fake_proc");
    processes_at(
        &proc_root,
        &[Socket::listens("127.0.0.1", s1.port, 10), Socket::listens("127.0.0.1", s2.port, 11)],
        &[Process { pid: 7, name: "server-process", sockets: vec![10, 11], readable: true }],
    );
    let mut args = claude_args(&desk.folder);
    args.extend(["--llm-proc-root".into(), proc_root.into(), "--log-dir".into(), desk.folder.join("logs").into()]);
    desk.host(0, &args);
    let w = desk.open();
    start_sidebar(&w);

    let idle = open_find(&w);
    assert!(idle["state"] == "idle" && idle["cached"] == false && idle["scan_label"] == "Scan", "{idle}");
    w.key("Return");
    let first = done_find(&w);
    assert!(first["cached"] == false && first["scan_label"] == "Refresh" && first["found"].as_str().is_some_and(|s| !s.is_empty()), "{first}");
    let scans = s1.connections() + s2.connections();
    assert!(scans > 0);

    w.key("Escape");
    w.until(|u| u["sidebar"]["llm_find"].is_null());
    std::thread::sleep(Duration::from_millis(2200));
    let again = open_find(&w);
    let found_str = again["found"].as_str().unwrap();
    assert!(again["state"] == "done" && again["cached"] == true && again["age_s"].as_u64() >= Some(2), "{again}");
    assert!(found_str.contains("ago") || found_str.contains("just now"), "{found_str}");
    std::thread::sleep(Duration::from_millis(800));
    assert_eq!(s1.connections() + s2.connections(), scans, "reopening shows cached result and scans nothing");
    assert!(rows_of(&again).iter().any(|r| r.contains("tiny-llama")), "{again}");

    w.key("a");
    w.until(|u| u["sidebar"]["llm_find"]["all_users"] == true && u["sidebar"]["llm_find"]["state"] == "idle");
    w.key("a");
    let back = w.when(|u| {
        let d = &u["sidebar"]["llm_find"];
        (d["all_users"] == false && d["state"] == "done").then(|| d.clone())
    });
    assert_eq!(back["cached"], true);

    w.key("Return");
    wait_until(|| s1.connections() + s2.connections() > scans);
    let fresh = w.when(|u| {
        let d = &u["sidebar"]["llm_find"];
        (d["state"] == "done" && d["cached"] == false).then(|| d.clone())
    });
    assert!(fresh["age_s"].as_u64().is_some_and(|age| age <= 2), "{fresh}");
    let n = s1.connections() + s2.connections();
    w.click(centre(&w.settled()["sidebar"]["llm_find"]["rects"]["scan"]));
    wait_until(|| s1.connections() + s2.connections() > n);
}

#[test]
fn servers_that_list_no_model_are_folded_behind_one_line_and_a_row_owned_by_ssh_says_so_and_is_never_hidden_by_that_name() {
    let desk = Desk::new();
    let with_models = ModelServer::new(openai_models(&["tiny-llama", "qwen-small"]));
    let ssh_with_models = ModelServer::new(openai_models(&["forwarded-model"]));
    let empty_a = ModelServer::new(openai_models(&[]));
    let empty_b = ModelServer::new(ollama_tags(&[]));
    let proc_root = desk.folder.join("fake_proc");
    processes_at(
        &proc_root,
        &[
            Socket::listens("127.0.0.1", with_models.port, 10),
            Socket::listens("127.0.0.1", ssh_with_models.port, 11),
            Socket::listens("127.0.0.1", empty_a.port, 12),
            Socket::listens("127.0.0.1", empty_b.port, 13),
        ],
        &[
            Process { pid: 7, name: "python", sockets: vec![10], readable: true },
            Process { pid: 8, name: "ssh", sockets: vec![11], readable: true },
            Process { pid: 9, name: "mcp-server", sockets: vec![12], readable: true },
            Process { pid: 10, name: "ssh", sockets: vec![13], readable: true },
        ],
    );
    let mut args = claude_args(&desk.folder);
    args.extend(["--llm-proc-root".into(), proc_root.into(), "--log-dir".into(), desk.folder.join("logs").into()]);
    desk.host(0, &args);
    let w = desk.open();
    start_sidebar(&w);

    open_find(&w);
    w.key("Return");
    let d = done_find(&w);
    assert!(d["message"].as_str().unwrap().contains("4 servers found"), "{}", d["message"]);
    assert_eq!(folded_flags(&d), [false, false]);
    let rows = rows_of(&d);
    assert!(rows.iter().any(|r| r.contains("tiny-llama")) && rows.iter().any(|r| r.contains("forwarded-model") && r.contains("via ssh")), "{rows:?}");
    assert!(
        d["folded"]["count"] == 2
            && d["folded"]["open"] == false
            && d["folded"]["label"].as_str().unwrap().contains("2 more servers answered but list no model"),
        "{}",
        d["folded"]
    );
    let note = d["note"].as_str().unwrap();
    assert!(note.contains("lists no model") && note.contains("nothing can be run on it yet"), "{note}");

    let more_rect = w.when(|u| Some(u["sidebar"]["llm_find"]["rects"]["more"].clone()).filter(Value::is_array));
    w.click(centre(&more_rect));
    let opened = w.when(|u| {
        let x = &u["sidebar"]["llm_find"];
        (x["folded"]["open"] == true).then(|| x.clone())
    });
    assert_eq!(folded_flags(&opened), [false, false, true, true]);
    assert!(rows_of(&opened).iter().any(|r| r.contains("via ssh") && r.contains("no model listed")));

    w.key("f");
    let closed = w.when(|u| {
        let x = &u["sidebar"]["llm_find"];
        (x["folded"]["open"] == false).then(|| x.clone())
    });
    assert_eq!(closed["items"].as_array().unwrap().len(), 2);
}

#[test]
fn long_rows_of_an_ssh_host_are_read_in_two_lines_and_a_detail_area_and_the_host_name_is_wrapped_not_cut() {
    let alias = format!("gpu-workstation-{}end", "very-long-host-alias-".repeat(3));
    assert!(alias.len() >= 70);
    let ids: Vec<String> = (0..3).map(|n| format!("org-name/Some-Very-Long-Model-Name-{n}-instruct-q4_k_m-{}", "x".repeat(30))).collect();
    let id_refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let desk = Desk::new();
    let server = ModelServer::new(openai_models(&id_refs));
    let computers = Computers::new(&desk.folder, &["gpu-box", "offline-box", &alias], &["gpu-box", &alias]);
    let proc_root = desk.folder.join("fake_proc");
    table(&proc_root, "127.0.0.1", &[]);
    table(&proc_root.join(&alias), "127.0.0.1", &[&server]);
    let mut args = claude_args(&desk.folder);
    args.extend(["--llm-proc-root".into(), proc_root.into(), "--log-dir".into(), desk.folder.join("logs").into()]);
    args.extend(computers.args());
    desk.host(0, &args);
    let w = desk.open();
    start_sidebar(&w);

    let d = open_find(&w);
    let n_hosts = d["hosts"].as_array().unwrap().len();
    for _ in 0..n_hosts {
        if find_ui(&w)["host"] == alias {
            break;
        }
        w.key("Right");
    }
    assert_eq!(find_ui(&w)["host"], alias);
    w.key("Return");
    let done = done_find(&w);
    let place_lines: Vec<&str> = done["place_lines"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect();
    let place_joined: String = place_lines.concat().replace(' ', "");
    assert!(place_joined.ends_with(&alias) && place_lines.len() >= 2, "{place_lines:?}");
    let items = done["items"].as_array().unwrap();
    assert!(items.len() == 1 && done["selected"] == 0, "{done}");
    let item = &items[0];
    let item_lines: Vec<&str> = item["lines"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect();
    let cols = done["cols"].as_u64().unwrap() as usize;
    assert!(item_lines.len() == 2 && item["clipped"] == true, "{item}");
    assert!(item_lines.iter().all(|l| l.chars().count() <= cols), "cols={cols} lines={item_lines:?}");
    let detail_joined: String = done["detail"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect::<String>().replace(' ', "");
    assert!(ids.iter().all(|id| detail_joined.contains(id)), "{detail_joined}");
    assert!(detail_joined.contains(&alias) || place_joined.contains(&alias));
}

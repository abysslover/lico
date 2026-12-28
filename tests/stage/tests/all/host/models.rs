//! The search for model servers of this machine and of another computer (`llm.discover`). The host reads a table of processes the test wrote around its own servers, so nothing real is listed or
//! asked. A server may be asked two questions and nothing else, and one that speaks first is sent nothing.

use lico_stage::model_server::{keyed_server, ollama_tags, openai_models, processes_at, ClosedPort, Manner, ModelServer, Process, Route, Routes, Socket};
use lico_stage::{host, http, protocol, wait_for, Computers, Folder, Host, Start};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::{Duration, Instant};

const HOME: &str = "127.0.0.1";

fn manners(manner: Manner, count: usize) -> Vec<ModelServer> {
    (0..count).map(|_| ModelServer::on(HOME, manner, Routes::new())).collect()
}

fn page() -> ModelServer {
    ModelServer::new(Routes::from([("/".into(), Route::text("200 OK", "text/html", "<html>hello</html>"))]))
}

/// A table at `root` in which one process called `name` holds the servers at these addresses.
fn table(root: &Path, name: &'static str, servers: &[(&'static str, u16)]) {
    let sockets: Vec<_> = servers.iter().zip(1000..).map(|((address, port), inode)| Socket::listens(address, *port, inode)).collect();
    let held = sockets.iter().map(|s| s.inode).collect();
    processes_at(root, &sockets, &[Process { pid: 4242, name, sockets: held, readable: true }]);
}

fn at_home<'a>(servers: impl IntoIterator<Item = &'a ModelServer>) -> Vec<(&'static str, u16)> {
    servers.into_iter().map(|server| (HOME, server.port)).collect()
}

fn searching(folder: &Folder) -> Start {
    Start::default().arg("--llm-proc-root").arg(folder.join("processes"))
}

fn search(host: &Host) -> Value {
    host.conn().ok(json!({"op": "llm.discover"}))
}

fn found(said: &Value) -> BTreeMap<u16, Value> {
    said["endpoints"].as_array().unwrap().iter().map(|e| (e["port"].as_u64().unwrap() as u16, e.clone())).collect()
}

/// An answer without what differs from one search to the next.
fn timeless(mut said: Value) -> Value {
    for name in ["elapsed_ms", "v", "id"] {
        said.as_object_mut().unwrap().remove(name);
    }
    for endpoint in said["endpoints"].as_array_mut().unwrap() {
        endpoint.as_object_mut().unwrap().remove("probe_ms");
    }
    said
}

fn kinds(said: &Value) -> BTreeMap<String, usize> {
    let mut kinds = BTreeMap::new();
    found(said).values().for_each(|e| *kinds.entry(e["kind"].as_str().unwrap().to_string()).or_default() += 1);
    kinds
}

fn printed(host: &Host, args: &[&str]) -> Value {
    serde_json::from_slice(&host.cli(args).stdout).unwrap_or_else(|cause| panic!("{args:?}: {cause}"))
}

#[test]
fn every_kind_of_server_is_told_apart_and_asked_politely() {
    let folder = Folder::new();
    let elsewhere = ModelServer::new(openai_models(&["tiny-llama"])); // a redirect must never lead here
    let (openai, ollama) = (ModelServer::new(openai_models(&["tiny-llama", "qwen-small"])), ModelServer::new(ollama_tags(&["llama3:8b", "mistral:7b"])));
    let (keyed, html, redirect) = (ModelServer::new(keyed_server()), page(), ModelServer::new(Routes::new()));
    let mut away = Route::text("302 Found", "text/plain", "");
    away.headers.push(("Location".into(), format!("http://127.0.0.1:{}/v1/models", elsewhere.port)));
    redirect.answers("/v1/models", away);
    let (banner, closer) = (ModelServer::on(HOME, Manner::Banner, Routes::new()), ModelServer::on(HOME, Manner::Closes, Routes::new()));
    // about 80 KiB of names: more than a search reads
    let names: Vec<String> = (0..1500).map(|n| format!("model-{n:04}-{}", "x".repeat(40))).collect();
    let big = ModelServer::new(openai_models(&names.iter().map(String::as_str).collect::<Vec<_>>()));
    let all = [&openai, &ollama, &keyed, &html, &redirect, &big, &banner, &closer];
    table(&folder.join("processes"), "ollama-fake", &at_home(all));
    let host = host(&folder, searching(&folder));
    assert_eq!(protocol::request(&json!({"op": "llm.discover"})), [""; 0]);
    let said = search(&host);
    assert_eq!(protocol::reply("llm.discover", &said), [""; 0]);
    assert!(said["host"].is_null() && said["os"] == "linux" && said["scope"] == "same_user" && said["supported"] == true, "{said}");
    assert!(said["listening"] == 8 && said["probed"] == 8 && said["skipped"] == 0, "{said}");
    let found = found(&said);
    let of = |server: &ModelServer| &found[&server.port];

    let one = of(&openai);
    assert!(one["kind"] == "openai" && one["auth"] == "none_needed" && one["models"] == json!(["tiny-llama", "qwen-small"]) && one["models_total"] == 2, "{one}");
    assert!(one["bind"] == "loopback" && one["address"] == HOME && one["process"] == "ollama-fake", "{one}");
    let one = of(&ollama);
    assert!(one["kind"] == "ollama" && one["auth"] == "none_needed" && one["models"] == json!(["llama3:8b", "mistral:7b"]), "{one}");
    assert!(one["apis"].to_string().contains("ollama"), "{one}");
    assert!(of(&keyed)["kind"] == "openai" && of(&keyed)["auth"] == "key_needed", "{}", of(&keyed));
    assert_eq!(of(&html)["kind"], "http-other");
    assert_eq!(of(&redirect)["kind"], "http-other", "a redirect is an answer, not a road");
    assert!(of(&banner)["kind"] == "not-http" && of(&closer)["kind"] == "not-http");
    let one = of(&big);
    assert!(one["kind"] == "openai" && one["models_truncated"] == true && one["models"].as_array().unwrap().len() == 50, "{}", one["kind"]);
    assert!(one["models_total"].as_u64() > Some(50));

    assert!(elsewhere.got().is_empty() && elsewhere.connections() == 0, "the redirect was followed");
    assert!(banner.got().iter().all(|got| got.raw.is_empty()), "a server that speaks first was sent something");
    for server in [&openai, &ollama, &keyed, &html, &redirect, &big] {
        server.was_asked_politely();
        let asked: BTreeSet<String> = server.got().into_iter().map(|got| got.path).collect();
        assert!(asked.iter().eq(["/api/tags", "/v1/models"]), "{asked:?}");
    }
}

#[test]
fn a_socket_of_another_person_is_asked_only_when_all_are_wanted() {
    let folder = Folder::new();
    let named = |name| ModelServer::new(openai_models(&[name]));
    let (mine, foreign, unreadable) = (named("mine"), named("foreign"), named("unreadable"));
    let wild = ModelServer::on("0.0.0.0", Manner::Http, openai_models(&["wild"]));
    let sockets = [
        Socket::listens(HOME, mine.port, 11),
        Socket::listens(HOME, foreign.port, 22),    // nobody of this person holds it
        Socket::listens(HOME, unreadable.port, 33), // held by a process whose descriptors cannot be read
        Socket::listens("0.0.0.0", wild.port, 44),
        Socket { state: "01", ..Socket::listens(HOME, 1, 55) }, // it does not listen
    ];
    let own = Process { pid: 100, name: "llama-server", sockets: vec![11, 44], readable: true };
    processes_at(&folder.join("processes"), &sockets, &[own, Process { pid: 200, name: "someone-else", sockets: vec![33], readable: false }]);
    let host = host(&folder, searching(&folder));
    let own = found(&search(&host));
    assert_eq!(own.keys().copied().collect::<BTreeSet<_>>(), BTreeSet::from([mine.port, wild.port]));
    assert!(own[&wild.port]["bind"] == "all" && own[&mine.port]["process"] == "llama-server", "{own:?}");
    assert!(foreign.connections() == 0 && unreadable.connections() == 0, "a socket of another person was asked");
    let mut conn = host.conn();
    let everyone = conn.ok(json!({"op": "llm.discover", "all_users": true}));
    assert!(everyone["scope"] == "all_users" && everyone["listening"] == 4, "{everyone}");
    let all = found(&everyone);
    assert_eq!(all.keys().copied().collect::<BTreeSet<_>>(), BTreeSet::from([mine.port, foreign.port, unreadable.port, wild.port]));
    assert!(all[&foreign.port]["process"].is_null() && all[&foreign.port]["models"] == json!(["foreign"]), "{all:?}");
    assert_eq!(conn.refused(json!({"op": "llm.discover", "all_users": "yes"})), "bad_request");
    assert_eq!(conn.refused(json!({"op": "llm.discover", "ssh_host": "bad host!"})), "bad_request");
}

#[test]
fn a_search_is_bounded_in_ports_and_in_time() {
    let folder = Folder::new();
    let (silent, closers) = (ModelServer::on(HOME, Manner::Silent(Duration::from_secs(8)), Routes::new()), manners(Manner::Closes, 70));
    table(&folder.join("processes"), "many", &at_home(closers.iter().chain([&silent])));
    let host = host(&folder, searching(&folder));
    let start = Instant::now();
    let said = search(&host);
    assert!(said["listening"] == 71 && said["probed"] == 64 && said["skipped"] == 7, "{said}");
    assert!(start.elapsed() < Duration::from_millis(8500) && said["elapsed_ms"].as_f64() < Some(8500.0), "{:?} {}", start.elapsed(), said["elapsed_ms"]);
}

#[test]
fn a_server_that_never_answers_is_unknown_within_the_time_of_one_question() {
    let folder = Folder::new();
    let silent = ModelServer::on(HOME, Manner::Silent(Duration::from_secs(8)), Routes::new());
    table(&folder.join("processes"), "quiet", &at_home([&silent]));
    let said = search(&host(&folder, searching(&folder)));
    assert!(found(&said)[&silent.port]["kind"] == "unknown" && said["elapsed_ms"].as_f64() < Some(4000.0), "{said}");
}

#[test]
fn the_command_the_socket_and_the_http_route_give_the_same_answer() {
    let folder = Folder::new();
    let server = ModelServer::new(openai_models(&["one"]));
    table(&folder.join("processes"), "srv", &at_home([&server]));
    let key = folder.join("http.token");
    let host = host(&folder, searching(&folder).args(["--http-port", "auto", "--http-token-file"]).arg(&key));
    let token = wait_for(|| std::fs::read_to_string(&key).ok().filter(|t| !t.is_empty()));
    let by_socket = timeless(search(&host));
    assert_eq!(timeless(printed(&host, &["llm", "discover"])), by_socket);
    let (status, by_http) = http::api(host.http_port.expect("a port"), token.trim(), "POST", "/v1/llm/discover", Some(json!({})));
    assert_eq!((status, timeless(by_http)), (200, by_socket));
    assert_eq!(printed(&host, &["llm", "discover", "--all-users"])["scope"], "all_users");
    assert!(!host.cli(&["llm", "discover", "--bogus"]).status.success());
    let can = printed(&host, &["capabilities"]).to_string();
    assert!(can.contains("llm.discover") && can.contains("/v1/llm/discover"));
}

#[test]
fn a_table_that_cannot_be_read_is_said_and_not_guessed() {
    let folder = Folder::new();
    folder.folder("processes");
    let said = search(&host(&folder, searching(&folder)));
    assert!(said["supported"] == false && said["endpoints"] == json!([]) && said["listening"] == 0 && said["reason"] == "proc_unreadable", "{said}");
    assert_eq!(protocol::reply("llm.discover", &said), [""; 0]);
}

/// M13-P02: a search waits once for the quiet time in which a server may speak first, not once for every eight servers. The bound is far over what this takes on a quiet machine and under the
/// 600 ms the rounds took.
#[test]
fn a_search_of_46_servers_waits_for_the_quiet_time_once_and_keeps_every_bound() {
    let folder = Folder::new();
    let mut answering = vec![ModelServer::new(openai_models(&["tiny-llama", "qwen-small"])), ModelServer::new(openai_models(&["tiny-llama", "qwen-small"]))];
    answering.extend([ModelServer::new(ollama_tags(&["llama3:8b"])), ModelServer::new(keyed_server()), ModelServer::new(openai_models(&[])), ModelServer::new(openai_models(&[]))]);
    answering.extend((0..20).map(|_| page()));
    let (banners, closers) = (manners(Manner::Banner, 8), manners(Manner::Closes, 6));
    let gone: Vec<_> = (0..6).map(|_| ClosedPort::new()).collect(); // listed, and refused when asked
    let mut listed = at_home(answering.iter().chain(&banners).chain(&closers));
    listed.extend(gone.iter().map(|gone| (HOME, gone.port)));
    table(&folder.join("processes"), "fixture", &listed);
    let host = host(&folder, searching(&folder));
    let expected = [("http-other", 20), ("not-http", 14), ("ollama", 1), ("openai", 5), ("unknown", 6)].map(|(kind, count)| (kind.to_string(), count));
    let mut took: Vec<f64> = (0..5)
        .map(|_| {
            let said = search(&host);
            assert!(said["listening"] == 46 && said["probed"] == 46 && said["skipped"] == 0, "{said}");
            assert!(kinds(&said).into_iter().eq(expected.clone()), "{:?}", kinds(&said));
            said["elapsed_ms"].as_f64().unwrap()
        })
        .collect();
    took.sort_by(f64::total_cmp);
    assert!(took[2] < 450.0, "{took:?} ms: the quiet time was waited for more than once");
    answering.iter().for_each(ModelServer::was_asked_politely);
    assert!(banners.iter().all(|server| server.got().iter().all(|got| got.raw.is_empty())), "a server that speaks first was sent something");
}

const COMPUTERS: [&str; 10] = ["gpu-box", "offline-box", "hang-box", "other-box", "closed-box", "slow-box", "flood-box", "bsd-box", "empty-box", "huge-box"];

/// The computers of these tests and a host that reaches them. The table of a computer is `processes/NAME`.
fn far(folder: &Folder, start: impl FnOnce(Start) -> Start) -> (Computers, Host) {
    let there: Vec<_> = COMPUTERS.into_iter().filter(|name| !["offline-box", "hang-box"].contains(name)).collect();
    let computers = Computers::new(folder, &COMPUTERS, &there);
    // another system than the helper program is made for, and a home where nothing can be made a program
    let (other, closed) = (folder.folder("other_system"), folder.folder("no_programs"));
    lico_testkit::stand_in(&other.join("uname"), "#!/bin/sh\n[ \"$1\" = -s ] && echo FreeBSD || echo amd64\n");
    std::os::unix::fs::symlink("/bin/true", closed.join("chmod")).unwrap();
    for (name, first) in [("other-box", other), ("closed-box", closed)] {
        computers.path(name, std::path::Path::new(&format!("{}:/usr/bin:/bin", first.display())));
    }
    computers.says("slow-box", "exec sleep 60");
    computers.says("flood-box", "head -c 300000 /dev/zero | tr '\\0' x");
    let bsd = json!({"host": null, "os": "freebsd", "scope": "same_user", "supported": false, "source": "remote_script", "listening": 0, "probed": 0, "skipped": 0, "elapsed_ms": 1,
                     "endpoints": [], "reason": "os_unknown"});
    computers.says("bsd-box", &format!("echo 'LICO_JSON={bsd}'"));
    let started = start(searching(folder)).arg("--ssh").arg(&computers.ssh).arg("--ssh-config").arg(&computers.config);
    let host = host(folder, started);
    (computers, host)
}

fn search_at(host: &Host, computer: &str) -> Value {
    let mut conn = host.conn();
    conn.patience(Duration::from_secs(20));
    conn.call(json!({"op": "llm.discover", "ssh_host": computer}))
}

#[test]
fn another_computer_gives_the_same_answer_as_this_one_and_says_where_each_server_listens() {
    let folder = Folder::new();
    let [openai, ollama] = [openai_models(&["tiny-llama", "qwen-small"]), ollama_tags(&["llama3:8b"])].map(ModelServer::new);
    let (banner, html) = (ModelServer::on(HOME, Manner::Banner, Routes::new()), page());
    let servers = [(HOME, openai.port), ("0.0.0.0", ollama.port), (HOME, banner.port), (HOME, html.port)];
    for root in [folder.join("processes"), folder.join("processes/gpu-box")] {
        table(&root, "serve", &servers);
    }
    let (computers, host) = far(&folder, |start| start);
    let near = search(&host);
    assert_eq!(protocol::request(&json!({"op": "llm.discover", "ssh_host": "gpu-box"})), [""; 0]);
    let there = search_at(&host, "gpu-box");
    assert_eq!(protocol::reply("llm.discover", &there), [""; 0], "{there}");
    assert!(there["host"] == "gpu-box" && there["source"] == "remote_script" && there["os"] == "linux" && there["scope"] == "same_user" && there["supported"] == true, "{there}");
    let placeless = |said: &Value| {
        let mut said = timeless(said.clone());
        ["host", "source"].iter().for_each(|name| drop(said.as_object_mut().unwrap().remove(*name)));
        said
    };
    assert_eq!(placeless(&there), placeless(&near));
    let found = found(&there);
    assert!(found[&openai.port]["bind"] == "loopback" && found[&ollama.port]["bind"] == "all", "the bind says whether a tunnel is needed: {there}");
    assert!(found[&openai.port]["kind"] == "openai" && found[&ollama.port]["kind"] == "ollama" && found[&banner.port]["kind"] == "not-http", "{there}");
    assert_eq!(computers.calls(), ["gpu-box"; 3], "it is asked, gets the helper program, and is asked again");
    assert!(banner.got().iter().all(|got| got.raw.is_empty()), "a server that speaks first was sent something");
    assert_eq!(timeless(printed(&host, &["llm", "discover", "--ssh-host", "gpu-box"])), timeless(there));
    assert_eq!(printed(&host, &["llm", "discover", "--ssh-host", "gpu-box", "--all-users"])["scope"], "all_users");
    assert_eq!(computers.calls().len(), 5, "the program is there now: one call of ssh for each look");
}

#[test]
fn a_computer_that_fails_ends_soon_with_a_word_for_it() {
    let folder = Folder::new();
    let (_computers, host) = far(&folder, |start| start);
    let expected = [
        ("offline-box", "ssh_unreachable"),
        ("hang-box", "ssh_unreachable"),
        ("nowhere-box", "ssh_unreachable"),
        ("other-box", "remote_unsupported"),
        ("closed-box", "remote_unsupported"),
        ("flood-box", "remote_output_too_large"),
    ];
    for (computer, error) in expected {
        let start = Instant::now();
        let said = search_at(&host, computer);
        assert!(said["ok"] == 0 && said["error"] == error, "{computer}: {said}");
        assert!(start.elapsed() < Duration::from_secs(8), "{computer}");
    }
    let bsd = search_at(&host, "bsd-box");
    assert!(bsd["ok"] == 1 && bsd["supported"] == false && bsd["reason"] == "os_unknown" && bsd["host"] == "bsd-box" && bsd["endpoints"] == json!([]), "{bsd}");
    assert_eq!(protocol::reply("llm.discover", &bsd), [""; 0]);
    let empty = search_at(&host, "empty-box");
    assert!(empty["ok"] == 1 && empty["supported"] == false && empty["reason"] == "proc_unreadable" && empty["host"] == "empty-box", "{empty}");
}

#[test]
fn a_computer_that_outlasts_the_time_is_given_up() {
    let folder = Folder::new();
    let (_computers, host) = far(&folder, |start| start.env("LICO_LLM_SSH_SECS", "3"));
    let start = Instant::now();
    let said = search_at(&host, "slow-box");
    assert!(said["error"] == "remote_timeout" && start.elapsed() < Duration::from_secs(7), "{said} {:?}", start.elapsed());
}

#[test]
fn another_computer_is_searched_within_the_same_bounds() {
    let folder = Folder::new();
    let closers = manners(Manner::Closes, 70);
    table(&folder.join("processes/gpu-box"), "many", &at_home(&closers));
    let (_computers, host) = far(&folder, |start| start);
    let start = Instant::now();
    let said = search_at(&host, "gpu-box");
    assert!(said["listening"] == 70 && said["probed"] == 64 && said["skipped"] == 6, "{said}");
    assert!(start.elapsed() < Duration::from_secs(12), "{:?}", start.elapsed());
}

/// Two more quiet times would be 300 ms more, however busy the machine is; the time itself (a program and ssh start too) says less, and three times as many servers cost a busy machine up to 150 ms.
#[test]
fn another_computer_waits_for_the_quiet_time_once_too() {
    let folder = Folder::new();
    let servers: Vec<_> = (0..48).map(|_| page()).collect();
    let (_computers, host) = far(&folder, |start| start);
    let root = folder.join("processes/gpu-box");
    let mut least = BTreeMap::from([(16, f64::MAX), (48, f64::MAX)]);
    let more = |least: &BTreeMap<usize, f64>| least[&48] - least[&16];
    // in turn, so that both see the same load of the machine; a busy one is measured more often, and a second quiet time stays in the least of any number of them
    for (n, count) in [16, 48].repeat(12).into_iter().enumerate() {
        if n >= 6 && n % 2 == 0 && more(&least) < 250.0 {
            break;
        }
        let _ = std::fs::remove_dir_all(&root);
        table(&root, "serve", &at_home(&servers[..count]));
        let said = search_at(&host, "gpu-box");
        assert!(said["listening"] == count && said["probed"] == count, "{said}");
        assert!(kinds(&said).into_keys().eq(["http-other"]), "{said}");
        let took = least.get_mut(&count).unwrap();
        *took = took.min(said["elapsed_ms"].as_f64().unwrap());
    }
    assert!(more(&least) < 250.0, "{least:?} ms: the quiet time was waited for more than once");
}

//! The host's side of the session kind `local` against the fake server of `lico-llm-fake`, in one process with a host built by hand: a private state folder, no real model, no
//! keyring (a store in memory), no billable turn. The loop is proved on its own in `lico-toolloop` and the session (the record, the window, the key, the end lines, the queue) in
//! `lico-local`; these tests prove what only the host does: the real log and state of a session, the host's own tools and cards, the close, the resume and the purge.

use super::*;
use crate::kept::Settings;
use lico_convo::Convo;
use lico_llm_wire::Message;
use crate::session::Origin;
use lico_llm_fake::*;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

#[derive(Default)]
struct MemKeys(Mutex<HashMap<SocketAddr, String>>);

impl Keys for MemKeys {
    fn get(&self, addr: SocketAddr) -> Option<String> {
        self.0.lock().unwrap().get(&addr).cloned()
    }
}

struct World {
    shared: Arc<Shared>,
    kind: &'static str,
}

fn world(name: &str) -> World {
    crate::seed_for_tests();
    let dir = std::env::temp_dir().join(format!("lico_local_{name}_{}", lico_util::random::random_hex(6)));
    let shared = crate::test_shared::shared(&dir);
    let kind: &'static str = Box::leak(format!("local-{name}").into_boxed_str());
    lico_driver::register(Arc::new(Port::with_kind(Arc::new(MemKeys::default()), kind)));
    World { shared, kind }
}

fn settings(addr: SocketAddr, api: lico_driver::Api, context: u32) -> Settings {
    Settings { model: Some("fake".into()), target: Some(Target { context_tokens: context, ..Target::simple(addr, api, "fake") }), ..Settings::default() }
}

fn create(w: &World, addr: SocketAddr, api: lico_driver::Api, context: u32) -> (String, i64) {
    let reply = crate::new_session::session_create(&w.shared, w.kind, 0, 0, 4096, None, "auto", settings(addr, api, context)).unwrap();
    (reply["session"].as_str().unwrap().to_string(), reply["generation"].as_i64().unwrap())
}

fn say(w: &World, id: &str, generation: i64, request: &str, text: &str) {
    crate::input::send(&w.shared, id, Some(generation), request, text, Origin::Person, None).unwrap();
}

fn busy(w: &World, id: &str) -> bool {
    crate::core::find(&w.shared, id).unwrap().lock().unwrap().busy
}

/// Waits until the session is idle again (the turn ended), at most 10 seconds.
fn wait_idle(w: &World, id: &str) {
    let end = Instant::now() + Duration::from_secs(10);
    while busy(w, id) {
        assert!(Instant::now() < end, "the turn did not end");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn log(w: &World, id: &str) -> Vec<String> {
    let last = crate::core::find(&w.shared, id).unwrap().lock().unwrap().last_seq();
    let reply = crate::readback::history(&w.shared, id, last + 1, 200, &crate::chats_port::HostAccountsPort).unwrap();
    reply["lines"].as_array().unwrap().iter().map(|l| l[1].as_str().unwrap().to_string()).collect()
}

fn record(w: &World, id: &str) -> Vec<Message> {
    Convo::open(&w.shared.cfg.registry_dir.join("local").join(format!("{id}.jsonl"))).unwrap().0.messages().to_vec()
}

fn text(t: &str) -> Piece {
    Piece::Text(t.into())
}

fn sse(pieces: &[Piece]) -> Behaviour {
    Behaviour::Answer(Reply::sse(openai_sse(pieces)))
}

const CHAT: &str = "/v1/chat/completions";

fn chat_reqs(fake: &Fake) -> Vec<Seen> {
    fake.requests().into_iter().filter(|r| r.path == CHAT).collect()
}

fn has(lines: &[String], needle: &str) -> bool {
    lines.iter().any(|l| l.contains(needle))
}

#[test]
fn the_status_names_the_model_of_a_local_session_from_the_start_so_the_window_header_can_show_it() {
    let w = world("model_named");
    let fake = Fake::start(Script::new()).unwrap();
    let (id, _) = create(&w, fake.addr(), lico_driver::Api::OpenAi, 0);
    let status = crate::core::status(&w.shared).unwrap();
    let entry = status["sessions"].as_array().unwrap().iter().find(|e| e["session"] == json!(id)).unwrap();
    assert_eq!((entry["provider"].clone(), entry["model"].clone()), (json!(w.kind), json!("fake")), "{entry}");
}

#[test]
fn a_message_streams_the_answer_into_the_real_log_and_the_model_is_offered_the_hosts_tools_in_its_order() {
    let w = world("stream");
    let fake = Fake::start(Script::new().on("POST", CHAT, sse(&[text("Hello "), text("there\nsecond line"), Piece::Finish("stop".into()), Piece::End]))).unwrap();
    let (id, generation) = create(&w, fake.addr(), lico_driver::Api::OpenAi, 0);
    say(&w, &id, generation, "r1", "hi lico");
    wait_idle(&w, &id);
    let lines = log(&w, &id);
    assert!(has(&lines, "Hello there") && has(&lines, "second line") && has(&lines, "[turn completed]"), "{lines:?}");
    let body: Value = serde_json::from_slice(&chat_reqs(&fake)[0].body).unwrap();
    let names: Vec<&str> = body["tools"].as_array().unwrap().iter().map(|t| t["function"]["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["sessions", "send", "create", "history", "read_handoff", "rename", "clipboard_read", "pane", "llm_endpoints"], "the host's text-only tools, in order, excluding capture/computer and clipboard writing");
}

#[test]
fn a_tool_round_runs_the_hosts_tool_and_the_model_gets_its_result() {
    let w = world("tool");
    let fake = Fake::start(
        Script::new()
            .times(1, "POST", CHAT, sse(&[Piece::Call { id: Some("c1".into()), name: "sessions".into(), args: "{}".into(), split: 2 }, Piece::Finish("tool_calls".into()), Piece::End]))
            .on("POST", CHAT, sse(&[text("two sessions"), Piece::Finish("stop".into()), Piece::End])),
    )
    .unwrap();
    let (id, generation) = create(&w, fake.addr(), lico_driver::Api::OpenAi, 0);
    say(&w, &id, generation, "r1", "what sessions are there");
    wait_idle(&w, &id);
    let lines = log(&w, &id);
    assert!(has(&lines, "[tool sessions] done") && has(&lines, "two sessions") && has(&lines, "[turn completed]"), "{lines:?}");
    let m = record(&w, &id);
    assert_eq!(m.len(), 4);
    assert!(matches!(&m[2], Message::Tool { call_id, name, content } if call_id == "c1" && name == "sessions" && content.contains("sessions")), "{:?}", m[2]);
    let second: Value = serde_json::from_slice(&chat_reqs(&fake)[1].body).unwrap();
    assert_eq!(second["messages"].as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap()).collect::<Vec<_>>(), ["system", "user", "assistant", "tool"]);
}

#[test]
fn a_tool_that_needs_a_card_ends_the_turn_waiting_and_the_decision_message_starts_the_next() {
    let w = world("card");
    crate::notify::ask_the_person(&w.shared);
    let fake = Fake::start(
        Script::new()
            .times(1, "POST", CHAT, sse(&[Piece::Call { id: Some("c1".into()), name: "llm_endpoints".into(), args: "{}".into(), split: 0 }, Piece::Finish("tool_calls".into()), Piece::End]))
            .on("POST", CHAT, sse(&[text("ok, noted"), Piece::Finish("stop".into()), Piece::End])),
    )
    .unwrap();
    let (id, generation) = create(&w, fake.addr(), lico_driver::Api::OpenAi, 0);
    say(&w, &id, generation, "r1", "look for model servers");
    wait_idle(&w, &id);
    let lines = log(&w, &id);
    assert!(has(&lines, "[tool llm_endpoints] waiting for the person") && has(&lines, "[waiting for the person]"), "{lines:?}");
    assert_eq!(chat_reqs(&fake).len(), 1, "the model is not asked again while the person decides");
    assert!(matches!(&record(&w, &id)[2], Message::Tool { content, .. } if content.contains("pending")), "the waiting answer is in the record");
    // the host's message about the decision is an input like any other
    crate::input::send(&w.shared, &id, Some(generation), "n1", "[host] the person allowed llm_endpoints", Origin::Host, None).unwrap();
    wait_idle(&w, &id);
    assert!(has(&log(&w, &id), "ok, noted") && chat_reqs(&fake).len() == 2);
}

#[test]
fn a_failed_turn_is_said_in_the_log_and_the_session_stays_running_and_idle_and_takes_the_next_message() {
    let w = world("gone");
    let fake = Fake::start(Script::new().times(1, "POST", CHAT, Behaviour::Close).on("POST", CHAT, sse(&[text("back again"), Piece::Finish("stop".into()), Piece::End]))).unwrap();
    let (id, generation) = create(&w, fake.addr(), lico_driver::Api::OpenAi, 0);
    say(&w, &id, generation, "r1", "first");
    wait_idle(&w, &id);
    assert!(has(&log(&w, &id), "[turn failed]") && has(&log(&w, &id), "the answer was cut"), "{:?}", log(&w, &id));
    assert!(crate::core::find(&w.shared, &id).unwrap().lock().unwrap().state == State::Running, "the session itself stays");
    say(&w, &id, generation, "r2", "second");
    wait_idle(&w, &id);
    assert!(has(&log(&w, &id), "back again"), "the session recovered on the next message");
}

#[test]
fn closing_the_session_cancels_a_running_stream_within_about_a_second_and_keeps_the_record() {
    let w = world("stop");
    let fake = Fake::start(Script::new().on("POST", CHAT, Behaviour::Answer(Reply::sse(openai_sse(&[text("first line\n"), text("b"), Piece::End])).ending(Ending::Silent(2))))).unwrap();
    let (id, generation) = create(&w, fake.addr(), lico_driver::Api::OpenAi, 0);
    say(&w, &id, generation, "r1", "go on");
    let end = Instant::now() + Duration::from_secs(5);
    while chat_reqs(&fake).is_empty() || !has(&log(&w, &id), "first line") {
        assert!(Instant::now() < end, "the stream did not start");
        std::thread::sleep(Duration::from_millis(20));
    }
    let started = Instant::now();
    crate::lifecycle::session_close_opts(&w.shared, &id, generation, None, false, false).unwrap();
    // the close itself marks the session idle; it is the worker that ends its turn, and it says so, when the cancel reaches the open connection
    while !has(&log(&w, &id), "[turn stopped]") {
        assert!(started.elapsed() < Duration::from_millis(2500), "the worker did not stop: {:?}", log(&w, &id));
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(record(&w, &id), vec![Message::User("go on".into())], "the cut answer was not kept");
    assert!(crate::core::find(&w.shared, &id).unwrap().lock().unwrap().state == State::Disconnected);
}

#[test]
fn a_resume_after_a_close_reads_the_record_again_and_the_model_sees_the_earlier_turns() {
    let w = world("resume");
    let fake = Fake::start(Script::new().on("POST", CHAT, sse(&[text("noted"), Piece::Finish("stop".into()), Piece::End]))).unwrap();
    let (id, generation) = create(&w, fake.addr(), lico_driver::Api::OpenAi, 0);
    say(&w, &id, generation, "r1", "remember the number 42");
    wait_idle(&w, &id);
    crate::lifecycle::session_close_opts(&w.shared, &id, generation, None, false, false).unwrap();
    let resumed = crate::core::session_resume(&w.shared, &id, generation).unwrap();
    let generation = resumed["generation"].as_i64().unwrap();
    say(&w, &id, generation, "r2", "what was the number");
    wait_idle(&w, &id);
    let second: Value = serde_json::from_slice(&chat_reqs(&fake)[1].body).unwrap();
    let roles: Vec<&str> = second["messages"].as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap()).collect();
    assert_eq!(roles, ["system", "user", "assistant", "user"]);
    assert_eq!(second["messages"][1]["content"], "remember the number 42");
    // a purge removes the record with the session
    let path = w.shared.cfg.registry_dir.join("local").join(format!("{id}.jsonl"));
    assert!(path.exists());
    crate::core::session_purge(&w.shared, &id, generation).unwrap();
    assert!(!path.exists());
}

#[test]
fn an_input_that_was_taken_up_waits_no_longer_so_no_later_program_is_given_it_again() {
    let w = world("uptake");
    let fake = Fake::start(Script::new().times(1, "POST", CHAT, Behaviour::Hang).on("POST", CHAT, sse(&[text("noted"), Piece::Finish("stop".into()), Piece::End]))).unwrap();
    let (id, generation) = create(&w, fake.addr(), lico_driver::Api::OpenAi, 0);
    let waiting = || crate::core::find(&w.shared, &id).unwrap().lock().unwrap().waiting.len();
    say(&w, &id, generation, "r1", "one");
    say(&w, &id, generation, "r2", "/compact");
    assert_eq!(waiting(), 1, "handed in while the first turn runs");
    assert_eq!(crate::core::find(&w.shared, &id).unwrap().lock().unwrap().compaction(), None, "a local session has no such command");
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while chat_reqs(&fake).is_empty() && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(10)); // the first turn is at its model, which does not answer
    }
    crate::input::interrupt(&w.shared, &id, generation).unwrap();
    while waiting() > 0 && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(waiting(), 0);
    wait_idle(&w, &id);
}

#[test]
fn a_damaged_record_is_not_opened_and_says_so_and_a_torn_last_line_is_cut() {
    let w = world("damage");
    let fake = Fake::start(Script::new().on("POST", CHAT, sse(&[text("ok"), Piece::Finish("stop".into()), Piece::End]))).unwrap();
    let (id, generation) = create(&w, fake.addr(), lico_driver::Api::OpenAi, 0);
    say(&w, &id, generation, "r1", "one");
    wait_idle(&w, &id);
    crate::lifecycle::session_close_opts(&w.shared, &id, generation, None, false, false).unwrap();
    let path = w.shared.cfg.registry_dir.join("local").join(format!("{id}.jsonl"));
    let good = std::fs::read(&path).unwrap();
    let mut torn = good.clone();
    torn.extend_from_slice(b"{\"v\":1,\"t\":\"user\",\"te");
    std::fs::write(&path, &torn).unwrap();
    let resumed = crate::core::session_resume(&w.shared, &id, generation).unwrap();
    assert!(has(&log(&w, &id), "unfinished message of the record"), "{:?}", log(&w, &id));
    let generation = resumed["generation"].as_i64().unwrap();
    crate::lifecycle::session_close_opts(&w.shared, &id, generation, None, false, false).unwrap();
    let mut bad = good;
    bad.splice(0..0, b"not json\n".iter().copied());
    std::fs::write(&path, &bad).unwrap();
    assert_eq!(crate::core::session_resume(&w.shared, &id, generation).unwrap_err(), "bad_request");
    assert!(has(&log(&w, &id), "cannot be opened") && has(&log(&w, &id), "line 1 is damaged"), "{:?}", log(&w, &id));
}

#[test]
fn the_driver_takes_a_session_only_with_a_target_that_has_a_model_and_a_tool_answer_is_text_or_a_block() {
    let w = world("accepts");
    let create_with = |settings: Settings| crate::new_session::session_create(&w.shared, w.kind, 0, 0, 4096, None, "auto", settings);
    assert_eq!(create_with(Settings::default()).unwrap_err(), "bad_request", "no target chosen");
    let addr: SocketAddr = "127.0.0.1:9".parse().unwrap();
    assert_eq!(create_with(Settings { model: Some(String::new()), target: Some(Target::simple(addr, lico_driver::Api::OpenAi, "")), ..Settings::default() }).unwrap_err(), "bad_request", "a target with no model, though the model chosen is the same empty one");
    assert!(matches!(hosttools::answer(crate::mcp::Answer::Text("said".into())), Answer::Text(t) if t == "said"));
    assert!(matches!(hosttools::answer(crate::mcp::Answer::Blocks(Vec::new())), Answer::Blocks(b) if b.is_empty()));
}

/// Waits until the log of a session says `needle`, at most 10 seconds.
fn wait_says(w: &World, id: &str, needle: &str) {
    let end = Instant::now() + Duration::from_secs(10);
    while !has(&log(w, id), needle) {
        assert!(Instant::now() < end, "the log never said {needle}: {:?}", log(w, id));
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn the_answer_of_a_turn_that_ended_well_goes_back_to_the_session_that_asked_and_the_words_of_a_failed_turn_do_not() {
    let w = world("peer");
    let well = Fake::start(Script::new().on("POST", CHAT, sse(&[text("the reply for the caller"), Piece::Finish("stop".into()), Piece::End]))).unwrap();
    let cut = Fake::start(Script::new().on("POST", CHAT, sse(&[text("half of it\nmore")]))).unwrap();
    let (caller, _) = create(&w, well.addr(), lico_driver::Api::OpenAi, 0);
    let (good, good_generation) = create(&w, well.addr(), lico_driver::Api::OpenAi, 0);
    let (bad, bad_generation) = create(&w, cut.addr(), lico_driver::Api::OpenAi, 0);
    for callee in [&good, &bad] {
        crate::core::find(&w.shared, callee).unwrap().lock().unwrap().peer_turn.begin_call(&caller, None, 1);
    }
    // the bad one first: its turn fails after a line was said, and that line is not sent back
    crate::input::send(&w.shared, &bad, Some(bad_generation), "p1", "a question", Origin::Host, None).unwrap();
    wait_idle(&w, &bad);
    assert!(has(&log(&w, &bad), "[turn failed]"), "{:?}", log(&w, &bad));
    std::thread::sleep(Duration::from_millis(300));
    assert!(!has(&log(&w, &caller), "[peer reply"), "a failed turn gave no reply: {:?}", log(&w, &caller));
    crate::input::send(&w.shared, &good, Some(good_generation), "p2", "a question", Origin::Host, None).unwrap();
    wait_idle(&w, &good);
    wait_says(&w, &caller, "[peer reply from");
    assert!(has(&log(&w, &caller), "the reply for the caller"), "{:?}", log(&w, &caller));
}

#[test]
fn a_reply_that_waited_for_the_turn_is_sent_to_the_model_when_the_turn_ends() {
    let w = world("deferred");
    let fake = Fake::start(Script::new().on("POST", CHAT, sse(&[text("noted"), Piece::Finish("stop".into()), Piece::End]))).unwrap();
    let (id, generation) = create(&w, fake.addr(), lico_driver::Api::OpenAi, 0);
    crate::core::find(&w.shared, &id).unwrap().lock().unwrap().peer_turn.deferred_replies.push_back(crate::peer_turn::DeferredReply {
        request_id: "d1".into(), send_text: "a reply that came while the turn ran".into(), shown_text: "shown".into(), reply_slot: None,
    });
    say(&w, &id, generation, "r1", "the first message");
    wait_idle(&w, &id);
    let asked = chat_reqs(&fake);
    assert_eq!(asked.len(), 2, "the second turn is the deferred reply");
    assert!(String::from_utf8_lossy(&asked[1].body).contains("a reply that came while the turn ran"));
    assert!(crate::core::find(&w.shared, &id).unwrap().lock().unwrap().peer_turn.deferred_replies.is_empty());
}

#[test]
fn the_key_command_refuses_a_bad_endpoint_and_a_bad_command_before_it_touches_the_keyring() {
    let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<String>>();
    for bad in [args(&[]), args(&["set"]), args(&["set", "192.168.1.5:80"]), args(&["set", "localhost:80"]), args(&["forget", "127.0.0.1:80"]), args(&["clear", "0.0.0.0:80"]), args(&["set", "127.0.0.1:80", "extra"])] {
        assert_eq!(key_command(&bad), 2, "{bad:?}");
    }
}

/// A stand-in for `ssh` in `dir`: the tunnel (`-L`) is a forwarder on loopback whose process number is added to the file that is returned with it, anything else is run
/// here in a home of its own (`far_home`), the computer `offline-box` does not answer, and the port of the first tunnel to
/// `taken-box` is taken by another program.
fn far_ssh(dir: &std::path::Path) -> (std::path::PathBuf, std::path::PathBuf) {
    std::fs::create_dir_all(dir.join("far_home")).unwrap();
    let mock_ssh = dir.join("mock_ssh.py");
    let pid_log = dir.join("pids.log");
    let script = [
        "#!/usr/bin/env python3",
        "import os, signal, socket, sys, threading, time",
        "signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))",
        "args = sys.argv[1:]",
        "host = args[args.index('--') + 1]",
        "if host == 'offline-box':",
        "    sys.exit(255)",
        "if '-L' not in args:", // not the tunnel: what the other computer is asked to run, in a home of its own
        &format!("    os.environ['HOME'] = {:?}", dir.join("far_home")),
        "    os.environ.pop('XDG_STATE_HOME', None)",
        "    os.execvp('sh', ['sh', '-c', args[-1]])",
        "_, lport, _, rport = args[args.index('-L') + 1].split(':')",
        "srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)",
        "srv.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)",
        "srv.bind(('127.0.0.1', int(lport)))",
        "srv.listen(16)",
        &format!("taken = {:?}", dir.join("taken")),
        "if host == 'taken-box' and not os.path.exists(taken):", // another program has the port the first time: it answers there, and this `ssh` ends
        "    open(taken, 'w').close()",
        "    if os.fork() == 0:",
        "        signal.alarm(10)",
        "        signal.pause()",
        "    srv.close()",
        "    time.sleep(0.2)",
        "    os._exit(255)",
        &format!("with open({pid_log:?}, 'a') as f:"),
        "    f.write(str(os.getpid()) + '\\n')",
        "def pipe(src, dst):",
        "    try:",
        "        while data := src.recv(65536):",
        "            dst.sendall(data)",
        "    except OSError:",
        "        pass",
        "    finally:",
        "        for s in (src, dst):",
        "            try: s.close()",
        "            except OSError: pass",
        "while True:",
        "    c, _ = srv.accept()",
        "    try:",
        "        u = socket.create_connection(('127.0.0.1', int(rport)), timeout=2)",
        "    except OSError:",
        "        c.close()",
        "        continue",
        "    threading.Thread(target=pipe, args=(c, u), daemon=True).start()",
        "    threading.Thread(target=pipe, args=(u, c), daemon=True).start()",
    ].join("\n") + "\n";
    lico_testkit::stand_in(&mock_ssh, &script);
    (mock_ssh, pid_log)
}

#[test]
fn tunneled_ssh_session_forwards_tool_call_closes_and_resumes_tunnel_and_rejects_unreachable() {
    use std::os::unix::fs::PermissionsExt;
    crate::seed_for_tests();
    let dir = std::env::temp_dir().join(format!("lico_local_tun_{}", lico_util::random::random_hex(6)));
    let mut cfg = crate::test_shared::config(&dir);
    let (mock_ssh, pid_log) = far_ssh(&dir);
    cfg.ssh_bin = mock_ssh;
    let shared = Arc::new(crate::test_shared::shared_with(cfg));
    let kind: &'static str = Box::leak(format!("local-tun-{}", lico_util::random::random_hex(4)).into_boxed_str());
    lico_driver::register(Arc::new(Port::with_kind(Arc::new(MemKeys::default()), kind)));
    let w = World { shared: shared.clone(), kind };

    let models_json = json!({"object": "list", "data": [{"id": "fake", "context_length": 262144, "capabilities": {"limits": {"context_window": 262144, "tools": true}}}]}).to_string();
    let fake = Fake::start(
        Script::new()
            .on("GET", "/v1/models", Behaviour::Answer(Reply::json(200, &models_json)))
            .times(1, "POST", CHAT, sse(&[Piece::Call { id: Some("c1".into()), name: "sessions".into(), args: "{}".into(), split: 0 }, Piece::Finish("tool_calls".into()), Piece::End]))
            .times(1, "POST", CHAT, sse(&[text("saw sessions over tunnel"), Piece::Finish("stop".into()), Piece::End]))
            .on("POST", CHAT, sse(&[text("resumed ok"), Piece::Finish("stop".into()), Piece::End])),
    )
    .unwrap();

    // Unreachable host fails fast with ssh_unreachable and leaves no session behind.
    let bad = crate::new_session::session_create(
        &shared,
        kind,
        0,
        0,
        4096,
        None,
        "auto",
        Settings {
            model: Some("fake".into()),
            target: Some(Target { ssh_host: Some("offline-box".into()), ..Target::simple(fake.addr(), lico_driver::Api::OpenAi, "fake") }),
            ..Settings::default()
        },
    );
    assert_eq!(bad.unwrap_err(), "ssh_unreachable");
    assert!(shared.sessions.read().unwrap().is_empty());

    // Reachable SSH host opens tunnel, probes /v1/models, runs tool call turn, closes and kills ssh PID, then resumes.
    let reply = crate::new_session::session_create(
        &shared,
        kind,
        0,
        0,
        4096,
        None,
        "auto",
        Settings {
            model: Some("fake".into()),
            target: Some(Target { ssh_host: Some("gpu-box".into()), ..Target::simple(fake.addr(), lico_driver::Api::OpenAi, "fake") }),
            ..Settings::default()
        },
    )
    .unwrap();
    let id = reply["session"].as_str().unwrap().to_string();
    let gen1 = reply["generation"].as_i64().unwrap();
    say(&w, &id, gen1, "r1", "check sessions");
    wait_idle(&w, &id);
    assert!(has(&log(&w, &id), "saw sessions over tunnel"), "{:?}", log(&w, &id));
    // the work is done on that computer, so the record of the conversation is in its home, closed to everybody else, and not on this computer (M30-P01)
    let there = dir.join("far_home/.local/state/lico/kept/local").join(format!("{id}.jsonl"));
    let kept_there = || std::fs::read_to_string(&there).unwrap();
    assert!(kept_there().contains("check sessions") && kept_there().contains("saw sessions over tunnel"), "{}", kept_there());
    assert_eq!(std::fs::metadata(&there).unwrap().permissions().mode() & 0o777, 0o600);
    assert!(!shared.cfg.registry_dir.join("local").join(format!("{id}.jsonl")).exists());

    let pids_1: Vec<String> = std::fs::read_to_string(&pid_log).unwrap().lines().map(str::to_string).collect();
    assert_eq!(pids_1.len(), 1);
    let pid1 = &pids_1[0];
    assert!(std::path::Path::new(&format!("/proc/{pid1}")).exists());

    crate::lifecycle::session_close_opts(&shared, &id, gen1, None, false, false).unwrap();
    let wait_dead = Instant::now() + Duration::from_secs(3);
    while std::path::Path::new(&format!("/proc/{pid1}")).exists() {
        assert!(Instant::now() < wait_dead, "tunnel pid {pid1} still alive after close");
        std::thread::sleep(Duration::from_millis(20));
    }

    let resumed = crate::core::session_resume(&shared, &id, gen1).unwrap();
    let gen2 = resumed["generation"].as_i64().unwrap();
    say(&w, &id, gen2, "r2", "after resume");
    wait_idle(&w, &id);
    assert!(has(&log(&w, &id), "resumed ok"), "{:?}", log(&w, &id));
    // the conversation goes on from the record there: the model is given what was said before the close
    let asked: Value = serde_json::from_slice(&chat_reqs(&fake).last().unwrap().body).unwrap();
    assert!(asked["messages"].to_string().contains("check sessions") && asked["messages"].to_string().contains("after resume"), "{asked}");
    assert!(kept_there().contains("after resume") && kept_there().contains("resumed ok"), "{}", kept_there());

    let pids_2: Vec<String> = std::fs::read_to_string(&pid_log).unwrap().lines().map(str::to_string).collect();
    assert_eq!(pids_2.len(), 2);
    assert_ne!(pids_2[0], pids_2[1]);
    crate::core::session_purge(&shared, &id, gen2).unwrap();
    // a deleted session leaves no record on the other computer; the removal waits there for the session's own connection to let go
    let gone = Instant::now() + Duration::from_secs(10);
    while there.exists() {
        assert!(Instant::now() < gone, "the record of the deleted session is still on the other computer");
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_port_that_another_program_took_meanwhile_is_not_the_tunnel_and_the_session_is_started_on_another() {
    crate::seed_for_tests();
    let dir = std::env::temp_dir().join(format!("lico_local_taken_{}", lico_util::random::random_hex(6)));
    let mut cfg = crate::test_shared::config(&dir);
    let (mock_ssh, pid_log) = far_ssh(&dir);
    cfg.ssh_bin = mock_ssh;
    let shared = Arc::new(crate::test_shared::shared_with(cfg));
    let kind: &'static str = Box::leak(format!("local-taken-{}", lico_util::random::random_hex(4)).into_boxed_str());
    lico_driver::register(Arc::new(Port::with_kind(Arc::new(MemKeys::default()), kind)));
    let w = World { shared: shared.clone(), kind };
    let fake = Fake::start(Script::new().on("POST", CHAT, sse(&[text("said through the tunnel"), Piece::Finish("stop".into()), Piece::End]))).unwrap();
    let mut chosen = settings(fake.addr(), lico_driver::Api::OpenAi, 0);
    chosen.target.as_mut().unwrap().ssh_host = Some("taken-box".into());
    let made = crate::new_session::session_create(&shared, kind, 0, 0, 4096, None, "auto", chosen).unwrap();
    let (id, generation) = (made["session"].as_str().unwrap().to_string(), made["generation"].as_i64().unwrap());
    assert!(dir.join("taken").exists(), "the first port was taken");
    assert_eq!(std::fs::read_to_string(&pid_log).unwrap().lines().count(), 1, "one tunnel stands: the second");
    assert!(crate::core::find(&shared, &id).unwrap().lock().unwrap().state == crate::session::State::Running);
    say(&w, &id, generation, "r1", "hello");
    wait_idle(&w, &id);
    assert!(has(&log(&w, &id), "said through the tunnel"), "{:?}", log(&w, &id));
    crate::core::session_purge(&shared, &id, generation).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn local_session_rejects_vision_tools_and_grounds_explicit_cwd_in_system_prompt() {
    let w = world("cwd_ground");
    let fake = Fake::start(Script::new().on("POST", CHAT, sse(&[text("grounded ok"), Piece::Finish("stop".into()), Piece::End]))).unwrap();
    let folder = w.shared.cfg.registry_dir.parent().unwrap().join("proj");
    std::fs::create_dir_all(&folder).unwrap();
    let mut cfg = settings(fake.addr(), lico_driver::Api::OpenAi, 0);
    cfg.cwd = Some(folder.to_string_lossy().into_owned());
    let created = crate::new_session::session_create(&w.shared, w.kind, 0, 0, 4096, None, "auto", cfg).unwrap();
    let id = created["session"].as_str().unwrap().to_string();
    let generation = created["generation"].as_i64().unwrap();
    let canonical = std::fs::canonicalize(&folder).unwrap().to_string_lossy().into_owned();

    // capture / computer must refuse directly without queueing an approval card.
    for tool in ["capture", "computer"] {
        let Err(err) = hosttools::call(&w.shared, &id, tool, &Map::new(), false) else { panic!("expected refusal for {tool}") };
        assert!(err.contains("text-only"), "{tool}: {err}");
    }
    assert!(crate::core::find(&w.shared, &id).unwrap().lock().unwrap().approvals.is_empty());

    let status = crate::core::status(&w.shared).unwrap();
    let entry = status["sessions"].as_array().unwrap().iter().find(|e| e["session"] == json!(id)).unwrap();
    assert_eq!((entry["cwd"].as_str(), entry["scratch"].as_bool()), (Some(canonical.as_str()), Some(false)), "{entry}");
    let reloaded = crate::registry::load(&w.shared.cfg.registry_dir, &crate::accounts::of(&w.shared).lock().unwrap()).unwrap();
    let kept_entry = reloaded.iter().find(|e| e.session == id).unwrap();
    assert_eq!(kept_entry.settings.cwd.as_deref(), Some(canonical.as_str()));

    say(&w, &id, generation, "r1", "where am i?");
    wait_idle(&w, &id);
    let body: Value = serde_json::from_slice(&chat_reqs(&fake)[0].body).unwrap();
    let system = body["messages"][0]["content"].as_str().unwrap();
    assert!(system.contains(&canonical) && system.contains("cannot see images or screenshots"), "{system}");
}

#[test]
fn vision_local_session_accepts_multiple_pasted_images_and_inference_controls() {
    let w = world("vision_multi");
    let models_json = json!({
        "object": "list",
        "data": [{
            "id": "fake",
            "capabilities": {
                "vision": true,
                "structures": true,
                "input_types": ["text", "image"],
                "limits": {"context_window": 262144, "tools": true, "max_images_per_request": 4},
                "reasoning": {"supported_efforts": ["xhigh", "high", "low", "none"]}
            }
        }]
    })
    .to_string();
    let fake = Fake::start(
        Script::new()
            .on("GET", "/v1/models", Behaviour::Answer(Reply::json(200, &models_json)))
            .on("POST", CHAT, sse(&[text("{\"pass\":true}"), Piece::Finish("stop".into()), Piece::End])),
    )
    .unwrap();
    let mut cfg = settings(fake.addr(), lico_driver::Api::OpenAi, 0);
    cfg.effort = Some("low".into());
    if let Some(t) = cfg.target.as_mut() {
        t.effort = Some("low".into());
        t.enable_thinking = Some(true);
        t.response_format = Some("json_object".into());
    }
    let created = crate::new_session::session_create(&w.shared, w.kind, 0, 0, 4096, None, "auto", cfg).unwrap();
    let id = created["session"].as_str().unwrap().to_string();
    let generation = created["generation"].as_i64().unwrap();

    // Minimal valid 1x1 PNG (67 bytes).
    let png = [
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A,
        0, 0, 0, 13, b'I', b'H', b'D', b'R',
        0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 0x90, 0x77, 0x53, 0xDE,
        0, 0, 0, 12, b'I', b'D', b'A', b'T', 0x08, 0xD7, 0x63, 0xF8, 0xFF, 0xFF, 0xFF, 0x00, 0x05, 0xFE, 0x02, 0xFE, 0xA3, 0x6C, 0x18, 0x1B,
        0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82,
    ];
    let s1 = crate::pasted::slot(&w.shared).unwrap();
    let s2 = crate::pasted::slot(&w.shared).unwrap();
    let (n1, p1) = (s1["name"].as_str().unwrap().to_string(), s1["path"].as_str().unwrap().to_string());
    let (n2, p2) = (s2["name"].as_str().unwrap().to_string(), s2["path"].as_str().unwrap().to_string());
    std::fs::write(&p1, &png).unwrap();
    std::fs::write(&p2, b"\xff\xd8\xff\xe0\x00\x04\x00\x00\xff\xc0\x00\x11\x08\x00\x01\x00\x01\x03").unwrap(); // a 1x1 JPEG as far as its header goes

    let req = json!({
        "op": "input",
        "session": id,
        "generation": generation,
        "request_id": "vis-1",
        "text": "check shots",
        "attachments": [n1, n2]
    })
    .as_object()
    .unwrap()
    .clone();
    assert!(crate::ipc::valid_request("input", &req));
    let dispatched = crate::ipc::dispatch_request(&w.shared, "input", &req, false).unwrap().unwrap();
    assert_eq!(dispatched.get("state"), Some(&json!("accepted")));
    assert!(!std::path::Path::new(&p1).exists() && !std::path::Path::new(&p2).exists(), "pasted slots must be cleaned up");
    wait_idle(&w, &id);

    let sent_body: Value = serde_json::from_slice(&chat_reqs(&fake)[0].body).unwrap();
    assert!(sent_body["messages"][0]["content"].as_str().unwrap().contains("inspect images attached"));
    assert_eq!(sent_body["reasoning_effort"], json!("low"));
    assert_eq!(sent_body["chat_template_kwargs"], json!({"enable_thinking": true}));
    assert_eq!(sent_body["response_format"], json!({"type": "json_object"}));
    let parts = sent_body["messages"][1]["content"].as_array().unwrap();
    assert_eq!(parts.len(), 3);
    assert!(parts[1]["image_url"]["url"].as_str().unwrap().starts_with("data:image/png;base64,"));
    assert!(parts[2]["image_url"]["url"].as_str().unwrap().starts_with("data:image/jpeg;base64,"), "each picture goes as the kind its header says");
    assert!(matches!(&record(&w, &id)[0], Message::User(t) if t.starts_with("[2 image(s) attached]\ncheck shots")));

    // capture/computer must be offered when vision is true
    let defs = hosttools::tool_defs(&w.shared, &id, true);
    assert!(defs.iter().any(|t| t.name == "capture") && defs.iter().any(|t| t.name == "computer"));
}

#[path = "kept_open_tests.rs"]
mod kept_open;

#[path = "kept_lines_tests.rs"]
mod kept_lines;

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
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::sync::RwLock;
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
    std::fs::create_dir_all(dir.join("log")).unwrap();
    std::fs::create_dir_all(dir.join("accounts")).unwrap();
    let cfg = crate::core::Config {
        login_bin: None, login_args: Vec::new(), login_timeout: 60, log_dir: dir.join("log"), agent: PathBuf::new(),
        retain: 500, window: 20, queue_bytes: 1 << 20, payload: 4096, max_sessions: 8, codex: PathBuf::new(), codex_args: Vec::new(),
        claude: PathBuf::new(), claude_args: Vec::new(), cred_bin: PathBuf::new(), cred_args: Vec::new(), job_bin: PathBuf::new(),
        cred_dir: dir.join("cred"), workspace_root: dir.join("work"), handoff_dir: dir.join("handoff"),
        accounts_dir: dir.join("accounts"), registry_dir: dir.join("registry"), ssh_bin: PathBuf::new(), ssh_config: None, text: true, realistic_text: false,
    };
    let accounts = crate::accounts::Accounts::load(&cfg.accounts_dir).unwrap();
    let shared = Arc::new(Shared {
        cfg, sessions: RwLock::new(Vec::new()), views: Mutex::new(HashMap::new()), started: Instant::now(),
        pending_creates: AtomicUsize::new(0), accounts: crate::slot::Slot::with(Mutex::new(accounts)), logins: Default::default(), clip: Default::default(), calls: Default::default(), panes: Default::default(),
    });
    let kind: &'static str = Box::leak(format!("local-{name}").into_boxed_str());
    lico_driver::register(Arc::new(Port::with_kind(Arc::new(MemKeys::default()), kind)));
    World { shared, kind }
}

fn settings(addr: SocketAddr, api: lico_driver::Api, context: u32) -> Settings {
    Settings { model: Some("fake".into()), target: Some(Target { addr, api, model: "fake".into(), context_tokens: context }), ..Settings::default() }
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
    let reply = crate::readback::history(&w.shared, id, last + 1, 200).unwrap();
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
    let body: Value = serde_json::from_slice(&fake.requests()[0].body).unwrap();
    let names: Vec<&str> = body["tools"].as_array().unwrap().iter().map(|t| t["function"]["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["sessions", "send", "create", "history", "read_handoff", "rename", "capture", "clipboard_read", "computer", "pane", "llm_endpoints"], "the host's tools, in its order, without clipboard writing while that is switched off");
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
    let second: Value = serde_json::from_slice(&fake.requests()[1].body).unwrap();
    assert_eq!(second["messages"].as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap()).collect::<Vec<_>>(), ["system", "user", "assistant", "tool"]);
}

#[test]
fn a_tool_that_needs_a_card_ends_the_turn_waiting_and_the_decision_message_starts_the_next() {
    let w = world("card");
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
    assert_eq!(fake.requests().len(), 1, "the model is not asked again while the person decides");
    assert!(matches!(&record(&w, &id)[2], Message::Tool { content, .. } if content.contains("pending")), "the waiting answer is in the record");
    // the host's message about the decision is an input like any other
    crate::input::send(&w.shared, &id, Some(generation), "n1", "[host] the person allowed llm_endpoints", Origin::Host, None).unwrap();
    wait_idle(&w, &id);
    assert!(has(&log(&w, &id), "ok, noted") && fake.requests().len() == 2);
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
    while fake.requests().is_empty() || !has(&log(&w, &id), "first line") {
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
    let second: Value = serde_json::from_slice(&fake.requests()[1].body).unwrap();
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
    assert_eq!(create_with(Settings { model: Some(String::new()), target: Some(Target { addr, api: lico_driver::Api::OpenAi, model: String::new(), context_tokens: 0 }), ..Settings::default() }).unwrap_err(), "bad_request", "a target with no model, though the model chosen is the same empty one");
    assert!(matches!(hosttools::answer(crate::mcp::Answer::Text("said".into())), Answer::Text(t) if t == "said"));
    assert!(matches!(hosttools::answer(crate::mcp::Answer::Blocks(Vec::new())), Answer::Blocks));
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
    let asked = fake.requests();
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

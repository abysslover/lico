//! The contract of `lico-local`, through the public names only: a session is started with a `Surface` that records what the host would be told, against the fake server of
//! `lico-llm-fake` on loopback. No real server, no keyring (a store in memory), no billable turn; the record of a session is a file in a private temporary folder.

use lico_convo::Convo;
use lico_driver::{Api, InputImage, Link, PaneHost, Target};
use lico_llm_fake::*;
use lico_llm_wire::{Message, ToolDef};
use lico_local::{Answer, AnswerBlock, Begin, Keys, Local, RecordAt, Surface};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const CHAT: &str = "/v1/chat/completions";

#[derive(Default)]
struct MemKeys(Mutex<HashMap<SocketAddr, String>>);

impl Keys for MemKeys {
    fn get(&self, addr: SocketAddr) -> Option<String> {
        self.0.lock().unwrap().get(&addr).cloned()
    }
}

#[derive(Default, Debug)]
struct Said {
    notes: Vec<String>,
    agent: Vec<String>,
    events: Vec<String>,
    finished: Vec<(bool, Vec<String>)>,
    asked: Vec<(String, Value)>,
}

/// A session as the host would see it: it keeps what it was told, offers two tools and answers a call from a queue the test fills.
struct Rig {
    dir: PathBuf,
    record: PathBuf,
    target: Target,
    connect_addr: Option<SocketAddr>,
    cwd: Option<String>,
    said: Mutex<Said>,
    turn_done: Condvar,
    answers: Mutex<VecDeque<Result<Answer, String>>>,
}

impl Surface for Rig {
    fn begin(&self) -> Result<Begin, &'static str> {
        Ok(Begin { target: self.target.clone(), connect_addr: self.connect_addr, record: RecordAt::File(self.record.clone()), cwd: self.cwd.clone() })
    }
    fn note(&self, text: &str) {
        let mut said = self.said.lock().unwrap();
        said.notes.push(text.to_string());
        said.events.push(format!("note:{text}"));
    }
    fn agent_line(&self, line: &str) {
        let mut said = self.said.lock().unwrap();
        said.agent.push(line.to_string());
        said.events.push(format!("agent:{line}"));
    }
    fn tools(&self, _vision: bool) -> Vec<ToolDef> {
        ["alpha", "beta"].iter().map(|n| ToolDef { name: n.to_string(), description: format!("the tool {n}"), parameters: json!({"type": "object", "properties": {}}) }).collect()
    }
    fn call(&self, name: &str, arguments: &Map<String, Value>, _vision: bool) -> Result<Answer, String> {
        self.said.lock().unwrap().asked.push((name.to_string(), Value::Object(arguments.clone())));
        self.answers.lock().unwrap().pop_front().unwrap_or_else(|| Err("nobody answered".into()))
    }
    fn used(&self, fresh: u64, again: u64, out: u64) {
        self.said.lock().unwrap().events.push(format!("used:{fresh}+{again}>{out}"));
    }
    fn finish(&self, ok: bool, lines: &[String]) {
        self.said.lock().unwrap().finished.push((ok, lines.to_vec()));
        self.turn_done.notify_all();
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn rig_in(dir: PathBuf, addr: SocketAddr, api: Api, context: u32) -> Arc<Rig> {
    Arc::new(Rig {
        record: dir.join("local").join("s1.jsonl"),
        dir,
        target: Target { context_tokens: context, ..Target::simple(addr, api, "fake") },
        connect_addr: None,
        cwd: None,
        said: Mutex::default(),
        turn_done: Condvar::new(),
        answers: Mutex::default(),
    })
}

fn rig(tag: &str, addr: SocketAddr, api: Api, context: u32) -> Arc<Rig> {
    static N: AtomicU32 = AtomicU32::new(0);
    rig_in(std::env::temp_dir().join(format!("lico-local-contract-{}-{}-{tag}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))), addr, api, context)
}

impl Rig {
    fn answer_with(&self, answer: Result<Answer, String>) {
        self.answers.lock().unwrap().push_back(answer);
    }

    /// Waits until `n` turns have ended (the host was told), at most 10 seconds.
    fn wait_turns(&self, n: usize) {
        let end = Instant::now() + Duration::from_secs(10);
        let mut said = self.said.lock().unwrap();
        while said.finished.len() < n {
            let left = end.checked_duration_since(Instant::now()).expect("the turn did not end");
            said = self.turn_done.wait_timeout(said, left).unwrap().0;
        }
    }

    fn last_lines(&self) -> Vec<String> {
        self.said.lock().unwrap().finished.last().unwrap().1.clone()
    }

    fn notes(&self) -> Vec<String> {
        self.said.lock().unwrap().notes.clone()
    }

    fn agent(&self) -> Vec<String> {
        self.said.lock().unwrap().agent.clone()
    }

    fn events(&self) -> Vec<String> {
        self.said.lock().unwrap().events.clone()
    }

    fn record(&self) -> Vec<Message> {
        Convo::open(&self.record).unwrap().0.messages().to_vec()
    }

    fn everything(&self) -> String {
        format!("{:?} {:?}", self.said.lock().unwrap(), self.record())
    }
}

fn start(rig: &Arc<Rig>, keys: &Arc<MemKeys>) -> Box<dyn Link> {
    Local::new(keys.clone()).start(rig.clone()).unwrap()
}

fn text(t: &str) -> Piece {
    Piece::Text(t.into())
}

fn sse(pieces: &[Piece]) -> Behaviour {
    Behaviour::Answer(Reply::sse(openai_sse(pieces)))
}

fn has(lines: &[String], needle: &str) -> bool {
    lines.iter().any(|l| l.contains(needle))
}

fn chat_reqs(fake: &Fake) -> Vec<Seen> {
    fake.requests().into_iter().filter(|r| r.path == CHAT).collect()
}

fn body(fake: &Fake, n: usize) -> Value {
    serde_json::from_slice(&chat_reqs(fake)[n].body).unwrap()
}

fn roles(body: &Value) -> Vec<&str> {
    body["messages"].as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap()).collect()
}

fn call_then(answer: &str) -> Script {
    Script::new()
        .times(1, "POST", CHAT, sse(&[Piece::Call { id: Some("c1".into()), name: "alpha".into(), args: "{}".into(), split: 2 }, Piece::Finish("tool_calls".into()), Piece::End]))
        .on("POST", CHAT, sse(&[text(answer), Piece::Finish("stop".into()), Piece::End]))
}

#[test]
fn a_message_streams_the_answer_line_by_line_to_the_host_and_both_sides_into_the_record() {
    let fake = Fake::start(Script::new().on("POST", CHAT, sse(&[text("Hello "), text("there\nsecond line"), Piece::Finish("stop".into()), Piece::End]))).unwrap();
    let rig = rig("stream", fake.addr(), Api::OpenAi, 0);
    let mut link = start(&rig, &Arc::new(MemKeys::default()));
    link.send_input("r1", "hi lico").unwrap();
    rig.wait_turns(1);
    assert_eq!(rig.agent(), ["Hello there", "second line"], "a line is given when its end arrives, the last one when the answer ends");
    assert_eq!(rig.said.lock().unwrap().finished, [(true, vec!["[turn completed]".to_string()])]);
    assert_eq!(rig.record(), vec![Message::User("hi lico".into()), Message::Assistant { text: "Hello there\nsecond line".into(), calls: vec![] }]);
    assert!(!std::fs::read_to_string(&rig.record).unwrap().contains("\"at\""), "a record in a file of this computer says no times: the log beside it keeps them");
    let sent = body(&fake, 0);
    assert_eq!(sent["messages"][0]["role"], "system");
    let sys = sent["messages"][0]["content"].as_str().unwrap();
    assert!(sys.contains("no attached working directory") && sys.contains("no shell tools") && sys.contains("Never guess, invent"), "{sys}");
    assert_eq!(sent["messages"][1], json!({"role": "user", "content": "hi lico"}));
    let names: Vec<&str> = sent["tools"].as_array().unwrap().iter().map(|t| t["function"]["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["alpha", "beta"], "the tools the host offers, in its order");
    assert_eq!(chat_reqs(&fake)[0].header("authorization"), None, "no key unless the server asks for one");
    link.stop();
}

#[test]
fn what_an_answer_used_is_told_and_what_was_sent_before_is_told_apart() {
    let said = |prompt, completion| sse(&[text("ok"), Piece::Finish("stop".into()), Piece::Usage { prompt, completion }, Piece::End]);
    let fake = Fake::start(Script::new().times(1, "POST", CHAT, said(100, 20)).times(1, "POST", CHAT, said(150, 5)).on("POST", CHAT, sse(&[text("ok"), Piece::Finish("stop".into()), Piece::End]))).unwrap();
    let rig = rig("used", fake.addr(), Api::OpenAi, 0);
    let mut link = start(&rig, &Arc::new(MemKeys::default()));
    for n in 0..3 {
        link.send_input(&format!("r{n}"), "go on").unwrap();
        rig.wait_turns(n + 1);
    }
    assert_eq!(rig.events().iter().filter(|e| e.starts_with("used:")).collect::<Vec<_>>(), ["used:100+0>20", "used:30+120>5"], "a server that says no numbers is not counted");
    link.stop();
}

#[test]
fn a_tool_call_goes_to_the_host_and_its_answer_is_in_the_record_and_in_the_next_request() {
    let fake = Fake::start(call_then("it said hi")).unwrap();
    let rig = rig("tool", fake.addr(), Api::OpenAi, 0);
    rig.answer_with(Ok(Answer::Text("alpha says hi".into())));
    let mut link = start(&rig, &Arc::new(MemKeys::default()));
    link.send_input("r1", "use alpha").unwrap();
    rig.wait_turns(1);
    assert_eq!(rig.said.lock().unwrap().asked, [("alpha".to_string(), json!({}))]);
    assert!(has(&rig.notes(), "[tool alpha] done") && has(&rig.agent(), "it said hi") && rig.last_lines() == ["[turn completed]"], "{:?}", rig.said.lock().unwrap());
    let m = rig.record();
    assert_eq!(m.len(), 4);
    assert!(matches!(&m[2], Message::Tool { call_id, name, content } if call_id == "c1" && name == "alpha" && content == "alpha says hi"), "{:?}", m[2]);
    assert_eq!(roles(&body(&fake, 1)), ["system", "user", "assistant", "tool"]);
    link.stop();
}

#[test]
fn buffered_agent_text_without_newline_flushes_before_tool_note_and_next_round_text() {
    let script = Script::new()
        .times(
            1,
            "POST",
            CHAT,
            sse(&[
                text("checking now"),
                Piece::Call { id: Some("c1".into()), name: "alpha".into(), args: "{}".into(), split: 2 },
                Piece::Finish("tool_calls".into()),
                Piece::End,
            ]),
        )
        .on("POST", CHAT, sse(&[text("next round answer"), Piece::Finish("stop".into()), Piece::End]));
    let fake = Fake::start(script).unwrap();
    let rig = rig("pre_tool_flush", fake.addr(), Api::OpenAi, 0);
    rig.answer_with(Ok(Answer::Text("alpha ok".into())));
    let mut link = start(&rig, &Arc::new(MemKeys::default()));
    link.send_input("r1", "check").unwrap();
    rig.wait_turns(1);
    assert_eq!(
        rig.events(),
        ["agent:checking now", "note:[tool alpha] done", "note:> args: {}", "note:> result: alpha ok", "agent:next round answer"],
        "Round 1 text without newline must flush before the tool note instead of gluing onto Round 2 text"
    );
    link.stop();
}

#[test]
fn tool_details_emit_action_tag_args_and_bounded_multiline_results_and_refused_action() {
    let script = Script::new()
        .times(
            1,
            "POST",
            CHAT,
            sse(&[
                Piece::Call { id: Some("c1".into()), name: "alpha".into(), args: "{\"action\":\"type\",\"tab\":\"t1\",\"text\":\"pwd\"}".into(), split: 2 },
                Piece::Finish("tool_calls".into()),
                Piece::End,
            ]),
        )
        .on("POST", CHAT, sse(&[text("typed"), Piece::Finish("stop".into()), Piece::End]));
    let fake = Fake::start(script).unwrap();
    let rig = rig("tool_details", fake.addr(), Api::OpenAi, 0);
    let multiline = (1..=22).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n");
    rig.answer_with(Ok(Answer::Text(multiline)));
    let mut link = start(&rig, &Arc::new(MemKeys::default()));
    link.send_input("r1", "type pwd").unwrap();
    rig.wait_turns(1);
    let notes = rig.notes();
    assert!(notes.contains(&"[tool alpha] done (type)".to_string()), "{notes:?}");
    assert!(notes.contains(&"> args: {\"action\":\"type\",\"tab\":\"t1\",\"text\":\"pwd\"}".to_string()), "{notes:?}");
    assert!(notes.contains(&"> result: line 1".to_string()), "{notes:?}");
    assert!(notes.contains(&"> line 20".to_string()), "{notes:?}");
    assert!(notes.contains(&"> [2 more line(s) not shown]".to_string()), "{notes:?}");
    assert!(!notes.iter().any(|n| n == "> line 21"), "{notes:?}");
    link.stop();

    let script = Script::new()
        .times(
            1,
            "POST",
            CHAT,
            sse(&[
                Piece::Call { id: Some("c2".into()), name: "alpha".into(), args: "{\"action\":\"open\"}".into(), split: 0 },
                Piece::Finish("tool_calls".into()),
                Piece::End,
            ]),
        )
        .on("POST", CHAT, sse(&[text("ok"), Piece::Finish("stop".into()), Piece::End]));
    let fake = Fake::start(script).unwrap();
    let rig = self::rig("tool_details_refused", fake.addr(), Api::OpenAi, 0);
    rig.answer_with(Err("error: open refused".into()));
    let mut link = start(&rig, &Arc::new(MemKeys::default()));
    link.send_input("r1", "open").unwrap();
    rig.wait_turns(1);
    let notes = rig.notes();
    assert!(notes.contains(&"[tool alpha] refused (open)".to_string()), "{notes:?}");
    assert!(notes.contains(&"> args: {\"action\":\"open\"}".to_string()), "{notes:?}");
    assert!(notes.contains(&"> result: error: open refused".to_string()), "{notes:?}");
    link.stop();
}

#[test]
fn a_tool_the_host_refuses_or_answers_with_a_picture_is_told_to_the_model_in_words() {
    let fake = Fake::start(call_then("understood")).unwrap();
    let rig = rig("refused", fake.addr(), Api::OpenAi, 0);
    rig.answer_with(Err("error: the host does not allow alpha here".into()));
    let mut link = start(&rig, &Arc::new(MemKeys::default()));
    link.send_input("r1", "use alpha").unwrap();
    rig.wait_turns(1);
    assert!(has(&rig.notes(), "[tool alpha] refused"), "{:?}", rig.notes());
    assert!(matches!(&rig.record()[2], Message::Tool { content, .. } if content == "error: the host does not allow alpha here"), "{:?}", rig.record());
    link.stop();

    let fake = Fake::start(call_then("cannot see image")).unwrap();
    let rig = self::rig("blocks", fake.addr(), Api::OpenAi, 0);
    rig.answer_with(Ok(Answer::Blocks(vec![AnswerBlock::Image { mime: "image/png".into(), data: "QUJD".into() }])));
    let mut link = start(&rig, &Arc::new(MemKeys::default()));
    link.send_input("r1", "use alpha").unwrap();
    rig.wait_turns(1);
    assert!(matches!(&rig.record()[2], Message::Tool { content, .. } if content.contains("cannot see") && content.contains("do NOT describe or guess")), "{:?}", rig.record());
    assert!(has(&rig.notes(), "[tool alpha] refused"));
    link.stop();
}

#[test]
fn a_tool_that_answers_pending_ends_the_turn_waiting_and_the_next_message_goes_on() {
    let fake = Fake::start(call_then("ok, noted")).unwrap();
    let rig = rig("card", fake.addr(), Api::OpenAi, 0);
    rig.answer_with(Ok(Answer::Text(json!({"status": "pending", "card": 7}).to_string())));
    let mut link = start(&rig, &Arc::new(MemKeys::default()));
    link.send_input("r1", "look for model servers").unwrap();
    rig.wait_turns(1);
    assert!(has(&rig.notes(), "[tool alpha] waiting for the person"), "{:?}", rig.notes());
    assert_eq!(rig.said.lock().unwrap().finished, [(true, vec!["[waiting for the person]".to_string()])], "a waiting turn is a turn that ended well");
    assert_eq!(fake.requests().len(), 2, "one /v1/models probe plus one chat completion");
    assert_eq!(chat_reqs(&fake).len(), 1, "the model is not asked again while the person decides");
    assert!(matches!(&rig.record()[2], Message::Tool { content, .. } if content.contains("pending")), "the waiting answer is in the record");
    link.send_input("n1", "[host] the person allowed alpha").unwrap();
    rig.wait_turns(2);
    assert!(has(&rig.agent(), "ok, noted") && chat_reqs(&fake).len() == 2);
    link.stop();
}

#[test]
fn a_key_is_looked_for_only_when_the_server_asks_and_is_never_said_or_recorded() {
    let fake = Fake::start(
        Script::new()
            .times(1, "POST", CHAT, Behaviour::Answer(Reply::json(401, &openai_error("Incorrect API key provided", "invalid_api_key"))))
            .on("POST", CHAT, sse(&[text("welcome"), Piece::Finish("stop".into()), Piece::End])),
    )
    .unwrap();
    let keys = Arc::new(MemKeys::default());
    keys.0.lock().unwrap().insert(fake.addr(), "SECRET-KEY-123".into());
    let rig = rig("key", fake.addr(), Api::OpenAi, 0);
    let mut link = start(&rig, &keys);
    link.send_input("r1", "hello").unwrap();
    rig.wait_turns(1);
    let seen = chat_reqs(&fake);
    assert_eq!((seen[0].authorization(), seen[1].authorization()), (None, Some("Bearer SECRET-KEY-123")), "the key goes only after the server asked for one");
    assert!(has(&rig.agent(), "welcome") && !rig.everything().contains("SECRET-KEY-123"), "the key is nowhere in what the host was told or in the record");
    link.stop();

    // no key stored: the person is told what to do, and no key is invented
    let fake = Fake::start(Script::new().on("POST", CHAT, Behaviour::Answer(Reply::json(401, &openai_error("no key", "invalid_api_key"))))).unwrap();
    let rig = self::rig("nokey", fake.addr(), Api::OpenAi, 0);
    let mut link = start(&rig, &Arc::new(MemKeys::default()));
    link.send_input("r1", "hello").unwrap();
    rig.wait_turns(1);
    let said = rig.said.lock().unwrap().finished.clone();
    assert!(!said[0].0 && has(&said[0].1, "[turn failed]") && has(&said[0].1, &format!("lico local-key set {}", fake.addr())), "{said:?}");
    assert_eq!(chat_reqs(&fake).len(), 1, "no second request without a key");
    assert_eq!(rig.record(), vec![Message::User("hello".into())]);
    link.stop();
}

#[test]
fn a_server_that_cuts_the_answer_or_is_gone_is_said_and_the_next_message_tries_again() {
    let fake = Fake::start(Script::new().times(1, "POST", CHAT, Behaviour::Close).on("POST", CHAT, sse(&[text("back again"), Piece::Finish("stop".into()), Piece::End]))).unwrap();
    let rig = rig("gone", fake.addr(), Api::OpenAi, 0);
    let mut link = start(&rig, &Arc::new(MemKeys::default()));
    link.send_input("r1", "first").unwrap();
    rig.wait_turns(1);
    assert!(has(&rig.last_lines(), "[turn failed]") && has(&rig.last_lines(), "the answer was cut"), "{:?}", rig.last_lines());
    link.send_input("r2", "second").unwrap();
    rig.wait_turns(2);
    assert!(has(&rig.agent(), "back again"), "the session recovered on the next message");
    // nobody listens at all
    let addr = fake.addr();
    fake.stop();
    link.send_input("r3", "third").unwrap();
    rig.wait_turns(3);
    assert!(has(&rig.last_lines(), &format!("no server at {addr}")), "{:?}", rig.last_lines());
    let oks: Vec<bool> = rig.said.lock().unwrap().finished.iter().map(|f| f.0).collect();
    assert_eq!(oks, [false, true, false], "the host is told which turns ended well");
    link.stop();
}

#[test]
fn a_stop_cancels_a_running_stream_within_about_a_second_keeps_the_record_and_a_purge_removes_it() {
    let fake = Fake::start(Script::new().on("POST", CHAT, Behaviour::Answer(Reply::sse(openai_sse(&[text("first line\n"), text("b"), Piece::End])).ending(Ending::Silent(2))))).unwrap();
    let rig = rig("stop", fake.addr(), Api::OpenAi, 0);
    let mut link = start(&rig, &Arc::new(MemKeys::default()));
    link.send_input("r1", "go on").unwrap();
    let end = Instant::now() + Duration::from_secs(5);
    while chat_reqs(&fake).is_empty() || !has(&rig.agent(), "first line") {
        assert!(Instant::now() < end, "the stream did not start");
        std::thread::sleep(Duration::from_millis(20));
    }
    let started = Instant::now();
    link.stop();
    rig.wait_turns(1);
    assert!(started.elapsed() < Duration::from_millis(2500), "the worker did not stop in time: {:?}", started.elapsed());
    assert_eq!(rig.last_lines(), ["[turn stopped]"]);
    assert_eq!(rig.record(), vec![Message::User("go on".into())], "the cut answer was not kept");
    assert_eq!(link.send_input("r2", "more"), Err("session_disconnected"), "a stopped session takes no more input");
    assert!(rig.record.exists());
    link.purge();
    assert!(!rig.record.exists(), "a purge removes the record with the session");
}

#[test]
fn an_interrupt_ends_the_turn_that_runs_and_the_session_answers_the_next_message() {
    let slow = Reply::sse(openai_sse(&[text("slow\n"), Piece::End])).ending(Ending::Silent(1));
    let fake = Fake::start(Script::new().times(1, "POST", CHAT, Behaviour::Answer(slow)).on("POST", CHAT, sse(&[text("here"), Piece::Finish("stop".into()), Piece::End]))).unwrap();
    let rig = rig("interrupt", fake.addr(), Api::OpenAi, 0);
    let mut link = start(&rig, &Arc::new(MemKeys::default()));
    link.send_input("r1", "go on").unwrap();
    let end = Instant::now() + Duration::from_secs(5);
    while chat_reqs(&fake).is_empty() {
        assert!(Instant::now() < end, "the turn did not start");
        std::thread::sleep(Duration::from_millis(20));
    }
    let asked = Instant::now();
    assert_eq!(link.interrupt(), Ok(()));
    rig.wait_turns(1);
    assert!(asked.elapsed() < Duration::from_millis(2500), "the turn did not end in time: {:?}", asked.elapsed());
    assert_eq!(rig.last_lines(), ["[turn stopped]"]);
    link.send_input("r2", "and now").unwrap();
    rig.wait_turns(2);
    assert_ne!(rig.last_lines(), ["[turn stopped]"], "the stop was for the turn it was asked in");
    assert_eq!(chat_reqs(&fake).len(), 2);
    link.stop();
}

#[test]
fn messages_wait_in_line_for_the_turn_that_runs_and_a_second_start_on_the_same_record_shows_the_model_the_earlier_turns() {
    let fake = Fake::start(Script::new().on("POST", CHAT, Behaviour::Answer(Reply::sse(openai_sse(&[text("slow\n"), Piece::End])).ending(Ending::Silent(2))))).unwrap();
    let rig = rig("busy", fake.addr(), Api::OpenAi, 0);
    let mut link = start(&rig, &Arc::new(MemKeys::default()));
    link.send_input("r0", "in the turn").unwrap();
    let end = Instant::now() + Duration::from_secs(5);
    while chat_reqs(&fake).is_empty() {
        assert!(Instant::now() < end, "the first turn did not start");
        std::thread::sleep(Duration::from_millis(20));
    }
    for n in 1..=100 {
        assert_eq!(link.send_input(&format!("r{n}"), "waiting"), Ok(()), "message {n}");
    }
    link.stop();
    rig.wait_turns(1);

    let fake = Fake::start(Script::new().on("POST", CHAT, sse(&[text("noted"), Piece::Finish("stop".into()), Piece::End]))).unwrap();
    let rig = self::rig("resume", fake.addr(), Api::OpenAi, 0);
    let keys = Arc::new(MemKeys::default());
    let mut link = start(&rig, &keys);
    link.send_input("r1", "remember the number 42").unwrap();
    rig.wait_turns(1);
    link.stop();
    let mut again = start(&rig, &keys);
    again.send_input("r2", "what was the number").unwrap();
    rig.wait_turns(2);
    let second = body(&fake, 1);
    assert_eq!(roles(&second), ["system", "user", "assistant", "user"]);
    assert_eq!(second["messages"][1]["content"], "remember the number 42");
    again.stop();
}

#[test]
fn a_torn_last_line_of_the_record_is_cut_and_said_and_a_damaged_record_is_refused_and_said() {
    let fake = Fake::start(Script::new().on("POST", CHAT, sse(&[text("ok"), Piece::Finish("stop".into()), Piece::End]))).unwrap();
    let rig = rig("damage", fake.addr(), Api::OpenAi, 0);
    let keys = Arc::new(MemKeys::default());
    let mut link = start(&rig, &keys);
    link.send_input("r1", "one").unwrap();
    rig.wait_turns(1);
    link.stop();
    let good = std::fs::read(&rig.record).unwrap();
    let mut torn = good.clone();
    torn.extend_from_slice(b"{\"v\":1,\"t\":\"user\",\"te");
    std::fs::write(&rig.record, &torn).unwrap();
    let mut again = Local::new(keys.clone()).start(rig.clone()).unwrap();
    assert!(has(&rig.notes(), "unfinished message of the record"), "{:?}", rig.notes());
    again.stop();
    let mut bad = good;
    bad.splice(0..0, b"not json\n".iter().copied());
    std::fs::write(&rig.record, &bad).unwrap();
    assert_eq!(Local::new(keys).start(rig.clone()).err(), Some("bad_request"));
    assert!(has(&rig.notes(), "cannot be opened") && has(&rig.notes(), "line 1 is damaged"), "{:?}", rig.notes());

    // a session the host cannot begin (no target chosen) is refused with the host's own word and nothing is started
    struct Refusing;
    impl Surface for Refusing {
        fn begin(&self) -> Result<Begin, &'static str> {
            Err("bad_request")
        }
        fn note(&self, _: &str) {
            panic!("nothing is said before a session began");
        }
        fn agent_line(&self, _: &str) {}
        fn tools(&self, _vision: bool) -> Vec<ToolDef> {
            Vec::new()
        }
        fn call(&self, _: &str, _: &Map<String, Value>, _vision: bool) -> Result<Answer, String> {
            Err(String::new())
        }
        fn finish(&self, _: bool, _: &[String]) {}
    }
    assert_eq!(Local::new(Arc::new(MemKeys::default())).start(Arc::new(Refusing)).err(), Some("bad_request"));
}

#[test]
fn a_server_that_cannot_call_tools_is_asked_again_without_them_and_the_session_stays_text_only() {
    let fake = Fake::start(
        Script::new()
            .times(1, "POST", CHAT, Behaviour::Answer(Reply::json(400, &openai_error("registry.ollama.ai/library/gemma does not support tools", ""))))
            .on("POST", CHAT, sse(&[text("plain answer"), Piece::Finish("stop".into()), Piece::End])),
    )
    .unwrap();
    let rig = rig("chatonly", fake.addr(), Api::OpenAi, 0);
    let mut link = start(&rig, &Arc::new(MemKeys::default()));
    link.send_input("r1", "hello").unwrap();
    rig.wait_turns(1);
    assert_eq!(chat_reqs(&fake).len(), 2);
    assert!(body(&fake, 0).get("tools").is_some() && body(&fake, 1).get("tools").is_none());
    assert!(has(&rig.notes(), "text only") && has(&rig.agent(), "plain answer"));
    link.send_input("r2", "again").unwrap();
    rig.wait_turns(2);
    assert!(body(&fake, 2).get("tools").is_none(), "the session stays text only");
    link.stop();
}

#[test]
fn an_old_part_of_the_conversation_that_no_longer_fits_the_window_is_left_out_and_said_and_a_message_too_big_for_it_is_refused() {
    let fake = Fake::start(Script::new().on("POST", CHAT, sse(&[text("ok"), Piece::Finish("stop".into()), Piece::End]))).unwrap();
    let rig = rig("window", fake.addr(), Api::OpenAi, 4096);
    let mut link = start(&rig, &Arc::new(MemKeys::default()));
    for n in 1..=4 {
        link.send_input(&format!("r{n}"), &format!("{n}{}", "x".repeat(3000))).unwrap();
        rig.wait_turns(n);
    }
    assert!(has(&rig.notes(), "oldest turns are no longer sent to the model"), "{:?}", rig.notes());
    let last = body(&fake, chat_reqs(&fake).len() - 1);
    let users = last["messages"].as_array().unwrap().iter().filter(|m| m["role"] == "user").count();
    assert!(users < 4 && last["messages"][1]["content"].as_str().unwrap().starts_with(&format!("{}", 4 - users + 1)), "whole oldest turns were dropped: {users} users");
    assert_eq!(rig.record().len(), 8, "nothing was dropped from the record");
    link.send_input("big", &"y".repeat(20_000)).unwrap();
    rig.wait_turns(5);
    assert!(has(&rig.last_lines(), "the window is 4096"), "{:?}", rig.last_lines());
    link.stop();
    // the window the person did not choose is 8,192 tokens
    let rig = self::rig("window_default", fake.addr(), Api::OpenAi, 0);
    let mut link = start(&rig, &Arc::new(MemKeys::default()));
    link.send_input("big", &"z".repeat(40_000)).unwrap();
    rig.wait_turns(1);
    assert!(has(&rig.last_lines(), "the window is 8192"), "{:?}", rig.last_lines());
    link.stop();
}

#[test]
fn for_an_ollama_server_the_window_and_tool_support_are_asked_of_the_server_when_the_person_gave_none() {
    let show = json!({"capabilities": ["completion"], "model_info": {"llama.context_length": 2048}}).to_string();
    let fake = Fake::start(
        Script::new()
            .on("POST", "/api/show", Behaviour::Answer(Reply::json(200, &show)))
            .on("POST", "/api/chat", Behaviour::Answer(Reply::ndjson(ollama_ndjson(&[text("hi from ollama"), Piece::End])))),
    )
    .unwrap();
    let rig = rig("ollama", fake.addr(), Api::Ollama, 0);
    let mut link = start(&rig, &Arc::new(MemKeys::default()));
    link.send_input("r1", "hello").unwrap();
    rig.wait_turns(1);
    assert!(has(&rig.notes(), "cannot call tools") && has(&rig.agent(), "hi from ollama"), "{:?}", rig.said.lock().unwrap());
    let chat = fake.requests().into_iter().find(|r| r.path == "/api/chat").unwrap();
    let sent: Value = serde_json::from_slice(&chat.body).unwrap();
    assert!(sent.get("tools").is_none(), "the model said it has no tools");
    assert_eq!(sent["options"]["num_ctx"], 2048, "the window is the model's own");
    link.stop();
    // a window the person chose is not overruled by the server
    let rig = self::rig("ollama_chosen", fake.addr(), Api::Ollama, 4096);
    let mut link = start(&rig, &Arc::new(MemKeys::default()));
    link.send_input("r1", "hello again").unwrap();
    rig.wait_turns(1);
    let chat = fake.requests().into_iter().filter(|r| r.path == "/api/chat").last().unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&chat.body).unwrap()["options"]["num_ctx"], 4096);
    link.stop();
}

#[test]
fn openai_server_reads_v1_models_context_window_and_remote_ssh_never_reads_local_keyring() {
    let models = json!({"object": "list", "data": [{"id": "fake", "context_length": 262144, "capabilities": {"limits": {"context_window": 262144, "tools": true}}}]}).to_string();
    let fake = Fake::start(
        Script::new()
            .on("GET", "/v1/models", Behaviour::Answer(Reply::json(200, &models)))
            .on("POST", CHAT, sse(&[text("fits in 262k"), Piece::Finish("stop".into()), Piece::End])),
    )
    .unwrap();
    let rig = rig("openai_262k", fake.addr(), Api::OpenAi, 0);
    let mut link = start(&rig, &Arc::new(MemKeys::default()));
    // > 8192 estimated tokens (40,000 ASCII chars ~= 11,428 tokens) would fail under 8192 default, succeeds under 262144
    link.send_input("r1", &"a".repeat(40_000)).unwrap();
    rig.wait_turns(1);
    assert!(has(&rig.agent(), "fits in 262k"), "{:?}", rig.said.lock().unwrap());
    // Too-large prompt still reports the detected 262144 window in ModelError::TooBig
    link.send_input("r2", &"b".repeat(1_000_000)).unwrap();
    rig.wait_turns(2);
    assert!(has(&rig.last_lines(), "the window is 262144"), "{:?}", rig.last_lines());
    link.stop();

    // Tunneled ssh_host target must NEVER consult local keyring even if a key exists for that ephemeral addr and server returns 401
    let fake = Fake::start(Script::new().on("POST", CHAT, Behaviour::Answer(Reply::json(401, &openai_error("Unauthorized", "invalid_api_key"))))).unwrap();
    let keys = Arc::new(MemKeys::default());
    keys.0.lock().unwrap().insert(fake.addr(), "MUST-NOT-BE-SENT".into());
    let dir = std::env::temp_dir().join(format!("lico-local-contract-ssh-{}", std::process::id()));
    let rig = Arc::new(Rig {
        record: dir.join("local").join("s_ssh.jsonl"),
        dir,
        target: Target { ssh_host: Some("gpu-box".into()), ..Target::simple(fake.addr(), Api::OpenAi, "fake") },
        connect_addr: None,
        cwd: None,
        said: Mutex::default(),
        turn_done: Condvar::new(),
        answers: Mutex::default(),
    });
    let mut link = start(&rig, &keys);
    link.send_input("r1", "hello").unwrap();
    rig.wait_turns(1);
    assert_eq!(chat_reqs(&fake).len(), 1, "no retry with keyring secret for an SSH tunnel");
    assert!(has(&rig.last_lines(), "only keyless remote servers are supported over SSH"), "{:?}", rig.last_lines());
    assert!(!rig.everything().contains("MUST-NOT-BE-SENT"));
    link.stop();

    // connect_addr routes HTTP traffic to the tunnel socket while end_lines displays target.ssh_host + target.addr
    let gone_fake = Fake::start(Script::new()).unwrap();
    let unreachable_port = gone_fake.addr().port();
    gone_fake.stop();
    let dir2 = std::env::temp_dir().join(format!("lico-local-contract-tun-{}", std::process::id()));
    let remote_target = format!("127.0.0.1:{unreachable_port}").parse().unwrap();
    let rig2 = Arc::new(Rig {
        record: dir2.join("local").join("s_tun.jsonl"),
        dir: dir2,
        target: Target { ssh_host: Some("gpu-box".into()), ..Target::simple(remote_target, Api::OpenAi, "fake") },
        connect_addr: Some(fake.addr()),
        cwd: None,
        said: Mutex::default(),
        turn_done: Condvar::new(),
        answers: Mutex::default(),
    });
    let mut link2 = start(&rig2, &keys);
    link2.send_input("r1", "via tunnel").unwrap();
    rig2.wait_turns(1);
    assert_eq!(chat_reqs(&fake).len(), 2, "HTTP routed to connect_addr while target.addr holds remote port");
    let gone_rig = Arc::new(Rig {
        record: rig2.record.with_file_name("s_gone.jsonl"),
        dir: rig2.dir.clone(),
        target: Target { ssh_host: Some("gpu-box".into()), ..Target::simple(remote_target, Api::OpenAi, "fake") },
        connect_addr: Some(remote_target),
        cwd: None,
        said: Mutex::default(),
        turn_done: Condvar::new(),
        answers: Mutex::default(),
    });
    let mut link3 = start(&gone_rig, &keys);
    link3.send_input("r1", "hello").unwrap();
    gone_rig.wait_turns(1);
    let expected = format!("gpu-box (127.0.0.1:{unreachable_port})");
    assert!(has(&gone_rig.last_lines(), &expected), "{:?}", gone_rig.last_lines());
    link2.stop();
    link3.stop();
}

#[test]
fn system_prompt_grounds_ssh_host_and_cwd_and_forbids_vision_fabrication() {
    let fake = Fake::start(Script::new().on("POST", CHAT, sse(&[text("ok"), Piece::Finish("stop".into()), Piece::End]))).unwrap();
    let dir_remote = std::env::temp_dir().join(format!("lico-local-contract-cwd-remote-{}", std::process::id()));
    let remote_rig = Arc::new(Rig {
        record: dir_remote.join("local").join("s_cwd_r.jsonl"),
        dir: dir_remote,
        target: Target { ssh_host: Some("gpu-box".into()), ..Target::simple(fake.addr(), Api::OpenAi, "fake") },
        connect_addr: None,
        cwd: Some("/srv/user".into()),
        said: Mutex::default(),
        turn_done: Condvar::new(),
        answers: Mutex::default(),
    });
    let mut link = start(&remote_rig, &Arc::new(MemKeys::default()));
    link.send_input("r1", "where am i?").unwrap();
    remote_rig.wait_turns(1);
    let sys_remote = body(&fake, 0)["messages"][0]["content"].as_str().unwrap().to_string();
    assert!(sys_remote.contains("gpu-box") && sys_remote.contains("/srv/user") && sys_remote.contains("gpu-box:/srv/user"), "{sys_remote}");
    assert!(sys_remote.contains("cannot see images or screenshots"), "{sys_remote}");
    link.stop();

    let dir_local = std::env::temp_dir().join(format!("lico-local-contract-cwd-local-{}", std::process::id()));
    let local_rig = Arc::new(Rig {
        record: dir_local.join("local").join("s_cwd_l.jsonl"),
        dir: dir_local,
        target: Target::simple(fake.addr(), Api::OpenAi, "fake"),
        connect_addr: None,
        cwd: Some("/work/app".into()),
        said: Mutex::default(),
        turn_done: Condvar::new(),
        answers: Mutex::default(),
    });
    let mut link2 = start(&local_rig, &Arc::new(MemKeys::default()));
    link2.send_input("r1", "where am i?").unwrap();
    local_rig.wait_turns(1);
    let sys_local = body(&fake, 1)["messages"][0]["content"].as_str().unwrap().to_string();
    assert!(sys_local.contains("local machine") && sys_local.contains("/work/app"), "{sys_local}");
    assert!(!sys_local.contains("gpu-box"), "{sys_local}");
    link2.stop();
}

#[test]
fn vision_models_and_inference_controls_send_images_tool_blocks_and_choose_effort() {
    let models_json = json!({
        "object": "list",
        "data": [{
            "id": "fake",
            "capabilities": {
                "vision": true,
                "structures": true,
                "input_types": ["text", "image"],
                "limits": {"context_window": 262144, "tools": true, "max_images_per_request": 2},
                "reasoning": {"supported_efforts": ["xhigh", "high", "low", "none"]}
            }
        }]
    })
    .to_string();
    let fake = Fake::start(
        Script::new()
            .on("GET", "/v1/models", Behaviour::Answer(Reply::json(200, &models_json)))
            .times(1, "POST", CHAT, sse(&[Piece::Call { id: Some("c1".into()), name: "alpha".into(), args: "{}".into(), split: 0 }, Piece::Finish("tool_calls".into()), Piece::End]))
            .times(1, "POST", CHAT, sse(&[text("round2"), Piece::Finish("stop".into()), Piece::End]))
            .on("POST", CHAT, sse(&[text("round3"), Piece::Finish("stop".into()), Piece::End])),
    )
    .unwrap();
    let mut rig = self::rig("vision", fake.addr(), Api::OpenAi, 0);
    Arc::get_mut(&mut rig).unwrap().target = Target {
        ssh_host: Some("gpu-box".into()),
        pane_host: PaneHost::Local,
        effort: Some("low".into()),
        response_format: Some("json_object".into()),
        ..Target::simple(fake.addr(), Api::OpenAi, "fake")
    };
    Arc::get_mut(&mut rig).unwrap().cwd = Some("/work/app".into());
    rig.answer_with(Ok(Answer::Blocks(vec![
        AnswerBlock::Text("{\"ok\":true}".into()),
        AnswerBlock::Image { mime: "image/png".into(), data: "QUJD".into() },
    ])));
    let mut link = start(&rig, &Arc::new(MemKeys::default()));
    assert!(link.takes_images());
    link.send_input_with_images(
        "r1",
        "inspect",
        vec![InputImage { mime: "image/png".into(), data: "MTIz".into(), size: 3 }],
    )
    .unwrap();
    rig.wait_turns(1);
    let r1 = body(&fake, 0);
    let sys = r1["messages"][0]["content"].as_str().unwrap();
    assert!(sys.contains("local machine") && sys.contains("inspect images attached"), "{sys}");
    assert_eq!(r1["reasoning_effort"], json!("low"));
    assert_eq!(r1["response_format"], json!({"type": "json_object"}));
    assert_eq!(r1["messages"][1]["content"][1]["image_url"]["url"], json!("data:image/png;base64,MTIz"));
    let r2 = body(&fake, 1);
    assert_eq!(r2["messages"][4]["content"][1]["image_url"]["url"], json!("data:image/png;base64,QUJD"));
    assert!(!rig.record().iter().any(|m| matches!(m, Message::UserParts { .. })));

    link.choose("", "effort", "none").unwrap();
    link.send_input("r2", "fast pass").unwrap();
    rig.wait_turns(2);
    let r3 = body(&fake, 2);
    assert_eq!(r3["reasoning_effort"], json!("none"));
    assert_eq!(r3["chat_template_kwargs"], json!({"enable_thinking": false}));
    link.stop();
}

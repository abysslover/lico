//! What is written down of agy (its record, the recorded turns, the stand-in) agrees with itself and with what the host does. The installed agy is not asked: it updates itself.

use lico_stage::agy::{agy_host, answers, idle, program, say, starts};
use lico_stage::proc::run;
use lico_stage::provider_record::{json_of, record_of};
use lico_stage::{calls, lines, new_session, received, repo, texts_of, wait_for, wait_until, Folder, COMMAND};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

/// The version the record describes: a record of another version is made again as a whole.
const PINNED: &str = "1.5.28";
const BYPASS: &str = "--dangerously-skip-permissions";
/// The longest name the host takes over from the program, in characters.
const LONGEST_NAME: usize = 60;

fn recorded(name: &str) -> Value {
    json_of(&repo().join("tests/fixtures/agy_acp").join(format!("{name}.json")))
}

/// The stand-in, spoken to without a host.
struct Direct {
    child: Child,
    input: Option<ChildStdin>,
    output: Receiver<String>,
    asked: u64,
}

impl Direct {
    fn new(folder: &Folder) -> Direct {
        let mut child = program(folder).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let (input, lines) = (child.stdin.take(), BufReader::new(child.stdout.take().unwrap()).lines());
        let (said, output) = channel();
        std::thread::spawn(move || lines.map_while(Result::ok).try_for_each(|line| said.send(line)));
        let mut direct = Direct { child, input, output, asked: 0 };
        assert_eq!(direct.call("initialize", json!({"protocolVersion": 1})).0["result"]["agentInfo"]["version"], PINNED);
        direct
    }

    /// The answer, and the updates that came before it.
    #[track_caller]
    fn call(&mut self, method: &str, params: Value) -> (Value, Vec<Value>) {
        self.asked += 1;
        writeln!(self.input.as_mut().unwrap(), "{}", json!({"jsonrpc": "2.0", "id": self.asked, "method": method, "params": params})).unwrap();
        let mut before = Vec::new();
        loop {
            let message: Value = serde_json::from_str(&self.output.recv_timeout(COMMAND).expect("the program ended or does not answer")).unwrap();
            if message["id"] == self.asked {
                return (message, before);
            }
            before.push(message["params"]["update"].clone());
        }
    }

    #[track_caller]
    fn refusal(&mut self, method: &str, params: Value) -> i64 {
        self.call(method, params).0["error"]["code"].as_i64().unwrap()
    }
}

impl Drop for Direct {
    fn drop(&mut self) {
        drop(self.input.take());
        let end = Instant::now() + COMMAND;
        while matches!(self.child.try_wait(), Ok(None)) {
            if Instant::now() > end {
                let _ = self.child.kill();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[test]
fn the_record_is_of_one_version_says_what_nobody_has_seen_and_is_how_the_host_starts_agy() {
    let record = record_of("agy");
    assert!(record["version"]["pinned"] == true && record["version"]["cli"] == PINNED, "{}", record["version"]);
    assert!(!record["unverified"].as_array().unwrap().is_empty());
    let unsupported = record["unsupported"].as_array().unwrap();
    assert!(!unsupported.is_empty() && unsupported.iter().all(|one| one["reason"].as_str().is_some_and(|reason| !reason.is_empty())), "{unsupported:?}");
    let launch = record["launch"]["argv"].as_array().unwrap();
    assert!(record["launch"]["never"].as_array().unwrap().contains(&json!(BYPASS)) && !launch.contains(&json!(BYPASS)), "{}", record["launch"]);

    let folder = Folder::new();
    let host = agy_host(&folder);
    let mut conn = host.conn();
    new_session(&mut conn, "agy", json!({}));
    let greeted = wait_for(|| calls(&folder, "agy", "initialize").pop());
    assert_eq!(greeted["clientCapabilities"], record["client_capabilities_offered"]);
    let started = starts(&folder)[0]["argv"].as_array().unwrap().clone();
    assert!(started.ends_with(&launch[1..]) && !started.contains(&json!(BYPASS)), "{started:?}");
}

#[test]
fn the_recorded_turns_say_that_they_are_not_verified_and_hold_the_answer_that_was_given() {
    for name in ["turn_with_permission", "turn_signed_out", "resume_with_replay"] {
        let data = recorded(name);
        assert!(!data["unverified"].as_array().unwrap().is_empty() && data["source"].as_str().unwrap().contains("unverified"), "{name}");
    }
    let data = recorded("turn_with_permission");
    let given: Vec<&Value> = data["stream"].as_array().unwrap().iter().filter(|step| step["dir"] == "host" && step["msg"].get("result").is_some()).map(|step| &step["msg"]).collect();
    assert_eq!(given, [&data["answers"]["allow"]]);
}

#[test]
fn a_recorded_turn_becomes_its_recorded_lines_when_the_person_allows_it_and_says_so_when_not() {
    let data = recorded("turn_with_permission");
    let denied = json!(["[session started] model=gemini-4-neon-high", "I will list the files.", "One moment", "$ ls -la", "[tool error]", "The command was not run.", "[turn completed]"]);
    for (what, want) in [("allow", &data["records"]), ("deny", &denied)] {
        let folder = Folder::new();
        let host = agy_host(&folder);
        let mut conn = host.conn();
        let (sid, generation) = new_session(&mut conn, "agy", json!({"mode": "default"}));
        texts_of(&host.log, &sid, want[0].as_str().unwrap()); // the program has started: what is said earlier comes before that line
        say(&mut conn, &sid, generation, "fx", "fixture");
        let waiting = wait_for(|| conn.session(&sid)["approvals"].as_array().filter(|all| !all.is_empty()).cloned());
        let prompts: Vec<&Value> = waiting.iter().map(|one| &one["prompt"]).collect();
        assert_eq!(prompts, [&data["approvals"][0]["prompt"]]);
        conn.ok(json!({"op": "approval.answer", "session": sid, "generation": generation, "approval_id": waiting[0]["approval_id"], "answer": what}));
        texts_of(&host.log, &sid, "[turn completed]");
        idle(&mut conn, &sid);
        let said: Vec<String> = lines(&host.log, &sid).into_iter().skip_while(|line| want[0] != line.as_str()).filter(|line| line != "[person]" && line != ">> fixture").collect();
        assert_eq!(json!(said), *want, "{what}");
        assert_eq!(answers(&folder), [data["answers"][what].clone()], "{what}");
    }
}

#[test]
fn every_reason_for_which_a_turn_can_stop_is_said_as_the_record_says_and_an_unknown_one_is_a_failure() {
    let record = record_of("agy");
    let mut all: Vec<(Value, String)> = record["stop_reasons"].as_object().unwrap().iter().map(|(reason, said)| (json!({"stopReason": reason}), said.as_str().unwrap().trim_matches('`').to_string())).collect();
    assert!(all.len() >= 5, "{all:?}");
    all.push((json!({"stopReason": format!("x\x1b[31m{}", "y".repeat(500))}), format!("[turn failed] x{}", "y".repeat(LONGEST_NAME - 1))));
    all.push((json!({}), "[turn failed] no stop reason".into()));
    let folder = Folder::new();
    let host = agy_host(&folder);
    let mut conn = host.conn();
    let (sid, generation) = new_session(&mut conn, "agy", json!({}));
    let ends = || lines(&host.log, &sid).into_iter().filter(|line| line.starts_with("[turn ")).collect::<Vec<_>>();
    for (n, (result, _)) in all.iter().enumerate() {
        say(&mut conn, &sid, generation, &format!("s{n}"), &format!("stop:{result}"));
        wait_until(|| ends().len() > n);
        idle(&mut conn, &sid);
    }
    assert_eq!(ends(), all.into_iter().map(|(_, said)| said).collect::<Vec<_>>());
}

#[test]
fn the_stand_in_keeps_a_conversation_over_its_end_says_it_again_for_a_load_only_and_refuses_as_the_installed_program() {
    let folder = Folder::new();
    let codes = record_of("agy")["observed_without_credentials"]["errors"].take();
    let words = |text: &str| json!([{"type": "text", "text": text}]);
    let mut first = Direct::new(&folder);
    let sid = first.call("session/new", json!({"cwd": folder.path(), "mcpServers": []})).0["result"]["sessionId"].clone();
    // what follows the answer to `session/new` arrives before the next one
    let (done, said) = first.call("session/prompt", json!({"sessionId": sid, "prompt": words("hello")}));
    assert_eq!(done["result"], json!({"stopReason": "end_turn"}));
    let mut kinds: Vec<&Value> = said.iter().map(|update| &update["sessionUpdate"]).collect();
    assert_eq!(kinds.pop().unwrap(), "agent_message_chunk");
    assert_eq!(json!(kinds), record_of("agy")["observed_without_credentials"]["session/new"]["notifications_after"]);
    assert_eq!(first.refusal("session/prompt", json!({"sessionId": sid, "prompt": words("authfail")})), -32000);
    assert_eq!(first.refusal("session/prompt", json!({"sessionId": "nope", "prompt": []})), codes["session/prompt to an unknown session"]);
    assert_eq!(first.refusal("nonsense/method", json!({})), codes["an unknown method"]);
    drop(first);

    let mut second = Direct::new(&folder);
    let open = |session: &Value| json!({"sessionId": session, "cwd": folder.path(), "mcpServers": []});
    let (loaded, again) = second.call("session/load", open(&sid));
    assert!(loaded.get("result").is_some_and(Value::is_null), "{loaded}");
    assert_eq!(again.iter().map(|update| update["content"]["text"].as_str().unwrap()).collect::<Vec<_>>(), ["hello", "echo: hello"]);
    let (resumed, nothing) = second.call("session/resume", open(&sid));
    assert!(resumed["result"] == json!({}) && nothing.is_empty(), "{resumed} {nothing:?}");
    assert_eq!(second.refusal("session/load", open(&json!("nope"))), codes["session/load of an unknown session"]);
    assert_eq!(second.refusal("session/resume", open(&json!("nope"))), codes["session/resume of an unknown session"]);
    drop(second);
    assert!(received(&folder, "agy").exists());
    let version = run(program(&folder).arg("--version"), COMMAND);
    assert_eq!(String::from_utf8(version.stdout).unwrap().trim(), PINNED);
}

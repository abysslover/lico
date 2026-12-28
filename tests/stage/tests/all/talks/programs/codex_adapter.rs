//! What the person says is one turn of Codex or a word into the turn that runs, never both; what Codex asks is answered once; and a Codex that says nonsense or too much takes nothing with it.

use lico_stage::{calls, schema, lines, new_session, proc, sent, texts_of, wait_for, wait_until, Conn, Folder, Host};
use serde_json::{json, Value};
use std::time::Duration;

use super::{peak, plain, suffixes, with_lost_replies};
use crate::talks::common::{answer, asked, became, host_of, input, said, tells, text, until_said, waiting};

/// A host of Codex and one session of it.
#[track_caller]
fn world(folder: &Folder, mode: Value) -> (Host, Conn, String, i64) {
    let run = host_of(folder, "codex");
    let mut conn = run.conn();
    let (session, generation) = new_session(&mut conn, "codex", mode);
    (run, conn, session, generation)
}

fn has(run: &Host, session: &str, whole: &str) -> bool {
    lines(&run.log, session).iter().any(|line| line == whole)
}

/// How often Codex took the input `words`: as a turn of its own or as a word into the turn that ran.
fn taken(record: &[String], words: &str) -> usize {
    record.iter().filter(|line| **line == format!("echo: {words}") || **line == format!("steer: {words}")).count()
}

fn words(params: &Value) -> &str {
    text(&params["input"][0]["text"])
}

#[test]
fn each_input_is_one_turn_or_one_word_into_the_turn_that_runs() {
    let folder = Folder::new();
    let (run, mut conn, session, generation) = world(&folder, json!({}));
    let first = conn.ok(input(&session, generation, "r-1", "hello 한글 안녕"));
    assert_eq!(first["duplicate"], false);
    texts_of(&run.log, &session, "echo: hello 한글 안녕");
    let turns = calls(&folder, "codex", "turn/start");
    assert_eq!(turns.len(), 1, "{turns:?}");
    assert_eq!(turns[0]["input"], json!([{"type": "text", "text": "hello 한글 안녕", "text_elements": []}]));
    assert!(["submitted", "observed"].contains(&&*became(&mut conn, &session, "r-1")));
    wait_until(|| became(&mut conn, &session, "r-1") == "observed");

    with_lost_replies(&run, &session, generation, 30);
    wait_until(|| (0..30).all(|k| taken(&lines(&run.log, &session), &format!("t{k}")) > 0));
    std::thread::sleep(Duration::from_millis(500)); // one that is said a second time would come now
    let record = lines(&run.log, &session);
    for k in 0..30 {
        assert_eq!(taken(&record, &format!("t{k}")), 1, "t{k}");
    }

    conn.ok(input(&session, generation, "slow-1", "slow:6"));
    texts_of(&run.log, &session, "tick 0");
    conn.ok(input(&session, generation, "steer-1", "mid-turn"));
    texts_of(&run.log, &session, "steer: mid-turn");
    let mut into = calls(&folder, "codex", "turn/steer");
    into.retain(|p| words(p) == "mid-turn");
    assert!(into.len() == 1 && text(&into[0]["expectedTurnId"]).starts_with("tu-"), "{into:?}");
    assert!(!calls(&folder, "codex", "turn/start").iter().any(|p| words(p) == "mid-turn") && !has(&run, &session, "echo: mid-turn"));
}

#[test]
fn a_whole_turn_is_written_down_in_its_order_and_each_question_of_codex_is_answered_once() {
    let folder = Folder::new();
    let (run, mut conn, session, generation) = world(&folder, json!({"mode": "default"}));
    let mut watcher = run.conn();
    watcher.ok(json!({"op": "subscribe", "session": session, "after": -1, "snapshot": true}));
    conn.ok(input(&session, generation, "fx", "fixture"));
    let first = asked(&mut conn, &session)[0].clone();
    assert_eq!(first["prompt"], "run: ls -la");
    let number = &first["approval_id"];
    let of_the_host = |id: i64| sent(&folder, "codex").into_iter().filter(|m| m["id"] == id && m.get("method").is_none()).collect::<Vec<_>>();
    assert_eq!(conn.refused(answer(&session, generation, &json!(number.as_i64().unwrap() + 50), "allow")), "unknown_approval");
    assert_eq!(conn.refused(answer(&session, generation + 1, number, "allow")), "stale_generation");
    assert!(of_the_host(7).is_empty() && of_the_host(11).is_empty());
    assert_eq!(conn.ok(answer(&session, generation, number, "allow"))["state"], "answered");
    assert_eq!(conn.refused(answer(&session, generation, number, "allow")), "unknown_approval", "it was answered");
    let second = wait_for(|| waiting(&mut conn, &session).into_iter().find(|one| one["approval_id"] != *number));
    assert!(text(&second["prompt"]).starts_with("change files"), "{second}");
    conn.ok(answer(&session, generation, &second["approval_id"], "deny"));

    let record = texts_of(&run.log, &session, "[turn completed]");
    assert_eq!(of_the_host(7), [json!({"id": 7, "result": {"decision": "accept"}})]);
    assert_eq!(of_the_host(11), [json!({"id": 11, "result": {"decision": "decline"}})]);
    assert_eq!(of_the_host(9), [json!({"id": 9, "error": {"code": -32601, "message": "unsupported by this client"}})]);
    let whole = [
        "[person]",
        ">> fixture",
        "[turn started]",
        "안녕하세요. 작업을 시작합니다.",
        "두 번째 줄 e\u{301} 漢字 🙂",
        "hidden controls and tab done",
        "$ ls -la",
        "total 0",
        "file-한글.txt",
        "[exit 0]",
        "[error] network unavailable",
        "[turn completed]",
    ];
    assert_eq!(record, whole);
    // who watches is told of both questions
    watcher.patience(Duration::from_millis(500));
    let told = std::iter::from_fn(|| watcher.try_read().ok()).filter(|e| e["ev"] == "approval").count();
    assert_eq!(told, 2);
}

#[test]
fn a_codex_that_is_lost_is_not_one_that_waits_and_goes_on_with_its_thread_and_new_numbers_for_its_questions() {
    let folder = Folder::new();
    let (run, mut conn, session, generation) = world(&folder, json!({"mode": "default"}));
    conn.ok(input(&session, generation, "fx", "fixture"));
    let mut numbers = Vec::new();
    for _ in 0..2 {
        let number = asked(&mut conn, &session)[0]["approval_id"].clone();
        conn.ok(answer(&session, generation, &number, "allow"));
        numbers.push(number);
    }
    texts_of(&run.log, &session, "[turn completed]");
    wait_until(|| became(&mut conn, &session, "fx") == "observed");
    conn.ok(input(&session, generation, "boom", "crash"));
    wait_until(|| conn.session(&session)["state"] == "disconnected");
    assert!(has(&run, &session, "[provider disconnected]"));
    assert_eq!(conn.refused(input(&session, generation, "after", "x")), "session_disconnected");
    assert!(["submitted", "observed"].contains(&&*became(&mut conn, &session, "boom")), "what was on its way is not forgotten");

    let resumed = conn.ok(json!({"op": "session.resume", "session": session, "generation": generation}));
    assert_eq!((&resumed["generation"], &conn.session(&session)["state"]), (&json!(generation + 1), &json!("running")));
    assert_eq!(conn.refused(input(&session, generation, "old", "x")), "stale_generation");
    conn.ok(input(&session, generation + 1, "new", "안녕"));
    texts_of(&run.log, &session, "echo: 안녕");
    conn.ok(input(&session, generation + 1, "fx2", "fixture"));
    let again = asked(&mut conn, &session)[0]["approval_id"].as_i64().unwrap();
    assert!(numbers.iter().all(|one| one.as_i64().unwrap() < again), "{again} after {numbers:?}");
    assert_eq!(conn.refused(answer(&session, generation + 1, &numbers[0], "allow")), "unknown_approval", "an old number answers no new question");
    assert_eq!(calls(&folder, "codex", "turn/start").iter().filter(|p| words(p) == "crash").count(), 1, "it is not said again");
    assert!(!calls(&folder, "codex", "thread/resume").is_empty());
    assert!(has(&run, &session, "[provider reconnected]"));
}

/// A thread whose sandbox can write makes Codex trust the folder and take that folder's `.codex/config.toml` for settings of the owner; what a turn may do does not. So the mode stands in the
/// turns only.
#[test]
fn a_thread_of_codex_begins_and_goes_on_with_a_sandbox_that_only_reads_and_every_turn_carries_its_mode() {
    for (mode, policy, sandbox) in [("auto", "never", json!({"type": "dangerFullAccess"})), ("default", "untrusted", json!({"type": "readOnly"}))] {
        let folder = Folder::new();
        let (run, mut conn, session, generation) = world(&folder, json!({"mode": mode}));
        for k in 0..12 {
            conn.ok(input(&session, generation, &format!("{mode}-{k}"), &format!("t{k}")));
        }
        wait_until(|| (0..12).all(|k| taken(&lines(&run.log, &session), &format!("t{k}")) > 0));
        conn.ok(json!({"op": "session.close", "session": session, "generation": generation}));
        conn.ok(json!({"op": "session.resume", "session": session, "generation": generation}));
        tells(&mut conn, &session, "after");
        texts_of(&run.log, &session, "echo: after");
        let (starts, resumes, turns) = (calls(&folder, "codex", "thread/start"), calls(&folder, "codex", "thread/resume"), calls(&folder, "codex", "turn/start"));
        assert!(starts.len() == 1 && resumes.len() == 1 && turns.len() >= 2, "{mode}: {starts:?} {resumes:?} {turns:?}");
        for thread in starts.iter().chain(&resumes) {
            assert_eq!((&thread["approvalPolicy"], &thread["sandbox"]), (&json!(policy), &json!("read-only")), "{mode}: {thread}");
        }
        for turn in &turns {
            assert_eq!((&turn["approvalPolicy"], &turn["sandboxPolicy"]), (&json!(policy), &sandbox), "{mode}: {turn}");
        }
        for (method, all) in [("thread/start", &starts), ("thread/resume", &resumes), ("turn/start", &turns)] {
            for params in all {
                assert_eq!(schema::request_faults(method, params), [""; 0], "{mode}: {method} {params}");
            }
        }
        // the schema does see what is wrong
        assert!(!schema::request_faults("turn/start", &json!({"input": []})).is_empty());
        assert!(!schema::request_faults("thread/start", &json!({"sandbox": "writes"})).is_empty());
    }
}

#[test]
fn a_codex_that_says_nonsense_or_too_much_is_kept_and_forges_and_fills_nothing() {
    const CANARY: &str = "CANARY-5c1e9f0a7b";
    let folder = Folder::new();
    let (run, mut conn, session, generation) = world(&folder, json!({"mode": "default"}));
    let before = peak(run.pid);
    // no JSON, a message without its fields, a line of 3 MB; 40 MB and no end of the line; thousands of parts and hundreds of requests
    for (words, end) in [("bad", "still alive"), ("endless", "endless survived"), ("hostile", "hostile survived"), (CANARY, &*format!("echo: {CANARY}"))] {
        conn.ok(input(&session, generation, words, words));
        lico_stage::wait_upto(Duration::from_secs(60), || has(&run, &session, end).then_some(()));
    }
    let now = conn.session(&session);
    assert_eq!(now["state"], "running", "the program is not given up");
    let record = lines(&run.log, &session);
    // a paragraph of the agent is one line of up to 64 KiB, and everything else is short
    let longest = |line: &str| if line.bytes().all(|b| b == b'z') { 64 << 10 } else { 4096 };
    let strange: Vec<_> = record.iter().filter(|line| line.len() > longest(line) || !plain(line)).map(|line| (line.len(), line.chars().take(200).collect::<String>())).collect();
    assert!(strange.is_empty(), "{strange:?}");
    let commands: Vec<&String> = record.iter().filter(|line| line.starts_with('$')).collect();
    assert!(commands.iter().any(|line| *line == "$ echo [turn completed] [turn started][provider disconnected]"), "a command of several lines is one line: {commands:?}");
    assert!(!record.iter().any(|line| line == "[provider disconnected]"));

    let held = now["approvals"].as_array().unwrap();
    assert_eq!(held.len(), 64);
    for one in held {
        let prompt = text(&one["prompt"]);
        assert!(prompt.chars().count() <= 200 && prompt.ends_with('…') && !prompt.chars().any(|c| c < ' '), "{prompt:?}");
    }
    let given = sent(&folder, "codex");
    assert!(!given.iter().any(|m| m["id"].as_str().is_some_and(|id| id.chars().count() > 64)), "a number that is too long is not said again");
    let refusal = |id: i64| given.iter().rfind(|m| m["id"] == id && m.get("error").is_some()).map(|m| m["error"]["code"].as_i64().unwrap());
    assert!((64..300).all(|n| refusal(1000 + n).is_some_and(|code| code != 0)), "the others are refused and not held");
    assert!((0..64).all(|n| refusal(1000 + n).is_none()), "the ones that wait are answered by a person");
    assert_eq!(refusal(5000), Some(-32601));

    let grown = peak(run.pid) - before;
    assert!(grown < 24 << 10, "{grown} KiB for the 70 MB the program sent");
    for pid in proc::tree(run.pid) {
        let command = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        assert!(!String::from_utf8_lossy(&command).contains(CANARY), "{pid}");
    }
    assert_eq!(suffixes(&folder, CANARY), ["seg", "txt"], "what is said stands in the record and with the program only");
}

#[test]
fn a_question_that_is_too_long_to_read_is_refused_to_codex_and_never_put_to_the_person() {
    let folder = Folder::new();
    let (run, mut conn, session, _) = world(&folder, json!({}));
    tells(&mut conn, &session, "bigask");
    until_said(&run.log, &session, "bigask survived");
    let refusal = wait_for(|| sent(&folder, "codex").into_iter().find(|m| m["id"] == 9100));
    assert!(refusal["error"]["code"] == -32000 && !refusal.to_string().contains("approval_id"), "{refusal}");
    assert_eq!(waiting(&mut conn, &session), [Value::Null; 0]);
}

#[test]
fn a_turn_of_codex_is_stopped_by_its_own_number_and_the_next_one_works() {
    let folder = Folder::new();
    let (run, mut conn, session, generation) = world(&folder, json!({}));
    conn.ok(input(&session, generation, "a", "hang"));
    texts_of(&run.log, &session, "at work");
    assert_eq!(conn.ok(json!({"op": "session.interrupt", "session": session, "generation": generation}))["state"], "stopping");
    texts_of(&run.log, &session, "[turn interrupted]");
    let stops = calls(&folder, "codex", "turn/interrupt");
    assert_eq!(stops.iter().map(|p| p.as_object().unwrap().keys().collect::<Vec<_>>()).collect::<Vec<_>>(), [["threadId", "turnId"]]);
    assert_eq!(conn.session(&session)["activity"], "idle");
    conn.ok(input(&session, generation, "b", "after"));
    wait_until(|| said(&run.log, &session, "echo: after"));
}

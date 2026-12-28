//! `session.continue` (M25-P19) on sessions that have no program: the refusals, the file and the first input of a continuation sent to a session a request made before, the verdict note,
//! and the two reads (the pages of a long record, the pages of its times). The making of the new session itself is `session_create`'s, tried with the real programs' doubles in
//! `tests/stage/tests/all/talks/goes_on/elsewhere.rs`.

use super::*;
use crate::session::Session;
use crate::test_shared::{world, World};
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

const T0: u64 = 1_795_000_000;

/// The reads and the waits are limited for the whole process ([`READERS`], [`WATCHERS`]), which is one host: the tests of this module, each a host of its own, go one after the other.
fn alone() -> std::sync::MutexGuard<'static, ()> {
    static ALONE: Mutex<()> = Mutex::new(());
    ALONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A session id of this module's tests: each test has its own, because the links are kept for the whole process.
fn id(n: u64) -> String {
    format!("s{:016x}", 0xc0de_0000_0000_0000u64 + n)
}

/// A Claude session with a short conversation in a folder, called `writer`.
fn source(w: &World, from: &str) {
    w.with(from, |s| {
        s.provider = "claude";
        s.settings.name = Some("writer".into());
        s.settings.cwd = Some("/work/proj".into());
        s.append_at(b"[session started] model=x".to_vec(), Some(T0));
        s.append_at(b">> fix the build".to_vec(), Some(T0 + 1));
        s.append_at(b"I looked at it.".to_vec(), Some(T0 + 2));
    });
}

/// A Codex session that an earlier request made from `from`.
fn receiver(w: &World, to: &str, from: &str) {
    w.with(to, |s| s.provider = "codex");
    LINKS.lock().unwrap().push(Link { new: to.to_string(), from: from.to_string(), kind: "codex" });
}

fn make(ids: &[&String]) -> World {
    world(&ids.iter().map(|id| id.as_str()).collect::<Vec<_>>())
}

fn code_in(path: &std::path::Path) -> String {
    let text = std::fs::read_to_string(path).unwrap();
    text.lines().find_map(|l| l.strip_prefix("code: ")).unwrap().to_string()
}

fn lines_of(w: &World, id: &str) -> Vec<String> {
    w.with(id, |s| s.window_after(-1).into_iter().map(|r| String::from_utf8_lossy(&r.1).to_string()).collect())
}

/// Wait up to five seconds for a line of the session's record to be `wanted`.
fn appears(w: &World, id: &str, wanted: &str) -> bool {
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        if lines_of(w, id).iter().any(|l| l == wanted) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

#[test]
fn a_request_that_cannot_be_carried_out_is_refused_by_name_before_anything_is_read_or_made() {
    let (a, b, gone) = (id(1), id(2), id(3));
    let _alone = alone();
    let w = make(&[&a, &b]);
    source(&w, &a);
    let ask = |session: &str, kind: &str, again: Option<&str>| run(&w.shared, session, kind, again);
    assert_eq!(ask(&gone, "codex", None), Err("unknown_session"));
    assert_eq!(ask(&a, "terminal", None), Err("bad_request"), "a program that is not one of the three");
    assert_eq!(ask(&a, "claude", None), Err("bad_request"), "the program the session is in");
    w.with(&b, |s| s.append_at(b">> hello".to_vec(), None));
    assert_eq!(ask(&b, "codex", None), Err("option_unavailable"), "a session of no program of the three: a terminal, a local model");
    w.with(&b, |s| s.purged = true);
    assert_eq!(ask(&b, "codex", None), Err("unknown_session"), "a deleted session");
    let c = id(4);
    let w2 = make(&[&c]);
    w2.with(&c, |s| {
        s.provider = "codex";
        s.append_at(b"[session started]".to_vec(), None);
        s.append_at(b"[turn started]".to_vec(), None);
    });
    assert_eq!(run(&w2.shared, &c, "claude", None), Err("no_conversation_yet"), "nothing but the host's own notes");
    assert!(w.files(&a).is_empty() && w.files(&b).is_empty() && w2.files(&c).is_empty());
    assert!(w.delivered(&a).is_none() && w.delivered(&b).is_none());
    assert_eq!(w.shared.sessions.read().unwrap().len(), 2, "no session was made");
}

#[test]
fn a_request_to_send_again_names_a_session_this_host_made_from_that_one_for_that_program() {
    let (a, b, c) = (id(11), id(12), id(13));
    let _alone = alone();
    let w = make(&[&a, &b, &c]);
    source(&w, &a);
    assert_eq!(run(&w.shared, &a, "codex", Some(&b)), Err("bad_request"), "no link at all");
    receiver(&w, &b, &c); // made from another session
    assert_eq!(run(&w.shared, &a, "codex", Some(&b)), Err("bad_request"), "made from another session");
    receiver(&w, &c, &a);
    assert_eq!(run(&w.shared, &a, "agy", Some(&c)), Err("bad_request"), "made for another program");
    assert_eq!(run(&w.shared, &a, "codex", Some(&id(14))), Err("bad_request"), "no such session in the links");
    w.with(&c, |s| s.state = crate::session::State::Disconnected);
    assert_eq!(run(&w.shared, &a, "codex", Some(&c)), Err("session_disconnected"));
    w.with(&c, |s| s.state = crate::session::State::Exited);
    assert_eq!(run(&w.shared, &a, "codex", Some(&c)), Err("session_exited"));
    assert!(w.files(&a).is_empty() && w.files(&b).is_empty() && w.files(&c).is_empty());
}

#[test]
fn the_file_holds_the_record_and_the_code_and_the_first_input_names_the_file_and_the_old_session_and_not_the_code() {
    let (a, b) = (id(21), id(22));
    let _alone = alone();
    let w = make(&[&a, &b]);
    source(&w, &a);
    receiver(&w, &b, &a);
    let reply = run(&w.shared, &a, "codex", Some(&b)).unwrap();
    assert_eq!((reply["session"].as_str(), reply["from"].as_str(), reply["kind"].as_str()), (Some(b.as_str()), Some(a.as_str()), Some("codex")));
    assert_eq!((reply["records"].as_u64(), reply["left_out"].as_u64(), reply["pending"].as_bool(), reply["again"].as_bool()), (Some(2), Some(0), Some(true), Some(true)));
    let files = w.files(&b);
    assert_eq!(files.len(), 1, "{files:?}");
    assert_eq!(reply["path"].as_str(), files[0].to_str());
    let text = std::fs::read_to_string(&files[0]).unwrap();
    assert!(text.starts_with("# Lico session record\nsession: sc0de00 \"writer\""), "{text}");
    assert!(text.contains("program: Claude\nfolder: /work/proj\n") && text.contains(">> fix the build") && text.contains("I looked at it."), "{text}");
    let code = code_in(&files[0]);
    assert_eq!(code.len(), 8);
    let input = w.delivered(&b).expect("the first input reached the session");
    assert!(input.contains("Lico session sc0de00 \"writer\"") && input.contains(files[0].to_str().unwrap()) && input.contains("\"fix the build\""), "{input}");
    assert!(!input.contains(&code), "the code is in the file, not in the input: {input}");
    assert!(lines_of(&w, &b).iter().any(|l| l.starts_with(">> This is a continuation of Lico session")), "the person's input is in the new session's own record");
    assert_eq!(std::fs::metadata(&files[0]).unwrap().permissions().mode() & 0o777, 0o600, "the file is the person's alone");
}

#[test]
fn an_answer_that_begins_with_the_code_writes_continued_yes_once() {
    let (a, b) = (id(31), id(32));
    let _alone = alone();
    let w = make(&[&a, &b]);
    source(&w, &a);
    receiver(&w, &b, &a);
    run(&w.shared, &a, "codex", Some(&b)).unwrap();
    let code = code_in(&w.files(&b)[0]);
    w.with(&b, |s| {
        s.append(b"[turn started]".to_vec());
        s.append(format!("{code} I read it, and the last request was to fix the build").into_bytes());
    });
    assert!(appears(&w, &b, "[continued yes]"));
    w.with(&b, |s| s.append(b"more words".to_vec()));
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(lines_of(&w, &b).iter().filter(|l| l.starts_with("[continued")).count(), 1, "one verdict, written once");
}

#[test]
fn sending_again_judges_only_what_came_after_the_new_input_not_the_answer_the_session_gave_before() {
    let (a, b) = (id(33), id(34));
    let _alone = alone();
    let w = make(&[&a, &b]);
    source(&w, &a);
    receiver(&w, &b, &a);
    w.with(&b, |s| {
        s.append(b"[session started] model=x".to_vec()); // (the first sequence is the one a cursor of 0 skips: the old echo must stand after it)
        s.append(b">> This is a continuation of Lico session sc0de00".to_vec());
        s.append(b"0ldc0de1 I did not look at the file".to_vec());
        s.append(b"[continued no]".to_vec());
    });
    run(&w.shared, &a, "codex", Some(&b)).unwrap();
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(lines_of(&w, &b).iter().filter(|l| l.starts_with("[continued")).count(), 1, "the old answer is not judged again: only the old verdict stands");
    let code = code_in(&w.files(&b)[0]);
    w.with(&b, |s| s.append(format!("{code} this time I read it").into_bytes()));
    assert!(appears(&w, &b, "[continued yes]"), "the answer after the new input is the one that counts");
}

#[test]
fn an_answer_that_begins_otherwise_writes_continued_no() {
    let (a, b) = (id(41), id(42));
    let _alone = alone();
    let w = make(&[&a, &b]);
    source(&w, &a);
    receiver(&w, &b, &a);
    run(&w.shared, &a, "codex", Some(&b)).unwrap();
    let code = code_in(&w.files(&b)[0]);
    w.with(&b, |s| s.append(format!("Sure, I will do that. {code}").into_bytes()));
    assert!(appears(&w, &b, "[continued no]"));
    assert!(!lines_of(&w, &b).iter().any(|l| l == "[continued yes]"));
}

#[test]
fn a_turn_that_fails_leaves_no_verdict() {
    let (a, b) = (id(51), id(52));
    let _alone = alone();
    let w = make(&[&a, &b]);
    source(&w, &a);
    receiver(&w, &b, &a);
    run(&w.shared, &a, "codex", Some(&b)).unwrap();
    w.with(&b, |s| s.append(b"[turn failed] error".to_vec()));
    std::thread::sleep(Duration::from_millis(900));
    assert!(!lines_of(&w, &b).iter().any(|l| l.starts_with("[continued")), "a failed turn is no answer to judge");
}

#[test]
fn a_session_that_cannot_take_the_input_keeps_no_file_and_no_verdict_is_waited_for() {
    let (a, b) = (id(61), id(62));
    let _alone = alone();
    let w = make(&[&a, &b]);
    source(&w, &a);
    receiver(&w, &b, &a);
    w.with(&b, |s| s.input_tx = None);
    assert_eq!(run(&w.shared, &a, "codex", Some(&b)), Err("session_exited"));
    assert!(w.files(&b).is_empty(), "the file made for it was taken away again");
}

fn long_source(w: &World, from: &str, records: usize, step: bool) {
    let log = w.dir.0.join("log");
    let mut s = Session::new(from.to_string(), false, &log, 0, 100);
    s.provider = "claude";
    for n in 0..records {
        s.append_at(format!("line {n}").into_bytes(), Some(T0 + if step { n as u64 } else { 0 }));
    }
    w.shared.sessions.write().unwrap().push(Arc::new(Mutex::new(s)));
}

#[test]
fn a_long_record_is_read_in_pages_newest_first_and_comes_out_whole_and_in_order() {
    let a = id(71);
    let _alone = alone();
    let w = world(&[]);
    long_source(&w, &a, 2500, false);
    let from = source_of(&w.shared, &a).unwrap();
    let (records, first) = read_records(&from).unwrap();
    assert_eq!((records.len(), first), (2500, 0));
    assert!(records.iter().enumerate().all(|(n, r)| r.0 == n as i64 && r.1 == format!("line {n}").into_bytes()), "in order, none missing, none twice");
}

#[test]
fn the_times_of_a_record_with_more_runs_than_one_answer_holds_are_asked_for_in_pages() {
    let a = id(81);
    let _alone = alone();
    let w = world(&[]);
    long_source(&w, &a, 3000, true); // a new time on every record: 3000 runs, 2048 to an answer
    let (runs, approx) = times_of(&w.shared, &a, 0, 2999).unwrap();
    assert!(approx.is_empty(), "every record has a recorded time");
    assert_eq!(runs.len(), 3000, "every run, from the first to the last");
    assert!(runs.windows(2).all(|p| p[0].0 < p[1].0), "oldest first, none twice");
    assert_eq!((runs[0], runs[2999]), ((0, T0), (2999, T0 + 2999)));
}

#[test]
fn no_tool_an_agent_holds_can_start_a_continuation() {
    assert!(crate::mcp::TOOLS.iter().all(|t| !t.name.contains("continue") && !t.name.contains("continuation")), "the person asks for this; an agent does not");
}

#[test]
fn the_new_operation_is_listed_and_its_request_is_checked_as_every_other_is() {
    assert!(core::OPS.contains(&"session.continue"));
    let ok = |v: serde_json::Value| crate::ipc::valid_request("session.continue", v.as_object().unwrap());
    assert!(ok(json!({"op": "session.continue", "session": "s1", "kind": "codex"})));
    assert!(ok(json!({"op": "session.continue", "session": "s1", "kind": "agy", "again": "s2"})));
    assert!(!ok(json!({"op": "session.continue", "session": "s1"})), "the program is required");
    assert!(!ok(json!({"op": "session.continue", "kind": "claude"})), "so is the session");
    assert!(!ok(json!({"op": "session.continue", "session": "s1", "kind": "terminal"})));
    assert!(!ok(json!({"op": "session.continue", "session": "s1", "kind": "codex", "path": "/x"})), "no other field is taken");
    assert!(!ok(json!({"op": "session.continue", "session": "s1", "kind": "codex", "again": 5})));
}

// ------------------------------------------------------------------------------ a conversation that began outside Lico (M25-P20)
/// An account of `provider` that holds the file `rel` in its own home, as the program leaves it; its id.
fn account_with(w: &World, provider: &str, rel: &str, bytes: &[u8]) -> String {
    let (id, home) = {
        let mut accounts = crate::accounts::of(&w.shared).lock().unwrap();
        let account = accounts.create(provider, "t").unwrap();
        let home = accounts.homes(&account.id).unwrap().provider_home;
        (account.id, home)
    };
    let path = home.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
    id
}

fn conversation(program: &str, id: &str, account: Option<&str>) -> serde_json::Map<String, serde_json::Value> {
    let mut value = json!({"program": program, "id": id});
    if let Some(account) = account {
        value["account"] = json!(account);
    }
    value.as_object().unwrap().clone()
}

fn claude_line(version: &str, text: &str) -> Vec<u8> {
    format!("{}\n", json!({"type": "user", "version": version, "timestamp": "2026-11-01T10:00:00Z", "cwd": "/work/proj", "message": {"role": "user", "content": text}})).into_bytes()
}

#[test]
fn a_conversation_that_cannot_be_read_is_refused_by_name_before_a_session_or_a_file_is_made() {
    let a = id(41);
    let _alone = alone();
    let w = make(&[&a]);
    let ask = |conversation: serde_json::Map<String, serde_json::Value>, kind: &str| outside(&w.shared, &conversation, kind);
    let claude = account_with(&w, "claude", "projects/-work-proj/aaaa-1.jsonl", &claude_line("2.1.330", "hello"));
    let _ = account_with(&w, "claude", "projects/-work-proj/aaaa-2.jsonl", &claude_line("2.1.999", "hello"));
    let unknown = account_with(&w, "claude", "projects/-work-proj/aaaa-3.jsonl", &claude_line("2.1.999", "hello"));
    let silent = account_with(&w, "claude", "projects/-work-proj/aaaa-4.jsonl", b"{\"type\":\"ai-title\",\"aiTitle\":\"nothing said\"}\n");
    let packed = account_with(&w, "codex", "sessions/2026/11/01/rollout-2026-11-01T10-00-00-0f3a9c52-1111-4222-8333-444455556666.jsonl.zst", &[0x28, 0xb5, 0x2f, 0xfd, 0x21, 0x07, 0x00, 0x01, 0x00, 0x00]); // a frame whose header names a dictionary that Lico was not given
    assert_eq!(ask(conversation("claude", "aaaa-1", Some(&claude)), "claude"), Err("bad_request"), "the program the conversation is in");
    assert_eq!(ask(conversation("claude", "aaaa-1", Some(&claude)), "terminal"), Err("bad_request"), "a program that is not one of the three");
    assert_eq!(ask(conversation("gemini", "aaaa-1", Some(&claude)), "codex"), Err("bad_request"));
    assert_eq!(ask(conversation("claude", "aaaa-1", Some("anobody")), "codex"), Err("unknown_account"));
    assert_eq!(ask(conversation("codex", "aaaa-1", Some(&claude)), "claude"), Err("unknown_account"), "an account of another program holds no conversation of this one");
    assert_eq!(ask(conversation("claude", "aaaa-9", Some(&claude)), "codex"), Err("record_not_found"));
    assert_eq!(ask(conversation("claude", "aaaa-3", Some(&unknown)), "codex"), Err("unknown_record_version"), "a version that was not measured");
    assert_eq!(ask(conversation("claude", "aaaa-4", Some(&silent)), "codex"), Err("no_conversation_yet"), "nothing in it was said");
    assert_eq!(ask(conversation("codex", "0f3a9c52-1111-4222-8333-444455556666", Some(&packed)), "claude"), Err("record_compressed"));
    assert_eq!(w.shared.sessions.read().unwrap().len(), 1, "no session was made");
    assert!(w.files(&a).is_empty() && w.delivered(&a).is_none());
}

#[test]
fn the_conversation_form_of_the_request_is_checked_and_exactly_one_of_session_and_conversation_is_taken() {
    let ok = |v: serde_json::Value| crate::ipc::valid_request("session.continue", v.as_object().unwrap());
    let c = json!({"program": "claude", "id": "0f3a9c52-1111-4222-8333-444455556666"});
    assert!(ok(json!({"op": "session.continue", "kind": "codex", "conversation": c})));
    assert!(ok(json!({"op": "session.continue", "kind": "codex", "conversation": {"program": "agy", "id": "x9", "account": "a1b2", "folder": "/work/proj", "name": "Old talk"}})));
    assert!(!ok(json!({"op": "session.continue", "kind": "codex", "session": "s1", "conversation": c})), "both");
    assert!(!ok(json!({"op": "session.continue", "kind": "codex"})), "neither");
    assert!(!ok(json!({"op": "session.continue", "kind": "codex", "conversation": c, "again": "s2"})), "a conversation is not sent again");
    for bad in [
        json!({"program": "terminal", "id": "x"}),
        json!({"program": "claude"}),
        json!({"id": "x"}),
        json!({"program": "claude", "id": "../x"}),
        json!({"program": "claude", "id": "-x"}),
        json!({"program": "claude", "id": "x", "folder": "work/proj"}),
        json!({"program": "claude", "id": "x", "name": ""}),
        json!({"program": "claude", "id": "x", "path": "/x"}),
        json!({"program": "claude", "id": 5}),
    ] {
        assert!(!ok(json!({"op": "session.continue", "kind": "codex", "conversation": bad.clone()})), "{bad}");
    }
    assert!(!ok(json!({"op": "session.continue", "kind": "codex", "conversation": "claude:x"})));
    assert!(!ok(json!({"op": "session.continue", "kind": "terminal", "conversation": c})));
}

#[test]
fn the_home_of_a_conversation_is_the_accounts_own_or_the_native_one_and_an_account_of_another_program_has_none() {
    let a = id(51);
    let _alone = alone();
    let w = make(&[&a]);
    let codex = crate::accounts::of(&w.shared).lock().unwrap().create("codex", "t").unwrap().id;
    let own = crate::accounts::of(&w.shared).lock().unwrap().homes(&codex).unwrap().provider_home;
    assert_eq!(home_for(&w.shared, "codex", Some(&codex)), Some(own));
    assert_eq!(home_for(&w.shared, "claude", Some(&codex)), None, "an account of Codex holds no conversation of Claude");
    assert_eq!(home_for(&w.shared, "codex", Some("native-codex")), crate::native::unbound_codex_home());
    assert_eq!(home_for(&w.shared, "codex", None), crate::native::unbound_codex_home());
    assert_eq!(home_for(&w.shared, "claude", Some("native-codex")), None, "the native entry of another program");
    assert_eq!(home_for(&w.shared, "codex", Some("native-claude")), None);
    assert_eq!(home_for(&w.shared, "agy", Some("native-claude")), None);
    assert_eq!(home_for(&w.shared, "codex", Some("anobody")), None);
}

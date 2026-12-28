//! Codex does not take every conversation up again: one of a model provider that is gone, one that a terminal has open. It opens all the same with what was said, and nobody waits for the no.

use lico_stage::accounts::account;
use lico_stage::{calls, received, seeds, sent, wait_until, Conn, Folder, Host};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::keeps_open;
use crate::talks::chats::packed::{record, PACKED};
use crate::talks::common::{chats_host, home_of, input, own_number, place, said, text, until_said, valid};

const WORDS: &str = "Codex would not continue this conversation";
const AT: u64 = 1_760_000_100;

/// A host, a folder of the person and an account of Codex.
#[track_caller]
fn world(folder: &Folder, more: &[&str]) -> (Host, Conn, PathBuf, String) {
    let project = place(folder, "proj");
    let run = chats_host(folder, more.iter().map(Into::into).collect());
    let mut conn = run.conn();
    let codex = account(&mut conn, "codex", "X");
    (run, conn, project, codex)
}

/// The host answers in much less than the ten seconds it waits for a program that says nothing.
#[track_caller]
fn at_once(conn: &mut Conn, request: Value) -> Value {
    let begins = Instant::now();
    let reply = conn.call(request.clone());
    assert!(begins.elapsed() < Duration::from_secs(5), "{request}: {:?}", begins.elapsed());
    reply
}

#[test]
fn a_chat_that_codex_refuses_opens_with_what_was_said_and_the_words_of_the_refusal_and_every_other_refusal_is_said_at_once() {
    let folder = Folder::new();
    let (run, mut conn, project, codex) = world(&folder, &["--codex-arg", "--refuse-thread"]);
    let file = seeds::codex_place(&home_of(&folder, &codex, "codex"), "2026-10-01", PACKED).with_extension("jsonl.zst");
    seeds::file(&file, &seeds::zstd_frames(&record(PACKED, &project, "the old question", "the old answer"), 200), AT);

    let made = at_once(&mut conn, json!({"op": "session.create", "kind": "codex", "account": codex, "cwd": project, "mode": "auto", "resume_id": PACKED}));
    assert_eq!(made["ok"], 1, "{made}");
    let (session, generation) = (text(&made["session"]), &made["generation"]);
    assert_eq!(conn.session(session)["state"], "disconnected");
    let refusals = |lines: &[String]| lines.iter().filter(|line| line.contains(WORDS)).count();
    let shown = until_said(&run.log, session, WORDS);
    for parts in [&[">> the old question"][..], &["the old answer"], &["gone-provider", "no longer configured"]] {
        assert!(shown.iter().any(|line| parts.iter().all(|part| line.contains(part))), "{parts:?} in {shown:?}");
    }
    assert_eq!(calls(&folder, "codex", "thread/resume").len(), 1);

    let again = at_once(&mut conn, json!({"op": "session.resume", "session": session, "generation": generation}));
    assert_eq!(again["error"], "busy", "{again}");
    assert_eq!(conn.session(session)["state"], "disconnected");
    assert_eq!(refusals(&lico_stage::lines(&run.log, session)), 2, "each refusal says its words");

    let fresh = at_once(&mut conn, json!({"op": "session.create", "kind": "codex", "account": codex, "cwd": project, "mode": "auto"}));
    assert_eq!(fresh["error"], "busy", "{fresh}");
    // a tab that goes to another account starts the program anew
    let other = account(&mut conn, "codex", "Y");
    let moved = at_once(&mut conn, json!({"op": "session.rebind", "session": session, "generation": generation, "account": other}));
    assert_eq!(moved["error"], "busy", "{moved}");
    assert_eq!(conn.session(session)["state"], "disconnected");
}

#[test]
fn a_chat_that_a_terminal_has_open_is_shown_and_goes_on_here_once_the_terminal_is_closed() {
    let folder = Folder::new();
    let (run, mut conn, project, codex) = world(&folder, &[]);
    let id = own_number("019a0000-aaaa-7bbb-8ccc");
    let file = seeds::codex_place(&home_of(&folder, &codex, "codex"), "2026-10-01", &id);
    seeds::file(&file, &record(&id, &project, "the old question", "the old answer"), AT);
    let terminal = keeps_open(&file);
    let made = valid(&mut conn, json!({"op": "session.create", "kind": "codex", "account": codex, "cwd": project, "mode": "auto", "resume_id": id}));
    let session = text(&made["session"]);
    let shown = conn.session(session);
    assert_eq!((&shown["state"], &shown["held_by"]["name"]), (&json!("disconnected"), &json!("sleep")), "{shown}");
    assert!(said(&run.log, session, ">> the old question"));
    assert_eq!(sent(&folder, "codex"), [Value::Null; 0], "no second program is started on it");
    let resume = json!({"op": "session.resume", "session": session, "generation": made["generation"]});
    assert_eq!(conn.refused(resume.clone()), "read_only");

    drop(terminal);
    let again = lico_stage::wait_for(|| Some(conn.call(resume.clone())).filter(|reply| reply["ok"] == 1));
    let generation = again["generation"].as_i64().unwrap();
    valid(&mut conn, input(session, generation, "a", "go on"));
    until_said(&run.log, session, "echo: go on");
    // the terminal took it again before the host saw it: Codex says no, and the person reads it in plain words
    valid(&mut conn, json!({"op": "session.close", "session": session, "generation": generation}));
    wait_until(|| conn.session(session)["state"] == "disconnected");
    std::fs::write(format!("{}.held_thread", received(&folder, "codex").display()), "").unwrap();
    assert_eq!(conn.refused(json!({"op": "session.resume", "session": session, "generation": generation})), "busy");
    let shown = until_said(&run.log, session, "open in another window");
    assert!(shown.iter().any(|line| line.contains("open in another window") && line.contains("close it there")), "{shown:?}");
    assert!(!shown.iter().any(|line| line.contains("active writer")), "{shown:?}");
}

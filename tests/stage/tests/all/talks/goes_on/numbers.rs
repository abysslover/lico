//! The contexts of a session are told apart by a number (M33-P59, the owner's wish of 2026-12-30): the name of the tab stays, and each new context is one more than the one before, whichever way it began. The
//! number is stored, so it does not depend on what is still remembered of the earlier conversations. A new way to go on belongs into `each_way_raises_the_number_by_one`.

use lico_stage::accounts::account;
use lico_stage::flows::{says, session_with_a_turn, three_programs};
use lico_stage::{host, lines, new_session, registered, wait_until, wait_upto, Conn, Folder, Host, Start};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

use super::stays::{Stays, LONG, SHORT};
use crate::host::host_replacement::{fnv, older_build, try_status};
use crate::talks::common::{begins_anew, generation_of, host_that_goes_on, kept_of, known, place, tells, text, until_idle, until_said, valid};

const LAST: &str = "The conversation goes on from here with an empty context; its last turns were handed over.";

/// The number that the status says.
#[track_caller]
fn number(conn: &mut Conn, session: &str) -> u64 {
    let said = conn.session(session)["contexts"].take();
    said["number"].as_u64().unwrap_or_else(|| panic!("no number: {said}"))
}

/// The lines of the record where a context begins, without their common head.
fn begun(log: &Path, session: &str) -> Vec<String> {
    lines(log, session).into_iter().filter(begins_anew).map(|line| line.trim_start_matches("[new context] ").to_string()).collect()
}

/// Number, program and conversation of every context as the registry has them.
fn counted(folder: &Folder, session: &str) -> Vec<(u64, String, Option<String>)> {
    let all = registered(folder, session).unwrap()["contexts"].take();
    all.as_array().into_iter().flatten().map(|c| (c["number"].as_u64().unwrap(), text(&c["provider"]).to_string(), c["conversation"].as_str().map(str::to_string))).collect()
}

/// The session goes on, in its own program or in another; the one that does.
#[track_caller]
fn renewed(conn: &mut Conn, session: &str, kind: Option<&str>) -> String {
    let mut request = json!({"op": "session.renew", "session": session, "generation": generation_of(conn, session)});
    if let Some(kind) = kind { request["kind"] = kind.into(); }
    text(&valid(conn, request)["session"]).to_string()
}

fn full(kind: &str) -> &str {
    match kind {
        "claude" => "tokens:301000:10:0:1050000",
        "codex" => "tokens:301000:10:301000:1050000",
        _ => "fill:301000",
    }
}

/// The host of the same folder, after the one before has ended.
fn again(folder: &Folder) -> Host { host(folder, Start::default().args(three_programs(folder, "yes")).args(["--codex-arg", "--own-numbers"])) }

#[test]
fn each_way_raises_the_number_by_one() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let mut run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    let mut all = Vec::new();
    for (kind, named) in [("claude", "Claude"), ("codex", "Codex"), ("agy", "agy")] {
        let (session, generation) = session_with_a_turn(&mut conn, &run.log, &project, kind, &format!("writer-{kind}"));
        until_idle(&mut conn, &session);
        assert_eq!((number(&mut conn, &session), begun(&run.log, &session).len()), (0, 0), "{kind}: the first context has the number 0 and no line");
        // by itself near its limit
        says(&mut conn, &session, generation, full(kind));
        wait_until(|| begun(&run.log, &session).len() == 1);
        assert_eq!(number(&mut conn, &session), 1, "{kind}");
        tells(&mut conn, &session, "what is next");
        until_said(&run.log, &session, "what is next");
        until_idle(&mut conn, &session);
        // pressed
        assert_eq!(renewed(&mut conn, &session, None), session);
        assert_eq!(number(&mut conn, &session), 2, "{kind}");
        tells(&mut conn, &session, "and then");
        until_said(&run.log, &session, "and then");
        until_idle(&mut conn, &session);
        // a program that is only started again is in the same context
        let generation = generation_of(&mut conn, &session);
        conn.ok(json!({"op": "session.close", "session": session, "generation": generation}));
        let generation = generation_of(&mut conn, &session);
        conn.ok(json!({"op": "session.resume", "session": session, "generation": generation}));
        tells(&mut conn, &session, "still here");
        until_said(&run.log, &session, "still here");
        until_idle(&mut conn, &session);
        assert_eq!(number(&mut conn, &session), 2, "{kind}");
        assert_eq!(begun(&run.log, &session), [format!("#1 / {named} / {LAST}"), format!("#2 / {named} / {LAST}")]);
        let (now, earlier) = (known(&folder, &session), kept_of(&folder, &session).1);
        wait_until(|| counted(&folder, &session).last().is_some_and(|c| c.2 == Some(now.clone())));
        let held: Vec<_> = earlier.iter().map(|e| Some(e.1.clone())).chain([Some(now)]).collect();
        assert_eq!(counted(&folder, &session), held.into_iter().enumerate().map(|(k, c)| (k as u64, kind.to_string(), c)).collect::<Vec<_>>(), "each context has the conversation it was in");
        let held = counted(&folder, &session);
        all.push((session, held));
    }
    let models = conn.session(&all[0].0)["contexts"].take();
    assert_eq!(json!([models["models"], models["provider"], models["before"][0]["number"], models["before"][1]["number"]]), json!([["simulator"], "claude", 1, 0]), "the models are those that the program named: {models}");
    // it is stored: another host on the same folder knows it, and counts on
    run.stop();
    let run = again(&folder);
    let mut conn = run.conn();
    for (session, before) in all {
        assert_eq!((number(&mut conn, &session), counted(&folder, &session)), (2, before));
        let generation = generation_of(&mut conn, &session);
        conn.ok(json!({"op": "session.resume", "session": session, "generation": generation}));
        renewed(&mut conn, &session, None);
        assert_eq!(number(&mut conn, &session), 3);
    }
}

#[test]
fn what_goes_on_in_another_program_goes_on_counting_and_a_change_that_fails_raises_nothing() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    let (first, _) = session_with_a_turn(&mut conn, &run.log, &project, "claude", "writer");
    until_idle(&mut conn, &first);
    renewed(&mut conn, &first, None);
    tells(&mut conn, &first, "and then");
    until_said(&run.log, &first, "and then");
    until_idle(&mut conn, &first);
    // the other program does not come up
    let dies = folder.join("codex_received.txt.die");
    std::fs::write(&dies, "").unwrap();
    let generation = generation_of(&mut conn, &first);
    conn.refused(json!({"op": "session.renew", "session": first, "generation": generation, "kind": "codex"}));
    std::fs::remove_file(&dies).unwrap();
    assert_eq!((number(&mut conn, &first), begun(&run.log, &first).len()), (1, 1));
    let held = [known(&folder, &first), kept_of(&folder, &first).1[0].1.clone()];
    let second = renewed(&mut conn, &first, Some("codex"));
    assert_ne!(first, second);
    assert_eq!(begun(&run.log, &second), [format!("#1 / Claude / {LAST}"), format!("#2 / Codex / {LAST}")], "the number goes over into the other session, as the record does");
    until_idle(&mut conn, &second);
    let third = renewed(&mut conn, &second, Some("agy"));
    assert_eq!(begun(&run.log, &third).last(), Some(&format!("#3 / agy / {LAST}")));
    let of = |k: usize| counted(&folder, &third)[k].clone();
    wait_until(|| counted(&folder, &third).len() == 4);
    assert_eq!([of(0), of(1)], [(0, "claude".to_string(), Some(held[1].clone())), (1, "claude".to_string(), Some(held[0].clone()))]);
    assert_eq!((of(2).1.as_str(), of(3).1.as_str()), ("codex", "agy"));
    assert_eq!(number(&mut conn, &first), 1, "the one that ended stands where it stood");
}

#[test]
fn in_its_program_the_number_rises_with_the_sign_and_never_without_it_or_twice() {
    // at once
    let mut all = Stays::with("bg:2", LONG);
    assert_eq!((all.press(), number(&mut all.conn, &all.session)), (0, 1));
    assert_eq!(begun(&all.run.log, &all.session), [format!("#1 / Claude / {LAST}")]);
    // refused by the program
    let mut all = Stays::with("bg:2", LONG);
    all.sets("no_clear", "");
    let request = all.request();
    all.conn.refused(request);
    assert_eq!(number(&mut all.conn, &all.session), 0);
    // the sign comes late, after a new build of the host took over
    let mut all = Stays::with("bg:2", SHORT);
    let exe = older_build(&all.folder);
    let (build, was) = (fnv(&exe), all.conn.ok(json!({"op": "status"}))["build"].clone());
    assert_eq!(all.press_meanwhile(|_| ())["late"], true);
    assert_eq!(number(&mut all.conn, &all.session), 0, "it is not certain yet");
    assert_eq!(all.conn.call(json!({"op": "host.renew", "build": was, "exe": exe, "to": build}))["renewing"], true);
    wait_upto(Duration::from_secs(20), || try_status(&all.run.socket).is_some_and(|status| status["build"] == *build).then_some(()));
    all.conn = Conn::new(&all.run.socket);
    assert_eq!(number(&mut all.conn, &all.session), 0);
    all.takes_away("deaf");
    wait_until(|| !all.new().is_empty());
    assert_eq!((number(&mut all.conn, &all.session), begun(&all.run.log, &all.session).len()), (1, 1));
    // the sign never comes, and the program is started again for it
    let mut all = Stays::with("bg:2", SHORT);
    assert_eq!(all.press_meanwhile(|_| ())["late"], true);
    assert_eq!(all.press(), 1);
    all.takes_away("deaf");
    all.says("what is next");
    all.new_says("[turn completed]");
    assert_eq!((number(&mut all.conn, &all.session), begun(&all.run.log, &all.session).len()), (1, 1), "one context, though it was asked for twice");
}

#[test]
fn a_new_build_of_the_host_keeps_the_number_and_counts_on() {
    let mut all = Stays::with("", LONG);
    all.press();
    let exe = older_build(&all.folder);
    let (build, was) = (fnv(&exe), all.conn.ok(json!({"op": "status"}))["build"].clone());
    assert_eq!(all.conn.call(json!({"op": "host.renew", "build": was, "exe": exe, "to": build}))["renewing"], true);
    wait_upto(Duration::from_secs(20), || try_status(&all.run.socket).is_some_and(|status| status["build"] == *build).then_some(()));
    all.conn = Conn::new(&all.run.socket);
    assert_eq!(number(&mut all.conn, &all.session), 1);
    all.says("and then");
    until_said(&all.run.log, &all.session, "and then");
    until_idle(&mut all.conn, &all.session);
    all.press();
    assert_eq!((number(&mut all.conn, &all.session), begun(&all.run.log, &all.session).len()), (2, 2));
}

#[test]
fn a_clear_that_the_person_types_and_another_account_begin_a_context_and_a_shortening_does_not() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    let accounts = ["one", "two"].map(|label| account(&mut conn, "claude", label));
    let (session, _) = new_session(&mut conn, "claude", json!({"cwd": project, "name": "writer", "account": accounts[0]}));
    tells(&mut conn, &session, "fix the build");
    until_said(&run.log, &session, "echo: fix the build");
    until_idle(&mut conn, &session);
    tells(&mut conn, &session, "/compact");
    until_said(&run.log, &session, "[compacted]");
    until_idle(&mut conn, &session);
    assert_eq!((number(&mut conn, &session), begun(&run.log, &session).len()), (0, 0), "a shorter conversation is the same one");
    let first = known(&folder, &session);
    tells(&mut conn, &session, "/clear");
    wait_until(|| begun(&run.log, &session).len() == 1);
    tells(&mut conn, &session, "and then");
    until_said(&run.log, &session, "echo: and then");
    until_idle(&mut conn, &session);
    wait_until(|| known(&folder, &session) != first);
    let second = known(&folder, &session);
    assert_eq!(number(&mut conn, &session), 1);
    // another account has a home of its own, where the conversation is not
    let generation = generation_of(&mut conn, &session);
    conn.ok(json!({"op": "session.close", "session": session, "generation": generation}));
    let generation = generation_of(&mut conn, &session);
    conn.ok(json!({"op": "session.rebind", "session": session, "generation": generation, "account": accounts[1]}));
    assert_eq!(number(&mut conn, &session), 2);
    let said = begun(&run.log, &session);
    assert_eq!(said, ["#1 / Claude / The conversation was emptied: nothing of it was handed over.", "#2 / Claude / The account was changed: an empty conversation begins here, and nothing was handed over."]);
    wait_until(|| kept_of(&folder, &session).1.len() == 2);
    assert_eq!(kept_of(&folder, &session).1, [("claude".to_string(), first.clone()), ("claude".to_string(), second.clone())], "the conversation of the account before is remembered too");
    let whole = registered(&folder, &session).unwrap();
    let of = |list: &str| whole[list].as_array().unwrap().iter().map(|c| json!([c["account"], c["conversation"]])).collect::<Vec<_>>();
    assert_eq!(of("earlier"), [json!([accounts[0], first]), json!([accounts[0], second])], "with the account that has its record");
    assert_eq!((of("contexts")[..2].to_vec(), &whole["contexts"][2]["account"]), (of("earlier"), &json!(accounts[1])));
}

/// 2.1.358 says every new conversation in the same way, with the word for what emptied it; a word that is new says so too.
#[test]
fn an_emptying_that_is_no_command_of_the_person_begins_a_context_too() {
    let folder = Folder::new();
    let project = place(&folder, "work");
    let run = host_that_goes_on(&folder);
    let mut conn = run.conn();
    let (session, _) = session_with_a_turn(&mut conn, &run.log, &project, "claude", "writer");
    until_idle(&mut conn, &session);
    std::fs::write(folder.join("claude_received.txt.trigger"), "plan_mode_exit").unwrap();
    tells(&mut conn, &session, "/clear");
    wait_until(|| begun(&run.log, &session).len() == 1);
    assert_eq!((number(&mut conn, &session), folder.join("claude_received.txt.trigger").exists()), (1, false));
}

/// A host of a build before wrote the registry: the numbers are found once in the record of the session, which stays as it is (the lines of such a host have none: `contexts_before_tests.rs`).
#[test]
fn a_session_of_a_build_before_gets_its_numbers_from_its_record_once() {
    let folder = Folder::new();
    let project = place(&folder, "work");

    let begins = || Start::default().args(three_programs(&folder, "yes"));
    let mut run = host(&folder, begins());
    let mut conn = run.conn();
    let (session, _) = session_with_a_turn(&mut conn, &run.log, &project, "agy", "writer");
    until_idle(&mut conn, &session);
    for words in ["the second", "the third"] {
        renewed(&mut conn, &session, None);
        until_idle(&mut conn, &session);
        tells(&mut conn, &session, words);
        until_said(&run.log, &session, &format!("echo: {words}"));
        until_idle(&mut conn, &session);
    }
    wait_until(|| counted(&folder, &session).len() == 3);
    run.stop();
    // what a host of a build before left: no contexts in the registry, and one conversation forgotten
    let registry = folder.join("registry/sessions.json");
    let mut all: Value = serde_json::from_slice(&std::fs::read(&registry).unwrap()).unwrap();
    let entry = all["sessions"][0].as_object_mut().unwrap();
    entry.remove("contexts").expect("they are in the registry");
    entry["earlier"].as_array_mut().unwrap().remove(0);
    std::fs::write(&registry, all.to_string()).unwrap();
    let run = host(&folder, begins());
    let mut conn = run.conn();
    wait_until(|| conn.session(&session)["contexts"]["number"] == 2);
    wait_until(|| counted(&folder, &session).iter().map(|c| c.0).eq(0..3));
    let generation = generation_of(&mut conn, &session);
    conn.ok(json!({"op": "session.resume", "session": session, "generation": generation}));
    renewed(&mut conn, &session, None);
    assert_eq!(number(&mut conn, &session), 3, "and it goes on from there");
}

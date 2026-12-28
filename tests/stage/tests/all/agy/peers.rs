//! A session of agy among others (M25-P06): it has no tool to write to them, so what it is sent is a prompt, what it says is the reply, and a paragraph that begins with a name goes to that session.

use lico_stage::agy::{agy_host, beside, program, prompts, say, touch};
use lico_stage::{lines, new_session, registered, wait_for, wait_until, Conn, Folder, Host};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::Stdio;

/// Two sessions of agy, Ann and Bee.
fn two(conn: &mut Conn, folder: &Folder) -> [(String, i64); 2] {
    let work = folder.folder("work");
    ["Ann", "Bee"].map(|name| {
        let (sid, generation) = new_session(conn, "agy", json!({"cwd": work}));
        conn.ok(json!({"op": "session.rename", "session": sid, "name": name}));
        (sid, generation)
    })
}

fn said(host: &Host, session: &str) -> String {
    lines(&host.log, session).join("\n")
}

#[test]
fn a_text_sent_to_agy_is_its_prompt_and_in_a_room_its_answer_comes_back_to_the_one_who_asked() {
    let folder = Folder::new();
    let host = agy_host(&folder);
    let mut conn = host.conn();
    let [(ann, _), (bee, _)] = two(&mut conn, &folder);
    conn.ok(json!({"op": "transfer.send", "to": bee, "kind": "text", "text": "a note for bee"}));
    wait_until(|| said(&host, &bee).contains("a note for bee") && prompts(&folder).iter().any(|p| p.contains("a note for bee")));

    let begun = conn.ok(json!({"op": "call.start", "from": ann, "to": bee, "text": "hello bee"}));
    wait_until(|| said(&host, &bee).contains("hello bee") && said(&host, &bee).contains("OWNER-AUTHORIZED"));
    let call = begun["call"]["call_id"].clone();
    let room = wait_for(|| {
        let room = conn.ok(json!({"op": "call.get", "call": call}))["call"].take();
        let answered = room["entries"].as_array().unwrap().iter().any(|e| e["kind"] == "peer_reply" && e["provider"] == "agy");
        answered.then_some(room)
    });
    assert!(room["provider_a"] == "agy" && room["provider_b"] == "agy", "{room}");
    wait_until(|| said(&host, &ann).contains("from 'Bee'"));
}

#[test]
fn a_reply_that_comes_while_agy_works_waits_for_the_end_of_its_turn() {
    let folder = Folder::new();
    let host = agy_host(&folder);
    let mut conn = host.conn();
    let [(ann, generation), (bee, _)] = two(&mut conn, &folder);
    say(&mut conn, &ann, generation, "r1", "stall");
    wait_until(|| said(&host, &ann).contains("stalling"));
    conn.ok(json!({"op": "call.start", "from": ann, "to": bee, "text": "hello bee"}));
    wait_until(|| said(&host, &bee).contains("echo: ") && conn.session(&bee)["activity"] == "idle");
    let given = || prompts(&folder).iter().any(|p| p.contains("from 'Bee'"));
    std::thread::sleep(std::time::Duration::from_millis(500)); // it would join the turn that runs
    assert!(!given());
    touch(&folder, "end");
    wait_until(|| given() && said(&host, &ann).contains("from 'Bee'"));
}

#[test]
fn an_agy_that_only_waits_for_its_own_work_answers_who_asked_and_hears_the_next_one_at_once() {
    let folder = Folder::new();
    let host = agy_host(&folder);
    let mut conn = host.conn();
    let [(ann, _), (bee, _)] = two(&mut conn, &folder);
    // the turn that answers Ann stays open for the work it began, as one with a clock of its own does for days
    conn.ok(json!({"op": "call.start", "from": ann, "to": bee, "text": "background"}));
    wait_until(|| said(&host, &ann).contains("I wait for it."));
    assert!(conn.session(&bee)["waiting"] == true && !said(&host, &bee).contains("[turn completed]"));
    conn.ok(json!({"op": "transfer.send", "from": ann, "to": bee, "kind": "text", "text": "a second word"}));
    wait_until(|| prompts(&folder).iter().any(|p| p.contains("a second word")));
    assert!(!said(&host, &bee).contains("[turn completed]"), "it did not have to end for that");
}

#[test]
fn choices_that_a_question_tool_of_agy_left_in_the_text_are_answered_by_a_reminder_that_nobody_chose() {
    let folder = Folder::new();
    let host = agy_host(&folder);
    let mut conn = host.conn();
    let [(ann, generation), _] = two(&mut conn, &folder);
    say(&mut conn, &ann, generation, "r1", &format!("say:{}", json!(["Which model stays?\n- [1] the light one\n- [2] the slim one"])));
    wait_until(|| prompts(&folder).iter().any(|p| p.contains("Nobody has answered it")));
}

#[test]
fn a_name_in_the_words_of_the_person_tells_agy_to_begin_a_paragraph_with_it_and_that_paragraph_is_sent() {
    let folder = Folder::new();
    let host = agy_host(&folder);
    let mut conn = host.conn();
    let [(ann, generation), (bee, _)] = two(&mut conn, &folder);
    say(&mut conn, &ann, generation, "r1", "please relay:\n@Bee wave hello"); // said back, so that the answer has such a paragraph
    wait_until(|| said(&host, &bee).contains("wave hello"));
    let given = prompts(&folder).into_iter().find(|p| p.contains("please relay")).unwrap();
    assert!(!given.contains("mcp__lico__send") && given.contains("begins with @Bee at the start of the line"), "it has no such tool: {given}");
    wait_until(|| said(&host, &ann).contains("from 'Bee'")); // the answer of Bee
}

#[test]
fn a_conversation_that_is_handed_over_is_its_number_and_none_of_its_text() {
    let folder = Folder::new();
    let host = agy_host(&folder);
    let mut conn = host.conn();
    let [(ann, generation), (bee, _)] = two(&mut conn, &folder);
    say(&mut conn, &ann, generation, "r1", "a sentence of the conversation");
    wait_until(|| said(&host, &ann).contains("echo: a sentence of the conversation"));
    let number = wait_for(|| registered(&folder, &ann)?["provider_session"].as_str().map(str::to_string));
    wait_until(|| said(&host, &bee).contains("[session started]"));
    let handed = conn.ok(json!({"op": "transfer.send", "to": bee, "kind": "conversation", "from": ann}));
    assert!(handed["delivery"] == "inline" && handed["kind"] == "conversation", "{handed}");
    wait_until(|| prompts(&folder).iter().any(|p| p.contains(&number)));
    let notes: Vec<_> = prompts(&folder).into_iter().filter(|p| p.contains(&number)).collect();
    let [note] = &notes[..] else { panic!("{notes:?}") };
    assert!(note.starts_with("[from session 'Ann' (") && note.contains(" | conversation | ") && note.contains("only the number"), "{note}");
    assert!(!note.contains("a sentence of the conversation") && !said(&host, &bee).contains("a sentence of the conversation"), "{note}");
    conn.ok(json!({"op": "transfer.send", "to": ann, "kind": "conversation", "from": bee})); // one that was told nothing yet has its number too
}

/// One life of a program: it takes up its conversation (or begins one) and has `turns` turns in it.
fn one_life(folder: &Folder, conversation: Option<String>, turns: usize) -> String {
    let mut child = program(folder).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let (mut input, mut output) = (child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()).lines());
    let mut ask = |id: usize, method: &str, params: Value| -> Value {
        writeln!(input, "{}", json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})).unwrap();
        output.by_ref().map_while(Result::ok).map(|line| serde_json::from_str::<Value>(&line).unwrap()).find(|m| m["id"] == id).unwrap_or(Value::Null)
    };
    let given = conversation.clone().unwrap_or_default();
    let opened = ask(1, if conversation.is_some() { "session/resume" } else { "session/new" }, json!({"sessionId": given, "mcpServers": []}));
    let number = conversation.unwrap_or_else(|| opened["result"]["sessionId"].as_str().unwrap().to_string());
    for turn in 0..turns {
        let done = ask(turn + 2, "session/prompt", json!({"sessionId": number, "prompt": [{"type": "text", "text": "x".repeat(400)}]}));
        assert_eq!(done["result"]["stopReason"], "end_turn", "{done}");
    }
    drop(input);
    let end = lico_stage::proc::finished(child, lico_stage::COMMAND);
    assert!(end.status.success(), "{}", String::from_utf8_lossy(&end.stderr));
    number
}

#[test]
fn the_stand_ins_of_one_host_share_their_file_and_none_reads_half_of_it_or_loses_what_another_kept() {
    let folder = Folder::new();
    let all: Vec<String> = std::thread::scope(|scope| {
        let four: Vec<_> = (0..4).map(|_| scope.spawn(|| (0..8).fold(None, |number, _| Some(one_life(&folder, number, 10))).unwrap())).collect();
        four.into_iter().map(|one| one.join().unwrap()).collect()
    });
    let kept: Value = serde_json::from_slice(&std::fs::read(beside(&folder, "sessions")).unwrap()).unwrap();
    assert_eq!(kept.as_object().unwrap().len(), 4);
    assert!(all.iter().all(|number| kept[number].as_array().unwrap().len() == 8 * 10 * 2), "every word of every life is there");
    let mut names: Vec<_> = std::fs::read_dir(folder.path() as &Path).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    assert_eq!(names, ["agy_received.txt", "agy_received.txt.sessions"]);
}

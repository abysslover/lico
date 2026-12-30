//! `find.words` for another computer (M30-P03), with a stand-in for `ssh`: the far end runs here in a home of its own, and the computer `offline-box` does not answer.

use super::*;
use crate::test_shared::World;
use lico_calls::test_support::Scratch;
use lico_os::unix::fs::PermissionsExt;
use std::path::PathBuf;

const HOST: &str = "gpu-box";
const A: &str = "s00000000000000aa";
const B: &str = "s00000000000000bb";
const C: &str = "s00000000000000cc";
const TALK: &str = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";
const OTHER: &str = "ffffffff-bbbb-4ccc-8ddd-eeeeeeeeeeee";
const THREAD: &str = "abcdabcd-bbbb-7ccc-8ddd-eeeeeeeeeeee";

/// A host whose `ssh` is the stand-in, with the sessions `ids`, and the folder of the records of the other computer.
fn far(ids: &[&str]) -> (World, PathBuf) {
    far_with(ids, "")
}

/// The same, where the stand-in does `first` before it runs the command.
fn far_with(ids: &[&str], first: &str) -> (World, PathBuf) {
    let dir = Scratch::new("words_there");
    let (home, ssh) = (dir.0.join("far_home"), dir.0.join("ssh.sh"));
    let kept = home.join(".local/state/lico/kept/local");
    std::fs::create_dir_all(&kept).unwrap();
    for folder in [kept.clone(), kept.parent().unwrap().to_path_buf()] {
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    lico_testkit::stand_in(&ssh, &format!("#!/bin/sh\nfor last; do :; done\ncase \" $* \" in *\" offline-box \"*) exit 255 ;; esac\nexport HOME={}\nunset XDG_STATE_HOME\n{first}\nexec sh -c \"$last\"\n", home.display()));
    let mut cfg = crate::test_shared::config(&dir.0.join("host"));
    cfg.ssh_bin = ssh;
    (World::attach(Arc::new(crate::test_shared::shared_with(cfg)), dir, ids), kept)
}

/// An account of this host on the computer `host`.
fn account(w: &World, program: &str, host: Option<&str>) -> String {
    crate::accounts::of(&w.shared).lock().unwrap().create_with(program, "an account", host).unwrap().id
}

/// A conversation the program wrote itself under `account` on the other computer (`kept`: the folder of the records Lico keeps there).
fn wrote(kept: &std::path::Path, program: &str, account: &str, id: &str, lines: &[Value], at: i64) {
    let home = kept.parent().unwrap().parent().unwrap().join("accounts").join(account).join(program);
    let record = if program == "claude" { home.join("projects/-srv-work").join(format!("{id}.jsonl")) } else { home.join("sessions/2026/12").join(format!("rollout-of-a-day-{id}.jsonl")) };
    std::fs::create_dir_all(record.parent().unwrap()).unwrap();
    std::fs::write(&record, lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
    assert!(std::process::Command::new("touch").arg("-d").arg(format!("@{at}")).arg(record).status().unwrap().success());
}

fn person(text: &str) -> Value {
    json!({"type": "user", "cwd": "/srv/work", "message": {"role": "user", "content": text}})
}

fn agent(text: &str) -> Value {
    json!({"type": "assistant", "cwd": "/srv/work", "message": {"role": "assistant", "content": [{"type": "text", "text": text}]}})
}

fn codex_person(texts: &[&str]) -> Value {
    json!({"type": "response_item", "payload": {"type": "message", "role": "user", "content": texts.iter().map(|t| json!({"type": "input_text", "text": t})).collect::<Vec<_>>()}})
}

fn keep(kept: &std::path::Path, name: &str, sayings: &[(&str, &str)], about: Option<&str>, at: i64) {
    let record = kept.join(format!("{name}.jsonl"));
    let lines: String = sayings.iter().map(|(kind, text)| format!("{}\n", json!({"v": 1, "t": kind, "text": text, "at": at}))).collect();
    std::fs::write(&record, lines).unwrap();
    let mut files = vec![record.clone()];
    if let Some(about) = about {
        files.push(kept.join(format!("{name}.about")));
        std::fs::write(&files[1], about).unwrap();
    }
    for file in files {
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    assert!(std::process::Command::new("touch").arg("-d").arg(format!("@{at}")).arg(record).status().unwrap().success());
}

fn handles(reply: &serde_json::Map<String, Value>) -> Vec<String> {
    reply["hits"].as_array().unwrap().iter().map(|h| h["handle"].as_str().unwrap().to_string()).collect()
}

#[test]
fn a_word_said_in_a_chat_kept_there_is_a_hit_that_names_its_computer_and_the_session_of_this_host_that_holds_it() {
    let (w, kept) = far(&["s_holds_b"]);
    keep(&kept, A, &[("user", "remember the Kiwi number 42"), ("assistant", "I will.")], Some(r#"{"cwd":"/srv/work","title":"Numbers"}"#), 1_700_000_300);
    keep(&kept, B, &[("user", "what fruit is green"), ("assistant", "A kiwi is green inside.")], None, 1_700_000_200);
    keep(&kept, C, &[("user", "nothing of that fruit here")], None, 1_700_000_100);
    w.with("s_holds_b", |s| {
        s.provider = "local";
        s.codex_thread = Some(B.into());
        s.settings.target = Some(lico_driver::Target { ssh_host: Some(HOST.into()), ..lico_driver::Target::simple("127.0.0.1:8000".parse().unwrap(), lico_driver::Api::OpenAi, "m") });
    });
    let reply = sought(&w.shared, HOST, "kiwi", None, None).unwrap();
    assert_eq!(handles(&reply), vec![format!("local:{A}"), format!("local:{B}")], "the newest first");
    assert_eq!((reply["matched"].clone(), reply["looked"].clone(), reply["next"].clone(), reply["ssh_host"].clone(), reply["cut"].clone()), (json!(2), json!(3), Value::Null, json!(HOST), json!([])));
    let (a, b) = (&reply["hits"][0], &reply["hits"][1]);
    assert_eq!(*a, json!({"handle": format!("local:{A}"), "program": "local", "at": 1_700_000_300u64, "title": "Numbers", "folder": "/srv/work", "account": null, "session": null, "said": "person: remember the Kiwi number 42", "ssh_host": HOST}));
    assert_eq!((b["title"].clone(), b["folder"].clone(), b["session"].clone(), b["said"].clone()), (json!("what fruit is green"), json!("~"), json!("s_holds_b"), json!("agent: A kiwi is green inside.")), "no note: the first words, the home there, and the tab that holds it");
    let text = reply["text"].as_str().unwrap();
    assert!(text.starts_with(&format!("find: kiwi in the chats kept on {HOST}\nchats: 2 of 2 that hold every word (3 looked at)\n")) && text.contains(&format!("  local:{A} ")) && text.contains("\"Numbers\" (/srv/work) - person: remember the Kiwi number 42"), "{text}");
    // the title and the folder are judged as one line, and such a hit has no saying
    let by_title = sought(&w.shared, HOST, "numbers srv", None, None).unwrap();
    assert_eq!((handles(&by_title), by_title["hits"][0]["said"].clone()), (vec![format!("local:{A}")], Value::Null));
    let none = sought(&w.shared, HOST, "pineapple", None, None).unwrap();
    assert_eq!((handles(&none).len(), none["matched"].clone(), none["looked"].clone()), (0, json!(0), json!(3)));
    assert!(none["text"].as_str().unwrap().contains(&format!("no evidence: no chat kept on {HOST} holds every word")));
}

#[test]
fn a_word_that_is_only_in_a_hidden_value_finds_nothing_and_a_hit_shows_no_secret() {
    let (w, kept) = far(&[]);
    keep(&kept, A, &[("user", "the password = plum-7731-quince")], None, 1_700_000_300);
    keep(&kept, B, &[("user", "hello there"), ("user", "the fruit is a plum\napi_key: sk-0123456789")], None, 1_700_000_200);
    let hidden = sought(&w.shared, HOST, "plum-7731-quince", None, None).unwrap();
    assert_eq!((handles(&hidden).len(), hidden["matched"].clone(), hidden["looked"].clone()), (0, json!(0), json!(2)), "the far end named it, and it is no hit here: what cannot be shown is not matched");
    let shown = sought(&w.shared, HOST, "plum", None, None).unwrap();
    assert_eq!(handles(&shown), vec![format!("local:{B}")]);
    let all = shown.get("text").and_then(Value::as_str).unwrap().to_string() + &shown["hits"].to_string();
    assert!(all.contains("<hidden>") && !all.contains("sk-0123456789"), "{all}");
}

#[test]
fn the_page_that_follows_starts_after_the_last_hit_and_a_pointer_that_names_no_record_is_refused() {
    let (w, kept) = far(&[]);
    for (name, at) in [(A, 1_700_000_300), (B, 1_700_000_200), (C, 1_700_000_100)] {
        keep(&kept, name, &[("user", "an apple a day")], None, at);
    }
    let first = sought(&w.shared, HOST, "apple", Some(2), None).unwrap();
    assert_eq!((handles(&first), first["matched"].clone(), first["next"].clone()), (vec![format!("local:{A}"), format!("local:{B}")], json!(3), json!(format!("local:{B}"))));
    let second = sought(&w.shared, HOST, "apple", Some(2), first["next"].as_str()).unwrap();
    assert_eq!((handles(&second), second["matched"].clone(), second["next"].clone()), (vec![format!("local:{C}")], json!(1), Value::Null));
    assert_eq!(sought(&w.shared, HOST, "apple", None, Some("local:s0000000000000gone")).err(), Some("record_not_found"), "the page is gone");
    for bad in ["claude:abc", "local:../x", "local:", A] {
        assert_eq!(sought(&w.shared, HOST, "apple", None, Some(bad)).err(), Some("bad_request"), "{bad}: no name of a record of that kind");
    }
    for bad in ["", "a b c d e f g h i"] {
        assert_eq!(sought(&w.shared, HOST, bad, None, None).err(), Some("bad_request"), "{bad:?}");
    }
    assert_eq!(handles(&sought(&w.shared, HOST, "apple", Some(1000), None).unwrap()).len(), 3, "a limit over the most is the most");
}

#[test]
fn a_computer_that_does_not_answer_is_said_so_and_one_that_keeps_no_chat_has_no_hit() {
    let (w, kept) = far(&[]);
    assert_eq!(sought(&w.shared, "offline-box", "apple", None, None).err(), Some("ssh_unreachable"));
    let empty = sought(&w.shared, HOST, "apple", None, None).unwrap();
    assert_eq!((handles(&empty).len(), empty["looked"].clone(), empty["next"].clone()), (0, json!(0), Value::Null));
    std::fs::set_permissions(&kept, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(sought(&w.shared, HOST, "apple", None, None).err(), Some("record_refused"));
    // the call of the socket refuses what is no search before it takes a place among the searches or asks that computer anything
    assert_eq!(find(&w.shared, "offline-box", "bad\u{7}word", None, None).err(), Some("bad_request"));
}

#[test]
fn a_conversation_claude_or_codex_wrote_there_is_a_hit_with_its_account_that_opens_as_its_card() {
    let (w, kept) = far(&["s_holds_talk"]);
    let (claude, codex) = (account(&w, "claude", Some(HOST)), account(&w, "codex", Some(HOST)));
    let (elsewhere, here) = (account(&w, "claude", Some("other-box")), account(&w, "claude", None));
    wrote(&kept, "claude", &claude, TALK, &[person("plan the Mango release"), agent("The mango is ripe.")], 1_700_000_300);
    let meta = json!({"type": "session_meta", "payload": {"id": THREAD, "cwd": "/srv/crate"}});
    wrote(&kept, "codex", &codex, OTHER, &[meta, codex_person(&["<environment_context>\n  <cwd>/srv/crate</cwd>", "ship the mango crate"])], 1_700_000_200);
    for (other, at) in [(&elsewhere, 1_700_000_250), (&here, 1_700_000_240)] {
        wrote(&kept, "claude", other, OTHER, &[person("a mango under an account that is not of this computer")], at);
    }
    keep(&kept, A, &[("user", "a mango kept by Lico")], None, 1_700_000_100);
    w.with("s_holds_talk", |s| {
        s.provider = "claude";
        s.account = Some(claude.clone());
        s.codex_thread = Some(TALK.into());
        s.settings.name = Some("Release plan".into());
    });
    let reply = sought(&w.shared, HOST, "mango", None, None).unwrap();
    assert_eq!(handles(&reply), vec![format!("claude:{TALK}@{claude}"), format!("codex:{THREAD}@{codex}"), format!("local:{A}")], "the three kinds as one list, the newest first; only the accounts of this host on that computer");
    assert_eq!((reply["matched"].clone(), reply["looked"].clone(), reply["next"].clone(), reply["cut"].clone()), (json!(3), json!(3), Value::Null, json!([])));
    let talk = json!({"handle": format!("claude:{TALK}@{claude}"), "program": "claude", "at": 1_700_000_300u64, "title": "Release plan", "folder": "/srv/work", "account": claude, "session": "s_holds_talk", "said": "agent: The mango is ripe.", "ssh_host": HOST, "context": {"number": 0, "program": "claude", "models": []}});
    assert_eq!(reply["hits"][0], talk, "the title of the tab that holds it, and so the saying that holds the word");
    let thread = json!({"handle": format!("codex:{THREAD}@{codex}"), "program": "codex", "at": 1_700_000_200u64, "title": "ship the mango crate", "folder": "/srv/crate", "account": codex, "session": null, "said": null, "ssh_host": HOST});
    assert_eq!(reply["hits"][1], thread, "it is named by the id its first line gives; its first words are its title: what Codex wrote for itself is not");
    assert_eq!((reply["hits"][2]["program"].clone(), reply["hits"][2]["account"].clone()), (json!("local"), Value::Null));
    let second = sought(&w.shared, HOST, "mango", Some(1), reply["hits"][0]["handle"].as_str()).unwrap();
    assert_eq!((handles(&second), second["matched"].clone(), second["next"].clone()), (vec![format!("codex:{THREAD}@{codex}")], json!(2), json!(format!("codex:{OTHER}@{codex}"))), "a page starts after a conversation of a program as after a kept chat; the place of a page is the name of the file there");
}

#[test]
fn a_conversation_there_that_a_session_went_on_from_opens_that_session() {
    let (w, kept) = far(&["s_went_on"]);
    let claude = account(&w, "claude", Some(HOST));
    wrote(&kept, "claude", &claude, OTHER, &[person("the first half, about a papaya")], 1_700_000_300);
    w.with("s_went_on", |s| {
        s.provider = "claude";
        s.account = Some(claude.clone());
        s.holds(OTHER);
        s.begins_context(crate::contexts::Begins::HandedOver);
        s.holds(TALK);
    });
    let reply = sought(&w.shared, HOST, "papaya", None, None).unwrap();
    assert_eq!((handles(&reply), reply["hits"][0]["session"].clone()), (vec![format!("claude:{OTHER}@{claude}")], json!("s_went_on")));
    assert_eq!(reply["hits"][0]["context"], json!({"number": 0, "program": "claude", "models": []}), "the context it was, before the session went on");
}

#[test]
fn what_a_program_wrote_on_the_side_of_the_person_is_no_saying_here_as_in_the_lists_of_this_machine() {
    let (w, kept) = far(&[]);
    let (claude, codex) = (account(&w, "claude", Some(HOST)), account(&w, "codex", Some(HOST)));
    let command = "<command-message>orchestration</command-message>\n<command-name>/orchestration</command-name>\n<command-args>peel the banana</command-args>";
    let output = format!("<local-command-stdout>{}the banana at the end of a long output", "a line of output\n".repeat(60));
    let said: [(&str, String); 5] = [
        ("aaaaaaaa-0000-4ccc-8ddd-eeeeeeeeeeee", command.to_string()),
        ("aaaaaaaa-1111-4ccc-8ddd-eeeeeeeeeeee", "<local-command-stdout>one banana</local-command-stdout>".to_string()),
        ("aaaaaaaa-2222-4ccc-8ddd-eeeeeeeeeeee", output),
        ("aaaaaaaa-3333-4ccc-8ddd-eeeeeeeeeeee", "You have 1 orchestration message. Its preview: a banana".to_string()),
        ("aaaaaaaa-4444-4ccc-8ddd-eeeeeeeeeeee", "<task-notification>the banana task ended</task-notification>".to_string()),
    ];
    for (n, (id, text)) in said.iter().enumerate() {
        wrote(&kept, "claude", &claude, id, &[person("hello"), person(text)], 1_700_000_300 - n as i64);
    }
    let rules = format!("# AGENTS.md instructions\n{}a banana rule at the end", "a rule of the folder\n".repeat(60));
    wrote(&kept, "codex", &codex, TALK, &[codex_person(&["<environment_context>\n  the banana folder"]), codex_person(&["hello"])], 1_700_000_200);
    wrote(&kept, "codex", &codex, OTHER, &[codex_person(&[rules.as_str(), "hello"])], 1_700_000_190);
    wrote(&kept, "codex", &codex, THREAD, &[codex_person(&["<user_instructions>x", "hello"]), codex_person(&["a banana for Codex"])], 1_700_000_180);
    let reply = sought(&w.shared, HOST, "banana", None, None).unwrap();
    assert_eq!(handles(&reply), vec![format!("claude:{}@{claude}", said[0].0), format!("codex:{THREAD}@{codex}")], "a command with words is what the person typed; an output, a notice, a wake-up sentence and what Codex reads are not");
    assert_eq!((reply["matched"].clone(), reply["looked"].clone()), (json!(2), json!(8)), "what the far end named and this machine does not count is no match");
    assert_eq!((reply["hits"][0]["said"].clone(), reply["hits"][1]["said"].clone()), (json!("person: /orchestration peel the banana"), json!("person: a banana for Codex")));
    let markup = sought(&w.shared, HOST, "command-args", None, None).unwrap();
    assert_eq!((handles(&markup).len(), markup["matched"].clone()), (0, json!(0)), "the markup of a command is not a word the person said");
}

#[test]
fn a_record_too_long_for_one_call_is_gone_on_with_by_the_page_that_follows() {
    let (w, kept) = far_with(&[], lico_ssh::testing::STEPPED);
    let claude = account(&w, "claude", Some(HOST));
    let mut lines = vec![person("the start of a long talk")];
    lines.extend((1..200).map(|n| if n == 190 { person("the word is persimmon") } else { agent(&format!("filling {n}")) }));
    wrote(&kept, "claude", &claude, TALK, &lines, 1_700_000_300);
    let key = format!("claude:{TALK}@{claude}");
    let first = sought(&w.shared, HOST, "persimmon", None, None).unwrap();
    let read: usize = lines[..127].iter().map(|l| l.to_string().len() + 1).sum();
    assert_eq!((handles(&first).len(), first["matched"].clone(), first["looked"].clone(), first["cut"].clone(), first["next"].clone()), (0, json!(0), json!(0), json!(["chats: time"]), json!(format!("{key}+{read}"))), "the call ended inside the record");
    let text = first["text"].as_str().unwrap();
    assert!(text.contains("no evidence yet: the search ended before the end of the list") && text.ends_with(&format!("limits: chats: time\nnext page: --after {key}+{read}\n")), "the command line prints the place to go on from: {text}");
    let second = sought(&w.shared, HOST, "persimmon", None, first["next"].as_str()).unwrap();
    assert_eq!((handles(&second), second["matched"].clone(), second["cut"].clone(), second["next"].clone(), second["hits"][0]["said"].clone()), (vec![key.clone()], json!(1), json!([]), Value::Null, json!("person: the word is persimmon")));
    assert!(!second["text"].as_str().unwrap().contains("next page"), "no page follows the last: {}", second["text"]);
    for bad in [format!("{key}+"), format!("{key}+0"), format!("{key}+x"), format!("claude:{TALK}+4")] {
        assert_eq!(sought(&w.shared, HOST, "persimmon", None, Some(&bad)).err(), Some("bad_request"), "{bad}");
    }
}

#[test]
fn the_lines_that_are_sayings_there_are_the_ones_the_rule_of_this_computer_reads_from_the_same_record() {
    let (w, kept) = far(&[]);
    let (claude, codex) = (account(&w, "claude", Some(HOST)), account(&w, "codex", Some(HOST)));
    let block = |text: &str| json!({"type": "text", "text": text});
    let line = |kind: &str, content: Value| json!({"type": kind, "cwd": "/srv/work", "message": {"role": kind, "content": content}});
    let (mut helper, mut meta) = (agent("a helper said mk04"), person("the program noted mk05"));
    (helper["isSidechain"], meta["isMeta"]) = (json!(true), json!(true));
    let of_claude = vec![
        person("the person asked mk01"),
        agent("the agent answered mk02"),
        line("user", json!([{"type": "tool_result", "tool_use_id": "t1", "content": "the tool printed mk03"}])),
        helper,
        meta,
        person("<command-message>mk06</command-message>\n<command-name>/mk07</command-name>\n<command-args>typed mk08</command-args>"),
        person("<local-command-stdout>printed mk09</local-command-stdout>"),
        line("assistant", json!([{"type": "thinking", "thinking": "thought mk10"}, block("then said mk11"), {"type": "tool_use", "id": "t2", "name": "Bash", "input": {"command": "echo mk12"}}])),
        line("user", json!([block("<task-notification>mk13</task-notification>"), block("and typed mk14")])),
        json!({"type": "summary", "summary": "a summary of mk15"}),
    ];
    let message = |role: &str, texts: &[&str]| {
        let kind = if role == "assistant" { "output_text" } else { "input_text" };
        json!({"type": "response_item", "payload": {"type": "message", "role": role, "content": texts.iter().map(|t| json!({"type": kind, "text": t})).collect::<Vec<_>>()}})
    };
    let of_codex = vec![
        json!({"type": "session_meta", "payload": {"id": THREAD, "cwd": "/srv/crate", "instructions": "be mk21"}}),
        message("user", &["<environment_context>\n  <cwd>/srv/mk22</cwd>\n</environment_context>", "the person asked mk23"]),
        message("assistant", &["the agent answered mk24"]),
        message("developer", &["a developer note mk25"]),
        json!({"type": "response_item", "payload": {"type": "function_call_output", "output": "printed mk26"}}),
        json!({"type": "event_msg", "payload": {"type": "agent_message", "message": "an event of mk27"}}),
        message("user", &["# AGENTS.md instructions for mk28"]),
        json!({"type": "response_item", "payload": {"type": "reasoning", "summary": [{"type": "summary_text", "text": "reasoned mk29"}]}}),
    ];
    wrote(&kept, "claude", &claude, TALK, &of_claude, 1_700_000_300);
    wrote(&kept, "codex", &codex, OTHER, &of_codex, 1_700_000_200);
    let mut said = Vec::new();
    for (program, lines, marks) in [("claude", &of_claude, 1..=15), ("codex", &of_codex, 21..=29)] {
        let record: String = lines.iter().map(|l| format!("{l}\n")).collect();
        let here = lico_sayings::read_turns(program, record.as_bytes(), false).into_iter().map(|turn| turn.1).collect::<Vec<_>>().join("\n");
        for mark in marks.map(|n| format!("mk{n:02}")) {
            let there = sought(&w.shared, HOST, &mark, None, None).unwrap();
            assert_eq!(there["matched"] == json!(1), here.contains(&mark), "{program} {mark}: there {} and here {here:?}", there["text"]);
            said.extend(here.contains(&mark).then_some(mark));
        }
    }
    assert_eq!(said, ["mk01", "mk02", "mk07", "mk08", "mk11", "mk14", "mk23", "mk24"], "the sayings, by both ways of reading (a command the person typed is its name and its words)");
}

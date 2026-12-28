//! `find.words`: the conversations of this machine whose title, folder or one saying holds every word. They are records of Claude in a private home; nothing of the person's own is read.

use super::{Session, World};
use lico_stage::flows::three_programs;
use lico_stage::{protocol, seeds, Folder, Start};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const INSIDE: &str = "7c1d2e3f-0000-4000-8000-0000000000a1";
const OUTSIDE: &str = "7c1d2e3f-0000-4000-8000-0000000000b1";
const SECRET: &str = "7c1d2e3f-0000-4000-8000-0000000000c1";
const GHOST: &str = "claude:7c1d2e3f-0000-4000-8000-00000000ffff";
const PRIVATE_NOTE: &str = "hunter2-is-not-for-a-reader";

fn handle(id: &str) -> String {
    format!("claude:{id}")
}

/// A conversation held in `folder`: what the person said, what Claude said, and so on.
fn conversation(home: &Path, folder: &Path, id: &str, said: &[&str]) {
    let line = |(n, text): (usize, &&str)| {
        let person = n % 2 == 0;
        let role = if person { "user" } else { "assistant" };
        let content = if person { json!(text) } else { json!([{"type": "text", "text": text}]) };
        let mut line = json!({"type": role, "version": "2.1.330", "timestamp": format!("2026-11-01T10:00:{:02}Z", n * 5), "message": {"role": role, "content": content}});
        if n == 0 {
            line["cwd"] = json!(folder);
            line["sessionId"] = json!(id);
        }
        line
    };
    let lines: Vec<Value> = said.iter().enumerate().map(line).collect();
    seeds::record(&home.join(".claude/projects/-work-alpha").join(format!("{id}.jsonl")), &lines, 1_793_527_200);
}

/// Two folders of which one name begins with the other, a conversation held in each, and one that says a secret.
fn with_conversations() -> (World, PathBuf, PathBuf) {
    let folder = Folder::new();
    let (alpha, alphabet) = (folder.folder("alpha").canonicalize().unwrap(), folder.folder("alphabet").canonicalize().unwrap());
    let home = folder.join("home");
    conversation(&home, &alpha, INSIDE, &["where is the ferry timetable kept", "In the blue binder, as the plan says.", "thanks"]);
    conversation(&home, &alphabet, OUTSIDE, &["what does the ferry cost", "Nine coins."]);
    conversation(&home, &alpha, SECRET, &[&format!("my password: {PRIVATE_NOTE} and the ferry"), "I will not repeat it."]);
    let start = Start::default().args(three_programs(&folder, "yes"));
    (World::of(folder, start), alpha, alphabet)
}

impl World {
    /// The answer to a search, which keeps to the protocol.
    #[track_caller]
    fn found(&self, query: &str, more: Value) -> Value {
        let mut request = json!({"op": "find.words", "query": query});
        more.as_object().unwrap().iter().for_each(|(name, value)| request[name] = value.clone());
        assert_eq!(protocol::request(&request), Vec::<String>::new());
        let answer = self.say(request);
        if answer["ok"] == 1 {
            assert_eq!(protocol::reply("find.words", &answer), Vec::<String>::new());
        }
        answer
    }
}

/// The names of the conversations found, in the order of their letters.
fn handles(answer: &Value) -> Vec<String> {
    let mut all: Vec<String> = answer["hits"].as_array().unwrap_or_else(|| panic!("{answer}")).iter().map(|hit| hit["handle"].as_str().unwrap().into()).collect();
    all.sort();
    all
}

#[test]
fn a_conversation_is_found_by_the_words_of_its_title_of_a_saying_and_of_its_folder() {
    let (w, alpha, alphabet) = with_conversations();
    let title = w.found("ferry", json!({}));
    assert!(title["ok"] == 1 && title["matched"] == 2 && title["words"] == json!(["ferry"]) && title["next"].is_null() && title["history"].is_object(), "{title}");
    assert_eq!(handles(&title), [handle(INSIDE), handle(OUTSIDE)]);
    for hit in title["hits"].as_array().unwrap() {
        let held = if hit["handle"] == handle(INSIDE) { &alpha } else { &alphabet };
        assert!(hit["folder"] == json!(held) && hit["program"] == "claude" && hit["said"].is_null(), "the title held the word, so no saying is shown: {hit}");
    }

    let said = w.found("binder", json!({}));
    assert_eq!(handles(&said), [handle(INSIDE)]);
    assert!(said["hits"][0]["said"].as_str().unwrap().contains("binder"), "{said}");

    let path = w.found("alphabet", json!({}));
    assert_eq!(handles(&path), [handle(OUTSIDE)]);
    assert!(path["hits"][0]["said"].is_null(), "{path}");
    assert_eq!(handles(&w.found("ferry alphabet", json!({}))), [handle(OUTSIDE)], "a word of the title and one of the folder");
    assert_eq!(handles(&w.found("alpha", json!({}))), [handle(INSIDE), handle(OUTSIDE), handle(SECRET)], "a part of a word is enough");

    let nothing = w.found("ferry lighthouse", json!({}));
    assert!(nothing["ok"] == 1 && nothing["matched"] == 0 && nothing["hits"] == json!([]) && nothing["text"].as_str().unwrap().contains("no evidence"), "{nothing}");
}

#[test]
fn what_stands_after_the_word_password_is_neither_searched_nor_shown() {
    let (w, ..) = with_conversations();
    let secret = w.found(PRIVATE_NOTE, json!({}));
    let (first, rest) = secret["text"].as_str().unwrap().split_once('\n').unwrap();
    assert!(secret["ok"] == 1 && secret["matched"] == 0 && !rest.contains(PRIVATE_NOTE), "{first}\n{rest}");
}

#[test]
fn the_next_page_begins_where_the_last_one_ended_and_what_is_no_search_is_refused() {
    let (w, ..) = with_conversations();
    let first = w.found("ferry", json!({"limit": 1}));
    assert!(first["ok"] == 1 && first["matched"] == 2 && first["hits"].as_array().unwrap().len() == 1 && first["next"] == first["hits"][0]["handle"], "{first}");
    let second = w.found("ferry", json!({"limit": 1, "after": first["next"]}));
    assert!(second["ok"] == 1 && second["matched"] == 1 && second["hits"].as_array().unwrap().len() == 1 && second["next"].is_null(), "{second}");
    let mut both = [handles(&first), handles(&second)].concat();
    both.sort();
    assert_eq!(both, [handle(INSIDE), handle(OUTSIDE)], "each once");

    assert_eq!(w.found("ferry", json!({"after": GHOST}))["error"], "record_not_found");
    let nine = (0..9).map(|n| format!("w{n}")).collect::<Vec<_>>().join(" ");
    let wrong = [
        json!({"query": ""}), json!({"query": "   "}), json!({"query": nine}), json!({"query": "x".repeat(65)}), json!({"query": "ferry", "limit": 0}), json!({"query": "ferry", "limit": 31}),
        json!({"query": "ferry", "after": ""}), json!({"query": "ferry", "kind": "files"}), json!({"query": "ferry", "stray": 1}), json!({}),
    ];
    for mut request in wrong {
        request["op"] = json!("find.words");
        assert_eq!(w.refused(request.clone()), "bad_request", "{request}");
    }
}

#[test]
fn the_command_prints_what_was_found_and_its_end_says_whether_it_was_refused() {
    let (w, ..) = with_conversations();
    let find = |args: &[&str]| {
        let done = w.cli(&[&["find"], args].concat());
        (done.status.code().unwrap(), String::from_utf8(done.stdout).unwrap())
    };
    let (end, printed) = find(&["binder"]);
    assert!(end == 0 && [&handle(INSIDE), "binder", "chats: 1 of 1"].iter().all(|part| printed.contains(*part)), "{end} {printed}");
    let (end, printed) = find(&["ferry", "--limit", "1"]);
    assert!(end == 0 && printed.contains("chats: 1 of 2"), "{end} {printed}");
    let (end, printed) = find(&["ferry", "--after", GHOST]);
    assert!(end == 2 && serde_json::from_str::<Value>(&printed).unwrap()["error"] == "record_not_found", "{end} {printed}");
    for args in [&[][..], &["--limit", "5"], &["ferry", "--limit"], &["ferry", "--limit", "x"], &["ferry", "--kind", "chats"]] {
        assert_ne!(find(args).0, 0, "{args:?}");
    }
}

#[test]
fn the_program_of_a_bot_is_not_offered_the_search_of_the_whole_machine() {
    let (w, alpha, _) = with_conversations();
    let made = w.ok(json!({"op": "bot.pin", "dir": alpha, "kind": "claude"}));
    assert_eq!(protocol::reply("bot.pin", &made), Vec::<String>::new());
    let bot = Session { id: made["session"].as_str().unwrap().into(), generation: 0 };
    let door = w.door(&bot);
    let (_, listed) = door.rpc("tools/list", Some(json!({})), Some(1), &[]);
    let tool = listed["result"]["tools"].as_array().unwrap().iter().find(|tool| tool["name"] == "bot").expect("a Bot has the tool of Bots");
    let action = &tool["inputSchema"]["properties"]["action"];
    assert!(action.is_object() && !action.to_string().contains("words"), "{action}");
    for (name, arguments) in [("bot", json!({"action": "words", "query": "ferry"})), ("find.words", json!({"query": "ferry"})), ("words", json!({"query": "ferry"}))] {
        let (_, answer) = door.rpc("tools/call", Some(json!({"name": name, "arguments": arguments})), Some(1), &[]);
        assert!(answer.get("error").is_some() || answer["result"]["isError"] == true, "{name}: {answer}");
    }
}

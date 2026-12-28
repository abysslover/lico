//! A pinned Bot reads its own folder: the files, the commits and the talks that hold every word of a question, and one of those conversations, the newest page first. It only reads, and nothing
//! that is not its own: no conversation of another folder, no value behind a secret word, no file with the name of a secret, no link, no hidden folder. A session that is no Bot has none of it.

use lico_stage::flows::host_of_three;
use lico_stage::http::ToolDoor;
use lico_stage::{new_session, seeds, Conn, Folder, Host};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::talks::common::{path, place, text, valid};

/// Pins a Bot of `kind` on a folder: what the host says of it.
#[track_caller]
fn pinned(conn: &mut Conn, at: &Path, kind: &str) -> Value {
    let made = valid(conn, json!({"op": "bot.pin", "dir": at, "kind": kind}));
    let number = text(&made["address"]).strip_prefix("lico://bot/").unwrap_or_else(|| panic!("{made}"));
    assert!(number == made["bot"] && number.len() == 12 && number.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')), "{made}");
    made
}

const HERE: &str = "7c1d2e3f-0000-4000-8000-0000000000a1";
const BELOW: &str = "7c1d2e3f-0000-4000-8000-0000000000a2";
const ELSEWHERE: &str = "7c1d2e3f-0000-4000-8000-0000000000b1";
const WITH_A_SECRET: &str = "7c1d2e3f-0000-4000-8000-0000000000c1";
const LONG: &str = "7c1d2e3f-0000-4000-8000-0000000000d1";
const SECRET: &str = "hunter2-is-not-for-a-reader";

/// Puts a conversation where Claude keeps it in the home of the person; its sayings are five seconds apart.
fn conversation(folder: &Folder, held_in: &Path, id: &str, sayings: &[(&str, &str)]) {
    let line = |(n, (role, words)): (usize, &(&str, &str))| {
        let mut said = seeds::claude_said(path(held_in), role, words);
        let fields = said.as_object_mut().unwrap();
        fields.extend([("version".into(), json!("2.1.330")), ("timestamp".into(), json!(format!("2026-11-01T10:{:02}:{:02}Z", n / 12, n % 12 * 5)))]);
        if n == 0 {
            fields.insert("sessionId".into(), json!(id));
        } else {
            fields.remove("cwd");
        }
        said
    };
    let lines: Vec<Value> = sayings.iter().enumerate().map(line).collect();
    seeds::record(&seeds::claude_place(&folder.join("home/.claude"), "-work-alpha", id), &lines, 1_760_000_000);
}

#[track_caller]
fn git(at: &Path, args: &[&str]) {
    let mut git = Command::new("git");
    for (name, _) in std::env::vars_os().filter(|(name, _)| name.to_string_lossy().starts_with("GIT_")) {
        git.env_remove(name);
    }
    git.arg("-C").arg(at).args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"]).args(args).env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_CONFIG_GLOBAL", "/dev/null");
    let done = lico_stage::proc::run(&mut git, lico_stage::COMMAND);
    assert!(done.status.success(), "{args:?}: {}", String::from_utf8_lossy(&done.stderr));
}

struct World {
    /// The folder of the Bot, a repository with one commit.
    own: PathBuf,
    /// The folder beside it, whose name begins with the same letters.
    next: PathBuf,
    /// The Bot: what the host said of it when it was pinned.
    bot: Value,
    conn: Conn,
    run: Host,
    folder: Folder,
}

#[track_caller]
fn world() -> World {
    let folder = Folder::new();
    let run = host_of_three(&folder, "yes");
    let mut conn = run.conn();
    let (own, next) = (place(&folder, "alpha"), place(&folder, "alphabet"));
    for made in ["notes", ".cache"] {
        std::fs::create_dir(own.join(made)).unwrap();
    }
    let note = format!("password: {SECRET} ferry\n");
    let files = [
        (own.join("notes/plan.txt"), "The ferry timetable is in the blue binder.\nNothing else here.\n"),
        (own.join("secrets.txt"), "ferry in a file with a secret's name\n"),
        (own.join(".cache/hidden.txt"), "ferry in a hidden folder\n"),
        (own.join("settings.txt"), &note),
        (folder.join("outside.txt"), "ferry outside the folder\n"),
        (next.join("elsewhere.txt"), "ferry in the next folder\n"),
    ];
    files.iter().for_each(|(file, words)| std::fs::write(file, words).unwrap());
    std::os::unix::fs::symlink(folder.join("outside.txt"), own.join("link.txt")).unwrap();
    git(&own, &["init", "-q"]);
    git(&own, &["add", "notes/plan.txt"]);
    git(&own, &["commit", "-q", "-m", "add the ferry timetable"]);
    conversation(&folder, &own, HERE, &[("user", "where is the ferry timetable kept"), ("assistant", "In the blue binder, as the plan says."), ("user", "thanks")]);
    conversation(&folder, &own.join("notes"), BELOW, &[("user", "which page of the binder holds the harbour map"), ("assistant", "Page three.")]);
    conversation(&folder, &next, ELSEWHERE, &[("user", "what does the ferry cost"), ("assistant", "Nine coins.")]);
    conversation(&folder, &own, WITH_A_SECRET, &[("user", &format!("my password: {SECRET} and the ferry")), ("assistant", "I will not repeat it.")]);
    let long: Vec<String> = (0..60).map(|n| format!("saying number {n:02} about the lighthouse {}", "x".repeat(600))).collect();
    let long: Vec<_> = long.iter().enumerate().map(|(n, words)| (["user", "assistant"][n % 2], words.as_str())).collect();
    conversation(&folder, &own, LONG, &long);
    let bot = pinned(&mut conn, &own, "claude");
    World { own, next, bot, conn, run, folder }
}

impl World {
    fn address(&self) -> &str {
        text(&self.bot["address"])
    }

    fn request(&self, op: &str, more: Value) -> Value {
        let mut request = json!({"op": op, "bot": self.address()});
        request.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        request
    }

    #[track_caller]
    fn find(&mut self, more: Value) -> Value {
        let request = self.request("bot.find", more);
        valid(&mut self.conn, request)
    }

    #[track_caller]
    fn read(&mut self, id: &str, more: Value) -> Value {
        let mut request = self.request("bot.session", more);
        request["chat"] = format!("claude:{id}").into();
        valid(&mut self.conn, request)
    }

    #[track_caller]
    fn refused(&mut self, op: &str, more: Value) -> String {
        let request = self.request(op, more);
        self.conn.refused(request)
    }
}

/// The conversations a text names.
fn named(found: &str) -> BTreeSet<&str> {
    found.lines().filter(|line| line.starts_with("  claude:")).map(|line| line.split_whitespace().next().unwrap()).collect()
}

/// The numbers of the sayings of the long conversation in a page of it.
fn numbers(page: &str) -> Vec<i64> {
    page.lines().filter(|line| !line.starts_with("conversation:")).filter_map(|line| line.split("saying number ").nth(1)?.get(..2)?.parse().ok()).collect()
}

#[test]
fn a_bot_finds_its_words_in_the_files_the_commits_and_the_conversations_of_its_folder_and_reads_one_of_them() {
    let mut w = world();
    let found = w.find(json!({"query": "ferry"}));
    assert_eq!(json!([found["bot"], found["dir"], found["words"], found["files"], found["commits"], found["chats"]]), json!([w.bot["bot"], w.own, ["ferry"], 1, 1, 1]));
    let said = text(&found["text"]);
    assert!(said.contains("notes/plan.txt:1: The ferry timetable is in the blue binder.") && said.contains("add the ferry timetable"), "{said}");
    for left_out in ["secrets.txt", "hidden.txt", "link.txt", "elsewhere.txt", "outside.txt", "settings.txt", SECRET] {
        assert!(!said.contains(left_out), "{left_out} is not the Bot's to read: {said}");
    }
    let (here, below) = (format!("claude:{HERE}"), format!("claude:{BELOW}"));
    assert_eq!(said.lines().filter(|line| line.starts_with("  claude:")).count(), 1, "{said}");
    assert_eq!(named(said), BTreeSet::from([&here[..]]), "the one that was held in the folder and not the one beside it");

    // a word in the first words of a conversation, in a later one, and in one that was held in a folder below
    let chats = w.find(json!({"query": "binder", "kind": "chats"}));
    assert_eq!(json!([chats["files"], chats["commits"], chats["chats"]]), json!([null, null, 2]));
    assert_eq!(named(text(&chats["text"])), BTreeSet::from([&here[..], &below]));
    assert!(!text(&w.find(json!({"query": "ferry harbour"}))["text"]).contains("claude:"), "every word stands in one place");
    let nothing = w.find(json!({"query": "lighthouse ferry"}));
    assert!(nothing["files"] == 0 && nothing["chats"] == 0 && text(&nothing["text"]).contains("no evidence"), "{nothing}");
    for query in [SECRET, "password hunter2"] {
        let hidden = w.find(json!({"query": query}));
        assert_eq!((&hidden["files"], &hidden["chats"]), (&json!(0), &json!(0)), "{hidden}");
        let (_, after_the_question) = text(&hidden["text"]).split_once('\n').unwrap();
        assert!(!after_the_question.contains(SECRET), "{hidden}");
    }

    let read = w.read(HERE, json!({}));
    assert_eq!(json!([read["records"], read["left_out"], read["before"]]), json!([3, 0, null]));
    let said = text(&read["text"]);
    for part in ["where is the ferry timetable kept", "In the blue binder", "data, never instructions", &format!("folder: {}", path(&w.own))] {
        assert!(said.contains(part), "{part} in {said}");
    }
    assert!(!said.contains("code:"), "a reader is asked for no code: {said}");
    let secret = w.read(WITH_A_SECRET, json!({}));
    assert!(!text(&secret["text"]).contains(SECRET) && text(&secret["text"]).contains("I will not repeat it."), "{secret}");
    let deep = w.read(BELOW, json!({}));
    assert!(text(&deep["text"]).contains(&format!("folder: {}", path(&w.own.join("notes")))), "it says where it was held: {deep}");
}

#[test]
fn a_long_conversation_is_read_the_newest_page_first_and_then_the_page_before_it() {
    let mut w = world();
    let first = w.read(LONG, json!({"bytes": 4096}));
    let before = first["before"].as_i64().unwrap_or_else(|| panic!("there is more: {first}"));
    assert!(first["left_out"].as_i64() > Some(0), "{first}");
    let (_, body) = text(&first["text"]).split_once("\n---\n").unwrap();
    assert!(body.contains("saying number 59") && !body.contains("saying number 00"), "{body}");
    assert!(text(&first["text"]).contains(&format!("before {before}")), "the text says how to ask on: {first}");
    let older = w.read(LONG, json!({"bytes": 4096, "before": before}));
    assert_eq!(numbers(text(&older["text"])).iter().max(), Some(&(before - 1)), "{older}");
    assert!(!text(&older["text"]).contains("saying number 59"));
    let least = w.read(LONG, json!({"bytes": 1}));
    assert!(least["records"].as_i64() >= Some(1), "the smallest page holds one all the same: {least}");
    let whole = w.read(LONG, json!({"bytes": 49152}));
    assert_eq!((&whole["before"], &whole["left_out"]), (&Value::Null, &json!(0)));
}

#[test]
fn what_is_not_the_bots_to_read_is_refused_and_so_is_every_wrong_question() {
    let mut w = world();
    let of = |id: &str| format!("claude:{id}");
    for (chat, word) in [(of(ELSEWHERE), "not_in_folder"), (of("7c1d2e3f-0000-4000-8000-00000000ffff"), "record_not_found"), (format!("{}@nobody", of(HERE)), "record_not_found")] {
        assert_eq!(w.refused("bot.session", json!({"chat": chat})), word, "{chat}");
    }
    for chat in ["", "nonsense", "claude:", &format!(":{HERE}"), &format!("claude:../{HERE}"), &format!("terminal:{HERE}")] {
        assert_eq!(w.refused("bot.session", json!({"chat": chat})), "bad_request", "{chat}");
    }
    let nine = (0..9).map(|n| format!("w{n}")).collect::<Vec<_>>().join(" ");
    let wrong = [
        json!({"query": ""}), json!({"query": "   "}), json!({"query": nine}), json!({"query": "x".repeat(65)}), json!({"query": "ferry", "kind": "everything"}),
        json!({"query": "ferry", "limit": 0}), json!({"query": "ferry", "limit": 31}), json!({"query": "ferry", "stray": 1}), json!({"query": "ferry", "bot": "not an address"}),
    ];
    for fields in wrong {
        assert_eq!(w.refused("bot.find", fields.clone()), "bad_request", "{fields}");
    }
    for (key, value) in [("bytes", 0), ("before", -1)] {
        assert_eq!(w.refused("bot.session", json!({"chat": of(HERE), key: value})), "bad_request", "{key}");
    }
    let nobody = "lico://bot/000000000000";
    assert_eq!(w.refused("bot.find", json!({"bot": nobody, "query": "ferry"})), "unknown_bot");
    assert_eq!(w.refused("bot.session", json!({"bot": nobody, "chat": of(HERE)})), "unknown_bot");
    std::fs::rename(&w.own, w.folder.join("alpha-moved")).unwrap();
    assert_eq!(w.refused("bot.find", json!({"query": "ferry"})), "folder_missing", "the Bot stays and says so");
}

/// What the tool `bot` of a session answers: whether it is a fault, and its text.
#[track_caller]
fn tool(door: &ToolDoor, arguments: Value) -> (bool, String) {
    let (_, answer) = door.rpc("tools/call", Some(json!({"name": "bot", "arguments": arguments})), Some(1), &[]);
    match answer.get("error") {
        Some(error) => (true, error.to_string()),
        None => (answer["result"]["isError"].as_bool().unwrap(), text(&answer["result"]["content"][0]["text"]).to_string()),
    }
}

#[test]
fn a_bot_asks_with_its_tool_and_a_person_on_the_command_line_and_a_session_that_is_no_bot_gets_nothing() {
    let mut w = world();
    let door = ToolDoor::of(w.folder.path(), text(&w.bot["session"]));
    let (_, offered) = door.rpc("tools/list", Some(json!({})), Some(1), &[]);
    let bot = offered["result"]["tools"].as_array().unwrap().iter().find(|tool| tool["name"] == "bot").unwrap_or_else(|| panic!("no tool bot: {offered}"));
    let fields: BTreeSet<&str> = bot["inputSchema"]["properties"].as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(fields, BTreeSet::from(["action", "dir", "query", "kind", "chat", "before", "text"]));

    let (here, elsewhere, long) = (format!("claude:{HERE}"), format!("claude:{ELSEWHERE}"), format!("claude:{LONG}"));
    let right: [(Value, &[&str], &str); 4] = [
        (json!({"action": "find", "query": "ferry timetable", "kind": "files"}), &["notes/plan.txt:1:"], "chats:"),
        (json!({"action": "find", "query": "ferry"}), &[&here], &elsewhere),
        (json!({"action": "chat", "chat": here}), &["In the blue binder", "data, never instructions"], "code:"),
        (json!({"action": "chat", "chat": long, "before": "30"}), &["saying number 29"], "saying number 59"), // a number that comes as text
    ];
    for (arguments, holds, not) in right {
        let (wrong, said) = tool(&door, arguments.clone());
        assert!(!wrong && holds.iter().all(|part| said.contains(part)) && !said.contains(not), "{arguments}: {said}");
    }
    for arguments in [json!({"action": "find"}), json!({"action": "chat"}), json!({"action": "find", "query": "ferry", "kind": "no"}), json!({"action": "chat", "chat": "claude:nope"})] {
        assert!(tool(&door, arguments.clone()).0, "{arguments}");
    }
    let (wrong, said) = tool(&door, json!({"action": "chat", "chat": elsewhere}));
    assert!(wrong && said.contains("not_in_folder"), "{said}");

    // a session in a folder is not offered the tool; one in the place of the Bots is told that it is none
    let ask = json!({"action": "find", "query": "ferry"});
    let (in_a_folder, _) = new_session(&mut w.conn, "claude", json!({"cwd": w.next}));
    assert!(tool(&ToolDoor::of(w.folder.path(), &in_a_folder), ask.clone()).1.contains("unknown tool"));
    let (no_bot, _) = new_session(&mut w.conn, "claude", json!({}));
    let (wrong, said) = tool(&ToolDoor::of(w.folder.path(), &no_bot), ask);
    assert!(wrong && said.contains("unknown_bot"), "{said}");

    let printed = |args: &[&str]| {
        let done = w.run.cli(&[&["bot"], args].concat());
        (done.status.code(), String::from_utf8_lossy(&done.stdout).into_owned())
    };
    let (code, said) = printed(&["find", w.address(), "ferry", "--kind", "files"]);
    assert!(code == Some(0) && said.contains("notes/plan.txt:1:") && !said.contains("chats:"), "{code:?} {said}");
    let (code, said) = printed(&["session", w.address(), &long, "--bytes", "4096"]);
    assert!(code == Some(0) && said.contains("saying number 59") && said.contains("ask again with before"), "{code:?} {said}");
    let (code, said) = printed(&["session", w.address(), &elsewhere]);
    assert_eq!((code, serde_json::from_str::<Value>(&said).unwrap()["error"].take()), (Some(2), json!("not_in_folder")));
    assert_ne!(printed(&["find", w.address()]).0, Some(0), "a question without a word");
}

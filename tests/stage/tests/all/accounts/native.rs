//! `Native`: the home a program had before Lico, with its conversations and its login. It is open until the person turns it off, and nothing of an account reaches it.

use lico_stage::accounts::{account, accounts};
use lico_stage::agy::{a_conversation, conversation, own};
use lico_stage::http::ToolDoor;
use lico_stage::proc::environ;
use lico_stage::{argv, calls, claude_args, host, new_session, protocol, seeds, wait_until, Conn, Folder, Host, Programs, Start};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// A host whose person has a home with `~/.claude`, and Codex where `codex_home` says.
fn native_host(folder: &Folder, codex_home: &Path) -> Host {
    let args = Programs::new().with(folder, "claude", &[]).with(folder, "codex", &[]).args(folder);
    let start = Start::default().arg("--text").arg("--state-dir").arg(folder.join("state")).args(args);
    host(folder, start.env("CLAUDE_CONFIG_DIR", folder.join("home/.claude")).env("CODEX_HOME", codex_home))
}

/// The person's own conversations: two of Claude and one of Codex, the last one the newest. Returns their folder.
fn before_lico(folder: &Folder) -> PathBuf {
    let work = folder.folder("proj");
    let cwd = work.to_str().unwrap();
    let home = folder.join("home");
    seeds::claude(&home.join(".claude"), "p", own("cl-nat-old"), cwd, "native old task", "old answer", 1_760_000_100);
    seeds::claude(&home.join(".claude"), "p", own("cl-nat-new"), cwd, "native new task", "new answer", 1_760_000_500);
    seeds::codex(&home.join(".codex"), conversation(), cwd, "codex native task", "codex native answer", 1_760_000_600);
    work
}

/// The Native entries by their program.
fn natives(conn: &mut Conn) -> BTreeMap<String, Value> {
    let said = conn.ok(json!({"op": "account.list"}));
    assert_eq!(protocol::reply("account.list", &said), [""; 0]);
    said["native"].as_array().unwrap().iter().map(|n| (n["provider"].as_str().unwrap().to_string(), n.clone())).collect()
}

fn chats(conn: &mut Conn, cwd: &Path, account: Option<&str>) -> Vec<Value> {
    let mut request = json!({"op": "session.chats", "cwd": cwd});
    account.into_iter().for_each(|id| request["account"] = id.into());
    let said = conn.ok(request);
    assert_eq!(protocol::reply("session.chats", &said), [""; 0]);
    said["items"].as_array().unwrap().clone()
}

fn numbers(items: &[Value]) -> Vec<&str> {
    items.iter().map(|item| item["provider_session"].as_str().unwrap()).collect()
}

/// A request for a session of `kind` in `cwd`, on an account when one is named.
fn create(kind: &str, cwd: &Path, account: Option<&str>, latest: bool) -> Value {
    let mut request = json!({"op": "session.create", "kind": kind, "cwd": cwd, "mode": "auto"});
    account.into_iter().for_each(|id| request["account"] = id.into());
    if latest {
        request["resume_latest"] = true.into();
    }
    request
}

fn set(conn: &mut Conn, name: &str, word: &str) -> Value {
    conn.ok(json!({"op": "settings.set", name: word}))["settings"].take()
}

#[test]
fn the_home_of_each_program_is_listed_and_open_until_the_person_turns_it_off_for_that_program() {
    let folder = Folder::new();
    let host = native_host(&folder, &folder.join("home/.codex"));
    let mut conn = host.conn();
    let managed = [account(&mut conn, "claude", "ClaudeWork"), account(&mut conn, "codex", "CodexWork")];
    let work = before_lico(&folder);
    let listed = natives(&mut conn);
    let entry = |id: &str, provider: &str, label: &str, chats: u64| json!({"account": id, "provider": provider, "label": label, "state": "on", "chosen": null, "chats": chats});
    assert_eq!(listed["claude"], entry("native-claude", "claude", "Native (~/.claude)", 2));
    assert_eq!(listed["codex"], entry("native-codex", "codex", "Native (~/.codex)", 1));
    let ids: Vec<Value> = conn.ok(json!({"op": "account.list"}))["accounts"].as_array().unwrap().iter().map(|a| a["account"].clone()).collect();
    assert_eq!(ids, managed, "they stand beside the accounts, not among them");

    let all = [conversation(), own("cl-nat-new"), own("cl-nat-old")];
    assert_eq!(numbers(&chats(&mut conn, &work, None)), all, "nothing was chosen and nothing is asked first");
    let only = chats(&mut conn, &work, Some("native-claude"));
    assert_eq!(numbers(&only), [own("cl-nat-new"), own("cl-nat-old")]);
    assert!(only.iter().all(|item| item["account"] == "native-claude" && item["account_label"] == "Native (~/.claude)"), "{only:?}");
    assert_eq!(numbers(&chats(&mut conn, &work, Some(&managed[0]))), [""; 0], "an account has only its own");
    let latest = host.cli(&["chat", "latest", "--cwd", work.to_str().unwrap(), "--account", "native-claude"]);
    assert_eq!(numbers(serde_json::from_slice::<Value>(&latest.stdout).unwrap()["items"].as_array().unwrap()), [own("cl-nat-new")]);
    assert_eq!(conn.refused(create("codex", &work, Some("native-claude"), false)), "bad_request", "the home of one program is no account of the other");
    assert_eq!(conn.call(json!({"op": "settings.set", "native_claude": "maybe"}))["ok"], 0);

    assert_eq!(set(&mut conn, "native_claude", "off")["native_claude"], "off");
    let listed = natives(&mut conn);
    let claude = &listed["claude"];
    assert!(claude["state"] == "off" && claude["chosen"] == "off" && claude["chats"].is_null() && listed["codex"]["state"] == "on", "{listed:?}");
    assert_eq!(numbers(&chats(&mut conn, &work, None)), [conversation()], "the other program stays open");
    assert_eq!(conn.refused(json!({"op": "session.chats", "cwd": work, "account": "native-claude"})), "native_off");
    assert_eq!(conn.refused(create("claude", &work, Some("native-claude"), false)), "native_off");
    assert!(set(&mut conn, "native_claude", "ask").get("native_claude").is_none(), "the choice is taken back");
    assert_eq!(numbers(&chats(&mut conn, &work, None)), all);
}

#[test]
fn the_home_of_codex_is_where_codex_home_says_and_a_relative_one_is_none() {
    let elsewhere = [(); 2].map(|()| a_conversation());
    let folder = Folder::new();
    let host = native_host(&folder, &folder.join("home/other/codex-home"));
    let mut conn = host.conn();
    let work = folder.folder("proj");
    let cwd = work.to_str().unwrap();
    seeds::codex(&folder.join("home/other/codex-home"), conversation(), cwd, "the task where CODEX_HOME says", "an answer", 1_760_000_600);
    for id in &elsewhere {
        seeds::codex(&folder.join("home/.codex"), id, cwd, "a task in the default place", "an answer", 1_760_000_700);
    }
    let codex = natives(&mut conn).remove("codex").unwrap();
    assert!(codex["label"] == "Native (~/other/codex-home)" && codex["chats"] == 1, "{codex}");
    assert_eq!(numbers(&chats(&mut conn, &work, Some("native-codex"))), [conversation()]);

    let folder = Folder::new();
    let host = native_host(&folder, Path::new("relative/codex-home"));
    seeds::codex(&folder.join("home/.codex"), &elsewhere[0], folder.path().to_str().unwrap(), "a task in the default place", "an answer", 1_760_000_700);
    let codex = natives(&mut host.conn()).remove("codex").unwrap();
    assert!(codex["label"] == "Native (~/.codex)" && codex["state"] == "on" && codex["chats"].is_null(), "nothing is counted, and not the default place instead: {codex}");
}

#[test]
fn a_native_session_goes_on_in_the_home_of_the_person_with_nothing_of_an_account() {
    let folder = Folder::new();
    let home = folder.join("home");
    let host = native_host(&folder, &home.join(".codex"));
    let mut conn = host.conn();
    let managed = [account(&mut conn, "claude", "ClaudeWork"), account(&mut conn, "codex", "CodexWork")];
    let work = before_lico(&folder);
    conn.ok(json!({"op": "settings.set", "native_claude": "on", "native_codex": "on"}));

    let made = conn.ok(create("claude", &work, Some("native-claude"), true));
    assert!(made["resumed"] == true && made["resumed_chat"]["provider_session"] == own("cl-nat-new"), "{made}");
    wait_until(|| argv(&folder, "claude").iter().any(|argv| argv.windows(2).any(|two| two == ["--resume", own("cl-nat-new")])));
    let sid = made["session"].as_str().unwrap().to_string();
    let env = environ(conn.agent_pid(&sid));
    assert!(env["HOME"] == home.to_str().unwrap() && env["CLAUDE_CONFIG_DIR"] == home.join(".claude").to_str().unwrap(), "{env:?}");
    assert!(!env.values().any(|value| managed.iter().any(|who| value.contains(who.as_str()))), "{env:?}");
    let entry = conn.session(&sid);
    assert!(entry["native"] == "Native (~/.claude)" && entry["account"].is_null(), "{entry}");

    let in_codex = conn.ok(create("codex", &work, Some("native-codex"), true));
    assert_eq!(in_codex["resumed_chat"]["provider_session"], conversation());
    wait_until(|| calls(&folder, "codex", "thread/resume").iter().any(|asked| asked["threadId"] == conversation()));
    let other = in_codex["session"].as_str().unwrap();
    let env = environ(conn.agent_pid(other));
    assert!(env["HOME"] == home.to_str().unwrap() && env["CODEX_HOME"] == home.join(".codex").to_str().unwrap(), "{env:?}");
    assert_eq!(conn.session(other)["native"], "Native (~/.codex)");

    let again = conn.ok(create("claude", &work, Some("native-claude"), true));
    assert!(again["already_open"] == true && again["session"] == sid.as_str(), "it is open in a tab, which is shown again: {again}");
    set(&mut conn, "native_claude", "off");
    assert_eq!(conn.session(&sid)["native"], "Native (~/.claude)", "a session keeps the home it was started in");
    assert_eq!(conn.refused(create("claude", &work, Some("native-claude"), false)), "native_off");
}

#[test]
fn a_new_session_runs_there_while_there_is_no_account_and_an_account_does_not_close_it() {
    let folder = Folder::new();
    let host = native_host(&folder, &folder.join("home/.codex"));
    let mut conn = host.conn();
    let work = before_lico(&folder);
    let claude = natives(&mut conn).remove("claude").unwrap();
    assert!(claude["state"] == "on" && claude["chosen"].is_null(), "{claude}");
    let listed = chats(&mut conn, &work, None);
    assert_eq!(numbers(&listed), [conversation(), own("cl-nat-new"), own("cl-nat-old")]);
    assert_eq!(listed.iter().map(|item| item["account"].as_str().unwrap()).collect::<Vec<_>>(), ["native-codex", "native-claude", "native-claude"]);
    let made = conn.ok(create("claude", &work, None, false));
    assert_eq!(conn.session(made["session"].as_str().unwrap())["native"], "Native (~/.claude)");
    account(&mut conn, "claude", "ClaudeWork");
    assert_eq!(natives(&mut conn)["claude"]["state"], "on");
    let after = chats(&mut conn, &work, None);
    let of = |provider: &str| after.iter().filter(|item| item["provider"] == provider && item["open_session"].is_null()).cloned().collect::<Vec<_>>();
    assert_eq!(numbers(&of("claude")), [own("cl-nat-new"), own("cl-nat-old")]);
    assert_eq!(numbers(&of("codex")), [conversation()]);
}

#[test]
fn the_command_sets_the_choice_and_the_login_file_of_the_person_is_never_needed() {
    let folder = Folder::new();
    let host = native_host(&folder, &folder.join("home/.codex"));
    let mut conn = host.conn();
    account(&mut conn, "claude", "ClaudeWork");
    let work = before_lico(&folder);
    let login = folder.join("home/.claude/.credentials.json");
    std::fs::write(&login, "{\"canary\": \"never-read\"}\n").unwrap();
    std::fs::set_permissions(&login, std::fs::Permissions::from_mode(0)).unwrap(); // whoever opens it is refused
    let said = |word: &str| serde_json::from_slice::<Value>(&host.cli(&["settings", "--native-claude", word]).stdout).unwrap();
    let on = said("on");
    assert!(on["ok"] == 1 && on["settings"]["native_claude"] == "on", "{on}");
    assert!(said("ask")["settings"].get("native_claude").is_none());
    assert_eq!(natives(&mut conn)["claude"]["chats"], 2, "counted from the conversations");
    set(&mut conn, "native_claude", "on");
    assert_eq!(chats(&mut conn, &work, Some("native-claude")).len(), 2);
}

/// The tool `create` of a session, which the person has to allow: the number of the question and its card.
fn wants(conn: &mut Conn, folder: &Folder, (caller, _): &(String, i64), arguments: Value) -> (Value, String) {
    let said = ToolDoor::of(folder.path(), caller).tool("create", arguments);
    let reply: Value = serde_json::from_str(said["content"][0]["text"].as_str().unwrap()).unwrap_or_else(|_| panic!("{said}"));
    let names: Vec<&String> = reply.as_object().unwrap().keys().collect();
    assert!(said["isError"] == false && reply["status"] == "pending" && names.len() == 3 && !reply["message"].is_null(), "{said}");
    let card = conn.session(caller)["approvals"][0]["prompt"].as_str().unwrap().to_string();
    (reply["approval_id"].clone(), card)
}

fn answer(conn: &mut Conn, (caller, generation): &(String, i64), number: &Value, word: &str) -> Value {
    conn.ok(json!({"op": "approval.answer", "session": caller, "generation": generation, "approval_id": number, "answer": word}))
}

#[test]
fn a_session_an_agent_makes_stays_native_when_its_maker_is_and_another_may_ask_for_native_while_it_is_on() {
    let folder = Folder::new();
    let home = folder.join("home");
    let host = host(&folder, Start::default().args(claude_args(&folder)).env("CLAUDE_CONFIG_DIR", home.join(".claude")));
    let mut conn = host.conn();
    conn.ok(json!({"op": "settings.set", "agent_talk": false})); // the question is what this is about
    let managed = account(&mut conn, "claude", "ClaudeWork");
    set(&mut conn, "native_claude", "on");
    let work = folder.folder("work");
    let native = new_session(&mut conn, "claude", json!({"account": "native-claude", "cwd": work, "name": "Nat"}));
    let bound = new_session(&mut conn, "claude", json!({"account": managed, "cwd": work, "name": "Man"}));
    let mut known = vec![native.0.clone(), bound.0.clone()];
    let mut new = |conn: &mut Conn| {
        let all = conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().clone();
        let new: Vec<Value> = all.into_iter().filter(|s| !known.iter().any(|id| s["session"] == id.as_str())).collect();
        known.extend(new.iter().map(|s| s["session"].as_str().unwrap().to_string()));
        new
    };
    let (number, _) = wants(&mut conn, &folder, &native, json!({}));
    assert_eq!(answer(&mut conn, &native, &number, "allow")["outcome"], "done");
    let made = new(&mut conn);
    assert!(made.len() == 1 && made[0]["account"].is_null() && made[0]["native"] == "Native (~/.claude)", "not moved to the default account: {made:?}");

    let (number, card) = wants(&mut conn, &folder, &bound, json!({"account": "native"}));
    assert!(card.contains("account: Native (~/.claude)"), "{card}");
    assert_eq!(answer(&mut conn, &bound, &number, "allow")["outcome"], "done");
    let made = new(&mut conn);
    assert!(made.len() == 1 && made[0]["account"].is_null() && made[0]["native"] == "Native (~/.claude)", "{made:?}");

    let (number, card) = wants(&mut conn, &folder, &bound, json!({"account": managed}));
    assert!(!card.contains("account:"), "an agent names no account of the person: {card}");
    answer(&mut conn, &bound, &number, "deny");
    set(&mut conn, "native_claude", "off");
    let refused = ToolDoor::of(folder.path(), &bound.0).tool("create", json!({"account": "native"}));
    assert!(refused["isError"] == true && refused["content"][0]["text"].as_str().unwrap().contains("native_off"), "{refused}");
    assert!(accounts(&mut conn).contains_key(&managed) && new(&mut conn).is_empty(), "nothing was made");
}

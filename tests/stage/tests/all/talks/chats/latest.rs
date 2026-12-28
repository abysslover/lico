//! The latest chat of a folder and an account: the list, `lico chat latest` and a new session with `resume_latest` all mean the same one, and a chat that is open is not opened twice.

use lico_stage::accounts::account;
use lico_stage::http::ToolDoor;
use lico_stage::{argv, calls, claude_args, host, lines, new_session, seeds, wait_for, wait_until, Computers, Conn, Folder, Host, Start};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

use crate::talks::common::{after, card, chats, chats_host, home_of, ids, listed, own, own_number, path, place, printed, text, valid};

const OLD: &str = "019a1111-2222-7000-8000-0000000000a1";
const AT: u64 = 1_760_000_000;

/// The request for a session on the latest chat.
fn latest(kind: &str, account: &str, cwd: &Path) -> Value {
    json!({"op": "session.create", "kind": kind, "account": account, "cwd": cwd, "mode": "auto", "resume_latest": true})
}

/// How often the program of Claude was started on a conversation, or on none.
fn started_on(folder: &Folder) -> Vec<Option<String>> {
    argv(folder, "claude").iter().map(|args| after(args, "--resume").map(str::to_string)).collect()
}

#[test]
fn a_card_counts_what_the_person_and_the_program_said_and_not_the_tools_and_a_record_too_long_to_count_says_nothing() {
    let folder = Folder::new();
    let project = place(&folder, "proj");
    let run = chats_host(&folder, vec![]);
    let mut conn = run.conn();
    let (claude, codex) = (account(&mut conn, "claude", "C"), account(&mut conn, "codex", "X"));
    let (home, cwd) = (home_of(&folder, &claude, "claude"), path(&project));
    let of = |role: &str, content: Value| json!({"type": role, "cwd": cwd, "message": {"role": role, "content": content}});
    let three = [
        seeds::claude_said(cwd, "user", "first question"),
        seeds::claude_said(cwd, "assistant", "first answer"),
        of("assistant", json!([{"type": "tool_use", "id": "t1", "name": "Bash", "input": {}}])),
        of("user", json!([{"type": "tool_result", "tool_use_id": "t1", "content": "ok"}])),
        seeds::claude_said(cwd, "assistant", "second answer"),
    ];
    seeds::record(&seeds::claude_place(&home, "p", "cl-three"), &three, AT + 300);
    seeds::claude(&home, "p", "cl-huge", cwd, "huge chat", &"x".repeat(9 << 20), AT + 200);
    seeds::codex(&home_of(&folder, &codex, "codex"), OLD, cwd, "codex question", "codex answer", AT + 100);
    let of_claude = chats(&mut conn, json!({"cwd": cwd, "account": claude}));
    let of_codex = chats(&mut conn, json!({"cwd": cwd, "account": codex}));
    let turns = [&card(&of_claude, "cl-three")["turns"], &card(&of_claude, "cl-huge")["turns"], &card(&of_codex, OLD)["turns"]];
    assert_eq!(json!(turns), json!([3, null, 2]));
}

#[test]
fn the_list_the_command_and_a_new_session_mean_the_same_latest_chat_and_a_folder_without_one_gets_a_new_one() {
    let folder = Folder::new();
    let [project, other, empty] = ["proj", "other", "empty"].map(|name| place(&folder, name));
    let run = chats_host(&folder, vec![]);
    let mut conn = run.conn();
    let (claude, codex) = (account(&mut conn, "claude", "C"), account(&mut conn, "codex", "X"));
    let (home, codex_home) = (home_of(&folder, &claude, "claude"), home_of(&folder, &codex, "codex"));
    let (cwd, newest, newest_codex) = (path(&project), &own("cl-new")[..], &own_number("019a1111-2222-7000-8000")[..]);
    seeds::claude(&home, "p", "cl-old", cwd, "old task", "old answer", AT + 100);
    seeds::claude(&home, "p", newest, cwd, "new task", "new answer", AT + 500);
    seeds::claude(&home, "o", "cl-other", path(&other), "other dir task", "other answer", AT + 900);
    seeds::codex(&codex_home, OLD, cwd, "codex old", "codex old answer", AT + 150);
    seeds::codex(&codex_home, newest_codex, cwd, "codex new", "codex new answer", AT + 600);

    // a tab in which nothing was said is in the list, and is never the latest chat
    let (blank, _) = new_session(&mut conn, "claude", json!({"account": claude, "cwd": cwd, "mode": "auto"}));
    assert_eq!(chats(&mut conn, json!({"cwd": cwd, "account": claude, "limit": 1}))["items"][0]["open_session"], blank);
    for (account, wanted) in [(&claude, newest), (&codex, newest_codex)] {
        let list = chats(&mut conn, json!({"cwd": cwd, "account": account, "limit": 1, "recorded": true}));
        assert_eq!((ids(&list), &list["limit"]), (vec![wanted], &json!(1)));
        assert_eq!(printed(&run, &["chat", "latest", "--cwd", cwd, "--account", account]), list);
    }

    let made = valid(&mut conn, latest("claude", &claude, &project));
    let chat = &made["resumed_chat"];
    assert_eq!(json!([made["resumed"], chat["provider_session"], chat["turns"]]), json!([true, newest, 2]));
    assert_ne!(made["already_open"], true);
    wait_until(|| started_on(&folder).contains(&Some(newest.into())));
    assert!(lines(&run.log, text(&made["session"])).iter().any(|line| line.contains(">> new task")));
    let made = valid(&mut conn, latest("codex", &codex, &project));
    assert_eq!(json!([made["resumed"], made["resumed_chat"]["provider_session"]]), json!([true, newest_codex]));
    wait_until(|| calls(&folder, "codex", "thread/resume").iter().any(|params| params["threadId"] == newest_codex));

    let before = started_on(&folder).len();
    let fresh = valid(&mut conn, latest("claude", &claude, &empty));
    assert!(fresh["resumed"] == false && text(&fresh["note"]).contains("no earlier chat") && fresh.get("resumed_chat").is_none(), "{fresh}");
    wait_until(|| started_on(&folder).len() == before + 1);
    assert_eq!(started_on(&folder)[before], None);
}

#[test]
fn a_chat_that_is_open_is_shown_and_not_started_twice_and_one_whose_tab_is_closed_goes_on_in_that_tab() {
    let folder = Folder::new();
    let project = place(&folder, "proj");
    let run = chats_host(&folder, vec![]);
    let mut conn = run.conn();
    let claude = account(&mut conn, "claude", "C");
    seeds::claude(&home_of(&folder, &claude, "claude"), "p", &own("cl-only"), path(&project), "only task", "only answer", AT + 500);
    let ask = latest("claude", &claude, &project);
    let first = valid(&mut conn, ask.clone());
    assert!(first["resumed"] == true && first["already_open"] != true, "{first}");
    wait_until(|| started_on(&folder).len() == 1);
    let again = valid(&mut conn, ask.clone());
    assert_eq!(json!([again["resumed"], again["already_open"], again["session"]]), json!([true, true, first["session"]]));
    assert_eq!(started_on(&folder).len(), 1, "no second program");
    valid(&mut conn, json!({"op": "session.close", "session": first["session"], "generation": first["generation"]}));
    wait_until(|| conn.session(text(&first["session"]))["state"] == "disconnected");
    let back = valid(&mut conn, ask);
    assert_eq!(json!([back["resumed"], back["session"]]), json!([true, first["session"]]));
    assert!(back["generation"].as_i64() > first["generation"].as_i64(), "{back}");
    wait_until(|| started_on(&folder).len() == 2);
}

#[test]
fn the_latest_chat_is_refused_with_a_chat_that_is_named_a_new_branch_no_folder_no_program_and_no_yes_or_no() {
    let folder = Folder::new();
    let project = place(&folder, "proj");
    let run = chats_host(&folder, vec![]);
    let mut conn = run.conn();
    let claude = account(&mut conn, "claude", "C");
    let mut refused = |key: &str, value: Value| {
        let mut request = latest("claude", &claude, &project);
        request[key] = value;
        conn.refused(request)
    };
    assert_eq!(refused("resume_id", json!("cl-x")), "bad_request");
    assert!(["option_unavailable", "bad_request"].contains(&refused("worktree_branch", json!("feature-x")).as_str()));
    assert_eq!(refused("resume_latest", json!("yes")), "bad_request");
    assert_eq!(conn.refused(json!({"op": "session.create", "kind": "claude", "account": claude, "mode": "auto", "resume_latest": true})), "bad_request", "the latest chat is of a folder");
    assert_eq!(conn.refused(json!({"op": "session.create", "kind": "synthetic", "resume_latest": true})), "option_unavailable");
}

/// A computer `gpu-box` with the programs, and the arguments of a host that reaches it.
pub fn gpu_box(folder: &Folder) -> (Computers, Vec<std::ffi::OsString>) {
    let computers = Computers::new(folder, &["gpu-box"], &["gpu-box"]);
    ["claude", "codex"].iter().for_each(|kind| computers.install("gpu-box", kind));
    let args = vec!["--ssh".into(), computers.ssh.clone().into(), "--ssh-config".into(), computers.config.clone().into()];
    (computers, args)
}

/// The home of an account of the person on that computer.
#[track_caller]
pub fn far_account(conn: &mut Conn, computers: &Computers, kind: &str, label: &str) -> (String, PathBuf) {
    let made = valid(conn, json!({"op": "account.create", "provider": kind, "label": label, "ssh_host": "gpu-box"}));
    let account = text(&made["account"]).to_string();
    let home = computers.home("gpu-box").join(".local/state/lico/accounts").join(&account).join(kind);
    (account, home)
}

#[test]
fn the_latest_chat_of_an_account_on_another_computer_is_the_one_of_that_computer() {
    let folder = Folder::new();
    let (computers, args) = gpu_box(&folder);
    let project = computers.home("gpu-box").join("projects/experiment");
    std::fs::create_dir_all(&project).unwrap();
    let project = project.canonicalize().unwrap();
    let run = chats_host(&folder, args);
    let mut conn = run.conn();
    let (far, home) = far_account(&mut conn, &computers, "claude", "RemoteClaude");
    seeds::claude(&home, "exp", &own("cl-ssh-1-older"), path(&project), "older remote", "older answer", AT + 100);
    let newest = &own("cl-ssh-2-newer")[..];
    seeds::claude(&home, "exp", newest, path(&project), "newer remote", "newer answer", AT + 300);
    let list = chats(&mut conn, json!({"ssh_host": "gpu-box", "cwd": project, "account": far, "limit": 1}));
    assert_eq!((ids(&list), &list["items"][0]["turns"]), (vec![newest], &Value::Null));
    let made = valid(&mut conn, latest("claude", &far, &project));
    assert_eq!(json!([made["resumed"], made["resumed_chat"]["provider_session"]]), json!([true, newest]));
}

/// An agent asks for a session on the latest chat of its folder: the question the person sees. The answer is yes, and the notice of what was done comes back.
#[track_caller]
fn asks_and_is_allowed(conn: &mut Conn, run: &Host, folder: &Folder, (caller, generation): &(String, i64), done: &str) -> (Value, String) {
    let said = ToolDoor::of(folder.path(), caller).tool("create", json!({"resume": true}));
    let answer: Value = serde_json::from_str(text(&said["content"][0]["text"])).unwrap();
    assert_eq!((&said["isError"], &answer["status"]), (&json!(false), &json!("pending")), "{said}");
    let question = conn.session(caller)["approvals"][0].take();
    let decided = valid(conn, json!({"op": "approval.answer", "session": caller, "generation": generation, "approval_id": answer["approval_id"], "answer": "allow"}));
    assert_eq!(decided["outcome"], "done");
    let start = format!(">> approved and done: {done}");
    (question, wait_for(|| lines(&run.log, caller).into_iter().find(|line| line.starts_with(&start))))
}

#[test]
fn an_agent_that_makes_a_session_can_ask_for_the_latest_chat_of_its_folder_and_is_told_which_it_got() {
    let folder = Folder::new();
    let (work, empty) = (place(&folder, "work"), place(&folder, "empty"));
    let run = host(&folder, Start::default().args(claude_args(&folder)));
    let mut conn = run.conn();
    valid(&mut conn, json!({"op": "settings.set", "agent_talk": false})); // the question is what this test looks at
    let main = account(&mut conn, "claude", "Claude-Main");
    let home = folder.join("accounts").join(&main).join("claude"); // (this host keeps its state beside its socket)
    let latest = &own("cl-mcp-latest")[..];
    seeds::claude(&home, "w", latest, path(&work), "mcp old task", "mcp old answer", AT + 500);
    let caller = new_session(&mut conn, "claude", json!({"account": main, "name": "Claude-L", "cwd": work}));
    let lonely = new_session(&mut conn, "claude", json!({"account": main, "name": "Claude-E", "cwd": empty}));
    assert_eq!(ToolDoor::of(folder.path(), &caller.0).tool("create", json!({"resume": "maybe"}))["isError"], true);

    let before = listed(&mut conn);
    let (question, told) = asks_and_is_allowed(&mut conn, &run, &folder, &caller, "created");
    assert!(question["tool"] == "create" && text(&question["prompt"]).contains("continues the latest chat here if one exists"), "{question}");
    assert!(told.contains("it continues the latest chat there ('mcp old task', 2 turns)"), "{told}");
    let new: Vec<String> = listed(&mut conn).into_iter().filter(|session| !before.contains(session)).collect();
    let [new] = &new[..] else { panic!("one session: {new:?}") };
    let tools = path(&folder.join("tools").join(format!("{new}.mcp.json"))).to_string();
    let args = wait_for(|| argv(&folder, "claude").into_iter().find(|args| args.contains(&tools)));
    assert_eq!(after(&args, "--resume"), Some(latest));

    // that chat is open now: no second session
    let (_, told) = asks_and_is_allowed(&mut conn, &run, &folder, &caller, "no new session");
    assert!(told.contains(new.as_str()) && told.contains("was already open"), "{told}");
    assert_eq!(listed(&mut conn).len(), before.len() + 1);
    let (_, told) = asks_and_is_allowed(&mut conn, &run, &folder, &lonely, "created");
    assert!(told.contains("there was no earlier chat there, so it is a new one"), "{told}");
}

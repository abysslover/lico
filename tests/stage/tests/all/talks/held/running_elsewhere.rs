//! A chat that another program is writing right now is listed as `running_elsewhere` and cannot be resumed from Lico (`SES-07`), while `New` stays allowed;
//! external Claude homes are found via `CLAUDE_CONFIG_DIR` without leaking secrets; resuming without an account uses the home that holds the chat and its last model;
//! an empty resume counts chats under other accounts and homes without leaking titles.

use lico_stage::agy::own;
use lico_stage::{accounts, argv, claude_args, host, protocol, seeds, wait_for, wait_until, Conn, Folder, Host, Start};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::talks::another_program::{fake_claude, fake_claude_with};
use crate::talks::common::{path, place};

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

fn here_domain() -> String {
    let mid = std::fs::read_to_string("/etc/machine-id").unwrap().trim().to_string();
    let ns = std::fs::read_link("/proc/self/ns/pid").unwrap().to_string_lossy().into_owned();
    format!("linux:{mid}:{ns}")
}

fn start_of(pid: u32) -> String {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    stat.rsplit_once(')').unwrap().1.split_whitespace().nth(19).unwrap().to_string()
}

fn write_record(home: &Path, pid: u32, session: &str, start: &str, domain: &str) {
    let sessions = home.join("sessions");
    seeds::private_folder(&sessions);
    let body = json!({"pid": pid, "sessionId": session, "procStart": start, "pidDomain": domain, "kind": "interactive", "status": "idle"});
    std::fs::write(sessions.join(format!("{pid}.json")), body.to_string()).unwrap();
}

fn held_host(folder: &Folder, extra_env: &[(&str, &str)]) -> (Host, PathBuf) {
    let home = folder.join("synthetic-home");
    seeds::private_folder(&home);
    let mut start = Start::default()
        .arg("--text")
        .arg("--state-dir")
        .arg(folder.join("state"))
        .args(claude_args(folder))
        .env("HOME", &home)
        .env("CLAUDE_CONFIG_DIR", home.join(".claude"))
        .env("CODEX_HOME", home.join(".codex"));
    for (k, v) in extra_env {
        start = start.env(k, v);
    }
    (host(folder, start), home)
}

fn seed_chat(folder: &Folder, acc: &str, sid: &str, proj: &Path, at: u64, title: &str) -> PathBuf {
    let home = folder.join("state/accounts").join(acc).join("claude");
    seeds::claude(&home, "p", sid, path(proj), &format!("{title} {sid}"), "answer", at)
}

fn items(conn: &mut Conn, proj: &Path, acc: &str, extra: Value) -> HashMap<String, Value> {
    let mut req = json!({"op": "session.chats", "cwd": proj, "account": acc, "limit": 100});
    req.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    let reply = conn.ok(req);
    assert_eq!(protocol::reply("session.chats", &reply), [""; 0], "{reply}");
    reply["items"].as_array().unwrap().iter().map(|i| (i["provider_session"].as_str().unwrap().to_string(), i.clone())).collect()
}

fn environ_of(conn: &mut Conn, sid: &str) -> HashMap<String, String> {
    let pid = conn.ok(json!({"op": "resources"}))["agents"].as_array().unwrap().iter().find(|a| a["session"] == sid).unwrap()["pid"].as_u64().unwrap();
    let raw = std::fs::read(format!("/proc/{pid}/environ")).unwrap();
    raw.split(|b| *b == 0)
        .filter_map(|item| {
            let s = std::str::from_utf8(item).ok()?;
            let (k, v) = s.split_once('=')?;
            Some((k.to_string(), v.to_string()))
        })
        .collect()
}

fn append_models(record_path: &Path, at: u64, models: &[&str]) {
    {
        let mut f = std::fs::OpenOptions::new().append(true).open(record_path).unwrap();
        for model in models {
            let line = json!({"type": "assistant", "message": {"role": "assistant", "model": model, "content": [{"type": "text", "text": "ok"}]}});
            writeln!(f, "{line}").unwrap();
        }
    }
    seeds::changed_at(record_path, at);
}

#[test]
fn a_chat_written_a_moment_ago_is_free_once_its_writer_has_ended_and_refused_while_a_writer_cannot_be_ruled_out() {
    let folder = Folder::new();
    let proj = place(&folder, "proj");
    let (run, _home) = held_host(&folder, &[]);
    let mut conn = run.conn();
    let acc = accounts::account(&mut conn, "claude", "ClaudeWork");
    let claude_home = folder.join("state/accounts").join(&acc).join("claude");
    let now = now_secs();
    for sid in [own("cl-fresh"), own("cl-far"), own("cl-left")] {
        seed_chat(&folder, &acc, sid, &proj, now - 5, "task");
    }
    seed_chat(&folder, &acc, own("cl-old"), &proj, now - 3_600, "task");
    write_record(&claude_home, 4242, own("cl-far"), "777", "linux:another-machine:pid:[4026531836]");
    let mut ended = Command::new("true").spawn().unwrap();
    let ended_pid = ended.id();
    assert!(ended.wait().unwrap().success());
    write_record(&claude_home, ended_pid, own("cl-left"), "1", &here_domain());

    let map = items(&mut conn, &proj, &acc, json!({}));
    assert!(map[own("cl-fresh")]["running_elsewhere"] == false && map[own("cl-fresh")]["live_reason"].is_null(), "writer ended: {}", map[own("cl-fresh")]);
    assert!(map[own("cl-far")]["running_elsewhere"] == true && map[own("cl-far")]["live_reason"] == "recent_write", "{}", map[own("cl-far")]);
    assert!(map[own("cl-left")]["running_elsewhere"] == false && map[own("cl-left")]["live_reason"].is_null(), "dead record: {}", map[own("cl-left")]);
    assert!(map[own("cl-old")]["running_elsewhere"] == false && map[own("cl-old")]["live_reason"].is_null(), "{}", map[own("cl-old")]);

    // a tab of ours that holds the old chat is Lico's own: a fresh write to its transcript is not "elsewhere"
    let made = conn.ok(json!({"op": "session.create", "kind": "claude", "account": acc, "cwd": proj, "mode": "auto", "resume_id": own("cl-old")}));
    wait_until(|| argv(&folder, "claude").iter().any(|av| av.iter().any(|s| s == own("cl-old"))));
    seeds::changed_at(&claude_home.join(format!("projects/p/{}.jsonl", own("cl-old"))), now_secs());
    let again = items(&mut conn, &proj, &acc, json!({}))[own("cl-old")].clone();
    assert!(again["open_session"] == made["session"] && again["running_elsewhere"] == false, "{again}");
}

#[test]
fn a_provider_process_marks_the_chats_it_can_be_writing_by_id_or_by_folder_and_start_time() {
    let folder = Folder::new();
    let proj = place(&folder, "proj");
    let other = place(&folder, "other");
    let (run, _home) = held_host(&folder, &[("LICO_LIVE_WRITE_SECS", "0")]);
    let mut conn = run.conn();
    let acc = accounts::account(&mut conn, "claude", "ClaudeWork");
    let base = now_secs();
    seed_chat(&folder, &acc, own("cl-before"), &proj, base - 3_600, "task");
    seed_chat(&folder, &acc, own("cl-named"), &proj, base - 3_600, "task");
    let initial = items(&mut conn, &proj, &acc, json!({}));
    assert!(!initial.is_empty() && initial.values().all(|i| i["running_elsewhere"] == false), "no process yet: {initial:?}");

    let mut in_folder = fake_claude(&folder, &proj, &[]);
    let mut named = fake_claude(&folder, &other, &["--resume", own("cl-named")]);
    let written = now_secs();
    seed_chat(&folder, &acc, own("cl-after"), &proj, written, "task");
    wait_until(|| now_secs() > written); // the write window is 0 and compares whole seconds
    let live = wait_for(|| {
        let m = items(&mut conn, &proj, &acc, json!({}));
        (m[own("cl-after")]["running_elsewhere"] == true && m[own("cl-named")]["running_elsewhere"] == true).then_some(m)
    });
    assert_eq!(live[own("cl-after")]["live_reason"], "process_in_folder", "{}", live[own("cl-after")]);
    assert_eq!(live[own("cl-named")]["live_reason"], "process_has_session", "{}", live[own("cl-named")]);
    assert!(live[own("cl-before")]["running_elsewhere"] == false && live[own("cl-before")]["live_reason"].is_null(), "{}", live[own("cl-before")]);

    // the program's own record names cl-before: now cl-before is held and cl-after is free
    let pid0 = in_folder.pid();
    write_record(&folder.join("state/accounts").join(&acc).join("claude"), pid0, own("cl-before"), &start_of(pid0), &here_domain());
    let told = items(&mut conn, &proj, &acc, json!({}));
    assert!(told[own("cl-before")]["running_elsewhere"] == true && told[own("cl-before")]["live_reason"] == "process_has_session", "{}", told[own("cl-before")]);
    assert!(told[own("cl-after")]["running_elsewhere"] == false && told[own("cl-after")]["live_reason"].is_null(), "{}", told[own("cl-after")]);
    assert_eq!(told[own("cl-named")]["live_reason"], "process_has_session", "{}", told[own("cl-named")]);

    in_folder.kill();
    named.kill();
    wait_until(|| {
        let m = items(&mut conn, &proj, &acc, json!({}));
        !m.is_empty() && m.values().all(|i| i["running_elsewhere"] == false)
    });
}

#[test]
fn a_live_chat_cannot_be_resumed_by_id_or_as_the_latest_and_it_resumes_at_once_when_its_writer_has_ended() {
    let folder = Folder::new();
    let proj = place(&folder, "proj");
    let (run, _home) = held_host(&folder, &[]);
    let mut conn = run.conn();
    let acc = accounts::account(&mut conn, "claude", "ClaudeWork");
    let written = now_secs() - 2;
    seed_chat(&folder, &acc, own("cl-live"), &proj, written, "task");
    seed_chat(&folder, &acc, own("cl-closed"), &proj, written - 3_600, "task");
    let mut terminal = fake_claude(&folder, &proj, &["-c"]);

    let by_id = wait_for(|| {
        let r = conn.call(json!({"op": "session.create", "kind": "claude", "account": acc, "cwd": proj, "mode": "auto", "resume_id": own("cl-live")}));
        (r["ok"] == 0).then_some(r)
    });
    assert_eq!(by_id["error"], "chat_running_elsewhere", "{by_id}");
    assert_eq!(
        conn.refused(json!({"op": "session.create", "kind": "claude", "account": acc, "cwd": proj, "mode": "auto", "resume_latest": true})),
        "chat_running_elsewhere"
    );
    assert_eq!(argv(&folder, "claude").len(), 0, "nothing was started by the refusals");

    let fresh = conn.ok(json!({"op": "session.create", "kind": "claude", "account": acc, "cwd": proj, "mode": "auto"}));
    assert_eq!(fresh["ok"], 1);
    let cli_out = run.cli(&["chat", "latest", "--cwd", path(&proj), "--account", &acc]);
    assert!(cli_out.status.success(), "{cli_out:?}");
    let got: Value = serde_json::from_slice(&cli_out.stdout).unwrap();
    let first = &got["items"][0];
    assert!(first["provider_session"] == own("cl-live") && first["running_elsewhere"] == true && first["live_reason"] == "process_in_folder", "{got}");

    let closed = conn.ok(json!({"op": "session.create", "kind": "claude", "account": acc, "cwd": proj, "mode": "auto", "resume_id": own("cl-closed")}));
    wait_until(|| argv(&folder, "claude").iter().any(|av| av.iter().any(|s| s == own("cl-closed"))));

    terminal.kill();
    let resumed = wait_for(|| {
        let r = conn.call(json!({"op": "session.create", "kind": "claude", "account": acc, "cwd": proj, "mode": "auto", "resume_id": own("cl-live")}));
        (r["ok"] == 1).then_some(r)
    });
    assert!(now_secs() - written < 60, "opened while write was seconds old: nothing waited 180 s");
    wait_until(|| argv(&folder, "claude").iter().any(|av| av.iter().any(|s| s == own("cl-live"))));
    assert_ne!(resumed["session"], closed["session"]);
}

#[test]
fn a_claude_process_that_keeps_its_records_in_another_home_is_told_by_the_home_its_environment_names() {
    let folder = Folder::new();
    let proj = place(&folder, "proj");
    let profile = folder.join("profile-home");
    let (run, _home) = held_host(&folder, &[]);
    let mut conn = run.conn();
    let acc = accounts::account(&mut conn, "claude", "ClaudeWork");
    let now = now_secs();
    seed_chat(&folder, &acc, own("cl-held"), &proj, now - 5, "task");
    seed_chat(&folder, &acc, own("cl-ended"), &proj, now - 4, "task");
    seed_chat(&folder, &acc, own("cl-resumed"), &proj, now - 3_600, "task");

    let canary = "a-value-of-another-name-that-is-read-by-nobody";
    let holder = fake_claude_with(&folder, &proj, &[], |command| {
        command.env_clear().env("PATH", "/usr/bin:/bin").env("HOME", folder.join("no-home")).env("CLAUDE_CONFIG_DIR", &profile).env("A_KEY_OF_THE_PROGRAM", canary);
    });

    let by_folder = wait_for(|| {
        let m = items(&mut conn, &proj, &acc, json!({}));
        (m[own("cl-ended")]["running_elsewhere"] == true).then_some(m)
    });
    assert!(by_folder[own("cl-held")]["live_reason"] == "process_in_folder" && by_folder[own("cl-ended")]["live_reason"] == "process_in_folder", "{by_folder:?}");
    assert_eq!(by_folder[own("cl-resumed")]["running_elsewhere"], false, "{}", by_folder[own("cl-resumed")]);

    let hpid = holder.pid();
    let hstart = start_of(hpid);
    let domain = here_domain();
    write_record(&profile, hpid, own("cl-held"), &hstart, &domain);
    let told = items(&mut conn, &proj, &acc, json!({}));
    assert!(told[own("cl-held")]["running_elsewhere"] == true && told[own("cl-held")]["live_reason"] == "process_has_session", "{}", told[own("cl-held")]);
    assert!(told[own("cl-ended")]["running_elsewhere"] == false && told[own("cl-ended")]["live_reason"].is_null(), "{}", told[own("cl-ended")]);
    conn.ok(json!({"op": "session.create", "kind": "claude", "account": acc, "cwd": proj, "mode": "auto", "resume_id": own("cl-ended")}));
    assert_eq!(
        conn.refused(json!({"op": "session.create", "kind": "claude", "account": acc, "cwd": proj, "mode": "auto", "resume_id": own("cl-held")})),
        "chat_running_elsewhere"
    );

    // the program took up the old conversation
    write_record(&profile, hpid, own("cl-resumed"), &hstart, &domain);
    let moved = items(&mut conn, &proj, &acc, json!({}));
    assert!(moved[own("cl-resumed")]["running_elsewhere"] == true && moved[own("cl-resumed")]["live_reason"] == "process_has_session", "{}", moved[own("cl-resumed")]);
    assert_eq!(moved[own("cl-held")]["running_elsewhere"], false, "{}", moved[own("cl-held")]);

    // another process's record says nothing of this one; removing its own falls back to folder
    write_record(&profile, hpid + 1, own("cl-held"), &hstart, &domain);
    std::fs::remove_file(profile.join(format!("sessions/{hpid}.json"))).unwrap();
    assert_eq!(items(&mut conn, &proj, &acc, json!({}))[own("cl-held")]["live_reason"], "process_in_folder");

    // nothing of that environment is written by the host
    let state_dir = folder.join("state");
    let kept = accounts::files_under(&state_dir);
    let mut all_files = kept;
    all_files.extend(accounts::files_under(&run.log));
    assert!(!all_files.is_empty());
    for word in [canary, "profile-home", "no-home"] {
        assert!(accounts::that_hold(word, &[&state_dir, &run.log]).is_empty(), "leaked {word}");
    }
}

#[test]
fn a_conversation_named_with_no_account_is_continued_in_the_home_that_keeps_it() {
    let folder = Folder::new();
    let proj = place(&folder, "proj");
    let (run, home) = held_host(&folder, &[]);
    let mut conn = run.conn();
    let acc = accounts::account(&mut conn, "claude", "ClaudeWork");
    let before = now_secs() - 3_600;
    seed_chat(&folder, &acc, own("cl-of-the-account"), &proj, before, "task");
    seeds::claude(&home.join(".claude"), "p", own("cl-of-the-own-home"), path(&proj), "work from before Lico", "answer", before);

    let in_own = conn.ok(json!({"op": "session.create", "kind": "claude", "cwd": proj, "mode": "auto", "resume_id": own("cl-of-the-own-home")}));
    wait_until(|| argv(&folder, "claude").iter().any(|av| av.iter().any(|s| s == own("cl-of-the-own-home"))));
    let env = environ_of(&mut conn, in_own["session"].as_str().unwrap());
    assert_eq!(env.get("HOME").map(String::as_str), Some(path(&home)));
    assert_eq!(env.get("CLAUDE_CONFIG_DIR").map(String::as_str), Some(path(&home.join(".claude"))));
    assert!(!env.is_empty() && !env.values().any(|v| v.contains(&acc)), "nothing of the default account: {env:?}");

    for sid in [own("cl-of-the-account"), own("cl-of-no-home")] {
        let made = conn.ok(json!({"op": "session.create", "kind": "claude", "cwd": proj, "mode": "auto", "resume_id": sid}));
        wait_until(|| argv(&folder, "claude").iter().any(|av| av.iter().any(|s| s == sid)));
        let env = environ_of(&mut conn, made["session"].as_str().unwrap());
        assert!(env["CLAUDE_CONFIG_DIR"].contains(&acc), "{sid}: {env:?}");
    }
}

#[test]
fn a_conversation_that_is_taken_over_goes_on_with_the_model_it_last_ran_on_unless_one_is_chosen() {
    let folder = Folder::new();
    let proj = place(&folder, "proj");
    let (run, home) = held_host(&folder, &[]);
    let mut conn = run.conn();
    let acc = accounts::account(&mut conn, "claude", "ClaudeWork");
    let before = now_secs() - 3_600;
    let of_account = folder.join("state/accounts").join(&acc).join("claude");

    let p1 = seeds::claude(&of_account, "p", own("cl-switched"), path(&proj), "began on one model", "answer", before);
    append_models(&p1, before, &["claude-first-1", "claude-second-2", "<synthetic>"]);
    let p2 = seeds::claude(&of_account, "p", own("cl-chosen"), path(&proj), "the person chooses", "answer", before);
    append_models(&p2, before, &["claude-second-2"]);
    seeds::claude(&of_account, "p", own("cl-names-none"), path(&proj), "a record that names no model", "answer", before);
    let p4 = seeds::claude(&home.join(".claude"), "p", own("cl-of-the-own-home"), path(&proj), "work from before Lico", "answer", before);
    append_models(&p4, before, &["claude-third-3"]);

    let mut shown: HashMap<&str, String> = HashMap::new();
    let mut started = |conn: &mut Conn, sid: &'static str, extra: Value| -> Vec<String> {
        let mut req = json!({"op": "session.create", "kind": "claude", "cwd": proj, "mode": "auto", "resume_id": sid});
        req.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        let made = conn.ok(req);
        let choice = conn.ok(json!({"op": "session.choices", "session": made["session"]}))["model"].as_str().unwrap().to_string();
        shown.insert(sid, choice);
        wait_for(|| argv(&folder, "claude").into_iter().find(|av| av.iter().any(|s| s == sid)))
    };
    let model_arg = |av: &[String]| -> Option<String> { av.iter().position(|a| a == "--model").map(|i| av[i + 1].clone()) };

    let av1 = started(&mut conn, own("cl-switched"), json!({"account": acc}));
    assert_eq!(model_arg(&av1).as_deref(), Some("claude-second-2"), "{av1:?}");
    assert!(conn.ok(json!({"op": "session.options"}))["last"].get("model").is_none());

    let av2 = started(&mut conn, own("cl-chosen"), json!({"account": acc, "model": "opus"}));
    assert_eq!(model_arg(&av2).as_deref(), Some("opus"), "{av2:?}");
    assert_eq!(conn.ok(json!({"op": "session.options"}))["last"]["model"], "opus");

    let av3 = started(&mut conn, own("cl-names-none"), json!({"account": acc}));
    assert!(model_arg(&av3).is_none(), "{av3:?}");

    let av4 = started(&mut conn, own("cl-of-the-own-home"), json!({}));
    assert_eq!(model_arg(&av4).as_deref(), Some("claude-third-3"), "{av4:?}");

    let expected = HashMap::from([
        (own("cl-switched"), "default".to_string()),
        (own("cl-chosen"), "opus".to_string()),
        (own("cl-names-none"), "default".to_string()),
        (own("cl-of-the-own-home"), "default".to_string()),
    ]);
    assert_eq!(shown, expected);
}

#[test]
fn an_empty_resume_says_how_many_chats_of_the_folder_are_under_other_accounts_and_homes_and_names_no_title() {
    let folder = Folder::new();
    let proj = place(&folder, "proj");
    let (run, home) = held_host(&folder, &[]);
    let mut conn = run.conn();
    let empty = accounts::account(&mut conn, "claude", "Empty");
    let busy = accounts::account(&mut conn, "claude", "Busy");
    let now = now_secs();
    seed_chat(&folder, &busy, own("cl-b1"), &proj, now - 4_000, "busy one");
    seed_chat(&folder, &busy, own("cl-b2"), &proj, now - 5_000, "busy two");
    seeds::claude(&home.join(".claude"), "p", own("cl-nat-1"), path(&proj), "native secret title", "answer", now - 6_000);

    let reply = conn.ok(json!({"op": "session.chats", "cwd": proj, "account": empty, "others": true}));
    assert_eq!(protocol::reply("session.chats", &reply), [""; 0], "{reply}");
    assert!(reply["items"] == json!([]) && reply["others"]["total"] == 3, "{reply}");
    let by_acc: Vec<(&str, u64)> = reply["others"]["by_account"].as_array().unwrap().iter().map(|o| (o["label"].as_str().unwrap(), o["chats"].as_u64().unwrap())).collect();
    assert_eq!(by_acc, [("Busy", 2), ("Native (~/.claude)", 1)], "{reply}");
    assert!(!reply["others"].to_string().contains("title") && !reply.to_string().contains("secret"), "counts only: {reply}");

    assert!(conn.ok(json!({"op": "session.chats", "cwd": proj, "account": busy, "others": true})).get("others").is_none());
    assert!(conn.ok(json!({"op": "session.chats", "cwd": proj, "account": empty})).get("others").is_none());

    let made = conn.ok(json!({"op": "session.create", "kind": "claude", "account": empty, "cwd": proj, "mode": "auto", "resume_latest": true}));
    assert!(made["resumed"] == false && made["others"]["total"] == 3, "{made}");
    let note = made["note"].as_str().unwrap();
    assert!(note.contains("3 chats of this folder") && note.contains("other accounts"), "{note}");
    assert_eq!(protocol::reply("session.create", &made), [""; 0], "{made}");
}

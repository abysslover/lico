//! Shared helpers for the `talks/bots/` integration tests (`M25-P28`, `M25-P37`, `M27-P04`).

use lico_stage::http::ToolDoor;
use lico_stage::{flows, host, lines, new_session, proc, protocol, received, wait_for, wait_upto, Conn, Folder, Host, Start, Window};
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

static REQ_SEQ: AtomicU64 = AtomicU64::new(1);

pub const IN_ID: &str = "7c1d2e3f-0000-4000-8000-0000000000a1";
pub const DEEP_ID: &str = "7c1d2e3f-0000-4000-8000-0000000000a2";
pub const OUT_ID: &str = "7c1d2e3f-0000-4000-8000-0000000000b1";
pub const SECRET_ID: &str = "7c1d2e3f-0000-4000-8000-0000000000c1";
pub const PRIVATE_NOTE: &str = "hunter2-is-not-for-a-reader";

pub fn next_id(prefix: &str) -> String {
    format!("{prefix}-{}", REQ_SEQ.fetch_add(1, Ordering::Relaxed))
}

pub fn valid_address(addr: &str) -> bool {
    addr.strip_prefix("lico://bot/").is_some_and(|id| id.len() == 12 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

pub fn canonical(path: &Path) -> String {
    path.canonicalize().unwrap().to_string_lossy().into_owned()
}

pub fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap_or_else(|e| panic!("{}: {e}", path.display())).permissions().mode() & 0o777
}

pub fn folders(folder: &Folder, names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(|n| folder.folder(n)).collect()
}

pub fn new_of(conn: &mut Conn, kind: &str, more: Value) -> String {
    new_session(conn, kind, more).0
}

fn call_checked(conn: &mut Conn, op: &str, mut request: Value, more: Value) -> Value {
    for (k, v) in more.as_object().into_iter().flatten() {
        request[k] = v.clone();
    }
    assert_eq!(protocol::request(&request), [""; 0], "{request}");
    let reply = conn.call(request);
    if reply["ok"] == 1 {
        assert_eq!(protocol::reply(op, &reply), [""; 0], "{reply}");
    }
    reply
}

#[track_caller]
pub fn pin(conn: &mut Conn, dir: &Path, kind: &str, more: Value) -> Value {
    let reply = call_checked(conn, "bot.pin", json!({"op": "bot.pin", "dir": dir.to_str().unwrap(), "kind": kind}), more);
    if reply["ok"] == 1 {
        let addr = reply["address"].as_str().unwrap_or("");
        let bot = reply["bot"].as_str().unwrap_or("");
        assert!(valid_address(addr) && addr.ends_with(bot), "{reply}");
    }
    reply
}

#[track_caller]
pub fn pin_session(conn: &mut Conn, sid: &str, more: Value) -> Value {
    call_checked(conn, "bot.pin", json!({"op": "bot.pin", "session": sid}), more)
}

#[track_caller]
pub fn unpin(conn: &mut Conn, address: &str) -> Value {
    let reply = conn.call(json!({"op": "bot.unpin", "bot": address}));
    if reply["ok"] == 1 {
        assert_eq!(protocol::reply("bot.unpin", &reply), [""; 0], "{reply}");
    }
    reply
}

#[track_caller]
pub fn move_bot(conn: &mut Conn, bot: &str, dir: &Path, more: Value) -> Value {
    call_checked(conn, "bot.move", json!({"op": "bot.move", "bot": bot, "dir": dir.to_str().unwrap()}), more)
}

#[track_caller]
pub fn find(conn: &mut Conn, bot: &str, query: &str, more: Value) -> Value {
    call_checked(conn, "bot.find", json!({"op": "bot.find", "bot": bot, "query": query}), more)
}

#[track_caller]
pub fn bot_session(conn: &mut Conn, bot: &str, chat: &str, more: Value) -> Value {
    call_checked(conn, "bot.session", json!({"op": "bot.session", "bot": bot, "chat": chat}), more)
}

#[track_caller]
pub fn bot_memory(conn: &mut Conn, bot: &str, more: Value) -> Value {
    call_checked(conn, "bot.memory", json!({"op": "bot.memory", "bot": bot}), more)
}

#[track_caller]
pub fn bot_refresh(conn: &mut Conn, bot: &str) -> Value {
    call_checked(conn, "bot.refresh", json!({"op": "bot.refresh", "bot": bot}), json!({}))
}

#[track_caller]
pub fn bot_list(conn: &mut Conn) -> Value {
    let reply = conn.ok(json!({"op": "bot.list"}));
    assert_eq!(protocol::reply("bot.list", &reply), [""; 0], "{reply}");
    reply
}

#[track_caller]
pub fn say(conn: &mut Conn, log: &Path, sid: &str, text: &str) {
    let generation = conn.session(sid)["generation"].as_i64().unwrap();
    conn.ok(json!({"op": "input", "session": sid, "generation": generation, "request_id": next_id("say"), "text": text}));
    let needle = format!("echo: {text}");
    wait_upto(Duration::from_secs(20), || lines(log, sid).iter().any(|l| l.contains(&needle)).then_some(()));
}

#[track_caller]
pub fn lose_program(conn: &mut Conn, sid: &str) {
    proc::signal(conn.agent_pid(sid), libc::SIGKILL);
}

#[track_caller]
pub fn bot_host(folder: &Folder, retry_ms: u64) -> Host {
    host(
        folder,
        Start::default()
            .args(flows::three_programs(folder, "yes"))
            .env("LICO_BOT_SCAN_MS", "1000")
            .env("LICO_BOT_RETRY_MS", retry_ms.to_string()),
    )
}

/// Calls the tool `bot`: whether its result is an error, and its text. A tool that is there says `isError` in its result; an error of the protocol is no such answer.
#[track_caller]
pub fn call_bot_tool(door: &ToolDoor, arguments: Value) -> (bool, String) {
    let answer = door.tool("bot", arguments);
    let (failed, text) = (&answer["isError"], &answer["content"][0]["text"]);
    (failed.as_bool().unwrap_or_else(|| panic!("no `isError` in {answer}")), text.as_str().unwrap_or_else(|| panic!("no text in {answer}")).to_string())
}

/// The program is not offered the tool `bot`: a call is an error of the protocol.
#[track_caller]
pub fn bot_tool_is_unknown(door: &ToolDoor, arguments: Value) {
    let (status, answer) = door.rpc("tools/call", Some(json!({"name": "bot", "arguments": arguments})), Some(1), &[]);
    assert!(status == 200 && answer["error"]["message"] == "unknown tool" && answer.get("result").is_none(), "{status} {answer}");
}

#[derive(Clone, Debug)]
pub struct ClaudeStart {
    pub argv: Vec<String>,
    pub conversation: String,
    pub cwd: Option<String>,
}

pub fn starts(folder: &Folder) -> Vec<ClaudeStart> {
    let path = received(folder, "claude");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let mut out: Vec<ClaudeStart> = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("ARGV ") {
            if let Ok(argv) = serde_json::from_str::<Vec<String>>(rest) {
                out.push(ClaudeStart { argv, conversation: String::new(), cwd: None });
            }
        } else if let Some(rest) = line.strip_prefix("SESSION ") {
            if let Some(last) = out.last_mut() {
                last.conversation = rest.to_string();
            }
        } else if let Some(rest) = line.strip_prefix("CWD ") {
            if let Some(last) = out.last_mut() {
                last.cwd = Some(rest.to_string());
            }
        }
    }
    out
}

#[track_caller]
pub fn settled(folder: &Folder) -> usize {
    wait_for(|| {
        let before = starts(folder);
        std::thread::sleep(Duration::from_millis(500));
        let after = starts(folder);
        (!before.is_empty() && before.len() == after.len() && after.last().is_some_and(|s| s.cwd.is_some())).then_some(after.len())
    })
}

#[track_caller]
pub fn start_after(folder: &Folder, count: usize) -> ClaudeStart {
    wait_for(|| {
        let found = starts(folder);
        (found.len() > count && found.last().is_some_and(|s| s.cwd.is_some())).then(|| found.into_iter().last().unwrap())
    })
}

pub fn note_of(start: &ClaudeStart) -> String {
    start.argv.iter().position(|a| a == "--append-system-prompt").and_then(|i| start.argv.get(i + 1)).cloned().unwrap_or_default()
}

pub fn record(folder: &Folder, cwd: &Path, sid: &str, turns: &[(&str, &str)]) {
    let mut out = String::new();
    let dir = canonical(cwd);
    for (n, (role, text)) in turns.iter().enumerate() {
        let content = if *role == "user" { json!(text) } else { json!([{"type": "text", "text": text}]) };
        let mut doc = json!({
            "type": role,
            "version": "2.1.330",
            "timestamp": format!("2026-11-01T10:{:02}:{:02}Z", n / 12, (n % 12) * 5),
            "message": {"role": role, "content": content},
        });
        if n == 0 {
            doc["cwd"] = json!(dir);
            doc["sessionId"] = json!(sid);
        }
        out.push_str(&doc.to_string());
        out.push('\n');
    }
    let path = folder.path().join("home/.claude/projects/-work-alpha").join(format!("{sid}.jsonl"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, out).unwrap();
}

pub fn git(folder: &Path, args: &[&str]) -> String {
    let mut cmd = Command::new("git");
    for (k, _) in std::env::vars() {
        if k.starts_with("GIT_") {
            cmd.env_remove(k);
        }
    }
    let out = cmd
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .arg("-C")
        .arg(folder)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("git");
    assert_eq!(out.status.code(), Some(0), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

pub fn librarian_world(folder: &Folder) -> (PathBuf, PathBuf) {
    let root = folder.path();
    let mut fs = folders(folder, &["alpha", "alphabet"]);
    let (a, other) = (fs.remove(0), fs.remove(0));
    std::fs::create_dir_all(a.join("notes")).unwrap();
    std::fs::write(a.join("notes/plan.txt"), "The ferry timetable is in the blue binder.\nNothing else here.\n").unwrap();
    std::fs::write(a.join("secrets.txt"), "ferry in a file with a secret's name\n").unwrap();
    std::fs::create_dir_all(a.join(".cache")).unwrap();
    std::fs::write(a.join(".cache/hidden.txt"), "ferry in a hidden folder\n").unwrap();
    std::fs::write(a.join("settings.txt"), format!("password: {PRIVATE_NOTE} ferry\n")).unwrap();
    std::fs::write(root.join("outside.txt"), "ferry outside the folder\n").unwrap();
    std::os::unix::fs::symlink(root.join("outside.txt"), a.join("link.txt")).unwrap();
    std::fs::write(other.join("elsewhere.txt"), "ferry in the next folder\n").unwrap();
    git(&a, &["init", "-q"]);
    git(&a, &["add", "notes/plan.txt"]);
    git(&a, &["commit", "-q", "-m", "add the ferry timetable"]);
    record(folder, &a, IN_ID, &[("user", "where is the ferry timetable kept"), ("assistant", "In the blue binder, as the plan says."), ("user", "thanks")]);
    record(folder, &a.join("notes"), DEEP_ID, &[("user", "which page of the binder holds the harbour map"), ("assistant", "Page three.")]);
    record(folder, &other, OUT_ID, &[("user", "what does the ferry cost"), ("assistant", "Nine coins.")]);
    record(folder, &a, SECRET_ID, &[("user", &format!("my password: {PRIVATE_NOTE} and the ferry")), ("assistant", "I will not repeat it.")]);
    let long_turns: Vec<(&str, String)> = (0..60)
        .map(|n| (if n % 2 == 0 { "user" } else { "assistant" }, format!("saying number {n:02} about the lighthouse {}", "x".repeat(600))))
        .collect();
    let long_refs: Vec<(&str, &str)> = long_turns.iter().map(|(r, t)| (*r, t.as_str())).collect();
    record(folder, &a, "7c1d2e3f-0000-4000-8000-0000000000d1", &long_refs);
    (a, other)
}

pub fn shot_m25(w: &Window, name: &str) {
    if let Some(dir) = std::env::var_os("LICO_M25_SCREENS").filter(|v| !v.is_empty()).map(PathBuf::from) {
        std::fs::create_dir_all(&dir).unwrap();
        std::thread::sleep(Duration::from_millis(600));
        w.shot().png(&dir.join(name));
    }
}

pub fn wait_idle_with_seq(conn: &mut Conn, sid: &str, timeout: Duration) {
    wait_upto(timeout, || {
        let e = conn.session(sid);
        (e["activity"] == "idle" && !e["finished_seq"].is_null()).then_some(())
    });
}

pub fn wait_working(conn: &mut Conn, sid: &str, timeout: Duration) {
    wait_upto(timeout, || (conn.session(sid)["activity"] == "working").then_some(()));
}

pub fn wait_line(log: &Path, sid: &str, needle: &str, timeout: Duration) {
    wait_upto(timeout, || lines(log, sid).iter().any(|l| l.contains(needle)).then_some(()));
}

/// The command ended with `code`, and all it printed is one JSON value.
#[track_caller]
pub fn assert_cli_json(done: &std::process::Output, code: i32) -> Value {
    let (out, err) = (String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr));
    assert_eq!(done.status.code(), Some(code), "stdout={out} stderr={err}");
    serde_json::from_str(&out).unwrap_or_else(|cause| panic!("no JSON ({cause}): {out:?}"))
}

#[track_caller]
pub fn index_host(folder: &Folder) -> Host {
    host(
        folder,
        Start::default()
            .args(flows::three_programs(folder, "yes"))
            .env("LICO_BOT_INDEX_YOUNG_MS", "0")
            .env("LICO_BOT_INDEX_SPACING_MS", "0")
            .env("LICO_BOT_INDEX_MIN_NEW", "1")
            .env("LICO_BOT_INDEX_AGE_SECS", "0"),
    )
}

pub fn files_world(folder: &Folder) -> PathBuf {
    let a = folders(folder, &["alpha"]).remove(0);
    for n in 0..60 {
        let sub = a.join(format!("d{}", n % 4));
        std::fs::create_dir_all(&sub).unwrap();
        let line2 = if n % 20 == 0 { "The ferry timetable is in the blue binder.\n" } else { "nothing to see here\n" };
        std::fs::write(sub.join(format!("f{n:02}.txt")), format!("line one of file {n}\n{line2}")).unwrap();
    }
    let begin = format!("{}BEGIN RSA PRIVATE KEY{}", "-".repeat(5), "-".repeat(5));
    let end = format!("{}END RSA PRIVATE KEY{}", "-".repeat(5), "-".repeat(5));
    std::fs::write(a.join("ferry-notes.md"), "only the path says it\n").unwrap();
    std::fs::write(a.join("settings.txt"), format!("password: {PRIVATE_NOTE} ferry\n")).unwrap();
    std::fs::write(a.join("blob.bin"), b"ferry\x00\x01\x02").unwrap();
    std::fs::write(a.join("key.txt"), format!("ferry\n{begin}\nMIIEowIBAAKCAQEA0123\n{end}\n")).unwrap();
    std::fs::write(a.join("secrets.txt"), "ferry in a file with a secret's name\n").unwrap();
    a
}

pub fn file_hits(reply: &Value) -> Vec<String> {
    reply["text"].as_str().unwrap_or("").lines().filter(|l| l.starts_with("  ") && l.contains(':')).map(str::to_string).collect()
}

pub fn file_paths(reply: &Value) -> Vec<String> {
    let mut set = std::collections::BTreeSet::new();
    for line in file_hits(reply) {
        if let Some((p, _)) = line.split_once(':') {
            set.insert(p.trim().to_string());
        }
    }
    for line in reply["text"].as_str().unwrap_or("").lines() {
        if let Some(p) = line.strip_suffix(" (in the path)") {
            set.insert(p.trim().to_string());
        }
    }
    set.into_iter().collect()
}

#[track_caller]
pub fn fresh_files(conn: &mut Conn, address: &str, query: &str) -> Value {
    let end = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        let reply = find(conn, address, query, json!({"kind": "files"}));
        assert_eq!(reply["ok"], 1, "{reply}");
        if reply["index"]["state"] == "fresh" {
            return reply;
        }
        assert!(std::time::Instant::now() < end, "the index did not become fresh: {}", reply["index"]);
        std::thread::sleep(Duration::from_millis(200));
    }
}

pub fn chat_handles(reply: &Value) -> Vec<String> {
    let mut out: Vec<String> = reply["text"]
        .as_str()
        .unwrap_or("")
        .lines()
        .filter(|l| l.starts_with("  claude:"))
        .filter_map(|l| l.split_whitespace().next().map(str::to_string))
        .collect();
    out.sort();
    out
}

//! A host with the stand-in of agy, what the stand-in was given, and the conversations it knows from an earlier run.

use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use crate::agy_store::{Step, Store};
use crate::{host, received, sent, wait_until, Conn, Folder, Host, Programs, Start};

/// The number of a conversation of agy that this test alone has. The host starts no program for a conversation that another program on this computer holds open, and the host of
/// another test that reads the store of the same number is such a program.
pub fn conversation() -> &'static str {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    thread_local!(static OWN: &'static str = format!("3f2a9c1e-7b4d-4e55-{:04x}-{:012x}", 0x9000 + NEXT.fetch_add(1, Relaxed) % 0x1000, std::process::id()).leak());
    OWN.with(|own| *own)
}

/// The number `name` of a conversation of Claude, with an end that this test alone has, for the reason above: the same `name` is the same number in the whole test.
pub fn own(name: &str) -> &'static str {
    format!("{name}-{}", &conversation()[19..]).leak()
}
/// The address of the note in which the host tells the program where it is.
pub const NOTE_URI: &str = "lico://note/place";

#[track_caller]
pub fn agy_host(folder: &Folder) -> Host {
    agy_host_with(folder, &[], Start::default())
}

/// `more` are further words for the stand-in.
#[track_caller]
pub fn agy_host_with(folder: &Folder, more: &[&str], start: Start) -> Host {
    host(folder, start.args(Programs::new().with(folder, "agy", more).args(folder)))
}

/// The file `<received>.NAME`, by which the stand-in is told things and keeps its own.
pub fn beside(folder: &Folder, name: &str) -> PathBuf {
    let mut path = received(folder, "agy").into_os_string();
    path.push(format!(".{name}"));
    path.into()
}

#[track_caller]
pub fn touch(folder: &Folder, name: &str) {
    std::fs::write(beside(folder, name), "").unwrap();
}

/// The program knows these conversations from an earlier run: one question and its answer in each.
#[track_caller]
pub fn knows(folder: &Folder, conversations: &[&str]) {
    let earlier = json!([{"role": "user", "text": "earlier question"}, {"role": "agent", "text": "earlier answer"}]);
    let all: serde_json::Map<String, Value> = conversations.iter().map(|id| (id.to_string(), earlier.clone())).collect();
    std::fs::write(beside(folder, "sessions"), Value::Object(all).to_string()).unwrap();
}

/// How every process of the program was started: `argv`, `cwd` and the names in `env`.
pub fn starts(folder: &Folder) -> Vec<Value> {
    sent(folder, "agy").into_iter().filter(|m| m.get("argv").is_some()).collect()
}

/// The methods the host called, in their order.
pub fn methods(folder: &Folder) -> Vec<String> {
    sent(folder, "agy").iter().filter_map(|m| m["method"].as_str().map(str::to_string)).collect()
}

/// What the host asked for to open conversations: the method, and the conversation when it named one.
pub fn opened(folder: &Folder) -> Vec<(String, Option<String>)> {
    let opens = |m: &Value| matches!(m["method"].as_str(), Some("session/new" | "session/resume" | "session/load"));
    let of = |m: &Value| (m["method"].as_str().unwrap().to_string(), m["params"]["sessionId"].as_str().map(str::to_string));
    sent(folder, "agy").iter().filter(|m| opens(m)).map(of).collect()
}

/// The words of every prompt, without the note of the host before them.
pub fn prompts(folder: &Folder) -> Vec<String> {
    let last = |m: &Value| m["params"]["prompt"].as_array().unwrap().last().unwrap()["text"].as_str().unwrap().to_string();
    sent(folder, "agy").iter().filter(|m| m["method"] == "session/prompt").map(last).collect()
}

/// What the host answered to requests of the program.
pub fn answers(folder: &Folder) -> Vec<Value> {
    sent(folder, "agy").into_iter().filter(|m| m.get("method").is_none() && m.get("argv").is_none()).collect()
}

/// An input that is taken; the reply.
#[track_caller]
pub fn say(conn: &mut Conn, session: &str, generation: i64, request: &str, text: &str) -> Value {
    conn.ok(json!({"op": "input", "session": session, "generation": generation, "request_id": request, "text": text}))
}

/// Waits until the program runs and works at nothing; what the host says of the session then.
#[track_caller]
pub fn idle(conn: &mut Conn, session: &str) -> Value {
    crate::wait_for(|| Some(conn.session(session)).filter(|s| s["state"] == "running" && s["activity"] == "idle"))
}

#[track_caller]
pub fn disconnected(conn: &mut Conn, session: &str) {
    wait_until(|| conn.session(session)["state"] == "disconnected");
}

/// The number of a conversation that no other test uses: the host looks at every process of this machine for the one that holds a conversation, so a test in which another process does needs its own.
pub fn a_conversation() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    format!("{:08x}-7b4d-4e55-9a60-{:012x}", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
}

/// Where agy keeps a conversation in the home of the host.
pub fn store_path(folder: &Folder, conversation: &str) -> PathBuf {
    folder.join("home/.gemini/antigravity-cli/conversations").join(format!("{conversation}.db"))
}

/// Writes the store of a conversation, for the owner alone as the program does.
#[track_caller]
pub fn put_store(folder: &Folder, conversation: &str, steps: &[Step]) -> PathBuf {
    let path = store_path(folder, conversation);
    Store::default().make(&path, steps);
    std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
    path
}

/// What `ask` tells a session, with the generation it is in and a request id of its own.
#[track_caller]
pub fn ask(conn: &mut Conn, session: &str, text: &str) {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let generation = conn.session(session)["generation"].as_i64().unwrap();
    say(conn, session, generation, &format!("ask-{}", NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)), text);
}

/// The person says `text` and the program says it back.
#[track_caller]
pub fn talk(conn: &mut Conn, host: &Host, session: &str, text: &str) {
    ask(conn, session, text);
    wait_until(|| crate::lines(&host.log, session).iter().any(|line| line.contains(&format!("echo: {text}"))));
}

/// The messages of every start of the program, in the order of the starts.
pub fn by_start(folder: &Folder) -> Vec<Vec<Value>> {
    let mut all: Vec<Vec<Value>> = Vec::new();
    for message in sent(folder, "agy") {
        if message.get("argv").is_some() {
            all.push(Vec::new());
        } else if let Some(now) = all.last_mut() {
            now.push(message);
        }
    }
    all
}

/// The blocks of every prompt of the start number `start`.
pub fn blocks(folder: &Folder, start: usize) -> Vec<Vec<Value>> {
    let prompts = by_start(folder)[start].iter().filter(|m| m["method"] == "session/prompt").map(|m| m["params"]["prompt"].as_array().unwrap().clone()).collect();
    prompts
}

/// The tool servers the host gave the start number `start` when it opened the conversation.
#[track_caller]
pub fn servers(folder: &Folder, start: usize) -> Vec<Value> {
    crate::wait_for(|| {
        let all = by_start(folder);
        let opens = |m: &&Value| matches!(m["method"].as_str(), Some("session/new" | "session/resume" | "session/load"));
        all.get(start)?.iter().find(opens).map(|m| m["params"]["mcpServers"].as_array().unwrap().clone())
    })
}

/// A line of the file in which agy lists what the person asked: `at` is in milliseconds.
pub fn asked_line(text: &str, at: u64, folder: &std::path::Path, conversation: &str) -> Value {
    json!({"display": text, "timestamp": at, "workspace": folder, "conversationId": conversation})
}

/// Writes that file into the home of the host.
#[track_caller]
pub fn put_history(folder: &Folder, lines: &[Value]) {
    crate::seeds::record(&folder.join("home/.gemini/antigravity-cli/history.jsonl"), lines, 1_760_000_000);
}

/// The stand-in as a command of its own, with the same files as the one of the host.
pub fn program(folder: &Folder) -> std::process::Command {
    let mut command = std::process::Command::new(crate::programs::stand_in());
    command.arg("agy").arg("--received").arg(received(folder, "agy")).args(["acp", "--disable-telemetry"]);
    command
}

/// Puts a file named `agy` into `folder`: the window looks for one on the `PATH` before it lets the picture of agy be chosen. The host is given its program apart from this.
#[track_caller]
pub fn put_program(folder: &std::path::Path, text: &str, mode: u32) {
    std::fs::create_dir_all(folder).unwrap();
    lico_testkit::stand_in(&folder.join("agy"), text);
    std::fs::set_permissions(folder.join("agy"), std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
}

/// A program that does nothing, first on the `PATH` of a desk.
#[track_caller]
pub fn on_the_path(desk: &crate::Desk) {
    put_program(&desk.folder.join("bin"), "#!/bin/sh\nsleep 60\n", 0o755);
    desk.path_first(&desk.folder.join("bin"));
}

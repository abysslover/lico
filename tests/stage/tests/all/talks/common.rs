//! What the tests of conversations share.

use lico_stage::{flows, host, http, lines, protocol, records, registered, wait_until, Conn, Folder, Host, Programs, Start};
use serde_json::{json, Value};
use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// The reply to a request that must be taken; the request and the reply keep to the protocol.
#[track_caller]
pub fn valid(conn: &mut Conn, request: Value) -> Value {
    assert_eq!(protocol::request(&request), [""; 0], "{request}");
    let op = request["op"].as_str().unwrap().to_string();
    let reply = conn.ok(request);
    assert_eq!(protocol::reply(&op, &reply), [""; 0], "{reply}");
    reply
}

#[track_caller]
pub fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_else(|| panic!("no text: {value}"))
}

pub fn path(at: &Path) -> &str {
    at.to_str().unwrap()
}

/// The permissions of a file.
#[track_caller]
pub fn mode(at: &Path) -> u32 {
    std::fs::metadata(at).unwrap_or_else(|cause| panic!("{}: {cause}", at.display())).permissions().mode() & 0o7777
}

/// The number the program gave the conversation of a session, once the host has written it down.
pub fn conversation_of(folder: &Folder, session: &str) -> Option<String> {
    registered(folder, session)?["provider_session"].as_str().map(str::to_string)
}

#[track_caller]
pub fn known(folder: &Folder, session: &str) -> String {
    lico_stage::wait_for(|| conversation_of(folder, session))
}

/// Waits until a line of the record holds `part`, and returns the record.
#[track_caller]
pub fn until_said(log: &Path, session: &str, part: &str) -> Vec<String> {
    wait_until(|| lines(log, session).iter().any(|line| line.contains(part)));
    lines(log, session)
}

/// The record holds every line under the number after the one before it, from zero.
#[track_caller]
pub fn unbroken(log: &Path, session: &str) {
    let numbers: Vec<u64> = records(log, session).iter().map(|(seq, _)| *seq).collect();
    assert_eq!(numbers, (0..numbers.len() as u64).collect::<Vec<_>>());
}

/// The sessions the host lists, in its order.
pub fn listed(conn: &mut Conn) -> Vec<String> {
    conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().iter().map(|s| text(&s["session"]).to_string()).collect()
}

/// A host of chats: the stand-ins of Claude and Codex, its state in `<folder>/state`, and `more` arguments.
#[track_caller]
pub fn chats_host(folder: &Folder, more: Vec<OsString>) -> Host {
    let programs = Programs::new().with(folder, "claude", &[]).with(folder, "codex", &[]).args(folder);
    host(folder, Start::default().arg("--text").arg("--state-dir").arg(folder.join("state")).args(programs).args(more))
}

/// The home an account of such a host has for its program.
pub fn home_of(folder: &Folder, account: &str, kind: &str) -> PathBuf {
    folder.join("state/accounts").join(account).join(kind)
}

/// A page of Chats; `more` holds the scope and what narrows it.
#[track_caller]
pub fn chats(conn: &mut Conn, more: Value) -> Value {
    let mut request = json!({"op": "session.chats"});
    request.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    valid(conn, request)
}

/// The conversations of a page, in its order.
pub fn ids(page: &Value) -> Vec<&str> {
    page["items"].as_array().unwrap().iter().map(|item| item["provider_session"].as_str().unwrap_or_default()).collect()
}

/// The card of a conversation.
#[track_caller]
pub fn card<'a>(page: &'a Value, id: &str) -> &'a Value {
    page["items"].as_array().unwrap().iter().find(|item| item["provider_session"] == id).unwrap_or_else(|| panic!("no card of {id} in {page}"))
}

/// A folder of the person, by its real path.
#[track_caller]
pub fn place(folder: &Folder, name: &str) -> PathBuf {
    folder.folder(name).canonicalize().unwrap()
}

/// A program of the command line against the host: what it printed, as JSON.
#[track_caller]
pub fn printed(run: &Host, args: &[&str]) -> Value {
    let done = run.cli(args);
    assert!(done.status.success(), "{args:?}: {done:?}");
    serde_json::from_slice(&done.stdout).unwrap_or_else(|cause| panic!("{args:?}: {cause}: {} {}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr)))
}

/// A host whose one program is the stand-in of `kind`.
#[track_caller]
pub fn host_of(folder: &Folder, kind: &str) -> Host {
    host(folder, Start::default().args(Programs::new().with(folder, kind, &[]).args(folder)))
}

/// Waits until a session has no turn.
#[track_caller]
pub fn until_idle(conn: &mut Conn, session: &str) {
    wait_until(|| conn.session(session)["activity"] == "idle");
}

pub fn input(session: &str, generation: i64, id: &str, text: &str) -> Value {
    json!({"op": "input", "session": session, "generation": generation, "request_id": id, "text": text})
}

/// The value after an option of a command line.
pub fn after<'a>(argv: &'a [String], option: &str) -> Option<&'a str> {
    argv.iter().position(|a| a == option).map(|at| argv[at + 1].as_str())
}

/// The person says `text` to a session as it stands now.
#[track_caller]
pub fn tells(conn: &mut Conn, session: &str, text: &str) {
    let generation = generation_of(conn, session);
    flows::says(conn, session, generation, text);
}

pub fn generation_of(conn: &mut Conn, session: &str) -> i64 {
    conn.session(session)["generation"].as_i64().unwrap()
}

/// The line that stands where a conversation goes on in an empty context.
pub fn begins_anew(line: &String) -> bool {
    line.starts_with("[new context]")
}

/// What the registry holds of a session: the conversation it holds now, and the ones it went on from, each with its program.
pub fn kept_of(folder: &Folder, session: &str) -> (Option<String>, Vec<(String, String)>) {
    let held = registered(folder, session).unwrap_or_default();
    let earlier = held["earlier"].as_array().into_iter().flatten().map(|e| (text(&e["provider"]).to_string(), text(&e["conversation"]).to_string())).collect();
    (held["provider_session"].as_str().map(str::to_string), earlier)
}

/// The three stand-ins in a host that also answers over HTTP, and the token of that door.
#[track_caller]
pub fn three_with_http(folder: &Folder) -> (Host, String) {
    let key = folder.join("http.token");
    let run = host(folder, Start::default().args(flows::three_programs(folder, "yes")).args(["--http-port", "auto", "--http-token-file"]).arg(&key));
    (run, std::fs::read_to_string(key).unwrap().trim().to_string())
}

/// A request is refused with one word over the socket and over HTTP.
#[track_caller]
pub fn refused_at_both_doors(conn: &mut Conn, run: &Host, token: &str, request: &Value, word: &str) {
    assert_eq!(conn.refused(request.clone()), word, "{request}");
    let (status, reply) = http::api(run.http_port.unwrap(), token, "POST", "/v1", Some(request.clone()));
    assert_eq!(reply["error"], word, "{request}: {status} {reply}");
}

/// The secret word in a file that a new session is told to read.
#[track_caller]
pub fn code_in(file: &str) -> String {
    let code = file.lines().find_map(|line| line.strip_prefix("code: ")).expect("the file holds a code").to_string();
    assert_eq!(code.len(), 8, "{code}");
    code
}

/// The new session was told in words that begin with the first of `told` and hold the others to read the file and not what is in it, read it, and the host says so.
#[track_caller]
pub fn read_the_file(log: &Path, session: &str, code: &str, told: &[&str]) {
    assert_eq!(flows::verdict(log, session), ["[continued yes]"], "{:?}", lines(log, session));
    let record = lines(log, session);
    assert!(record.iter().any(|line| line.starts_with(&format!(">> {}", told[0])) && told.iter().all(|part| line.contains(part))), "{record:?}");
    assert!(!record.iter().any(|line| line.starts_with(">>") && line.contains(code)), "the input names the file, not the code: {record:?}");
    assert!(record.iter().any(|line| line.starts_with(&format!("{code} read "))), "the first answer begins with the code that is in the file: {record:?}");
}

/// A host with the three stand-ins, whose Codex gives no two conversations the same number, also not in two processes.
#[track_caller]
pub fn host_that_goes_on(folder: &Folder) -> Host {
    host(folder, Start::default().args(flows::three_programs(folder, "yes")).args(["--codex-arg", "--own-numbers"]))
}

/// The same host with its API over HTTP, and the token of that door.
#[track_caller]
pub fn chats_with_http(folder: &Folder, more: Vec<OsString>) -> (Host, String) {
    let key = folder.join("http.token");
    let door = ["--http-port".into(), "auto".into(), "--http-token-file".into(), key.clone().into()];
    let run = chats_host(folder, more.into_iter().chain(door).collect());
    (run, std::fs::read_to_string(key).unwrap().trim().to_string())
}

/// The number of the test: each runs in a thread of its own, and several at once in one process.
fn of_the_test() -> u32 {
    let name = format!("{:?}", std::thread::current().id());
    name.trim_start_matches("ThreadId(").trim_end_matches(')').parse().unwrap()
}

/// A number of a Claude conversation that no other test on this computer has: the host starts no program for a conversation that another program's command line names.
pub fn own(name: &str) -> String {
    format!("{name}-{}-{}", std::process::id(), of_the_test())
}

/// A number like the ones of Codex and agy that no other test on this computer has: a process that keeps the record of such a conversation open holds it for every host of the person.
pub fn own_number(head: &str) -> String {
    format!("{head}-{:06x}{:06x}", std::process::id(), of_the_test())
}

/// Whether a line of the record holds `part`.
pub fn said(log: &Path, session: &str, part: &str) -> bool {
    lines(log, session).iter().any(|line| line.contains(part))
}

/// The moment as the clock of this computer shows it: `2026-09-01 19:00:00`.
pub fn on_the_clock(second: u64) -> String {
    let at = second as libc::time_t;
    // SAFETY: both point to values of this function.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        libc::localtime_r(&at, &mut t);
        t
    };
    format!("{}-{:02}-{:02} {:02}:{:02}:{:02}", t.tm_year + 1900, t.tm_mon + 1, t.tm_mday, t.tm_hour, t.tm_min, t.tm_sec)
}

/// Seconds since 1970.
pub fn seconds() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}

/// Waits for the next whole second and a twentieth more: the host stamps a line with the second it was written in, so one written after this has a second of its own.
pub fn next_second() {
    let into = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_millis();
    std::thread::sleep(std::time::Duration::from_millis(u64::from(1050 - into)));
}

/// What a session has waiting for the person.
pub fn waiting(conn: &mut Conn, session: &str) -> Vec<Value> {
    conn.session(session)["approvals"].as_array().cloned().unwrap_or_default()
}

/// The same, once there is something.
#[track_caller]
pub fn asked(conn: &mut Conn, session: &str) -> Vec<Value> {
    lico_stage::wait_for(|| Some(waiting(conn, session)).filter(|all| !all.is_empty()))
}

pub fn answer(session: &str, generation: i64, approval: &Value, word: &str) -> Value {
    json!({"op": "approval.answer", "session": session, "generation": generation, "approval_id": approval, "answer": word})
}

/// What became of an input.
#[track_caller]
pub fn became(conn: &mut Conn, session: &str, id: &str) -> String {
    text(&conn.ok(json!({"op": "input.status", "session": session, "request_id": id}))["state"]).to_string()
}

/// What the other session said in a call, one entry for each answer.
pub fn replies(conn: &mut Conn, call: &Value) -> Vec<Value> {
    let entries = conn.ok(json!({"op": "call.get", "call": call}))["call"]["entries"].take();
    entries.as_array().unwrap().iter().filter(|entry| entry["kind"] == "peer_reply").cloned().collect()
}

/// The lines of `record` in which the program says back `words`: where each stands.
pub fn echoed(record: &[String], words: &str) -> Vec<usize> {
    record.iter().enumerate().filter(|(_, line)| line.contains(words) && !line.starts_with(">> ")).map(|(at, _)| at).collect()
}

/// A session of Claude in the middle of a long turn, and all that Lico holds for it.
pub struct Laden {
    /// The one that waits for its answer, in `call`.
    pub asks: String,
    pub works: String,
    pub call: Value,
    /// Its own question to a third one, whose reply is there and is held back until the turn ends.
    pub asked: Value,
}

/// `works` answers `asks` when the person writes to it and another session replies: neither has reached the program.
#[track_caller]
pub fn laden(conn: &mut Conn, log: &Path, project: &Path) -> Laden {
    let [asks, works, helps] = ["asks", "works", "helps"].map(|name| flows::session_with_a_turn(conn, log, project, "claude", name).0);
    let call = conn.ok(json!({"op": "call.start", "from": asks, "to": works, "text": "slow:900"}))["call"]["call_id"].take();
    until_said(log, &works, "tick 0");
    let asked = conn.ok(json!({"op": "call.start", "from": works, "to": helps, "text": "slow:1"}))["call"]["call_id"].take();
    wait_until(|| !replies(conn, &asked).is_empty());
    for (id, words) in [("w1", "the first that waits"), ("w2", "/compact"), ("w3", "the second that waits")] {
        let generation = generation_of(conn, &works);
        conn.ok(input(&works, generation, id, words));
    }
    assert!(!said(log, &works, "[peer reply from 'helps'"), "it is held back while the turn runs");
    Laden { asks, works, call, asked }
}

/// All that `laden` left reached the conversation of `session` that goes on, once and in its order, and who waited for an answer has it.
#[track_caller]
pub fn nothing_of_it_is_lost(conn: &mut Conn, log: &Path, laden: &Laden, session: &str, begins: &str) {
    wait_until(|| said(log, session, "peer reply from 'helps'") && conn.session(session)["activity"] == "idle");
    wait_until(|| echoed(&lines(log, session), "peer reply from 'helps'").len() == 1);
    let record = lines(log, session);
    let new = &record[record.iter().rposition(begins_anew).expect("it went on")..];
    let at = [begins, "the first that waits", "the second that waits", "peer reply from 'helps'"].map(|words| {
        let at = echoed(new, words);
        // (the hand-over may hold the words too, as something that was said; the program answers them once, and says them back right behind the hand-over when that stood before them)
        *at.iter().find(|at| words == begins || new[**at] == words || new[**at].starts_with("echo: ")).unwrap_or_else(|| panic!("{words} in {new:?}"))
    });
    assert!(at.is_sorted(), "in the order it came: {at:?} {new:?}");
    for words in ["the first that waits", "the second that waits"] {
        assert_eq!(new.iter().filter(|line| line.strip_prefix("echo: ").unwrap_or(line) == words).count(), 1, "{new:?}");
    }
    assert!(!new.iter().any(|line| line.starts_with("[compacted]")) && record.iter().any(|line| line.starts_with("[not sent] /compact")), "an empty context is not made shorter, and the record says so: {record:?}");
    wait_until(|| !replies(conn, &laden.call).is_empty());
    let answers = replies(conn, &laden.call);
    assert!(answers.len() == 1 && answers[0].to_string().contains(begins), "one answer, of the turn that goes on: {answers:?}");
    until_said(log, &laden.asks, "from 'works'");
    for call in [&laden.call, &laden.asked] {
        wait_until(|| conn.ok(json!({"op": "call.get", "call": call}))["call"]["status"] == "idle");
    }
}

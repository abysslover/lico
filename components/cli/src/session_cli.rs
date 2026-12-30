//! `session create`, `session send` (with `--image` / `--wait`), and `history` CLI helpers for `lico-cli`.

use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use lico_host_guard::client::{call, connect, die, expect_ok, Conn};

pub const MAX_CLI_IMAGES: usize = 4;
pub const MAX_IMAGE_BYTES: usize = 3 * 1024 * 1024;
pub const DEFAULT_WAIT_TIMEOUT_S: u64 = 120;
pub const MAX_WAIT_TIMEOUT_S: u64 = 600;
const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

#[derive(Debug, PartialEq, Eq)]
pub enum HistoryBefore {
    Latest,
    Seq(i64),
}

#[derive(Debug, PartialEq, Eq)]
pub enum SendMode {
    Conversation { from: String, full: bool },
    PeerText { from: String, text: String },
    /// A session's text to another, and the answer of the turn it starts is waited for (`M31-P05`).
    PeerWait { from: String, text: String, timeout_s: u64 },
    Direct { text: String, request_id: Option<String>, images: Vec<String>, wait: bool, timeout_s: u64 },
}

/// Returns true when `--help` or `-h` appears before any `--` end-of-flags marker.
pub fn wants_help(args: &[String]) -> bool {
    for arg in args {
        if arg == "--" {
            break;
        }
        if arg == "--help" || arg == "-h" {
            return true;
        }
    }
    false
}

/// Parses `lico session create ...` flags strictly, returning `Err("usage")` on unknown flags or invalid values.
pub fn create_request(args: &[&str], cwd: &Path) -> Result<Value, &'static str> {
    let mut request = json!({"op": "session.create"});
    let mut kind = "synthetic".to_string();
    let mut explicit_pane_host = false;
    let mut implicit_local_pane = false;
    let mut vision: Option<bool> = None;
    let mut enable_thinking: Option<bool> = None;
    let mut idx = 0;

    while idx < args.len() {
        let opt = args[idx];
        match opt {
            "--kind" | "--provider" => {
                idx += 1;
                kind = args.get(idx).copied().ok_or("usage")?.to_string();
            }
            "--account" | "--mode" | "--name" | "--model" | "--effort" | "--worktree" | "--endpoint" | "--api" | "--ssh-host" | "--resume" => {
                idx += 1;
                let val = args.get(idx).copied().ok_or("usage")?;
                let key = match opt {
                    "--worktree" => "worktree_branch",
                    "--ssh-host" => "ssh_host",
                    "--resume" => "resume_id",
                    other => &other[2..],
                };
                request[key] = json!(val);
            }
            "--llm-ssh-host" => {
                idx += 1;
                let val = args.get(idx).copied().ok_or("usage")?;
                request["ssh_host"] = json!(val);
                implicit_local_pane = true;
            }
            "--pane-host" => {
                idx += 1;
                let val = args.get(idx).copied().ok_or("usage")?;
                if !matches!(val, "auto" | "local" | "ssh") {
                    return Err("usage");
                }
                request["pane_host"] = json!(val);
                explicit_pane_host = true;
            }
            "--vision" => {
                if vision == Some(false) {
                    return Err("usage");
                }
                vision = Some(true);
            }
            "--no-vision" => {
                if vision == Some(true) {
                    return Err("usage");
                }
                vision = Some(false);
            }
            "--thinking" => {
                idx += 1;
                let val = args.get(idx).copied().ok_or("usage")?;
                let next_t = match val {
                    "on" => true,
                    "off" => false,
                    _ => return Err("usage"),
                };
                if enable_thinking.is_some_and(|prev| prev != next_t) {
                    return Err("usage");
                }
                enable_thinking = Some(next_t);
            }
            "--no-thinking" => {
                if enable_thinking == Some(true) {
                    return Err("usage");
                }
                enable_thinking = Some(false);
            }
            "--response-format" => {
                idx += 1;
                let val = args.get(idx).copied().ok_or("usage")?;
                if !matches!(val, "text" | "json_object") {
                    return Err("usage");
                }
                request["response_format"] = json!(val);
            }
            "--rate" | "--history" | "--context" => {
                idx += 1;
                let val: i64 = args.get(idx).and_then(|s| s.parse().ok()).ok_or("usage")?;
                let key = if opt == "--context" { "context_tokens" } else { &opt[2..] };
                request[key] = json!(val);
            }
            "--cwd" => {
                idx += 1;
                let folder = args.get(idx).copied().ok_or("usage")?;
                if folder == "~" || folder.starts_with("~/") || lico_os::rooted(folder) {
                    request["cwd"] = json!(folder);
                } else {
                    request["cwd"] = json!(cwd.join(folder).to_string_lossy());
                }
            }
            "--resume-latest" => {
                request["resume_latest"] = json!(true);
            }
            _ => return Err("usage"),
        }
        idx += 1;
    }

    request["kind"] = json!(kind);
    if implicit_local_pane && !explicit_pane_host {
        request["pane_host"] = json!("local");
    }
    if let Some(v) = vision {
        request["vision"] = json!(v);
    }
    if let Some(t) = enable_thinking {
        request["enable_thinking"] = json!(t);
    }
    if request.get("resume_id").is_some() || request.get("resume_latest") == Some(&json!(true)) {
        request["via"] = json!("cli");
    }
    Ok(request)
}

/// Parses `lico history ID [BEFORE|latest [LIMIT]]`.
pub fn parse_history(args: &[&str]) -> Result<(String, HistoryBefore, i64), &'static str> {
    let parse_limit = |raw: &str| -> Result<i64, &'static str> {
        let lim: i64 = raw.parse().map_err(|_| "usage")?;
        if lim < 1 { Err("usage") } else { Ok(lim) }
    };
    let valid_id = |id: &str| !id.is_empty() && !id.starts_with('-');
    match args {
        [id] if valid_id(id) => Ok(((*id).to_string(), HistoryBefore::Latest, 100)),
        [id, before] if valid_id(id) => {
            let b = parse_before(before)?;
            Ok(((*id).to_string(), b, 100))
        }
        [id, before, limit] if valid_id(id) => {
            let b = parse_before(before)?;
            let lim = parse_limit(limit)?;
            Ok(((*id).to_string(), b, lim))
        }
        _ => Err("usage"),
    }
}

fn parse_before(raw: &str) -> Result<HistoryBefore, &'static str> {
    if raw == "latest" {
        return Ok(HistoryBefore::Latest);
    }
    let seq: i64 = raw.parse().map_err(|_| "usage")?;
    if seq < 0 { Err("usage") } else { Ok(HistoryBefore::Seq(seq)) }
}

/// Executes `lico history ID [BEFORE|latest [LIMIT]]`.
pub fn run_history(socket: &str, rest: &[&str], usage: &str) {
    let (id, before_spec, limit) = parse_history(rest).unwrap_or_else(|_| die(1, usage));
    let mut conn = connect(socket);
    let before = match before_spec {
        HistoryBefore::Seq(n) => n,
        HistoryBefore::Latest => {
            let listing = call(&mut conn, json!({"op": "session.list"}));
            let seq = listing["sessions"]
                .as_array()
                .and_then(|all| all.iter().find(|s| s["session"] == json!(id)))
                .and_then(|s| s["seq"].as_i64())
                .unwrap_or_else(|| die(2, "unknown session"));
            (seq + 1).max(0)
        }
    };
    expect_ok(call(&mut conn, json!({"op": "history", "session": id, "before": before, "limit": limit})));
}

/// Parses `lico session send ...` arguments after `"send"`.
pub fn parse_send(args: &[&str]) -> Result<(String, SendMode), &'static str> {
    let Some(id) = args.first().copied().filter(|s| !s.is_empty() && !s.starts_with('-')) else {
        return Err("usage");
    };
    let mut conversation = false;
    let mut full = false;
    let mut from: Option<String> = None;
    let mut request_id: Option<String> = None;
    let mut images: Vec<String> = Vec::new();
    let mut wait = false;
    let mut timeout_s = DEFAULT_WAIT_TIMEOUT_S;
    let mut has_timeout = false;
    let mut text: Option<String> = None;
    let mut after_double_dash = false;
    let mut idx = 1usize;

    while idx < args.len() {
        let tok = args[idx];
        if !after_double_dash {
            match tok {
                "--" => {
                    after_double_dash = true;
                    idx += 1;
                    continue;
                }
                "--conversation" => {
                    conversation = true;
                    idx += 1;
                    continue;
                }
                "--full" => {
                    full = true;
                    idx += 1;
                    continue;
                }
                "--from" => {
                    idx += 1;
                    from = Some(args.get(idx).copied().ok_or("usage")?.to_string());
                    idx += 1;
                    continue;
                }
                "--request-id" => {
                    idx += 1;
                    request_id = Some(args.get(idx).copied().ok_or("usage")?.to_string());
                    idx += 1;
                    continue;
                }
                "--image" => {
                    idx += 1;
                    let path = args.get(idx).copied().filter(|s| !s.is_empty()).ok_or("usage")?;
                    images.push(path.to_string());
                    idx += 1;
                    continue;
                }
                "--wait" => {
                    wait = true;
                    idx += 1;
                    continue;
                }
                "--timeout" => {
                    idx += 1;
                    let val: u64 = args.get(idx).and_then(|s| s.parse().ok()).ok_or("usage")?;
                    if !(1..=MAX_WAIT_TIMEOUT_S).contains(&val) {
                        return Err("usage");
                    }
                    timeout_s = val;
                    has_timeout = true;
                    idx += 1;
                    continue;
                }
                other if other != "-" && other.starts_with('-') => return Err("usage"),
                _ => {}
            }
        }
        if text.is_some() {
            return Err("usage");
        }
        text = Some(tok.to_string());
        idx += 1;
    }

    if conversation {
        let Some(from_id) = from else { return Err("usage") };
        if text.is_some() || !images.is_empty() || wait || has_timeout || request_id.is_some() {
            return Err("usage");
        }
        return Ok((id.to_string(), SendMode::Conversation { from: from_id, full }));
    }
    if full {
        return Err("usage");
    }
    if let Some(from_id) = from {
        let Some(msg) = text else { return Err("usage") };
        if !images.is_empty() || request_id.is_some() || (has_timeout && !wait) {
            return Err("usage");
        }
        return Ok((id.to_string(), if wait { SendMode::PeerWait { from: from_id, text: msg, timeout_s } } else { SendMode::PeerText { from: from_id, text: msg } }));
    }
    let Some(msg) = text else { return Err("usage") };
    if images.len() > MAX_CLI_IMAGES || (has_timeout && !wait) {
        return Err("usage");
    }
    Ok((id.to_string(), SendMode::Direct { text: msg, request_id, images, wait, timeout_s }))
}

/// Validates PNG header and size bounds locally before requesting `picture.slot`.
pub fn validate_png_bytes(bytes: &[u8]) -> Result<(), &'static str> {
    if bytes.len() < PNG_MAGIC.len() || !bytes.starts_with(PNG_MAGIC) {
        return Err("bad_image");
    }
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err("attachment_too_large");
    }
    Ok(())
}

/// Decodes one `rec` event's UTF-8 text from `text` (when present) or hex `data`.
pub fn decode_rec_text(event: &Value) -> Option<String> {
    if let Some(text) = event.get("text").and_then(Value::as_str) {
        return Some(text.to_string());
    }
    let hex = event.get("data").and_then(Value::as_str)?;
    let raw = hex.as_bytes();
    if raw.len() % 2 != 0 {
        return None;
    }
    let mut bytes = Vec::with_capacity(raw.len() / 2);
    for pair in raw.chunks_exact(2) {
        let hi = hex_nibble(pair[0])?;
        let lo = hex_nibble(pair[1])?;
        bytes.push((hi << 4) | lo);
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Accumulates streamed `rec` lines for one `--wait` turn into clean assistant `answer` + host `notes`.
pub struct TurnWaiter {
    in_echo: bool,
    answer_lines: Vec<String>,
    pub notes: Vec<String>,
    pub last_seq: i64,
}

impl TurnWaiter {
    pub fn new(start_seq: i64) -> Self {
        Self { in_echo: true, answer_lines: Vec::new(), notes: Vec::new(), last_seq: start_seq }
    }

    pub fn push_line(&mut self, seq: i64, line: &str) -> Option<&'static str> {
        self.last_seq = seq;
        if let Some(agent_body) = line.strip_prefix("[agent] ") {
            self.in_echo = false;
            self.answer_lines.push(agent_body.to_string());
            return None;
        }
        if line == "[turn completed]" || line.starts_with("[turn completed] ") {
            self.in_echo = false;
            if line != "[turn completed]" {
                self.notes.push(line.to_string());
            }
            return Some("completed");
        }
        if line == "[waiting for the person]" {
            self.in_echo = false;
            return Some("waiting");
        }
        if line == "[turn stopped]" || line.starts_with("[turn stopped] ") {
            self.in_echo = false;
            self.notes.push(line.to_string());
            return Some("stopped");
        }
        if line == "[turn failed]" || line.starts_with("[turn failed] ") {
            self.in_echo = false;
            self.notes.push(line.to_string());
            return Some("failed");
        }
        if line == ">>" || line.starts_with(">> ") || line.starts_with("<< ") {
            return None; // what was asked, and what the session sent to another one, are no part of its answer
        }
        if self.in_echo && (line.starts_with("[a long line is cut") || line.contains(" more line")) {
            self.notes.push(line.to_string());
            return None;
        }
        self.in_echo = false;
        if is_host_or_tool_note(line) {
            self.notes.push(line.to_string());
            return None;
        }
        self.answer_lines.push(line.to_string());
        None
    }

    pub fn answer(&self) -> String {
        self.answer_lines.join("\n")
    }
}

fn is_host_or_tool_note(line: &str) -> bool {
    line == ">"
        || line.starts_with("> ")
        || line.starts_with("$ ")
        || [
            "[tool ",
            "[tool]",
            "[tool error]",
            "[error]",
            "[server]",
            "[turn ",
            "[session ",
            "[provider ",
            "[host ",
            "[input ",
            "[peer ",
            "[pasted ",
            "[auto-allowed]",
            "[image ",
            "[call ",
            "[lico call ",
            "[log recovered:",
            "[host verification:",
            "[account ",
            "[patch]",
        ]
        .iter()
        .any(|prefix| line.starts_with(prefix))
}

fn with_lf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

struct SlotGuards(Vec<PathBuf>);

impl Drop for SlotGuards {
    fn drop(&mut self) {
        for path in self.0.drain(..) {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Executes `lico session send ...`.
pub fn run_send(socket: &str, rest: &[&str], usage: &str, read_stdin: impl FnOnce() -> String, random_token: impl FnOnce() -> String) {
    let (id, mode) = parse_send(rest).unwrap_or_else(|_| die(1, usage));
    // a session is named by its id, by its name or by the part of its id a header shows (`session_name`); a word that names none goes to the host as it is, which says so
    let sessions_of = |op: &str| call(&mut connect(socket), json!({"op": op}))["sessions"].as_array().cloned().unwrap_or_default();
    let mut sessions = sessions_of("session.list");
    let words = match &mode {
        SendMode::Conversation { from, .. } | SendMode::PeerText { from, .. } | SendMode::PeerWait { from, .. } => vec![id.as_str(), from.as_str()],
        SendMode::Direct { .. } => vec![id.as_str()],
    };
    if words.iter().any(|word| !sessions.iter().any(|s| s["session"] == json!(word))) {
        sessions = sessions_of("status"); // the names are in the status alone: it is asked only when a word is not an id
    }
    let named = |word: String| match crate::session_name::resolve(&sessions, &word) {
        crate::session_name::Named::One(id) => id,
        crate::session_name::Named::Unknown => word,
        crate::session_name::Named::Several(line) => die(2, &line),
    };
    let id = named(id);
    let place = |id: &str| sessions.iter().find(|s| s["session"] == json!(id)).and_then(|s| Some((s["generation"].as_i64()?, s["seq"].as_i64().unwrap_or(-1)))).unwrap_or_else(|| die(2, "unknown session"));
    match mode {
        SendMode::Conversation { from, full } => {
            if from.is_empty() {
                die(1, "--conversation needs --from ID2, the session whose conversation it is");
            }
            let mut req = json!({"op": "transfer.send", "from": named(from), "to": id, "kind": "conversation"});
            if full {
                req["full"] = json!(true);
            }
            let reply = call(&mut connect(socket), req);
            if reply["ok"] != json!(1) {
                eprintln!("{}", reply["error"].as_str().unwrap_or("refused"));
            }
            expect_ok(reply);
        }
        SendMode::PeerText { from, text } => {
            if from.is_empty() {
                die(1, "--from needs the id of the sending session");
            }
            let text = if text == "-" { read_stdin() } else { with_lf(&text) };
            let reply = call(&mut connect(socket), json!({"op": "transfer.send", "from": named(from), "to": id, "kind": "text", "text": text}));
            if reply["ok"] != json!(1) {
                eprintln!("{}", reply["error"].as_str().unwrap_or("refused"));
            }
            expect_ok(reply);
        }
        SendMode::PeerWait { from, text, timeout_s } => {
            if from.is_empty() {
                die(1, "--from needs the id or the name of the sending session");
            }
            let (generation, start_seq) = place(&id);
            let mut sc = subscribed(socket, &id, generation, start_seq);
            let text = if text == "-" { read_stdin() } else { with_lf(&text) };
            let reply = call(&mut connect(socket), json!({"op": "transfer.send", "from": named(from), "to": id, "kind": "text", "text": text}));
            let Some(rid) = reply["request_id"].as_str().filter(|_| reply["ok"] == json!(1)) else {
                eprintln!("{}", reply["error"].as_str().unwrap_or("refused"));
                println!("{reply}");
                std::process::exit(2);
            };
            answered(&mut sc, &id, rid, timeout_s, start_seq);
        }
        SendMode::Direct { text, request_id, images, wait, timeout_s } => {
            let mut decoded_images = Vec::with_capacity(images.len());
            for path in &images {
                let bytes = std::fs::read(path).unwrap_or_else(|e| die(1, &format!("cannot read image {path}: {e}")));
                if let Err(err) = validate_png_bytes(&bytes) {
                    die(1, &format!("invalid PNG image {path}: {err}"));
                }
                decoded_images.push(bytes);
            }

            let mut conn = connect(socket);
            let (generation, start_seq) = place(&id);
            let mut sub: Option<Conn> = wait.then(|| subscribed(socket, &id, generation, start_seq));

            let mut slot_names = Vec::with_capacity(decoded_images.len());
            let mut slot_guards = SlotGuards(Vec::new());
            for bytes in &decoded_images {
                let slot = call(&mut conn, json!({"op": "picture.slot"}));
                if slot["ok"] != json!(1) {
                    die(2, &slot.to_string());
                }
                let (Some(name), Some(path)) = (slot["name"].as_str(), slot["path"].as_str()) else {
                    die(2, "invalid picture.slot reply");
                };
                slot_guards.0.push(PathBuf::from(path));
                std::fs::OpenOptions::new()
                    .write(true)
                    .truncate(true)
                    .open(path)
                    .and_then(|mut f| f.write_all(bytes))
                    .unwrap_or_else(|e| die(1, &format!("cannot write image slot: {e}")));
                slot_names.push(name.to_string());
            }

            let rid = request_id.unwrap_or_else(|| format!("cli-{}", random_token()));
            eprintln!("request id {rid}");
            let text = if text == "-" { read_stdin() } else { text };
            let mut req = json!({"op": "input", "session": id, "generation": generation, "request_id": rid, "text": text});
            match slot_names.len() {
                0 => {}
                1 => req["attachment"] = json!(slot_names[0]),
                _ => req["attachments"] = json!(slot_names),
            }
            let reply = call(&mut conn, req);
            slot_guards.0.clear(); // host `with_cleanup_many` takes ownership on `input`
            if !wait {
                expect_ok(reply);
                return;
            }
            if reply["ok"] != json!(1) {
                println!("{reply}");
                std::process::exit(2);
            }

            let Some(mut sc) = sub.take() else { unreachable!() };
            answered(&mut sc, &id, &rid, timeout_s, start_seq);
        }
    }
}

/// A connection that hears what session `id` shows after `start_seq`: opened before the text is sent, so that no line of the answer is missed.
fn subscribed(socket: &str, id: &str, generation: i64, start_seq: i64) -> Conn {
    let mut sc = connect(socket);
    let sreply = call(&mut sc, json!({"op": "subscribe", "session": id, "generation": generation, "after": start_seq}));
    if sreply["ok"] != json!(1) {
        die(2, &sreply.to_string());
    }
    sc.writer.set_read_timeout(Some(Duration::from_millis(250))).ok();
    sc
}

/// Waits for the turn that request `rid` started in session `id` and prints the one JSON object of `--wait`: exit 4 after the time given, 2 when the turn failed.
fn answered(sc: &mut Conn, id: &str, rid: &str, timeout_s: u64, start_seq: i64) {
    let mut waiter = TurnWaiter::new(start_seq);
    let status = wait_for_turn(sc, id, rid, timeout_s, &mut waiter);
    let ok = i32::from(matches!(status, "completed" | "waiting"));
    if status == "timeout" {
        println!(
            "{}",
            json!({"ok": 0, "error": "timeout", "session": id, "request_id": rid, "status": "timeout", "answer": waiter.answer(), "notes": waiter.notes, "seq": waiter.last_seq})
        );
        std::process::exit(4);
    }
    println!(
        "{}",
        json!({"ok": ok, "session": id, "request_id": rid, "status": status, "answer": waiter.answer(), "notes": waiter.notes, "seq": waiter.last_seq})
    );
    if ok == 0 {
        std::process::exit(2);
    }
}

fn wait_for_turn(sc: &mut Conn, session: &str, rid: &str, timeout_s: u64, waiter: &mut TurnWaiter) -> &'static str {
    let deadline = Instant::now() + Duration::from_secs(timeout_s);
    let mut line = String::new();
    let mut terminal: Option<&'static str> = None;
    let mut fail_drain_until: Option<Instant> = None;

    loop {
        let now = Instant::now();
        if let Some(drain_end) = fail_drain_until {
            if now >= drain_end {
                return "failed";
            }
        } else if now >= deadline {
            return "timeout";
        }
        line.clear();
        match sc.reader.read_line(&mut line) {
            Ok(0) => return terminal.unwrap_or("failed"),
            Ok(_) => {
                let Ok(ev) = serde_json::from_str::<Value>(&line) else { continue };
                if ev["session"].as_str() != Some(session) {
                    continue;
                }
                match ev["ev"].as_str() {
                    Some("overflow") => {
                        waiter.notes.push("[overflow]".to_string());
                    }
                    Some("input") if ev["request_id"].as_str() == Some(rid) && ev["state"].as_str() == Some("failed") => {
                        return "failed";
                    }
                    Some("rec") => {
                        let seq = ev["seq"].as_i64().unwrap_or(waiter.last_seq);
                        let Some(text) = decode_rec_text(&ev) else { continue };
                        if fail_drain_until.is_some() {
                            if text.starts_with("[error]") || text.starts_with("[server]") {
                                waiter.push_line(seq, &text);
                                continue;
                            }
                            return "failed";
                        }
                        if let Some(done) = waiter.push_line(seq, &text) {
                            if done == "failed" {
                                terminal = Some("failed");
                                fail_drain_until = Some(Instant::now() + Duration::from_millis(200));
                                continue;
                            }
                            return done;
                        }
                    }
                    _ => {}
                }
            }
            Err(_) => {
                if fail_drain_until.is_some() {
                    return "failed";
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_request_supports_local_flags_and_rejects_unknown_flags() {
        let cwd = Path::new("/work/repo");
        let req = create_request(
            &[
                "--kind", "local", "--endpoint", "127.0.0.1:8000", "--api", "openai", "--model", "qwen4",
                "--llm-ssh-host", "gpu-box", "--vision", "--effort", "none", "--no-thinking", "--response-format", "json_object",
            ],
            cwd,
        )
        .unwrap();
        assert_eq!(req["pane_host"], json!("local"));
        assert_eq!(req["ssh_host"], json!("gpu-box"));
        assert_eq!(req["vision"], json!(true));
        assert_eq!(req["effort"], json!("none"));
        assert_eq!(req["enable_thinking"], json!(false));
        assert_eq!(req["response_format"], json!("json_object"));

        let overridden = create_request(
            &["--kind", "local", "--llm-ssh-host", "gpu-box", "--pane-host", "ssh", "--no-vision", "--thinking", "on"],
            cwd,
        )
        .unwrap();
        assert_eq!(overridden["pane_host"], json!("ssh"));
        assert_eq!(overridden["vision"], json!(false));
        assert_eq!(overridden["enable_thinking"], json!(true));

        assert_eq!(create_request(&["--unknown-flag"], cwd), Err("usage"));
        assert_eq!(create_request(&["--vision", "--no-vision"], cwd), Err("usage"));
        assert_eq!(create_request(&["--thinking", "on", "--no-thinking"], cwd), Err("usage"));
        assert_eq!(create_request(&["--pane-host", "remote"], cwd), Err("usage"));
        assert_eq!(create_request(&["--response-format", "xml"], cwd), Err("usage"));
    }

    #[test]
    fn parse_history_accepts_latest_omitted_before_and_explicit_seq() {
        assert_eq!(parse_history(&["s1"]), Ok(("s1".into(), HistoryBefore::Latest, 100)));
        assert_eq!(parse_history(&["s1", "latest"]), Ok(("s1".into(), HistoryBefore::Latest, 100)));
        assert_eq!(parse_history(&["s1", "latest", "25"]), Ok(("s1".into(), HistoryBefore::Latest, 25)));
        assert_eq!(parse_history(&["s1", "10", "50"]), Ok(("s1".into(), HistoryBefore::Seq(10), 50)));
        assert_eq!(parse_history(&[]), Err("usage"));
        assert_eq!(parse_history(&["-bad"]), Err("usage"));
        assert_eq!(parse_history(&["s1", "latest", "0"]), Err("usage"));
    }

    #[test]
    fn parse_send_handles_images_wait_timeout_and_double_dash() {
        assert_eq!(
            parse_send(&["s1", "--image", "a.png", "--image", "b.png", "--wait", "--timeout", "30", "describe"]),
            Ok((
                "s1".into(),
                SendMode::Direct { text: "describe".into(), request_id: None, images: vec!["a.png".into(), "b.png".into()], wait: true, timeout_s: 30 }
            ))
        );
        assert_eq!(
            parse_send(&["s1", "--wait", "--", "--help"]),
            Ok(("s1".into(), SendMode::Direct { text: "--help".into(), request_id: None, images: vec![], wait: true, timeout_s: 120 }))
        );
        assert!(parse_send(&["s1", "--timeout", "10", "hi"]).is_err());
        assert!(parse_send(&["s1", "--image", "1.png", "--image", "2.png", "--image", "3.png", "--image", "4.png", "--image", "5.png", "hi"]).is_err());
        assert!(parse_send(&["s1", "--conversation", "--from", "s0", "--wait"]).is_err());
        assert_eq!(parse_send(&["s1", "--conversation", "--from", "s0", "--full"]), Ok(("s1".into(), SendMode::Conversation { from: "s0".into(), full: true })));
        assert_eq!(parse_send(&["s1", "--conversation", "--from", "s0"]), Ok(("s1".into(), SendMode::Conversation { from: "s0".into(), full: false })));
        assert!(parse_send(&["s1", "--full", "hi"]).is_err());
        assert_eq!(parse_send(&["Right", "--from", "Left", "--wait", "--timeout", "30", "hi"]), Ok(("Right".into(), SendMode::PeerWait { from: "Left".into(), text: "hi".into(), timeout_s: 30 })));
        assert_eq!(parse_send(&["Right", "--from", "Left", "hi"]), Ok(("Right".into(), SendMode::PeerText { from: "Left".into(), text: "hi".into() })));
        assert!(parse_send(&["Right", "--from", "Left", "--timeout", "30", "hi"]).is_err() && parse_send(&["Right", "--from", "Left", "--wait", "--image", "a.png", "hi"]).is_err());
    }

    #[test]
    fn turn_waiter_reconstructs_answer_and_separates_notes() {
        let mut w = TurnWaiter::new(4);
        assert_eq!(w.push_line(5, ">> hello"), None);
        assert_eq!(w.push_line(6, "[tool bash] done (run)"), None);
        assert_eq!(w.push_line(7, "> args: {\"cmd\":\"pwd\"}"), None);
        assert_eq!(w.push_line(8, "First line"), None);
        assert_eq!(w.push_line(9, "[agent] > quoted"), None);
        assert_eq!(w.push_line(10, "[agent] >> not-echo"), None);
        assert_eq!(w.push_line(11, "[turn completed]"), Some("completed"));
        assert_eq!(w.answer(), "First line\n> quoted\n>> not-echo");
        assert_eq!(w.notes, vec!["[tool bash] done (run)", "> args: {\"cmd\":\"pwd\"}"]);
        assert_eq!(w.last_seq, 11);
    }

    #[test]
    fn decode_rec_text_prefers_text_and_falls_back_to_hex() {
        assert_eq!(decode_rec_text(&json!({"text": "ok", "data": "6e6f"})).as_deref(), Some("ok"));
        assert_eq!(decode_rec_text(&json!({"data": "686921"})).as_deref(), Some("hi!"));
        assert_eq!(decode_rec_text(&json!({"data": "0"})), None);
    }
}

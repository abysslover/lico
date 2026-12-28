//! The two listeners of a host on the loopback: its tools (MCP over HTTP) and its API.

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// One HTTP request with every part of its head in the hand of the test.
pub struct Ask<'a> {
    pub method: &'a str,
    pub path: &'a str,
    /// They replace the ones of the same name that are sent by default (`Host`, `Connection`, `Content-Length`).
    pub headers: Vec<(&'a str, String)>,
    pub body: Vec<u8>,
}

impl Default for Ask<'_> {
    fn default() -> Self {
        Ask { method: "POST", path: "/mcp", headers: Vec::new(), body: Vec::new() }
    }
}

/// What came back; `status` 0 when no answer came, and then `lost` says why.
#[derive(Debug)]
pub struct Answer {
    pub status: u16,
    /// The names in lower case.
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
    /// How the connection ended before its time: what went wrong with the sending and the reading, and after how long.
    pub lost: Option<String>,
}

impl Answer {
    /// The body when it is a JSON object, else null.
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).ok().filter(Value::is_object).unwrap_or(Value::Null)
    }

    /// The same for a caller that needs an answer: without one the test ends here, with the reason.
    #[track_caller]
    fn needed(self, what: &str) -> (u16, Value) {
        assert!(self.status != 0, "no answer to {what}: {}", self.lost.as_deref().unwrap_or(""));
        (self.status, self.json())
    }
}

#[track_caller]
pub fn ask(port: u16, ask: Ask) -> Answer {
    let mut head: Vec<(&str, String)> = vec![("Host", format!("127.0.0.1:{port}")), ("Connection", "close".into())];
    if !ask.body.is_empty() {
        head.push(("Content-Length", ask.body.len().to_string()));
    }
    for (name, value) in ask.headers {
        match head.iter_mut().find(|(known, _)| known.eq_ignore_ascii_case(name)) {
            Some(known) => known.1 = value,
            None => head.push((name, value)),
        }
    }
    let mut data = format!("{} {} HTTP/1.1\r\n", ask.method, ask.path).into_bytes();
    head.iter().for_each(|(name, value)| data.extend(format!("{name}: {value}\r\n").bytes()));
    data.extend(b"\r\n");
    data.extend(&ask.body);
    let mut sock = TcpStream::connect(("127.0.0.1", port)).unwrap_or_else(|cause| panic!("port {port}: {cause}"));
    sock.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let began = Instant::now();
    let sent = sock.write_all(&data); // a listener that refuses early may close while the body is on its way
    let mut got = Vec::new();
    let read = sock.read_to_end(&mut got);
    let mut answer = parsed(&got);
    if answer.status == 0 || read.is_err() {
        let word = |what: Result<(), std::io::Error>| what.map_or_else(|cause| format!("{:?} ({cause})", cause.kind()), |()| "to its end".into());
        answer.lost = Some(format!("after {:?}: sent {}, read {}, {} bytes came", began.elapsed(), word(sent), word(read.map(|_| ())), got.len()));
    }
    answer
}

fn parsed(got: &[u8]) -> Answer {
    let end = got.windows(4).position(|w| w == b"\r\n\r\n");
    let head = String::from_utf8_lossy(&got[..end.unwrap_or(got.len())]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines.next().filter(|l| l.starts_with("HTTP/")).and_then(|l| l.split(' ').nth(1)).and_then(|n| n.parse().ok()).unwrap_or(0);
    let headers = lines.filter_map(|l| l.split_once(": ")).map(|(name, value)| (name.to_lowercase(), value.to_string())).collect();
    Answer { status, headers, body: end.map(|at| got[at + 4..].to_vec()).unwrap_or_default(), lost: None }
}

/// One call of the API of a host (`--http`), with its token.
#[track_caller]
pub fn api(port: u16, token: &str, method: &str, path: &str, body: Option<Value>) -> (u16, Value) {
    let mut headers = vec![("Authorization", format!("Bearer {token}"))];
    let body = body.map(|b| b.to_string().into_bytes()).unwrap_or_default();
    if !body.is_empty() {
        headers.push(("Content-Type", "application/json".into()));
    }
    ask(port, Ask { method, path, headers, body }).needed(&format!("{method} {path}"))
}

/// What the program of a session reads from the file of `--mcp-config`.
#[derive(Clone, Debug)]
pub struct ToolDoor {
    pub file: PathBuf,
    pub port: u16,
    /// The whole value of the header.
    pub authorization: String,
    pub server: Value,
}

impl ToolDoor {
    /// The door of `session`, of a host that keeps its state in `folder`.
    #[track_caller]
    pub fn of(folder: &Path, session: &str) -> ToolDoor {
        let file = folder.join("tools").join(format!("{session}.mcp.json"));
        let text = std::fs::read_to_string(&file).unwrap_or_else(|cause| panic!("{}: {cause}", file.display()));
        let server = serde_json::from_str::<Value>(&text).unwrap()["mcpServers"]["lico"].clone();
        let port = server["url"].as_str().unwrap().split(':').nth(2).unwrap().split('/').next().unwrap().parse().unwrap();
        ToolDoor { file, port, authorization: server["headers"]["Authorization"].as_str().unwrap().into(), server }
    }

    /// The same door with a secret that is another one for certain: its last hex digit is changed.
    pub fn with_another_secret(&self) -> ToolDoor {
        let mut other = self.clone();
        let last = other.authorization.pop().unwrap();
        other.authorization.push(if last == '0' { '1' } else { '0' });
        other
    }

    /// A JSON-RPC message; `number` is its id, and a message without one is a notification.
    #[track_caller]
    pub fn rpc(&self, method: &str, params: Option<Value>, number: Option<i64>, more: &[(&'static str, &str)]) -> (u16, Value) {
        let mut message = json!({"jsonrpc": "2.0", "method": method});
        if let Some(params) = params {
            message["params"] = params;
        }
        if let Some(number) = number {
            message["id"] = number.into();
        }
        let mut headers = vec![("Authorization", self.authorization.clone()), ("Content-Type", "application/json".into())];
        headers.extend(more.iter().map(|(name, value)| (*name, value.to_string())));
        ask(self.port, Ask { headers, body: message.to_string().into_bytes(), ..Ask::default() }).needed(&message.to_string())
    }

    /// Calls a tool and returns its `result`.
    #[track_caller]
    pub fn tool(&self, name: &str, arguments: Value) -> Value {
        let (status, mut answer) = self.rpc("tools/call", Some(json!({"name": name, "arguments": arguments})), Some(1), &[]);
        assert!(status == 200 && answer["result"].is_object(), "{name} {arguments}: {status} {answer}");
        answer["result"].take()
    }
}

/// The lines a host wrote for the tool requests it refused.
pub fn refusals(errors: &str) -> Vec<String> {
    errors.lines().filter(|line| line.contains("lico-host: tool refused ")).map(str::to_string).collect()
}

/// The TCP ports a process listens on, by its descriptors.
pub fn listening(pid: i32) -> BTreeSet<u16> {
    let mut sockets = BTreeSet::new();
    for entry in std::fs::read_dir(format!("/proc/{pid}/fd")).into_iter().flatten().flatten() {
        let to = std::fs::read_link(entry.path()).unwrap_or_default().to_string_lossy().into_owned();
        if let Some(inode) = to.strip_prefix("socket:[").and_then(|r| r.strip_suffix(']')) {
            sockets.insert(inode.to_string());
        }
    }
    let table = std::fs::read_to_string("/proc/net/tcp").unwrap_or_default();
    let rows = table.lines().skip(1).map(|line| line.split_whitespace().collect::<Vec<_>>());
    rows.filter(|r| r.len() > 9 && r[3] == "0A" && sockets.contains(r[9])).filter_map(|r| u16::from_str_radix(r[1].split(':').nth(1)?, 16).ok()).collect()
}

//! What the stand-ins share: their arguments, their input and output, the client of Lico's tools, and the helpers they leave running.

use lico_stage::proc::spawn;
use serde_json::{json, Value};
use std::fs::File;
use std::io::{BufRead, Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The arguments of the program, as it was given them.
pub struct Args(pub Vec<String>);

impl Args {
    pub fn has(&self, name: &str) -> bool {
        self.0.iter().any(|a| a == name)
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.iter().position(|a| a == name).and_then(|at| self.0.get(at + 1)).map(String::as_str)
    }

    /// The value of `name`, empty when it was not given.
    pub fn text(&self, name: &str) -> String {
        self.get(name).unwrap_or_default().to_string()
    }
}

/// A number no two calls share, in the shape of a UUID.
pub fn uuid() -> String {
    let hex = lico_util::random::random_hex(16);
    format!("{}-{}-4{}-a{}-{}", &hex[..8], &hex[8..12], &hex[13..16], &hex[17..20], &hex[20..])
}

/// One line on the output, whole and at once.
pub fn line(text: &str) {
    let mut out = std::io::stdout().lock();
    let done = out.write_all(text.as_bytes()).and_then(|()| out.write_all(b"\n")).and_then(|()| out.flush());
    if done.is_err() {
        std::process::exit(1); // the host has closed the pipe
    }
}

/// A message with the short parts first and what may be long last, as the real programs write theirs: the host reads what a line is from its beginning, also of one that is too long to be held.
pub fn out(message: &Value) {
    let mut text = String::new();
    in_order(message, &mut text);
    line(&text);
}

fn in_order(value: &Value, text: &mut String) {
    let Some(object) = value.as_object() else {
        if let Some(list) = value.as_array().filter(|list| list.iter().any(|v| v.is_object())) {
            text.push('[');
            for (at, item) in list.iter().enumerate() {
                text.push_str(if at == 0 { "" } else { "," });
                in_order(item, text);
            }
            return text.push(']');
        }
        return text.push_str(&value.to_string());
    };
    let mut parts: Vec<(&String, String)> = object
        .iter()
        .map(|(name, inner)| {
            let mut own = String::new();
            in_order(inner, &mut own);
            (name, own)
        })
        .collect();
    let first = ["type", "jsonrpc", "id", "method"];
    parts.sort_by_key(|(name, own)| (first.iter().position(|f| f == name).unwrap_or(first.len()), own.len()));
    text.push('{');
    for (at, (name, own)) in parts.iter().enumerate() {
        *text += &format!("{}{}:{own}", if at == 0 { "" } else { "," }, Value::from(name.as_str()));
    }
    text.push('}');
}

/// The log a test reads.
pub struct Log(Option<File>);

impl Log {
    pub fn open(path: &str) -> Log {
        Log((!path.is_empty()).then(|| File::options().create(true).append(true).open(path).expect("the log of the stand-in")))
    }

    pub fn line(&mut self, text: &str) {
        if let Some(file) = &mut self.0 {
            file.write_all(format!("{}\n", text.strip_suffix('\n').unwrap_or(text)).as_bytes()).expect("the log of the stand-in");
        }
    }
}

/// The next message on the input, written to the log; a line that is no JSON is `null`. The program ends when its input does.
pub fn read(log: &mut Log) -> Value {
    let mut raw = Vec::new();
    if std::io::stdin().lock().read_until(b'\n', &mut raw).unwrap_or(0) == 0 {
        std::process::exit(0);
    }
    log.line(&String::from_utf8_lossy(&raw));
    serde_json::from_slice(&raw).unwrap_or(Value::Null)
}

/// The lines of the input as they come, for a program that does something meanwhile; the channel closes when the input does.
pub fn lines_of_input() -> std::sync::mpsc::Receiver<String> {
    let (give, take) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for raw in std::io::stdin().lock().split(b'\n').map_while(Result::ok) {
            if give.send(String::from_utf8_lossy(&raw).into_owned()).is_err() {
                return;
            }
        }
    });
    take
}

/// One text of `say:J`: itself, or a long one said short: `{"prefix": P, "unit": U, "times": N, "suffix": S}`.
pub fn as_given(part: &Value) -> String {
    part.as_str().map_or_else(
        || format!("{}{}{}", part["prefix"].as_str().unwrap(), part["unit"].as_str().unwrap().repeat(part["times"].as_u64().unwrap() as usize), part["suffix"].as_str().unwrap_or_default()),
        str::to_string,
    )
}

/// The first input of `session.continue` names a file: the code inside it is said, unless `--reads no`.
pub fn continuation(args: &Args, text: &str) -> String {
    if args.get("--reads") == Some("no") {
        return "I will carry on from here.".into();
    }
    let path = text.lines().find_map(|l| l.strip_prefix("The conversation so far is in this file: ")).unwrap_or_default();
    let Ok(file) = std::fs::read_to_string(path) else { return "I could not open the file.".into() };
    let code = file.lines().find_map(|l| l.strip_prefix("code: ")).unwrap_or_default();
    format!("{code} read {} lines", file.lines().count())
}

pub fn exists(path: &str) -> bool {
    std::path::Path::new(path).exists()
}

/// Answers nothing while the file is there.
pub fn held_back(by: &str) {
    while exists(by) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// One JSON-RPC message to the tool server of Lico, as the real program sends it: the status and the body.
pub fn tool(server: &Value, method: &str, params: Option<Value>, number: Option<i64>) -> (u16, String) {
    let mut message = json!({"jsonrpc": "2.0", "method": method});
    if let Some(params) = params {
        message["params"] = params;
    }
    if let Some(number) = number {
        message["id"] = number.into();
    }
    let url = server["url"].as_str().expect("the url of the tool server");
    let (address, path) = url.strip_prefix("http://").and_then(|rest| rest.split_once('/')).expect("an http address");
    let body = message.to_string();
    let mut head = format!("POST /{path} HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
    for (name, value) in server["headers"].as_object().into_iter().flatten() {
        head += &format!("{name}: {}\r\n", value.as_str().unwrap_or_default());
    }
    let mut sock = std::net::TcpStream::connect(address).expect("the tool server listens");
    sock.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    sock.write_all(format!("{head}\r\n{body}").as_bytes()).expect("the tool server reads");
    let mut got = Vec::new();
    let _ = sock.read_to_end(&mut got);
    let got = String::from_utf8_lossy(&got).into_owned();
    let (head, body) = got.split_once("\r\n\r\n").expect("an answer of the tool server");
    (head.split(' ').nth(1).and_then(|n| n.parse().ok()).expect("a status"), body.to_string())
}

/// `mib` of memory that is really there.
pub fn touched(mib: usize) -> Vec<u8> {
    let mut held = vec![0u8; mib << 20];
    held.iter_mut().step_by(4096).for_each(|b| *b = 1);
    held
}

fn again(args: &[&str]) -> Command {
    let mut command = Command::new(std::env::current_exe().expect("its own file"));
    command.args(args);
    command
}

/// `hold C [G]`: holds C MiB, and lets a child of its own hold G. Each ends with the one that started it.
pub fn hold(args: &[String]) {
    let held = touched(args[0].parse().unwrap());
    if let Some(more) = args.get(1) {
        spawn(again(&["hold", more]));
    }
    std::thread::sleep(Duration::from_secs(120));
    drop(held);
}

pub fn holding(child: &str, grandchild: &str) {
    spawn(again(&["hold", child, grandchild]));
}

/// `linger TENTHS [GO DONE LINES]`: keeps the output it was given open. With the three it waits for the file GO, writes LINES into that output and makes the file DONE.
pub fn linger(args: &[String]) {
    let end = Instant::now() + Duration::from_millis(100 * args[0].parse::<u64>().unwrap());
    let Some([go, done, lines]) = args.get(1..4) else {
        return std::thread::sleep(end - Instant::now());
    };
    while !exists(go) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = std::io::stdout().write_all(lines.as_bytes());
    let _ = std::io::stdout().flush();
    File::create(done).unwrap();
}

/// Starts a process of its own in the program's group that lives for two minutes; its number.
pub fn sleeping() -> u32 {
    again(&["linger", "1200"]).stdin(Stdio::null()).spawn().unwrap().id()
}

/// Starts `linger` in a session of its own, so that the end of the program's group does not end it.
pub fn lingering(args: &[&str]) {
    let mut command = again(&["linger"]);
    command.args(args).stdin(Stdio::null());
    // SAFETY: `setsid` may be called between fork and exec.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    command.spawn().unwrap();
}

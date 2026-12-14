//! The local-socket client used by `lico` CLI commands and `display` / `real-screen` helpers: a leaf of `lico-host`.
//!
//! Exit codes: 0 success, 1 usage error, 2 the host answered with an error, 3 the host could not be reached, 4 timed out.
//! Output is JSON, one object per line, so scripts and people read the same thing. No secret is ever an argument.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

pub(crate) struct Conn {
    pub(crate) reader: BufReader<UnixStream>,
    pub(crate) writer: UnixStream,
}

pub(crate) fn die(code: i32, message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(code);
}

pub(crate) fn connect(path: &str) -> Conn {
    connect_timeout(path, 10)
}

pub(crate) fn connect_timeout(path: &str, secs: u64) -> Conn {
    let stream = UnixStream::connect(path).unwrap_or_else(|e| die(3, &format!("cannot reach the host: {e}")));
    stream.set_read_timeout(Some(Duration::from_secs(secs))).ok();
    Conn { reader: BufReader::new(stream.try_clone().expect("clone")), writer: stream }
}

fn read_line(conn: &mut Conn) -> Option<Value> {
    let mut line = String::new();
    match conn.reader.read_line(&mut line) {
        Ok(0) => None,
        Ok(_) => serde_json::from_str(&line).ok(),
        Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => die(4, "timed out"),
        Err(_) => None,
    }
}

/// Send one request and return its reply. A host that does not know the operation is another build than this command: say so in one sentence (the host's reply stays on standard output) and end with code 2.
pub(crate) fn call(conn: &mut Conn, request: Value) -> Value {
    let op = request["op"].as_str().unwrap_or("").to_string();
    let reply = exchange(conn, request);
    if reply["error"] == json!("unknown_op") && op != "status" {
        println!("{reply}");
        let status = exchange(conn, json!({"op": "status"}));
        let host = status["build"].as_str().unwrap_or("older than build ids");
        die(2, &format!("this host (build {host}) does not know `{op}`; this lico is build {}; run `lico host stop` and retry", crate::core::build_id()));
    }
    reply
}

/// Send one request and return its reply, skipping events that arrive first.
fn exchange(conn: &mut Conn, request: Value) -> Value {
    let mut text = request.to_string();
    text.push('\n');
    conn.writer.write_all(text.as_bytes()).unwrap_or_else(|e| die(3, &format!("write failed: {e}")));
    loop {
        match read_line(conn) {
            Some(message) if message.get("ok").is_some() => return message,
            Some(_) => continue,
            None => die(3, "the host closed the connection"),
        }
    }
}

pub(crate) fn expect_ok(reply: Value) -> Value {
    println!("{reply}");
    if reply["ok"] != json!(1) {
        std::process::exit(2);
    }
    reply
}

pub(crate) fn call_once(socket: &str, request: Value) -> Value {
    call(&mut connect(socket), request)
}

pub(crate) fn expect_ok_pub(reply: Value) -> Value {
    expect_ok(reply)
}

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;

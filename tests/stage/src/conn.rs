//! A client of the host's socket, protocol v1: one JSON object a line.

use crate::protocol;
use serde_json::Value;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

/// Why no message came.
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Ends {
    /// The host closed the connection.
    Closed,
    /// Nothing came within the time of the connection.
    Silent,
}

pub struct Conn {
    pub sock: UnixStream,
    held: Vec<u8>,
}

impl Conn {
    #[track_caller]
    pub fn new(socket: &Path) -> Conn {
        let sock = UnixStream::connect(socket).unwrap_or_else(|cause| panic!("{}: {cause}", socket.display()));
        let conn = Conn { sock, held: Vec::new() };
        conn.patience(Duration::from_secs(10));
        conn
    }

    /// How long `read` waits for a message.
    pub fn patience(&self, upto: Duration) {
        self.sock.set_read_timeout(Some(upto)).unwrap();
        self.sock.set_write_timeout(Some(upto)).unwrap();
    }

    #[track_caller]
    pub fn send(&mut self, request: &Value) {
        self.sock.write_all(format!("{request}\n").as_bytes()).expect("the host reads");
    }

    pub fn try_read(&mut self) -> Result<Value, Ends> {
        let mut looked = 0;
        loop {
            if let Some(end) = self.held[looked..].iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = self.held.drain(..looked + end + 1).collect();
                return Ok(serde_json::from_slice(&line).unwrap_or_else(|cause| panic!("no JSON from the host ({cause}): {}", String::from_utf8_lossy(&line))));
            }
            looked = self.held.len();
            let mut chunk = [0u8; 65536];
            match self.sock.read(&mut chunk) {
                Ok(0) => return Err(Ends::Closed),
                Ok(n) => self.held.extend_from_slice(&chunk[..n]),
                Err(cause) if cause.kind() == ErrorKind::Interrupted => {}
                Err(cause) if matches!(cause.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => return Err(Ends::Silent),
                Err(_) => return Err(Ends::Closed),
            }
        }
    }

    #[track_caller]
    pub fn read(&mut self) -> Value {
        self.try_read().unwrap_or_else(|why| panic!("no message from the host: {why:?}"))
    }

    /// Sends a request and returns its reply; the events before it are passed over. A reply that does not keep to the protocol is a fault of the host, whatever the test is about, and so is a
    /// request that the host took and the protocol does not know.
    #[track_caller]
    pub fn call(&mut self, request: Value) -> Value {
        self.send(&request);
        loop {
            let message = self.try_read().unwrap_or_else(|why| panic!("no reply ({why:?}) to {request}"));
            if message.get("ok").is_some() {
                let op = request["op"].as_str().unwrap_or("");
                if message["ok"] == 1 && protocol::operations(true).contains(&op) {
                    let faults = [protocol::reply(op, &message), protocol::request(&request)].concat();
                    assert!(faults.is_empty(), "{op} does not keep to the protocol: {faults:?}\n{request}\n{message}");
                } else if message["ok"] == 0 {
                    assert_eq!(protocol::refusal(&message), [""; 0], "{request}\n{message}");
                }
                return message;
            }
        }
    }

    /// The reply to a request that must be taken.
    #[track_caller]
    pub fn ok(&mut self, request: Value) -> Value {
        let reply = self.call(request.clone());
        assert_eq!(reply["ok"], 1, "{request} -> {reply}");
        reply
    }

    /// The word a request is refused with.
    #[track_caller]
    pub fn refused(&mut self, request: Value) -> String {
        let reply = self.call(request.clone());
        reply["error"].as_str().unwrap_or_else(|| panic!("{request} was not refused: {reply}")).to_string()
    }

    /// What `status` says of a session.
    #[track_caller]
    pub fn session(&mut self, id: &str) -> Value {
        let status = self.call(serde_json::json!({"op": "status"}));
        status["sessions"].as_array().and_then(|all| all.iter().find(|s| s["session"] == id)).cloned().unwrap_or_else(|| panic!("no session {id} in {status}"))
    }

    /// The process of a session's program.
    #[track_caller]
    pub fn agent_pid(&mut self, id: &str) -> i32 {
        let said = self.call(serde_json::json!({"op": "resources"}));
        said["agents"].as_array().and_then(|all| all.iter().find(|a| a["session"] == id)).and_then(|a| a["pid"].as_i64()).unwrap_or_else(|| panic!("no program of {id} in {said}")) as i32
    }
}

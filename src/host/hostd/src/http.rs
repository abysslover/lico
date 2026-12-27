//! What the two loopback HTTP doors of the host are made of (M28-P07d): the request head and body read within bounds, the answers, the status of an error code, the
//! constant-time compare and the token bucket. The listener of the control API (`http_api`) and the server of the tools (`tools`) both use it; it names no module of the host
//! but the shape of a message, so the tools no longer sit under the top of the host.

use serde_json::{json, Map, Value};
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::session::{encode, obj};

const MAX_HEAD: usize = 8192;
const READ_DEADLINE: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 10 }); // a test of the rule does not wait ten seconds

pub(crate) struct Bucket {
    pub(crate) tokens: f64,
    pub(crate) at: Instant,
}

pub(crate) struct Request {
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) query: String,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Vec<u8>,
}

pub(crate) fn header<'a>(request: &'a Request, name: &str) -> Option<&'a str> {
    request.headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

pub(crate) fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub(crate) fn status_of(code: &str) -> u16 {
    match code {
        "bad_request" | "version_unsupported" | "option_unavailable" => 400,
        "folder_not_absolute" | "folder_missing" | "folder_not_directory" | "folder_unreadable" | "folder_not_answering" | "folder_protected" => 400,
        "file_not_regular" | "file_unreadable" => 400,
        "worktree_needs_folder" | "not_git_repo" | "invalid_branch" => 400,
        "unknown_op" | "unknown_session" | "unknown_account" | "unknown_view" | "unknown_request" | "unknown_approval" | "unknown_call" | "file_missing" => 404,
        "stale_generation" | "session_exited" | "branch_exists" | "worktree_dirty" | "read_only" => 409,
        "too_large" => 413,
        _ => 503,
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Payload Too Large",
        429 => "Too Many Requests",
        _ => "Service Unavailable",
    }
}

pub(crate) fn respond(stream: &mut TcpStream, status: u16, body: Map<String, Value>, extra: &str) {
    let mut all = Map::new();
    all.insert("ok".into(), json!(if status == 200 { 1 } else { 0 }));
    for (key, value) in body {
        all.insert(key, value);
    }
    let text = String::from_utf8(encode(all).to_vec()).unwrap_or_default();
    let big = text.len() >= 65_536;
    write_response(stream, status, &text, extra);
    drop(text);
    if big {
        lico_util::heap::trim_heap();
    }
}

/// One response whose body is already JSON text (`respond` wraps a v1 body in it; the tool connection speaks JSON-RPC).
pub(crate) fn write_response(stream: &mut TcpStream, status: u16, text: &str, extra: &str) {
    let head = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n{extra}\r\n",
        reason(status),
        text.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(text.as_bytes());
}

pub(crate) fn error(stream: &mut TcpStream, status: u16, code: &str) {
    respond(stream, status, obj(json!({"error": code})), "");
}

/// A request whose head has been read: the body is not, and is only read once the head has passed (`read_body`).
pub(crate) struct Head {
    pub(crate) request: Request,
    length: usize,   // the declared length of the body
    started: Instant, // one deadline for the whole request, not one per read
}

/// Read the request head. Err carries the status to answer with. A read that a signal interrupted says nothing of the client (the connection has a time limit, and the
/// system does not go on with such a read by itself: a process that was stopped and went on gets `Interrupted`, and so does a thread that the kernel wakes for
/// the end of a child while the thread that started the child has its signals blocked, as the C library has while it starts a child or a thread), so it is read
/// again within the same deadline.
pub(crate) fn read_head(stream: &mut impl Read) -> Result<Head, u16> {
    let started = Instant::now();
    let mut data: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 2048];
    let head_end = loop {
        if let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if data.len() > MAX_HEAD || started.elapsed() > READ_DEADLINE {
            return Err(400);
        }
        match stream.read(&mut chunk) {
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Ok(0) | Err(_) => return Err(400),
            Ok(n) => data.extend_from_slice(&chunk[..n]),
        }
    };
    let head = std::str::from_utf8(&data[..head_end]).map_err(|_| 400u16)?;
    let mut lines = head.split("\r\n");
    let mut first = lines.next().ok_or(400u16)?.split(' ');
    let (method, target, version) = (first.next().ok_or(400u16)?, first.next().ok_or(400u16)?, first.next().ok_or(400u16)?);
    if version != "HTTP/1.1" || !target.starts_with('/') {
        return Err(400);
    }
    let mut headers = Vec::new();
    for line in lines {
        let (key, value) = line.split_once(':').ok_or(400u16)?;
        headers.push((key.trim().to_ascii_lowercase(), value.trim().to_string()));
        if headers.len() > 32 {
            return Err(400);
        }
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let length: usize = match headers.iter().find(|(k, _)| k == "content-length") {
        Some((_, v)) => v.parse().map_err(|_| 400u16)?,
        None => 0,
    };
    let body = data[head_end + 4..].to_vec(); // what arrived with the head
    Ok(Head { request: Request { method: method.to_string(), path: path.to_string(), query: query.to_string(), headers, body }, length, started })
}

/// Read the rest of a bounded body. Err carries the status to answer with.
pub(crate) fn read_body(stream: &mut impl Read, head: Head, max: usize) -> Result<Request, u16> {
    let Head { mut request, length, started } = head;
    if length > max {
        return Err(413);
    }
    let mut chunk = [0u8; 2048];
    while request.body.len() < length {
        if started.elapsed() > READ_DEADLINE {
            return Err(400);
        }
        match stream.read(&mut chunk) {
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Ok(0) | Err(_) => return Err(400),
            Ok(n) => request.body.extend_from_slice(&chunk[..n]),
        }
    }
    request.body.truncate(length);
    Ok(request)
}

/// Read what the client still sends, so that it can see the answer before the connection closes (a close with unread data resets it).
pub(crate) fn drain(stream: &mut TcpStream) {
    let _ = stream.shutdown(Shutdown::Write);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    read_past(stream);
}

/// Reads on until the other end is done, says nothing for the time limit of the connection, or 16 reads were made (an interrupted one counts, so this ends).
fn read_past(stream: &mut impl Read) {
    let mut sink = [0u8; 4096];
    for _ in 0..16 {
        match stream.read(&mut sink) {
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
    }
}

pub(crate) fn take(bucket: &Mutex<Bucket>, per_second: f64, burst: f64) -> bool {
    let mut b = bucket.lock().unwrap();
    let now = Instant::now();
    b.tokens = (b.tokens + now.duration_since(b.at).as_secs_f64() * per_second).min(burst);
    b.at = now;
    if b.tokens < 1.0 {
        return false;
    }
    b.tokens -= 1.0;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A connection whose reads are interrupted between its parts, as those of a process that was stopped and went on: `None` is such a read.
    struct Halting(Vec<Option<&'static [u8]>>);

    impl Read for Halting {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.0.is_empty() {
                return Ok(0);
            }
            match self.0.remove(0) {
                None => Err(ErrorKind::Interrupted.into()),
                Some(part) => {
                    buf[..part.len()].copy_from_slice(part);
                    Ok(part.len())
                }
            }
        }
    }

    #[test]
    fn a_request_whose_reads_are_interrupted_is_read_whole_and_one_that_ends_early_is_still_refused() {
        let mut stream = Halting(vec![None, Some(b"POST /v1/x?a=1 HTTP/1.1\r\nHost: 127."), None, None, Some(b"0.0.1:9\r\nContent-Length: 6\r\n\r\nab"), None, Some(b"cd"), None, Some(b"ef")]);
        let head = read_head(&mut stream).ok().expect("the head, across the interruptions");
        let request = read_body(&mut stream, head, 64).ok().expect("the body, across the interruptions");
        assert_eq!((request.method.as_str(), request.path.as_str(), request.query.as_str(), request.body.as_slice()), ("POST", "/v1/x", "a=1", &b"abcdef"[..]));
        assert_eq!(header(&request, "host"), Some("127.0.0.1:9"));
        // an end is still an end, in the head and in the body
        assert_eq!(read_head(&mut Halting(vec![Some(b"GET / HTTP/1.1\r\n"), None])).err(), Some(400));
        let mut short = Halting(vec![Some(b"POST / HTTP/1.1\r\nContent-Length: 4\r\n\r\nab"), None]);
        let head = read_head(&mut short).ok().expect("a whole head");
        assert_eq!(read_body(&mut short, head, 64).err(), Some(400));
    }

    #[test]
    fn what_a_refused_client_still_sends_is_read_past_an_interruption_and_the_reading_ends() {
        let mut rest = Halting(vec![Some(b"x"), None, Some(b"y"), None]);
        read_past(&mut rest);
        assert!(rest.0.is_empty(), "everything the client sent was read, {} parts were left", rest.0.len());
        let mut endless = Halting(vec![None; 40]);
        read_past(&mut endless);
        assert_eq!(endless.0.len(), 24, "16 reads at the most, whatever they say");
    }
}

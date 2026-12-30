//! The probe's HTTP client: as little as it takes to ask a listening socket of this machine one question. Every call is bounded in time (a deadline of the whole run and its own
//! budget) and in bytes. First contact sends nothing: a server that speaks first (SSH, SMTP, a database) is not HTTP and is left alone. A request is `GET <path> HTTP/1.0` with
//! `Host`, `Accept`, `User-Agent` and `Connection: close`: no body, no credential, no cookie. A redirect is an answer like any other and is never followed.

use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use super::classify::Response;

pub const CONNECT_TIMEOUT: Duration = Duration::from_millis(300);
pub const QUIET_WAIT: Duration = Duration::from_millis(150);
pub const REQUEST_TIMEOUT: Duration = Duration::from_millis(1500);
/// The most of an answer's body that is read; the head may take another 16 KiB.
pub const BODY_CAP: usize = 64 * 1024;
const HEAD_CAP: usize = 16 * 1024;

#[derive(Debug)]
pub enum Contact {
    /// The server sent something before it was asked: not HTTP, and it is sent nothing.
    Speaks,
    /// It accepted and closed without a word.
    Closed,
    Failed(&'static str),
    /// Nothing came for 150 ms: the connection, ready for the first question.
    Quiet(TcpStream),
}

#[derive(Debug)]
pub enum Fault {
    NotHttp,
    Timeout,
    Io,
}

fn left(deadline: Instant) -> Duration {
    deadline.saturating_duration_since(Instant::now())
}

/// Connects and listens for a moment without sending anything.
pub fn first_contact(addr: SocketAddr, deadline: Instant) -> Contact {
    let budget = left(deadline);
    if budget.is_zero() {
        return Contact::Failed("budget");
    }
    let stream = match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT.min(budget)) {
        Ok(s) => s,
        Err(e) if e.kind() == ErrorKind::TimedOut || e.kind() == ErrorKind::WouldBlock => return Contact::Failed("timeout"),
        Err(_) => return Contact::Failed("refused"),
    };
    let quiet_until = Instant::now() + QUIET_WAIT.min(left(deadline).max(Duration::from_millis(1)));
    let mut one = [0u8; 1];
    match read_until(&stream, &mut one, quiet_until) {
        Ok(0) => Contact::Closed,
        Ok(_) => Contact::Speaks,
        Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => Contact::Quiet(stream),
        Err(_) => Contact::Closed,
    }
}

/// One read that ends at `until` at the latest. A read that a signal interrupted says nothing of the other end (a socket with a time limit is not read again by the
/// system: a process that was stopped and went on, or frozen and thawed, gets `Interrupted`), so it is read again for the time that is left.
fn read_until(mut stream: &TcpStream, buf: &mut [u8], until: Instant) -> std::io::Result<usize> {
    loop {
        let wait = left(until);
        if wait.is_zero() {
            return Err(ErrorKind::TimedOut.into());
        }
        let _ = stream.set_read_timeout(Some(wait));
        match stream.read(buf) {
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            other => return other,
        }
    }
}

/// A fresh connection to a server that was found quiet.
pub fn connect(addr: SocketAddr, deadline: Instant) -> Result<TcpStream, Fault> {
    let budget = left(deadline);
    if budget.is_zero() {
        return Err(Fault::Timeout);
    }
    TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT.min(budget)).map_err(|e| if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) { Fault::Timeout } else { Fault::Io })
}

/// The request text: the whole of what the probe ever sends.
pub fn request_text(path: &str, host: &str) -> String {
    format!("GET {path} HTTP/1.0\r\nHost: {host}\r\nAccept: application/json\r\nUser-Agent: lico-discover\r\nConnection: close\r\n\r\n")
}

/// Asks one question on `stream` and reads the answer up to the bound.
pub fn get(mut stream: TcpStream, addr: SocketAddr, path: &str, deadline: Instant) -> Result<Response, Fault> {
    let end = (Instant::now() + REQUEST_TIMEOUT).min(deadline);
    let _ = stream.set_write_timeout(Some(left(end).max(Duration::from_millis(1))));
    stream.write_all(request_text(path, &addr.to_string()).as_bytes()).map_err(|_| Fault::Io)?;
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];
    let mut stopped_by_cap = false;
    loop {
        if buf.len() >= 5 && !buf.starts_with(b"HTTP/") {
            return Err(Fault::NotHttp);
        }
        match read_until(&stream, &mut chunk, end) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if buf.len() >= HEAD_CAP + BODY_CAP {
                    stopped_by_cap = true;
                    break;
                }
            }
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => break,
            Err(_) => break,
        }
    }
    parse(&buf, stopped_by_cap)
}

/// The status and the body of an answer that has a complete head; without one it is not an answer (nothing came: a timeout; something else came: not HTTP).
pub fn parse(buf: &[u8], stopped_by_cap: bool) -> Result<Response, Fault> {
    if buf.is_empty() {
        return Err(Fault::Timeout);
    }
    if buf.len() < 5 || !buf.starts_with(b"HTTP/") {
        return Err(if buf.len() < 5 && b"HTTP/".starts_with(buf) { Fault::Timeout } else { Fault::NotHttp });
    }
    let head_end = buf.windows(4).position(|w| w == b"\r\n\r\n").ok_or(Fault::Timeout)?;
    let status = std::str::from_utf8(&buf[..head_end.min(64)]).ok().and_then(|h| h.split_whitespace().nth(1)).and_then(|s| s.parse::<u16>().ok()).ok_or(Fault::NotHttp)?;
    let body = &buf[head_end + 4..];
    let truncated = stopped_by_cap || body.len() > BODY_CAP;
    Ok(Response { status, body: body[..body.len().min(BODY_CAP)].to_vec(), truncated })
}

#[cfg(test)]
#[path = "../../../../tests/components/far/unit/llm/http__tests.rs"]
mod tests;

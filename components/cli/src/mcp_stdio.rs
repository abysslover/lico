//! `lico mcp-stdio FILE`: the tool connection for a program that takes an MCP server only as a program to start (agy, M25-P40). The hidden role of this one executable (no usage text
//! names it, like `xjob`): it reads the file the host wrote for this start of the program (the address of the host's loopback tool server and the credential of the session, the file a
//! Claude session gets too), sends every line of its standard input to that server as one request, and writes the answer as one line on its standard output. It adds nothing and
//! removes nothing: which tools exist, and for whom, is the host's, decided for each request from the credential. A notification (the server answers 202) writes nothing; a request the
//! server refused or never answered gets a JSON-RPC error with its own id, so that the program does not wait for an answer that will not come. The credential is in no argument and is
//! never written anywhere; the only argument is the path of the file, and the only address it talks to is `127.0.0.1` at the port the file names.

use serde_json::{json, Value};
use std::io::{BufRead, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

/// The longest request that is passed on: the tool server refuses a body over 128 KiB (413) anyway.
const MAX_REQUEST: usize = 128 * 1024;
/// The longest answer that is passed back (the tools of the connection answer a few lines).
const MAX_ANSWER: usize = 1024 * 1024;
const CONNECT: Duration = Duration::from_secs(2);
const IO: Duration = Duration::from_secs(30);
const ERROR_CODE: i64 = -32000;

/// Where the requests go and with what: the port of the host's tool server and the `Authorization` header of the session.
#[derive(Debug, PartialEq)]
struct Target {
    port: u16,
    authorization: String,
}

impl Target {
    fn read(path: &Path) -> Result<Target, &'static str> {
        Target::parse(&std::fs::read_to_string(path).map_err(|_| "the file of the connection cannot be read")?)
    }

    /// The file is the one `tools::write_config` makes. Only the loopback address and a credential of the shape the host makes are taken: the file cannot send a request anywhere else.
    fn parse(text: &str) -> Result<Target, &'static str> {
        let config: Value = serde_json::from_str(text).map_err(|_| "the file of the connection is not JSON")?;
        let server = config.pointer("/mcpServers/lico").ok_or("the file of the connection names no server")?;
        let port = server
            .get("url")
            .and_then(Value::as_str)
            .and_then(|url| url.strip_prefix("http://127.0.0.1:")?.strip_suffix("/mcp"))
            .filter(|port| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|port| port.parse::<u16>().ok())
            .filter(|port| *port != 0)
            .ok_or("the address of the connection is not the tool server of this host")?;
        let authorization = server.pointer("/headers/Authorization").and_then(Value::as_str).filter(|header| bearer(header)).ok_or("the credential of the connection has not the usual shape")?;
        Ok(Target { port, authorization: authorization.to_string() })
    }
}

/// `Bearer ` and the key and the secret as the host makes them (32 and 64 hex digits, one dot between): nothing in it can end a line of the request.
fn bearer(header: &str) -> bool {
    header
        .strip_prefix("Bearer ")
        .and_then(|credential| credential.split_once('.'))
        .is_some_and(|(key, secret)| key.len() == 32 && secret.len() == 64 && key.bytes().chain(secret.bytes()).all(|b| b.is_ascii_hexdigit()))
}

/// The status and the body of the answer to one POST to the tool server.
fn post(target: &Target, body: &[u8]) -> Result<(u16, Vec<u8>), &'static str> {
    let mut stream = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], target.port)), CONNECT).map_err(|_| "the host is not there")?;
    let _ = stream.set_read_timeout(Some(IO));
    let _ = stream.set_write_timeout(Some(IO));
    let head = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: {}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        target.port,
        target.authorization,
        body.len()
    );
    stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(body)).map_err(|_| "the host did not take the request")?;
    // the host closes the connection after its answer (`Connection: close`): the answer ends where the stream ends
    let mut raw = Vec::new();
    (&mut stream).take(MAX_ANSWER as u64 + 4096).read_to_end(&mut raw).map_err(|_| "the host did not answer")?;
    split(&raw)
}

/// The status and the body of a whole HTTP answer.
fn split(raw: &[u8]) -> Result<(u16, Vec<u8>), &'static str> {
    let end = raw.windows(4).position(|w| w == b"\r\n\r\n").ok_or("the answer of the host is not whole")?;
    let head = std::str::from_utf8(&raw[..end]).map_err(|_| "the answer of the host is not text")?;
    let status = head.lines().next().and_then(|line| line.split(' ').nth(1)).and_then(|code| code.parse::<u16>().ok()).ok_or("the answer of the host has no status")?;
    let declared = head.lines().skip(1).find_map(|line| line.split_once(':').filter(|(name, _)| name.eq_ignore_ascii_case("content-length")).and_then(|(_, value)| value.trim().parse::<usize>().ok()));
    let body = &raw[end + 4..];
    let body = declared.map_or(body, |length| &body[..length.min(body.len())]);
    if body.len() > MAX_ANSWER {
        return Err("the answer of the host is too long");
    }
    Ok((status, body.to_vec()))
}

/// The id of a request line when it has one that an answer can carry (a number or a string): a notification has none, and a line that is not JSON has none.
fn request_id(line: &[u8]) -> Option<Value> {
    let message: Value = serde_json::from_slice(line).ok()?;
    message.get("id").filter(|id| id.is_number() || id.is_string()).cloned()
}

/// The error answer for a request that got none: with the id of the request, so that the program that waits for it can go on.
fn refusal(id: Option<Value>, why: &str) -> Option<String> {
    id.map(|id| json!({"jsonrpc": "2.0", "id": id, "error": {"code": ERROR_CODE, "message": format!("lico: {why}")}}).to_string())
}

/// The line to write for one line of the program: the answer of the host, an error that has the id of the request, or nothing for a notification.
fn exchange(target: &Target, line: &[u8]) -> Option<String> {
    let id = request_id(line);
    match post(target, line) {
        Ok((202, _)) => None,
        Ok((200, body)) => match serde_json::from_slice::<Value>(&body) {
            Ok(answer) => Some(answer.to_string()), // one line, whatever the layout of the body was
            Err(_) => refusal(id, "the answer of the host is not JSON"),
        },
        Ok((status, _)) => refusal(id, &format!("the tool server answered {status}")),
        Err(why) => refusal(id, why),
    }
}

enum Next {
    Whole(Vec<u8>),
    /// A line over `MAX_REQUEST`, read to its end and dropped.
    Over,
}

/// The next line of the program, without its line end. `None` when the stream ended (a last line with no line end is not a line).
fn next_line(input: &mut impl BufRead) -> std::io::Result<Option<Next>> {
    let mut line = Vec::new();
    let read = input.by_ref().take(MAX_REQUEST as u64 + 1).read_until(b'\n', &mut line)?;
    if read == 0 {
        return Ok(None);
    }
    if line.last() == Some(&b'\n') {
        line.pop();
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        return Ok(Some(Next::Whole(line)));
    }
    if read <= MAX_REQUEST {
        return Ok(None);
    }
    let mut rest = Vec::new();
    loop {
        rest.clear();
        match input.by_ref().take(64 * 1024).read_until(b'\n', &mut rest)? {
            0 => return Ok(None),
            _ if rest.last() == Some(&b'\n') => return Ok(Some(Next::Over)),
            _ => {}
        }
    }
}

/// Every line of `input` to the host, every answer to `output`, until the program closes its side. 0 when it did.
fn serve(target: &Target, mut input: impl BufRead, output: &mut impl Write) -> i32 {
    loop {
        let answer = match next_line(&mut input) {
            Ok(Some(Next::Whole(line))) if line.iter().all(u8::is_ascii_whitespace) => continue,
            Ok(Some(Next::Whole(line))) => exchange(target, &line),
            Ok(Some(Next::Over)) => refusal(Some(Value::Null), "the request is over 128 KiB"),
            Ok(None) | Err(_) => return 0,
        };
        if let Some(answer) = answer {
            if writeln!(output, "{answer}").and_then(|()| output.flush()).is_err() {
                return 0; // the program is gone
            }
        }
    }
}

/// `lico mcp-stdio FILE`. 1 for the wrong words, 2 when the file does not hold a connection; 0 when the program ended its input.
pub fn run(args: &[String]) -> i32 {
    let [file] = args else {
        eprintln!("lico mcp-stdio: one argument, the file of the connection");
        return 1;
    };
    let target = match Target::read(Path::new(file)) {
        Ok(target) => target,
        Err(why) => {
            eprintln!("lico mcp-stdio: {why}");
            return 2;
        }
    };
    serve(&target, std::io::stdin().lock(), &mut std::io::stdout().lock())
}

#[cfg(test)]
#[path = "../../../tests/components/cli/unit/mcp_stdio/tests.rs"]
mod tests;

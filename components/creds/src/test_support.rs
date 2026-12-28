//! A stand-in for the session bus, for the tests of this component. It writes and reads the bytes of the wire by its own hand (every pad is written out here),
//! never through the code it stands opposite to, so a fault of that code is not repeated here. It serves one connection and ends when the other side
//! is silent for five seconds or goes away; no test reaches a bus of the machine.

use std::io::{Read, Write};
use lico_os::unix::net::UnixStream;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// Bytes of a message, written one value after the other.
#[derive(Clone, Default)]
pub(crate) struct Bytes(pub Vec<u8>);

impl Bytes {
    pub(crate) fn new() -> Bytes {
        Bytes(Vec::new())
    }

    /// Zero bytes up to the next multiple of `n`.
    pub(crate) fn to(mut self, n: usize) -> Bytes {
        self.0.resize(self.0.len().div_ceil(n) * n, 0);
        self
    }

    pub(crate) fn raw(mut self, bytes: &[u8]) -> Bytes {
        self.0.extend_from_slice(bytes);
        self
    }

    pub(crate) fn u32(self, n: u32) -> Bytes {
        self.to(4).raw(&[n as u8, (n >> 8) as u8, (n >> 16) as u8, (n >> 24) as u8])
    }

    /// A string or an object path: its length, its bytes, a zero.
    pub(crate) fn text(self, text: &str) -> Bytes {
        self.u32(text.len() as u32).raw(text.as_bytes()).raw(&[0])
    }

    /// A signature: one byte of length, its bytes, a zero.
    pub(crate) fn sig(self, text: &str) -> Bytes {
        self.raw(&[text.len() as u8]).raw(text.as_bytes()).raw(&[0])
    }
}

fn number(bytes: &[u8]) -> usize {
    bytes[0] as usize | (bytes[1] as usize) << 8 | (bytes[2] as usize) << 16 | (bytes[3] as usize) << 24
}

/// A message of the kind `kind` that answers the call `serial`: `sig` and `body` are those of its values, `error` the name of an error.
fn message(kind: u8, serial: Option<u32>, error: Option<&str>, sig: &str, body: &[u8]) -> Vec<u8> {
    let mut fields = Bytes::new();
    if let Some(serial) = serial {
        fields = fields.raw(&[5, 1, b'u', 0]).u32(serial);
    }
    if let Some(error) = error {
        fields = fields.to(8).raw(&[4, 1, b's', 0]).text(error);
    }
    if !sig.is_empty() {
        fields = fields.to(8).raw(&[8, 1, b'g', 0]).sig(sig);
    }
    Bytes::new().raw(&[b'l', kind, 1, 1]).u32(body.len() as u32).u32(77).u32(fields.0.len() as u32).raw(&fields.0).to(8).raw(body).0
}

/// The answer to the call `serial` with the values `body`, whose signature is `sig`.
pub(crate) fn returned(serial: u32, sig: &str, body: Bytes) -> Vec<u8> {
    message(2, Some(serial), None, sig, &body.0)
}

/// The answer to the call `serial` that is an error of the name `name`.
pub(crate) fn failed(serial: u32, name: &str) -> Vec<u8> {
    message(3, Some(serial), Some(name), "", &[])
}

/// A message of another kind (1 a call, 4 a signal) with the values `body`; `serial` is the call it claims to answer, if any.
pub(crate) fn other(kind: u8, serial: Option<u32>, sig: &str, body: Bytes) -> Vec<u8> {
    message(kind, serial, None, sig, &body.0)
}

/// One call as the stand-in read it.
pub(crate) struct Call {
    pub(crate) serial: u32,
    pub(crate) path: String,
    pub(crate) interface: String,
    pub(crate) member: String,
    pub(crate) destination: String,
    /// The signature of the values, if the call named one.
    pub(crate) sig: Option<String>,
    pub(crate) body: Vec<u8>,
    /// The whole message, as it was sent.
    pub(crate) whole: Vec<u8>,
}

/// What the stand-in saw of a connection.
#[derive(Default)]
pub(crate) struct Seen {
    /// The line of the authentication, without the zero byte before it and without its end.
    pub(crate) auth: String,
    pub(crate) began: bool,
    pub(crate) calls: Vec<Call>,
}

fn line(stream: &mut UnixStream) -> Option<String> {
    let mut out = Vec::new();
    let mut byte = [0u8; 1];
    while !out.ends_with(b"\r\n") {
        if out.len() > 200 || stream.read_exact(&mut byte).is_err() {
            return None;
        }
        out.push(byte[0]);
    }
    out.truncate(out.len() - 2);
    Some(String::from_utf8_lossy(&out).to_string())
}

fn call(stream: &mut UnixStream) -> Option<Call> {
    let mut fixed = [0u8; 16];
    stream.read_exact(&mut fixed).ok()?;
    assert_eq!((fixed[0], fixed[1], fixed[3]), (b'l', 1, 1), "the stand-in is sent calls, least byte first, of the first version");
    let (body_len, fields_len) = (number(&fixed[4..8]), number(&fixed[12..16]));
    let mut fields = vec![0u8; fields_len];
    stream.read_exact(&mut fields).ok()?;
    let mut gap = vec![0u8; (8 - (16 + fields_len) % 8) % 8];
    stream.read_exact(&mut gap).ok()?;
    let mut body = vec![0u8; body_len];
    stream.read_exact(&mut body).ok()?;
    let mut texts = std::collections::HashMap::new();
    let mut at = 0;
    while at < fields.len() {
        let (code, kind) = (fields[at], fields[at + 2]);
        at += 4;
        let text = match kind {
            b's' | b'o' => {
                let n = number(&fields[at..at + 4]);
                at += 4 + n + 1;
                &fields[at - n - 1..at - 1]
            }
            b'g' => {
                let n = fields[at] as usize;
                at += 1 + n + 1;
                &fields[at - n - 1..at - 1]
            }
            _ => panic!("a field of a kind the stand-in does not know: {}", kind as char),
        };
        texts.insert(code, String::from_utf8_lossy(text).to_string());
        at += (8 - at % 8) % 8;
    }
    let mut text = |code: u8| texts.remove(&code);
    let whole = [&fixed[..], &fields, &gap, &body].concat();
    Some(Call {
        serial: number(&fixed[8..12]) as u32,
        path: text(1).unwrap_or_default(),
        interface: text(2).unwrap_or_default(),
        member: text(3).unwrap_or_default(),
        destination: text(6).unwrap_or_default(),
        sig: text(8),
        body,
        whole,
    })
}

/// Serve one connection: answer the authentication with `greeting`, then give each call to `answer` and write what it returns; an empty answer ends the
/// connection. A side that sends nothing for five seconds is left, so a client that waits for more than it was sent ends at once and not at its own limit.
pub(crate) fn serve(mut stream: UnixStream, greeting: &[u8], mut answer: impl FnMut(&Call) -> Vec<u8>) -> Seen {
    let mut seen = Seen::default();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut zero = [1u8; 1];
    if stream.read_exact(&mut zero).is_err() || zero[0] != 0 {
        return seen;
    }
    let Some(auth) = line(&mut stream) else { return seen };
    seen.auth = auth;
    if stream.write_all(greeting).is_err() || !greeting.starts_with(b"OK") {
        return seen;
    }
    seen.began = line(&mut stream).as_deref() == Some("BEGIN");
    while seen.began {
        let Some(call) = call(&mut stream) else { break };
        let reply = answer(&call);
        seen.calls.push(call);
        if reply.is_empty() || stream.write_all(&reply).is_err() {
            break;
        }
    }
    seen
}

/// The greeting of a bus that lets the client in.
pub(crate) const WELCOME: &[u8] = b"OK 0123456789abcdef0123456789abcdef\r\n";

/// A bus on a thread, at the other end of the stream given back: it lets the client in, answers `Hello` itself and gives every other call to `answer`.
pub(crate) fn bus(mut answer: impl FnMut(&Call) -> Vec<u8> + Send + 'static) -> (UnixStream, std::thread::JoinHandle<Seen>) {
    let (ours, theirs) = UnixStream::pair().unwrap();
    let serving = std::thread::spawn(move || {
        serve(theirs, WELCOME, move |call| if call.member == "Hello" { service(call, b"") } else { answer(call) })
    });
    (ours, serving)
}

/// A folder of this test alone, under the temporary folder of the run; short, because the path of a socket has 108 bytes.
pub(crate) fn folder(tag: &str) -> std::path::PathBuf {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("lc-{tag}-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
    assert!(dir.as_os_str().len() < 90, "the temporary folder of the run is too long for the path of a socket: {}", dir.display());
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// What a Secret Service that is ready answers; the tests of the keyring and of the command change one answer of it.
pub(crate) const SESSION: &str = "/org/freedesktop/secrets/session/s7";
pub(crate) const COLLECTION: &str = "/org/freedesktop/secrets/collection/login";
pub(crate) const ITEM: &str = "/org/freedesktop/secrets/collection/login/i3";

/// The answers of a bus with a Secret Service whose default keyring is open and holds one item, with the secret `secret`.
pub(crate) fn service(call: &Call, secret: &[u8]) -> Vec<u8> {
    match call.member.as_str() {
        "Hello" => returned(call.serial, "s", Bytes::new().text(":1.7")),
        "OpenSession" => returned(call.serial, "vo", Bytes::new().sig("s").text("").text(SESSION)),
        "ReadAlias" => returned(call.serial, "o", Bytes::new().text(COLLECTION)),
        "Get" => returned(call.serial, "v", Bytes::new().sig("b").u32(0)),
        "SearchItems" => returned(call.serial, "ao", Bytes::new().u32(4 + ITEM.len() as u32 + 1).text(ITEM)),
        "SetSecret" => returned(call.serial, "", Bytes::new()),
        "CreateItem" => returned(call.serial, "oo", Bytes::new().text(&format!("{COLLECTION}/i4")).text("/")),
        "GetSecret" => returned(
            call.serial,
            "(oayays)",
            Bytes::new().text(SESSION).u32(0).u32(secret.len() as u32).raw(secret).text("text/plain"),
        ),
        "Delete" => returned(call.serial, "o", Bytes::new().text("/")),
        other => failed(call.serial, &format!("org.freedesktop.DBus.Error.UnknownMethod.{other}")),
    }
}

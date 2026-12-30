//! A minimal D-Bus client over a Unix socket (EXTERNAL authentication, little-endian messages):
//! just enough to talk to a Secret Service. It has no dependency and no background thread.

use std::io::{Read, Write};
use lico_os::linux::net::SocketAddrExt;
use lico_os::unix::net::{SocketAddr, UnixStream};
use std::time::Duration;

extern "C" {
    fn getuid() -> u32;
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Byte(u8),
    Bool(bool),
    U32(u32),
    U64(u64),
    Str(String),
    Path(String),
    Sig(String),
    Variant(Box<Value>),
    Array(String, Vec<Value>), // element signature, elements
    Struct(Vec<Value>),
    DictEntry(Box<Value>, Box<Value>),
}

impl Value {
    pub fn sig(&self) -> String {
        match self {
            Value::Byte(_) => "y".into(),
            Value::Bool(_) => "b".into(),
            Value::U32(_) => "u".into(),
            Value::U64(_) => "t".into(),
            Value::Str(_) => "s".into(),
            Value::Path(_) => "o".into(),
            Value::Sig(_) => "g".into(),
            Value::Variant(_) => "v".into(),
            Value::Array(element, _) => format!("a{element}"),
            Value::Struct(items) => format!("({})", items.iter().map(Value::sig).collect::<String>()),
            Value::DictEntry(k, v) => format!("{{{}{}}}", k.sig(), v.sig()),
        }
    }

    pub fn string(&self) -> Option<&str> {
        match self {
            Value::Str(s) | Value::Path(s) => Some(s),
            _ => None,
        }
    }

    pub fn items(&self) -> Option<&[Value]> {
        match self {
            Value::Struct(items) | Value::Array(_, items) => Some(items),
            _ => None,
        }
    }

    pub fn bytes(&self) -> Option<Vec<u8>> {
        match self {
            Value::Array(_, items) => items.iter().map(|v| if let Value::Byte(b) = v { Some(*b) } else { None }).collect(),
            _ => None,
        }
    }
}

pub fn byte_array(bytes: &[u8]) -> Value {
    Value::Array("y".into(), bytes.iter().map(|b| Value::Byte(*b)).collect())
}

fn alignment(first: char) -> usize {
    match first {
        'y' | 'g' | 'v' => 1,
        'b' | 'u' | 's' | 'o' | 'a' => 4,
        _ => 8, // structs, dictionary entries and the long numbers
    }
}

fn pad(buf: &mut Vec<u8>, to: usize) {
    while buf.len() % to != 0 {
        buf.push(0);
    }
}

pub(crate) fn marshal(buf: &mut Vec<u8>, value: &Value) {
    match value {
        Value::Byte(b) => buf.push(*b),
        Value::Bool(b) => {
            pad(buf, 4);
            buf.extend_from_slice(&(*b as u32).to_le_bytes());
        }
        Value::U32(n) => {
            pad(buf, 4);
            buf.extend_from_slice(&n.to_le_bytes());
        }
        Value::U64(n) => {
            pad(buf, 8);
            buf.extend_from_slice(&n.to_le_bytes());
        }
        Value::Str(s) | Value::Path(s) => {
            pad(buf, 4);
            buf.extend_from_slice(&(s.len() as u32).to_le_bytes());
            buf.extend_from_slice(s.as_bytes());
            buf.push(0);
        }
        Value::Sig(s) => {
            buf.push(s.len() as u8);
            buf.extend_from_slice(s.as_bytes());
            buf.push(0);
        }
        Value::Variant(inner) => {
            marshal(buf, &Value::Sig(inner.sig()));
            marshal(buf, inner);
        }
        Value::Array(element, items) => {
            pad(buf, 4);
            let at = buf.len();
            buf.extend_from_slice(&[0; 4]);
            pad(buf, alignment(element.chars().next().unwrap_or('y')));
            let start = buf.len();
            for item in items {
                marshal(buf, item);
            }
            let length = (buf.len() - start) as u32;
            buf[at..at + 4].copy_from_slice(&length.to_le_bytes());
        }
        Value::Struct(items) => {
            pad(buf, 8);
            for item in items {
                marshal(buf, item);
            }
        }
        Value::DictEntry(k, v) => {
            pad(buf, 8);
            marshal(buf, k);
            marshal(buf, v);
        }
    }
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    depth: usize,
}

impl Reader<'_> {
    fn align(&mut self, to: usize) {
        while self.pos % to != 0 {
            self.pos += 1;
        }
    }

    fn take(&mut self, n: usize) -> Result<&[u8], Error> {
        let end = self.pos.checked_add(n).filter(|e| *e <= self.data.len()).ok_or(Error::Protocol("short message"))?;
        let out = &self.data[self.pos..end];
        self.pos = end;
        Ok(out)
    }

    fn u32(&mut self) -> Result<u32, Error> {
        self.align(4);
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn string(&mut self) -> Result<String, Error> {
        let n = self.u32()? as usize;
        let text = String::from_utf8(self.take(n)?.to_vec()).map_err(|_| Error::Protocol("string is not UTF-8"))?;
        self.take(1)?;
        Ok(text)
    }

    fn signature(&mut self) -> Result<String, Error> {
        let n = self.take(1)?[0] as usize;
        let text = String::from_utf8(self.take(n)?.to_vec()).map_err(|_| Error::Protocol("signature is not UTF-8"))?;
        self.take(1)?;
        Ok(text)
    }

    /// Read one complete type from `sig` starting at `*at`.
    fn value(&mut self, sig: &[u8], at: &mut usize) -> Result<Value, Error> {
        self.depth += 1;
        let parsed = if self.depth > MAX_DEPTH { Err(Error::Protocol("nested too deeply")) } else { self.value_inner(sig, at) };
        self.depth -= 1;
        parsed
    }

    fn value_inner(&mut self, sig: &[u8], at: &mut usize) -> Result<Value, Error> {
        let c = *sig.get(*at).ok_or(Error::Protocol("bad signature"))? as char;
        *at += 1;
        Ok(match c {
            'y' => Value::Byte(self.take(1)?[0]),
            'b' => Value::Bool(self.u32()? != 0),
            'u' => Value::U32(self.u32()?),
            't' => {
                self.align(8);
                Value::U64(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
            }
            's' => Value::Str(self.string()?),
            'o' => Value::Path(self.string()?),
            'g' => Value::Sig(self.signature()?),
            'v' => {
                let inner = self.signature()?;
                let mut i = 0;
                Value::Variant(Box::new(self.value(inner.as_bytes(), &mut i)?))
            }
            'a' => {
                let start_of_element = *at;
                let end_of_element = complete_type_end(sig, start_of_element)?;
                let element = String::from_utf8_lossy(&sig[start_of_element..end_of_element]).to_string();
                *at = end_of_element;
                let length = self.u32()? as usize;
                self.align(alignment(element.chars().next().unwrap_or('y')));
                let end = self.pos + length;
                if end > self.data.len() || length > MAX_MESSAGE {
                    return Err(Error::Protocol("array too long"));
                }
                let mut items = Vec::new();
                while self.pos < end {
                    let mut i = 0;
                    items.push(self.value(element.as_bytes(), &mut i)?);
                }
                Value::Array(element, items)
            }
            '(' => {
                self.align(8);
                let mut items = Vec::new();
                while sig.get(*at) != Some(&b')') {
                    items.push(self.value(sig, at)?);
                }
                *at += 1;
                if items.is_empty() {
                    return Err(Error::Protocol("empty struct")); // the wire has none, and an array of them would be read without end
                }
                Value::Struct(items)
            }
            '{' => {
                self.align(8);
                let k = self.value(sig, at)?;
                let v = self.value(sig, at)?;
                if sig.get(*at) != Some(&b'}') {
                    return Err(Error::Protocol("bad dictionary entry"));
                }
                *at += 1;
                Value::DictEntry(Box::new(k), Box::new(v))
            }
            _ => return Err(Error::Protocol("unsupported type")),
        })
    }
}

fn complete_type_end(sig: &[u8], start: usize) -> Result<usize, Error> {
    let first = *sig.get(start).ok_or(Error::Protocol("bad signature"))?;
    match first {
        b'a' => complete_type_end(sig, start + 1),
        b'(' | b'{' => {
            let (open, close) = if first == b'(' { (b'(', b')') } else { (b'{', b'}') };
            let mut depth = 0;
            for (i, c) in sig.iter().enumerate().skip(start) {
                if *c == open {
                    depth += 1;
                } else if *c == close {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(i + 1);
                    }
                }
            }
            Err(Error::Protocol("unbalanced signature"))
        }
        _ => Ok(start + 1),
    }
}

const MAX_MESSAGE: usize = 1 << 20;
const MAX_DEPTH: usize = 16; // a hostile peer cannot overflow the stack with nested containers
const CALL_DEADLINE: Duration = Duration::from_secs(20); // a peer that streams unrelated messages cannot hold a call forever

#[derive(Debug)]
pub enum Error {
    /// The bus could not be reached.
    NoBus,
    /// The peer answered with a D-Bus error (its name).
    Remote(String),
    Protocol(&'static str),
}

pub struct Conn {
    stream: UnixStream,
    serial: u32,
}

/// The text of an address with each `%` and two hex digits made the byte they name; anything else is itself.
fn unescape(text: &str) -> String {
    let mut out = Vec::new();
    let mut rest = text.as_bytes();
    while let Some((first, tail)) = rest.split_first() {
        let named = if *first == b'%' { tail.get(..2).and_then(|hex| std::str::from_utf8(hex).ok()).and_then(|hex| u8::from_str_radix(hex, 16).ok()) } else { None };
        match named {
            Some(byte) => {
                out.push(byte);
                rest = &tail[2..];
            }
            None => {
                out.push(*first);
                rest = tail;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn connect_address(address: &str) -> Option<UnixStream> {
    for candidate in address.split(';') {
        let Some(options) = candidate.strip_prefix("unix:") else { continue };
        for option in options.split(',') {
            if let Some(path) = option.strip_prefix("path=") {
                if let Ok(stream) = UnixStream::connect(unescape(path)) {
                    return Some(stream);
                }
            } else if let Some(name) = option.strip_prefix("abstract=") {
                if let Ok(addr) = SocketAddr::from_abstract_name(unescape(name).as_bytes()) {
                    if let Ok(stream) = UnixStream::connect_addr(&addr) {
                        return Some(stream);
                    }
                }
            }
        }
    }
    None
}

/// The stream of the session bus: the address the environment names, or else the socket `bus` of the runtime folder. An empty value names nothing,
/// and an address that leads nowhere is not replaced by the runtime folder.
fn session_stream(address: Option<String>, runtime_dir: Option<String>) -> Option<UnixStream> {
    match address {
        Some(address) if !address.is_empty() => connect_address(&address),
        _ => {
            let dir = runtime_dir?;
            if dir.is_empty() {
                return None;
            }
            UnixStream::connect(format!("{dir}/bus")).ok()
        }
    }
}

/// The bus's answer to the authentication: one line. A read that a signal interrupted says nothing of the bus (the connection has a time limit, and the system does
/// not go on with such a read by itself: a process that was stopped and went on gets `Interrupted`, and so does a thread woken for the end of a child of the
/// process), so it is read again; before 0.0.2 it was read as no bus at all.
pub(crate) fn answer_line(from: &mut impl Read) -> Result<Vec<u8>, Error> {
    let mut line = Vec::new();
    let mut byte = [0u8; 1];
    while !line.ends_with(b"\r\n") {
        if line.len() > 256 {
            return Err(Error::NoBus);
        }
        match from.read(&mut byte) {
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Ok(0) | Err(_) => return Err(Error::NoBus),
            Ok(_) => line.push(byte[0]),
        }
    }
    Ok(line)
}

impl Conn {
    /// Connect to the session bus named by `DBUS_SESSION_BUS_ADDRESS`, or else `$XDG_RUNTIME_DIR/bus`.
    pub fn session() -> Result<Conn, Error> {
        Conn::over(session_stream(std::env::var("DBUS_SESSION_BUS_ADDRESS").ok(), std::env::var("XDG_RUNTIME_DIR").ok()).ok_or(Error::NoBus)?)
    }

    /// The connection over a stream to a bus: its time limits, the authentication and the greeting.
    pub(crate) fn over(stream: UnixStream) -> Result<Conn, Error> {
        stream.set_read_timeout(Some(Duration::from_secs(10))).map_err(|_| Error::NoBus)?;
        stream.set_write_timeout(Some(Duration::from_secs(10))).map_err(|_| Error::NoBus)?;
        let mut conn = Conn { stream, serial: 0 };
        conn.authenticate()?;
        conn.call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "Hello", &[])?;
        Ok(conn)
    }

    fn authenticate(&mut self) -> Result<(), Error> {
        let uid = unsafe { getuid() }.to_string();
        let hex: String = uid.bytes().map(|b| format!("{b:02x}")).collect();
        self.stream.write_all(format!("\0AUTH EXTERNAL {hex}\r\n").as_bytes()).map_err(|_| Error::NoBus)?;
        let line = answer_line(&mut self.stream)?;
        if !line.starts_with(b"OK") {
            return Err(Error::Protocol("the bus refused the authentication"));
        }
        self.stream.write_all(b"BEGIN\r\n").map_err(|_| Error::NoBus)
    }

    /// Call a method and return the values of its reply.
    pub fn call(&mut self, destination: &str, path: &str, interface: &str, member: &str, body: &[Value]) -> Result<Vec<Value>, Error> {
        let (sig, mut payload) = written(body);
        let (sig, mut reply) = self.exchange([destination, path, interface, member], &sig, &mut payload)?;
        let values = values(&sig, &reply);
        wipe(&mut reply);
        values
    }

    /// Call the method `to` (destination, path, interface, member) with values that are written already, and return those of its reply as they came: their signature and their bytes.
    /// The bytes that are sent are overwritten here; the ones returned are the caller's to overwrite.
    pub(crate) fn exchange(&mut self, to: [&str; 4], sig: &str, payload: &mut [u8]) -> Result<(String, Vec<u8>), Error> {
        self.serial += 1;
        let serial = self.serial;
        let [destination, path, interface, member] = to;
        let mut fields = vec![field(1, Value::Path(path.into())), field(2, Value::Str(interface.into())), field(3, Value::Str(member.into())), field(6, Value::Str(destination.into()))];
        if !sig.is_empty() {
            fields.push(field(8, Value::Sig(sig.into())));
        }
        let mut message = message(1, serial, fields, payload);
        let sent = self.stream.write_all(&message);
        wipe(payload); // the payload may hold a secret
        wipe(&mut message);
        sent.map_err(|_| Error::NoBus)?;
        let deadline = std::time::Instant::now() + CALL_DEADLINE;
        loop {
            if std::time::Instant::now() > deadline {
                return Err(Error::NoBus);
            }
            let mut msg = read_message(&mut self.stream)?;
            if msg.reply_serial != Some(serial) || (msg.kind != 2 && msg.kind != 3) {
                continue; // a signal or a message for someone else
            }
            if msg.kind == 3 {
                wipe(&mut msg.body);
                return Err(Error::Remote(msg.error_name.unwrap_or_default()));
            }
            return Ok((msg.signature.unwrap_or_default(), msg.body));
        }
    }
}

/// One field of the head of a message.
pub(crate) fn field(code: u8, value: Value) -> Value {
    Value::Struct(vec![Value::Byte(code), Value::Variant(Box::new(value))])
}

/// The signature and the bytes of the values of a message.
pub(crate) fn written(body: &[Value]) -> (String, Vec<u8>) {
    let mut payload = Vec::new();
    for value in body {
        marshal(&mut payload, value);
    }
    (body.iter().map(Value::sig).collect(), payload)
}

/// The values that the bytes `body` of a message hold, by their signature.
pub(crate) fn values(sig: &str, body: &[u8]) -> Result<Vec<Value>, Error> {
    let mut reader = Reader { data: body, pos: 0, depth: 0 };
    let (mut values, mut at) = (Vec::new(), 0);
    while at < sig.len() {
        values.push(reader.value(sig.as_bytes(), &mut at)?);
    }
    Ok(values)
}

/// A whole message: its kind (1 a call, 2 an answer, 3 an error), its number, the fields of its head and the bytes of its values.
pub(crate) fn message(kind: u8, serial: u32, fields: Vec<Value>, payload: &[u8]) -> Vec<u8> {
    let mut message = vec![b'l', kind, 0, 1];
    message.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    message.extend_from_slice(&serial.to_le_bytes());
    marshal(&mut message, &Value::Array("(yv)".into(), fields));
    pad(&mut message, 8);
    message.extend_from_slice(payload);
    message
}

/// The next message of a stream.
pub(crate) fn read_message(stream: &mut UnixStream) -> Result<RawMessage, Error> {
    let mut fixed = [0u8; 16];
    stream.read_exact(&mut fixed).map_err(|_| Error::NoBus)?;
    if fixed[0] != b'l' {
        return Err(Error::Protocol("unsupported byte order"));
    }
    let body_len = u32::from_le_bytes(fixed[4..8].try_into().unwrap()) as usize;
    let fields_len = u32::from_le_bytes(fixed[12..16].try_into().unwrap()) as usize;
    if body_len > MAX_MESSAGE || fields_len > MAX_MESSAGE {
        return Err(Error::Protocol("message too large"));
    }
    let header_end = (16 + fields_len + 7) / 8 * 8;
    let mut rest = vec![0u8; header_end - 16 + body_len];
    stream.read_exact(&mut rest).map_err(|_| Error::NoBus)?;
    let mut whole = fixed.to_vec();
    whole.extend_from_slice(&rest);
    let mut reader = Reader { data: &whole, pos: 16, depth: 0 };
    let (mut reply_serial, mut error_name, mut signature, mut to) = (None, None, None, [const { String::new() }; 4]);
    while reader.pos < 16 + fields_len {
        reader.align(8);
        let code = reader.take(1)?[0];
        let inner = reader.signature()?;
        let mut i = 0;
        let value = reader.value(inner.as_bytes(), &mut i)?;
        match (code, value) {
            (5, Value::U32(n)) => reply_serial = Some(n),
            (4, Value::Str(s)) => error_name = Some(s),
            (8, Value::Sig(s)) => signature = Some(s),
            (6, Value::Str(s)) => to[0] = s,
            (1, Value::Path(s)) => to[1] = s,
            (2, Value::Str(s)) => to[2] = s,
            (3, Value::Str(s)) => to[3] = s,
            _ => {}
        }
    }
    let body = whole[header_end..].to_vec();
    wipe(&mut whole);
    Ok(RawMessage { kind: fixed[1], silent: fixed[2] & 1 == 1, serial: u32::from_le_bytes(fixed[8..12].try_into().unwrap()), to, reply_serial, error_name, signature, body })
}

pub(crate) struct RawMessage {
    pub(crate) kind: u8,
    /// The sender of a call wants no answer.
    pub(crate) silent: bool,
    pub(crate) serial: u32,
    /// Where a call goes: destination, path, interface, member (empty when the head does not say).
    pub(crate) to: [String; 4],
    reply_serial: Option<u32>,
    error_name: Option<String>,
    pub(crate) signature: Option<String>,
    pub(crate) body: Vec<u8>,
}

/// Overwrite a buffer that may have held a secret (best effort; the compiler may not elide it).
pub fn wipe(buf: &mut [u8]) {
    for byte in buf.iter_mut() {
        unsafe { std::ptr::write_volatile(byte, 0) };
    }
}

#[cfg(test)]
#[path = "../../../tests/components/creds/unit/dbus_tests.rs"]
mod tests;

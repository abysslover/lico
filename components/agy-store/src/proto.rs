//! The little of protobuf the steps of an `agy` conversation need (`M25-P26`): to find one field by its path of field numbers, for the words a person and the program said. Nothing else of
//! a step is read. The wire format is the documented one: a key (field number and wire type) then a varint, 8 bytes, a length and that many bytes, or 4 bytes; the old group types are
//! not accepted, a length that runs past the data ends the search with nothing, and a path is never followed deeper than `MAX_PATH`.

/// A protobuf varint: seven bits at a time, the least significant group first (SQLite's own varint, in `sqlite.rs`, is the other way round).
fn varint(b: &[u8], at: &mut usize) -> Option<u64> {
    let mut n: u64 = 0;
    for shift in (0..70).step_by(7) {
        let x = *b.get(*at)?;
        *at += 1;
        if shift == 63 && x > 1 {
            return None; // more than 64 bits
        }
        n |= u64::from(x & 0x7F) << shift;
        if x & 0x80 == 0 {
            return Some(n);
        }
    }
    None
}

const MAX_PATH: usize = 6;

/// The value of the first field with a number in a message: a varint, or the bytes of a length-delimited field.
#[derive(Clone, Copy)]
enum Value<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
}

fn field(buf: &[u8], number: u64) -> Option<Value<'_>> {
    let mut at = 0usize;
    while at < buf.len() {
        let key = varint(buf, &mut at)?;
        let (n, wire) = (key >> 3, key & 7);
        if n == 0 {
            return None;
        }
        let value = match wire {
            0 => Some(Value::Varint(varint(buf, &mut at)?)),
            1 => {
                at = at.checked_add(8).filter(|e| *e <= buf.len())?;
                None
            }
            5 => {
                at = at.checked_add(4).filter(|e| *e <= buf.len())?;
                None
            }
            2 => {
                let len = usize::try_from(varint(buf, &mut at)?).ok()?;
                let end = at.checked_add(len).filter(|e| *e <= buf.len())?;
                let bytes = &buf[at..end];
                at = end;
                Some(Value::Bytes(bytes))
            }
            _ => return None,
        };
        if n == number {
            if let Some(v) = value {
                return Some(v);
            }
        }
    }
    None
}

fn at_path<'a>(buf: &'a [u8], path: &[u64]) -> Option<Value<'a>> {
    if path.is_empty() || path.len() > MAX_PATH {
        return None;
    }
    let mut cur = buf;
    for (i, n) in path.iter().enumerate() {
        match field(cur, *n)? {
            Value::Bytes(b) if i + 1 == path.len() => return Some(Value::Bytes(b)),
            Value::Bytes(b) => cur = b,
            v @ Value::Varint(_) if i + 1 == path.len() => return Some(v),
            Value::Varint(_) => return None,
        }
    }
    None
}

/// The bytes of the length-delimited field at a path (`19.3.1`: field 19, in it field 3, in it field 1).
pub fn bytes_at<'a>(buf: &'a [u8], path: &[u64]) -> Option<&'a [u8]> {
    match at_path(buf, path)? {
        Value::Bytes(b) => Some(b),
        Value::Varint(_) => None,
    }
}

/// The number of the varint field at a path.
pub fn number_at(buf: &[u8], path: &[u64]) -> Option<u64> {
    match at_path(buf, path)? {
        Value::Varint(n) => Some(n),
        Value::Bytes(_) => None,
    }
}

/// The type of a step as the table says it: the words of the person.
pub const USER: i64 = 14;
/// The words of the program to the person.
pub const AGENT: i64 = 15;

/// What a step said, when it said something a person reads: whether it was the person, the time in seconds (0 when the step has none) and the text. A step of another type (a tool, a
/// plan, a change of state) says nothing here, and a text that is not UTF-8 or is empty says nothing.
pub fn said(step_type: i64, payload: &[u8]) -> Option<(bool, i64, &str)> {
    let (user, paths): (bool, &[&[u64]]) = match step_type {
        USER => (true, &[&[19, 2], &[19, 3, 1]]), // all that was said (a prompt of several blocks has a part for each of them: the first part alone is not what was said), else the first part
        AGENT => (false, &[&[20, 8], &[20, 1]]), // the answer as the program renders it, else the plain text
        _ => return None,
    };
    let text = paths.iter().find_map(|p| {
        let text = bytes_at(payload, p).and_then(|b| std::str::from_utf8(b).ok())?;
        Some(if user { without_note(text) } else { text }).filter(|t| !t.trim().is_empty())
    })?;
    let at = number_at(payload, &[5, 1, 1]).and_then(|n| i64::try_from(n).ok()).unwrap_or(0);
    Some((user, at, text))
}

/// The words of the person without the note of the host: `agy` keeps a block of embedded context inside the words of the person, as `Content of <address>:` and a line break, the text of the block
/// and a line break. The note of the host (M25-P39) is one line, so what follows its line is what the person said; a note that is the whole text leaves nothing said.
fn without_note(text: &str) -> &str {
    match text.strip_prefix(super::NOTE_HEADER) {
        Some(rest) => rest.split_once('\n').map_or("", |(_note, words)| words),
        None => text,
    }
}

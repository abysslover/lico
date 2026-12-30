//! The lines a program writes, read as a stream with a bound on what is kept.
//!
//! A provider line is JSON and can be very long: a tool result that holds a screenshot is the same picture twice, a few hundred KiB each.
//! A line that fits the limit comes back byte for byte. When a string would take the line over the limit, that string is cut to its first
//! `HEAD` bytes and the number of bytes left out, written as `"<head>\u0001<omitted>"`: the line stays JSON, every other field is read as
//! before and the reader never holds more than the limit and one string in flight. A line that cannot be kept even so comes back as
//! `Over` with its size, so a caller can say that it was there. `plain` is the older reader for a program that writes plain text.

use lico_util::size::size_text;
use serde_json::Value;
use std::borrow::Cow;
use std::io::{BufRead, BufReader, Read};

/// Between what is kept of a cut string and the number of bytes that were left out.
pub const CUT: char = '\u{1}';
/// What stays of a cut string, and the length of the longest string that is never cut.
pub const HEAD: usize = 4096;

pub enum Next {
    /// A line, without its line end: `kept` is what is held (a cut string is a head and a mark), `bytes` the length it had.
    Whole { kept: Vec<u8>, bytes: usize },
    /// A line that could not be held, with its length.
    Over { bytes: usize },
    /// The stream ended inside a line: what was held of it (a cut string is closed, a line that is cut short stays cut short).
    Unended { kept: Vec<u8> },
    End,
}

pub enum Line {
    Text { text: String, bytes: usize },
    /// A line that was too long to hold even with its long strings cut, or is not UTF-8 text.
    Skipped { bytes: usize },
}

/// The record of a line that was not held: `[line 3.0 MiB omitted]`.
pub fn omitted_line(bytes: usize) -> String {
    format!("[line {} omitted]", size_text(bytes))
}

/// A cut string as the head that stayed and the number of bytes that were left out.
pub fn cut_info(text: &str) -> Option<(&str, usize)> {
    let at = text.rfind(CUT)?;
    let digits = &text[at + 1..];
    (!digits.is_empty() && digits.len() < 19 && digits.bytes().all(|b| b.is_ascii_digit())).then(|| (&text[..at], digits.parse().unwrap_or(0)))
}

/// A string as the part to show and, when the reader cut it, the note that says how much was left out: `[296.0 KiB omitted]`, one wording for all strings.
pub fn split_cut(text: &str) -> (&str, Option<String>) {
    match cut_info(text) {
        Some((head, omitted)) => (head, Some(format!("[{} omitted]", size_text(omitted)))),
        None => (text, None),
    }
}

/// The record lines of `prefix` and `text`: one, and for a text the reader cut the note as a second, so that the clip of a record cannot take it.
pub fn with_note(prefix: &str, text: &str) -> Vec<String> {
    let (text, note) = split_cut(text);
    std::iter::once(format!("{prefix}{text}")).chain(note).collect()
}

/// A string to read line by line: a cut one is its head and then the note on a line of its own (a record line is clipped, so the note must not share the line of a long head).
pub fn shown(text: &str) -> Cow<'_, str> {
    match split_cut(text) {
        (head, Some(note)) => Cow::Owned(format!("{head}\n{note}")),
        (_, None) => Cow::Borrowed(text),
    }
}

/// Whether any string of `value`, a key too, was cut.
pub fn has_cut(value: &Value) -> bool {
    match value {
        Value::String(text) => cut_info(text).is_some(),
        Value::Array(items) => items.iter().any(has_cut),
        Value::Object(map) => map.iter().any(|(key, item)| cut_info(key).is_some() || has_cut(item)),
        _ => false,
    }
}

/// The size of the picture of an image block with base64 data, and whether its data was cut: the one rule for it, in the record of the host and in the record file.
pub fn image_size(block: &Value) -> Option<(usize, bool)> {
    let data = block.pointer("/source/data").and_then(Value::as_str)?;
    if block.pointer("/source/type").and_then(Value::as_str) != Some("base64") {
        return None;
    }
    let (chars, cut) = match cut_info(data) {
        Some((head, omitted)) => (head.len() + omitted, true),
        None => (data.len(), false),
    };
    Some((chars / 4 * 3, cut))
}

/// `[image 225.0 KiB]`, or `[image 225.0 KiB omitted]` when its data was cut, or `[image]` when the block says nothing about its size.
pub fn image_line(block: &Value) -> String {
    match image_size(block) {
        Some((bytes, true)) => format!("[image {} omitted]", size_text(bytes)),
        Some((bytes, false)) => format!("[image {}]", size_text(bytes)),
        None => "[image]".to_string(),
    }
}

struct Str {
    start: usize,        // where its opening quote is in what is kept
    raw: usize,          // bytes written so far, between the quotes
    escape: bool,        // the last byte was a backslash
    head: Option<usize>, // the bytes of it that stayed, once it is cut: later bytes are counted and not kept
}

/// The string that was finished and is the longest so far: the first to be cut when a later string does not help.
struct Big {
    start: usize,
    end: usize, // where its closing quote is in what is kept
}

/// How many bytes of the string `bytes` (the part after its opening quote) to keep as its head: whole characters and whole escapes, at most `max`,
/// and not ending after the first half of an escaped surrogate pair.
fn safe_head(bytes: &[u8], max: usize) -> usize {
    let (mut at, mut last, mut high) = (0, 0, false);
    while at < bytes.len() {
        let n = match bytes[at] {
            b'\\' if bytes.get(at + 1) == Some(&b'u') => 6,
            b'\\' => 2,
            b if b >= 0xF0 => 4,
            b if b >= 0xE0 => 3,
            b if b >= 0xC0 => 2,
            _ => 1,
        };
        if at + n > max.min(bytes.len()) {
            break;
        }
        high = n == 6 && std::str::from_utf8(&bytes[at + 2..at + 6]).ok().and_then(|h| u16::from_str_radix(h, 16).ok()).is_some_and(|c| (0xD800..0xDC00).contains(&c));
        last = at;
        at += n;
    }
    if high { last } else { at }
}

fn mark(omitted: usize) -> Vec<u8> {
    format!("\\u0001{omitted}").into_bytes()
}

/// Makes room in `kept` by cutting the string in flight, and then the longest finished one; true when it is within `limit`, not counting the `marks` of cut strings.
fn make_room(kept: &mut Vec<u8>, string: &mut Option<Str>, big: &mut Option<Big>, marks: &mut usize, limit: usize) -> bool {
    if let Some(s) = string.as_mut().filter(|s| s.head.is_none() && s.raw > HEAD) {
        let head = safe_head(&kept[s.start + 1..], HEAD);
        kept.truncate(s.start + 1 + head);
        s.head = Some(head);
    }
    if kept.len() > limit + *marks {
        if let Some(b) = big.take() {
            let head = safe_head(&kept[b.start + 1..b.end], HEAD);
            let (from, left_out) = (b.start + 1 + head, b.end - (b.start + 1 + head));
            let mark = mark(left_out);
            kept.splice(from..b.end, mark.iter().copied());
            *marks += mark.len();
            if let Some(s) = string.as_mut() {
                s.start = s.start + mark.len() - left_out; // the string in flight comes after it
            }
        }
    }
    kept.len() <= limit + *marks
}

/// A cut string that the line ended inside is closed, so that what was kept shows how long it was.
fn closed(mut kept: Vec<u8>, string: Option<Str>) -> Vec<u8> {
    if let Some(Str { head: Some(head), raw, .. }) = string {
        kept.extend(mark(raw - head));
        kept.push(b'"');
    }
    kept
}

/// The next line of `reader`, holding at most `limit` bytes of it (and one more string being read).
pub fn read_line(reader: &mut impl BufRead, limit: usize) -> std::io::Result<Next> {
    let mut kept: Vec<u8> = Vec::new();
    let (mut total, mut over, mut any) = (0usize, false, false);
    let mut string: Option<Str> = None;
    let mut big: Option<Big> = None;
    let mut marks = 0usize; // bytes of `kept` that are marks of cut strings: they are not held against the limit, and there are at most limit / HEAD of them
    loop {
        let chunk = reader.fill_buf()?;
        if chunk.is_empty() {
            return Ok(match (any, over) {
                (false, _) => Next::End,
                (true, true) => Next::Over { bytes: total },
                (true, false) => Next::Unended { kept: closed(kept, string) },
            });
        }
        any = true;
        let chunk_len = chunk.len();
        let (mut at, mut line_end) = (0, None);
        while at < chunk.len() {
            let rest = &chunk[at..];
            // a long run of bytes that are not kept is passed over at once
            let run = if over {
                Some(rest.iter().position(|&b| b == b'\n').unwrap_or(rest.len()))
            } else {
                match &string {
                    Some(s) if s.head.is_some() && !s.escape => Some(rest.iter().position(|&b| b == b'"' || b == b'\\' || b == b'\n').unwrap_or(rest.len())),
                    _ => None,
                }
            };
            if let Some(n) = run.filter(|&n| n > 0) {
                total += n;
                if let Some(s) = string.as_mut().filter(|_| !over) {
                    s.raw += n;
                }
                at += n;
                continue;
            }
            let b = chunk[at];
            at += 1;
            if b == b'\n' {
                line_end = Some(at);
                break;
            }
            total += 1;
            if over {
                continue;
            }
            match string.as_mut() {
                None => {
                    kept.push(b);
                    if b == b'"' {
                        string = Some(Str { start: kept.len() - 1, raw: 0, escape: false, head: None });
                    }
                }
                Some(s) if s.escape => {
                    s.escape = false;
                    s.raw += 1;
                    if s.head.is_none() {
                        kept.push(b);
                    }
                }
                Some(s) if b == b'"' => {
                    match s.head {
                        Some(head) => {
                            let mark = mark(s.raw - head);
                            marks += mark.len();
                            kept.extend(mark);
                        }
                        None if s.raw > HEAD && big.as_ref().map_or(true, |g| g.end - g.start < s.raw + 1) => big = Some(Big { start: s.start, end: kept.len() }),
                        None => {}
                    }
                    kept.push(b);
                    string = None;
                }
                Some(s) => {
                    s.escape = b == b'\\';
                    s.raw += 1;
                    if s.head.is_none() {
                        kept.push(b);
                    }
                }
            }
            if kept.len() > limit + marks && !make_room(&mut kept, &mut string, &mut big, &mut marks, limit) {
                (over, kept, string, big) = (true, Vec::new(), None, None);
            }
        }
        reader.consume(line_end.unwrap_or(chunk_len));
        if line_end.is_some() {
            if over {
                return Ok(Next::Over { bytes: total });
            }
            return Ok(Next::Whole { kept: closed(kept, string), bytes: total });
        }
    }
}

pub fn lines<R: Read>(stream: R, limit: usize) -> impl Iterator<Item = Line> {
    let mut reader = BufReader::with_capacity(64 * 1024, stream);
    std::iter::from_fn(move || match read_line(&mut reader, limit) {
        Ok(Next::Whole { kept, bytes }) => Some(match String::from_utf8(kept) {
            Ok(text) => Line::Text { text, bytes },
            Err(_) => Line::Skipped { bytes },
        }),
        Ok(Next::Over { bytes }) => Some(Line::Skipped { bytes }),
        _ => None, // the stream ended; a last line with no line end is not a line
    })
}

/// Lines of a program's output with a length limit: a longer line is dropped whole, so a program that never ends a line cannot grow the host.
pub fn plain(stream: std::process::ChildStdout, limit: usize) -> impl Iterator<Item = String> {
    let mut reader = BufReader::new(stream);
    std::iter::from_fn(move || loop {
        let mut buf = Vec::new();
        let n = reader.by_ref().take(limit as u64).read_until(b'\n', &mut buf).ok()?;
        if n == 0 {
            return None;
        }
        if buf.last() != Some(&b'\n') {
            // too long without a newline: skip to the end of this line
            let mut skip = Vec::new();
            loop {
                skip.clear();
                match reader.by_ref().take(limit as u64).read_until(b'\n', &mut skip) {
                    Ok(0) | Err(_) => return None,
                    Ok(_) if skip.last() == Some(&b'\n') => break,
                    Ok(_) => continue,
                }
            }
            continue;
        }
        buf.pop();
        if let Ok(text) = String::from_utf8(buf) {
            return Some(text);
        }
    })
}

#[cfg(test)]
#[path = "../../../tests/components/text/unit/lines__tests.rs"]
mod tests;

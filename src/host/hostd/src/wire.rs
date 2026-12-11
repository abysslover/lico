//! What the wire and the person's words are made of, as a leaf of the host (M28-P07d): the readers of a field of a request, the checks of a request id, of a text sent to an agent
//! and of an account label, the test of a text that shows nothing, and the check that a socket's peer is the owner. These lived in `ipc` and `folders`, which the lower modules
//! named for them; nothing here names another module of the host, so the lower modules no longer name the top.

use serde_json::{Map, Value};
use std::os::unix::net::UnixStream;

#[repr(C)]
struct Ucred {
    pid: i32,
    uid: u32,
    gid: u32,
}

extern "C" {
    fn getsockopt(fd: i32, level: i32, name: i32, value: *mut Ucred, len: *mut u32) -> i32;
    fn getuid() -> u32;
}

pub fn peer_is_owner(stream: &UnixStream) -> bool {
    use std::os::fd::AsRawFd;
    let mut cred = Ucred { pid: 0, uid: u32::MAX, gid: 0 };
    let mut len = std::mem::size_of::<Ucred>() as u32;
    // SOL_SOCKET = 1, SO_PEERCRED = 17 on Linux
    let rc = unsafe { getsockopt(stream.as_raw_fd(), 1, 17, &mut cred, &mut len) };
    rc == 0 && cred.uid == unsafe { getuid() }
}

pub fn int(map: &Map<String, Value>, key: &str) -> Option<i64> {
    map.get(key).and_then(Value::as_i64)
}

pub fn text<'a>(map: &'a Map<String, Value>, key: &str) -> &'a str {
    map.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// A request id is short and made of letters, digits, dash and underscore only,
/// so it can be handed to an agent without any chance of injecting a line.
pub fn valid_request_id(value: &Value) -> bool {
    matches!(value, Value::String(s) if !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
}

/// The longest text one `input` may carry, in bytes: the one limit for the window, the CLI and HTTP.
pub const MAX_INPUT_TEXT: usize = 64 * 1024;

/// Text sent to an agent: non-empty, bounded, newline and tab allowed, no other control character.
pub fn valid_text(value: &Value) -> bool {
    matches!(value, Value::String(s) if !s.is_empty() && s.len() <= MAX_INPUT_TEXT && !s.chars().any(|c| c.is_control() && c != '\n' && c != '\t'))
}

/// An account label: 1 to 40 characters, none a control character or one that draws nothing or reorders text, and not only characters that show nothing (the same rule as a name).
pub fn valid_label(value: &Value) -> bool {
    matches!(value, Value::String(s) if !s.is_empty() && s.chars().count() <= 40 && !s.chars().any(lico_util::shape::refused_char) && !shows_nothing(s))
}

/// A text with something in it that shows nothing: every character is white space or draws nothing (`leads::ignorable`: the default-ignorable
/// characters, the format characters, the marks and U+2800). A name or a label like that cannot be told from none (N1; the Python mirror is
/// `codex_mapping.shows_nothing`). A name is judged after the host trims it (white space alone is no name, which takes the name away); a label is not trimmed.
pub fn shows_nothing(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_whitespace() || lico_text::leads::ignorable(c))
}


#[cfg(test)]
#[path = "wire_tests.rs"]
mod tests;

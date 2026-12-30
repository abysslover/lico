//! What the wire and the person's words are made of, as a leaf of the host (M28-P07d): the readers of a field of a request, the checks of a request id, of a text sent to an agent
//! and of an account label, the test of a text that shows nothing, and the check that a socket's peer is the owner. These lived in `ipc` and `folders`, which the lower modules
//! named for them; nothing here names another module of the host, so the lower modules no longer name the top.

use lico_util::shape::refused_char;
use serde_json::{Map, Value};
use lico_os::unix::net::UnixStream;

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
    use lico_os::fd::AsRawFd;
    #[cfg(windows)]
    {
        lico_os::sys::peer_is_mine(stream.as_raw_fd())
    }
    #[cfg(not(windows))]
    {
        let mut cred = Ucred { pid: 0, uid: u32::MAX, gid: 0 };
        let mut len = std::mem::size_of::<Ucred>() as u32;
        // SOL_SOCKET = 1, SO_PEERCRED = 17 on Linux
        let rc = unsafe { getsockopt(stream.as_raw_fd(), 1, 17, &mut cred, &mut len) };
        same_owner(rc, cred.uid, unsafe { getuid() })
    }
}

/// The peer is the owner only when the system answered the question (`rc` 0) and named the user of this process.
fn same_owner(rc: i32, peer: u32, me: u32) -> bool {
    rc == 0 && peer == me
}

pub fn int(map: &Map<String, Value>, key: &str) -> Option<i64> {
    map.get(key).and_then(Value::as_i64)
}

pub fn text<'a>(map: &'a Map<String, Value>, key: &str) -> &'a str {
    map.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The id of a session as the registry gives it: `s` and sixteen lower-case hexadecimal digits. A path or a file name may be built from an id that passed this, and from no other.
pub fn valid_session_id(id: &str) -> bool {
    id.len() == 17 && id.starts_with('s') && id[1..].bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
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
/// characters, the format characters, the marks and U+2800). A name or a label like that cannot be told from none (N1; the mirror is
/// `tests/stage/src/reference`). A name is judged after the host trims it (white space alone is no name, which takes the name away); a label is not trimmed.
pub fn shows_nothing(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_whitespace() || lico_text::leads::ignorable(c))
}

pub const MAX_NAME: usize = 60; // characters

/// What a name may be made of, and how long: the shape a stored name is loaded by (a name stored before N1 that shows nothing stays as stored).
pub fn name_shape(text: &str) -> bool {
    text.chars().count() <= MAX_NAME && !text.chars().any(refused_char)
}

pub fn valid_name(text: &str) -> bool {
    name_shape(text) && !shows_nothing(text.trim())
}

/// Derive a short, sanitized title from the first meaningful line of a user prompt (`<= 44` characters).
pub fn derive_auto_title(text: &str) -> Option<String> {
    const LIMIT: usize = 44;
    if text.trim_start().starts_with("[from lico | ") {
        return None; // the whole text is of Lico (a hand-over, the answer of a card): the first words of the person come after it (M33-P39)
    }
    for raw in text.lines() {
        let cleaned: String = raw.chars().filter(|c| !refused_char(*c)).collect();
        let trimmed = cleaned.trim();
        if trimmed.is_empty() || lico_sayings::injected::not_a_title_line(trimmed) {
            continue;
        }
        let compact = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
        if shows_nothing(&compact) {
            continue;
        }
        let count = compact.chars().count();
        let out = if count <= LIMIT {
            compact
        } else {
            let mut head: String = compact.chars().take(LIMIT - 1).collect();
            head.push('…');
            head
        };
        if valid_name(&out) {
            return Some(out);
        }
    }
    None
}

pub const FNV_BASIS: u64 = 0xcbf2_9ce4_8422_2325;

/// FNV-1a (64 bit) of everything `source` yields, and the largest buffer held to get it (what the build id costs in memory: one piece, never the file).
pub fn fnv1a(mut source: impl std::io::Read) -> (u64, usize) {
    let mut h = FNV_BASIS;
    let mut piece = [0u8; 64 << 10];
    loop {
        match source.read(&mut piece) {
            Ok(0) => break,
            Ok(n) => {
                for b in &piece[..n] {
                    h ^= u64::from(*b);
                    h = h.wrapping_mul(0x0100_0000_01b3);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return (FNV_BASIS, piece.len()),
        }
    }
    (h, piece.len())
}

#[cfg(test)]
#[path = "../../../tests/components/core/unit/wire_tests.rs"]
mod tests;

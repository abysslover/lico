//! Pure parser for inter-session, peer-reply, call-card, and person transfer header lines.

use std::ops::Range;

/// Is `text` the header the host writes in front of another session's text, as the history records it (`>> [from session 'NAME' (ID) | 14:02 | message | 5 B]`),
/// and nothing else on the line? The look is styling of a record's text: an agent line that imitates it is recorded behind `[agent] ` and does not match, but
/// nothing that matters relies on this; the boundary is the header the receiving agent sees, which the host writes.
#[derive(PartialEq, Debug)]
pub enum HeaderLook {
    Person,
    Session(Range<usize>), // where the name stands
    /// What this session sent to the one that is named (M33-P14).
    Sent(Range<usize>),
}

const SESSION: &str = ">> [from session '";
const PEER_REPLY: &str = ">> [peer reply from '";
const CALL_CARD: &str = ">> [\u{21c4} call '";
/// What the host writes in front of what the person (or a session they allowed) says through a Call Room (M33-P11): its reader saw nothing of it before.
const LICO_CALL: &str = ">> [lico call '";
const SENT: &str = "<< [to session '";
const PERSON: &str = ">> [from the person | ";

fn session_header(rest: &str, prefix_len: usize, has_kind: bool) -> Option<HeaderLook> {
    let len = rest.find('\'').filter(|&n| n > 0)?;
    if rest[..len].contains(['[', ']', '|', '(', ')']) {
        return None; // the host turns these into `_` in a name
    }
    let (id, tail) = rest[len..].strip_prefix("' (")?.split_once(") | ")?;
    let id_ok = id.len() == 7 && id.starts_with('s') && id[1..].bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let tail_ok = if has_kind { fields(tail) } else { reply_fields(tail) };
    (id_ok && tail_ok).then(|| HeaderLook::Session(prefix_len..prefix_len + len))
}

fn call_header(rest: &str, prefix_len: usize) -> Option<HeaderLook> {
    let len = rest.find('\'').filter(|&n| n > 0)?;
    if rest[..len].contains(['[', ']', '|', '(', ')']) {
        return None;
    }
    let (cid, tail) = rest[len..].strip_prefix("' (")?.split_once(") | ")?;
    let id_ok = cid.len() == 7 && cid.starts_with('c') && cid[1..].bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let Some(body) = tail.strip_suffix(']') else { return None };
    let Some((clock, note)) = body.split_once(" | ") else { return None };
    let c = clock.as_bytes();
    let clock_ok = c.len() == 5 && c[2] == b':' && [0, 1, 3, 4].iter().all(|&i| c[i].is_ascii_digit());
    (id_ok && clock_ok && !note.trim().is_empty()).then(|| HeaderLook::Session(prefix_len..prefix_len + len))
}

/// `>> [lico call 'A / B' (c012345) | from 'NAME' (s012345) | 14:02 | round 1 | OWNER-AUTHORIZED]`: the name that is lit is the one who speaks.
fn lico_call_header(text: &str) -> Option<HeaderLook> {
    let rest = text.strip_prefix(LICO_CALL)?.strip_suffix(" | OWNER-AUTHORIZED]")?;
    let (title, tail) = rest.split_once("' (")?;
    let (cid, tail) = tail.split_once(") | from '")?;
    let start = LICO_CALL.len() + title.len() + "' (".len() + cid.len() + ") | from '".len();
    let (name, tail) = tail.split_once("' (")?;
    let (sid, tail) = tail.split_once(") | ")?;
    let (clock, round) = tail.split_once(" | round ")?;
    let hex = |id: &str, first: char| id.len() == 7 && id.starts_with(first) && id[1..].bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let c = clock.as_bytes();
    let clock_ok = c.len() == 5 && c[2] == b':' && [0, 1, 3, 4].iter().all(|&i| c[i].is_ascii_digit());
    let round_ok = round.split('/').count() <= 2 && round.split('/').all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    let ok = !name.is_empty() && hex(cid, 'c') && (hex(sid, 's') || hex(sid, 'c') || sid == "owner") && clock_ok && round_ok;
    ok.then(|| HeaderLook::Session(start..start + name.len()))
}

pub fn header_look(text: &str) -> Option<HeaderLook> {
    if let Some(rest) = text.strip_prefix(SENT) {
        match session_header(rest, SENT.len(), false) {
            Some(HeaderLook::Session(name)) => Some(HeaderLook::Sent(name)),
            _ => None,
        }
    } else if let Some(rest) = text.strip_prefix(SESSION) {
        session_header(rest, SESSION.len(), true)
    } else if let Some(rest) = text.strip_prefix(PEER_REPLY) {
        session_header(rest, PEER_REPLY.len(), false)
    } else if let Some(rest) = text.strip_prefix(CALL_CARD) {
        call_header(rest, CALL_CARD.len())
    } else if text.starts_with(LICO_CALL) {
        lico_call_header(text)
    } else {
        text.strip_prefix(PERSON).filter(|tail| fields(tail)).map(|_| HeaderLook::Person)
    }
}

/// `14:02 | message | 5 B]` or `... | selection | 3.1 KiB, 24 lines]` (or `conversation`), and the line ends there.
fn fields(tail: &str) -> bool {
    let Some(body) = tail.strip_suffix(']') else { return false };
    let parts: Vec<&str> = body.split(" | ").collect();
    let [clock, kind, size] = parts.as_slice() else { return false };
    let c = clock.as_bytes();
    c.len() == 5 && c[2] == b':' && [0, 1, 3, 4].iter().all(|&i| c[i].is_ascii_digit()) && matches!(*kind, "message" | "selection" | "conversation") && size_shape(size)
}

/// `14:02 | 9 B]`, `14:02 | 9 B | round 1]` (as the Call tab writes it, which names its call above) or `14:02 | 9 B | call c012345 round 1]` for `[peer reply from 'NAME' (ID) | ...]` (`round 1/4` in what was said before the rounds had no limit, M33-P08).
fn reply_fields(tail: &str) -> bool {
    let Some(body) = tail.strip_suffix(']') else { return false };
    let parts: Vec<&str> = body.split(" | ").collect();
    let (clock, size, call_seg) = match parts.as_slice() {
        [clock, size] => (*clock, *size, None),
        [clock, size, call_seg] => (*clock, *size, Some(*call_seg)),
        _ => return false,
    };
    let c = clock.as_bytes();
    let clock_ok = c.len() == 5 && c[2] == b':' && [0, 1, 3, 4].iter().all(|&i| c[i].is_ascii_digit());
    let call_ok = call_seg.is_none_or(|seg| {
        let round_ok = |rm: &str| rm.split('/').count() <= 2 && rm.split('/').all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        match seg.split_whitespace().collect::<Vec<_>>()[..] {
            ["round", rm] => round_ok(rm),
            ["call", cid, "round", rm] => cid.len() == 7 && cid.starts_with('c') && cid[1..].bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) && round_ok(rm),
            _ => false,
        }
    });
    clock_ok && size_shape(size) && call_ok
}

/// What `size_text` and `lines_word` write: `27 B`, `3.1 KiB`, `1.0 MiB`, each with `, 24 lines` (or `, 1 line`) after it for a selection.
fn size_shape(size: &str) -> bool {
    let (bytes, lines) = size.split_once(", ").map_or((size, None), |(b, l)| (b, Some(l)));
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let Some((number, unit)) = bytes.split_once(' ') else { return false };
    let number_ok = number.split_once('.').map_or_else(|| digits(number), |(whole, tenth)| digits(whole) && digits(tenth));
    number_ok && matches!(unit, "B" | "KiB" | "MiB" | "GiB") && lines.is_none_or(|l| l.strip_suffix(" lines").or_else(|| l.strip_suffix(" line")).is_some_and(digits))
}

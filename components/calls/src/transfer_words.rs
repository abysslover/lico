//! Pure formatting, labels, timestamps, and constants for session transfers and handoff notices.

use std::path::{Path, PathBuf};

use lico_text::leads::defuse;
use lico_text::{clip, sanitize};
use lico_util::time::{civil, utc_offset};

pub use lico_host_guard::call_limits::{line_count, lines_word};
use lico_core::session::Session;

pub const INLINE_MAX: usize = 4096; // bytes of text that go in the input itself
pub const MAX_BODY: usize = 32 << 20; // what the host may be asked to store; a person's text is cut at 64 KiB before it gets here (S03b makes longer ones)
const FIRST_LINES: usize = 3;
pub(crate) const FIRST_BYTES: usize = 400;

/// Who started the transfer: a person (acting for a session or not), or the sending session's own tool call.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum By {
    Person,
    Session,
}

/// How a session is called in a header: the name the person gave it, else the last part of its folder, else the start of its id; the characters that would end the header early
/// or split it (`'`, `[`, `]`, `|`, `(`, `)`) become `_`.
pub fn label(id: &str, name: Option<&str>, cwd: Option<&str>) -> String {
    let chosen = name.map(str::trim).filter(|n| !n.is_empty()).or_else(|| cwd.and_then(|c| Path::new(c).file_name()).and_then(|n| n.to_str())).unwrap_or_else(|| id7(id));
    chosen.chars().map(|c| if "'[]|()".contains(c) { '_' } else { c }).collect()
}

/// How `Session` is called everywhere in host headers, cards, search and real-screen banners (`worktree_repo` before `cwd`, so an unnamed worktree shows its repo name).
pub fn session_label(s: &Session) -> String {
    label(&s.id, s.settings.name.as_deref(), s.settings.worktree_repo.as_deref().or(s.settings.cwd.as_deref()))
}

/// The project a session belongs to, where what it hands to others is kept (M33-P30): none when it has none, or works on another computer.
pub fn project_of(s: &Session) -> Option<PathBuf> {
    let far = s.settings.target.as_ref().is_some_and(|t| t.ssh_host.is_some());
    lico_host_guard::project_file::project_of(s.settings.cwd.as_deref(), s.settings.worktree_repo.as_deref()).filter(|_| !far)
}

/// The folder of a session as the head of a file says it: its own (not the worktree's repository), and the computer when that is another one.
pub fn folder_of(s: &Session) -> String {
    let folder = s.settings.cwd.as_deref().map_or("(none)".to_string(), sanitize);
    match s.settings.target.as_ref().and_then(|t| t.ssh_host.as_deref()) {
        Some(host) if s.settings.cwd.is_some() => format!("{folder} on {}", sanitize(host)),
        _ => folder,
    }
}

pub fn id7(id: &str) -> &str {
    clip_chars(id, 7)
}

fn clip_chars(text: &str, count: usize) -> &str {
    text.char_indices().nth(count).map_or(text, |(end, _)| &text[..end])
}

pub fn kind_word(kind: &str) -> &'static str {
    match kind {
        "lines" => "selection",
        "conversation" => "conversation",
        "broadcast" => "broadcast",
        _ => "message",
    }
}

/// `who`: the sending session as (label, id), none for a person.
pub fn header(who: Option<(&str, &str)>, hhmm: &str, kind: &str, size: &str) -> String {
    match who {
        Some((label, id)) => format!("[from session '{label}' ({}) | {hhmm} | {} | {size}]", id7(id), kind_word(kind)),
        None => format!("[from the person | {hhmm} | {} | {size}]", kind_word(kind)),
    }
}

/// What the agent that sent is told when its answer waits for the end of a turn: told only "busy", one sent the same thirteen times (2026-12-28).
pub const HELD: &str = "that session is at work: it gets this when its running turn ends. Do not send it again.";

/// What the program of a session is told under a text that is the answer to something it sent, or one more message in such an exchange (M33-P14): what is said in that turn goes to nobody but the
/// person. Agents took it for an answer that is sent on, and spoke to the other session in the person's conversation, where that session never heard it.
pub const ONLY_THE_PERSON: &str = "[from lico: what you write in this turn is read by the person only; that session does not get it. Write it to the person. If that session must hear something, use the tool `send` (or a line `@NAME text`).]";

/// The head of what a session sent, in its own history: to whom, when and how much.
pub fn sent_header(label: &str, id: &str, hhmm: &str, bytes: usize) -> String {
    format!("[to session '{label}' ({}) | {hhmm} | {}]", id7(id), lico_util::size::size_text(bytes))
}

pub fn defused(text: &str) -> String {
    text.split_inclusive('\n').map(|piece| piece.strip_suffix('\n').map_or_else(|| defuse(piece), |line| defuse(line) + "\n")).collect()
}

/// The first lines of the text, cleaned, indented, within 400 bytes in all (a line that begins like a header is defused after the indent, which it does not hide behind).
pub(crate) fn first_lines(text: &str) -> Vec<String> {
    let mut left = FIRST_BYTES;
    let mut out = Vec::new();
    for line in text.lines().take(FIRST_LINES) {
        let shown = clip(&sanitize(line), left);
        left -= shown.len();
        out.push(defuse(&format!("  {shown}")));
        if left == 0 {
            break;
        }
    }
    out
}

/// What the receiver is told when the text is a file. The sentence about the Read tool is for a Claude receiver, whose program has it; any other gets the advice without the name.
/// `tool`: the receiver's program (a Claude one) has joined the tool connection, so `read_handoff` is there to read the file in parts. A file in a project may lie outside the folder that Claude
/// reads without asking, so its session is told of the tool in any case: it is there by the time the text is read.
pub fn notice(header: &str, path: &Path, text: &str, size: &str, provider: &str, tool: bool) -> String {
    let mut out = format!("{header}\nLong content, saved as a file. Read it before you answer:\n{}\nFirst lines:\n", path.display());
    for line in first_lines(text) {
        out += &format!("{line}\n");
    }
    let kept = lico_host_guard::project_file::project_in(path).is_some();
    let how = if (tool || kept) && provider == "claude" {
        "the Read tool refuses over about 25,000 tokens: use read_handoff with this path, 32 KiB a call (the answer says where the next part starts)"
    } else if tool && provider == "codex" {
        "use read_handoff with this path, 32 KiB a call (the answer says where the next part starts)"
    } else if provider == "claude" {
        "the Read tool refuses over about 25,000 tokens: read in parts with offset and limit, 400 lines at a time"
    } else {
        "read it in parts, 400 lines at a time"
    };
    let stays = if kept {
        "The file is kept in the project it came from and is not removed by itself; Git leaves it out.".to_string()
    } else {
        format!("The file can be removed after {} days, or sooner: the handoff folders of all sessions together keep {} MiB, and the oldest files go first.", lico_host_guard::handoff::KEEP_DAYS, lico_host_guard::handoff::KEEP_BYTES >> 20)
    };
    out + &format!("{size}, {}; {how}.\n{stays}", lines_word(line_count(text)))
}

/// The local time of day as `HH:MM`, the form the headers carry.
pub fn hhmm_now() -> String {
    let now = lico_core::session::now_secs() as i64;
    let at = civil(now, utc_offset(now));
    format!("{:02}:{:02}", at.hour, at.minute)
}

/// Now as the local `YYYYMMDD` and `HHMMSS` that the name of a stored file carries, and as `YYYY-MM-DD HH:MM:SS` for the line `when:` in it.
pub fn stamp() -> (String, String, String) {
    let now = lico_core::session::now_secs() as i64;
    let at = civil(now, utc_offset(now));
    (
        format!("{:04}{:02}{:02}", at.year, at.month, at.day),
        format!("{:02}{:02}{:02}", at.hour, at.minute, at.second),
        format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", at.year, at.month, at.day, at.hour, at.minute, at.second),
    )
}

/// The one line the host logs for a transfer that failed because a file could not be stored: the kind of the error, never the path or the text.
pub(crate) fn failure_line(to: &str, cause: std::io::ErrorKind) -> String {
    format!("lico-host: transfer failed to={to} cause={cause:?}")
}

/// The one line the host logs for a transfer.
pub fn log_line(from: Option<&str>, to: &str, kind: &str, size: usize, delivery: &str, hops: u32) -> String {
    format!("lico-host: transfer from={} to={to} kind={kind} size={size} delivery={delivery} hops={hops}", from.unwrap_or("person"))
}

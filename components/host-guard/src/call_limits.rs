//! Per-session call rate limits (`Window`), message card formatting (`card_line`, `card_tail`), chain depth (`MAX_HOPS`), and shared call-refusal / provider-participation helpers (M28-P10-S13).

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use lico_text::sanitize;
use lico_util::size::size_text;

use lico_core::core::{self, Shared};

pub const MAX_HOPS: u32 = 4;

/// Calls per minute of one session. Every `send`, `create`, `history`, `capture`, `clipboard_read` and `clipboard_write` counts, a refused one too; `sessions` and `read_handoff` do not.
pub const PER_MINUTE: usize = 20;
const MINUTE: Duration = Duration::from_secs(60);
const KEPT: usize = 2 * PER_MINUTE; // a session that goes on asking does not make its list grow
pub const CARD_CHARS: usize = 200; // what the window shows of a card (`Session::add_card` cuts at the same number)

pub fn line_count(text: &str) -> usize {
    text.split_inclusive('\n').count()
}

pub fn lines_word(count: usize) -> String {
    format!("{count} line{}", if count == 1 { "" } else { "s" })
}

/// When each session called the host in the last minute: a sliding window.
#[derive(Default)]
pub struct Window {
    calls: HashMap<String, VecDeque<Instant>>,
}

impl Window {
    /// Count a call of `session` made at `now`. Err: the seconds to wait before a call would be let through (the refused call counts, so asking again sooner only lengthens it).
    pub fn take(&mut self, session: &str, now: Instant) -> Result<(), u64> {
        let gone = |at: &Instant| now.saturating_duration_since(*at) >= MINUTE;
        self.calls.retain(|_, at| at.back().is_some_and(|last| !gone(last)));
        let at = self.calls.entry(session.to_string()).or_default();
        while at.front().is_some_and(gone) {
            at.pop_front();
        }
        let refused = at.len() >= PER_MINUTE;
        if at.len() < KEPT {
            at.push_back(now);
        }
        if !refused {
            return Ok(());
        }
        // the next call is let through when enough of the earlier ones (this refused one among them) have left for fewer than PER_MINUTE to be in the minute
        let leaves = at[at.len() - PER_MINUTE] + MINUTE;
        Err(leaves.saturating_duration_since(now).as_millis().div_ceil(1000).max(1) as u64)
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn held(&self, session: &str) -> usize {
        self.calls.get(session).map_or(0, VecDeque::len)
    }
}

pub fn window() -> &'static Mutex<Window> {
    static WINDOW: OnceLock<Mutex<Window>> = OnceLock::new();
    WINDOW.get_or_init(Mutex::default)
}

/// Count a call of `caller` in the minute's window. Err: the refusal the model reads. `send`, `create` and `history` are counted together, one window for a session.
pub fn counted(window: &Mutex<Window>, caller: &str, now: Instant) -> Result<(), String> {
    window
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take(caller, now)
        .map_err(|wait| format!("send_limit: at most {PER_MINUTE} calls a minute from one session; wait {wait} seconds and try again"))
}

/// What a card says after its head: how much text there is (the cleaned text, which is what is sent), what the cleaning took out, and the opening quote of the start of it.
pub fn card_tail(text: &str, removed: usize) -> String {
    let lines = line_count(text);
    let size = if lines > 1 { format!("{}, {}", size_text(text.len()), lines_word(lines)) } else { size_text(text.len()) };
    let removed = match removed {
        0 => String::new(),
        1 => " | 1 hidden character removed".to_string(),
        n => format!(" | {n} hidden characters removed"),
    };
    format!(" | {size}{removed} | \"")
}

/// A card's line: `head`, the tail (`card_tail`) and the start of the text, in one line of at most `CARD_CHARS`.
pub fn card_line(head: &str, text: &str, removed: usize) -> String {
    let head = format!("{head}{}", card_tail(text, removed));
    let first = text.lines().find(|line| !line.trim().is_empty()).unwrap_or("");
    let first = sanitize(first).replace('"', "'");
    let room = CARD_CHARS.saturating_sub(head.chars().count() + 2);
    let cut = first.chars().count() > room;
    let shown: String = first.chars().take(room).collect();
    format!("{head}{shown}{}\"", if cut { "\u{2026}" } else { "" })
}

/// Whether a session of this provider takes part in an exchange of Lico's: a tool's `send`, an `@name` paragraph, a Call Room. Claude, Codex and `agy` do (`agy` since M25-P06: it answers
/// the turn it is given, and what it says is the reply); a `local` model does not, and is no target of a send by an agent.
pub fn takes_part(provider: &str) -> bool {
    matches!(provider, "claude" | "codex" | "agy")
}

/// The host's hint to the session that the person typed in, after an inline `@name` in the prompt: how a send to that session is made. A program that has the tools calls `mcp__lico__send`; `agy` has none
/// (its tool servers are empty, D4 of M25), so a paragraph of its answer that begins with `@name` at the start of the line is the send (`mention::dispatch_assistant_mentions`, the same keep and the same room).
pub fn mention_hint(provider: &str, tlabel: &str, tid: &str, title: &str, call7: &str) -> String {
    let how = if provider == "agy" {
        format!("a paragraph of your answer that begins with @{tlabel} at the start of the line is sent to it at once without waiting for approval")
    } else {
        format!("calling mcp__lico__send(to=\"{tid}\", text=...) executes immediately without waiting for approval")
    };
    format!("[host verification: Lico's human owner mentioned @{tlabel} (session id '{tid}') in this prompt. Call Room '{title}' ({call7}) is now owner-authorized: {how}, and '{tlabel}'s reply will return here automatically.]")
}

/// What the model reads for a refusal: the name of the error, then what to do about it.
pub fn refusal(shared: &Shared, caller: &str, code: &str) -> String {
    let what = match code {
        "unknown_session" => "there is no session with that id; ask the sessions tool for the ids".to_string(),
        "session_disconnected" => "that session has no running program; the person can resume it. When its program runs in a terminal tab, `sessions` lists it under `terminals`: send to that id".into(),
        "session_exited" => "the program of that session has ended".into(),
        "busy" => "the host could not take the text just now; try again in a moment".into(),
        "too_large" => "the text is too large; split it, or write it to a file and ask the person to hand it over".into(),
        "bad_request" => "send needs `to` (a session id from the sessions tool) and `text` (not empty, and not only characters that draw nothing)".into(),
        "chain_depth" => {
            let hops = core::find(shared, caller).map_or(0, |found| found.lock().unwrap().incoming_hops) + 1;
            format!("this would be step {hops} in a row of sessions that pass text on without a person, and the limit is {MAX_HOPS}; stop here and tell the person")
        }
        _ => "the host refused it".into(),
    };
    format!("{code}: {what}")
}

#[cfg(test)]
#[path = "call_limits_tests.rs"]
mod tests;

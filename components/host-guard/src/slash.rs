//! The listener of slash commands (M25-P28c-3): what the host hears when a person sends a command to a program.
//!
//! A text a person sends to a session whose first word is `/name` is a command of the program (`/compact`, `/clear`, `/new`, and any command a program adds later). It reaches the program exactly as it was
//! typed; the host only hears it, afterwards, and tells the listeners which session and which command, nothing else. That is the owner's answer to OD-186: no detector made for `/compact` alone, one
//! listener for everything that begins with a slash, so that it needs no list of commands. The one listener today is the pinned Bot's (`ipc/bots_refresh.rs`): it is asked to bring its own note up to date,
//! at most once in ten minutes for a Bot, when the program is idle and not later than two minutes after.
//!
//! This file is a leaf and names no other module of the host: it knows what a command is, how soon a Bot may be asked again, the asks that wait for their Bot to be idle, and the words of an ask. A listener
//! can never refuse or hold back an input (it is called after the input was sent and returns nothing), and what it keeps here is one small list; a lock that a panic poisoned is used all the same.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// The longest name of a command that is heard.
pub const NAME_MAX: usize = 32;
/// The least time between two asks of one Bot (ten minutes), and how long an ask waits for the Bot to be idle before it is dropped (two minutes). The environment can only make them shorter, for tests that would
/// otherwise wait the whole of them (`LICO_BOT_ASK_SPACING_MS`, `LICO_BOT_ASK_PATIENCE_MS`, 1 s at the least); read once.
const SPACING_MS: u64 = 600_000;
const PATIENCE_MS: u64 = 120_000;
/// The longest folder an ask names (longer ones are cut).
const FOLDER_MAX: usize = 200;

/// The command a person's text is, without its slash: `/name` is the very beginning of the text (no blank before it) and the first word, up to the first blank, is the name: 1 to 32 characters of `a` to `z`,
/// `0` to `9`, `_` and `-`. A path (`/etc/hosts`), a slash alone, a name with a capital, a dot or a colon, and a text that begins with anything else are no command.
pub fn command(text: &str) -> Option<&str> {
    let word = text.strip_prefix('/')?.split(char::is_whitespace).next()?;
    let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-';
    (!word.is_empty() && word.len() <= NAME_MAX && word.bytes().all(plain)).then_some(word)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pace {
    pub spacing_ms: u64,
    pub patience_ms: u64,
}

/// The pace the host uses: ten minutes between asks and two minutes of patience, or the shorter times of the environment.
pub fn pace() -> Pace {
    static PACE: OnceLock<Pace> = OnceLock::new();
    *PACE.get_or_init(|| pace_from(std::env::var("LICO_BOT_ASK_SPACING_MS").ok().as_deref(), std::env::var("LICO_BOT_ASK_PATIENCE_MS").ok().as_deref()))
}

fn pace_from(spacing: Option<&str>, patience: Option<&str>) -> Pace {
    let pick = |raw: Option<&str>, longest: u64| raw.and_then(|v| v.parse().ok()).filter(|n| (1_000..=longest).contains(n)).unwrap_or(longest);
    Pace { spacing_ms: pick(spacing, SPACING_MS), patience_ms: pick(patience, PATIENCE_MS) }
}

/// Now, in milliseconds since the epoch.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn locked<T>(lock: &'static Mutex<T>) -> MutexGuard<'static, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// When each Bot (by its id) was last asked, in milliseconds.
static LAST: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());

/// Takes the turn of `bot` to be asked at `now`: `Ok` when it was not asked within the `spacing` before (the time is kept), `Err` with the milliseconds that are left when it was.
pub fn take_turn(bot: &str, now: u64, spacing: u64) -> Result<(), u64> {
    let mut last = locked(&LAST);
    if let Some(&at) = last.get(bot) {
        let since = now.saturating_sub(at);
        if since < spacing {
            return Err(spacing - since);
        }
    }
    last.insert(bot.to_string(), now);
    Ok(())
}

/// The whole seconds a person is told to wait for the milliseconds that are left, rounded up: never "0 seconds" while the Bot may not be asked yet.
pub fn seconds(ms: u64) -> u64 {
    ms.div_ceil(1000)
}

/// An ask that was dropped (it was never made): the turn of the Bot is free again.
pub fn give_back(bot: &str) {
    locked(&LAST).remove(bot);
}

/// An ask that waits for its Bot to be idle: the Bot (its id), the session that runs it, the words, and when it was made (milliseconds).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub bot: String,
    pub session: String,
    pub text: String,
    pub since: u64,
}

static WAITING: Mutex<Vec<Ask>> = Mutex::new(Vec::new());

/// Puts an ask in the list; a Bot has one at most (a later one takes the place of an earlier one that is still waiting).
pub fn queue(ask: Ask) {
    let mut waiting = locked(&WAITING);
    waiting.retain(|a| a.bot != ask.bot);
    waiting.push(ask);
}

/// The asks that wait, oldest first.
pub fn waiting() -> Vec<Ask> {
    locked(&WAITING).clone()
}

/// Takes the ask of `bot` out of the list; whether there was one.
pub fn settle(bot: &str) -> bool {
    let mut waiting = locked(&WAITING);
    let before = waiting.len();
    waiting.retain(|a| a.bot != bot);
    waiting.len() != before
}

/// What made the ask: a command that a person sent to a session of the folder, or the person's own word (`lico bot refresh`).
pub enum Why<'a> {
    Command { name: &'a str, session: &'a str, program: &'a str, folder: &'a str },
    ByHand,
}

/// The words a Bot is asked with, as a notice from the host (`[from lico | HH:MM | note update]`, like the other notices of the host). They name the command, the session, the program and the folder and nothing
/// of what the person wrote: the name is made of the characters `command` allows, the folder has no control character and is cut. They tell the Bot what to do with its own note and with nothing else.
pub fn ask_text(hhmm: &str, why: &Why) -> String {
    let end = "add what is missing as short dated lines (decided, done, where it is written, still open), keep it under 48 KiB, and write the whole note back (action remember, text = the whole note). Answer in one short line when it is done and do nothing else.";
    let what = match why {
        Why::Command { name, session, program, folder } => {
            let folder: String = folder.chars().take(FOLDER_MAX).map(|c| if c.is_control() { ' ' } else { c }).collect();
            format!("The person ran /{name} in session {session} ({program}, folder {folder}). A program loses what it knew when it compacts or starts over. Bring your note up to date: read it with the tool bot (action memory), read the end of that conversation if you need to (action find with kind chats, then chat), {end}")
        }
        Why::ByHand => format!("The person asked you to bring your note up to date now (lico bot refresh): read it with the tool bot (action memory), read the conversations of the folder if you need to (action find, then chat), {end}"),
    };
    format!("[from lico | {hhmm} | note update]\n{what}")
}

#[cfg(test)]
#[path = "slash_tests.rs"]
mod tests;

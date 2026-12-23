//! The words of a search in the conversations kept in the home of another computer (M30-P03, M30-P09): the search runs there, and only what holds the words
//! comes back.
//!
//! The far end is the script `FAR` (`ssh_kept_find_far`), sent each time as the list of `ssh_kept` is. It reads three kinds of record of that user as one list,
//! the newest first: the records Lico keeps there (the folder `<state>/lico/kept/<kind>`), and under each account the caller names the conversations Claude Code
//! and Codex wrote themselves. It names a record when its title and folder (the note beside it, or else the first words the person said) hold every word, or one
//! saying of the person or of the agent does. A line of a tool is not a saying. Letters are folded one character for one, as `lico-search` folds them, so that the
//! caller can judge what comes back with the same words. Of a record that is named come back what a list would show of it and its newest sayings that hold the
//! words (`SAID_KEPT` of them, each a part of `SAID_MAX` characters around the first word); of any other record nothing leaves that computer.
//!
//! In the records of Claude Code and Codex the side of the person also holds what a program wrote for itself (the output of a command, a notice, the instructions
//! Codex reads). The far end does not judge that: with a part that does not begin where the saying does it sends the beginning of the saying (`Said::start`), and
//! the caller judges with the rule of this machine (`lico-sayings`).
//!
//! The words and the names of the accounts are written to the standard input of the script. Its command line holds the script, the kind and numbers: on a
//! computer that others use, the command line of a process is theirs to read.
//!
//! Bounded: the script stops reading after `READ_SECS`, or before a record that would take the call over `READ_BUDGET` bytes, and says where the page that follows
//! starts (the first record of a page is read whatever its size, for the time there is). When the time ends inside a record in which nothing held the words so
//! far, the page that follows goes on inside it, from the byte the far end names: a record too long for one call is read to its end over several. A record Lico
//! keeps is read only when it is a regular file of that user closed to everybody else; a record of a program has the mode that program gave it, and is read when
//! it is a regular file of that user. Nothing is read through a link.

use std::io::Write;

use serde_json::{json, Value};

use lico_core::core::Shared;
use lico_util::shape::{valid_path_shape, valid_provider_session};

use crate::ssh_kept::{kept_of, Kept, FIRST_MAX};
use crate::ssh_kept_find_far::FAR;
use crate::ssh_record::{valid_record_name, NOTE_MAX};
use crate::ssh_remote::{made, run_made, shell_quote, valid_account_id, Feed};

/// The most records one call names in full.
pub const HITS_MAX: usize = 30;
/// The most characters of a saying that come back, and how many sayings of one record do.
pub const SAID_MAX: usize = 2000;
pub const SAID_KEPT: usize = 2;
/// The most characters of the beginning of a saying that come back with a part that does not begin there.
pub const START_MAX: usize = 160;
/// How long the far end reads, and the most bytes of records one call reads.
pub const READ_SECS: u64 = 3;
pub const READ_BUDGET: u64 = 64 << 20;
/// A line of a record longer than this is passed over.
pub const LINE_MAX: usize = 4 << 20;
/// The most accounts one call names, and the most names of files and folders the far end lists under them.
pub const ACCOUNTS_MAX: usize = 64;
pub const NAMES_MAX: usize = 20_000;
const CALL_SECS: u64 = 7;
const ANSWER_BYTES: usize = 4 << 20;

/// The programs whose own conversations are searched under an account.
const PROGRAMS: [&str; 2] = ["claude", "codex"];

/// One saying that holds every word.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    /// Whether it is on the side of the person (else the agent's).
    pub user: bool,
    /// The saying, or the part of it around the first word (at most `SAID_MAX` characters).
    pub text: String,
    /// The part does not begin where the saying does.
    pub cut_before: bool,
    /// The part is the whole saying.
    pub whole: bool,
    /// The beginning of the saying when the part does not begin there (at most `START_MAX` characters).
    pub start: String,
}

/// A conversation a program wrote there itself, as a list of that computer would name it.
#[derive(Clone, Debug, PartialEq)]
pub struct Theirs {
    /// `claude` or `codex`.
    pub program: String,
    /// The account of the caller it was found under.
    pub account: String,
    /// The id the program gave it.
    pub session: String,
    /// The folder it was held in, as its record says it.
    pub cwd: Option<String>,
    /// The first words on the side of the person (at most `FIRST_MAX` characters).
    pub first: String,
    pub bytes: u64,
    /// The time of its last change there, in seconds.
    pub changed_at: u64,
}

/// What a record that holds the words is.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// A record Lico keeps there.
    Kept(Kept),
    Theirs(Theirs),
}

/// One record that holds the words.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// Its key in the list of the far end (`KIND:NAME`, `claude:ID@ACCOUNT`, `codex:ID@ACCOUNT`): a page can start after it.
    pub key: String,
    pub source: Source,
    /// Its title and folder hold every word, as the far end judged them.
    pub by_head: bool,
    /// Its sayings that hold every word, the newest first (at most `SAID_KEPT`).
    pub said: Vec<Said>,
}

/// What a search found and how far it looked.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Search {
    /// The first records of the page that hold the words, the newest first (at most the limit asked).
    pub found: Vec<Found>,
    /// How many records were looked at to their end (or as far as a saying that holds the words), and how many of them hold the words.
    pub looked: usize,
    pub matched: usize,
    /// What ended the page before the end of the list: `time` or `budget`.
    pub cut: Option<&'static str>,
    /// Where the page that follows starts: the key of the last record looked at, or `KEY+BYTE` when the time ended inside the record `KEY`.
    pub last: Option<String>,
    /// Records are left after that place.
    pub more: bool,
    /// More names were there than one call lists (`NAMES_MAX`): some records were not in the list.
    pub capped: bool,
}

/// What is asked of the far end.
#[derive(Clone, Copy, Debug)]
pub struct Ask<'a> {
    /// The words, folded already, as `lico-search` folds a query.
    pub words: &'a [String],
    /// The accounts of the caller on that computer whose conversations are searched too: the name of each and its program.
    pub accounts: &'a [(String, String)],
    /// How many records are named in full.
    pub limit: usize,
    /// Where the page starts (`Search::last` of the page before), or none for the first.
    pub after: Option<&'a str>,
}

/// The bounds of one call, which the tests make small.
#[derive(Clone, Copy)]
pub(crate) struct Bounds {
    pub(crate) secs: u64,
    pub(crate) budget: u64,
}

/// Whether `key` names a record of the list: one Lico keeps as the kind `kind`, or a conversation of a program under an account.
fn valid_key(kind: &str, key: &str) -> bool {
    match key.split_once(':') {
        Some((head, name)) if head == kind => valid_record_name(name),
        Some((program, rest)) if PROGRAMS.contains(&program) => rest.split_once('@').is_some_and(|(session, account)| valid_provider_session(session) && valid_account_id(account)),
        _ => false,
    }
}

/// The key of a place and the byte inside its record, when the place names one.
fn parted<'a>(kind: &str, place: &'a str) -> Option<(&'a str, Option<u64>)> {
    let (key, from) = match place.split_once('+') {
        Some((key, byte)) => (key, Some(byte.parse::<u64>().ok().filter(|b| *b > 0 && byte.bytes().all(|d| d.is_ascii_digit()))?)),
        None => (place, None),
    };
    valid_key(kind, key).then_some((key, from))
}

/// Whether `place` is where a page of the kind `kind` can start: a key, or a key, `+` and a byte inside its record.
pub fn valid_place(kind: &str, place: &str) -> bool {
    !PROGRAMS.contains(&kind) && parted(kind, place).is_some()
}

/// Whether the conversations of the account `account` of the program `program` are ones the far end reads.
pub fn searched(account: &str, program: &str) -> bool {
    valid_account_id(account) && PROGRAMS.contains(&program)
}

fn said_of(v: &Value) -> Option<Said> {
    let part = v.as_array()?;
    let start = part.get(4).and_then(Value::as_str).unwrap_or("").chars().take(START_MAX).collect();
    Some(Said { user: part.first()?.as_bool()?, text: part.get(1)?.as_str()?.chars().take(SAID_MAX).collect(), cut_before: part.get(2)?.as_bool()?, whole: part.get(3)?.as_bool()?, start })
}

/// The conversation of a program a line of the far end names: only one of an account that was asked for, with an id and a folder of the shapes this machine keeps.
fn theirs_of(v: &Value, accounts: &[(String, String)]) -> Option<Theirs> {
    let (program, account) = (v.get("prov")?.as_str()?, v.get("account")?.as_str()?);
    if !accounts.iter().any(|(a, p)| a == account && p == program) {
        return None;
    }
    let session = v.get("session")?.as_str().filter(|s| valid_provider_session(s))?.to_string();
    let cwd = v.get("cwd").and_then(Value::as_str).filter(|c| c.starts_with('/') && valid_path_shape(c)).map(str::to_string);
    let first = v.get("first").and_then(Value::as_str).unwrap_or("").chars().take(FIRST_MAX).collect();
    Some(Theirs { program: program.to_string(), account: account.to_string(), session, cwd, first, bytes: v.get("bytes")?.as_u64()?, changed_at: v.get("at")?.as_u64()? })
}

fn found_of(kind: &str, line: &str, accounts: &[(String, String)]) -> Option<Found> {
    let v: Value = serde_json::from_str(line).ok()?;
    let key = v.get("key")?.as_str().filter(|k| valid_key(kind, k))?.to_string();
    let source = if v.get("prov").is_some() { Source::Theirs(theirs_of(&v, accounts)?) } else { Source::Kept(kept_of(&v)?) };
    Some(Found { key, source, by_head: v.get("head")?.as_bool()?, said: v.get("said")?.as_array()?.iter().filter_map(said_of).take(SAID_KEPT).collect() })
}

/// The last line of the far end: how many were looked at, how many matched, what cut the page, where the page that follows starts, whether more are left,
/// whether the list was cut.
fn ended(kind: &str, mut search: Search, tail: &str) -> Option<Search> {
    let mut parts = tail.split(' ');
    search.looked = parts.next()?.parse().ok()?;
    search.matched = parts.next()?.parse().ok()?;
    search.cut = match parts.next()? {
        "-" => None,
        "time" => Some("time"),
        "budget" => Some("budget"),
        _ => return None,
    };
    search.last = parts.next().filter(|place| valid_place(kind, place)).map(str::to_string);
    search.more = parts.next()?.trim() == "1";
    search.capped = parts.next()?.trim() == "1";
    Some(search)
}

/// The conversations kept in the home of `host` that hold every one of the words: the records of the kind `kind` and those of the accounts asked for, the
/// newest first, `limit` of them in full, from the place `after` on. A computer that keeps none answers with none; `record_not_found` when the record of `after`
/// is not there any more.
pub fn find(shared: &Shared, host: &str, kind: &str, ask: &Ask) -> Result<Search, &'static str> {
    find_within(shared, host, kind, ask, Bounds { secs: READ_SECS, budget: READ_BUDGET })
}

pub(crate) fn find_within(shared: &Shared, host: &str, kind: &str, ask: &Ask, bounds: Bounds) -> Result<Search, &'static str> {
    let Ask { words, accounts, limit, after } = *ask;
    let place = match after {
        Some(place) => Some(parted(kind, place).ok_or("bad_request")?),
        None => None,
    };
    let named = accounts.len() <= ACCOUNTS_MAX && accounts.iter().all(|(account, program)| searched(account, program));
    if !valid_record_name(kind) || PROGRAMS.contains(&kind) || words.is_empty() || words.iter().any(String::is_empty) || limit == 0 || limit > HITS_MAX || !named {
        return Err("bad_request");
    }
    let args = format!("{kind} {NOTE_MAX} {FIRST_MAX} {SAID_MAX} {SAID_KEPT} {} {} {LINE_MAX} {NAMES_MAX} {START_MAX}", bounds.secs, bounds.budget);
    let line = format!("command -v python3 >/dev/null 2>&1 || {{ echo 'LICO_KEPT err remote_python_missing'; exit 0; }}; exec python3 -I -c {} {args}", shell_quote(FAR));
    let asked = json!({"words": words, "after": place.map(|p| p.0), "from": place.and_then(|p| p.1), "limit": limit, "accounts": accounts}).to_string();
    let feed: Feed = Box::new(move |mut pipe| {
        let _ = pipe.write_all(asked.as_bytes()); // a far end that has no python3 ends without reading it
    });
    let (_, said) = run_made(made(shared, host, &line, true, CALL_SECS)?, Some(feed), ANSWER_BYTES, CALL_SECS).map_err(|code| if code == "remote_timeout" { "ssh_unreachable" } else { code })?;
    let mut search = Search::default();
    for line in said.lines() {
        let Some(rest) = line.strip_prefix("LICO_KEPT ") else { continue };
        match rest.split_once(' ') {
            Some(("end", tail)) => return ended(kind, search, tail).ok_or("remote_failed"),
            Some(("err", "remote_python_missing")) => return Err("remote_python_missing"),
            Some(("err", "record_refused")) => return Err("record_refused"),
            Some(("err", "record_not_found")) => return Err("record_not_found"),
            Some(("err", "bad_request")) => return Err("bad_request"),
            Some(("err", _)) => return Err("remote_failed"),
            _ => search.found.extend(found_of(kind, rest, accounts)),
        }
    }
    Err("remote_failed") // it ended before its last line: what was named is not known to be all
}

#[cfg(test)]
#[path = "ssh_kept_find_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "ssh_kept_find_theirs_tests.rs"]
mod theirs_tests;

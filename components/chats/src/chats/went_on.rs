//! The conversations a session went on from (M33-P34). When the context of a session is emptied, by the person, by itself near its limit or by a change of program, the program begins a new conversation and the
//! one before it stays in its home, where the list would show it as a chat of its own: two cards for one conversation. The session remembers it (`Session::earlier`); the list leaves it out and a search that
//! finds it names the session, which shows its words above the line where it went on.
//!
//! One that a session has on a tab as what it holds now is left alone: the person sees it there.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;

use serde_json::Value;

use super::{index, open_regular_nofollow, state_word, ChatItem};
use crate::port::AccountsPort;
use lico_core::core::Shared;
use lico_core::session::{Session, State};

/// A conversation as the list names it: the program, the account (the reserved id of the program's own home, empty for `agy`) and its number.
type Key = (String, String, String);

fn key(provider: &str, account: Option<&str>, conversation: &str) -> Key {
    let account = if provider == "agy" { "" } else { account.or_else(|| crate::native::id_of(provider)).unwrap_or_default() };
    (provider.to_string(), account.to_string(), conversation.to_string())
}

/// The conversations sessions went on from, each with the session and its state.
#[derive(Default)]
pub struct WentOn {
    all: HashMap<Key, (String, &'static str)>,
    on_a_tab: HashSet<Key>,
}

impl WentOn {
    /// What the session `s` went on from and what it holds, in the same look at it as its card: read later, a conversation that it left meanwhile would take its own card out of the list (M36-P02).
    pub(super) fn takes(&mut self, s: &Session) {
        if s.purged || s.state == State::Exited {
            return;
        }
        for e in &s.earlier {
            let (of, is) = (key(&e.provider, e.account.as_deref(), &e.conversation), (s.id.clone(), state_word(s.state)));
            if s.tab_closed { self.all.entry(of).or_insert(is); } else { self.all.insert(of, is); } // (one that went on in another program has them too, and is closed: the one that goes on is named, M33-P59)
        }
        if let Some(held) = s.codex_thread.as_deref().filter(|_| !s.tab_closed) {
            self.on_a_tab.insert(key(s.provider, s.account.as_deref(), held));
        }
    }

    /// The session that went on from the conversation of `it`.
    pub fn session_of(&self, it: &ChatItem) -> Option<&(String, &'static str)> {
        if self.all.is_empty() {
            return None;
        }
        let of = key(&it.provider, it.account.as_deref(), &it.provider_session);
        self.all.get(&of).filter(|_| !self.on_a_tab.contains(&of))
    }

    /// Whether the list leaves `it` out.
    pub fn is_earlier(&self, it: &ChatItem) -> bool {
        self.session_of(it).is_some()
    }
}

/// The session that went on from `conversation` of `provider`, with its state: what is asked for that conversation is for it.
pub fn went_on_in(shared: &Shared, provider: &str, conversation: &str) -> Option<(String, &'static str)> {
    shared.sessions.read().unwrap().iter().find_map(|session| {
        let s = session.lock().unwrap();
        let there = !s.purged && s.state != State::Exited && s.earlier.iter().any(|e| e.provider == provider && e.conversation == conversation);
        there.then(|| (s.id.clone(), state_word(s.state)))
    })
}

/// A conversation of this machine that began with words of Lico, and those words.
pub struct Begun {
    pub provider: &'static str,
    /// The account whose home keeps it; `None` for the program's own.
    pub account: Option<String>,
    pub conversation: String,
    pub words: String,
}

/// How much of the beginning of a record is read for its first words.
const HEAD: u64 = 4 << 20;

/// The conversations whose first words are of Lico's (`[from lico | ...]`), in the homes the list reads.
pub fn begun_by_lico(shared: &Shared, port: &dyn AccountsPort) -> Vec<Begun> {
    let mut out = Vec::new();
    for (provider, account, home) in homes(shared, port) {
        let found = if provider == "claude" { index::claude_home(&home) } else { index::codex_home(&home) }.found;
        for (conversation, _, _, _, file, kin) in found {
            if let Some(words) = (!kin.sub).then(|| first_words(provider, &file)).flatten().filter(|w| w.starts_with("[from lico | ")) {
                out.push(Begun { provider, account: account.clone(), conversation, words });
            }
        }
    }
    out
}

fn homes(shared: &Shared, port: &dyn AccountsPort) -> Vec<(&'static str, Option<String>, PathBuf)> {
    let kinds = ["claude", "codex"];
    let managed = port.snapshot(shared).into_iter().filter(|a| a.ssh_host.is_none()).filter_map(|a| Some((kinds.into_iter().find(|k| *k == a.provider)?, Some(a.id), a.provider_home?)));
    let own = kinds.into_iter().filter(|k| crate::native::enabled(shared, k)).filter_map(|k| Some((k, None, crate::native::home(shared, k)?)));
    managed.chain(own).collect()
}

/// What the record of a conversation says of itself (M33-P59): when it began, whether Lico began it with a hand-over, and the models that answered in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub provider: &'static str,
    pub account: Option<String>,
    pub conversation: String,
    /// The time of its first words, in unix seconds.
    pub began: u64,
    pub handed_over: bool,
    pub models: Vec<String>,
}

/// How much of one record is read for its models.
const WHOLE: u64 = 64 << 20;

/// The records of the conversations `wanted` (the program and the number) in the homes the list reads. Nothing is said of one whose record is not there or has no words with a time.
pub fn records_of(shared: &Shared, port: &dyn AccountsPort, wanted: &HashSet<(String, String)>) -> Vec<Record> {
    let mut out = Vec::new();
    for (provider, account, home) in homes(shared, port).into_iter().filter(|(p, ..)| wanted.iter().any(|(of, _)| of == p)) {
        let found = if provider == "claude" { index::claude_home(&home) } else { index::codex_home(&home) }.found;
        for (conversation, _, _, _, file, kin) in found {
            if kin.sub || !wanted.contains(&(provider.to_string(), conversation.clone())) { continue; }
            if let Some((began, handed_over, models)) = says(provider, &file) {
                out.push(Record { provider, account: account.clone(), conversation, began, handed_over, models });
            }
        }
    }
    out
}

/// When the first words were said, whether they are a hand-over, and the models, each once.
fn says(provider: &str, file: &std::path::Path) -> Option<(u64, bool, Vec<String>)> {
    let (file, ..) = open_regular_nofollow(file)?;
    let mut lines = BufReader::new(file.take(WHOLE));
    let (mut first, mut models, mut line, mut read) = (None, Vec::<String>::new(), Vec::new(), 0);
    loop {
        line.clear();
        match lines.read_until(b'\n', &mut line) { Ok(0) | Err(_) => break, Ok(n) => read += n as u64 }
        if first.is_none() {
            if read > HEAD { return None; }
            if let Some((v, words)) = serde_json::from_slice::<Value>(&line).ok().and_then(|v| words_of(provider, &v).map(|words| (v, words))) {
                let handed = words.lines().next().is_some_and(|head| head.starts_with("[from lico | ") && head.trim_end().ends_with("| new context]"));
                first = Some((v["timestamp"].as_str().and_then(lico_util::time::parse_iso8601_ts)?, handed));
            }
        }
        if let Some(model) = super::model::answered(provider, &line, &models) { models.push(model); }
    }
    first.map(|(began, handed)| (began, handed, models))
}

fn first_words(provider: &str, file: &std::path::Path) -> Option<String> {
    let (file, ..) = open_regular_nofollow(file)?;
    BufReader::new(file.take(HEAD)).lines().map_while(Result::ok).filter_map(|line| serde_json::from_str::<Value>(&line).ok()).find_map(|v| words_of(provider, &v))
}

/// What a line of a record says for the person.
fn words_of(provider: &str, v: &Value) -> Option<String> {
    match provider {
        "claude" if v["type"] == "user" => lico_sayings::claude_msg_text(v, true),
        "claude" => None,
        _ => lico_sayings::codex_msg_text(v).and_then(|(person, text)| (person && !lico_sayings::is_codex_system_text(&text)).then_some(text)),
    }
}

#[cfg(test)]
#[path = "../../../../tests/components/chats/unit/chats/went_on__tests.rs"]
mod tests;

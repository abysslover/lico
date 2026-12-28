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
use lico_core::session::State;

/// A conversation as the list names it: the program, the account (the reserved id of the program's own home, empty for `agy`) and its number.
type Key = (String, String, String);

fn key(provider: &str, account: Option<&str>, conversation: &str) -> Key {
    let account = if provider == "agy" { "" } else { account.or_else(|| crate::native::id_of(provider)).unwrap_or_default() };
    (provider.to_string(), account.to_string(), conversation.to_string())
}

/// The conversations sessions went on from, each with the session and its state.
#[derive(Default)]
pub struct WentOn(HashMap<Key, (String, &'static str)>);

impl WentOn {
    pub(super) fn of(shared: &Shared) -> WentOn {
        let (mut all, mut on_a_tab) = (HashMap::new(), HashSet::new());
        for session in shared.sessions.read().unwrap().iter() {
            let s = session.lock().unwrap();
            if s.purged || s.state == State::Exited {
                continue;
            }
            for e in &s.earlier {
                all.insert(key(&e.provider, e.account.as_deref(), &e.conversation), (s.id.clone(), state_word(s.state)));
            }
            if let Some(held) = s.codex_thread.as_deref().filter(|_| !s.tab_closed) {
                on_a_tab.insert(key(s.provider, s.account.as_deref(), held));
            }
        }
        all.retain(|k, _| !on_a_tab.contains(k));
        WentOn(all)
    }

    /// The session that went on from the conversation of `it`.
    pub fn session_of(&self, it: &ChatItem) -> Option<&(String, &'static str)> {
        if self.0.is_empty() {
            return None;
        }
        self.0.get(&key(&it.provider, it.account.as_deref(), &it.provider_session))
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

fn first_words(provider: &str, file: &std::path::Path) -> Option<String> {
    let (file, ..) = open_regular_nofollow(file)?;
    BufReader::new(file.take(HEAD)).lines().map_while(Result::ok).filter_map(|line| serde_json::from_str::<Value>(&line).ok()).find_map(|v| match provider {
        "claude" if v["type"] == "user" => lico_sayings::claude_msg_text(&v, true),
        "claude" => None,
        _ => lico_sayings::codex_msg_text(&v).and_then(|(person, text)| (person && !lico_sayings::is_codex_system_text(&text)).then_some(text)),
    })
}

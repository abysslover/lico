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
            self.all.insert(key(&e.provider, e.account.as_deref(), &e.conversation), (s.id.clone(), state_word(s.state)));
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

fn first_words(provider: &str, file: &std::path::Path) -> Option<String> {
    let (file, ..) = open_regular_nofollow(file)?;
    BufReader::new(file.take(HEAD)).lines().map_while(Result::ok).filter_map(|line| serde_json::from_str::<Value>(&line).ok()).find_map(|v| match provider {
        "claude" if v["type"] == "user" => lico_sayings::claude_msg_text(&v, true),
        "claude" => None,
        _ => lico_sayings::codex_msg_text(&v).and_then(|(person, text)| (person && !lico_sayings::is_codex_system_text(&text)).then_some(text)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::port::AccountInfo;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    /// One account with an empty home.
    struct One(PathBuf);

    impl AccountsPort for One {
        fn snapshot(&self, _: &Shared) -> Vec<AccountInfo> {
            vec![AccountInfo { id: "a1".into(), provider: "claude".into(), label: "Work".into(), ssh_host: None, provider_home: Some(self.0.clone()) }]
        }
        fn account_exists(&self, _: &Shared, id: &str) -> bool { id == "a1" }
        fn ssh_host(&self, _: &Shared, _: &str) -> Option<String> { None }
        fn provider_home(&self, _: &Shared, id: &str) -> Option<PathBuf> { (id == "a1").then(|| self.0.clone()) }
    }

    /// The number of the conversation changes at any moment, also while a list is made: the session has one card in every list.
    #[test]
    fn a_session_that_leaves_its_conversation_while_the_list_is_made_keeps_its_card() {
        let scratch = lico_host_guard::handoff::Scratch::new("went_on");
        let shared = crate::native_entries::tests::test_shared(&scratch.0);
        let mut s = Session::new("s00000000000000e1".into(), false, &shared.cfg.log_dir, 0, 64);
        (s.provider, s.state, s.account, s.codex_thread) = ("claude", State::Running, Some("a1".into()), Some("c-0".into()));
        let session = Arc::new(Mutex::new(s));
        shared.sessions.write().unwrap().push(session.clone());
        let (port, request) = (One(scratch.0.join("home")), serde_json::json!({"all": true, "account": "a1"}));
        let over = AtomicBool::new(false);
        std::thread::scope(|threads| {
            threads.spawn(|| {
                for n in 1.. {
                    if over.load(Ordering::Relaxed) { break; }
                    let mut s = session.lock().unwrap();
                    let left = s.codex_thread.replace(format!("c-{n}"));
                    s.went_on(left);
                    drop(s);
                    std::thread::sleep(std::time::Duration::from_micros(20));
                }
            });
            let bad = (0..2_000).find_map(|_| {
                let reply = crate::chats::session_chats(&shared, request.as_object().unwrap(), &port).unwrap();
                (reply["items"].as_array().unwrap().len() != 1).then_some(reply)
            });
            over.store(true, Ordering::Relaxed);
            assert!(bad.is_none(), "{bad:?}");
        });
    }
}

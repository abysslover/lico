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

    /// A session went on in another program: the one that ended remembers the conversations of before as well.
    #[test]
    fn a_conversation_of_before_is_of_the_session_that_goes_on_and_not_of_the_one_that_ended() {
        let scratch = lico_host_guard::handoff::Scratch::new("went_on_from");
        let of = |id: &str, provider: &'static str, held: &str, closed: bool| {
            let mut s = Session::new(id.into(), false, &scratch.0, 0, 64);
            (s.provider, s.state, s.codex_thread, s.tab_closed) = (provider, State::Disconnected, Some(held.into()), closed);
            s.earlier = vec![lico_core::kept::Earlier { provider: "claude".into(), account: None, conversation: "c-0".into() }];
            s
        };
        let (ended, goes_on) = (of("s00000000000000e1", "claude", "c-1", true), of("s00000000000000e2", "codex", "t-1", false));
        for order in [[&goes_on, &ended], [&ended, &goes_on]] {
            let mut all = WentOn::default();
            for s in order { all.takes(s); }
            assert_eq!(all.all[&key("claude", None, "c-0")].0, "s00000000000000e2");
        }
    }

    /// What the look back for the contexts of a session goes by (M33-P59): the time of the first words, whether Lico wrote them, and only models that answered in the conversation itself.
    #[test]
    fn a_record_says_when_it_began_whether_it_was_handed_over_and_which_models_answered() {
        let scratch = lico_host_guard::handoff::Scratch::new("records_of");
        let line = |v: Value| format!("{v}\n");
        let answer = |model: &str, side: bool| line(serde_json::json!({"isSidechain": side, "message": {"model": model, "role": "assistant", "content": []}, "type": "assistant", "timestamp": "2026-12-29T12:24:30.000Z"}));
        let said = |text: &str, meta: bool| line(serde_json::json!({"type": "user", "isMeta": meta, "timestamp": "2026-12-29T12:24:19.273Z", "message": {"role": "user", "content": text}}));
        let file = scratch.0.join("c1.jsonl");
        std::fs::write(&file, [said("<local-command-caveat>x</local-command-caveat>", true), said("[from lico | 21:24 | new context]\nThis session", false), answer("model-a", false), answer("side", true), answer("<synthetic>", false), answer("model-a", false), answer("model-b", false)].concat()).unwrap();
        assert_eq!(says("claude", &file), Some((1_798_547_059, true, vec!["model-a".to_string(), "model-b".into()])));
        std::fs::write(&file, said("a question of the person", false) + &answer("model-a", false)).unwrap();
        assert_eq!(says("claude", &file), Some((1_798_547_059, false, vec!["model-a".to_string()])));
        std::fs::write(&file, answer("model-a", false)).unwrap();
        assert_eq!(says("claude", &file), None, "no words, no time");
        let codex = [
            serde_json::json!({"timestamp": "2026-12-29T12:24:19.000Z", "type": "turn_context", "payload": {"cwd": "/work", "model": "gpt-a"}}),
            serde_json::json!({"timestamp": "2026-12-29T12:24:19.273Z", "type": "response_item", "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "[from lico | 21:24 | new context]\nThe work"}]}}),
            serde_json::json!({"timestamp": "2026-12-29T12:24:20.000Z", "type": "event_msg", "payload": {"model": "not-this"}}),
        ];
        std::fs::write(&file, codex.map(line).concat()).unwrap();
        assert_eq!(says("codex", &file), Some((1_798_547_059, true, vec!["gpt-a".to_string()])));
    }
}

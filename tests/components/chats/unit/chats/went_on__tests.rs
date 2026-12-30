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

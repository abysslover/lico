use super::*;
use crate::kept::Earlier;
use crate::session::Session;
use std::path::PathBuf;

struct Scratch(PathBuf);

impl std::ops::Deref for Scratch {
    type Target = std::path::Path;
    fn deref(&self) -> &std::path::Path {
        &self.0
    }
}

impl AsRef<std::path::Path> for Scratch {
    fn as_ref(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(crate::stamps::dir_for(&self.0));
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch() -> Scratch {
    let dir = std::env::temp_dir().join(format!("lico_contexts_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

fn session(dir: &std::path::Path, provider: &'static str) -> Session {
    let mut s = Session::new(format!("s{}", lico_util::random::random_hex(8)), false, dir, 1000, 100);
    s.provider = provider;
    s
}

/// The numbers and the conversations of the contexts.
fn known(s: &Session) -> Vec<(u64, Option<String>)> {
    s.contexts().into_iter().map(|c| (c.number, c.conversation)).collect()
}

fn of_line(s: &Session) -> Vec<String> {
    s.window_after(-1).into_iter().map(|(_, line)| String::from_utf8_lossy(&line).to_string()).filter(|l| l.starts_with(LINE)).collect()
}

fn named(all: &[(u64, &str)]) -> Vec<(u64, Option<String>)> {
    all.iter().map(|(n, c)| (*n, Some(*c).filter(|c| !c.is_empty()).map(str::to_string))).collect()
}

#[test]
fn a_session_begins_in_context_0_and_each_new_one_is_one_more_with_a_line_that_says_who_it_is() {
    let dir = scratch();
    let mut s = session(&dir, "claude");
    s.holds("c0");
    s.answered_by("model-a");
    s.answered_by("model-a");
    s.answered_by("model-b");
    assert_eq!(known(&s), named(&[(0, "c0")]));
    s.begins_context(Begins::HandedOver);
    assert_eq!(known(&s), named(&[(0, "c0"), (1, "")]), "Claude has not named the new conversation, and the session stands on the one before");
    s.holds("c1");
    s.answered_by("model-b");
    assert_eq!(known(&s), named(&[(0, "c0"), (1, "c1")]));
    assert_eq!(of_line(&s), ["[new context] #1 / Claude / The conversation goes on from here with an empty context; its last turns were handed over."]);
    let all = s.contexts();
    assert_eq!((all[0].models.clone(), all[1].models.clone()), (vec!["model-a".to_string(), "model-b".into()], vec!["model-b".to_string()]));
    assert!(all[0].ended.is_some() && all[1].ended.is_none() && all[1].began >= all[0].began);
    s.begins_context(Begins::Emptied);
    s.holds("c2");
    assert_eq!(of_line(&s)[1], "[new context] #2 / Claude / The conversation was emptied: nothing of it was handed over.");
    assert_eq!(of(&s.contexts(), "claude", "c1").map(|of| (of.first, of.last.number)), Some((1, 1)));
    assert!(of(&s.contexts(), "claude", "other").is_none() && of(&s.contexts(), "codex", "c1").is_none(), "what is not known has no number");
    // agy that goes on in its conversation (made shorter, M36-P08): same conversation, next number
    let mut agy = session(&dir, "agy");
    agy.holds("a0");
    agy.going_on = true;
    agy.begins_context(Begins::Shortened);
    agy.going_on = false;
    assert_eq!(known(&agy), named(&[(0, "a0"), (1, "a0")]));
    assert_eq!(of(&agy.contexts(), "agy", "a0").map(|of| of.number()), Some("#0-#1".into()));
    assert_eq!(of_line(&agy), ["[new context] #1 / agy / The conversation goes on from here in a short context, in the same program; its last turns were handed over."]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The steps of `renewed` for Codex: the new thread is named before it is certain that the change comes to its end.
#[test]
fn while_the_program_is_changed_the_context_keeps_its_conversation_and_a_change_that_fails_raises_nothing() {
    let dir = scratch();
    let mut s = session(&dir, "codex");
    s.codex_thread = Some("t0".into()); // (brought back by its number, which nobody named since)
    s.going_on = true;
    let before = s.codex_thread.take();
    s.went_on(before);
    s.holds("t1");
    assert_eq!(known(&s), named(&[(0, "t0")]));
    s.codex_thread = Some("t0".into());
    s.went_on(None);
    s.going_on = false;
    assert_eq!((known(&s), of_line(&s).len()), (named(&[(0, "t0")]), 0), "it is where it was");
    s.going_on = true;
    let before = s.codex_thread.take();
    s.went_on(before);
    s.holds("t2");
    s.begins_context(Begins::HandedOver);
    s.going_on = false;
    assert_eq!(known(&s), named(&[(0, "t0"), (1, "t2")]));
    let _ = std::fs::remove_dir_all(&dir);
}

/// What agy does with `/compact` (M36-P08): the program goes on in the conversation it is in, made shorter, and the context is another one.
#[test]
fn two_contexts_can_be_in_one_conversation() {
    let dir = scratch();
    let mut s = session(&dir, "agy");
    s.holds("a0");
    s.begins_context(Begins::HandedOver);
    assert_eq!(known(&s), named(&[(0, "a0"), (1, "")]));
    s.holds("a0");
    assert_eq!((known(&s), s.earlier.len()), (named(&[(0, "a0"), (1, "a0")]), 0));
    let of = of(&s.contexts(), "agy", "a0").unwrap();
    assert_eq!((of.first, of.last.number), (0, 1));
    let mut local = session(&dir, "local");
    let id = local.id.clone();
    local.begins_context(Begins::HandedOver);
    assert_eq!(known(&local), named(&[(0, &id), (1, &id)]), "a local model has no number for its conversation: it is the session's");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn another_account_begins_a_context_and_the_one_before_keeps_its_own() {
    let dir = scratch();
    let mut s = session(&dir, "claude");
    s.account = Some("a1".into());
    s.holds("c0");
    let before = s.codex_thread.take();
    s.went_on(before);
    s.account = Some("a2".into());
    s.begins_context(Begins::OtherAccount(Some("a1".into())));
    s.holds("c1");
    let all = s.contexts();
    assert_eq!(all.iter().map(|c| (c.number, c.account.as_deref(), c.conversation.as_deref())).collect::<Vec<_>>(), [(0, Some("a1"), Some("c0")), (1, Some("a2"), Some("c1"))]);
    assert!(of_line(&s)[0].starts_with("[new context] #1 / Claude / The account was changed"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn another_program_goes_on_counting() {
    let dir = scratch();
    let (mut old, mut new) = (session(&dir, "claude"), session(&dir, "codex"));
    old.holds("c0");
    old.begins_context(Begins::HandedOver);
    old.holds("c1");
    new.codex_thread = Some("t0".into());
    new.counts_on_from(old.contexts());
    new.begins_context(Begins::HandedOver);
    assert_eq!(new.contexts().iter().map(|c| (c.number, c.provider.as_str(), c.conversation.as_deref(), c.ended.is_some())).collect::<Vec<_>>(), [(0, "claude", Some("c0"), true), (1, "claude", Some("c1"), true), (2, "codex", Some("t0"), false)]);
    assert!(of_line(&new)[0].starts_with("[new context] #2 / Codex / "));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_was_not_counted_yet_has_no_number_until_it_is() {
    let dir = scratch();
    let mut s = session(&dir, "claude");
    s.counts_on_from(Vec::new());
    s.begins_context(Begins::HandedOver);
    assert_eq!((of_line(&s), s.contexts().len()), (vec!["[new context] The conversation goes on from here with an empty context; its last turns were handed over.".to_string()], 0));
    s.counted_from(vec![Context { number: 7, ..Context::default() }]);
    s.counted_from(vec![Context { number: 3, ..Context::default() }]);
    s.begins_context(Begins::HandedOver);
    assert_eq!(s.contexts().iter().map(|c| c.number).collect::<Vec<_>>(), [7, 8]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_line_is_told_from_any_other_and_an_old_one_has_no_number() {
    for (said, number) in [(line(Some(24), "agy", &Begins::HandedOver), Some(Some(24))), (line(None, "agy", &Begins::HandedOver), Some(None)), ("[agent] [new context] #3 / x".into(), None), ("[new context]".into(), None), ("[new context] #x / Claude".into(), Some(None))] {
        assert_eq!(begun_by(said.as_bytes()), number, "{said}");
    }
}

#[test]
fn the_registry_keeps_a_bounded_list_and_takes_no_entry_that_cannot_be_right() {
    let mut all = vec![Context { began: 1, ..Context::default() }];
    for n in 1..=(MOST as u64 + 5) { after(&mut all, n, n); }
    assert_eq!((all.len(), all[0].number, all.last().unwrap().number), (MOST, 6, MOST as u64 + 5));
    for c in &mut all { c.provider = "claude".into(); }
    (all[0].account, all[0].conversation) = (Some("a1".into()), Some("c1".into()));
    all[0].takes_model("m");
    assert_eq!(read(&written(&all)), all);
    assert!(read(&Value::Null).is_empty(), "a registry of before");
    let odd = json!([{"number": 2, "provider": "claude", "began": 5}, {"number": 2, "provider": "claude"}, {"number": 1, "provider": "claude"}, "x", {"provider": "claude"}, {"number": 4, "provider": "codex", "began": 9, "models": ["", "a\nb", "good", 7]}]);
    let read = read(&odd);
    assert_eq!(read.iter().map(|c| (c.number, c.ended, c.models.len())).collect::<Vec<_>>(), [(2, Some(9), 0), (4, None, 1)]);
    let mut one = Context::default();
    for n in 0..20 { one.takes_model(&format!("m{n}")); }
    assert!(one.models.len() == 8 && !one.takes_model(&"x".repeat(81)));
}

#[test]
fn a_restart_keeps_the_number_and_a_line_that_was_written_before_the_registry_was_is_right() {
    let dir = scratch();
    let mut s = session(&dir, "claude");
    s.holds("c0");
    let kept_before = s.contexts();
    s.begins_context(Begins::HandedOver);
    s.answered_by("m1");
    let id = s.id.clone();
    let entry = |contexts: Vec<Context>, conversation: &str, account: Option<&str>, earlier: Vec<Earlier>| crate::kept::Entry {
        session: id.clone(), provider: "claude".into(), generation: 1, account: account.map(str::to_string), credential_generation: 0, provider_session: Some(conversation.to_string()).filter(|c| !c.is_empty()), state_at: 1, last_active_at: 1, auto_title: None, mode: "auto",
        account_removed: false, settings: Default::default(), tokens: None, tab_closed: false, waiting: vec![], keeps_waiting: false, made_by: None, earlier, contexts, hops: (0, 0),
    };
    let again = Session::recovered(&entry(read(&written(&s.contexts())), "c0", None, vec![]), &dir, 1000, 100).0;
    assert_eq!(again.contexts(), s.contexts());
    let behind = Session::recovered(&entry(kept_before, "c0", None, vec![]), &dir, 1000, 100).0;
    assert_eq!(known(&behind), named(&[(0, "c0"), (1, "")]));
    assert!(behind.contexts()[1].began > 0 && behind.contexts()[0].ended.is_some());
    // a host that ended in the middle of a change of a session with an account finds it in the conversation it was in
    let before = |account: Option<&str>| vec![Earlier { provider: "claude".into(), account: account.map(str::to_string), conversation: "c0".into() }];
    let held = |account: Option<&str>, of: Option<&str>| Session::recovered(&entry(vec![], "", account, before(of)), &dir, 1000, 100).0.codex_thread;
    assert_eq!((held(Some("a1"), Some("a1")), held(Some("a1"), None), held(None, None)), (Some("c0".to_string()), None, Some("c0".to_string())));
    // one that was given an account, be it the one it had, is over with that conversation
    s.begins_context(Begins::OtherAccount(Some("a1".into())));
    let held = |account: Option<&str>, of: Option<&str>| Session::recovered(&entry(vec![], "", account, before(of)), &dir, 1000, 100).0.codex_thread;
    assert_eq!(held(Some("a1"), Some("a1")), None);
    let over = Session::recovered(&entry(s.contexts(), "", Some("a1"), before(Some("a1"))), &dir, 1000, 100).0;
    assert_eq!(known(&over), named(&[(0, "c0"), (1, ""), (2, "")]));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_status_names_the_one_that_goes_on_and_the_newest_before_it() {
    let mut all = vec![Context { began: 1, ..Context::default() }];
    assert_eq!(status(&all).unwrap()["before"], Value::Null);
    for n in 1..=9 { after(&mut all, n, n * 10); }
    let said = status(&all).unwrap();
    assert_eq!((said["number"].as_u64(), said["since"].as_u64(), said["before"].as_array().unwrap().len()), (Some(9), Some(90), SHOWN));
    assert_eq!((said["before"][0]["number"].as_u64(), said["before"][0]["until"].as_u64()), (Some(8), Some(90)));
    assert!(status(&[]).is_none());
}

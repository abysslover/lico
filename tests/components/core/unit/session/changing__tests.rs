use super::super::Origin;
use super::*;

struct Scratch(std::path::PathBuf);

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

fn session() -> (Session, Scratch) {
    let dir = std::env::temp_dir().join(format!("lico_changing_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    (Session::new("s0000000000000052".to_string(), false, &dir, 100, 100), Scratch(dir))
}

fn said(s: &mut Session, id: &str, text: &str, origin: Origin) {
    s.record_input(id, text, origin, 5);
    s.wait(id, text.to_string());
}

#[test]
fn a_session_whose_program_is_changed_stands_and_keeps_what_it_holds_until_there_is_a_program() {
    let (mut s, dir) = session();
    s.set_busy(true);
    s.peer_turn.begin_call("asks", Some("c1".into()), 1);
    s.record_input("r1", "a question", Origin::Session(1), 5);
    said(&mut s, "r2", "/compact", Origin::Person);
    said(&mut s, "r3", "and this", Origin::Person);
    s.peer_turn.deferred_replies.push_back(crate::peer_turn::DeferredReply { request_id: "p1".into(), send_text: "held".into(), shown_text: "held".into(), reply_slot: Some(("helps".into(), "c2".into(), 1)) });
    (s.going_on, s.keeps_waiting) = (true, false);
    s.set_state(State::Disconnected);
    assert!(s.state == State::Disconnected && s.stands() == State::Running && s.peer_turn.is_answering("asks") && s.peer_turn.deferred_replies.len() == 1);
    s.set_state(State::Exited);
    assert!(s.state == State::Disconnected, "a new program that does not start ends no session");
    s.needs_no_compact();
    assert_eq!((s.waiting.len(), s.peer_turn.turns.len()), (1, 2), "the shortening is gone, with its turn");
    assert!(s.window_after(-1).iter().any(|(_, line)| line.starts_with(b"[not sent] /compact")));
    // no program came: the reply that was held back waits like the others, and keeps its call
    s.waiting.insert(0, ("g".into(), "go on".into()));
    s.keep_all();
    s.going_on = false;
    assert!(s.stands() == State::Disconnected && s.keeps_waiting && s.peer_turn.is_answering("asks"));
    assert_eq!(s.waiting.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["g", "r3", "p1"]);
    assert_eq!(s.peer_turn.turns.iter().map(|turn| turn.carried.is_some()).collect::<Vec<_>>(), [false, false, true]);
    // the end of a program in any other case lets go of the exchange, and one that is deleted is gone
    s.set_state(State::Running);
    s.set_state(State::Disconnected);
    assert!(!s.peer_turn.is_answering("asks"));
    s.drop_waiting();
    assert!(s.waiting.is_empty() && !s.keeps_waiting);
    (s.going_on, s.purged) = (true, true);
    s.set_state(State::Exited);
    assert!(s.stands() == State::Exited);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn another_session_takes_over_what_waits_and_what_is_owed_before_what_was_said_to_it_already() {
    let ((mut old, dir), (mut new, other)) = (session(), session());
    old.set_busy(true);
    old.peer_turn.begin_call("asks", Some("c1".into()), 1);
    old.record_input("r1", "a question", Origin::Session(1), 5);
    said(&mut old, "r2", "that waits", Origin::Person);
    old.peer_turn.deferred_replies.push_back(crate::peer_turn::DeferredReply { request_id: "p1".into(), send_text: "held".into(), shown_text: "held".into(), reply_slot: None });
    new.going_on = true;
    new.peer_turn.begin_call("asks", Some("c2".into()), 1);
    said(&mut new, "n1", "asked of the new one", Origin::Session(1));
    // each of them asked the person for something, under the same number
    let request = |who: &str| { let total = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)); crate::pending_state::Record { id: 1, tool: "send", target: "s2".into(), who: who.into(), text: String::new(), expires: 9, _held: crate::pending_state::Held { total, bytes: 0 } } };
    for (s, who) in [(&mut old, "of the old"), (&mut new, "of the new")] {
        s.pending.records.push(request(who));
        s.approvals.push((1, who.into()));
        s.approval_counter = 1;
    }
    old.approvals.push((7, "run: ls".into())); // (of the program, which is gone)
    old.pending.keeps.push(("history", "s3".into()));
    let holds = old.gives_all();
    assert!(old.waiting.is_empty() && old.peer_turn.owes_nothing() && old.pending.records.is_empty() && old.approvals.is_empty());
    new.takes_all(holds);
    assert_eq!(new.approvals, [(1, "of the new".to_string()), (2, "of the old".to_string())], "two cards, and neither is answered for the other");
    assert_eq!(new.pending.records.iter().map(|asked| (asked.id, asked.who.as_str())).collect::<Vec<_>>(), [(1, "of the new"), (2, "of the old")]);
    assert_eq!((new.approval_counter, new.pending.keeps.clone()), (2, vec![("history", "s3".to_string())]), "and what the person allowed stays allowed");
    new.waiting.insert(0, ("c".into(), "the hand-over".into()));
    new.peer_turn.goes_over(new.waiting.len());
    assert_eq!(new.waiting.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["c", "r2", "p1", "n1"]);
    assert_eq!(new.peer_turn.active.as_ref().and_then(|asked| asked.1.as_deref()), Some("c1"), "the first turn answers what the old session was asked");
    assert_eq!(new.peer_turn.turns.iter().map(|turn| turn.ask.as_ref().and_then(|ask| ask.1.clone())).collect::<Vec<_>>(), [None, None, None, Some("c2".to_string())]);
    assert!(new.input_state("r2").is_some(), "the same request is not taken twice");
    let _ = (std::fs::remove_dir_all(&dir), std::fs::remove_dir_all(&other));
}

#[test]
fn a_session_that_the_person_closes_while_its_program_is_changed_is_closed() {
    let (mut s, dir) = session();
    s.peer_turn.begin_call("asks", Some("c1".into()), 1);
    said(&mut s, "r1", "that waits", Origin::Person);
    (s.going_on, s.opened, s.keeps_waiting) = (true, true, true);
    assert!(s.stands() == State::Running && s.opened);
    s.set_state(State::Disconnected);
    assert_eq!(crate::core::state_name(&s), "running", "nobody is to open it again meanwhile");
    s.closes = true;
    assert_eq!(crate::core::state_name(&s), "disconnected");
    assert!(s.stands() == State::Disconnected && !s.opened, "nothing is taken for it any more, and the next program has to say itself that it is there");
    s.ends_closed();
    assert!(!s.keeps_waiting && !s.peer_turn.is_answering("asks"), "as every session that is closed: its next start begins with nothing");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_can_not_be_kept_is_said() {
    let (mut s, dir) = session();
    assert!(s.wait("r1", "x".into()) && !s.wait("r2", "x".repeat(super::super::MAX_WAITING_BYTES)));
    let _ = std::fs::remove_dir_all(&dir);
}

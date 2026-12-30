use super::*;
use crate::session::Origin;

fn session(dir: &std::path::Path) -> Session {
    Session::new("s0000000000000051".to_string(), false, dir, 100, 100)
}

#[test]
fn what_a_session_holds_in_memory_is_the_same_after_it_was_handed_over() {
    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(crate::stamps::dir_for(&self.0));
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let dir = Scratch(std::env::temp_dir().join(format!("lico_handed_{}", lico_util::random::random_hex(6))));
    let dir = &dir.0;
    std::fs::create_dir_all(dir).unwrap();
    let mut old = session(&dir);
    old.set_busy(true);
    (old.busy_since, old.background, old.resting, old.model) = (77, 2, true, Some("m".into()));
    old.peer_turn.begin_call("s2", Some("c1".into()), 2);
    old.record_input("r1", "a question", Origin::Session(1), 5);
    old.advance_input("r1", InputState::Observed);
    old.record_input("r2", "wait", Origin::Person, 6);
    old.peer_turn.push_line("the answer so far");
    old.approvals.push((3, "run: ls".into()));
    old.approval_counter = 3;
    let held = Arc::new(AtomicUsize::new(4));
    old.pending.records.push(Record { id: 2, tool: "send", target: "s2".into(), who: "w".into(), text: "four".into(), expires: 9, _held: Held { total: held.clone(), bytes: 4 } });
    old.pending.keeps.push(("history", "s3".into()));
    old.pending.grants.give("capture", "screen", 1000);
    old.offered = Offered { ready: true, models: vec![Model { id: "a".into(), name: "A".into(), efforts: vec!["low".into()] }], model: None, effort: Some("low".into()), said: Said { commands: vec![Command { insert: "/x".into(), about: "b".into(), hint: String::new() }], ultracode: Some(false), defaults: vec![("a".into(), "low".into())], goal: lico_offered::Goal::of(&json!({"objective": "o", "status": "usageLimited"})) } };
    old.choice = lico_offered::Waits { effort: Some("low".into()), ultracode: Some(true), ..Default::default() };
    (old.going_on, old.begins_anew, old.went_on_from, old.cut, old.keeps_waiting) = (true, true, 4, true, true);
    (old.closes, old.codex_thread, old.emptying) = (true, Some("new".into()), Some(3));
    (old.gone_over, old.stopping) = (true, true);
    old.told = Some(("c-1".into(), "the hand-over".into()));
    let said = old.hand_over();
    let now_held = Arc::new(AtomicUsize::new(0));
    let mut new = session(&dir);
    new.next_seq = old.next_seq;
    (new.provider, new.codex_thread) = ("codex", Some("before".into())); // (from the registry)
    new.take_over(&serde_json::from_str(&said.to_string()).unwrap(), &now_held);
    assert_eq!(new.hand_over(), said, "every word of it");
    assert!(new.codex_thread.as_deref() == Some("new") && new.earlier.last().is_some_and(|e| e.conversation == "before"), "the new conversation, and the one before it to go back to");
    assert_eq!((new.busy, new.busy_since, new.background, new.resting), (true, 77, 2, true));
    assert!(new.input_state("r1") == Some(InputState::Observed) && new.input_state("r2") == Some(InputState::Accepted) && new.input_state("r3").is_none(), "an input that was taken is not taken twice");
    assert!(new.peer_turn.is_answering("s2") && new.peer_turn.person_since_hang_up && new.peer_turn.reply_buf == "the answer so far");
    assert_eq!(now_held.load(Ordering::Relaxed), 4, "the text that waits is counted again");
    assert!(new.pending.grants.take("capture", "screen", 1001) && new.pending.keeps == vec![("history", "s3".to_string())]);
    assert!(new.gone_over && new.stopping && new.going_on && new.begins_anew && new.went_on_from == 4 && new.cut && new.keeps_waiting && new.closes && new.emptying == Some(3) && new.told.as_ref().is_some_and(|told| told.1 == "the hand-over"), "a change of the program is known to be under way");
    // a program that is being changed does not go over, all that the session holds does
    let mut over = session(&dir);
    over.next_seq = old.next_seq;
    over.take_over(&serde_json::from_str(&old.hand_over_change().to_string()).unwrap(), &now_held);
    assert!(!over.busy && over.background == 0 && !over.resting && over.going_on, "nothing runs in it");
    assert!(over.peer_turn.is_answering("s2") && over.approvals == old.approvals && over.pending.records.len() == 1 && over.input_state("r2") == Some(InputState::Accepted), "what it owes and what waits for the person");
    let mut bare = session(&dir);
    bare.take_over(&json!({}), &now_held);
    assert!(!bare.busy && !bare.going_on && bare.told.is_none() && bare.finished_seq == -1 && bare.approvals.is_empty(), "nothing said is the usual state");
    let _ = std::fs::remove_dir_all(&dir);
}

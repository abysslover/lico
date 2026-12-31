use super::*;
use crate::test_support::{world, ONE};
use lico_core::session::State;

#[test]
fn what_is_written_while_the_program_is_changed_waits_and_goes_to_the_new_one_in_order_also_with_the_earlier_generation() {
    let w = world(&[ONE]);
    w.with(ONE, |s| (s.state, s.going_on, s.went_on_from, s.generation) = (State::Disconnected, true, 1, 2)); // the earlier program has ended and the new one is not there yet
    for (id, text, generation) in [("r1", "first", 1), ("r2", "second", 2)] {
        let said = send(&w.shared, ONE, Some(generation), id, text, Origin::Person, None).unwrap();
        assert_eq!((said["state"].as_str(), said["duplicate"].as_bool()), (Some("accepted"), Some(false)), "{id}");
    }
    assert_eq!(send(&w.shared, ONE, Some(1), "r1", "first", Origin::Person, None).unwrap()["duplicate"], json!(true), "the same request once more");
    assert_eq!(send(&w.shared, ONE, Some(7), "r3", "x", Origin::Person, None).unwrap_err(), "stale_generation", "any other generation is stale as ever");
    assert!(w.delivered(ONE).is_none(), "nothing is given to a program that is not there");
    w.with(ONE, |s| {
        (s.state, s.going_on) = (State::Running, false);
        hand_over(s);
        let record: Vec<String> = { s.window_after(-1).into_iter().map(|(_, bytes)| String::from_utf8_lossy(&bytes).to_string()).collect() };
        assert!(s.busy && record.iter().filter(|l| l.starts_with(">> ")).count() == 2, "each is in the record once: {record:?}");
    });
    assert_eq!((w.delivered(ONE).as_deref(), w.delivered(ONE).as_deref()), (Some("first"), Some("second")));
}

#[test]
fn what_a_change_left_with_no_program_goes_to_the_next_one_and_what_a_closed_session_held_does_not() {
    let w = world(&[ONE]);
    let refused = send_with_attachments(&w.shared, ONE, None, "p1", "look", Origin::Person, &["a".to_string()]);
    assert!(refused.is_err());
    w.with(ONE, |s| (s.state, s.going_on) = (State::Disconnected, true));
    assert_eq!(send_with_attachments(&w.shared, ONE, None, "p2", "look", Origin::Person, &["a".to_string()]).unwrap_err(), "busy", "a picture cannot wait, and that is what is said");
    send(&w.shared, ONE, None, "r1", "first", Origin::Person, None).unwrap();
    w.with(ONE, |s| { changed(s); assert!(!s.going_on && s.keeps_waiting && s.waiting.len() == 1); });
    assert_eq!(send(&w.shared, ONE, None, "r2", "x", Origin::Person, None).unwrap_err(), "session_disconnected");
    w.with(ONE, |s| s.state = State::Running);
    started(&w.shared, ONE);
    assert_eq!(w.delivered(ONE).as_deref(), Some("first"));
    w.with(ONE, |s| { assert!(!s.keeps_waiting); s.wait("r3", "later".into()); });
    started(&w.shared, ONE);
    assert!(w.delivered(ONE).is_none() && w.with(ONE, |s| s.waiting.is_empty()), "it is in the record and is not sent by itself");
}

/// While it is not known whether the conversation is emptied the program has one input at most, and no `/compact`: only then nothing can be given to the new one in another order (M36-P02).
#[test]
fn while_the_program_is_emptied_it_has_one_input_at_a_time_and_no_compact() {
    let w = world(&[ONE]);
    w.with(ONE, |s| (s.state, s.emptying) = (State::Running, Some(3)));
    for (id, text) in [("r1", "first"), ("r2", "/compact"), ("r3", "second"), ("r4", "third")] {
        assert_eq!(send(&w.shared, ONE, None, id, text, Origin::Person, None).unwrap()["state"], "accepted", "{id}");
        w.with(ONE, |s| s.set_busy(true)); // (the first of them began a turn)
    }
    let waits = |w: &crate::test_support::World| w.with(ONE, |s| s.waiting.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>());
    assert_eq!((w.delivered(ONE).as_deref(), w.delivered(ONE), waits(&w)), (Some("first"), None, ["r1", "r2", "r3", "r4"].map(String::from).to_vec()), "what the program has stays known here too");
    let ends = |id: &str| w.with(ONE, |s| { s.advance_input(id, InputState::Observed); s.set_busy(false); turn_ended(s); });
    ends("r1");
    assert_eq!((w.delivered(ONE).as_deref(), w.delivered(ONE), waits(&w)), (Some("second"), None, ["r2", "r3", "r4"].map(String::from).to_vec()));
    // the sign came: all goes over, and is kept until it is taken up
    w.with(ONE, |s| {
        s.advance_input("r3", InputState::Observed);
        s.set_busy(false);
        (s.emptying, s.going_on) = (None, true);
        s.needs_no_compact();
        changed(s);
        assert!(s.gone_over && !s.going_on && s.waiting.len() == 1, "{:?}", s.waiting);
    });
    assert_eq!((w.delivered(ONE).as_deref(), w.delivered(ONE)), (Some("third"), None));
    assert!(w.with(ONE, |s| { s.advance_input("r4", InputState::Observed); s.waiting.is_empty() && !s.gone_over }));
}

/// A program of a driver kind: what it was given, whether that joins the turn, and how it stands.
struct Program(std::sync::Arc<std::sync::Mutex<(Vec<String>, lico_driver::Stand)>>);

impl lico_driver::Link for Program {
    fn send_input(&mut self, _: &str, text: &str) -> Result<(), &'static str> {
        self.0.lock().unwrap().0.push(format!("own {text}"));
        Ok(())
    }
    fn join_input(&mut self, _: &str, text: &str) -> Result<(), &'static str> {
        self.0.lock().unwrap().0.push(format!("joins {text}"));
        Ok(())
    }
    fn stand(&self) -> lico_driver::Stand {
        self.0.lock().unwrap().1
    }
    fn stop(&mut self) {}
    fn purge(&mut self) {}
    fn no_answers(&mut self, request_ids: Vec<String>) {
        self.0.lock().unwrap().0.push(format!("no answers {}", request_ids.join(" ")));
    }
    fn interrupt(&mut self) -> Result<(), &'static str> {
        self.0.lock().unwrap().0.push("stops".into());
        Ok(())
    }
    fn takes_images(&self) -> bool {
        true
    }
    fn alive(&self) -> bool {
        true
    }
}

/// agy gets nothing while its conversation is made short, but the answer to a question of its own; then what waited goes into the turn that is open, and what another session asked behind it (M36-P08).
#[test]
fn while_the_conversation_of_agy_is_made_short_only_the_answer_to_its_question_reaches_it() {
    let w = world(&[ONE]);
    let program = Program(Default::default());
    let (given, asks) = (program.0.clone(), |given: &std::sync::Mutex<(Vec<String>, lico_driver::Stand)>, asks| given.lock().unwrap().1.asks = asks);
    let taken = || std::mem::take(&mut given.lock().unwrap().0);
    w.with(ONE, |s| { (s.state, s.provider, s.emptying) = (State::Running, "agy", Some(3)); s.driver = Some(Box::new(program)); s.set_busy(true); s.peer_turn.on_record_input(true); });
    for (id, text) in [("r1", "first"), ("r2", "/compact")] { send(&w.shared, ONE, None, id, text, Origin::Person, None).unwrap(); }
    w.with(ONE, |s| { s.peer_turn.begin_call("s1", None, 1); });
    send(&w.shared, ONE, None, "r3", "a question", Origin::Session(1), None).unwrap();
    w.with(ONE, |s| hand_over(s));
    assert!(taken().is_empty() && w.with(ONE, |s| s.waiting.len()) == 3);
    asks(&given, true);
    send(&w.shared, ONE, None, "r4", "left", Origin::Person, None).unwrap();
    assert_eq!(taken(), ["joins left"]);
    send(&w.shared, ONE, None, "r5", "/compact", Origin::Person, None).unwrap();
    assert!(taken().is_empty(), "it is no answer");
    asks(&given, false);
    w.with(ONE, |s| { s.advance_input("r4", InputState::Observed); s.peer_turn.merge_steered_turn(); s.emptying = None; s.needs_no_compact(); changed_in_a_turn(s); });
    assert_eq!(taken(), ["joins first", "own a question"]);
    assert!(w.with(ONE, |s| s.busy && s.waiting.len() == 2 && s.peer_turn.turns.len() == 3 && s.peer_turn.turns[2].own), "kept until the program takes them");
    // with nothing under way a question of the program keeps a `/compact` waiting, and the session is not at work for it
    w.with(ONE, |s| { s.waiting.clear(); s.set_busy(false); });
    asks(&given, true);
    send(&w.shared, ONE, None, "r6", "/compact", Origin::Person, None).unwrap();
    assert_eq!((taken(), w.with(ONE, |s| (s.busy, s.compaction()))), (vec!["own /compact".to_string()], (false, Some("waits"))));
}

/// What was left for agy while its conversation was made short, or its program was started again, is no answer to a question that it asked, and goes in the order it was written (M36-P08).
#[test]
fn what_waited_is_no_answer_to_agy_and_keeps_its_place_and_its_turn() {
    let w = world(&[ONE]);
    let program = Program(Default::default());
    let given = program.0.clone();
    let taken = || std::mem::take(&mut given.lock().unwrap().0);
    w.with(ONE, |s| { (s.state, s.provider, s.emptying) = (State::Running, "agy", Some(3)); s.driver = Some(Box::new(program)); });
    // the person stops agy, which has no turn open and is still at the `/compact`
    assert_eq!((interrupt(&w.shared, ONE, w.with(ONE, |s| s.generation as i64)).unwrap()["state"].as_str(), taken()), (Some("stopping"), vec!["stops".to_string()]));
    // a picture is not taken past the words that come before it, and is one that the sender still has
    assert_eq!(send_with_attachments(&w.shared, ONE, None, "p1", "look", Origin::Person, &["a".to_string()]).unwrap_err(), "busy");
    w.with(ONE, |s| { for (id, text) in [("r1", "first"), ("r2", "/compact"), ("r3", "second")] { s.peer_turn.on_record_input(true); assert!(s.wait(id, text.into())); } });
    given.lock().unwrap().1.asks = true;
    w.with(ONE, |s| { s.set_busy(true); hand_over(s) });
    assert!(taken().is_empty() && w.with(ONE, |s| s.waiting.len()) == 3, "nothing goes until its conversation is short, also with a question open");
    assert_ne!(send_with_attachments(&w.shared, ONE, None, "p2", "look", Origin::Person, &["a".to_string()]).unwrap_err(), "busy", "a picture may be the answer");
    w.with(ONE, |s| { s.emptying = None; changed_in_a_turn(s); });
    assert_eq!(taken(), ["no answers r1 r2 r3", "joins first", "own /compact", "joins second"]);
    // a program that was started again: nothing of the turns before is left
    given.lock().unwrap().1.asks = false;
    w.with(ONE, |s| {
        s.waiting.clear();
        s.set_busy(false);
        s.peer_turn = Default::default();
        for (id, text) in [("r4", "third"), ("r5", "fourth")] { assert!(s.wait(id, text.into())); }
        hand_over(s);
        assert!(s.busy && s.peer_turn.turns.len() == 2, "each has a turn");
    });
    assert_eq!(taken(), ["joins third", "joins fourth"], "in one row: a later word of the person cannot go past them");
    // what another session wrote stays behind what it asked, as it was written; the words of the person go into the turn that runs, as always
    w.with(ONE, |s| {
        s.waiting.clear();
        s.peer_turn = Default::default();
        s.peer_turn.on_record_input(true);
        s.peer_turn.begin_call("other", Some("call-1".into()), 1);
        s.peer_turn.on_record_question();
        for _ in 0..2 { s.peer_turn.on_record_input(true); }
        for (id, text) in [("r6", "asked"), ("r7", "[from session 'other' (s1) | message]\nsent"), ("r8", "third")] { assert!(s.wait(id, text.into())); }
        changed_in_a_turn(s);
    });
    assert_eq!(taken(), ["own asked", "own [from session 'other' (s1) | message]\nsent", "joins third"]);
}

#[test]
fn a_session_that_the_person_closes_during_the_change_takes_nothing_more_and_starts_later_with_nothing() {
    let w = world(&[ONE]);
    w.with(ONE, |s| (s.state, s.going_on) = (State::Disconnected, true));
    send(&w.shared, ONE, None, "r1", "first", Origin::Person, None).unwrap();
    w.with(ONE, |s| s.closes = true);
    assert_eq!(send(&w.shared, ONE, None, "r2", "x", Origin::Person, None).unwrap_err(), "session_disconnected", "nobody is told that it will be read");
    w.with(ONE, |s| { changed(s); assert!(!s.going_on && !s.closes && !s.keeps_waiting && s.state == State::Disconnected); s.state = State::Running; });
    started(&w.shared, ONE);
    assert!(w.delivered(ONE).is_none(), "work that the person ended does not begin again by itself");
}

/// The session that a change makes is nobody's before it goes on: found by its number, for its own program, and in no list and no registry. What is written to it is refused, not lost.
#[test]
fn a_session_that_is_made_for_another_one_is_told_to_nobody_and_takes_no_input() {
    let w = world(&[ONE]);
    let aside = std::sync::Arc::new(std::sync::Mutex::new(lico_core::session::Session::new("s00000000000a51de".into(), false, &std::env::temp_dir(), 100, 100)));
    { let mut s = aside.lock().unwrap(); (s.state, s.going_on, s.made_for_it) = (State::Running, true, true); }
    lico_core::core::keep_aside(aside.clone());
    assert!(lico_core::core::find(&w.shared, "s00000000000a51de").is_some() && w.shared.sessions.read().unwrap().len() == 1);
    assert_eq!(send(&w.shared, "s00000000000a51de", None, "r1", "x", Origin::Person, None).unwrap_err(), "unknown_session");
    assert!(aside.lock().unwrap().waiting.is_empty());
    lico_core::core::aside_no_more(&aside);
    assert!(lico_core::core::find(&w.shared, "s00000000000a51de").is_none());
}

#[test]
fn resolve_image_tokens_expands_wire_text_while_keeping_transcript_clean() {
    struct CapLink(Arc<std::sync::Mutex<Vec<(String, usize)>>>, bool);
    impl lico_driver::Link for CapLink {
        fn send_input(&mut self, _: &str, text: &str) -> Result<(), &'static str> {
            self.0.lock().unwrap().push((text.to_string(), 0));
            Ok(())
        }
        fn takes_images(&self) -> bool { self.1 }
        fn send_input_with_images(&mut self, _: &str, text: &str, images: Vec<lico_driver::InputImage>) -> Result<(), &'static str> {
            self.0.lock().unwrap().push((text.to_string(), images.len()));
            Ok(())
        }
        fn stop(&mut self) {}
        fn purge(&mut self) {}
    }
    struct ImageHost(bool);
    impl crate::port::CallsHost for ImageHost {
        fn on_approval_needed(&self, _: &Shared, _: &str, _: Option<&str>, _: Option<&str>) {}
        fn rename_session(&self, _: &Shared, _: &str, _: &str) -> Reply { Err("unavailable") }
        fn claude_home(&self, _: &Shared, _: Option<&str>) -> Option<std::path::PathBuf> { None }
        fn pasted_take(&self, _: &Shared, _: Option<&str>, _: bool) -> Result<Option<lico_core::program::Picture>, &'static str> { Ok(None) }
        fn pasted_echo(&self, text: &str, _: Option<&lico_core::program::Picture>) -> String { text.to_string() }
        fn resolve_image_tokens(&self, _: &Shared, _: &str, text: &str) -> crate::port::ResolvedImages {
            let local_images = if self.0 {
                vec![lico_driver::InputImage { mime: "image/png".into(), data: "AA==".into(), size: 1 }]
            } else {
                Vec::new()
            };
            crate::port::ResolvedImages {
                wire_text: Some(text.replace("[image_00000001]", "[image_00000001: /work/p/.lico/images/image_00000001.png]")),
                local_images,
            }
        }
    }
    let w = world(&[ONE]);
    let log = Arc::new(std::sync::Mutex::new(Vec::new()));
    w.with(ONE, |s| s.driver = Some(Box::new(CapLink(log.clone(), true))));
    crate::port::with_host(Arc::new(ImageHost(false)), || {
        send(&w.shared, ONE, None, "img-1", "Look at [image_00000001]", Origin::Person, None).unwrap();
    });
    crate::port::with_host(Arc::new(ImageHost(true)), || {
        send(&w.shared, ONE, None, "img-2", "Vision [image_00000001]", Origin::Person, None).unwrap();
    });
    let got = log.lock().unwrap().clone();
    assert_eq!(got, vec![
        ("Look at [image_00000001: /work/p/.lico/images/image_00000001.png]".to_string(), 0),
        ("Vision [image_00000001: /work/p/.lico/images/image_00000001.png]".to_string(), 1),
    ]);
    w.with(ONE, |s| {
        let record: Vec<String> = s.window_after(-1).into_iter().map(|(_, b)| String::from_utf8_lossy(&b).into_owned()).collect();
        assert!(record.iter().any(|l| l == ">> Look at [image_00000001]"), "transcript must keep clean token: {record:?}");
        assert!(record.iter().any(|l| l == ">> Vision [image_00000001]"), "vision transcript must keep clean token: {record:?}");
    });
}

#[test]
fn host_notice_joins_running_peer_turn_and_does_not_mark_turn_own() {
    let w = world(&[ONE]);
    let program = Program(Default::default());
    let given = program.0.clone();
    let taken = || std::mem::take(&mut given.lock().unwrap().0);
    w.with(ONE, |s| {
        s.state = State::Running;
        s.driver = Some(Box::new(program));
        s.set_busy(true);
        s.peer_turn.begin_call("s1", None, 1);
        s.peer_turn.on_record_question();
        assert!(s.peer_turn.answers_a_session());
    });
    send(&w.shared, ONE, None, "h1", "[from lico | decision]\napproved", Origin::Host, None).unwrap();
    assert_eq!(taken(), ["joins [from lico | decision]\napproved"], "Origin::Host must join even when answers_a_session() is true");
    w.with(ONE, |s| {
        assert!(!s.peer_turn.turns.back().is_some_and(|t| t.own), "host notice must not set turn.own = true");
    });
    // Also verify waiting host notice in `gives` joins when re-sent.
    w.with(ONE, |s| {
        s.waiting.clear();
        s.peer_turn.on_record_input(true);
        assert!(s.wait("h2", "[from lico | decision]\nsecond".into()));
        changed_in_a_turn(s);
    });
    assert_eq!(taken(), ["joins [from lico | decision]\nsecond"], "waiting host notice must join in gives()");
    w.with(ONE, |s| {
        assert!(!s.peer_turn.turns.back().is_some_and(|t| t.own), "waiting host notice must not set turn.own = true");
    });
}

#[test]
fn flush_deferred_while_busy_and_resting_sends_all_items_with_join_input() {
    let w = world(&[ONE]);
    let program = Program(Default::default());
    let given = program.0.clone();
    w.with(ONE, |s| {
        s.state = State::Running;
        s.driver = Some(Box::new(program));
        s.set_busy(true);
        for (id, text) in [("d1", "first"), ("d2", "second"), ("d3", "third")] {
            assert!(crate::peer_reply::try_defer_peer_reply(s, id, text, text, Origin::PeerReply));
        }
        s.resting = true;
        crate::peer_reply::flush_deferred(s);
        assert!(s.peer_turn.deferred_replies.is_empty());
        assert!(s.busy && s.resting, "resting stays true while flushing");
    });
    assert_eq!(
        *given.lock().unwrap().0,
        ["joins first", "joins second", "joins third"],
        "all 3 deferred replies must use join_input when busy && resting"
    );
}

use super::*;

fn map(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

#[test]
fn a_renewal_names_the_build_it_replaces_the_program_and_its_build_and_nothing_else() {
    let ok = |v: Value| Renewal.valid("host.renew", &map(v));
    assert!(ok(json!({"op": "host.renew", "build": "a", "exe": "/x/lico", "to": "b", "v": 1, "id": "1"})));
    for bad in [
        json!({"op": "host.renew"}),
        json!({"op": "host.renew", "build": "a", "exe": "/x/lico"}),
        json!({"op": "host.renew", "build": "a", "exe": "lico", "to": "b"}),
        json!({"op": "host.renew", "build": "a", "exe": "/x/lico", "to": ""}),
        json!({"op": "host.renew", "build": 1, "exe": "/x/lico", "to": "b"}),
        json!({"op": "host.renew", "build": "a", "exe": "/x/lico", "to": "b", "args": []}),
        json!({"op": "host.renew", "build": "a", "exe": "/x/lico", "to": "b", "v": 2}),
    ] {
        assert!(!ok(bad.clone()), "{bad}");
    }
}

#[test]
fn only_a_file_of_the_owner_with_the_named_content_is_a_program_to_become() {
    use lico_os::unix::fs::PermissionsExt;
    let path = std::env::temp_dir().join(format!("lico_renew_{}", lico_util::random::random_hex(6)));
    lico_testkit::stand_in(&path, "a program");
    let id = format!("{:016x}", crate::wire::fnv1a(&b"a program"[..]).0);
    let name = path.to_str().unwrap();
    assert!(opened(name, &id).is_some());
    assert!(opened(name, "0000000000000000").is_none(), "another content than the one that was named");
    assert!(opened(std::env::temp_dir().to_str().unwrap(), &id).is_none(), "a folder");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o757)).unwrap();
    assert!(opened(name, &id).is_none(), "anybody could have written it");
    std::fs::remove_file(&path).unwrap();
    assert!(opened(name, &id).is_none(), "nothing there");
}

#[test]
fn a_program_that_does_not_say_the_form_is_not_handed_anything() {
    assert!(!reads(&File::open("/bin/false").unwrap()));
    assert!(!reads(&File::open("/bin/echo").unwrap()), "it ends well and says something else");
}

#[test]
fn the_next_build_is_started_with_the_words_of_the_first_start() {
    let args = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    assert_eq!(own_args(&args(&["lico-host", "--socket", "/s", "--hand-over", "7", "--sessions", "0"])), args(&["--socket", "/s", "--sessions", "0"]));
    assert_eq!(own_args(&args(&["lico-host", "--socket", "/s", "--hand-over", "7", "--hand-over", "9"])), args(&["--socket", "/s"]));
}

#[test]
fn a_host_that_was_not_started_as_one_is_not_renewed() {
    let world = crate::test_shared::world(&[]);
    assert_eq!(begin(&world.shared, core::build_id(), "/bin/true", "x").unwrap_err(), "option_unavailable");
}

#[test]
fn a_program_that_is_being_changed_is_waited_for_and_not_for_ever() {
    let after = |seconds: u64, requests, creates, changes| to_wait_for(Duration::from_secs(seconds), requests, creates, changes, CHANGES);
    assert!(!after(0, false, false, false) && after(1, true, false, false) && !after(3, true, false, false) && after(3, true, true, false));
    assert!(after(3, false, false, true) && after(11, true, false, true), "also when nobody waits for its answer: it goes on by itself");
    assert!(!after(13, true, true, true) && CHANGES + PROGRAMS < DEADLINE);
    assert!(to_wait_for(Duration::from_secs(1), false, false, true, Duration::from_millis(2500)));
    assert!(!to_wait_for(Duration::from_secs(3), false, false, true, Duration::from_millis(2500)));
}

/// What the build before says of a session whose program was being changed, and the session as the next build has it then.
fn next_build(world: &crate::test_shared::World, change: impl FnOnce(&mut Session)) -> Arc<Mutex<Session>> {
    let session = core::find(&world.shared, crate::test_shared::ONE).unwrap();
    let words = {
        let mut s = session.lock().unwrap();
        (s.provider, s.going_on, s.went_on_from, s.generation) = ("codex", true, 1, 2);
        change(&mut s);
        s.hand_over_change()
    };
    let mut s = session.lock().unwrap();
    (s.going_on, s.cut, s.told) = (false, false, None);
    s.take_over(&serde_json::from_str(&words.to_string()).unwrap(), crate::pending::held_text());
    drop(s);
    crate::ipc::after_a_new_build(&world.shared, &session);
    session
}

#[test]
fn a_change_that_was_not_over_when_the_new_build_came_loses_nothing_that_waits() {
    let one = crate::test_shared::ONE;
    let waits = |s: &mut Session| { s.wait("r1", "written meanwhile".into()); };
    // the earlier program had ended and there was no new one: the session is in the conversation it was in, and its next start gets all of it
    let world = crate::test_shared::world(&[one]);
    let session = next_build(&world, |s| {
        (s.state, s.codex_thread, s.cut, s.told) = (State::Disconnected, Some("before".into()), true, Some(("c-1".into(), "the hand-over".into())));
        let earlier = s.codex_thread.take();
        s.went_on(earlier);
        waits(s);
    });
    {
        let s = session.lock().unwrap();
        assert!(!s.going_on && s.keeps_waiting && s.codex_thread.as_deref() == Some("before") && s.earlier.is_empty());
        assert!(s.waiting.len() == 2 && s.waiting[0].1.contains("Go on with the work") && s.waiting[1].1 == "written meanwhile", "{:?}", s.waiting);
    }
    // the new program was there and had not been told anything
    let world = crate::test_shared::world(&[one]);
    next_build(&world, |s| { s.told = Some(("c-1".into(), "the hand-over".into())); waits(s); });
    assert_eq!([world.delivered(one), world.delivered(one)], [Some("the hand-over".to_string()), Some("written meanwhile".into())]);
}

#[test]
fn an_answer_that_is_owed_goes_over_a_new_build_that_did_not_wait_for_the_change() {
    let one = crate::test_shared::ONE;
    let two = crate::test_shared::TWO;
    let world = crate::test_shared::world(&[one, two]);
    let session = next_build(&world, |s| {
        s.set_busy(true);
        s.peer_turn.begin_call(two, Some("c1".into()), 1);
        s.record_input("r1", "a question", crate::session::Origin::Session(1), 5);
        s.peer_turn.deferred_replies.push_back(crate::peer_turn::DeferredReply { request_id: "p1".into(), send_text: "an answer that was held back".into(), shown_text: "an answer".into(), reply_slot: None });
        (s.state, s.codex_thread, s.busy) = (State::Disconnected, Some("before".into()), false);
    });
    let s = session.lock().unwrap();
    assert!(s.peer_turn.is_answering(two), "who asked still waits for it");
    assert!(s.keeps_waiting && s.waiting.iter().any(|(id, _)| id == "p1"), "{:?}", s.waiting);
}

#[test]
fn a_cut_whose_new_context_had_not_begun_goes_on_in_its_conversation() {
    let one = crate::test_shared::ONE;
    let world = crate::test_shared::world(&[one]);
    let words = crate::ipc::smooth::place(&world.shared, one).unwrap();
    std::fs::create_dir_all(words.parent().unwrap()).unwrap();
    std::fs::write(&words, "the words for a new conversation").unwrap();
    let session = next_build(&world, |s| { (s.codex_thread, s.cut) = (Some("before".into()), true); s.wait("r1", "written meanwhile".into()); });
    assert!(world.delivered(one).is_some_and(|text| text.contains("Go on with the work") && !text.contains("the words for a new")), "it knows all of it, and nobody else tells it to go on");
    assert_eq!(world.delivered(one).as_deref(), Some("written meanwhile"));
    assert!(!words.exists(), "they are for nobody");
    assert_eq!(session.lock().unwrap().codex_thread.as_deref(), Some("before"));
}

/// The settling of a session can take one out of the list: the list must not be held by the loop over it, or the new build never answers.
#[test]
fn the_list_is_free_while_each_session_is_settled_and_one_can_leave_it() {
    use crate::test_shared::{ONE, TWO};
    let world = crate::test_shared::world(&[ONE, TWO]);
    settle(&world.shared, |shared, session| {
        assert!(shared.sessions.try_write().is_ok(), "the loop holds the list");
        let (id, generation) = { let s = session.lock().unwrap(); (s.id.clone(), s.generation as i64) };
        core::session_purge(shared, &id, generation).unwrap();
    });
    assert!(world.shared.sessions.read().unwrap().is_empty());
}

#[test]
fn a_session_that_the_person_closed_during_the_change_is_closed_in_the_next_build() {
    let one = crate::test_shared::ONE;
    let world = crate::test_shared::world(&[one]);
    let session = next_build(&world, |s| {
        s.went_on(Some("before".into()));
        (s.state, s.closes, s.told) = (State::Disconnected, true, Some(("c-1".into(), "the hand-over".into())));
        s.wait("r1", "written meanwhile".into());
    });
    let s = session.lock().unwrap();
    assert!(!s.going_on && !s.closes && !s.keeps_waiting && s.state == State::Disconnected && s.codex_thread.as_deref() == Some("before"));
}

#[test]
fn whichever_way_the_program_comes_back_the_hand_over_stands_in_front_of_what_waited() {
    let one = crate::test_shared::ONE;
    let world = crate::test_shared::world(&[one]);
    let words = crate::ipc::smooth::place(&world.shared, one).unwrap();
    std::fs::create_dir_all(words.parent().unwrap()).unwrap();
    std::fs::write(&words, "the hand-over").unwrap();
    world.with(one, |s| {
        s.wait("r1", "written meanwhile".into());
        s.keeps_waiting = true;
    });
    crate::input::started(&world.shared, one); // (what the guard, the window, an agent and the mover of accounts all call)
    let said = world.delivered(one).unwrap();
    assert!(said.starts_with("the hand-over") && said.ends_with("written meanwhile"), "{said}");
}

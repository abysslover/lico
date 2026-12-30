use super::*;
use crate::session::Origin;
use crate::test_shared::{world, World, ONE, TWO};

const NEW: &str = "s00000000000be901";

/// The first session at the moment its program was ended for the change, with an input that waits, and the new one beside the list.
fn about_to(w: &World) -> (Arc<Mutex<Session>>, Arc<Mutex<Session>>) {
    w.with(ONE, |s| {
        (s.provider, s.codex_thread, s.state, s.renewing, s.going_on) = ("codex", Some("before".into()), State::Disconnected, true, true);
        s.record_input("r1", "written meanwhile", Origin::Person, 5);
        s.wait("r1", "written meanwhile".into());
    });
    let begun = Arc::new(Mutex::new(Session::new(NEW.into(), false, &w.shared.cfg.log_dir, 100, 100)));
    {
        let mut s = begun.lock().unwrap();
        (s.provider, s.codex_thread, s.state, s.going_on, s.made_for_it) = ("claude", Some("new".into()), State::Running, true, true);
    }
    core::keep_aside(begun.clone());
    (core::find(&w.shared, ONE).unwrap(), begun)
}

fn list(w: &World) -> Vec<String> {
    w.shared.sessions.read().unwrap().iter().map(|s| s.lock().unwrap().id.clone()).collect()
}

#[test]
fn what_the_person_ended_in_the_last_moment_is_not_taken_over_and_holds_what_it_held() {
    for (ends, code) in [((|s| s.closes = true) as fn(&mut Session), "session_disconnected"), (|s| s.purged = true, "unknown_session")] {
        let w = world(&[ONE, TWO]);
        let (found, begun) = about_to(&w);
        ends(&mut found.lock().unwrap());
        assert_eq!(takes_its_place(&w.shared, &found, &begun, -1, ("c-1".into(), "the hand-over".into())).unwrap_err(), code);
        assert_eq!(list(&w), [ONE, TWO]);
        assert!(found.lock().unwrap().waiting.len() == 1 && begun.lock().unwrap().waiting.is_empty());
        core::aside_no_more(&begun);
    }
}

#[test]
fn it_stands_where_the_other_stood_and_a_host_that_ends_just_then_has_the_hand_over_before_what_waited() {
    let w = world(&[TWO, ONE]);
    let (found, begun) = about_to(&w);
    (begun.lock().unwrap().settings.name, found.lock().unwrap().settings.name) = (Some("of the press".into()), Some("renamed meanwhile".into()));
    takes_its_place(&w.shared, &found, &begun, -1, ("c-1".into(), "the hand-over".into())).unwrap();
    assert_eq!(list(&w), [TWO, NEW, ONE]);
    assert_eq!(begun.lock().unwrap().settings.name.as_deref(), Some("renamed meanwhile"));
    assert!(found.lock().unwrap().waiting.is_empty() && !begun.lock().unwrap().made_for_it);
    crate::registry::save(&w.shared); // (as the tick of the host does at any moment)
    let accounts = crate::accounts::Accounts::load(&w.shared.cfg.accounts_dir).unwrap();
    let kept = crate::registry::load(&w.shared.cfg.registry_dir, &accounts).unwrap();
    let of = |id: &str| kept.iter().find(|entry| entry.session == id).unwrap();
    let new = of(NEW);
    assert_eq!(new.waiting.iter().map(|(_, text)| text.as_str()).collect::<Vec<_>>(), ["the hand-over", "written meanwhile"]);
    assert!(new.keeps_waiting && new.provider_session.as_deref() == Some("new") && new.earlier.iter().any(|e| e.conversation == "before"));
    assert!(of(ONE).waiting.is_empty() && of(ONE).provider_session.as_deref() == Some("before"));
}

use super::*;
use crate::handoff::mode_of;

/// A real start makes the folder at 0700 first (host.rs), so the save is the only maker of it here; this is what keeps its own `create` from being a wide folder if it is ever the first.
#[test]
fn the_registry_folder_and_file_are_private_when_the_save_makes_the_folder() {
    let world = crate::test_shared::world(&[]);
    let dir = world.shared.cfg.registry_dir.clone();
    assert!(!dir.exists());
    save(&world.shared);
    assert_eq!(mode_of(&dir), 0o700);
    assert_eq!(mode_of(&dir.join("sessions.json")), 0o600);
}

/// What waits is said to be kept while a program is changed and after a change with no program, and by nothing else: a host that ends in that moment and starts again has it for the next start (M36-P01).
#[test]
fn what_waits_for_a_change_of_the_program_is_kept_for_a_host_that_starts_again() {
    use crate::test_shared::{ONE, THREE, TWO};
    let world = crate::test_shared::world(&[ONE, TWO, THREE]);
    for id in [ONE, TWO, THREE] {
        world.with(id, |s| {
            (s.provider, s.codex_thread, s.going_on) = ("codex", Some(format!("conversation-{id}")), id != TWO);
            s.closes = id == THREE;
            s.wait("r1", "written meanwhile".into());
        });
    }
    save(&world.shared);
    let accounts = crate::accounts::Accounts::load(&world.shared.cfg.accounts_dir).unwrap();
    let found = load(&world.shared.cfg.registry_dir, &accounts).unwrap();
    let kept: Vec<(&str, bool, usize)> = found.iter().map(|e| (e.session.as_str(), e.keeps_waiting, e.waiting.len())).collect();
    assert_eq!(kept, [(ONE, true, 1), (TWO, false, 1), (THREE, false, 1)]);
    // and what went over to the program that runs, until it has taken it up (M36-P02)
    world.with(TWO, |s| s.gone_over = true);
    save(&world.shared);
    let found = load(&world.shared.cfg.registry_dir, &accounts).unwrap();
    assert!(found.iter().any(|e| e.session == TWO && e.keeps_waiting));
}

/// A new conversation that was not told its words is nothing to go on in: a host that ends then finds the session in the one before it, also when no number of a new one was there yet (M36-P01).
#[test]
fn a_host_that_ends_in_the_middle_of_a_change_finds_the_session_in_its_earlier_conversation() {
    use crate::test_shared::{ONE, THREE, TWO};
    let world = crate::test_shared::world(&[ONE, TWO, THREE]);
    for id in [ONE, TWO, THREE] {
        world.with(id, |s| {
            (s.provider, s.codex_thread, s.going_on) = ("codex", Some(format!("before-{id}")), true);
            let earlier = s.codex_thread.take();
            s.went_on(earlier);
            if id != ONE { s.codex_thread = Some(format!("new-{id}")); }
            if id != THREE { s.told = Some(("c-1".into(), "the hand-over".into())); }
        });
    }
    save(&world.shared);
    let accounts = crate::accounts::Accounts::load(&world.shared.cfg.accounts_dir).unwrap();
    let found: Vec<_> = load(&world.shared.cfg.registry_dir, &accounts).unwrap().iter().map(|entry| crate::session::Session::recovered(entry, &world.shared.cfg.log_dir, 100, 100).0).collect();
    let held: Vec<_> = found.iter().map(|s| (s.codex_thread.clone().unwrap(), s.earlier.len())).collect();
    assert_eq!(held, [(format!("before-{ONE}"), 0), (format!("before-{TWO}"), 0), (format!("new-{THREE}"), 1)], "the last one was told its words");
}

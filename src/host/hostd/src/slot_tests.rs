use crate::slot::*;

#[test]
fn a_slot_makes_its_value_once_and_gives_the_same_one_after() {
    let slot = Slot::default();
    let first: *const Vec<u8> = slot.get_or_init(|| vec![1u8, 2]);
    let again: *const Vec<u8> = slot.get_or_init(|| vec![9u8]);
    assert_eq!(first, again, "the second init does not run");
    assert_eq!(*slot.get_or_init(|| vec![0u8]), vec![1u8, 2]);
}

#[test]
fn a_slot_made_with_a_value_holds_it_and_ignores_an_init() {
    let slot = Slot::with(7u32);
    assert_eq!(*slot.get_or_init(|| 99u32), 7);
}

#[test]
#[should_panic(expected = "holds one type")]
fn a_slot_asked_for_another_type_is_a_fault_said_at_once() {
    let slot = Slot::with(7u32);
    let _ = slot.get_or_init(|| "other".to_string());
}

#[test]
fn a_shared_state_with_empty_slots_gives_each_module_its_own_value_made_from_the_configuration() {
    let dir = std::env::temp_dir().join(format!("lico_slots_{}", lico_util::random::random_hex(6)));
    let shared = crate::driver_hubs_tests::shared_with_empty_slots(&dir);
    // the accounts are read from the accounts folder of the configuration, once; a change through one call is seen by the next
    let made = crate::accounts::of(&shared).lock().unwrap().create("claude", "Work").unwrap();
    assert!(dir.join("accounts").join("accounts.json").exists(), "the accounts folder of the configuration is the one that was read");
    assert_eq!(crate::accounts::of(&shared).lock().unwrap().get(&made.id).map(|a| a.label.clone()), Some("Work".to_string()));
    assert!(std::ptr::eq(crate::accounts::of(&shared), crate::accounts::of(&shared)));
    // the others start empty, and are four different values behind four different slots
    assert!(crate::login::of(&shared).lock().unwrap().is_empty());
    assert_eq!(crate::clipwrite::of(&shared).waiting(), 0);
    let _ = (crate::call_room::of(&shared), crate::pane::of(&shared));
    let _ = std::fs::remove_dir_all(&dir);
}

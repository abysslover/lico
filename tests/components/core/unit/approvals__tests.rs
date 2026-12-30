use super::*;
use crate::session::Sub;

#[test]
fn a_card_of_the_host_is_cut_at_two_hundred_characters_counted_and_told_to_every_subscriber() {
    let dir = std::env::temp_dir().join(format!("lico_approvals_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = Session::new("s0000000000000041".to_string(), false, &dir, 100, 100);
    let sub = Sub::new(1 << 16);
    s.add_sub(&sub);
    s.add_card(7, "bot", &"x".repeat(300));
    assert_eq!(s.approvals, vec![(7, "x".repeat(200))], "the card is counted with the prompt cut at 200 characters");
    let told = sub.drain();
    assert_eq!(told.len(), 1, "the subscriber hears of the card once");
    assert!(told[0].contains("\"approval_id\":7") && told[0].contains("\"tool\":\"bot\"") && !told[0].contains(&"x".repeat(201)));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn waits_for_person_ignores_host_cards_and_counts_only_the_programs_own_approvals() {
    use crate::pending_state::{Held, Record};
    let dir = std::env::temp_dir().join(format!("lico_waits_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = Session::new("s0000000000000042".to_string(), false, &dir, 100, 100);
    assert!(!s.waits_for_person(), "empty session waits for nobody");
    s.pending.records.push(Record {
        id: 1,
        tool: "send",
        target: "s2".into(),
        who: "reader".into(),
        text: "hi".into(),
        expires: 999,
        _held: Held { total: std::sync::Arc::default(), bytes: 0 },
    });
    s.approvals.push((1, "host card".into()));
    assert!(!s.waits_for_person(), "a host card recorded in pending does not make the program wait");
    s.approvals.push((2, "program question".into()));
    assert!(s.waits_for_person(), "a card of the program's own makes the session wait");
    s.pending = Pending::default();
    s.approvals.retain(|(n, _)| *n == 2);
    assert!(s.waits_for_person(), "program card alone also waits");
    let _ = std::fs::remove_dir_all(&dir);
}

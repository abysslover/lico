use super::*;

#[test]
fn a_turn_that_the_person_stops_or_that_makes_the_conversation_shorter_is_no_work_to_go_on_with() {
    let mut s = Session::new("s9a9a9a9a".into(), false, &std::env::temp_dir(), 500, 20);
    assert!(!works(&s));
    s.busy = true;
    assert!(works(&s));
    s.stopping = true;
    assert!(!works(&s));
    (s.stopping, s.compacting) = (false, true);
    assert!(!works(&s));
}

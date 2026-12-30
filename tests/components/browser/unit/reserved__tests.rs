use super::*;

#[test]
fn a_port_is_denied_from_the_moment_it_is_added_until_it_is_removed_and_the_hosts_own_listeners_always_are() {
    assert!(!denied(61001));
    add(61001);
    assert!(denied(61001) && !denied(61002));
    remove(61001);
    assert!(!denied(61001), "an engine that ended frees its numbers");
    remove(61001); // removing twice is harmless
    lico_driver::note_listening(61003);
    assert!(denied(61003), "a port the host listens on is denied without any engine");
}

//! The contract of the ports the host listens on: the host notes its loopback door, an adapter asks which ports a page must never reach. The list is the process's, so this file is its own process.

use lico_driver::{listening, note_listening};

#[test]
fn a_port_the_host_notes_is_listed_once_in_the_order_it_was_noted_and_the_list_is_a_copy() {
    assert!(listening().is_empty(), "nothing is listened on before the host says so");
    note_listening(8765);
    note_listening(40001);
    note_listening(8765);
    assert_eq!(listening(), vec![8765, 40001], "a port noted twice is listed once, first noted first");

    let mut copy = listening();
    copy.push(1);
    copy.clear();
    assert_eq!(listening(), vec![8765, 40001], "what the caller does to its copy does not reach the port");
}

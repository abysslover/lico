//! A spawn before the host has started its spawner is a programming error, as it always was: the host calls `init_spawner` once, first.

use std::process::Command;

#[test]
#[should_panic(expected = "spawner")]
fn a_spawn_before_the_spawner_was_started_panics() {
    let _ = lico_procs::spawn_agent(Command::new("true"));
}

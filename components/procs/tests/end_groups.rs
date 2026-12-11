//! The stop of every provider: one test, alone in its process, because `end_listed_groups` ends the group of every provider the process has noted, and another test's would be among them.

mod common;

use std::io::BufRead;
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, Stdio};
use std::time::Duration;

use common::{alive, eventually, group_of};
use lico_procs::{end_listed_groups, init_spawner, note_provider, spawn_agent, spawn_provider_process};

fn sleeping(seconds: &str) -> Command {
    let mut command = Command::new("sleep");
    command.arg(seconds);
    command
}

#[test]
fn the_stop_ends_the_group_of_every_noted_provider_with_what_it_started_and_nothing_else() {
    init_spawner();
    // a provider that starts a helper of its own and says its pid
    let mut command = Command::new("sh");
    command.args(["-c", "sleep 60 & echo $!; wait"]).stdout(Stdio::piped());
    let mut provider = spawn_provider_process(command).unwrap();
    let helper: u32 = std::io::BufReader::new(provider.stdout.take().unwrap()).lines().next().unwrap().unwrap().trim().parse().unwrap();
    assert_eq!(group_of(helper), provider.id(), "the helper is in the provider's group");
    // a process of this host that was never noted, and one that was noted but does not lead a group
    let mut unnoted = spawn_agent(sleeping("60")).unwrap();
    let mut follower = spawn_agent(sleeping("60")).unwrap();
    note_provider(follower.id());
    assert_eq!(group_of(follower.id()), group_of(std::process::id()), "it is in this test's group: a signal to its group would reach this test as well");

    end_listed_groups();

    let status = provider.wait().unwrap();
    assert_eq!(status.signal(), Some(9), "the provider is ended with SIGKILL");
    eventually("the helper of the provider is ended with its group", Duration::from_secs(5), || !alive(helper));
    assert!(alive(unnoted.id()), "a process that was not noted is not touched");
    assert!(alive(follower.id()), "a noted process that does not lead its group is not touched either: no signal goes to this test's own group");
    for child in [&mut unnoted, &mut follower] {
        child.kill().unwrap();
        child.wait().unwrap();
    }
}

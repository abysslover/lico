//! The contract of the spawner: every provider is created by the one long-lived thread, has a process group of its own and dies with its host; a command that cannot start is an error and the
//! spawner goes on. No test here ends the list of providers (`tests/end_groups.rs`), because the list is the process's and the tests of this file run side by side.

mod common;

use std::io::BufRead;
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, Stdio};
use std::time::Duration;

use common::{alive, eventually, group_of};
use lico_procs::{init_spawner, signal_group, spawn_agent, spawn_provider_process, start_time};

/// The parent of `pid` as `/proc` says it (the fourth field, counted after the last bracket).
fn parent_of(pid: u32) -> u32 {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    stat.rsplit_once(") ").unwrap().1.split(' ').nth(1).unwrap().parse().unwrap()
}

const ROLE: &str = "LICO_PROCS_HOST_ROLE";
const ROLE_TEST: &str = "a_provider_is_a_child_of_the_host_process_though_a_thread_of_its_own_started_it";

fn sleeping(seconds: &str) -> Command {
    let mut command = Command::new("sleep");
    command.arg(seconds);
    command
}

#[test]
fn a_provider_runs_in_a_process_group_of_its_own_and_is_the_process_that_was_noted() {
    init_spawner();
    let mut child = spawn_provider_process(sleeping("30")).unwrap();
    let pid = child.id();
    assert_eq!(group_of(pid), pid, "the provider leads its own group, so a stop reaches the helpers it starts too");
    assert_ne!(group_of(pid), group_of(std::process::id()), "and the group is not this process's");
    let start = start_time(pid).expect("a live provider has a start time");
    assert!(signal_group(pid, &start, 9), "a signal reaches the group of a provider that is still the noted process");
    let status = child.wait().unwrap();
    assert_eq!(status.signal(), Some(9));
}

#[test]
fn an_agent_started_without_the_provider_setup_stays_in_the_group_of_the_host() {
    init_spawner();
    let mut child = spawn_agent(sleeping("30")).unwrap();
    let pid = child.id();
    assert_eq!(group_of(pid), group_of(std::process::id()), "no session of its own: the terminal's shell is made a leader by the terminal itself");
    let start = start_time(pid).unwrap();
    assert!(!signal_group(pid, &start, 9), "it does not lead its group, so no signal is sent to the group (that is this process's too)");
    assert!(alive(pid));
    child.kill().unwrap();
    child.wait().unwrap();
}

#[test]
fn a_command_that_cannot_start_is_an_error_and_the_spawner_goes_on() {
    init_spawner();
    let failed = spawn_provider_process(Command::new("lico-procs-no-such-program"));
    assert_eq!(failed.unwrap_err().kind(), std::io::ErrorKind::NotFound);
    let failed = spawn_agent(Command::new("lico-procs-no-such-program"));
    assert_eq!(failed.unwrap_err().kind(), std::io::ErrorKind::NotFound);
    let mut child = spawn_agent(Command::new("true")).expect("the spawner goes on after a failure");
    assert!(child.wait().unwrap().success());
    init_spawner(); // twice is harmless: the first spawner stays
    let mut child = spawn_agent(Command::new("true")).unwrap();
    assert!(child.wait().unwrap().success());
}

#[test]
fn a_provider_asked_for_by_a_thread_that_ends_goes_on_living() {
    init_spawner();
    let asked = std::thread::spawn(|| spawn_provider_process(sleeping("30")).unwrap());
    let mut child = asked.join().unwrap(); // the request thread is gone
    std::thread::sleep(Duration::from_millis(400));
    assert!(alive(child.id()), "the parent-death signal follows the thread that created the child: the spawner thread, not the one that asked");
    let start = start_time(child.id()).unwrap();
    assert!(signal_group(child.id(), &start, 9));
    child.wait().unwrap();
}

/// The test that the host of `a_provider_does_not_outlive_its_host` runs: the same program with this function's name and the role in its environment. Alone it checks that the provider is
/// a child of the host process although another thread started it; in the role it names its provider and ends without ending it, as a host that is killed would.
#[test]
fn a_provider_is_a_child_of_the_host_process_though_a_thread_of_its_own_started_it() {
    init_spawner();
    let mut child = spawn_provider_process(sleeping("60")).unwrap();
    if std::env::var_os(ROLE).is_some() {
        println!("provider {}", child.id()); // after the name of the test on the same line, as libtest prints it with --nocapture
        std::process::exit(0);
    }
    assert_eq!(parent_of(child.id()), std::process::id());
    let start = start_time(child.id()).unwrap();
    assert!(signal_group(child.id(), &start, 9));
    child.wait().unwrap();
}

#[test]
fn a_provider_does_not_outlive_its_host() {
    let mut host = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", ROLE_TEST, "--nocapture", "--test-threads=1"])
        .env(ROLE, "1")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let out = std::io::BufReader::new(host.stdout.take().unwrap());
    let pid: u32 = out.lines().map_while(Result::ok).find_map(|line| line.rsplit_once("provider ").and_then(|(_, n)| n.trim().parse().ok())).expect("the host names its provider");
    assert!(host.wait().unwrap().success());
    eventually("the provider ends with its host (PR_SET_PDEATHSIG, SIGKILL)", Duration::from_secs(5), || !alive(pid));
}

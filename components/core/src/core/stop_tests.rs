//! The stop of the host ends the process it runs in, and the seconds of a stall are read once for a process: each test here runs itself again in a
//! process of its own (the first half), which does the work and prints what it saw (the second half); the first half judges what was printed.

use super::test_support::{add, scratch, shared, SHORT_STOP};
use super::*;

const CHILD: &str = "LICO_CORE_STOP_TESTS_CHILD";

fn is_the_child() -> bool {
    std::env::var(CHILD).is_ok()
}

/// Runs the test `name` of this file again in a process of its own: the lines it said (`SAID ...`) and how long the process lived.
fn in_a_process_of_its_own(name: &str, vars: &[(&str, &str)]) -> (Vec<String>, Duration) {
    let from = Instant::now();
    let done = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &format!("core::stop_tests::{name}"), "--nocapture", "--test-threads=1"])
        .env(CHILD, "1")
        .envs(vars.iter().copied())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&done.stdout).to_string();
    (text.lines().filter_map(|l| l.split("SAID ").nth(1)).map(str::to_string).collect(), from.elapsed())
}

fn say(what: &str, reply: Reply) {
    println!("SAID {what}: {}", reply.map_or_else(str::to_string, |body| Value::Object(body).to_string()));
}

/// A part under which one sign-in runs.
struct SignsIn;

impl crate::hooks::Part for SignsIn {
    fn running_logins(&self, _: &Shared) -> usize {
        1
    }
}

#[test]
fn a_stop_is_refused_for_another_build_under_a_session_or_a_sign_in_and_while_one_is_under_way() {
    if !is_the_child() {
        let (said, lived) = in_a_process_of_its_own("a_stop_is_refused_for_another_build_under_a_session_or_a_sign_in_and_while_one_is_under_way", &[]);
        let expected = [
            "another build: build_changed",
            "a sign-in runs: busy",
            "a session is there: busy",
            r#"this build, forced: {"sessions":1,"stopping":true}"#,
            "a second time: stopping",
        ];
        assert_eq!(said, expected);
        assert!(lived < Duration::from_secs(7), "the process did not end by itself: {lived:?}");
        return;
    }
    let dir = scratch("stop_refused");
    let shared = shared(&dir);
    say("another build", host_stop(&shared, true, Some("0000000000000000")));
    say("a sign-in runs", crate::hooks::with_parts(vec![Arc::new(SignsIn)], || host_stop(&shared, false, None)));
    add(&shared, "s1", 0, 4);
    say("a session is there", host_stop(&shared, false, None));
    let forced = stop_within(&shared, true, Some(build_id()), SHORT_STOP);
    let stops = forced.is_ok();
    say("this build, forced", forced);
    say("a second time", host_stop(&shared, true, None));
    let _ = std::fs::remove_dir_all(&dir);
    if stops {
        thread::sleep(Duration::from_secs(8)); // the stop ends this process long before; a stop that was refused ends nothing, and is not waited for
    }
}

/// A part that never comes back from the word that the host stops.
struct NeverReturns;

impl crate::hooks::Part for NeverReturns {
    fn stopping(&self) {
        println!("SAID the part was told");
        loop {
            thread::sleep(Duration::from_secs(1));
        }
    }
}

/// A part that comes back from the word that the host stops once the test has said what it saw: the process ends right after the parts were told.
struct Told(Arc<std::sync::atomic::AtomicBool>);

impl crate::hooks::Part for Told {
    fn stopping(&self) {
        println!("SAID the part was told");
        while !self.0.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(2));
        }
    }
}

#[test]
fn the_stop_waits_for_the_list_of_sessions_to_end_their_agents_and_tells_the_parts() {
    if !is_the_child() {
        let (mut said, lived) = in_a_process_of_its_own("the_stop_waits_for_the_list_of_sessions_to_end_their_agents_and_tells_the_parts", &[]);
        said.sort(); // the part is told by another thread than the one that watches the agent
        assert_eq!(said, ["the agent of the session ended: true", "the part was told", r#"the reply: {"sessions":1,"stopping":true}"#]);
        assert!(lived < Duration::from_secs(7), "the process did not end by itself: {lived:?}");
        return;
    }
    let dir = scratch("stop_held");
    let shared = shared(&dir);
    let seen = Arc::new(std::sync::atomic::AtomicBool::new(false));
    crate::hooks::register(Arc::new(Told(seen.clone())));
    let mut agent = Command::new("sleep").arg("8").spawn().expect("sleep"); // started here, and ends by itself whatever this test does
    add(&shared, "s1", 0, 4).lock().unwrap().agent_pid = agent.id();
    // the stop comes for the list 20 ms after the reply and waits 1.2 s for it (half of the time a stop of the host has)
    let reply = stop_within(&shared, true, None, StopTimes { reply_delay: Duration::from_millis(20), ..STOP_TIMES });
    let stops = reply.is_ok();
    let list = shared.sessions.write().unwrap(); // the list is held when the stop comes for it, and let go while it still waits
    let from = Instant::now();
    say("the reply", reply);
    thread::sleep(Duration::from_millis(150));
    drop(list);
    let mut ended = false;
    while !ended && from.elapsed() < Duration::from_millis(1800) {
        ended = agent.try_wait().unwrap().is_some();
        thread::sleep(Duration::from_millis(10));
    }
    println!("SAID the agent of the session ended: {ended}");
    let _ = std::fs::remove_dir_all(&dir);
    seen.store(true, Ordering::SeqCst);
    if stops {
        thread::sleep(Duration::from_secs(8)); // the stop ends this process long before; a stop that was refused ends nothing, and is not waited for
    }
}

#[test]
fn the_stop_ends_the_process_though_a_part_never_returns() {
    if !is_the_child() {
        let (mut said, lived) = in_a_process_of_its_own("the_stop_ends_the_process_though_a_part_never_returns", &[]);
        said.sort(); // the part is told by another thread than the one that says the reply
        assert_eq!(said, ["the part was told", r#"the reply: {"sessions":0,"stopping":true}"#]);
        assert!(lived < Duration::from_secs(7), "the process did not end by itself: {lived:?}");
        return;
    }
    let dir = scratch("stop_never");
    let shared = shared(&dir);
    crate::hooks::register(Arc::new(NeverReturns));
    let reply = stop_within(&shared, true, None, SHORT_STOP);
    let stops = reply.is_ok();
    say("the reply", reply);
    let _ = std::fs::remove_dir_all(&dir);
    if stops {
        thread::sleep(Duration::from_secs(8)); // the stop ends this process long before; a stop that was refused ends nothing, and is not waited for
    }
}

#[test]
fn a_working_session_is_called_stalled_after_the_seconds_the_environment_names() {
    if !is_the_child() {
        let (said, _) = in_a_process_of_its_own("a_working_session_is_called_stalled_after_the_seconds_the_environment_names", &[("LICO_STALL_S", "5")]);
        assert_eq!(said, ["quiet for 10 s: true", "quiet for 2 s: false"]);
        return;
    }
    let dir = scratch("stop_stall");
    let shared = shared(&dir);
    for (id, quiet) in [("s1", 10), ("s2", 2)] {
        let session = add(&shared, id, 0, 4);
        {
            let mut s = session.lock().unwrap();
            s.provider = "claude";
            s.busy = true;
            s.last_event_at = crate::session::now_secs() - quiet;
        }
        println!("SAID quiet for {quiet} s: {}", session_one(&shared, id).unwrap()["stalled"]);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

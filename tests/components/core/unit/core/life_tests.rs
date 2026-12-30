//! The life of a session in the state: its work started through a driver, its deletion, its coming back, and the stop that waits a moment for a lock.

use super::test_support::{add, overflows, scratch, sent, shared};
use super::*;
use crate::hooks::{with_parts, Part};
use crate::program::{with_programs, Picture, Program};
use lico_driver::{Driver, Link, Opaque, Target};
use std::sync::atomic::AtomicBool;

const ID: &str = "s00000000000000c1";

type Said = Arc<Mutex<Vec<String>>>;

/// The work of a session of a stand-in driver: it writes down that it was stopped and that what it kept was removed.
struct Work(bool, Said);

impl Link for Work {
    fn send_input(&mut self, _: &str, _: &str) -> Result<(), &'static str> {
        Ok(())
    }
    fn stop(&mut self) {
        self.1.lock().unwrap().push("stop".into());
    }
    fn purge(&mut self) {
        self.1.lock().unwrap().push("purge".into());
    }
    fn alive(&self) -> bool {
        self.0
    }
}

/// A driver whose work is alive or already ended when the host gets it, or that does not start.
struct Stand(&'static str, Result<bool, &'static str>, Said);

impl Driver for Stand {
    fn kind(&self) -> &'static str {
        self.0
    }
    fn accepts(&self, _: Option<&Target>) -> Result<(), &'static str> {
        Ok(())
    }
    fn start(&self, _: &Opaque, _: &Opaque) -> Result<Box<dyn Link>, &'static str> {
        self.2.lock().unwrap().push("start".into());
        self.1.map(|alive| Box::new(Work(alive, self.2.clone())) as Box<dyn Link>)
    }
}

fn stand(kind: &'static str, gives: Result<bool, &'static str>) -> (Arc<dyn Driver>, Said) {
    let said = Said::default();
    let driver: Arc<dyn Driver> = Arc::new(Stand(kind, gives, said.clone()));
    (driver, said)
}

#[test]
fn the_stop_waits_for_a_session_lock_that_is_let_go_within_its_wait() {
    let dir = scratch("stop_wait");
    let session = Arc::new(Mutex::new(Session::new(ID.to_string(), false, &dir.join("log"), 100, 100)));
    let stopped = Arc::new(AtomicBool::new(false));
    session.lock().unwrap().broker_stop = Some(stopped.clone()); // what `stop_process` ends that is no process: no signal is sent in this test
    let (held, now) = (session.clone(), mpsc::channel());
    thread::spawn(move || {
        let _guard = held.lock().unwrap();
        now.0.send(()).unwrap();
        thread::sleep(Duration::from_millis(400));
    });
    now.1.recv().unwrap();
    let from = Instant::now();
    // on a thread of its own: a stop that never returned would otherwise hold this test
    assert!(within(Duration::from_secs(5), move || end_providers(&[session], Duration::from_secs(10))), "the stop did not return in 5 s");
    assert!(stopped.load(Ordering::Relaxed), "the session was reached once its lock was let go");
    assert!(from.elapsed() >= Duration::from_millis(300) && from.elapsed() < Duration::from_secs(5), "it took {:?}", from.elapsed());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_driver_whose_work_is_alive_makes_the_session_run_and_one_whose_work_ended_leaves_it_disconnected() {
    let dir = scratch("driver");
    let shared = shared(&dir);
    let session = add(&shared, ID, 0, 100);
    let busy_and = |state: State| {
        let mut s = session.lock().unwrap();
        s.set_state(state);
        s.set_busy(true);
    };
    busy_and(State::Disconnected);
    let (alive, _) = stand("stand-alive", Ok(true));
    assert_eq!(start_driver(&alive, &shared, &session), Ok(()));
    {
        let s = session.lock().unwrap();
        assert!(s.state == State::Running && s.driver.is_some() && !s.busy, "a new work has no turn open");
    }
    session.lock().unwrap().driver = None;
    busy_and(State::Running);
    let (ended, _) = stand("stand-ended", Ok(false));
    assert_eq!(start_driver(&ended, &shared, &session), Ok(()));
    {
        let s = session.lock().unwrap();
        assert!(s.state == State::Disconnected && s.driver.is_none() && !s.busy, "a work that ended before it was kept is not a running session");
    }
    let (refuses, _) = stand("stand-refuses", Err("bad_request"));
    assert_eq!(start_driver(&refuses, &shared, &session), Err("bad_request"));
    session.lock().unwrap().purged = true;
    let (never, said) = stand("stand-never", Ok(true));
    assert_eq!(start_driver(&never, &shared, &session), Err("busy"));
    assert!(said.lock().unwrap().is_empty(), "nothing is started for a session that was deleted");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A part that writes down what it was asked at a deletion.
struct Watches(Said);

impl Part for Watches {
    fn check_removal(&self, _: &Shared, s: &Session, policy: Option<&str>, force_dirty: bool) -> Result<bool, &'static str> {
        self.0.lock().unwrap().push(format!("check {} {policy:?} {force_dirty}", s.id));
        Ok(policy.is_some())
    }
    fn remove_checked(&self, _: &Shared, repo: Option<&str>, id: &str) {
        self.0.lock().unwrap().push(format!("remove {id} {repo:?}"));
    }
    fn program_ended(&self, session: &str) {
        self.0.lock().unwrap().push(format!("ended {session}"));
    }
    fn removed(&self, _: &Shared, session: &str, scratch: bool) {
        self.0.lock().unwrap().push(format!("removed {session} {scratch}"));
    }
}

#[test]
fn a_deleted_session_is_gone_with_its_views_its_readers_are_told_and_nothing_of_another_is_touched() {
    let dir = scratch("purge");
    let shared = shared(&dir);
    let (session, other) = (add(&shared, ID, 5, 100), add(&shared, "s00000000000000c2", 5, 100));
    let (reader, elsewhere) = (Sub::new(1 << 20), Sub::new(1 << 20));
    view_attach(&shared, Some((&reader, &None)), ID, None, 4).unwrap();
    let kept = view_attach(&shared, Some((&elsewhere, &None)), "s00000000000000c2", None, 4).unwrap();
    let (work, worked) = (Said::default(), Said::default());
    session.lock().unwrap().driver = Some(Box::new(Work(true, work.clone())));
    other.lock().unwrap().driver = Some(Box::new(Work(true, worked.clone())));
    (sent(&reader), sent(&elsewhere)); // the answers of the two views
    let asked = Said::default();
    let parts = || -> Vec<Arc<dyn Part>> { vec![Arc::new(Watches(asked.clone()))] };
    assert_eq!(with_parts(parts(), || session_purge(&shared, ID, 7)).unwrap_err(), "stale_generation");
    assert_eq!(with_parts(parts(), || session_purge(&shared, "s0000000000000000", 1)).unwrap_err(), "unknown_session");
    assert!(asked.lock().unwrap().is_empty() && !session.lock().unwrap().purged, "a refusal asked no part and changed nothing");
    let reply = with_parts(parts(), || session_purge(&shared, ID, 1)).unwrap();
    assert_eq!(Value::Object(reply), json!({"session": ID}));
    assert_eq!(*asked.lock().unwrap(), [format!("check {ID} None false"), format!("ended {ID}"), format!("removed {ID} true")], "a plain deletion forces nothing and removes no worktree");
    assert_eq!(*work.lock().unwrap(), ["stop", "purge"]);
    {
        let s = session.lock().unwrap();
        assert!(s.purged && s.state == State::Exited && s.subs.is_empty() && s.driver.is_none() && s.disk_bytes() == 0);
    }
    let told = sent(&reader);
    assert_eq!((overflows(&told), told.len()), (1, 1), "its reader is told to begin again");
    assert!(find(&shared, ID).is_none() && find(&shared, "s00000000000000c2").is_some());
    let views = shared.views.lock().unwrap();
    assert!(views.len() == 1 && views.contains_key(kept["view"].as_str().unwrap()), "the view of the other session stays");
    drop(views);
    assert!(worked.lock().unwrap().is_empty() && sent(&elsewhere).is_empty(), "the other session was not stopped and its reader was told nothing");
    assert!(other.lock().unwrap().disk_bytes() > 0, "and its record is there");
    // a session in a folder the person picked, deleted with its worktree: the part that agreed is asked to remove it
    other.lock().unwrap().settings.cwd = Some("/somewhere/of/the/person".into());
    other.lock().unwrap().settings.worktree_repo = Some("/a/repo".into());
    asked.lock().unwrap().clear();
    with_parts(parts(), || session_purge_with(&shared, "s00000000000000c2", 1, Some("remove"), true)).unwrap();
    let id = "s00000000000000c2";
    assert_eq!(*asked.lock().unwrap(), [format!("check {id} Some(\"remove\") true"), format!("ended {id}"), format!("removed {id} false"), format!("remove {id} Some(\"/a/repo\")")]);
    assert!(shared.sessions.read().unwrap().is_empty() && shared.views.lock().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A program whose resume answers what it was told to, and writes down that it was asked.
struct Resumes(Result<(), &'static str>, Said);

impl Program for Resumes {
    fn kind(&self) -> &'static str {
        "codex"
    }
    fn note(&self, _: &mut Session, _: &str) {}
    fn send_input(&self, _: &mut Session, _: &str, _: &str, _: Vec<Picture>) -> crate::program::Reply {
        Ok(())
    }
    fn answer(&self, _: &mut Session, _: i64, _: bool) -> crate::program::Reply {
        Ok(())
    }
    fn start(&self, _: &Opaque, _: &Arc<Mutex<Session>>, _: Option<String>) -> crate::program::Reply {
        Ok(())
    }
    fn resume(&self, _: &Opaque, session: &Arc<Mutex<Session>>) -> crate::program::Reply {
        self.1.lock().unwrap().push(format!("resume at generation {}", session.lock().unwrap().generation));
        self.0
    }
    fn restart_after_change(&self, _: &Opaque, _: &Arc<Mutex<Session>>) -> crate::program::Reply {
        Ok(())
    }
}

fn resumed(shared: &Arc<Shared>, gives: Result<(), &'static str>, generation: i64) -> (Reply, Vec<String>) {
    let said = Said::default();
    let reply = with_programs(vec![Arc::new(Resumes(gives, said.clone()))], || with_parts(Vec::new(), || session_resume(shared, ID, generation)));
    let said = said.lock().unwrap().clone();
    (reply, said)
}

#[test]
fn a_session_of_a_program_comes_back_under_a_new_generation_and_a_failed_return_leaves_the_old_one() {
    let dir = scratch("resume");
    let shared = shared(&dir);
    let session = add(&shared, ID, 3, 100);
    add(&shared, "s00000000000000c2", 0, 100);
    {
        let mut s = session.lock().unwrap();
        s.provider = "codex";
        s.set_state(State::Disconnected);
        s.tab_closed = true;
    }
    assert_eq!(resumed(&shared, Ok(()), 1), (Err("bad_request"), vec![]), "a session with no conversation of the program to come back to");
    assert_eq!(session.lock().unwrap().generation, 1);
    session.lock().unwrap().keeps_waiting = true;
    assert_eq!(resumed(&shared, Err("busy"), 1).1.len(), 1, "what a change left for the next start begins one");
    session.lock().unwrap().keeps_waiting = false;
    session.lock().unwrap().codex_thread = Some("thread-1".into());
    assert_eq!(resumed(&shared, Ok(()), 9), (Err("stale_generation"), vec![]));
    assert_eq!(resumed(&shared, Err("session_disconnected"), 1), (Err("session_disconnected"), vec!["resume at generation 2".to_string()]));
    {
        let s = session.lock().unwrap();
        assert!(s.generation == 1 && s.tab_closed && s.state == State::Disconnected, "a return that failed changed nothing");
    }
    let (reply, said) = resumed(&shared, Ok(()), 1);
    assert_eq!((Value::Object(reply.unwrap()), said), (json!({"session": ID, "generation": 2}), vec!["resume at generation 2".to_string()]));
    let order: Vec<String> = shared.sessions.read().unwrap().iter().map(|s| s.lock().unwrap().id.clone()).collect();
    assert!(!session.lock().unwrap().tab_closed && order == ["s00000000000000c2", ID], "its tab is open again, as the last one");
    assert_eq!(resumed(&shared, Ok(()), 1).0, Err("stale_generation"), "the generation it had is stale from now on");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_session_of_a_driver_comes_back_only_when_it_is_disconnected() {
    let dir = scratch("resume_driver");
    let shared = shared(&dir);
    let session = add(&shared, ID, 3, 100);
    let (driver, said) = stand("stand-returns", Ok(true));
    lico_driver::register(driver);
    session.lock().unwrap().provider = "stand-returns";
    assert_eq!(with_parts(Vec::new(), || session_resume(&shared, ID, 1)), Err("busy"), "a session that runs has nothing to come back from");
    assert!(session.lock().unwrap().generation == 1 && said.lock().unwrap().is_empty());
    session.lock().unwrap().set_state(State::Disconnected);
    session.lock().unwrap().going_on = true;
    assert_eq!(with_parts(Vec::new(), || session_resume(&shared, ID, 1)), Err("busy"), "its program is being changed");
    session.lock().unwrap().going_on = false;
    session.lock().unwrap().wait("r1", "it was closed with this".into());
    let reply = with_parts(Vec::new(), || session_resume(&shared, ID, 1)).unwrap();
    assert_eq!(Value::Object(reply), json!({"session": ID, "generation": 2}));
    assert!(session.lock().unwrap().state == State::Running && *said.lock().unwrap() == ["start"]);
    // what waited is let go, unless a change of the program left it for this start
    for (kept, left) in [(false, 0), (true, 1)] {
        let generation = {
            let mut s = session.lock().unwrap();
            s.set_state(State::Disconnected);
            s.wait("r2", "that waits".into());
            s.keeps_waiting = kept;
            s.generation as i64
        };
        with_parts(Vec::new(), || session_resume(&shared, ID, generation)).unwrap();
        assert_eq!(session.lock().unwrap().waiting.len(), left);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

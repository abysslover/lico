//! The questions the kernel asks its parts, answered by the parts a test gives its own thread (`with_parts`): what is said when no part has a word.

use super::*;
use crate::core::Config;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicUsize;
use std::sync::RwLock;
use std::time::Instant;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lico_core_hooks_{name}_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn shared(dir: &Path) -> Arc<Shared> {
    let cfg = Config {
        login_bin: None, login_args: Vec::new(), login_timeout: 60, log_dir: dir.join("log"), agent: PathBuf::new(), retain: 100, window: 100,
        queue_bytes: 1 << 20, payload: 4096, max_sessions: 8, codex: PathBuf::new(), codex_args: Vec::new(), claude: PathBuf::new(),
        claude_args: Vec::new(), cred_bin: PathBuf::new(), cred_args: Vec::new(), job_bin: PathBuf::new(), cred_dir: dir.join("cred"), workspace_root: dir.join("work"),
        handoff_dir: dir.join("handoff"), accounts_dir: dir.join("accounts"), registry_dir: dir.join("registry"), ssh_bin: PathBuf::new(), ssh_config: None, text: false,
        realistic_text: false,
    };
    Arc::new(Shared {
        cfg, sessions: RwLock::new(Vec::new()), views: Mutex::new(HashMap::new()), started: Instant::now(), pending_creates: AtomicUsize::new(0),
        accounts: Default::default(), logins: Default::default(), clip: Default::default(), calls: Default::default(), panes: Default::default(),
    })
}

/// A part that takes a share in nothing: every answer is the default one.
struct Silent;
impl Part for Silent {}

/// A part that says whether it removes something once the program has stopped, or refuses the removal.
struct Removal(Result<bool, &'static str>);
impl Part for Removal {
    fn check_removal(&self, _: &Shared, _: &Session, _: Option<&str>, _: bool) -> Result<bool, &'static str> {
        self.0
    }
}

/// A part that serves one tool and offers it, or does not.
struct Serves(&'static str, bool);
impl Part for Serves {
    fn offers_tool(&self, _: &Shared, _: &str, name: &str) -> Option<bool> {
        (name == self.0).then_some(self.1)
    }
}

fn parts_of(given: Vec<Arc<dyn Part>>) -> Vec<Arc<dyn Part>> {
    given
}

#[test]
fn nothing_is_removed_after_the_program_stopped_unless_a_part_says_so_and_a_refusal_is_the_answer() {
    let dir = scratch("removal");
    let shared = shared(&dir);
    let s = Session::new("s0000000000000001".to_string(), false, &dir.join("log"), 100, 100);
    let asked = |given: Vec<Arc<dyn Part>>| with_parts(given, || check_removal(&shared, &s, None, false));
    assert_eq!(asked(parts_of(vec![])), Ok(false), "no part, nothing to remove");
    assert_eq!(asked(parts_of(vec![Arc::new(Silent), Arc::new(Silent)])), Ok(false), "a part that has no word removes nothing");
    assert_eq!(asked(parts_of(vec![Arc::new(Removal(Ok(false))), Arc::new(Silent)])), Ok(false));
    assert_eq!(asked(parts_of(vec![Arc::new(Silent), Arc::new(Removal(Ok(true))), Arc::new(Removal(Ok(false)))])), Ok(true), "one part that removes is enough, wherever it stands");
    assert_eq!(asked(parts_of(vec![Arc::new(Removal(Ok(true))), Arc::new(Removal(Err("worktree_dirty"))), Arc::new(Removal(Err("later_word")))])), Err("worktree_dirty"), "the first refusal");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_tool_no_part_serves_is_offered_to_no_session_and_the_first_part_that_serves_it_decides() {
    let dir = scratch("tool");
    let shared = shared(&dir);
    let offered = |given: Vec<Arc<dyn Part>>, name: &str| with_parts(given, || offers_tool(&shared, "s0000000000000001", name));
    assert!(!offered(parts_of(vec![]), "decision"), "no part serves it");
    assert!(!offered(parts_of(vec![Arc::new(Silent)]), "decision"), "a part that has no word serves no tool");
    assert!(offered(parts_of(vec![Arc::new(Silent), Arc::new(Serves("decision", true))]), "decision"));
    assert!(!offered(parts_of(vec![Arc::new(Serves("decision", true))]), "other"), "another tool is not offered because this one is");
    assert!(!offered(parts_of(vec![Arc::new(Serves("decision", false)), Arc::new(Serves("decision", true))]), "decision"), "the first part that serves the tool decides");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A part that says whether the agent of a session waits for the person, and whether the tool of its program works.
struct Says(bool, bool);
impl Part for Says {
    fn waits(&self, _: &Session) -> bool {
        self.0
    }
    fn tool_works(&self, _: &str) -> bool {
        self.1
    }
}

#[test]
fn a_part_that_has_no_word_waits_for_no_person_and_says_of_no_tool_that_it_works() {
    let dir = scratch("silent");
    let s = Session::new("s0000000000000001".to_string(), false, &dir.join("log"), 100, 100);
    let asked = |given: Vec<Arc<dyn Part>>| with_parts(given, || (waits(&s), tool_works("s0000000000000001")));
    assert_eq!(asked(parts_of(vec![])), (false, false), "no part, no word");
    assert_eq!(asked(parts_of(vec![Arc::new(Silent), Arc::new(Silent)])), (false, false), "a part that has no word says neither");
    assert_eq!(asked(parts_of(vec![Arc::new(Silent), Arc::new(Says(true, false))])), (true, false), "one part that waits is enough, and it says nothing of the tool");
    assert_eq!(asked(parts_of(vec![Arc::new(Says(false, true)), Arc::new(Silent)])), (false, true));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A part that writes down before whose inputs it was asked.
struct Before(&'static str, Arc<Mutex<Vec<String>>>);
impl Part for Before {
    fn sends_again(&self, _: &Shared, session: &str) {
        self.1.lock().unwrap().push(format!("{} {session}", self.0));
    }
}

#[test]
fn every_part_is_asked_before_what_waited_is_sent_again() {
    let dir = scratch("sends_again");
    let shared = shared(&dir);
    let said: Arc<Mutex<Vec<String>>> = Arc::default();
    let parts = parts_of(vec![Arc::new(Before("one", said.clone())), Arc::new(Silent), Arc::new(Before("two", said.clone()))]);
    with_parts(parts, || sends_again(&shared, "s1"));
    assert_eq!(*said.lock().unwrap(), ["one s1", "two s1"]);
    let _ = std::fs::remove_dir_all(&dir);
}

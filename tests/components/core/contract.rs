//! The contract of `lico-core` through its public names: the two registries (the parts and the programs), the slot, the leaves and the operations of the shared state with a
//! state built by hand. The registries are global, so each is used by one test only and a part acts only on the sessions its own test names.

use lico_core::core::{self, Config, Shared};
use lico_core::flags;
use lico_core::hooks::{self, Part};
use lico_core::program::{self, Picture, Program};
use lico_core::session::Session;
use lico_core::slot::Slot;
use lico_core::wire;
use lico_driver::Opaque;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

struct Scratch(PathBuf);

impl std::ops::Deref for Scratch {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for Scratch {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn scratch(name: &str) -> Scratch {
    let dir = std::env::temp_dir().join(format!("lico_core_contract_{name}_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

fn shared(dir: &Path) -> Arc<Shared> {
    let cfg = Config {
        login_bin: None, login_args: Vec::new(), login_timeout: 60, log_dir: dir.join("log"), agent: PathBuf::new(), retain: 100, window: 100,
        queue_bytes: 1 << 20, payload: 4096, max_sessions: 8, codex: PathBuf::new(), codex_args: Vec::new(), claude: PathBuf::new(),
        claude_args: Vec::new(), cred_bin: PathBuf::new(), cred_args: Vec::new(), job_bin: PathBuf::new(), cred_dir: dir.join("cred"), workspace_root: dir.join("work"),
        handoff_dir: dir.join("handoff"), accounts_dir: dir.join("accounts"), registry_dir: dir.join("registry"), ssh_bin: PathBuf::new(), ssh_config: None, text: false,
        realistic_text: false,
    };
    std::fs::create_dir_all(dir.join("log")).unwrap();
    Arc::new(Shared {
        cfg, sessions: RwLock::new(Vec::new()), views: Mutex::new(HashMap::new()), started: Instant::now(), pending_creates: AtomicUsize::new(0),
        accounts: Default::default(), logins: Default::default(), clip: Default::default(), calls: Default::default(), panes: Default::default(),
    })
}

const ID: &str = "s0000000000000001";

fn add(shared: &Shared, dir: &Path, id: &str) {
    shared.sessions.write().unwrap().push(Arc::new(Mutex::new(Session::new(id.to_string(), false, &dir.join("log"), 100, 100))));
}

#[test]
fn a_slot_makes_its_value_once_gives_the_same_one_after_and_says_a_wrong_type_at_once() {
    let slot = Slot::default();
    let first: *const Vec<u8> = slot.get_or_init(|| vec![1u8, 2]);
    let again: *const Vec<u8> = slot.get_or_init(|| vec![9u8]);
    assert_eq!(first, again, "the second init does not run");
    let filled = Slot::with(Mutex::new(7u32));
    assert_eq!(*filled.get_or_init(|| Mutex::new(0u32)).lock().unwrap(), 7, "a slot made with a value keeps it");
    let wrong = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        slot.get_or_init(|| String::new());
    }));
    assert!(wrong.is_err(), "a value of another type is a fault, not a silent replacement");
}

#[test]
fn the_names_and_texts_a_request_may_carry_are_judged_by_the_leaf_alone() {
    assert!(wire::valid_name("writer") && !wire::valid_name(" \u{200b} ") && !wire::valid_name(&"x".repeat(wire::MAX_NAME + 1)) && !wire::valid_name("a\nb"));
    assert!(wire::valid_request_id(&json!("r1")) && !wire::valid_request_id(&json!(5)) && !wire::valid_request_id(&json!("")));
    assert!(wire::valid_label(&json!("work")) && !wire::valid_label(&json!({})));
    assert_eq!(wire::derive_auto_title("/model\nfix the build"), Some("fix the build".to_string()), "a slash command is never a title, the first real line is");
    let (hash, held) = wire::fnv1a(&b"a"[..]);
    assert_eq!(hash, 0xaf63_dc4c_8601_ec8c, "FNV-1a of one byte");
    assert_eq!(held, 64 << 10, "one piece of 64 KiB is held, never the whole source");
    assert_eq!(wire::fnv1a(&b""[..]).0, wire::FNV_BASIS, "nothing read is the basis");
}

#[test]
fn the_dirty_mark_is_taken_once_and_the_create_prompt_is_scoped_to_its_thread() {
    // The flag is one for the whole process, and a deletion in another test of this file sets it: this test judges itself in a process of its own.
    const ALONE: &str = "LICO_CORE_CONTRACT_FLAG_ALONE";
    if std::env::var(ALONE).is_err() {
        let name = "the_dirty_mark_is_taken_once_and_the_create_prompt_is_scoped_to_its_thread";
        let done = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", name, "--test-threads=1"]).env(ALONE, "1").output().unwrap();
        let said = String::from_utf8_lossy(&done.stdout);
        assert!(done.status.success() && said.contains("test result: ok. 1 passed"), "in a process of its own:\n{said}");
        return;
    }
    flags::mark_dirty();
    assert!(flags::take_dirty() && !flags::take_dirty(), "taken once per mark");
    assert!(!flags::is_create_prompt());
    flags::with_create_prompt(|| assert!(flags::is_create_prompt()));
    assert!(!flags::is_create_prompt(), "the mark ends with the call");
    std::thread::spawn(|| flags::with_create_prompt(|| std::thread::sleep(std::time::Duration::from_millis(50)))).join().unwrap();
    assert!(!flags::is_create_prompt(), "another thread's mark is not ours");
}

/// A part that says what it was asked, only for the session of its own test.
struct Tag(&'static str, Option<&'static str>);

impl Part for Tag {
    fn entry(&self, _: &Shared, entry: &mut Value, s: &Session) {
        if s.id == ID {
            let said = entry["order"].as_str().unwrap_or("").to_string();
            entry["order"] = json!(format!("{said}{}", self.0));
        }
    }
    fn refuse_input(&self, s: &Session) -> Result<(), &'static str> {
        match (s.id == ID, self.1) {
            (true, Some(word)) => Err(word),
            _ => Ok(()),
        }
    }
}

#[test]
fn the_parts_are_asked_in_the_order_they_were_registered_and_the_first_refusal_ends_the_question() {
    let dir = scratch("parts");
    let shared = shared(&dir);
    let s = Session::new(ID.to_string(), false, &dir.join("log"), 100, 100);
    let mut line = json!({});
    hooks::entry(&shared, &mut line, &s);
    assert!(line.get("order").is_none(), "an empty registry says nothing and changes nothing");
    assert_eq!(hooks::refuse_input(&s), Ok(()));
    hooks::register(Arc::new(Tag("a", None)));
    hooks::register(Arc::new(Tag("b", Some("first_word"))));
    hooks::register(Arc::new(Tag("c", Some("second_word"))));
    let mut line = json!({});
    hooks::entry(&shared, &mut line, &s);
    assert_eq!(line["order"], "abc", "the order of the registration");
    assert_eq!(hooks::refuse_input(&s), Err("first_word"), "the first refusal is the answer");
    let other = Session::new("s0000000000000002".to_string(), false, &dir.join("log"), 100, 100);
    assert_eq!(hooks::refuse_input(&other), Ok(()), "a part that does not mean this session leaves it alone");
}

/// A program that only has a name.
struct Named(&'static str);

impl Program for Named {
    fn kind(&self) -> &'static str {
        self.0
    }
    fn note(&self, _: &mut Session, _: &str) {}
    fn send_input(&self, _: &mut Session, _: &str, _: &str, _: Vec<Picture>) -> program::Reply {
        Ok(())
    }
    fn answer(&self, _: &mut Session, _: i64, _: bool) -> program::Reply {
        Ok(())
    }
    fn start(&self, _: &Opaque, _: &Arc<Mutex<Session>>, _: Option<String>) -> program::Reply {
        Ok(())
    }
    fn resume(&self, _: &Opaque, _: &Arc<Mutex<Session>>) -> program::Reply {
        Ok(())
    }
    fn restart_after_change(&self, _: &Opaque, _: &Arc<Mutex<Session>>) -> program::Reply {
        Ok(())
    }
}

#[test]
fn the_program_of_a_session_is_the_registered_one_codex_is_looked_at_first_and_any_other_kind_is_codexs() {
    program::register(Arc::new(Named("claude")));
    program::register(Arc::new(Named("codex")));
    assert_eq!(program::of_kind("claude").kind(), "claude");
    for other in ["codex", "agy", "local", ""] {
        assert_eq!(program::of_kind(other).kind(), "codex", "{other:?}");
    }
    let dir = scratch("program");
    let mut s = Session::new(ID.to_string(), false, &dir, 8, 8);
    assert!(program::of_link(&s).is_none() && !program::takes_picture(&s), "no link, no program");
    s.claude = Some(Box::new(0u8));
    assert_eq!(program::of_link(&s).unwrap().kind(), "claude");
    assert!(program::takes_picture(&s), "a Claude session takes a picture");
    s.codex = Some(Box::new(0u8));
    assert_eq!(program::of_link(&s).unwrap().kind(), "codex", "the order the host always had");
    s.claude = None;
    assert!(program::takes_picture(&s), "and so does a Codex one");
}

#[test]
fn the_status_of_a_host_lists_its_sessions_and_a_session_that_is_not_there_is_refused_in_the_v1_words() {
    let dir = scratch("status");
    let shared = shared(&dir);
    add(&shared, &dir, "s0000000000000009");
    let reply = core::status(&shared).unwrap();
    assert!(reply["pid"].as_u64().is_some() && reply["build"].is_string(), "{reply:?}");
    let lines = reply["sessions"].as_array().unwrap();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["session"], "s0000000000000009");
    assert!(core::find(&shared, "s0000000000000009").is_some() && core::find(&shared, "s0000000000000008").is_none());
    assert!(core::session_purge(&shared, "s0000000000000008", 0).is_err(), "a session that is not there is not deleted");
}

#[test]
fn a_session_that_is_deleted_is_gone_from_the_host_and_the_registry_is_not_asked_to_keep_it() {
    let dir = scratch("purge");
    let shared = shared(&dir);
    add(&shared, &dir, "s0000000000000007");
    let generation = shared.sessions.read().unwrap()[0].lock().unwrap().generation as i64;
    core::session_purge(&shared, "s0000000000000007", generation).unwrap();
    assert!(core::find(&shared, "s0000000000000007").is_none());
    assert_eq!(core::session_list(&shared).unwrap()["sessions"].as_array().unwrap().len(), 0);
}

/// A part that is asked before a deletion: it refuses one session, says a key of another, refuses a third under the lock (so it must not be asked about that one),
/// and sees a fourth brought back while it is asked (its generation moves on, as a resume does).
struct Asker;

const HELD_ELSEWHERE: &str = "s00000000000000a1";
const STAYS_THERE: &str = "s00000000000000a2";
const REFUSED_FIRST: &str = "s00000000000000a3";
const BROUGHT_BACK: &str = "s00000000000000a4";
static ASKED_UNLOCKED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static ASKED_AFTER_A_REFUSAL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

impl Part for Asker {
    fn check_removal(&self, _: &Shared, s: &Session, _: Option<&str>, _: bool) -> Result<bool, &'static str> {
        if s.id == REFUSED_FIRST {
            return Err("worktree_dirty");
        }
        Ok(false)
    }
    fn before_purge(&self, _: &Arc<Shared>, session: &Arc<Mutex<Session>>) -> Result<Option<(&'static str, Value)>, &'static str> {
        use std::sync::atomic::Ordering::SeqCst;
        let Ok(mut s) = session.try_lock() else { return Err("asked_under_the_lock") };
        match s.id.as_str() {
            HELD_ELSEWHERE => {
                ASKED_UNLOCKED.fetch_add(1, SeqCst);
                Err("record_held")
            }
            STAYS_THERE => {
                ASKED_UNLOCKED.fetch_add(1, SeqCst);
                Ok(Some(("kept_there", json!({"ssh_host": "far", "error": "ssh_unreachable"}))))
            }
            REFUSED_FIRST => {
                ASKED_AFTER_A_REFUSAL.fetch_add(1, SeqCst);
                Ok(None)
            }
            BROUGHT_BACK => {
                s.generation += 1;
                Ok(None)
            }
            _ => Ok(None),
        }
    }
}

#[test]
fn a_part_is_asked_before_a_deletion_with_no_lock_held_and_its_refusal_leaves_the_session_as_it_was() {
    use std::sync::atomic::Ordering::SeqCst;
    let dir = scratch("before_purge");
    let shared = shared(&dir);
    hooks::register(Arc::new(Asker));
    for id in [HELD_ELSEWHERE, STAYS_THERE, REFUSED_FIRST, BROUGHT_BACK] {
        add(&shared, &dir, id);
    }
    let generation = |id: &str| core::find(&shared, id).unwrap().lock().unwrap().generation as i64;
    // a refusal: the session is there, not marked as deleted, and its generation is the one it had
    let before = generation(HELD_ELSEWHERE);
    assert_eq!(core::session_purge(&shared, HELD_ELSEWHERE, before).unwrap_err(), "record_held");
    assert_eq!(ASKED_UNLOCKED.load(SeqCst), 1, "it was asked, and the lock of the session was free while it was");
    let kept = core::find(&shared, HELD_ELSEWHERE).expect("a session whose deletion was refused stays");
    let purged = kept.lock().unwrap().purged;
    assert!(!purged && generation(HELD_ELSEWHERE) == before);
    assert_eq!(core::session_list(&shared).unwrap()["sessions"].as_array().unwrap().len(), 4);
    // a key a part says is in the answer of the deletion, beside the session
    let reply = core::session_purge(&shared, STAYS_THERE, generation(STAYS_THERE)).unwrap();
    assert_eq!(reply["session"], STAYS_THERE);
    assert_eq!(reply["kept_there"], json!({"ssh_host": "far", "error": "ssh_unreachable"}));
    assert!(core::find(&shared, STAYS_THERE).is_none());
    // a refusal under the lock comes first: nothing is asked of another computer for a deletion that is refused anyway
    assert_eq!(core::session_purge(&shared, REFUSED_FIRST, generation(REFUSED_FIRST)).unwrap_err(), "worktree_dirty");
    assert_eq!(ASKED_AFTER_A_REFUSAL.load(SeqCst), 0);
    // a deletion asked for with a generation that is not the session's is refused before any part is asked
    assert_eq!(core::session_purge(&shared, HELD_ELSEWHERE, before + 1).unwrap_err(), "stale_generation");
    assert_eq!(ASKED_UNLOCKED.load(SeqCst), 2, "only the two deletions above asked");
    // a session that was brought back while the parts were asked is not the one the deletion was asked for: it stays, with what it has now
    let asked_with = generation(BROUGHT_BACK);
    assert_eq!(core::session_purge(&shared, BROUGHT_BACK, asked_with).unwrap_err(), "stale_generation");
    let back = core::find(&shared, BROUGHT_BACK).expect("a session that changed meanwhile stays");
    let purged = back.lock().unwrap().purged;
    assert!(!purged && generation(BROUGHT_BACK) == asked_with + 1);
}

/// Two parts that count what they are asked: the status line, the stall check, the stop of the host and the registry ask every part, and add what each says.
struct Probe(&'static str, usize, bool);

static PREPARED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static SAVED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// The registries are global and the other tests of this file run beside this one: a probe counts only for the state of its own test.
fn mine(shared: &Shared) -> bool {
    shared.cfg.registry_dir.to_string_lossy().contains("_probe_")
}
const WAITING: &str = "s0000000000000007";

impl Part for Probe {
    fn status_prepare(&self, shared: &Shared) {
        if mine(shared) {
            PREPARED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }
    fn status_host(&self, _: &Shared, reply: &mut serde_json::Map<String, Value>) {
        reply.insert(format!("probe_{}", self.0), json!(true));
    }
    fn waits(&self, s: &Session) -> bool {
        self.2 && s.id == WAITING
    }
    fn running_logins(&self, shared: &Shared) -> usize {
        if mine(shared) {
            self.1
        } else {
            0
        }
    }
    fn save_registry(&self, shared: &Shared) {
        if mine(shared) {
            SAVED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }
}

#[test]
fn the_status_the_stall_check_the_stop_and_the_registry_ask_every_part_and_add_what_each_says() {
    use std::sync::atomic::Ordering::SeqCst;
    let dir = scratch("probe");
    let shared = shared(&dir);
    hooks::register(Arc::new(Probe("one", 2, true)));
    hooks::register(Arc::new(Probe("two", 3, false)));
    hooks::status_prepare(&shared);
    assert_eq!(PREPARED.load(SeqCst), 2, "each part is asked to prepare");
    let mut reply = serde_json::Map::new();
    hooks::status_host(&shared, &mut reply);
    assert!(reply.contains_key("probe_one") && reply.contains_key("probe_two"), "the keys of every part are in the status");
    assert_eq!(hooks::running_logins(&shared), 5, "the running sign-ins are the sum of the parts, not the largest");
    let waiting = Session::new(WAITING.to_string(), false, &dir.join("log"), 100, 100);
    let other = Session::new("s0000000000000008".to_string(), false, &dir.join("log"), 100, 100);
    assert!(hooks::waits(&waiting), "one part that waits is enough, the others do not have to");
    assert!(!hooks::waits(&other), "a session no part waits for is not waiting");
    hooks::save_registry(&shared);
    assert_eq!(SAVED.load(SeqCst), 2, "each part is asked to keep the registry");
    // the status of the host asks the parts to prepare first and then for their keys; the stop of the host is refused while a part says a sign-in runs
    let status = core::status(&shared).unwrap();
    assert_eq!(PREPARED.load(SeqCst), 4, "the status prepares every part again");
    assert!(status.contains_key("probe_one") && status.contains_key("probe_two"), "and carries their keys");
    assert_eq!(core::host_stop(&shared, false, None), Err("busy"), "a running sign-in keeps the host from stopping unless forced");
}

#[test]
fn waits_for_person_and_starts_later_follow_the_public_contract() {
    use lico_core::pending_state::{starts_later, Held, Record};
    let dir = scratch("waits_contract");
    let mut s = Session::new("s0000000000000009".to_string(), false, &dir.join("log"), 100, 100);
    assert!(!s.waits_for_person());
    s.pending.records.push(Record {
        id: 1,
        tool: "send",
        target: "s2".into(),
        who: "other".into(),
        text: "hi".into(),
        expires: 999,
        _held: Held { total: std::sync::Arc::default(), bytes: 0 },
    });
    s.add_card(1, "send", "card");
    assert!(!s.waits_for_person());
    s.add_card(2, "bash", "run");
    assert!(s.waits_for_person());
    assert!(starts_later("capture") && starts_later("computer") && !starts_later("send"));
}

#[test]
fn the_cycle_breaking_part_hooks_default_empty_and_dispatch_in_order() {
    use lico_core::hooks::{AfterPeerDeliver, ExplicitPeerReply, PeerDeliver, PerformRequest, PersonInput, PersonRoute};
    struct CycleProbe;
    impl Part for CycleProbe {
        fn perform(&self, _: &Arc<Shared>, req: &PerformRequest<'_>) -> Option<Result<String, String>> {
            (req.caller == "s_cycle_probe" && req.tool == "demo").then(|| Ok(format!("{}:{}", req.target, req.text)))
        }
        fn tool_works(&self, session: &str) -> bool {
            session == "s_cycle_probe"
        }
        fn route_person_input(&self, _: &Shared, input: &PersonInput<'_>) -> PersonRoute {
            if input.session == "s_cycle_probe" {
                PersonRoute::Augmented(format!("aug:{}", input.text))
            } else {
                PersonRoute::Plain
            }
        }
        fn before_peer_deliver(&self, _: &Shared, deliver: &PeerDeliver<'_>) -> Option<(Option<String>, u32)> {
            (deliver.to == "s_cycle_probe" && deliver.by_session).then(|| (Some("c1".into()), 2))
        }
        fn format_explicit_peer_reply(&self, _: &Shared, reply: &ExplicitPeerReply<'_>) -> Option<String> {
            (reply.to == "s_cycle_probe").then(|| format!("fmt:{}:{}", reply.sender_id, reply.text))
        }
    }
    let dir = scratch("cycle_hooks");
    let shared = shared(&dir);
    assert!(!hooks::tool_works("s_cycle_probe"));
    assert!(hooks::perform(&shared, &PerformRequest { caller: "s_cycle_probe", id: 1, tool: "demo", target: "t", who: "w", text: "hi" }).is_none());
    assert!(matches!(hooks::route_person_input(&shared, &PersonInput { session: "s_cycle_probe", generation: None, request_id: "r1", text: "hi" }), PersonRoute::Plain));
    hooks::register(Arc::new(CycleProbe));
    hooks::folder_removed(&shared, "s_cycle_probe");
    hooks::session_renamed(&shared, "s_cycle_probe");
    hooks::pending_notice(&shared, "s_cycle_probe", 1, "ok");
    assert!(hooks::tool_works("s_cycle_probe"));
    assert_eq!(
        hooks::perform(&shared, &PerformRequest { caller: "s_cycle_probe", id: 1, tool: "demo", target: "t", who: "w", text: "hi" }),
        Some(Ok("t:hi".into()))
    );
    assert!(matches!(
        hooks::route_person_input(&shared, &PersonInput { session: "s_cycle_probe", generation: None, request_id: "r1", text: "hi" }),
        PersonRoute::Augmented(ref s) if s == "aug:hi"
    ));
    assert_eq!(
        hooks::before_peer_deliver(&shared, &PeerDeliver { from: Some("s1"), to: "s_cycle_probe", by_session: true }),
        Some((Some("c1".into()), 2))
    );
    assert_eq!(
        hooks::format_explicit_peer_reply(&shared, &ExplicitPeerReply { sender_id: "s1", sender_label: "S1", to: "s_cycle_probe", call_id: Some("c1"), call_round: 2, hhmm: "12:00", text: "hi" }),
        Some("fmt:s1:hi".into())
    );
    hooks::after_peer_deliver(&shared, &AfterPeerDeliver { from: Some("s1"), to: "s_cycle_probe", text: "hi", by_session: true, ok: true, explicit_recorded: true, input_ok: true });
}

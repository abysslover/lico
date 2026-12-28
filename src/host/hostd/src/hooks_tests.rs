//! What the kernel asks of the parts of `hooks` (M28-P07b): the keys of a status line and of the account list, what is asked before a session is closed or deleted and what is done
//! after, what is said when a program ends, and who may refuse an input. The parts here only record what they were asked (`with_parts` gives them to this thread alone), so no folder,
//! worktree or process is touched; what each real part does is tested by its own module's tests and by the tests that run the executable (`tests/stage`).

use crate::core::Shared;
use crate::hooks::*;
use crate::session::Session;
use serde_json::{Map, Value};
use std::sync::Arc;
use crate::core;
use crate::session::{Origin, State};
use crate::test_shared::{world, ONE};
use serde_json::json;
use std::sync::Mutex;

type Log = Arc<Mutex<Vec<String>>>;

struct Rec {
    name: &'static str,
    log: Log,
    removes: bool,
    refuses: Option<&'static str>,
    serves: Option<&'static str>,
    offers: bool,
    waits: bool,
    logins: usize,
}

fn rec(name: &'static str, log: &Log) -> Rec {
    Rec { name, log: log.clone(), removes: false, refuses: None, serves: None, offers: false, waits: false, logins: 0 }
}

impl Rec {
    fn said(&self, what: String) {
        self.log.lock().unwrap().push(format!("{} {what}", self.name));
    }
}

impl Part for Rec {
    fn status_prepare(&self, _: &Shared) {
        self.said("status_prepare".into());
    }
    fn status_host(&self, _: &Shared, reply: &mut Map<String, Value>) {
        reply.insert(format!("host_{}", self.name), json!(true));
    }
    fn waits(&self, _: &Session) -> bool {
        self.waits
    }
    fn running_logins(&self, _: &Shared) -> usize {
        self.logins
    }
    fn save_registry(&self, _: &Shared) {
        self.said("save_registry".into());
    }
    fn entry(&self, _: &Shared, entry: &mut Value, s: &Session) {
        entry[format!("entry_{}", self.name)] = json!(s.id);
    }
    fn entry_late(&self, _: &Shared, entry: &mut Value, s: &Session) {
        entry[format!("late_{}", self.name)] = json!(entry.get("state").cloned());
        let _ = s;
    }
    fn account_entry(&self, _: &Arc<Shared>, account: &str, entry: &mut Value) {
        entry[format!("account_{}", self.name)] = json!(account);
    }
    fn account_reply(&self, _: &Shared, reply: &mut Map<String, Value>) {
        reply.insert(format!("reply_{}", self.name), json!(true));
    }
    fn check_removal(&self, _: &Shared, s: &Session, policy: Option<&str>, force_dirty: bool) -> Result<bool, &'static str> {
        self.said(format!("check {} {policy:?} {force_dirty}", s.id));
        match (self.refuses, self.removes) {
            (Some(code), _) => Err(code),
            (None, removes) => Ok(removes),
        }
    }
    fn remove_checked(&self, _: &Shared, repo: Option<&str>, id: &str) {
        self.said(format!("remove_checked {repo:?} {id}"));
    }
    fn program_ended(&self, session: &str) {
        self.said(format!("ended {session}"));
    }
    fn removed(&self, _: &Shared, session: &str, scratch: bool) {
        self.said(format!("removed {session} {scratch}"));
    }
    fn stopping(&self) {
        self.said("stopping".into());
    }
    fn refuse_input(&self, _: &Session) -> Result<(), &'static str> {
        self.said("refuse_input".into());
        self.refuses.map_or(Ok(()), Err)
    }
    fn input_text(&self, _: &Shared, session: &str, origin: Origin, text: &str, llm: Option<String>) -> Option<String> {
        self.said(format!("input_text {session} {origin:?} {text} {llm:?}"));
        Some(format!("{}{}", llm.unwrap_or_default(), self.name))
    }
    fn input_sent(&self, _: &Shared, session: &str, text: &str) {
        self.said(format!("input_sent {session} {text}"));
    }
    fn tool(&self, _: &Arc<Shared>, caller: &str, name: &str, arguments: &Map<String, Value>) -> Option<Result<String, String>> {
        self.said(format!("tool {caller} {name} {}", arguments.len()));
        (self.serves == Some(name)).then(|| Ok(format!("served by {}", self.name)))
    }
    fn offers_tool(&self, _: &Shared, session: &str, name: &str) -> Option<bool> {
        self.said(format!("offers {session} {name}"));
        (self.serves == Some(name)).then_some(self.offers)
    }
}

fn log() -> Log {
    Arc::default()
}

fn said(log: &Log) -> Vec<String> {
    log.lock().unwrap().clone()
}

fn parts_of(list: Vec<Rec>) -> Vec<Arc<dyn Part>> {
    list.into_iter().map(|r| Arc::new(r) as Arc<dyn Part>).collect()
}

#[test]
fn every_part_is_asked_in_the_order_it_was_registered_and_a_part_that_gives_nothing_changes_nothing() {
    struct Silent;
    impl Part for Silent {}
    let l = log();
    let w = world(&[ONE]);
    with_parts(parts_of(vec![rec("a", &l), rec("b", &l)]).into_iter().chain([Arc::new(Silent) as Arc<dyn Part>]).collect(), || {
        stopping();
        program_ended("s1");
        removed(&w.shared, "s1", true);
        remove_checked(&w.shared, Some("repo"), "s1");
    });
    assert_eq!(
        said(&l),
        ["a stopping", "b stopping", "a ended s1", "b ended s1", "a removed s1 true", "b removed s1 true", "a remove_checked Some(\"repo\") s1", "b remove_checked Some(\"repo\") s1"]
    );
}

#[test]
fn a_removal_is_asked_of_every_part_and_is_wanted_when_any_part_wants_it_and_the_first_refusal_ends_the_question() {
    let w = world(&[ONE]);
    let l = log();
    let mut yes = rec("yes", &l);
    yes.removes = true;
    let no = rec("no", &l);
    let got = w.with(ONE, |s| with_parts(parts_of(vec![no, yes]), || check_removal(&w.shared, s, Some("remove"), true)));
    assert_eq!(got, Ok(true));
    let (first, second) = (Rec { removes: true, ..rec("first", &log()) }, rec("second", &log()));
    let got = w.with(ONE, |s| with_parts(parts_of(vec![first, second]), || check_removal(&w.shared, s, None, false)));
    assert_eq!(got, Ok(true), "a part that wants a removal is not undone by the one after it");
    assert_eq!(said(&l), ["no check s1 Some(\"remove\") true", "yes check s1 Some(\"remove\") true"].map(|x| x.replace("s1", ONE)));
    let l = log();
    let mut refuses = rec("refuses", &l);
    refuses.refuses = Some("worktree_dirty");
    let got = w.with(ONE, |s| with_parts(parts_of(vec![rec("before", &l), refuses, rec("after", &l)]), || check_removal(&w.shared, s, None, false)));
    assert_eq!(got, Err("worktree_dirty"));
    assert_eq!(said(&l).len(), 2, "the part after the refusal is not asked: {:?}", said(&l));
    let none = w.with(ONE, |s| with_parts(Vec::new(), || check_removal(&w.shared, s, None, false)));
    assert_eq!(none, Ok(false), "no part, nothing to remove");
}

#[test]
fn a_line_of_the_status_carries_the_keys_of_the_parts_early_for_a_provider_session_and_late_for_every_session() {
    let w = world(&[ONE, "b2"]);
    w.with(ONE, |s| s.provider = "claude");
    let l = log();
    let reply = with_parts(parts_of(vec![rec("p", &l)]), || core::status(&w.shared)).unwrap();
    let lines = reply["sessions"].as_array().unwrap();
    let of = |id: &str| lines.iter().find(|e| e["session"] == id).unwrap().clone();
    assert_eq!(of(ONE)["entry_p"], ONE, "a provider session has the early keys");
    assert!(of("b2").get("entry_p").is_none(), "a plain one has none");
    assert!(of(ONE).get("late_p").is_some() && of("b2").get("late_p").is_some(), "the late keys are on every line");
}

#[test]
fn the_account_list_carries_the_keys_of_the_parts_on_each_line_and_beside_the_accounts() {
    let w = world(&[]);
    let id = crate::accounts::of(&w.shared).lock().unwrap().create("claude", "x").map_err(|e| e.to_string()).unwrap().id;
    let l = log();
    let reply = with_parts(parts_of(vec![rec("p", &l)]), || crate::admin::account_list(&w.shared)).unwrap();
    assert_eq!(reply["reply_p"], true);
    let accounts = reply["accounts"].as_array().unwrap();
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0]["account_p"], id.as_str());
}

#[test]
fn deleting_a_session_asks_the_parts_before_and_tells_them_after_in_the_order_the_kernel_always_did() {
    let w = world(&[ONE]);
    let generation = w.with(ONE, |s| s.generation as i64);
    let l = log();
    let mut p = rec("p", &l);
    p.removes = true;
    with_parts(parts_of(vec![p]), || core::session_purge_with(&w.shared, ONE, generation, Some("remove"), false)).unwrap();
    assert_eq!(said(&l), [format!("p check {ONE} Some(\"remove\") false"), format!("p ended {ONE}"), format!("p removed {ONE} true"), format!("p remove_checked None {ONE}"), "p save_registry".to_string()], "the registry is written last");
    assert!(core::find(&w.shared, ONE).is_none(), "the session is gone");
    // a part that does not want a removal is not told to remove, and a refusal leaves the session where it is
    let w = world(&[ONE]);
    let generation = w.with(ONE, |s| s.generation as i64);
    let l = log();
    with_parts(parts_of(vec![rec("p", &l)]), || core::session_purge_with(&w.shared, ONE, generation, None, false)).unwrap();
    assert!(!said(&l).iter().any(|x| x.contains("remove_checked")), "{:?}", said(&l));
    let w = world(&[ONE]);
    let generation = w.with(ONE, |s| s.generation as i64);
    let l = log();
    let mut refuses = rec("p", &l);
    refuses.refuses = Some("worktree_dirty");
    let got = with_parts(parts_of(vec![refuses]), || core::session_purge_with(&w.shared, ONE, generation, Some("remove"), false));
    assert_eq!(got.unwrap_err(), "worktree_dirty");
    assert!(core::find(&w.shared, ONE).is_some(), "nothing was removed");
    assert_eq!(said(&l), [format!("p check {ONE} Some(\"remove\") false")]);
}

#[test]
fn closing_a_running_session_ends_its_program_for_the_parts_and_removes_what_they_approved() {
    let w = world(&[ONE]);
    let generation = w.with(ONE, |s| {
        s.provider = "claude";
        s.codex_thread = Some("thread".into());
        s.state = State::Running;
        s.generation as i64
    });
    let l = log();
    let mut p = rec("p", &l);
    p.removes = true;
    let (reply, _) = crate::program_calls_tests::asked(|_| {
        with_parts(parts_of(vec![p]), || crate::lifecycle::session_close_opts(&w.shared, ONE, generation, Some("remove"), false, false))
    });
    reply.unwrap();
    let said = said(&l);
    assert_eq!(said.first().map(String::as_str), Some(format!("p check {ONE} Some(\"remove\") false").as_str()), "{said:?}");
    assert!(said.contains(&format!("p ended {ONE}")), "{said:?}");
    assert_eq!(said.last().map(String::as_str), Some(format!("p remove_checked None {ONE}").as_str()), "{said:?}");
}

#[test]
fn an_input_and_an_answer_are_refused_by_the_first_part_that_refuses_and_reach_no_program() {
    let w = world(&[ONE]);
    let generation = w.with(ONE, |s| {
        s.provider = "claude";
        s.state = State::Running;
        s.claude = Some(Box::new(0u8));
        s.approvals.push((7, "may it?".into()));
        s.generation as i64
    });
    let l = log();
    let mut refuses = rec("p", &l);
    refuses.refuses = Some("read_only");
    let ((input, answer), said_by_programs) = crate::program_calls_tests::asked(|_| {
        with_parts(parts_of(vec![refuses]), || {
            (crate::input::send(&w.shared, ONE, None, "r1", "hello", Origin::Person, None), crate::input::approval_answer(&w.shared, ONE, generation, 7, "allow", false))
        })
    });
    assert_eq!((input.unwrap_err(), answer.unwrap_err()), ("read_only", "read_only"));
    assert!(said_by_programs.is_empty(), "no program was asked: {said_by_programs:?}");
    let asked: Vec<String> = said(&l);
    assert_eq!(asked.iter().filter(|x| x.ends_with("refuse_input")).count(), 2, "asked once for the input and once for the answer: {asked:?}");
    assert_eq!(asked.iter().filter(|x| x.contains("input_text")).count(), 1, "the words were shaped before the refusal: {asked:?}");
    assert!(!asked.iter().any(|x| x.contains("input_sent")), "a refused input was not sent, so nobody heard it: {asked:?}");
}

#[test]
fn a_mode_switch_of_a_running_claude_session_ends_its_program_for_the_parts() {
    let w = world(&[ONE]);
    let generation = w.with(ONE, |s| {
        s.provider = "claude";
        s.state = State::Running;
        s.claude = Some(Box::new(0u8));
        s.generation as i64
    });
    let l = log();
    let (reply, _) = crate::program_calls_tests::asked(|_| with_parts(parts_of(vec![rec("p", &l)]), || crate::admin::session_mode(&w.shared, ONE, generation, "default")));
    reply.unwrap();
    assert_eq!(said(&l), [format!("p ended {ONE}")]);
}

// What the real parts do, through the registry that the tests start with (`parts::all`): the kernel names none of them, so each of these goes through `hooks`.

#[test]
fn the_account_list_has_the_native_homes_beside_the_accounts_and_the_signed_in_word_on_each_account() {
    let w = world(&[]);
    crate::accounts::of(&w.shared).lock().unwrap().create("claude", "x").map_err(|e| e.to_string()).unwrap();
    let reply = crate::admin::account_list(&w.shared).unwrap();
    let native = reply["native"].as_array().expect("the native entries");
    assert_eq!(native.iter().map(|e| e["provider"].as_str().unwrap()).collect::<Vec<_>>(), ["claude", "codex"]);
    assert!(reply["accounts"][0].as_object().unwrap().contains_key("signed_in"), "the word is there, null when the program has not said");
}

#[test]
fn deleting_a_session_takes_its_scratch_folder_and_the_worktree_the_person_asked_to_remove_and_not_one_they_did_not() {
    const ID: &str = "s0123456789abcdef";
    for (policy, worktree_stays) in [(Some("remove"), false), (None, true)] {
        let w = world(&[ID]);
        let (scratch, worktree) = (w.shared.cfg.workspace_root.join(ID), w.shared.cfg.workspace_root.join("worktrees").join(ID));
        std::fs::create_dir_all(&scratch).unwrap();
        std::fs::create_dir_all(&worktree).unwrap();
        let generation = w.with(ID, |s| {
            s.settings.worktree_repo = Some("a-repository-that-is-not-there".into());
            s.generation as i64
        });
        core::session_purge_with(&w.shared, ID, generation, policy, true).unwrap();
        assert!(!scratch.exists(), "the scratch folder of the session goes ({policy:?})");
        assert_eq!(worktree.exists(), worktree_stays, "{policy:?}");
    }
}

#[test]
fn a_line_of_the_status_says_who_closed_the_session_through_the_memory_part() {
    let w = world(&[ONE]);
    crate::guard::record(ONE, Some("guard"));
    let reply = core::status(&w.shared).unwrap();
    crate::guard::clear(ONE);
    assert_eq!(reply["sessions"][0]["closed_by"], "guard");
}

#[test]
fn the_words_of_an_input_pass_through_every_part_in_order_and_a_part_that_gives_nothing_leaves_them() {
    struct Silent;
    impl Part for Silent {}
    let l = log();
    let w = world(&[ONE]);
    let got = with_parts(parts_of(vec![rec("a", &l), rec("b", &l)]).into_iter().chain([Arc::new(Silent) as Arc<dyn Part>]).collect(), || {
        input_text(&w.shared, ONE, Origin::Person, "hello", Some("start-".into()))
    });
    assert_eq!(got.as_deref(), Some("start-ab"), "each part is given what the one before made of the words");
    assert_eq!(said(&l), [format!("a input_text {ONE} Person hello Some(\"start-\")"), format!("b input_text {ONE} Person hello Some(\"start-a\")")]);
    let none = with_parts(vec![Arc::new(Silent) as Arc<dyn Part>], || input_text(&w.shared, ONE, Origin::Person, "hello", None));
    assert_eq!(none, None, "words that no part touched go as typed");
    assert_eq!(with_parts(Vec::new(), || input_text(&w.shared, ONE, Origin::Person, "hello", Some("m".into()))).as_deref(), Some("m"), "no part, the words stay");
}

#[test]
fn every_part_hears_a_text_that_was_sent_in_order() {
    let l = log();
    let w = world(&[ONE]);
    with_parts(parts_of(vec![rec("a", &l), rec("b", &l)]), || input_sent(&w.shared, ONE, "/refresh"));
    assert_eq!(said(&l), [format!("a input_sent {ONE} /refresh"), format!("b input_sent {ONE} /refresh")]);
}

#[test]
fn a_tool_is_served_by_the_first_part_that_serves_it_and_offered_by_that_part_alone() {
    let l = log();
    let w = world(&[ONE]);
    let (mut a, mut b) = (rec("a", &l), rec("b", &l));
    (a.serves, a.offers) = (Some("bot"), false);
    (b.serves, b.offers) = (Some("decision"), true);
    let args = Map::new();
    with_parts(parts_of(vec![a, b]), || {
        assert_eq!(tool(&w.shared, ONE, "decision", &args), Some(Ok("served by b".into())), "the part after the one that does not serve it");
        assert_eq!(tool(&w.shared, ONE, "bot", &args), Some(Ok("served by a".into())));
        assert_eq!(tool(&w.shared, ONE, "other", &args), None, "a tool no part serves");
        assert!(offers_tool(&w.shared, ONE, "decision"), "offered by the part that serves it");
        assert!(!offers_tool(&w.shared, ONE, "bot"), "its part says no");
        assert!(!offers_tool(&w.shared, ONE, "other"), "no part serves it, so no part offers it");
    });
    let (mut first, mut second) = (rec("first", &l), rec("second", &l));
    (first.serves, first.offers) = (Some("decision"), false);
    (second.serves, second.offers) = (Some("decision"), true);
    with_parts(parts_of(vec![first, second]), || {
        assert_eq!(tool(&w.shared, ONE, "decision", &args), Some(Ok("served by first".into())), "two parts that serve it: the first answers");
        assert!(!offers_tool(&w.shared, ONE, "decision"), "and the first says whether it is offered");
    });
}

#[test]
fn a_text_a_person_sent_is_told_to_the_parts_once_it_was_accepted_and_a_text_of_a_session_is_not() {
    let w = world(&[ONE]);
    let l = log();
    let (person, session) = with_parts(parts_of(vec![rec("p", &l)]), || {
        (crate::input::send(&w.shared, ONE, None, "r1", "hello", Origin::Person, None), crate::input::send(&w.shared, ONE, None, "r2", "from a session", Origin::Session(1), None))
    });
    assert!(person.is_ok() && session.is_ok(), "{person:?} {session:?}");
    let heard: Vec<String> = said(&l).into_iter().filter(|x| x.contains("input_sent")).collect();
    assert_eq!(heard, [format!("p input_sent {ONE} hello")], "only the person's own text is told: {heard:?}");
}

#[test]
fn the_status_hooks_are_asked_of_every_part_in_order_and_their_answers_are_added_or_summed() {
    let w = world(&[ONE]);
    let log: Log = Arc::default();
    let (mut a, mut b) = (rec("a", &log), rec("b", &log));
    (a.logins, b.logins, b.waits) = (2, 3, true);
    let session = w.with(ONE, |s| s.id.clone());
    with_parts(parts_of(vec![a, b]), || {
        status_prepare(&w.shared);
        let mut reply = Map::new();
        status_host(&w.shared, &mut reply);
        assert_eq!((reply.get("host_a"), reply.get("host_b")), (Some(&json!(true)), Some(&json!(true))), "{reply:?}");
        assert_eq!(running_logins(&w.shared), 5, "the sign-ins of every part are summed");
        assert!(w.with(ONE, |s| waits(s)), "one part that says the agent waits is enough for {session}");
        save_registry(&w.shared);
    });
    assert_eq!(*log.lock().unwrap(), ["a status_prepare", "b status_prepare", "a save_registry", "b save_registry"]);
    assert!(!w.with(ONE, |s| waits(s)), "with the registered parts a session that asked for nothing does not wait");
    with_parts(Vec::new(), || assert_eq!(running_logins(&w.shared), 0, "no part, no sign-in"));
}

/// The three things an adapter takes a share in without a module of the host naming it (M30-P08): a session found again after a restart and a tab that is looked at
/// are told to every part, in order; a `session.create` is completed by the first part that takes it as its own, and by none when no part does.
#[test]
fn a_session_found_again_and_a_tab_looked_at_are_told_to_every_part_and_the_first_part_that_takes_a_create_completes_it() {
    struct Told(&'static str, Log, Option<Result<&'static str, &'static str>>);
    impl Part for Told {
        fn recovered(&self, s: &mut Session, clean: bool) {
            self.1.lock().unwrap().push(format!("{} recovered {} {clean}", self.0, s.id));
        }
        fn looked_at(&self, _: &Arc<Shared>, session: &Arc<Mutex<Session>>, s: &mut Session) {
            assert!(session.try_lock().is_err(), "the caller holds the session it gives");
            self.1.lock().unwrap().push(format!("{} looked_at {}", self.0, s.id));
        }
        fn complete_create(&self, _: &Shared, request: &Map<String, Value>) -> Option<Result<Map<String, Value>, &'static str>> {
            self.2.map(|answer| answer.map(|model| request.clone().into_iter().chain([("model".to_string(), json!(model))]).collect()))
        }
    }
    let w = world(&[ONE]);
    let l = log();
    let part = |name, answer| Arc::new(Told(name, l.clone(), answer)) as Arc<dyn Part>;
    let found = core::find(&w.shared, ONE).unwrap();
    let request = json!({"kind": "local", "resume_id": "s7"}).as_object().unwrap().clone();
    with_parts(vec![part("a", None), part("b", Some(Ok("of-b"))), part("c", Some(Err("of_c")))], || {
        let mut s = found.lock().unwrap();
        recovered(&mut s, true);
        recovered(&mut s, false);
        looked_at(&w.shared, &found, &mut s);
        let whole = complete_create(&w.shared, &request).expect("a part took it").expect("and completed it");
        assert_eq!(Value::Object(whole), json!({"kind": "local", "resume_id": "s7", "model": "of-b"}), "the first part that takes the request, and no part after it");
    });
    assert_eq!(said(&l), [format!("a recovered {ONE} true"), format!("b recovered {ONE} true"), format!("c recovered {ONE} true"), format!("a recovered {ONE} false"), format!("b recovered {ONE} false"), format!("c recovered {ONE} false"), format!("a looked_at {ONE}"), format!("b looked_at {ONE}"), format!("c looked_at {ONE}")]);
    assert_eq!(with_parts(vec![part("c", Some(Err("of_c"))), part("b", Some(Ok("of-b")))], || complete_create(&w.shared, &request)), Some(Err("of_c")), "a refusal is an answer too");
    assert_eq!(with_parts(vec![part("a", None)], || complete_create(&w.shared, &request)), None, "no part took it: the request is as the person made it");
    struct Silent;
    impl Part for Silent {}
    let before = said(&l).len();
    with_parts(vec![Arc::new(Silent) as Arc<dyn Part>], || {
        let mut s = found.lock().unwrap();
        recovered(&mut s, true);
        looked_at(&w.shared, &found, &mut s);
        assert_eq!(complete_create(&w.shared, &request), None);
    });
    assert_eq!(said(&l).len(), before, "a part that gives nothing is asked and changes nothing");
}

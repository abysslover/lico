//! A conversation kept on another computer, opened by a second Lico (M30-P02). Two hosts built by hand, each with a state of its own, reach the same home through the
//! stand-in for `ssh` of `tests.rs`; the model server is the fake one, so no turn is billed and nothing leaves this machine.

use super::*;
use std::path::Path;

const HOST: &str = "gpu-box";

fn host(dir: &Path, name: &str, ssh: &Path, kind: &'static str) -> World {
    let mut cfg = crate::test_shared::config(&dir.join(name));
    cfg.ssh_bin = ssh.to_path_buf();
    World { shared: Arc::new(crate::test_shared::shared_with(cfg)), kind }
}

/// `session.create` as the socket takes it: the request is completed from the note there first.
fn asked(w: &World, more: Value) -> Result<serde_json::Map<String, Value>, &'static str> {
    let mut request = json!({"op": "session.create", "kind": w.kind, "ssh_host": HOST}).as_object().unwrap().clone();
    request.extend(more.as_object().unwrap().clone());
    let whole = crate::ipc::completed_create(&w.shared, &request)?;
    crate::new_session::session_create(&w.shared, w.kind, 0, 0, 4096, None, "auto", crate::folders::settings_of_request(&whole))
}

fn wait(what: &str, done: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn number_of(w: &World, id: &str) -> Option<String> {
    crate::core::find(&w.shared, id).unwrap().lock().unwrap().codex_thread.clone()
}

#[test]
fn a_second_lico_opens_the_conversation_the_first_made_shows_what_was_said_and_goes_on_with_it() {
    crate::seed_for_tests();
    let dir = std::env::temp_dir().join(format!("lico_local_two_{}", lico_util::random::random_hex(6)));
    let (ssh, _) = far_ssh(&dir.join("far"));
    let work = dir.join("far/far_home/work");
    std::fs::create_dir_all(&work).unwrap();
    let work = std::fs::canonicalize(&work).unwrap().to_str().unwrap().to_string();
    let kind: &'static str = Box::leak(format!("local-two-{}", lico_util::random::random_hex(4)).into_boxed_str());
    lico_driver::register(Arc::new(Port::with_kind(Arc::new(MemKeys::default()), kind)));
    let (one, two) = (host(&dir, "one", &ssh, kind), host(&dir, "two", &ssh, kind));
    let models = json!({"object": "list", "data": [{"id": "fake", "context_length": 262144, "capabilities": {"limits": {"context_window": 262144, "tools": true}}}]}).to_string();
    let fake = Fake::start(
        Script::new()
            .on("GET", "/v1/models", Behaviour::Answer(Reply::json(200, &models)))
            .times(1, "POST", CHAT, sse(&[text("the first answer"), Piece::Finish("stop".into()), Piece::End]))
            .on("POST", CHAT, sse(&[text("the second answer"), Piece::Finish("stop".into()), Piece::End])),
    )
    .unwrap();
    let kept = dir.join("far/far_home/.local/state/lico/kept/local");
    let said_there = |name: &str| std::fs::read_to_string(kept.join(format!("{name}.jsonl"))).unwrap();

    // the first Lico makes the conversation, in a folder of that computer
    let made = asked(&one, json!({"endpoint": fake.addr().to_string(), "api": "openai", "model": "fake", "context_tokens": 8192, "cwd": work})).unwrap();
    let (a, gen_a) = (made["session"].as_str().unwrap().to_string(), made["generation"].as_i64().unwrap());
    say(&one, &a, gen_a, "r1", "what is the first question");
    wait_idle(&one, &a);
    assert_eq!(number_of(&one, &a), Some(a.clone()), "the session is told the name of its record once the record is there");
    let note: Value = serde_json::from_slice(&std::fs::read(kept.join(format!("{a}.about"))).unwrap()).unwrap();
    assert_eq!(note, json!({"v": 1, "endpoint": fake.addr().to_string(), "api": "openai", "model": "fake", "context_tokens": 8192, "cwd": work}), "no word of the conversation is in the note of a session that has no title yet");

    // while the first holds it the second cannot, and nothing of the record is touched
    assert_eq!(asked(&two, json!({"resume_id": a})).unwrap_err(), "record_held");
    assert!(two.shared.sessions.read().unwrap().is_empty() && said_there(&a).contains("the first answer"));
    crate::lifecycle::session_close_opts(&one.shared, &a, gen_a, None, false, false).unwrap();

    // the second opens it by its name alone: the model server and the folder come from the note, and what was said is shown
    let end = Instant::now() + Duration::from_secs(10);
    let opened = loop {
        match asked(&two, json!({"resume_id": a})) {
            Err("record_held") if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)), // the first lets go of it when its turn thread has ended
            other => break other.unwrap(),
        }
    };
    let (b, gen_b) = (opened["session"].as_str().unwrap().to_string(), opened["generation"].as_i64().unwrap());
    assert_ne!(a, b);
    let shown = log(&two, &b);
    let at = |needle: &str| shown.iter().position(|l| l.contains(needle)).unwrap_or_else(|| panic!("{needle} is not in {shown:?}"));
    assert!(at(&format!("resumed {a}")) < at(">> what is the first question") && at(">> what is the first question") < at("the first answer"), "{shown:?}");
    {
        let found = crate::core::find(&two.shared, &b).unwrap();
        let s = found.lock().unwrap();
        let target = s.settings.target.as_ref().unwrap();
        assert_eq!((s.codex_thread.as_deref(), s.settings.cwd.as_deref(), target.addr, target.model.as_str(), target.context_tokens), (Some(a.as_str()), Some(work.as_str()), fake.addr(), "fake", 8192));
        assert_eq!(s.auto_title.as_deref(), Some("what is the first question"));
    }
    say(&two, &b, gen_b, "r2", "and the second");
    wait_idle(&two, &b);
    assert!(has(&log(&two, &b), "the second answer"));
    let sent: Value = serde_json::from_slice(&chat_reqs(&fake).last().unwrap().body).unwrap();
    let words: Vec<&str> = sent["messages"].as_array().unwrap().iter().skip(1).map(|m| m["content"].as_str().unwrap()).collect();
    assert_eq!(words, ["what is the first question", "the first answer", "and the second"], "the model is given what was said on the first Lico");
    assert_eq!(said_there(&a).lines().count(), 4, "one record, written by both: {}", said_there(&a));
    assert!(!kept.join(format!("{b}.jsonl")).exists() && !two.shared.cfg.registry_dir.join("local").join(format!("{b}.jsonl")).exists(), "the second made no record of its own");

    // the list of that folder names the conversation, and the tab that holds it here
    let list = |w: &World| {
        let request = json!({"cwd": work, "ssh_host": HOST});
        crate::chats::collect(&w.shared, request.as_object().unwrap(), &crate::chats_port::HostAccountsPort).unwrap().items
    };
    let seen: Vec<(String, String, Option<String>, String)> = list(&two).into_iter().map(|it| (it.provider, it.provider_session, it.open_session, it.title)).collect();
    assert_eq!(seen, [("local".to_string(), a.clone(), Some(b.clone()), "what is the first question".to_string())]);
    assert_eq!(list(&one).into_iter().map(|it| it.open_session).collect::<Vec<_>>(), [Some(a.clone())], "the first Lico names its own session, which was closed and not deleted");
    // asked for again it is the same tab, and a name with no record makes nothing
    let again = asked(&two, json!({"resume_id": a})).unwrap();
    assert_eq!((again["session"].as_str(), again["already_open"].as_bool()), (Some(b.as_str()), Some(true)));
    assert_eq!(asked(&two, json!({"resume_id": "s0000000000000000"})).unwrap_err(), "record_not_found");
    assert_eq!(asked(&two, json!({"resume_id": "s0000000000000000", "endpoint": fake.addr().to_string(), "api": "openai", "model": "fake"})).unwrap_err(), "record_not_found");
    assert_eq!((two.shared.sessions.read().unwrap().len(), std::fs::read_dir(&kept).unwrap().count()), (1, 2), "no session and no record were made for it");

    // the first cannot go on while the second holds it; the second deletes the conversation, and the first then says it is gone and begins no empty one
    assert_eq!(crate::core::session_resume(&one.shared, &a, gen_a).unwrap_err(), "record_held");
    crate::core::session_purge(&two.shared, &b, gen_b).unwrap();
    wait("the record and its note are still on the other computer", || std::fs::read_dir(&kept).unwrap().count() == 0);
    assert_eq!(crate::core::session_resume(&one.shared, &a, gen_a).unwrap_err(), "record_not_found");
    assert!(has(&log(&one, &a), &format!("[the conversation kept on {HOST} is no longer there")), "{:?}", log(&one, &a));
    assert_eq!(std::fs::read_dir(&kept).unwrap().count(), 0, "no new record in its place");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A stand-in before the stand-in: the questions about a held record and the removals are written down, and while the file `silent` is there the other computer
/// does not answer that question (it answers what is asked next: a computer that is back a moment later).
fn watched_ssh(dir: &Path, ssh: &Path) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
    let (watched, calls, silent) = (dir.join("watched_ssh.sh"), dir.join("calls.log"), dir.join("silent"));
    let script = format!(
        "#!/bin/sh\nfor last; do :; done\ncase \"$last\" in\n*record*held*local*) echo held >> {calls}; [ -e {silent} ] && exit 255 ;;\n*record*remove*local*) echo remove >> {calls} ;;\nesac\nexec {ssh} \"$@\"\n",
        silent = silent.display(),
        calls = calls.display(),
        ssh = ssh.display()
    );
    lico_testkit::stand_in(&watched, &script);
    (watched, calls, silent)
}

#[test]
fn a_conversation_another_lico_has_open_is_not_deleted_and_one_whose_computer_is_silent_is_said_to_stay_there() {
    crate::seed_for_tests();
    let dir = std::env::temp_dir().join(format!("lico_local_delete_{}", lico_util::random::random_hex(6)));
    let (mock, _) = far_ssh(&dir.join("far"));
    let (ssh, calls, silent) = watched_ssh(&dir, &mock);
    let work = dir.join("far/far_home/work");
    std::fs::create_dir_all(&work).unwrap();
    let work = std::fs::canonicalize(&work).unwrap().to_str().unwrap().to_string();
    let kind: &'static str = Box::leak(format!("local-delete-{}", lico_util::random::random_hex(4)).into_boxed_str());
    lico_driver::register(Arc::new(Port::with_kind(Arc::new(MemKeys::default()), kind)));
    let (one, two) = (host(&dir, "one", &ssh, kind), host(&dir, "two", &ssh, kind));
    let models = json!({"object": "list", "data": [{"id": "fake", "context_length": 262144, "capabilities": {"limits": {"context_window": 262144, "tools": true}}}]}).to_string();
    let fake = Fake::start(Script::new().on("GET", "/v1/models", Behaviour::Answer(Reply::json(200, &models))).on("POST", CHAT, sse(&[text("an answer"), Piece::Finish("stop".into()), Piece::End]))).unwrap();
    let kept = dir.join("far/far_home/.local/state/lico/kept/local");
    let record = |name: &str| kept.join(format!("{name}.jsonl"));
    let asked_there = |word: &str| std::fs::read_to_string(&calls).unwrap_or_default().lines().filter(|l| *l == word).count();
    let free = |w: &World, name: &str| lico_ssh::ssh_record::held(&w.shared, HOST, "local", name, 0, 5) == Ok(false);
    let make = |w: &World| {
        let made = asked(w, json!({"endpoint": fake.addr().to_string(), "api": "openai", "model": "fake", "context_tokens": 8192, "cwd": work})).unwrap();
        (made["session"].as_str().unwrap().to_string(), made["generation"].as_i64().unwrap())
    };
    let open = |w: &World, name: &str| {
        let end = Instant::now() + Duration::from_secs(10);
        let opened = loop {
            match asked(w, json!({"resume_id": name})) {
                Err("record_held") if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)), // the one that closed it lets go when its turn thread has ended
                other => break other.unwrap(),
            }
        };
        (opened["session"].as_str().unwrap().to_string(), opened["generation"].as_i64().unwrap())
    };

    // the first Lico makes the conversation and closes it; the second opens it and has it open now
    let (a, gen_a) = make(&one);
    say(&one, &a, gen_a, "r1", "what is the first question");
    wait_idle(&one, &a);
    crate::lifecycle::session_close_opts(&one.shared, &a, gen_a, None, false, false).unwrap();
    let (b, gen_b) = open(&two, &a);
    let before = std::fs::read(record(&a)).unwrap();

    // the first is asked to delete it: refused, and the session, the record and its note are as they were; the second goes on writing
    let began = Instant::now();
    assert_eq!(crate::core::session_purge(&one.shared, &a, gen_a).unwrap_err(), "record_held");
    assert!(began.elapsed() < Duration::from_secs(8), "the window waits 8 s for the host: {:?}", began.elapsed());
    {
        let found = crate::core::find(&one.shared, &a).expect("the session whose deletion was refused is still there");
        let s = found.lock().unwrap();
        assert!(!s.purged && s.state == crate::session::State::Disconnected && s.generation as i64 == gen_a);
    }
    assert_eq!(std::fs::read(record(&a)).unwrap(), before);
    assert!(kept.join(format!("{a}.about")).exists() && asked_there("held") == 1 && asked_there("remove") == 0);
    say(&two, &b, gen_b, "r2", "and the second");
    wait_idle(&two, &b);
    assert!(has(&log(&two, &b), "an answer") && std::fs::read(record(&a)).unwrap().len() > before.len(), "the holder lost nothing by the question");

    // the second closes it; the other computer does not answer the question: the first deletes its session here, is told that the record stays there, and
    // nothing is removed after, though the computer would answer a removal
    crate::lifecycle::session_close_opts(&two.shared, &b, gen_b, None, false, false).unwrap();
    wait("the second Lico still holds the record it closed", || free(&one, &a));
    let whole = std::fs::read(record(&a)).unwrap();
    std::fs::write(&silent, b"").unwrap();
    let reply = crate::core::session_purge(&one.shared, &a, gen_a).unwrap();
    assert_eq!(reply["kept_there"], json!({"ssh_host": HOST, "error": "ssh_unreachable"}));
    assert!(crate::core::find(&one.shared, &a).is_none(), "it is deleted here: a session of a computer that is gone must not stay for ever");
    std::thread::sleep(Duration::from_millis(500)); // a removal that was made ready behind the answer would have run by now
    assert_eq!((std::fs::read(record(&a)).unwrap(), asked_there("remove")), (whole, 0), "what the person was told stays true when the computer answers again");
    std::fs::remove_file(&silent).unwrap();

    // the second brings it back and deletes it while it runs: its own connection holds the record, so nothing is asked, and the record goes there
    let gen_b = crate::core::session_resume(&two.shared, &b, gen_b).unwrap()["generation"].as_i64().unwrap();
    let asked_before = asked_there("held");
    let reply = crate::core::session_purge(&two.shared, &b, gen_b).unwrap();
    assert!(reply.get("kept_there").is_none() && asked_there("held") == asked_before, "{reply:?}");
    wait("the record and its note are still on the other computer", || std::fs::read_dir(&kept).unwrap().count() == 0);

    // a conversation nobody has open is asked about once, deleted, and removed there
    let (c, gen_c) = make(&one);
    say(&one, &c, gen_c, "r3", "another conversation");
    wait_idle(&one, &c);
    crate::lifecycle::session_close_opts(&one.shared, &c, gen_c, None, false, false).unwrap();
    wait("the first Lico still holds the record it closed", || free(&one, &c));
    let asked_before = asked_there("held");
    let reply = crate::core::session_purge(&one.shared, &c, gen_c).unwrap();
    assert!(reply.get("kept_there").is_none() && asked_there("held") == asked_before + 1, "{reply:?}");
    wait("the record of a conversation nobody had open is still there", || std::fs::read_dir(&kept).unwrap().count() == 0);
    assert_eq!(asked_there("remove"), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

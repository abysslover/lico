//! The lines of a conversation kept on another computer (M30-P02, the owner's answer of 2026-12-23): no file of this computer holds one of them. A host that is
//! started again shows the conversation from the record there, with the times the record says, and a log an earlier Lico kept goes once a start read the record.
//! The far end is the stand-in for `ssh` of `tests.rs` and the model server is the fake one: nothing leaves this machine.

use super::*;
use std::path::Path;

const HOST: &str = "gpu-box";

fn host(state: &Path, ssh: &Path, kind: &'static str) -> World {
    let mut cfg = crate::test_shared::config(state);
    cfg.ssh_bin = ssh.to_path_buf();
    World { shared: Arc::new(crate::test_shared::shared_with(cfg)), kind }
}

/// The files of this computer that hold lines of the session, or their times.
fn line_files(w: &World, id: &str) -> Vec<String> {
    let mut found = Vec::new();
    for folder in [w.shared.cfg.log_dir.clone(), crate::stamps::dir_for(&w.shared.cfg.log_dir)] {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(&format!("{id}.")) {
                found.push(name);
            }
        }
    }
    found.sort();
    found
}

struct Rig {
    dir: std::path::PathBuf,
    ssh: std::path::PathBuf,
    kind: &'static str,
    fake: Fake,
}

impl Rig {
    fn new(tag: &str) -> Rig {
        crate::seed_for_tests();
        let dir = std::env::temp_dir().join(format!("lico_local_lines_{tag}_{}", lico_util::random::random_hex(6)));
        let (ssh, _) = far_ssh(&dir.join("far"));
        let kind: &'static str = Box::leak(format!("local-lines-{}", lico_util::random::random_hex(4)).into_boxed_str());
        lico_driver::register(Arc::new(Port::with_kind(Arc::new(MemKeys::default()), kind)));
        let models = json!({"object": "list", "data": [{"id": "fake", "context_length": 262144, "capabilities": {"limits": {"context_window": 262144, "tools": true}}}]}).to_string();
        let script = Script::new()
            .on("GET", "/v1/models", Behaviour::Answer(Reply::json(200, &models)))
            .times(1, "POST", CHAT, sse(&[text("the first answer\nin two lines"), Piece::Finish("stop".into()), Piece::End]))
            .on("POST", CHAT, sse(&[text("the second answer"), Piece::Finish("stop".into()), Piece::End]));
        Rig { dir, ssh, kind, fake: Fake::start(script).unwrap() }
    }

    /// A host over the one state of this computer: made again, it is the host started again.
    fn host(&self) -> World {
        host(&self.dir.join("state"), &self.ssh, self.kind)
    }

    fn record(&self, name: &str) -> std::path::PathBuf {
        self.dir.join("far/far_home/.local/state/lico/kept/local").join(format!("{name}.jsonl"))
    }

    /// A conversation of one turn, made by `w`, closed and written to the registry: what a host that ends leaves.
    fn one_turn(&self, w: &World) -> (String, i64) {
        let settings = crate::folders::settings_of_request(json!({"endpoint": self.fake.addr().to_string(), "api": "openai", "model": "fake", "context_tokens": 8192, "ssh_host": HOST}).as_object().unwrap());
        let made = crate::new_session::session_create(&w.shared, w.kind, 0, 0, 4096, None, "auto", settings).unwrap();
        let (id, generation) = (made["session"].as_str().unwrap().to_string(), made["generation"].as_i64().unwrap());
        say(w, &id, generation, "r1", "what is the first question");
        wait_idle(w, &id);
        (id, generation)
    }

    /// The session is closed and the host ends: the registry is written, and the record there is let go of.
    fn end(&self, w: &World, id: &str, generation: i64) {
        crate::lifecycle::session_close_opts(&w.shared, id, generation, None, false, false).unwrap();
        crate::registry::save(&w.shared);
    }

    /// The host started again: the one session of the registry, and its generation.
    fn again(&self) -> (World, i64) {
        let w = self.host();
        assert_eq!(crate::registry::recover(&w.shared), Ok(1));
        let generation = w.shared.sessions.read().unwrap()[0].lock().unwrap().generation as i64;
        (w, generation)
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Goes on with the session (its new generation); the record there is let go of a moment after the session before ended.
fn resume(w: &World, id: &str, generation: i64) -> Result<i64, &'static str> {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        match crate::core::session_resume(&w.shared, id, generation) {
            Err("record_held") if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
            other => return other.map(|reply| reply["generation"].as_i64().unwrap()),
        }
    }
}

fn in_memory(w: &World, id: &str) -> (bool, bool) {
    let found = crate::core::find(&w.shared, id).unwrap();
    let s = found.lock().unwrap();
    (s.keeps_lines_in_memory(), s.unshown)
}

fn count(lines: &[String], needle: &str) -> usize {
    lines.iter().filter(|line| line.contains(needle)).count()
}

#[test]
fn no_file_of_this_computer_holds_a_line_of_it_and_a_host_started_again_shows_it_whole_from_the_record_with_its_times() {
    let rig = Rig::new("again");
    let one = rig.host();
    let (a, gen_a) = rig.one_turn(&one);
    let shown = log(&one, &a);
    assert!(has(&shown, ">> what is the first question") && has(&shown, "the first answer") && has(&shown, "in two lines"), "{shown:?}");
    assert_eq!((line_files(&one, &a), in_memory(&one, &a)), (Vec::<String>::new(), (true, false)), "the lines are on the screen and in no file");
    assert!(!one.shared.cfg.registry_dir.join("local").join(format!("{a}.jsonl")).exists(), "and the record is not here either");
    // each line of the record there says when it was said
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let said: Vec<Value> = std::fs::read_to_string(rig.record(&a)).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert!(said.len() == 2 && said.iter().all(|line| line["at"].as_u64().is_some_and(|at| (now - 60..=now).contains(&at))), "{said:?}");
    rig.end(&one, &a, gen_a);
    drop(one);
    // the times of the record are set to a day long ago, to be told from the time of the opening
    let (asked_at, answered_at) = (1_600_000_000u64, 1_600_000_090u64);
    let old: Vec<String> = said.iter().zip([asked_at, answered_at]).map(|(line, at)| { let mut line = line.clone(); line["at"] = json!(at); line.to_string() + "\n" }).collect();
    let end = Instant::now() + Duration::from_secs(10);
    while lico_ssh::ssh_record::hold_existing(&rig.host().shared, HOST, "local", &a, 1 << 20).is_err() {
        assert!(Instant::now() < end, "the session that ended still holds its record");
        std::thread::sleep(Duration::from_millis(50));
    }
    std::fs::write(rig.record(&a), old.concat()).unwrap();

    // the host started again: the tab says where the conversation is, and nothing of it was read from this computer
    let (two, gen) = rig.again();
    let shown = log(&two, &a);
    assert_eq!(shown, [format!("[this conversation is kept on {HOST}: what was said is shown again when it goes on (type, or press Ctrl+R)]")]);
    assert_eq!((line_files(&two, &a), in_memory(&two, &a)), (Vec::<String>::new(), (true, true)));
    {
        let found = crate::core::find(&two.shared, &a).unwrap();
        assert_eq!(found.lock().unwrap().auto_title.as_deref(), Some("what is the first question"), "the registry keeps the title of the tab");
    }

    // it goes on: the conversation is shown from the record, every line of it, at the times the record says
    let gen = resume(&two, &a, gen).unwrap();
    let shown = log(&two, &a);
    let at = |needle: &str| shown.iter().position(|l| l.contains(needle)).unwrap_or_else(|| panic!("{needle} is not in {shown:?}"));
    assert!(at("is kept on") < at(&format!("resumed {a}")) && at(&format!("resumed {a}")) < at(">> what is the first question") && at(">> what is the first question") < at("the first answer") && at("the first answer") < at("in two lines"), "{shown:?}");
    let runs = {
        let found = crate::core::find(&two.shared, &a).unwrap();
        let s = found.lock().unwrap();
        s.stamps(0, s.last_seq() + 1).runs
    };
    let long_ago: Vec<(i64, u64)> = runs.iter().copied().filter(|run| run.1 < 1_700_000_000).collect();
    assert_eq!(long_ago, [(at(&format!("resumed {a}")) as i64, asked_at), (at("the first answer") as i64, answered_at)], "each saying has the time the record says of it: {runs:?}");
    assert_eq!(in_memory(&two, &a), (true, false));

    // the next turn is sent with what was said before, and the conversation is not shown a second time by a later start of the same host
    say(&two, &a, gen, "r2", "and the second");
    wait_idle(&two, &a);
    let sent: Value = serde_json::from_slice(&chat_reqs(&rig.fake).last().unwrap().body).unwrap();
    let words: Vec<&str> = sent["messages"].as_array().unwrap().iter().skip(1).map(|m| m["content"].as_str().unwrap()).collect();
    assert_eq!(words, ["what is the first question", "the first answer\nin two lines", "and the second"]);
    crate::lifecycle::session_close_opts(&two.shared, &a, gen, None, false, false).unwrap();
    let gen = resume(&two, &a, gen).unwrap();
    let shown = log(&two, &a);
    assert_eq!((count(&shown, ">> what is the first question"), count(&shown, "the second answer"), count(&shown, "resumed ")), (1, 1, 1), "{shown:?}");
    assert_eq!(line_files(&two, &a), Vec::<String>::new(), "and still no file of this computer holds a line");
    rig.end(&two, &a, gen);
}

/// The lines an earlier Lico wrote of the session into the files of this computer.
fn earlier_log(w: &World, id: &str) {
    let mut log = crate::session::Log::new(&w.shared.cfg.log_dir, id, 0);
    for (seq, line) in [">> what is the first question", "the first answer", "in two lines", "[turn finished]"].iter().enumerate() {
        log.append(seq as i64, line.as_bytes(), Some(1_600_000_000 + seq as u64)).unwrap();
    }
    log.sync();
}

#[test]
fn a_log_an_earlier_lico_kept_here_goes_once_a_start_read_the_record_there_and_its_lines_stay_on_the_screen() {
    let rig = Rig::new("earlier");
    let one = rig.host();
    let (a, gen_a) = rig.one_turn(&one);
    rig.end(&one, &a, gen_a);
    earlier_log(&one, &a);
    drop(one);
    let (two, gen) = rig.again();
    assert_eq!(log(&two, &a), [">> what is the first question", "the first answer", "in two lines", "[turn finished]"], "the lines come from the log of this computer, as before");
    assert_eq!((line_files(&two, &a).len(), in_memory(&two, &a)), (2, (false, false)), "a segment and its times: nothing is removed before a start read the record");

    let gen = resume(&two, &a, gen).unwrap();
    assert_eq!((line_files(&two, &a), in_memory(&two, &a)), (Vec::<String>::new(), (true, false)), "the record there was read with the conversation in it: the log here is gone");
    let shown = log(&two, &a);
    assert_eq!(&shown[..4], [">> what is the first question", "the first answer", "in two lines", "[turn finished]"], "and its lines are still on the screen");
    assert_eq!(count(&shown, "resumed "), 0, "they are not shown a second time: {shown:?}");
    say(&two, &a, gen, "r2", "and the second");
    wait_idle(&two, &a);
    assert!(has(&log(&two, &a), "the second answer") && line_files(&two, &a).is_empty());
    rig.end(&two, &a, gen);
    drop(two);

    // the host started once more: now the conversation is shown from the record
    let (three, gen) = rig.again();
    assert_eq!(log(&three, &a).len(), 1);
    let gen = resume(&three, &a, gen).unwrap();
    let shown = log(&three, &a);
    assert_eq!((count(&shown, ">> what is the first question"), count(&shown, ">> and the second"), count(&shown, "the second answer")), (1, 1, 1), "{shown:?}");
    rig.end(&three, &a, gen);
}

#[test]
fn a_log_stays_while_the_record_there_cannot_be_read_or_is_not_the_conversation_of_this_computer() {
    let rig = Rig::new("stays");
    let one = rig.host();
    let (a, gen_a) = rig.one_turn(&one);
    rig.end(&one, &a, gen_a);
    earlier_log(&one, &a);
    drop(one);

    // the other computer does not answer: the start fails and nothing is removed
    let off = host(&rig.dir.join("state"), Path::new("/nonexistent/ssh"), rig.kind);
    assert_eq!(crate::registry::recover(&off.shared), Ok(1));
    let gen = off.shared.sessions.read().unwrap()[0].lock().unwrap().generation as i64;
    assert!(crate::core::session_resume(&off.shared, &a, gen).is_err());
    assert_eq!((line_files(&off, &a).len(), in_memory(&off, &a).0, log(&off, &a).len() >= 4), (2, false, true));
    drop(off);

    // a session of a Lico that told it no record name, with a record of this computer that is not the one kept there: both stay, and so do the lines
    let (two, gen) = rig.again();
    crate::core::find(&two.shared, &a).unwrap().lock().unwrap().codex_thread = None;
    let here = two.shared.cfg.registry_dir.join("local");
    std::fs::create_dir_all(&here).unwrap();
    std::fs::write(here.join(format!("{a}.jsonl")), "{\"t\":\"user\",\"text\":\"another conversation\",\"v\":1}\n").unwrap();
    let gen = resume(&two, &a, gen).unwrap();
    let shown = log(&two, &a);
    assert!(has(&shown, "is not the one kept on gpu-box, and was left as it is"), "{shown:?}");
    let files = line_files(&two, &a);
    assert!(files.contains(&format!("{a}.{:020}.seg", 0)) && files.contains(&format!("{a}.times")) && in_memory(&two, &a) == (false, false), "the lines this computer keeps of the conversation stay too: {files:?}");
    assert_eq!(&log(&two, &a)[..4], [">> what is the first question", "the first answer", "in two lines", "[turn finished]"]);
    rig.end(&two, &a, gen);
}

#[test]
fn a_host_that_ended_before_it_wrote_the_title_or_the_name_of_the_record_shows_the_conversation_and_finds_the_title_in_it() {
    let rig = Rig::new("untold");
    let one = rig.host();
    let (a, gen_a) = rig.one_turn(&one);
    rig.end(&one, &a, gen_a);
    let registry = one.shared.cfg.registry_dir.join("sessions.json");
    drop(one);
    let written = |title: bool, name: bool| {
        let mut was: Value = serde_json::from_slice(&std::fs::read(&registry).unwrap()).unwrap();
        let entry = was["sessions"][0].as_object_mut().unwrap();
        assert_eq!((entry["auto_title"].as_str(), entry["provider_session"].as_str()), (Some("what is the first question"), Some(a.as_str())), "what a host that ends in peace wrote");
        if !title {
            entry.remove("auto_title");
        }
        if !name {
            entry.insert("provider_session".into(), Value::Null);
        }
        std::fs::write(&registry, was.to_string()).unwrap();
    };
    let title = |w: &World| crate::core::find(&w.shared, &a).unwrap().lock().unwrap().auto_title.clone();

    // the host ended a moment after the first words: the session knows its record, and no place of this computer says the title
    written(false, true);
    let (two, gen) = rig.again();
    assert_eq!((title(&two), log(&two, &a).len(), in_memory(&two, &a)), (None, 1, (true, true)), "the tab says where the conversation is");
    let gen = resume(&two, &a, gen).unwrap();
    assert_eq!(title(&two).as_deref(), Some("what is the first question"), "the title is found in the record there");
    rig.end(&two, &a, gen);
    drop(two);

    // it ended before it wrote either: nothing here says that there is a conversation, and the start shows what the record of its name holds all the same
    written(false, false);
    let (three, gen) = rig.again();
    assert_eq!((title(&three), log(&three, &a), in_memory(&three, &a)), (None, Vec::<String>::new(), (true, true)));
    let gen = resume(&three, &a, gen).unwrap();
    let shown = log(&three, &a);
    assert_eq!((count(&shown, ">> what is the first question"), count(&shown, "the first answer"), title(&three).as_deref()), (1, 1, Some("what is the first question")), "{shown:?}");
    let told = crate::core::find(&three.shared, &a).unwrap().lock().unwrap().codex_thread.clone();
    assert_eq!((told.as_deref(), line_files(&three, &a)), (Some(a.as_str()), Vec::<String>::new()), "and the session is told the name of its record again");
    rig.end(&three, &a, gen);
}

//! A sign that comes while no build of the host looks (M36-P08): the later build looks from the place where the one before it stopped. A test of its own program, because the gate of the pipes is the process's and
//! is shut once.

use lico_agy::{Agy, Applied, Begin, Effect, Surface, Wire};
use serde_json::{json, Value};
use std::os::fd::BorrowedFd;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Seen {
    begin: Mutex<Option<Begin>>,
    effects: Mutex<Vec<Effect>>,
    pid: Mutex<u32>,
}

impl Surface for Seen {
    fn begin(&self) -> Result<Begin, &'static str> {
        self.begin.lock().unwrap().take().ok_or("busy")
    }

    fn attach(&self, pid: u32) -> bool {
        *self.pid.lock().unwrap() = pid;
        true
    }

    fn note(&self) -> Option<String> {
        None
    }

    fn apply(&self, wire: &Wire, _pid: u32, _heard: bool, effects: Vec<Effect>) -> Applied {
        for effect in &effects {
            if let Effect::Send(message) = effect {
                wire.send(message);
            }
        }
        self.effects.lock().unwrap().extend(effects);
        Applied::default()
    }

    fn ended(&self, _pid: u32) {}
}

impl Seen {
    #[track_caller]
    fn waits_for(&self, what: &str, is: impl Fn(&Effect) -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !self.effects.lock().unwrap().iter().any(&is) {
            assert!(Instant::now() < end, "{what}: {:?}", self.effects.lock().unwrap());
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[test]
fn a_sign_that_is_written_between_two_builds_of_the_host_is_seen_by_the_later_one() {
    lico_procs::init_spawner();
    let dir = std::env::temp_dir().join(format!("lico_agy_between_{}", lico_util::random::random_hex(6)));
    let logs = dir.join(".gemini/antigravity-cli/brain/sess-1/.system_generated/logs");
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::write(logs.join("transcript.jsonl"), "").unwrap();
    let say = |id: u64, result: Value| format!("read -r line; printf '%s\\n' '{}'", json!({"jsonrpc": "2.0", "id": id, "result": result}));
    let init = say(1, json!({"protocolVersion": 1, "agentCapabilities": {}, "agentInfo": {"name": "x", "version": "1"}}));
    let opened = say(2, json!({"sessionId": "sess-1", "models": {"currentModelId": "gemini-4-neon-high", "availableModels": []}, "modes": {}}));
    let program = dir.join("fake_agy.sh");
    lico_testkit::stand_in(&program, &format!("#!/bin/sh\n{init}\n{opened}\nwhile read -r line; do :; done\n"));
    let begin = Begin { workspace: dir.clone(), stored: None, home: Some(dir.clone()), bus: None, gh_config: None, tmp_dir: None, servers: Vec::new(), session: "s-between".into(), client_version: "9.9.9" };
    let (agy, first) = (Agy::new(program, Vec::new()), Arc::new(Seen { begin: Mutex::new(Some(begin)), ..Seen::default() }));
    let mut link = agy.start(first.clone()).unwrap();
    first.waits_for("the conversation is open", |effect| matches!(effect, Effect::Session(_)));
    link.send_input("r1", "/compact").unwrap();
    first.waits_for("the /compact is out", |effect| matches!(effect, Effect::Send(message) if message["method"] == "session/prompt"));
    assert!(lico_procs::PIPES.shut());
    let mut given = link.hand_over().unwrap()(Instant::now() + Duration::from_secs(10)).unwrap();
    std::fs::write(logs.join("transcript.jsonl"), format!("{}\n", json!({"step_index": 3, "source": "SYSTEM", "type": "CHECKPOINT"}))).unwrap();
    assert_eq!(given.said["home"].take(), json!(dir), "a build before M36-P08 did not say where the program is: then the host does");
    let later = Arc::new(Seen::default());
    let own = |fd: i32| std::fs::File::from(unsafe { BorrowedFd::borrow_raw(fd) }.try_clone_to_owned().unwrap()); // (the build before keeps its own open here)
    let _link = agy.take_over(later.clone(), *first.pid.lock().unwrap(), &given.said, Some(dir.clone()), own(given.input), own(given.output)).unwrap();
    later.waits_for("the sign", |effect| matches!(effect, Effect::Compacted));
    std::fs::remove_dir_all(&dir).unwrap();
}

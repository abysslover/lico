//! The tests of `helpers.rs` (`M31-P07z`): the files of a conversation are made here, in a private folder, in the shape that agy 1.6.4 was seen to write; the stores are the ones that
//! `lico-agy-store` makes with the real SQLite library.

use std::fs;
use lico_os::unix::fs::PermissionsExt;
use std::time::{Duration, UNIX_EPOCH};

use lico_agy_store::testing::{PAGED, RUNNING};

use super::*;

const ME: &str = "aaaaaaaa-0000-4000-8000-000000000000";

struct Home(PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Home {
    fn new(tag: &str) -> Home {
        let home = Home(std::env::temp_dir().join(format!("lico_helpers_{tag}_{}", lico_util::random::random_hex(6))));
        fs::create_dir_all(home.dir().join("swarm")).unwrap();
        fs::create_dir_all(home.dir().join("subagents")).unwrap();
        fs::create_dir_all(home.0.join(".gemini/antigravity-cli/conversations")).unwrap();
        home
    }

    fn dir(&self) -> PathBuf {
        self.0.join(".gemini/antigravity-cli/brain").join(ME).join(".system_generated")
    }

    /// A store last written at `at` (unix seconds).
    fn store(&self, id: &str, bytes: &[u8], at: u64) {
        let path = store_path(&self.0, id).unwrap();
        fs::write(&path, bytes).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        fs::File::options().write(true).open(&path).unwrap().set_modified(UNIX_EPOCH + Duration::from_secs(at)).unwrap();
    }

    fn sub(&self, id: &str, role: &str, state: &str) {
        fs::write(self.dir().join(format!("subagents/{id}.json")), json!({"conversationId": id, "subagentDescriptor": {"typeName": "self", "role": role}, "state": state}).to_string()).unwrap();
    }

    fn swarm(&self, list: &[(&str, &str, &str, bool)]) {
        let mut members = serde_json::Map::new();
        members.insert("coordinator".into(), json!({"conversation_id": ME, "role": "coordinator", "phase": "RUNNING", "wake_mode": "working", "killed": false}));
        for (name, id, wake, killed) in list {
            members.insert(name.to_string(), json!({"conversation_id": id, "role": "worker", "phase": if *killed { "KILLED" } else { "RUNNING" }, "wake_mode": wake, "killed": killed}));
            self.sub(id, "Swarm Worker", "SUBAGENT_STATE_ALIVE");
        }
        fs::write(self.dir().join("swarm/members.json"), json!({"members": members}).to_string()).unwrap();
    }

    fn look(&self, since: u64) -> Vec<Helper> {
        Looker::new(&self.0, ME).unwrap().look(since)
    }
}

fn names(found: &[Helper]) -> Vec<(&str, Doing)> {
    found.iter().map(|h| (h.name.as_str(), h.doing)).collect()
}

#[test]
fn a_member_of_the_swarm_works_or_waits_as_the_program_says_and_says_its_own_last_words_or_the_work_it_was_given() {
    let home = Home::new("swarm");
    home.swarm(&[("busy", "b-1", "working", false), ("waiter", "w-1", "mentions", false), ("idle", "i-1", "anything", false), ("gone", "g-1", "working", true)]);
    for (id, at) in [("b-1", 200), ("w-1", 300), ("i-1", 250), ("g-1", 400)] {
        home.store(id, PAGED, at);
    }
    let lines = [
        json!({"seq": 1, "agent": "coordinator", "kind": "brief", "text": "@busy paint the\nroof"}),
        json!({"seq": 2, "agent": "coordinator", "kind": "brief", "text": "@waiter look at it"}),
        json!({"seq": 3, "agent": "waiter", "text": "@coordinator the roof \u{1b}[31mis red"}),
    ];
    fs::write(home.dir().join("swarm/board.jsonl"), lines.map(|l| l.to_string()).join("\n") + "\n{\"seq\": 4, \"agent\": \"bu").unwrap();
    let found = home.look(100);
    assert_eq!(names(&found), [("busy", Doing::Works), ("waiter", Doing::Waits), ("idle", Doing::Waits)], "the one that works first, then the newest; the ended one and the conversation itself are not helpers");
    assert_eq!(found.iter().map(|h| h.words.as_str()).collect::<Vec<_>>(), ["paint the roof", "@coordinator the roof [31mis red", ""]);
    assert_eq!((found[1].at, found[1].what.as_str()), (300, "swarm"), "a member is told once, not again as a sub-agent");
}

#[test]
fn a_sub_agent_works_until_its_newest_step_is_a_finished_saying() {
    let home = Home::new("sub");
    home.sub("s-1", "Code Reader", "SUBAGENT_STATE_ALIVE");
    home.sub("s-2", "", "SUBAGENT_STATE_ALIVE");
    home.sub("s-3", "Stopped One", "SUBAGENT_STATE_KILLED");
    home.store("s-1", RUNNING, 200);
    home.store("s-2", PAGED, 300);
    home.store("s-3", RUNNING, 250);
    let mut looker = Looker::new(&home.0, ME).unwrap();
    let found = looker.look(100);
    assert_eq!(names(&found), [("Code Reader", Doing::Works), ("self", Doing::Done), ("Stopped One", Doing::Done)]);
    assert!(!found[1].words.is_empty(), "the last thing it said");
    home.store("s-1", PAGED, 260);
    assert_eq!(names(&looker.look(100)), [("self", Doing::Done), ("Code Reader", Doing::Done), ("Stopped One", Doing::Done)], "its store changed: it is read again");
}

#[test]
fn what_an_earlier_start_of_the_program_left_is_not_told() {
    let home = Home::new("old");
    home.swarm(&[("busy", "b-1", "working", false)]);
    home.sub("s-1", "Code Reader", "SUBAGENT_STATE_ALIVE");
    home.sub("s-2", "No Store", "SUBAGENT_STATE_ALIVE");
    home.store("b-1", PAGED, 200);
    home.store("s-1", RUNNING, 200);
    assert_eq!(home.look(200).len(), 2, "written in the second of the start");
    assert_eq!(home.look(201), []);
    fs::write(format!("{}-wal", store_path(&home.0, "s-1").unwrap().display()), b"").unwrap();
    assert_eq!(home.look(201), [], "an empty log is made by whoever only opens the store");
    assert!(Looker::new(&home.0, "../x").is_none(), "an id that is a path has no folder");
}

#[test]
fn a_file_that_is_being_written_leaves_what_it_said_before_and_one_that_is_gone_says_nothing() {
    let home = Home::new("half");
    home.swarm(&[("busy", "b-1", "working", false)]);
    home.store("b-1", PAGED, 200);
    let mut looker = Looker::new(&home.0, ME).unwrap();
    assert_eq!(looker.look(0).len(), 1);
    let list = home.dir().join("swarm/members.json");
    fs::write(&list, "{\"members\": {\"busy\"").unwrap();
    fs::remove_file(home.dir().join("subagents/b-1.json")).unwrap();
    assert_eq!(names(&looker.look(0)), [("busy", Doing::Works)]);
    fs::remove_file(&list).unwrap();
    assert_eq!(looker.look(0), []);
}

#[test]
fn a_helper_is_told_on_one_short_line() {
    let long = short(&"word ".repeat(100), 20);
    assert_eq!((long.chars().count(), long.ends_with("...")), (20, true), "{long}");
    assert_eq!(short("  a\n\tb\u{7} c ", 20), "a b c");
    let helper = Helper { name: "n".into(), what: "swarm".into(), model: String::new(), doing: Doing::Waits, at: 7, words: "w".into() };
    assert_eq!(helper.told(), json!({"name": "n", "what": "swarm", "state": "waits", "at": 7, "text": "w"}));
    let with_model = Helper { model: "claude-opus-5-5-high".into(), ..helper };
    assert_eq!(with_model.told(), json!({"name": "n", "what": "swarm", "model": "claude-opus-5-5-high", "state": "waits", "at": 7, "text": "w"}));
}

#[test]
fn model_is_read_with_fallback_for_swarm_and_subagents_and_omitted_when_empty() {
    let home = Home::new("models");
    let mut members = serde_json::Map::new();
    members.insert("coordinator".into(), json!({"conversation_id": ME, "role": "coordinator", "phase": "RUNNING", "wake_mode": "working", "killed": false}));
    members.insert("opus".into(), json!({"conversation_id": "m-1", "role": "worker", "phase": "RUNNING", "wake_mode": "working", "killed": false, "applied_model": "claude-opus-5-5-high", "model": "gemini-helium-high", "desired_model": "gemini-4-neon-high"}));
    members.insert("sonnet".into(), json!({"conversation_id": "m-2", "role": "worker", "phase": "RUNNING", "wake_mode": "mentions", "killed": false, "applied_model": "", "model": "claude-sonnet-5-5-medium", "desired_model": "gemini-helium-high"}));
    members.insert("gemini".into(), json!({"conversation_id": "m-3", "role": "worker", "phase": "RUNNING", "wake_mode": "mentions", "killed": false, "desired_model": "gemini-helium-high"}));
    members.insert("plain".into(), json!({"conversation_id": "m-4", "role": "worker", "phase": "RUNNING", "wake_mode": "mentions", "killed": false}));
    fs::write(home.dir().join("swarm/members.json"), json!({"members": members}).to_string()).unwrap();
    fs::write(home.dir().join("subagents/s-top.json"), json!({"conversationId": "s-top", "model": "claude-haiku-4-5-low", "subagentDescriptor": {"typeName": "self", "role": "Top"}, "state": "SUBAGENT_STATE_ALIVE"}).to_string()).unwrap();
    fs::write(home.dir().join("subagents/s-desc.json"), json!({"conversationId": "s-desc", "subagentDescriptor": {"typeName": "self", "role": "Desc", "model": "gemini-4-neon-xhigh"}, "state": "SUBAGENT_STATE_ALIVE"}).to_string()).unwrap();
    for (id, at) in [("m-1", 500), ("m-2", 490), ("m-3", 480), ("m-4", 470), ("s-top", 460), ("s-desc", 450)] {
        home.store(id, RUNNING, at);
    }
    let found = home.look(100);
    let model_of = |name: &str| found.iter().find(|h| h.name == name).unwrap();
    assert_eq!(model_of("opus").model, "claude-opus-5-5-high");
    assert_eq!(model_of("sonnet").model, "claude-sonnet-5-5-medium");
    assert_eq!(model_of("gemini").model, "gemini-helium-high");
    assert_eq!(model_of("plain").model, "");
    assert!(model_of("plain").told().get("model").is_none());
    assert_eq!(model_of("opus").told()["model"], "claude-opus-5-5-high");
    assert_eq!(model_of("Top").model, "claude-haiku-4-5-low");
    assert_eq!(model_of("Desc").model, "gemini-4-neon-xhigh");
}

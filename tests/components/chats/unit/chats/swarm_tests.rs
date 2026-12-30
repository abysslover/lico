//! The files are of the shape that agy 1.6.4 wrote on 2026-12-28.

use std::fs;

use serde_json::json;

use super::*;

const ID: &str = "edf14d10-0000-4000-8000-000000000001";

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Home {
        let home = Home(std::env::temp_dir().join(format!("lico-swarm-{name}-{}", std::process::id())));
        let _ = fs::remove_dir_all(&home.0);
        ["swarm", "logs"].iter().for_each(|d| fs::create_dir_all(home.dir().join(d)).unwrap());
        home
    }

    fn dir(&self) -> PathBuf {
        self.0.join(".gemini/antigravity-cli/brain").join(ID).join(".system_generated")
    }

    fn put(&self, name: &str, text: String) {
        fs::write(self.dir().join(name), text).unwrap();
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn member(role: &str, conversation: &str, model: &str, wake: &str, killed: bool) -> Value {
    json!({"role": role, "conversation_id": conversation, "model": model, "wake_mode": wake, "killed": killed})
}

#[test]
fn a_swarm_is_told_with_what_it_was_for_and_the_workers_that_were_not_ended() {
    let home = Home::new("whole");
    home.put("swarm/members.json", json!({"title": "Windows", "members": {
        "coordinator": member("coordinator", ID, "neon", "working", false), "gone": member("worker", "c-1", "neon", "working", true),
        "checker": member("worker", "c-2", "helium", "mentions", false), "porter": member("worker", "c-3", "neon", "working", false)}}).to_string());
    home.put("swarm/plan.json", json!({"goal": {"title": "Port it", "line": "to Windows 11"}, "tasks": {"checker": "checks the port", "porter": "the plan's words"}}).to_string());
    let lines = [json!({"agent": "coordinator", "kind": "brief", "text": "@porter You own the build.\nNothing else."}), json!({"agent": "porter", "text": "half of it is built"})];
    home.put("swarm/board.jsonl", lines.map(|l| l.to_string()).join("\n") + "\n{\"agent\": \"por");
    let found = of_home(&home.0, ID).unwrap();
    assert_eq!((found.title.as_str(), found.goal.as_str()), ("Windows", "Port it: to Windows 11"));
    let worker = |name: &str, model: &str, works, work: &str, said: &str| Worker { name: name.into(), model: model.into(), works, work: work.into(), said: said.into() };
    assert_eq!(found.workers, [worker("porter", "neon", true, "You own the build. Nothing else.", "half of it is built"), worker("checker", "helium", false, "checks the port", "")]);
    assert_eq!(found.board, Some(home.dir().join("swarm/board.jsonl")));
}

#[test]
fn only_the_conversation_that_coordinates_or_was_given_the_command_is_a_swarm() {
    let home = Home::new("which");
    assert_eq!(of_home(&home.0, ID), None, "a conversation like any other");
    assert_eq!(of_home(&home.0, "../x"), None);
    let said = |kind: &str, words: &str| json!({"type": kind, "content": words}).to_string() + "\n";
    home.put("logs/transcript.jsonl", said("USER_INPUT", "do it with /swarm") + &said("GENERIC", COMMAND));
    assert_eq!(of_home(&home.0, ID), None, "words about the command are not the command");
    home.put("logs/transcript.jsonl", said("USER_INPUT", "hello") + &said("USER_INPUT", &format!("/swarm do it\n{COMMAND}:")));
    assert_eq!(of_home(&home.0, ID), Some(Swarm::default()), "the command was given, and nobody was added yet");
    home.put("logs/transcript.jsonl", String::new());
    home.put("swarm/members.json", json!({"members": {"coordinator": member("coordinator", "another", "m", "working", false), "w": member("worker", ID, "m", "working", false)}}).to_string());
    assert_eq!(of_home(&home.0, ID), None, "a worker is not the coordinator");
}

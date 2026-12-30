//! The swarm of an agy conversation, for a hand-over (M33-P40, the owner's words of 2026-12-28: what was on goes on without the person). agy 1.6.4 makes a conversation the coordinator of a swarm when a message of
//! the person begins with `/swarm`, and keeps it one from then on; a new conversation is none until it is told the same. What the swarm was for and who worked in it is read from the files that
//! `helpers` reads too, once, when the conversation is handed over. Read-only and bounded.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use lico_core::core::Shared;
use lico_util::shape::valid_provider_session;
use serde_json::Value;

use super::open_regular_nofollow;
use crate::port::AccountsPort;

const MAX_LIST: u64 = 1024 * 1024;
const MAX_BOARD: u64 = 8 * 1024 * 1024;
/// The most of a conversation's transcript that is looked through for the command.
const MAX_TRANSCRIPT: u64 = 64 * 1024 * 1024;
/// How many workers are told, and how much of the work and of the last words of each, in characters.
const MOST: usize = 12;
const WORK: usize = 600;
const SAID: usize = 300;
const NAME: usize = 80;
/// What agy writes beside a message that it took for the command.
const COMMAND: &str = "/swarm is a [Slash Command]";

/// A worker that was not ended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Worker {
    pub name: String,
    pub model: String,
    pub works: bool,
    /// The work it was given, and the last it wrote on the board.
    pub work: String,
    pub said: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Swarm {
    pub title: String,
    pub goal: String,
    pub workers: Vec<Worker>,
    /// The file of what the members wrote to each other.
    pub board: Option<PathBuf>,
}

fn json_of(path: &Path) -> Option<Value> {
    let (file, ..) = open_regular_nofollow(path)?;
    let mut text = String::new();
    file.take(MAX_LIST).read_to_string(&mut text).ok()?;
    serde_json::from_str(&text).ok()
}

fn lines_of(path: &Path, most: u64) -> impl Iterator<Item = String> {
    open_regular_nofollow(path).into_iter().flat_map(move |(file, ..)| BufReader::new(file.take(most)).split(b'\n').map_while(Result::ok)).map(|l| String::from_utf8_lossy(&l).into_owned())
}

/// The work each member was given last, and the last each wrote.
fn board(path: &Path) -> (HashMap<String, String>, HashMap<String, String>) {
    let (mut given, mut said) = (HashMap::new(), HashMap::new());
    for line in lines_of(path, MAX_BOARD).filter_map(|l| serde_json::from_str::<Value>(&l).ok()) {
        let (Some(who), Some(words)) = (line["agent"].as_str(), line["text"].as_str()) else { continue };
        if line["kind"] != "brief" {
            said.insert(who.to_string(), super::helpers::short(words, SAID));
        } else if let Some((to, work)) = words.strip_prefix('@').and_then(|w| w.split_once(char::is_whitespace)) {
            given.insert(to.to_string(), super::helpers::short(work, WORK));
        }
    }
    (given, said)
}

/// The swarm that the conversation of this home coordinates; none when it is not one.
fn of_home(home: &Path, conversation: &str) -> Option<Swarm> {
    if !valid_provider_session(conversation) {
        return None;
    }
    let dir = home.join(".gemini").join("antigravity-cli").join("brain").join(conversation).join(".system_generated");
    let of = |v: &Value, most: usize| super::helpers::short(v.as_str().unwrap_or(""), most);
    let list = json_of(&dir.join("swarm/members.json")).unwrap_or_default();
    let none = serde_json::Map::new();
    let members = list["members"].as_object().unwrap_or(&none);
    let ended = |m: &Value| m["killed"] == true || m["phase"] == "KILLED";
    let coordinates = members.values().any(|m| m["role"] == "coordinator" && m["conversation_id"] == conversation && !ended(m));
    // the command was given and nobody was added yet: only the transcript knows of it
    if !coordinates && !lines_of(&dir.join("logs/transcript.jsonl"), MAX_TRANSCRIPT).any(|l| l.contains("\"USER_INPUT\"") && l.contains(COMMAND)) {
        return None;
    }
    let plan = json_of(&dir.join("swarm/plan.json")).unwrap_or_default();
    let place = dir.join("swarm/board.jsonl");
    let (given, said) = board(&place);
    let mut workers: Vec<Worker> = members.iter().filter(|(_, m)| m["role"] != "coordinator" && !ended(m)).map(|(name, m)| Worker {
        name: super::helpers::short(name, NAME),
        model: of(&m["model"], NAME),
        works: m["wake_mode"] == "working",
        work: given.get(name).cloned().unwrap_or_else(|| of(&plan["tasks"][name], WORK)),
        said: said.get(name).cloned().unwrap_or_default(),
    }).collect();
    workers.sort_by_key(|w| !w.works); // (the ones at work first; the names stay in their order)
    workers.truncate(MOST);
    let goal = [of(&plan["goal"]["title"], WORK), of(&plan["goal"]["line"], WORK)].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(": ");
    Some(Swarm { title: of(&list["title"], NAME), goal, workers, board: place.is_file().then_some(place) })
}

/// The swarm of an agy conversation of this machine; `account`: the one it is held with, none for the program's own home.
pub fn swarm_of(shared: &Shared, port: &dyn AccountsPort, account: Option<&str>, conversation: &str) -> Option<Swarm> {
    let home = match account {
        Some(a) if port.ssh_host(shared, a).is_some() => return None, // files on another machine are not read from here
        Some(a) => port.provider_home(shared, a),
        None => super::agy::home(),
    };
    of_home(&home?, conversation)
}

#[cfg(test)]
#[path = "../../../../tests/components/chats/unit/chats/swarm_tests.rs"]
mod tests;

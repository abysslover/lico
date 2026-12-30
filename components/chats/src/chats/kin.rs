//! The sub-agents around a conversation (`M25-P27`). A program that works with helpers writes them as records of their own (Codex: a thread whose first line says `source.subagent` and
//! names the thread that started it) or as files beside the conversation (Claude: `<id>/subagents/*.jsonl`). The person does not pick a sub-agent (the program itself refuses to resume
//! one), so such a record is not a card of Chats; its conversation says how many it had, as a number, the same field on every item of every provider.
//!
//! What is counted: every descendant of the conversation (a helper of a helper counts for the conversation it came from). What is not told is not guessed: `agy` keeps nothing of the kind
//! in the record this list is made from (its stores were counted on this machine: no step with a sub-trajectory, no parent reference), so its items say 0; and a record that says it is a
//! sub-agent but does not say whose, is left out of the list and counted nowhere.
//!
//! When the record of the starting conversation is gone, its sub-agents are one card marked Deleted (nothing to open): dated by the newest of them, in the folder of the newest, counting
//! those that remain. That is said only of a home read whole: when older records were left out of the index (`truncated`), a parent that is not there may be one of those, and no card is made.

use std::collections::HashMap;
use std::path::Path;

use serde_json::Value;

use super::Scanned;
use lico_util::shape::valid_provider_session;

/// How far up a chain of sub-agents is followed: a record that names itself, or a ring of them, ends here and is counted nowhere.
const MAX_DEPTH: usize = 32;
/// How many files of one `subagents` folder are counted at the most.
const MAX_FILES: usize = 9_999;

/// What one record says of the sub-agents around it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Kin {
    /// The record is a sub-agent's (`source.subagent`): it is no card.
    pub(super) sub: bool,
    /// The thread that started it, when the record says so.
    pub(super) parent: Option<String>,
    /// The sub-agents this conversation keeps in files of their own (Claude).
    pub(super) own: u32,
}

/// What the first line of a Codex record (`session_meta`, its `payload`) says of the thread: a sub-agent of another one or not.
pub(super) fn of_codex_meta(payload: &Value) -> Kin {
    let Some(sub) = payload.pointer("/source/subagent") else { return Kin::default() };
    let parent = sub.pointer("/thread_spawn/parent_thread_id").and_then(Value::as_str).filter(|id| valid_provider_session(id)).map(str::to_string);
    Kin { sub: true, parent, own: 0 }
}

/// The sub-agents a Claude conversation keeps beside its record, `<project>/<id>/subagents/*.jsonl`: regular files only, a link or a folder is not one.
pub(super) fn claude_files(record: &Path, id: &str) -> u32 {
    let Some(dir) = record.parent().map(|p| p.join(id).join("subagents")) else { return 0 };
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    let named = |n: &std::ffi::OsStr| n.to_str().is_some_and(|n| n.ends_with(".jsonl"));
    entries.flatten().take(MAX_FILES).filter(|e| e.file_type().is_ok_and(|t| t.is_file()) && named(&e.file_name())).count() as u32
}

/// The sub-agents of the conversations whose record is gone: one per missing parent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Orphans {
    pub(super) id: String,
    pub(super) cwd: String,
    pub(super) updated: u64,
    pub(super) count: u32,
}

/// The card of the sub-agents whose conversation's record is gone: marked Deleted, nothing to open and nothing recorded (it is never the chat to resume), with the title every card of a
/// conversation without words has, the date of its newest sub-agent and the number that remain. `account` is its id and label.
pub(super) fn deleted_card(provider: &str, account: (&str, &str), o: Orphans, cwd: Option<String>, global: bool) -> super::ChatItem {
    super::ChatItem {
        provider: provider.to_string(),
        title: super::clean_title("", provider, &o.id),
        provider_session: o.id,
        account: Some(account.0.to_string()),
        account_label: Some(account.1.to_string()),
        ssh_host: None,
        cwd,
        global,
        updated_at: o.updated,
        open_session: None,
        open_state: None,
        file: None,
        turns: None,
        recorded: false,
        live: None,
        subagents: o.count,
        deleted: true,
    }
}

/// What a home says of its sub-agents: how many each conversation had, and the cards of the Deleted ones.
#[derive(Debug, Default)]
pub(super) struct Tally {
    pub(super) counts: HashMap<String, u32>,
    pub(super) orphans: Vec<Orphans>,
}

/// The conversation a sub-agent came from: up the chain of parents while they are sub-agents themselves. `None` for a chain that does not end (a ring, too long) or that ends at a
/// sub-agent that does not say whose it is.
fn root_of<'a>(first: &'a str, kin: &HashMap<&str, &'a Kin>) -> Option<&'a str> {
    let mut at = first;
    for _ in 0..MAX_DEPTH {
        match kin.get(at) {
            Some(k) if k.sub => at = k.parent.as_deref()?,
            _ => return Some(at),
        }
    }
    None
}

/// The tally of every record of a home. `whole` is false when older records were left out of the index: then no card of Deleted ones is made.
pub(super) fn tally(found: &[Scanned], whole: bool) -> Tally {
    let kin: HashMap<&str, &Kin> = found.iter().map(|r| (r.0.as_str(), &r.5)).collect();
    let mut counts: HashMap<String, u32> = HashMap::new();
    let mut lost: HashMap<&str, Orphans> = HashMap::new();
    for rec in found {
        if rec.5.own > 0 {
            *counts.entry(rec.0.clone()).or_default() += rec.5.own;
        }
        let Some(first) = rec.5.parent.as_deref().filter(|_| rec.5.sub) else { continue };
        let Some(root) = root_of(first, &kin) else { continue };
        if kin.contains_key(root) {
            *counts.entry(root.to_string()).or_default() += 1;
        } else if whole {
            let o = lost.entry(root).or_insert_with(|| Orphans { id: root.to_string(), cwd: rec.1.clone(), updated: rec.3, count: 0 });
            o.count += 1;
            if rec.3 > o.updated {
                (o.updated, o.cwd) = (rec.3, rec.1.clone());
            }
        }
    }
    let mut orphans: Vec<Orphans> = lost.into_values().collect();
    orphans.sort_by(|a, b| b.updated.cmp(&a.updated).then_with(|| a.id.cmp(&b.id)));
    Tally { counts, orphans }
}

#[cfg(test)]
#[path = "../../../../tests/components/chats/unit/chats/kin_tests.rs"]
mod tests;

//! SSH chat scanning and `.jsonl` transcript seeding for resumed `claude` and `codex`
//! sessions (`M07-P03`), and the tail of a conversation of `agy` from the program's own store (`M25-P26`).

use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::port::AccountsPort;
use lico_sayings::Turn;
use lico_text::{clip, sanitize};
use lico_core::core::Shared;
use lico_core::wire::derive_auto_title;
use lico_util::shape::valid_path_shape;
use lico_util::shape::valid_provider_session;
use lico_core::session::Session;
use lico_ssh::ssh::valid_ssh_host;
use lico_ssh::ssh_remote::{map_remote_err_pub, REMOTE_OP_TIMEOUT_SECS};

use super::{
    clean_title, norm_path, open_regular_nofollow, real_dir, ChatItem,
    MAX_LINES_PER_TURN, MAX_SCAN_FILES, MAX_SEED_BYTES, MAX_SEED_TURNS,
};

/// The most steps of a store that are looked at for the tail (most of them are tools, which say nothing here).
const AGY_SEED_ROWS: usize = 20_000;

pub(super) fn scan_ssh_chats(
    shared: &Shared,
    host: &str,
    raw_cwd: Option<&str>,
    remote_accounts: &[(String, String, String)],
) -> Result<(Option<String>, Vec<ChatItem>), &'static str> {
    if !valid_ssh_host(host) {
        return Err("bad_request");
    }
    if let Some(c) = raw_cwd {
        if !valid_path_shape(c) {
            return Err("bad_request");
        }
        if c != "~" && !c.starts_with("~/") && !lico_os::rooted(c) {
            return Err("folder_not_absolute");
        }
    }
    // the label of an account stays here: that computer needs its name and its program only, and they go on standard input, not on a command line others can read
    let asked: Vec<[&str; 2]> = remote_accounts.iter().map(|(id, prov, _)| [id.as_str(), prov.as_str()]).collect();
    let (ok, stdout) = lico_ssh::far::ask(shared, host, &["chats", raw_cwd.unwrap_or("")], Some(json!(asked).to_string().into_bytes()), 512 * 1024, REMOTE_OP_TIMEOUT_SECS)?;
    if !ok {
        return Err("ssh_unreachable");
    }
    for line in stdout.lines() {
        let trimmed = line.trim_end_matches('\r');
        if let Some(code) = trimmed.strip_prefix("LICO_ERR=") {
            return Err(map_remote_err_pub(code, "folder_unreadable"));
        }
        if let Some(raw_json) = trimmed.strip_prefix("LICO_JSON=") {
            let parsed: Value = serde_json::from_str(raw_json).map_err(|_| "folder_unreadable")?;
            let canon = parsed["cwd"]
                .as_str()
                .filter(|s| lico_os::rooted(s) && valid_path_shape(s))
                .map(|s| norm_path(s).to_string());
            let is_glob = raw_cwd.is_none();
            let mut out = Vec::new();
            for entry in parsed["items"].as_array().into_iter().flatten() {
                let Some(prov) = entry["p"].as_str().filter(|p| matches!(*p, "claude" | "codex")) else { continue };
                let Some(sid) = entry["s"].as_str().filter(|s| valid_provider_session(s)) else { continue };
                let aid = entry["a"].as_str().map(str::to_string);
                let lbl = remote_accounts.iter().find(|(id, p, _)| Some(id) == aid.as_ref() && p == prov).map(|(_, _, label)| label.clone());
                let c = entry["c"].as_str().filter(|s| valid_path_shape(s)).map(|s| norm_path(s).to_string());
                let raw_t = entry["t"].as_str().unwrap_or("");
                let u = entry["u"].as_u64().unwrap_or(0);
                out.push(ChatItem {
                    provider: prov.to_string(),
                    provider_session: sid.to_string(),
                    account: aid,
                    account_label: lbl,
                    ssh_host: Some(host.to_string()),
                    cwd: if is_glob { None } else { canon.clone().or(c) },
                    global: is_glob,
                    title: clean_title(raw_t, prov, sid),
                    updated_at: u,
                    open_session: None,
                    open_state: None,
                    file: None,
                    turns: None,
                    recorded: true,
                    live: None,
                    subagents: 0,
                    deleted: false,
                });
            }
            return Ok((canon, out));
        }
    }
    Err("folder_unreadable")
}

pub(super) fn locate_codex_file(home: &Path, resume_id: &str) -> Option<PathBuf> {
    fn search(dir: &Path, depth: usize, left: &mut usize, rid: &str, fallback: &mut Option<PathBuf>) -> Option<PathBuf> {
        if depth > 5 || *left == 0 || !real_dir(dir) {
            return None;
        }
        let entries = std::fs::read_dir(dir).ok()?;
        for entry in entries.flatten() {
            if *left == 0 {
                return None;
            }
            let p = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&p) else { continue };
            if meta.file_type().is_dir() {
                if let Some(found) = search(&p, depth + 1, left, rid, fallback) {
                    return Some(found);
                }
            } else if meta.file_type().is_file() {
                *left -= 1;
                let Some(name) = p.file_name().and_then(|n| n.to_str()) else { continue };
                let Some(stem) = name.strip_suffix(".jsonl") else { continue };
                if stem == rid || stem.ends_with(&format!("-{rid}")) {
                    return Some(p);
                }
                if fallback.is_none() {
                    if let Some((file, _, _)) = open_regular_nofollow(&p) {
                        let mut first = String::new();
                        if BufReader::new(file.take(8192)).read_line(&mut first).is_ok() {
                            if let Ok(v) = serde_json::from_str::<Value>(&first) {
                                if v.pointer("/payload/id").and_then(Value::as_str) == Some(rid) {
                                    *fallback = Some(p);
                                }
                            }
                        }
                    }
                }
            }
        }
        None
    }
    let mut left = MAX_SCAN_FILES;
    let mut fallback = None;
    search(&home.join("sessions"), 0, &mut left, resume_id, &mut fallback).or(fallback)
}

/// The most a compressed record may hold, decoded, for the opening of a tab to read it (`M25-P34`): the stream cannot be entered at its end, so what is said last is found by decoding all of it,
/// and a bound keeps that to about two seconds (the whole check of this machine reads 34 GB decoded in 286 s, about 120 MB a second). A record that holds more opens without its past (as one that cannot be read does), and says what is said from there on.
const MAX_SEED_DECODED: u64 = 256 << 20;

/// What was said last in a Codex record that is compressed, read through the adapter of `records` (which decodes it as a stream in a bounded memory, and refuses by name a record of a version
/// that was not measured, one that does not decode and one over the bound): nothing when it is refused.
fn packed_turns(home: &Path, resume_id: &str, decoded_bound: u64) -> Vec<Turn> {
    lico_records::read_codex_bounded(home, resume_id, MAX_SEED_BYTES as usize, decoded_bound)
        .map(|found| found.said.into_iter().map(|s| (s.user, s.text, s.at)).collect())
        .unwrap_or_default()
}

/// The last `MAX_SEED_BYTES` of a record: what a resumed conversation opens with is the end of it (`M25-P31`; before, the front of a long record was read). The line the cut falls in is
/// not whole and is dropped by the reader, which skips what is not JSON.
fn tail_of<R: Read + Seek>(mut file: R) -> std::io::Take<R> {
    if let Ok(len) = file.seek(SeekFrom::End(0)) {
        let _ = file.seek(SeekFrom::Start(len.saturating_sub(MAX_SEED_BYTES)));
    }
    file.take(MAX_SEED_BYTES)
}

fn read_turns_from_jsonl(provider: &str, reader: impl Read) -> Vec<Turn> {
    lico_sayings::read_turns(provider, reader, true)
}

fn read_ssh_turns(shared: &Shared, host: &str, account_id: &str, provider: &str, resume_id: &str) -> Vec<Turn> {
    let Ok((true, stdout)) = lico_ssh::far::ask(shared, host, &["turns", account_id, provider, resume_id], None, MAX_SEED_BYTES as usize, REMOTE_OP_TIMEOUT_SECS) else {
        return Vec::new();
    };
    read_turns_from_jsonl(provider, stdout.as_bytes())
}

/// The tail of what was said in a conversation of `agy`, read from the program's own store (`M25-P26`) by the pages that hold it, and not by asking the program to bring the conversation
/// back: the program keeps all of it in memory when it resumes one. Also where the page above the tail starts (`None` when nothing is above). Nothing when the store cannot be read (no
/// file, another shape, a store that is changing under the read): the session then shows what it says from here on, as before. The last is the newest step of the store, where a follower goes on from.
fn read_agy_turns(shared: &Shared, account: Option<&str>, resume_id: &str, port: &dyn AccountsPort) -> (Vec<Turn>, Option<i64>, Option<i64>) {
    let home = match account {
        Some(acc) => port.provider_home(shared, acc),
        None => super::agy::home(),
    };
    let Some(path) = home.and_then(|h| lico_agy_store::store_path(&h, resume_id)) else { return (Vec::new(), None, None) };
    let limits = lico_agy_store::Limits { said: MAX_SEED_TURNS, bytes: MAX_SEED_BYTES as usize, rows: AGY_SEED_ROWS };
    match lico_agy_store::read_page(&path, None, limits) {
        Ok(page) => (page.said.into_iter().map(|s| (s.user, s.text, u64::try_from(s.at).ok().filter(|at| *at > 0))).collect(), page.next_before, page.top),
        Err(_) => (Vec::new(), None, None),
    }
}

/// The time of each saying, a saying that has none taking the time of the one before it (the first of them, of the next that has one): the times of a conversation only go forward, and a line is
/// never stamped with the moment of opening while its neighbours have the real time. All `None` when no saying has any (then the lines are stamped as they are written, as before).
fn filled(turns: &[Turn]) -> Vec<Option<u64>> {
    let mut last = turns.iter().find_map(|t| t.2);
    turns.iter().map(|t| { last = t.2.or(last); last }).collect()
}

/// The lines of the log for one thing said, as the session records them: a person's words marked `>> `, the program's as the agents' record keeps them; at most `MAX_LINES_PER_TURN` lines.
pub(crate) fn turn_lines(is_user: bool, text: &str) -> Vec<String> {
    lines_of(is_user, text, MAX_LINES_PER_TURN)
}

/// The same for a page of agy's store, where a saying has `lico_agy_store::LINES` numbers: a longer one says in its last line how much is not there.
pub(crate) fn page_lines(is_user: bool, text: &str) -> Vec<String> {
    lines_of(is_user, text, lico_agy_store::LINES)
}

fn lines_of(is_user: bool, text: &str, most: usize) -> Vec<String> {
    let total = text.lines().count();
    let shown = if total > most { most - 1 } else { total };
    let mut lines: Vec<String> = text
        .lines()
        .take(shown)
        .enumerate()
        .map(|(idx, raw_line)| {
            if is_user {
                let prefix = if idx == 0 { ">> " } else { ">>   " };
                clip(&sanitize(&format!("{prefix}{raw_line}")), lico_core::wire::MAX_INPUT_TEXT)
            } else {
                lico_text::leads::agent_record(raw_line, lico_core::wire::MAX_INPUT_TEXT)
            }
        })
        .collect();
    if shown < total {
        lines.push(format!("{}({} more lines of this are not shown here)", if is_user { ">>   " } else { "" }, total - shown));
    }
    lines
}

/// Writes the last sayings of the conversation `conversation`, which is brought back, into the log of `s` as the session would have recorded them (at most `MAX_SEED_TURNS`), and
/// titles the session by the first words the person said when it has no title. A saying is: the person said it, its text, and when (none: the time of a neighbour, or now).
pub fn show_turns(s: &mut Session, conversation: &str, turns: &[(bool, String, Option<u64>)]) {
    show(s, conversation, &turns[turns.len().saturating_sub(MAX_SEED_TURNS)..], MAX_LINES_PER_TURN);
}

/// The same with every saying and every line of it: a session whose lines are kept in no file of this computer shows its record again whole, since nothing else of
/// the conversation can be shown here (`M30-P02`).
pub fn show_whole(s: &mut Session, conversation: &str, turns: &[(bool, String, Option<u64>)]) {
    show(s, conversation, turns, usize::MAX);
}

fn show(s: &mut Session, conversation: &str, turns: &[(bool, String, Option<u64>)], most_lines: usize) {
    if s.auto_title.is_none() {
        s.auto_title = turns.iter().filter(|(u, _, _)| *u).find_map(|(_, first_user, _)| derive_auto_title(first_user));
    }
    let times = filled(turns);
    s.append_at(format!("[provider reconnected] resumed {conversation}").into_bytes(), times.first().copied().flatten()); // before the first saying, so the times go forward
    for ((is_user, text, _), at) in turns.iter().zip(times) {
        for line in lines_of(*is_user, text, most_lines) {
            s.append_at(line.into_bytes(), at); // the time it was said, not the time of opening (`M25-P31`)
        }
    }
}

/// Pre-seeds recent sanitized user and assistant lines from `resume_id`'s `.jsonl` transcript into `s`
/// so a session resumed from `[ Chats ]` immediately displays its prior conversation context and title.
pub fn seed_resumed_transcript(shared: &Shared, s: &mut Session, resume_id: &str, port: &dyn AccountsPort) {
    if !valid_provider_session(resume_id) {
        return;
    }
    let remote = s
        .account
        .as_deref()
        .and_then(|acc| port.ssh_host(shared, acc).map(|h| (acc.to_string(), h)));
    let (mut above, mut followed_to) = (None, None);
    let turns = if s.provider == "agy" {
        let (turns, next, top) = read_agy_turns(shared, s.account.as_deref(), resume_id, port);
        (above, followed_to) = (next, top);
        turns
    } else if let Some((acc_id, host)) = remote {
        read_ssh_turns(shared, &host, &acc_id, s.provider, resume_id)
    } else if s.provider == "claude" {
        crate::claude_home::home_of(shared, s.account.as_deref(), port)
            .and_then(|h| lico_claude_record::locate(&h, resume_id).ok())
            .map(|f| {
                followed_to = f.metadata().ok().and_then(|m| i64::try_from(m.len()).ok()); // what is said after what was read is followed from here
                read_turns_from_jsonl("claude", tail_of(f))
            })
            .unwrap_or_default()
    } else {
        let home = match s.account.as_deref() {
            Some(acc) => port.provider_home(shared, acc),
            None => crate::native::unbound_codex_home(),
        };
        match home {
            None => Vec::new(),
            Some(h) => match locate_codex_file(&h, resume_id).and_then(|p| open_regular_nofollow(&p)) {
                Some((f, len, _)) => {
                    followed_to = i64::try_from(len).ok();
                    read_turns_from_jsonl("codex", tail_of(f))
                }
                None => packed_turns(&h, resume_id, MAX_SEED_DECODED), // no plain record: the conversation may be one that Codex compressed (nothing of it is followed: it is not written to)
            },
        }
    };

    show_turns(s, resume_id, &turns);
    if s.provider == "agy" {
        lico_agy_store::cursor::write(&s.log_view().dir, &s.id, above); // where the page above the tail starts, for the scroll up
    }
    if let Some(pos) = followed_to {
        lico_agy_store::cursor::write_pos(&s.log_view().dir, &s.id, pos); // where a follower of a conversation that another process holds goes on from (`M25-P32`)
    }
    s.last_active_at = turns.iter().rev().find_map(|t| t.2).unwrap_or(0);
}

#[cfg(test)]
#[path = "../../../../tests/components/chats/unit/chats/seed__tests.rs"]
mod tests;

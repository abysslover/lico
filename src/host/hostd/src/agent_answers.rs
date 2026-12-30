//! The answers of the agents of Codex on the disk (M36-P05), from the moment an agent ends until the main thread has its answer: the program keeps them in its memory alone, and the host may end too. One
//! file for each session, for the owner alone. The adapter decides what stands in it (`codex/threads.rs`); here only two words of an answer are read: `words`, the whole text for a conversation that never heard
//! of the agent, and `told`, the input that tells it.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use lico_os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use serde_json::Value;

use crate::core::Shared;

/// The largest file that is read back.
const MOST: u64 = 1 << 24;
/// What one message may hold of them (an input is at most `MAX_INPUT_TEXT`).
pub const TOLD: usize = 48 * 1024;

fn place(shared: &Shared, session: &str) -> Option<PathBuf> {
    let simple = !session.is_empty() && session.bytes().all(|b| b.is_ascii_alphanumeric());
    Some(shared.cfg.registry_dir.parent().filter(|_| simple)?.join("agent_answers").join(session))
}

fn write(path: &Path, answers: &[Value]) -> std::io::Result<()> {
    match std::fs::DirBuilder::new().mode(0o700).create(path.parent().ok_or(std::io::ErrorKind::NotFound)?) {
        Err(error) if error.kind() != std::io::ErrorKind::AlreadyExists => return Err(error),
        _ => {}
    }
    let next = path.with_extension("new");
    let _ = std::fs::remove_file(&next);
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&next)?.write_all(&serde_json::to_vec(answers)?)?;
    std::fs::rename(&next, path) // (not waited for until the disk has it: that would hold up the session, and a computer that stops takes the agents with it)
}

/// The answers that wait for the main thread of `session`, instead of what stood there.
pub fn keep(shared: &Shared, session: &str, answers: &[Value]) {
    if answers.is_empty() {
        return removed(shared, session);
    }
    let Some(path) = place(shared, session) else { return };
    if let Err(error) = write(&path, answers) {
        eprintln!("lico-host: the answers of agents were not kept session={session} cause={error}");
    }
}

pub fn kept(shared: &Shared, session: &str) -> Vec<Value> {
    let read = || {
        let mut text = Vec::new();
        std::fs::OpenOptions::new().read(true).custom_flags(lico_util::flags::O_NOFOLLOW).open(place(shared, session)?).ok()?.take(MOST).read_to_end(&mut text).ok()?;
        serde_json::from_slice(&text).ok()
    };
    read().unwrap_or_default()
}

/// The session was deleted, or no answer waits for it any more.
pub fn removed(shared: &Shared, session: &str) {
    if let Some(path) = place(shared, session) {
        let _ = std::fs::remove_file(path);
    }
}

/// The work of the session `from` goes on in `to`, with another program: it is told what the agents of `from` said last, in as many inputs as whole answers need. An answer whose words waited for `from` went
/// along with all that waited. One that `to` does not take stays with `from`, which is told it when the person writes to it again.
pub fn go_along(shared: &Shared, from: &str, to: &str) {
    let (Some(new), mut answers) = (crate::core::find(shared, to), kept(shared, from)) else { return };
    answers.retain(|answer| answer["words"].is_string() && answer["told"].as_str().is_none_or(|request| new.lock().unwrap().input_state(request).is_none()));
    let words = |answer: &Value| answer["words"].as_str().unwrap_or("").to_string();
    while let Some(first) = answers.first() {
        let (mut text, mut taken) = (words(first), 1);
        for more in answers[1..].iter().map(words) {
            if text.len() + more.len() >= TOLD {
                break;
            }
            text = format!("{text}\n{more}");
            taken += 1;
        }
        let text = format!("[from lico | {} | agents]\n{text}", crate::transfer_words::hhmm_now());
        let request = format!("n-{}", lico_util::random::random_hex(8));
        if let Err(code) = crate::input::send(shared, to, None, &request, &text, crate::session::Origin::Host, None) {
            eprintln!("lico-host: the answers of agents were not taken from={from} to={to} cause={code}");
            new.lock().unwrap().append(format!("[background] {} answer(s) of agents could not be told here: they are kept with the session before this one, which is told them when you write to it", answers.len()).into_bytes());
            break;
        }
        answers.drain(..taken);
    }
    keep(shared, from, &answers);
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/agent_answers_tests.rs"]
mod tests;

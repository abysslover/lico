//! The look back for the conversations a session went on from (M33-P34) before a session remembered them: until this version a session forgot the number of the conversation it left, and the
//! Chats list showed that one as a chat of its own. The look back is made once, in the background, and takes only what is written: the words Lico itself put at the beginning of the new conversation, which name
//! the record of the session (its folder or the head of the file names the session), and the lines of a session's own record that say which conversation was brought back into it. What neither says stays a
//! chat of its own. No record is changed, moved or deleted.

use std::io::{Read, Write};
use lico_os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::Arc;

use lico_util::shape::valid_provider_session;

use crate::core::Shared;
use crate::kept::Earlier;
use crate::session::State;
use crate::wire::valid_session_id;

/// Says that the look back was made.
const DONE: &str = "earlier_found";
/// How much of a file that is named is read for the line that names its session.
const HEAD: u64 = 4096;

/// What the words at the beginning of a conversation say of the session they were written for.
#[derive(Debug, PartialEq)]
enum Told {
    /// The conversation is of this session, which went on in it.
    Of(String),
    /// The session took the place of this one.
    After(String),
}

/// `words`: the first message of a conversation, or a line of a session's record and those after it with their `>> ` taken away.
fn told(words: &str) -> Option<Told> {
    let mut lines = words.lines();
    let head = lines.next()?;
    if !(head.starts_with("[from lico | ") && head.trim_end().ends_with("| new context]")) {
        return None;
    }
    let begins = lines.next()?;
    let path = words.lines().find_map(|l| l.strip_prefix("The whole record is in "))?;
    let path = Path::new(path.split_once(". Do not read it whole").map_or(path, |p| p.0));
    let session = named_in(path)?;
    if begins.starts_with("This session, \"") {
        Some(Told::Of(session))
    } else {
        begins.starts_with("The work of \"").then_some(Told::After(session))
    }
}

/// The session whose record the file is: a folder of the path is its number, or the head of the file says it.
fn named_in(path: &Path) -> Option<String> {
    if let Some(id) = path.components().filter_map(|c| c.as_os_str().to_str()).find(|c| valid_session_id(c)) {
        return Some(id.to_string());
    }
    let mut head = Vec::new();
    std::fs::OpenOptions::new().read(true).custom_flags(lico_util::flags::O_NOFOLLOW | lico_util::flags::O_NONBLOCK).open(path).ok()?.take(HEAD).read_to_end(&mut head).ok()?;
    let head = String::from_utf8_lossy(&head);
    let line = head.lines().take(4).find(|l| l.starts_with("session: "))?;
    let id = line.trim_end().strip_suffix(')')?.rsplit_once("(id ")?.1;
    valid_session_id(id).then(|| id.to_string())
}

/// What a session's own record says: the conversations that were brought back into it, and the sessions whose place it took.
fn of_record(shared: &Shared, id: &str) -> (Vec<String>, Vec<String>) {
    let (mut back, mut after) = (Vec::new(), Vec::new());
    let Some(view) = crate::core::find(shared, id).map(|s| s.lock().unwrap().log_view()) else { return (back, after) };
    let mut words = String::new(); // the hand-over that is being read, its lines without the mark of a message to the program
    let _ = view.scan_each(|_, line| {
        let line = String::from_utf8_lossy(line);
        if let Some(conversation) = line.strip_prefix("[provider reconnected] resumed ").map(str::trim).filter(|c| valid_provider_session(c)) {
            back.push(conversation.to_string());
        }
        for said in line.lines() {
            match said.strip_prefix(">> ").or_else(|| (said == ">>").then_some("")) {
                Some(said) if said.starts_with("[from lico | ") => words = format!("{said}\n"),
                Some(said) if !words.is_empty() => {
                    words.push_str(said);
                    words.push('\n');
                    if said.starts_with("The whole record is in ") {
                        after.extend(told(&std::mem::take(&mut words)).and_then(|t| if let Told::After(s) = t { Some(s) } else { None }));
                    }
                }
                _ => words.clear(),
            }
        }
        true
    });
    (back, after)
}

/// Looks back once, on a thread of its own; then the contexts of the sessions that were not counted yet get their numbers, for which the conversations have to be known (M33-P59).
pub fn find_again(shared: &Arc<Shared>) {
    let Some(state) = shared.cfg.registry_dir.parent().map(Path::to_path_buf) else { return };
    let done = state.join(DONE).exists();
    let shared = shared.clone();
    let _ = std::thread::Builder::new().name("earlier".into()).spawn(move || {
        if !done {
            let found = look_back(&shared);
            crate::registry::save(&shared);
            let written = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(state.join(DONE)).and_then(|mut f| writeln!(f, "{found}"));
            eprintln!("lico-host: looked back for the conversations sessions went on from: {found} found{}", if written.is_err() { " (it is looked for again at the next start)" } else { "" });
        }
        let counted = crate::contexts_before::count(&shared);
        if counted > 0 {
            crate::registry::save(&shared);
            eprintln!("lico-host: counted the contexts of {counted} sessions");
        }
    });
}

/// Gives every session the conversations it went on from, as far as it is written; how many were found.
fn look_back(shared: &Shared) -> usize {
    let ids: Vec<String> = shared.sessions.read().unwrap().iter().map(|s| s.lock().unwrap().id.clone()).collect();
    let before: usize = count(shared);
    for begun in crate::chats::begun_by_lico(shared, &crate::chats_port::HostAccountsPort) {
        if let Some(Told::Of(session)) = told(&begun.words) {
            remember(shared, &session, vec![Earlier { provider: begun.provider.into(), account: begun.account, conversation: begun.conversation }]);
        }
    }
    let records: Vec<_> = ids.iter().map(|id| (id, of_record(shared, id))).collect();
    for (id, (back, _)) in &records {
        let Some((provider, account)) = crate::core::find(shared, id).map(|s| { let s = s.lock().unwrap(); (s.provider.to_string(), s.account.clone()) }) else { continue };
        remember(shared, id, back.iter().map(|c| Earlier { provider: provider.clone(), account: account.clone(), conversation: c.clone() }).collect());
    }
    for (id, (_, after)) in &records {
        for earlier in after.iter().filter(|e| e != id) {
            let Some(before) = crate::core::find(shared, earlier) else { continue };
            let all = {
                let s = before.lock().unwrap();
                if s.state == State::Running || !s.tab_closed {
                    continue; // it was opened again: it is a session of its own
                }
                let own = s.codex_thread.clone().map(|conversation| Earlier { provider: s.provider.into(), account: s.account.clone(), conversation });
                s.earlier.iter().cloned().chain(own).collect()
            };
            remember(shared, id, all);
        }
    }
    count(shared).saturating_sub(before)
}

fn count(shared: &Shared) -> usize {
    shared.sessions.read().unwrap().iter().map(|s| s.lock().unwrap().earlier.len()).sum()
}

fn remember(shared: &Shared, session: &str, found: Vec<Earlier>) {
    if let Some(s) = crate::core::find(shared, session) {
        s.lock().unwrap().went_on_from_all(found);
    }
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/earlier_tests.rs"]
mod tests;

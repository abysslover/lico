//! The Local LLM chats kept in the home of another computer (M30-P02): the records `lico-ssh` lists there, as items of the list of that computer's folder.
//!
//! A Local LLM chat over ssh has no program of its own that keeps it: the host of the computer the person sits at writes its record into the home of the computer
//! where the work is done (M30-P01). So the list of a folder there has them beside the conversations of Claude and Codex. The number of the conversation is the
//! name of the record; a session of this host that holds it is named as open.

use std::sync::{Arc, Mutex};

use lico_core::core::Shared;
use lico_core::session::Session;
use lico_ssh::ssh_kept::{self, Kept};

use super::{clean_title, state_word, ChatItem};

/// The kind of record a Local LLM chat is kept as (`lico-ssh` takes it as a folder name).
pub const KIND: &str = "local";

/// The session of this host that holds the record `name` of `host`, with its state and the title the person or the first words gave it.
fn open_one(sessions: &[Arc<Mutex<Session>>], host: &str, name: &str) -> Option<(String, &'static str, Option<String>, u64)> {
    sessions.iter().find_map(|arc| {
        let s = arc.lock().unwrap();
        let of_host = s.settings.target.as_ref().is_some_and(|t| t.ssh_host.as_deref() == Some(host));
        let holds = s.codex_thread.as_deref().unwrap_or(&s.id) == name;
        (!s.purged && (s.provider == KIND || s.provider.starts_with("local-")) && of_host && holds).then(|| (s.id.clone(), state_word(s.state), s.settings.name.clone().or_else(|| s.auto_title.clone()), s.last_active_at.max(s.state_at)))
    })
}

fn item(kept: Kept, host: &str, cwd: &str, sessions: &[Arc<Mutex<Session>>]) -> ChatItem {
    let open = open_one(sessions, host, &kept.name);
    let noted = kept.about.as_ref().and_then(|a| a.get("title")).and_then(|t| t.as_str()).unwrap_or("");
    let raw = open.as_ref().and_then(|o| o.2.clone()).unwrap_or_else(|| if noted.trim().is_empty() { kept.first.clone() } else { noted.to_string() });
    ChatItem {
        provider: KIND.into(),
        title: clean_title(&raw, "Local LLM", &kept.name),
        provider_session: kept.name,
        account: None,
        account_label: None,
        ssh_host: Some(host.to_string()),
        cwd: Some(cwd.to_string()),
        global: false,
        updated_at: open.as_ref().map_or(kept.changed_at, |o| o.3.max(kept.changed_at)),
        open_session: open.as_ref().map(|o| o.0.clone()),
        open_state: open.as_ref().map(|o| o.1),
        file: None,
        turns: None,
        recorded: true,
        live: None,
        subagents: 0,
        deleted: false,
    }
}

/// The Local LLM chats kept on `host` for the folder `cwd` there, and whether more were there than a list names. A computer that cannot say (no `python3`,
/// a record folder it refuses) has none here: the conversations of the other programs are listed all the same.
pub(super) fn items(shared: &Shared, host: &str, cwd: &str, sessions: &[Arc<Mutex<Session>>]) -> (Vec<ChatItem>, bool) {
    match ssh_kept::list(shared, host, KIND, Some(cwd)) {
        Ok(listed) => (listed.kept.into_iter().map(|k| item(k, host, cwd, sessions)).collect(), listed.left_out),
        Err(_) => (Vec::new(), false),
    }
}

#[cfg(test)]
#[path = "kept_tests.rs"]
mod tests;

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
        (!s.purged && (s.provider == KIND || s.provider.starts_with("local-")) && of_host && holds).then(|| (s.id.clone(), state_word(s.state), s.settings.name.clone().or_else(|| s.auto_title.clone()), s.last_active_at))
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

/// The Local LLM chats kept on `host` for the folder `cwd` there, and whether more were there than a list names. A computer that cannot say (it does not run `lico-far`,
/// a record folder it refuses) has none here: the conversations of the other programs are listed all the same. One that went away since the folder was read (or its home did) is an
/// error: a list without its chats would say that they are gone (M31-P14).
pub(super) fn items(shared: &Shared, host: &str, cwd: &str, sessions: &[Arc<Mutex<Session>>]) -> Result<(Vec<ChatItem>, bool), &'static str> {
    match ssh_kept::list(shared, host, KIND, Some(cwd)) {
        Ok(listed) => Ok((listed.kept.into_iter().map(|k| item(k, host, cwd, sessions)).collect(), listed.left_out)),
        Err(gone @ ("ssh_unreachable" | "folder_missing")) => Err(gone),
        Err(_) => Ok((Vec::new(), false)),
    }
}

/// The folder a kept chat was held in, as its note says it: a path of that computer or one from the home sign, and the home there when the note names none (or
/// something that is no path).
fn folder_of(kept: &Kept) -> String {
    let noted = kept.about.as_ref().and_then(|a| a.get("cwd")).and_then(|c| c.as_str());
    noted.filter(|c| lico_util::shape::valid_path_shape(c) && (*c == "~" || c.starts_with("~/") || lico_os::rooted(c))).unwrap_or("~").to_string()
}

/// Records of `host` that something else named (the word search there, M30-P03) as items of a list: each in the folder its note names, the title as the list
/// of its folder gives it, a session of this host that holds it named as open.
pub fn found(shared: &Shared, host: &str, kept: Vec<Kept>) -> Vec<ChatItem> {
    let sessions = shared.sessions.read().unwrap().clone();
    kept.into_iter()
        .map(|k| {
            let cwd = folder_of(&k);
            item(k, host, &cwd, &sessions)
        })
        .collect()
}

#[cfg(test)]
#[path = "../../../../tests/components/chats/unit/chats/kept_tests.rs"]
mod tests;

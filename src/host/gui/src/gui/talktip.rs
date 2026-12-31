//! What was said last in the conversation of the card under the pointer (M33-P39, the owner's words of 2026-12-28): the card is one line, and the box beside it has the whole title, the last words of the person and
//! the last words of the agent. They are asked of the host when the pointer comes to the card, one conversation at a time, and are shown when they come; what was known of it is shown until then.

use std::collections::HashMap;

use serde_json::{json, Value};

use super::chatcard;
use super::hovertip::program;
use super::jobs::AsyncJob;
use super::marktip::Mark;
use super::sidebar_chats::ChatEntry;
use super::App;
use lico_gui_primitives::controls::wrap_cols;
use lico_gui_primitives::lang;

/// The columns of the box.
const COLS: usize = 64;
/// The most lines of the title, of the person's words and of the agent's.
const TITLE: usize = 2;
const PERSON: usize = 3;
const AGENT: usize = 8;
/// How many conversations are remembered.
const MOST: usize = 200;

#[derive(Default)]
pub(super) struct Talk {
    known: HashMap<String, Vec<(bool, String)>>,
    asked: Option<String>,
}

/// The name of a conversation here: its program, its account and its number.
pub(super) fn name_of(it: &ChatEntry) -> String {
    format!("{}|{}|{}", it.provider, it.account.as_deref().unwrap_or(""), it.provider_session)
}

/// `text` in at most `most` lines, the last with an ellipsis when there is more.
pub(super) fn rows(text: &str, most: usize) -> Vec<String> {
    let mut rows = wrap_cols(text, COLS);
    if rows.len() > most {
        rows.truncate(most);
        rows[most - 1].push('…');
    }
    rows
}

impl App {
    /// The lines of the box of the card `it`.
    pub(super) fn talk_lines(&self, it: &ChatEntry) -> Vec<(Mark, String)> {
        let mut out: Vec<(Mark, String)> = rows(&it.title, TITLE).into_iter().map(|row| (Mark::Name, row)).collect();
        if it.archived {
            out.push((Mark::Meta, lang::say("Archived: a click opens it to be read").into_owned()));
            if let Some(exact) = chatcard::exact_time_local(it.updated_at) {
                out.push((Mark::Meta, lang::say(&format!("Last spoken: {exact}")).into_owned()));
            }
        }
        if it.deleted {
            out.push((Mark::Meta, lang::say("Deleted: the record of the conversation is gone").into_owned()));
        }
        if it.provider == "browser" {
            out.extend(rows(&it.provider_session, TITLE).into_iter().map(|row| (Mark::Meta, row))); // a remembered page: its address
        }
        out.extend(it.open_session.as_deref().map(|id| self.contexts_of(id)).unwrap_or_default().into_iter().map(|(mark, line)| (mark, lang::say(&line).into_owned())));
        for (person, text) in self.ui.tip.talk.known.get(&name_of(it)).into_iter().flatten() {
            let (who, most) = if *person { (lang::say("You").into_owned(), PERSON) } else { (program(&it.provider).to_string(), AGENT) };
            out.extend(rows(&format!("{who}: {text}"), most).into_iter().map(|row| (Mark::Said { person: *person }, row)));
        }
        out
    }

    /// Asks for the last words of the conversation under the pointer, unless an answer is awaited (its end asks for the one the pointer is on then).
    pub(super) fn talk_ask(&mut self) {
        let Some(name) = self.talk_under_pointer().map(str::to_string).filter(|_| self.ui.tip.talk.asked.is_none() && !self.socket.is_empty()) else { return };
        let Some(it) = self.ui.sidebar.chats.items.iter().find(|it| name_of(it) == name && it.provider != "browser" && !it.deleted) else { return };
        let mut request = json!({"op": "session.chats", "said_of": it.provider_session, "limit": 5});
        let scope = match (&it.ssh_host, &it.cwd) {
            (None, _) => json!({"all": true, "agy": true}),
            (Some(host), Some(cwd)) if !it.global => json!({"ssh_host": host, "cwd": cwd}),
            (Some(host), _) => json!({"ssh_host": host, "global": true}),
        };
        request.as_object_mut().unwrap().extend(scope.as_object().unwrap().clone());
        self.ui.tip.talk.asked = Some(name.clone());
        self.spawn_host_call(request, 7, move |_| AsyncJob::Talk { of: name });
    }

    /// The answer. A host of an earlier build refuses the question, and the box has the title alone.
    pub(super) fn talk_told(&mut self, of: &str, reply: &Value) {
        self.ui.tip.talk.asked = None;
        let is = |item: &&Value| ["provider", "account", "provider_session"].map(|key| item[key].as_str().unwrap_or("")).join("|") == of;
        let item = reply["items"].as_array().and_then(|items| items.iter().find(is));
        let said: Vec<(bool, String)> = item.and_then(|item| item["said"].as_array()).into_iter().flatten().filter_map(|s| Some((s["person"].as_bool()?, super::clean_line(s["text"].as_str()?)))).collect();
        let known = &mut self.ui.tip.talk.known;
        if known.len() >= MOST {
            known.clear();
        }
        if !said.is_empty() {
            known.insert(of.to_string(), said);
        }
        if self.talk_under_pointer().is_some_and(|now| now != of) {
            self.talk_ask();
        }
        self.dirty = true;
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/talktip_tests.rs"]
mod tests;

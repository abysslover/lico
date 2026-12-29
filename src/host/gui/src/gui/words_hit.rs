//! One conversation that the word search named (`words_ui.rs`): what the host said of it, what its lines say, and what opens it. The number of the context and the agent are from `M33-P59`.

use serde_json::{json, Value};

use super::{Sort, SHOWN};
use crate::gui::sidebar_chats::ChatEntry;

/// What the screen says of a hit whose record is gone, when the person wants to open it.
/// It does not say who removed the record: the program may have, or the person did with the account (`accounts.remove` takes the home with it).
pub(super) const RECORD_GONE: &str = "The record of this conversation is gone, so it cannot be opened. What was said is kept here and stays searchable.";
/// What it says of a sub-agent when nothing tells which conversation started it.
pub(super) const STARTER_UNKNOWN: &str = "The conversation that started this sub-agent is not known, so it cannot be opened.";
/// What it says of a sub-agent whose starter is known, but has no record any more to go on with.
pub(super) const STARTER_GONE: &str = "The record of the conversation that started this sub-agent is gone, so it cannot be opened. What was said is kept here and stays searchable.";

/// One conversation the host named.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub handle: String,
    pub program: String,
    pub at: u64,
    pub title: String,
    pub folder: Option<String>,
    pub account: Option<String>,
    /// The session of Lico that holds the conversation, if one does.
    pub session: Option<String>,
    /// The saying that holds the words, when the title and the folder do not.
    pub said: Option<String>,
    /// The computer the conversation is kept on, when it is not this one (`M30-P03`).
    pub ssh_host: Option<String>,
    /// What the conversation is, whether its record is gone, and of a sub-agent the handle of the conversation a person can go on with, at the root of those that started it, and whether the record of that one
    /// is gone (`M33-P52`).
    pub sort: Sort,
    pub gone: bool,
    pub parent: Option<String>,
    pub parent_gone: bool,
    /// Which context of its session the conversation is and the models that answered in it (`M33-P59`); of a sub-agent the one it worked for. Empty when the host does not know it.
    pub context: String,
    pub models: String,
}

pub(super) fn program_word(program: &str) -> &str {
    match program {
        "claude" => "Claude",
        "codex" => "Codex",
        "local" => "Local LLM",
        other => other,
    }
}

/// The word of the program in the narrow first cell of a drawn line: "Local LLM" does not fit there and would be cut in the middle of a word.
pub(super) fn program_cell(program: &str) -> &str {
    match program {
        "local" => "Local",
        other => program_word(other),
    }
}

/// `text` on one line and at most `SHOWN` characters, the cut marked; the host has cleaned it already, and this is the window's own bound.
pub(super) fn shown(text: &str) -> String {
    lico_search::bot_find::clean(text, SHOWN)
}

/// The folder as the screen shows it: a long one keeps its end, which is the name of the project.
pub(super) fn folder_shown(folder: &str) -> String {
    let one = lico_search::bot_find::clean(folder, usize::MAX); // whole first: the end of it is what is kept
    let count = one.chars().count();
    if count <= 80 {
        return one;
    }
    let tail: String = one.chars().skip(count - 77).collect();
    format!("...{tail}")
}

/// `program:ID` or `program:ID@ACCOUNT` in its parts.
pub(super) fn handle_parts(handle: &str) -> (&str, &str, Option<&str>) {
    let (program, rest) = handle.split_once(':').unwrap_or(("", handle));
    let (id, account) = rest.split_once('@').map_or((rest, None), |(id, account)| (id, Some(account)));
    (program, id, account)
}

/// `#23`, or `#3-#4` when more than one context was in the conversation.
fn context_number(context: &Value) -> String {
    match (context["first"].as_u64(), context["number"].as_u64()) {
        (Some(first), Some(last)) if first < last => format!("#{first}-#{last}"),
        (_, Some(last)) => format!("#{last}"),
        _ => String::new(),
    }
}

impl Hit {
    pub(super) fn from_json(value: &Value) -> Option<Hit> {
        let text = |key: &str| value[key].as_str().map(str::to_string);
        Some(Hit {
            handle: text("handle").filter(|h| !h.is_empty())?,
            program: text("program").unwrap_or_default(),
            at: value["at"].as_u64().unwrap_or(0),
            title: shown(value["title"].as_str().unwrap_or("")),
            folder: text("folder").filter(|f| !f.is_empty()),
            account: text("account"),
            session: text("session"),
            said: text("said").filter(|s| !s.is_empty()).map(|s| shown(&s)),
            ssh_host: text("ssh_host").filter(|h| !h.is_empty()),
            sort: Sort::from_word(value["sort"].as_str()),
            gone: value["gone"] == json!(true),
            parent: text("parent").filter(|p| matches!(handle_parts(p), (program, id, _) if !program.is_empty() && !id.is_empty())),
            parent_gone: value["parent_gone"] == json!(true), // (a host that does not send it says nothing of it: the starter is opened as before)
            context: context_number(&value["context"]),
            models: value["context"]["models"].as_array().into_iter().flatten().filter_map(Value::as_str).map(shown).collect::<Vec<_>>().join(", "),
        })
    }

    /// What the hit is, in words: its sort and that its record is gone, when it is not a main conversation with its record; and the context of the session that it is, with who answered in it.
    /// A sub-agent has models of its own that nobody says here, so of it only the context that it worked for is named. The bar keeps the words, which have a Korean, apart from the names, which have none.
    pub(super) fn what(&self) -> String {
        let (sort, context) = match self.sort {
            _ if self.context.is_empty() => (self.sort_word(), String::new()),
            Sort::Sub => (None, format!("sub-agent of {}", self.context)),
            _ => (self.sort_word(), [self.context.as_str(), &self.models].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ")),
        };
        let words = sort.into_iter().chain(self.gone.then_some("record gone")).collect::<Vec<_>>().join(", ");
        [words, context].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" | ")
    }

    fn sort_word(&self) -> Option<&'static str> {
        match self.sort {
            Sort::Sub => Some("sub-agent"),
            Sort::Between => Some("agents"),
            Sort::Main => None,
        }
    }

    /// Why the hit cannot be opened, if it cannot. Of a sub-agent only the starter counts: that is what would be opened, and its own line says already that its record is gone.
    pub(super) fn stuck(&self) -> Option<&'static str> {
        match self.sort {
            _ if self.held().is_some() => None,
            Sort::Sub if self.parent_gone => Some(STARTER_GONE),
            Sort::Sub if self.parent.is_none() => Some(STARTER_UNKNOWN),
            Sort::Sub => None,
            _ if self.gone => Some(RECORD_GONE),
            _ => None,
        }
    }

    /// The session of Lico that still holds the conversation although its record is gone: its tab shows what was said, and there is nothing else to open.
    pub(super) fn held(&self) -> Option<&str> {
        self.session.as_deref().filter(|_| self.gone)
    }

    /// The card this hit is: what a click on a card of Chats would open. A sub-agent is the card of the conversation that started it, in the folder the sub-agent worked in.
    pub(crate) fn entry(&self) -> ChatEntry {
        let starter = self.parent.as_deref().filter(|_| self.sort == Sort::Sub).map(handle_parts);
        let (provider, id, account) = match starter {
            Some((program, id, account)) => (program, id, account.or(self.account.as_deref())),
            None => (self.program.as_str(), handle_parts(&self.handle).1, self.account.as_deref()),
        };
        let cwd = self.folder.clone().filter(|f| !f.contains("<hidden>")); // the host hid a secret in the name: it is no folder to go to
        ChatEntry {
            provider: provider.to_string(),
            provider_session: id.to_string(),
            account: account.map(str::to_string),
            account_label: None,
            ssh_host: self.ssh_host.clone(),
            cwd,
            global: false,
            title: self.title.clone(),
            updated_at: self.at,
            open_session: self.session.clone(),
            open_state: None,
            running_elsewhere: false,
            subagents: 0,
            deleted: false, archived: false,
        }
    }
}

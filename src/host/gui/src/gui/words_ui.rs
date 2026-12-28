//! `M25-P28e`: the word search of the whole machine, from the window. The sixth button of the bar (a magnifier) opens a screen; the person types words on the input line and presses Enter, and the
//! host's `find.words` names the conversations of this machine, whatever folder they were held in, whose title, folder or one saying holds every word (the index it asks is the local one, and nothing
//! leaves the machine). A hit is two lines (the program, how long ago and the title; the folder), three when a saying holds the words (the saying under the folder). A click, or Enter on the hit
//! the arrows are on, opens the conversation as a click on a card of Chats does (`chats_activate`); the pages are asked for one at a time (Page Down and `More`, Page Up and `Back`). Nothing here
//! reads a program's files, and what a hit says was cleaned by the host.
//!
//! `M30-P03`: while the left side shows a folder of another computer, the words are asked of that computer (`find.words` with `ssh_host`): the chats kept there are searched there (the Local LLM
//! chats; since `M30-P09` the Claude and Codex conversations of the person's accounts there too), and the screen says where it looked. A hit of that computer opens as the
//! card of such a chat does (`M30-P02`): a hit of Claude or Codex carries its account.

use std::collections::HashMap;

use serde_json::{json, Value};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::board_ui::{Look, Mark};
use super::chatcard::age_label;
use super::panel::{Panel, Step};
use super::sidebar_chats::ChatEntry;
use super::App;

/// How many hits a page asks for: a hit is two or three lines and the screen has no scrolling, so the page is what fits a small window.
pub(crate) const PAGE: usize = 6;
/// How long the window waits for the host (the host stops by itself after eight seconds).
const SECONDS: u64 = 10;
/// The longest a title, a folder or a saying is shown in the window (a longer one is cut and says so).
const SHOWN: usize = 110;

/// How many 1-second UI ticks to wait before automatically re-querying once when the index is updating or warming up (`M33-P32`).
pub(crate) const RETRY_TICKS: u64 = 3;

/// What the screen says when no conversation index exists on disk yet: why the answer may be short and how long the first build lasts.
const INDEX_NOT_READY: &str = "The index of your conversations is not ready yet (the first time it takes up to an hour): only the newest 40 were read for what was said, the older ones by their title. Ask again later.";
/// What the screen says when an index exists and is updating/warming up, before the automatic re-query runs (`M33-P32`).
const INDEX_UPDATING: &str = "The index of your conversations is updating: checking again in a moment.";
/// What the screen says if the index is still updating after the automatic re-query (`M33-P32`).
const INDEX_STILL_UPDATING: &str = "The index of your conversations is still updating, so this may not be all of it: ask again in a moment.";

/// How the conversation index stood for this search (`M33-P32`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IndexState {
    /// Index is ready, or not used (e.g. remote SSH search).
    #[default]
    Ready,
    /// No index exists on disk yet (`state == "none"`, or first build with `ready == false`).
    NotReady,
    /// An index exists and is actively updating/building, or cold units were late (`late > 0`).
    Updating,
}

impl IndexState {
    pub(crate) fn from_history(history: &Value) -> IndexState {
        let Some(h) = history.as_object() else { return IndexState::Ready };
        let state = h.get("state").and_then(Value::as_str);
        let ready = h.get("ready").and_then(Value::as_bool).unwrap_or_else(|| h.get("covered").and_then(Value::as_u64).unwrap_or(0) > 0);
        let late = h.get("late").and_then(Value::as_u64).unwrap_or(0);
        match state {
            Some("none") => IndexState::NotReady,
            Some("building") if !ready => IndexState::NotReady,
            Some("building" | "updating") => IndexState::Updating,
            _ if late > 0 => IndexState::Updating,
            _ => IndexState::Ready,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            IndexState::Ready => "ready",
            IndexState::NotReady => "not_ready",
            IndexState::Updating => "updating",
        }
    }
}

fn unreadable_line(count: u64) -> String {
    if count == 1 {
        "1 conversation could not be read.".into()
    } else {
        format!("{count} conversations could not be read.")
    }
}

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
}

/// What the screen holds: the page on the screen, how to get to the next and the earlier ones, and where the keys are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Words {
    /// The words of the page on the screen.
    pub asked: String,
    /// Unsubmitted text in the search input line preserved across panel close/reopen (`M33-P32`).
    pub draft: String,
    pub hits: Vec<Hit>,
    /// How many held every word from the place the page starts at (the host's `matched`).
    pub matched: u64,
    /// The name the next page starts after, when there is one.
    pub next: Option<String>,
    /// Where each page shown so far starts (`after`; the first is none), the last being the page on the screen: Back asks the one before it again.
    pub trail: Vec<Option<String>>,
    /// The hit the arrows are on; none while the keys are on the input line.
    pub focus: Option<usize>,
    /// The request in flight (0: none).
    pub pending: u64,
    /// The host stopped at its time limit, or read only the newest conversations for what was said, so the page may hold less than there is.
    pub cut: bool,
    /// How the index of the conversations stood for this search (`M33-P32`).
    pub index_state: IndexState,
    /// Conversations whose record could not be read during this search (`M33-P32`).
    pub unreadable: u64,
    /// Tick at which to automatically re-query once when the index is updating/warming (`M33-P32`).
    pub retry_at: Option<u64>,
    /// Whether an automatic re-query has already run for the current query/page (`M33-P32`).
    pub retried: bool,
    /// What went wrong, in words (nothing was searched then).
    pub failure: Option<String>,
    /// The other computer whose kept chats the screen searches (`M30-P03`): the one of the left side when the screen was opened or the words were asked; none for this machine.
    pub there: Option<String>,
}

/// Persisted search state per target computer (`None` = this machine, `Some(host)` = SSH host), kept across session switches and panel close/reopen (`M33-P32`).
#[derive(Clone, Debug, Default)]
pub struct WordsStore {
    by_host: HashMap<Option<String>, Words>,
    shown: Option<String>,
}

impl WordsStore {
    pub(crate) fn current(&self) -> Option<&Words> {
        self.by_host.get(&self.shown)
    }

    pub(crate) fn current_mut(&mut self) -> &mut Words {
        let key = self.shown.clone();
        self.entry(key)
    }

    pub(crate) fn entry(&mut self, there: Option<String>) -> &mut Words {
        self.by_host.entry(there.clone()).or_insert_with(|| Words { there, ..Words::default() })
    }

    #[cfg(test)]
    pub(crate) fn get(&self, there: &Option<String>) -> Option<&Words> {
        self.by_host.get(there)
    }

    fn for_reply(&mut self, req_id: u64, has_proxy: bool) -> Option<&mut Words> {
        if req_id != 0 {
            let key = self
                .by_host
                .iter()
                .find(|(_, w)| w.pending == req_id)
                .or_else(|| (!has_proxy).then(|| self.by_host.iter().find(|(_, w)| w.pending == u64::MAX)).flatten())
                .map(|(k, _)| k.clone())?;
            return self.by_host.get_mut(&key);
        }
        if has_proxy {
            return None;
        }
        Some(self.current_mut())
    }
}

/// What a line of the screen stands for, for a click.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Row {
    Nothing,
    Hit(usize),
    More,
    Back,
}

/// What the host's refusal says on the screen.
pub(crate) fn refusal(code: &str) -> String {
    match code {
        "bad_request" => "Use one to eight words, no more than 200 letters.".into(),
        "busy" => "The host is busy with other searches; try again.".into(),
        "record_not_found" => "That page is gone; ask again.".into(),
        "host_unreachable" | "host_timeout" => "The host did not answer in time.".into(),
        "ssh_unreachable" => "That computer cannot be reached now.".into(),
        "remote_unsupported" => "That computer cannot run the small program the search there needs: it runs on Linux with an Intel, AMD or ARM processor.".into(),
        "record_refused" => "The folder of the chats on that computer is open to other people, so it is not read.".into(),
        "remote_failed" => "That computer could not search its chats.".into(),
        other => format!("Not searched: {}.", lico_gui_primitives::words::clause(other)),
    }
}

fn program_word(program: &str) -> &str {
    match program {
        "claude" => "Claude",
        "codex" => "Codex",
        "local" => "Local LLM",
        other => other,
    }
}

/// The word of the program in the narrow first cell of a drawn line: "Local LLM" does not fit there and would be cut in the middle of a word.
fn program_cell(program: &str) -> &str {
    match program {
        "local" => "Local",
        other => program_word(other),
    }
}

/// `text` on one line and at most `SHOWN` characters, the cut marked; the host has cleaned it already, and this is the window's own bound.
fn shown(text: &str) -> String {
    lico_search::bot_find::clean(text, SHOWN)
}

/// The folder as the screen shows it: a long one keeps its end, which is the name of the project.
fn folder_shown(folder: &str) -> String {
    let one = lico_search::bot_find::clean(folder, usize::MAX); // whole first: the end of it is what is kept
    let count = one.chars().count();
    if count <= 80 {
        return one;
    }
    let tail: String = one.chars().skip(count - 77).collect();
    format!("...{tail}")
}

impl Hit {
    fn from_json(value: &Value) -> Option<Hit> {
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
        })
    }

    /// The card this hit is: what a click on a card of Chats would open.
    pub(crate) fn entry(&self) -> ChatEntry {
        let (_, rest) = self.handle.split_once(':').unwrap_or(("", self.handle.as_str()));
        let id = rest.split('@').next().unwrap_or(rest).to_string(); // `program:ID` or `program:ID@account`
        let cwd = self.folder.clone().filter(|f| !f.contains("<hidden>")); // the host hid a secret in the name: it is no folder to go to
        ChatEntry {
            provider: self.program.clone(),
            provider_session: id,
            account: self.account.clone(),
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

impl Words {
    /// The lines of the screen and what each stands for. `now` is the time the ages are counted from.
    pub(crate) fn rows(&self, now: u64) -> Vec<(String, Row)> {
        let mut rows: Vec<(String, Row)> = Vec::new();
        if self.pending != 0 {
            rows.push(("Looking...".into(), Row::Nothing));
            return rows;
        }
        if let Some(why) = &self.failure {
            rows.push((why.clone(), Row::Nothing));
        } else if self.trail.is_empty() {
            rows.push(("Type the words you look for, then press Enter.".into(), Row::Nothing));
            rows.push((
                match &self.there {
                    Some(host) => format!("It looks in the chats kept on {host} (Local LLM, Claude, Codex), in every folder there: in the title, the folder and what was said."),
                    None => "It looks in every conversation on this machine, in every folder: in its title, its folder and what was said.".into(),
                },
                Row::Nothing,
            ));
        } else if self.hits.is_empty() && self.next.is_none() && (self.index_state == IndexState::Updating || (self.cut && self.index_state == IndexState::NotReady)) {
            rows.push((format!("Nothing found for \"{}\" yet.", self.asked), Row::Nothing));
        } else if self.hits.is_empty() && self.cut && self.next.is_none() {
            rows.push((format!("Nothing found for \"{}\", but the host could not read everything in time: ask again in a minute.", self.asked), Row::Nothing));
        } else if self.hits.is_empty() && self.cut && self.next.is_some() {
            rows.push((format!("Nothing so far has all of \"{}\"{}.", self.asked, self.place()), Row::Nothing));
        } else if self.hits.is_empty() {
            rows.push((format!("Nothing has all of \"{}\"{}.", self.asked, self.place()), Row::Nothing));
        } else {
            let page = self.trail.len();
            let first = if page > 1 { format!("Page {page}   ") } else { String::new() };
            // the count is of the part of the list the host looked at from where this page starts: with a page to go on to it is a count so far, never the total
            let word = match (page > 1, self.next.is_some()) {
                (false, false) => "found",
                (false, true) => "found so far",
                (true, false) => "left",
                (true, true) => "more so far",
            };
            rows.push((format!("{first}\"{}\"   {} {word}{}", self.asked, self.matched, self.place()), Row::Nothing));
        }
        if self.cut && self.next.is_some() {
            rows.push(("The host stopped reading here: More goes on from where it stopped.".into(), Row::Nothing));
        } else if self.cut && !self.hits.is_empty() && self.index_state == IndexState::Ready {
            rows.push(("The host could not read everything in time, so this may not be all of it: ask again in a minute.".into(), Row::Nothing));
        }
        if self.failure.is_none() && !self.trail.is_empty() {
            match self.index_state {
                IndexState::NotReady if self.cut => rows.push((INDEX_NOT_READY.into(), Row::Nothing)),
                IndexState::Updating => rows.push((if self.retried && self.retry_at.is_none() { INDEX_STILL_UPDATING } else { INDEX_UPDATING }.into(), Row::Nothing)),
                IndexState::NotReady | IndexState::Ready => {}
            }
        }
        if self.failure.is_none() && !self.trail.is_empty() && self.unreadable > 0 {
            rows.push((unreadable_line(self.unreadable), Row::Nothing));
        }
        for (i, hit) in self.hits.iter().enumerate() {
            let mark = if self.focus == Some(i) { ">" } else { " " };
            rows.push((format!("{mark} {:>4}  {}  {}", age_label(now, hit.at), program_word(&hit.program), hit.title), Row::Hit(i)));
            if let Some(folder) = &hit.folder {
                rows.push((format!("        {}", folder_shown(folder)), Row::Hit(i)));
            }
            if let Some(said) = &hit.said {
                rows.push((format!("        \"{said}\""), Row::Hit(i)));
            }
        }
        if self.trail.len() > 1 {
            rows.push(("  < Back   (Page Up)".into(), Row::Back));
        }
        if self.next.is_some() {
            rows.push(("  More >   (Page Down)".into(), Row::More));
        }
        if !self.hits.is_empty() {
            rows.push((String::new(), Row::Nothing));
            rows.push(("Down  choose a line   Enter  open it   a click opens it too".into(), Row::Nothing));
        }
        rows
    }
}

impl Words {
    /// Where the page on the screen was looked for, as the end of a line: nothing for this machine.
    fn place(&self) -> String {
        self.there.as_ref().map(|host| format!(" in the chats kept on {host}")).unwrap_or_default()
    }

    /// How each line of `rows` is drawn over its text (the same length): a hit's first line is a row of the board, the folder and the saying under it are dim lines, the pages are buttons.
    pub(crate) fn looks(&self, now: u64) -> Vec<Look> {
        let mut seen: Vec<(usize, u8)> = Vec::new(); // how many lines of each hit were met
        self.rows(now)
            .into_iter()
            .map(|(text, row)| match row {
                Row::Hit(i) => {
                    let met = seen.iter().filter(|s| s.0 == i).count();
                    seen.push((i, 0));
                    let Some(hit) = self.hits.get(i) else { return Look::Plain };
                    if met == 0 {
                        Look::Row { mark: Mark::Neutral, cells: vec![program_cell(&hit.program).to_string(), hit.title.clone(), age_label(now, hit.at)], tail: String::new(), focused: self.focus == Some(i) }
                    } else {
                        Look::Said(text.trim_start().to_string())
                    }
                }
                Row::More => Look::Pager { label: "More >".into(), focused: false },
                Row::Back => Look::Pager { label: "< Back".into(), focused: false },
                Row::Nothing => Look::Plain,
            })
            .collect()
    }
}

impl App {
    /// How each line of the open word search is drawn (none when it is not open).
    pub(crate) fn words_looks(&self) -> Option<Vec<Look>> {
        Some(self.words_ref()?.looks(self.clock_now()))
    }

    fn words_open(&self) -> bool {
        self.ui.panel.as_ref().is_some_and(|p| p.step == Step::Words)
    }

    fn words_ref(&self) -> Option<&Words> {
        self.words_open().then(|| self.ui.words.current()).flatten()
    }

    fn words_mut(&mut self) -> Option<&mut Words> {
        self.words_open().then(|| self.ui.words.current_mut())
    }

    /// Saves any unsubmitted text in the search input line before the panel closes and restores the session's own draft (`M33-P32`).
    pub(crate) fn words_save_draft(&mut self) {
        self.ui.words.current_mut().draft = self.ed.text().to_string();
    }

    /// The button of the bar: opens the screen (restoring persisted search state for the current target computer), or closes it when it is open.
    pub(crate) fn words_toggle(&mut self) {
        if self.words_open() {
            self.panel_close();
            return;
        }
        let there = self.ui.sidebar.ssh_host.clone();
        self.panel_open(Step::Words);
        self.ui.words.shown = there.clone();
        let draft = self.ui.words.entry(there).draft.clone();
        if !draft.is_empty() {
            self.ed.set(draft);
        }
    }

    pub(crate) fn words_view(&self, _p: &Panel) -> (String, Vec<String>) {
        let Some(w) = self.ui.words.current() else { return ("Search words".into(), Vec::new()) };
        ("Search words".into(), w.rows(self.clock_now()).into_iter().map(|r| r.0).collect())
    }

    /// Enter on the input line: a new search for the words typed (the first page), on the computer the left side shows now.
    pub(crate) fn words_ask(&mut self, text: &str) {
        let there = self.ui.sidebar.ssh_host.clone();
        self.ui.words.shown = there.clone();
        self.ui.words.entry(there.clone()).draft.clear();
        self.words_page(there, text.to_string(), vec![None], false);
    }

    /// Asks the page that starts at the last place of `trail` for `query`, of the computer `there` (a page goes on where its search began, whatever the left side shows by then).
    fn words_page(&mut self, there: Option<String>, query: String, trail: Vec<Option<String>>, is_retry: bool) {
        let has_proxy = self.ui.proxy.is_some();
        let mut request = json!({"op": "find.words", "query": query, "limit": PAGE});
        if let Some(Some(after)) = trail.last() {
            request["after"] = json!(after);
        }
        if let Some(host) = there.as_ref() {
            request["ssh_host"] = json!(host);
        }
        let w = self.ui.words.entry(there.clone());
        w.there = there.clone();
        if !is_retry {
            w.focus = None;
            w.retried = false;
        }
        (w.failure, w.asked, w.trail, w.retry_at) = (None, query, trail, None);
        w.pending = u64::MAX; // until the request has an id: with no event loop the answer comes before `spawn_host_call` returns
        let id = self.spawn_host_call(request, SECONDS, |req_id| super::jobs::AsyncJob::Words { req_id });
        if has_proxy {
            self.ui.words.entry(there).pending = id;
        }
        self.dirty = true;
    }

    /// The host's answer: stored into the persisted search state even when the search screen was closed while the request was in flight (`M33-P32`). A stale answer whose request id no longer matches is dropped.
    pub(crate) fn on_words_async(&mut self, req_id: u64, reply: Value) {
        let has_proxy = self.ui.proxy.is_some();
        let now_ticks = self.ui.ticks;
        let Some(w) = self.ui.words.for_reply(req_id, has_proxy) else { return };
        w.pending = 0;
        if reply["ok"] != json!(1) {
            w.hits.clear();
            w.focus = None;
            (w.matched, w.next, w.cut, w.index_state, w.unreadable, w.retry_at) = (0, None, false, IndexState::Ready, 0, None);
            w.failure = Some(refusal(reply["error"].as_str().unwrap_or("unknown")));
        } else {
            w.hits = reply["hits"].as_array().into_iter().flatten().filter_map(Hit::from_json).collect();
            w.focus = w.focus.filter(|&i| i < w.hits.len());
            w.matched = reply["matched"].as_u64().unwrap_or(w.hits.len() as u64);
            w.next = reply["next"].as_str().filter(|n| !n.is_empty()).map(str::to_string);
            w.cut = reply["cut"].as_array().is_some_and(|c| !c.is_empty());
            w.index_state = IndexState::from_history(&reply["history"]);
            w.unreadable = reply["unreadable"].as_u64().unwrap_or(0);
            w.retry_at = (w.index_state == IndexState::Updating && !w.retried && !w.asked.is_empty()).then_some(now_ticks + RETRY_TICKS);
        }
        self.dirty = true;
    }

    /// Fires one scheduled automatic re-query shortly after an answer reported an updating or warming index (`M33-P32`).
    pub(crate) fn words_tick(&mut self) {
        let now = self.ui.ticks;
        let due: Vec<(Option<String>, String, Vec<Option<String>>)> = self
            .ui
            .words
            .by_host
            .iter()
            .filter_map(|(there, w)| (w.pending == 0 && w.retry_at.is_some_and(|at| now >= at) && !w.asked.is_empty()).then(|| (there.clone(), w.asked.clone(), w.trail.clone())))
            .collect();
        for (there, query, trail) in due {
            let w = self.ui.words.entry(there.clone());
            w.retry_at = None;
            w.retried = true;
            self.words_page(there, query, trail, true);
        }
    }

    fn words_more(&mut self) {
        let Some(w) = self.words_ref().filter(|w| w.pending == 0) else { return };
        let Some(next) = w.next.clone() else { return };
        let (there, query, mut trail) = (w.there.clone(), w.asked.clone(), w.trail.clone());
        trail.push(Some(next));
        self.words_page(there, query, trail, false);
    }

    fn words_back(&mut self) {
        let Some(w) = self.words_ref().filter(|w| w.pending == 0 && w.trail.len() > 1) else { return };
        let (there, query, mut trail) = (w.there.clone(), w.asked.clone(), w.trail.clone());
        trail.pop();
        self.words_page(there, query, trail, false);
    }

    /// Opens hit `i`: remembers the chosen row, closes the screen, and opens the conversation as a click on its card does.
    fn words_open_hit(&mut self, i: usize) {
        let Some(entry) = self.words_ref().and_then(|w| w.hits.get(i)).map(Hit::entry) else { return };
        self.words_focus(Some(i));
        self.panel_close();
        self.chats_activate_via(entry, "gui:search");
    }

    /// The keys of the screen. Down moves from the input line onto the hits and Up back; Enter on a hit opens it (Enter on the input line is the panel's: it searches); Page Down and Page Up turn the
    /// pages. A letter typed while the arrows are on a hit takes the keys back to the input line, and goes into it.
    pub(crate) fn words_key(&mut self, event: &KeyEvent) -> bool {
        self.words_press(&event.logical_key, event.repeat)
    }

    /// `words_key` for one key: a key with Control or Alt held is not the screen's.
    pub(crate) fn words_press(&mut self, key: &Key, repeat: bool) -> bool {
        if self.ui.mods.control_key() || self.ui.mods.alt_key() {
            return false;
        }
        let Some(w) = self.words_ref() else { return false };
        let (count, focus) = (w.hits.len(), w.focus);
        match key {
            Key::Named(NamedKey::ArrowDown) if count > 0 => {
                let to = focus.map_or(0, |i| (i + 1).min(count - 1));
                self.words_focus(Some(to));
            }
            Key::Named(NamedKey::ArrowUp) if focus.is_some() => self.words_focus(focus.and_then(|i| i.checked_sub(1))),
            Key::Named(NamedKey::PageDown) => self.words_more(),
            Key::Named(NamedKey::PageUp) => self.words_back(),
            Key::Named(NamedKey::Enter) if focus.is_some() => {
                if !repeat {
                    self.words_open_hit(focus.unwrap_or(0));
                }
            }
            Key::Character(_) | Key::Named(NamedKey::Space | NamedKey::Backspace) if focus.is_some() => {
                self.words_focus(None);
                return false;
            }
            _ => return false,
        }
        self.dirty = true;
        true
    }

    fn words_focus(&mut self, to: Option<usize>) {
        if let Some(w) = self.words_mut() {
            w.focus = to;
        }
    }

    /// A click on a line of the screen: a hit opens, `More` and `Back` turn the page. False for a line that is none of these.
    pub(crate) fn words_click(&mut self, line: usize) -> bool {
        let Some(w) = self.words_ref() else { return false };
        match w.rows(self.clock_now()).get(line).map(|r| r.1) {
            Some(Row::Hit(i)) => self.words_open_hit(i),
            Some(Row::More) => self.words_more(),
            Some(Row::Back) => self.words_back(),
            Some(Row::Nothing) | None => return false,
        }
        true
    }

    /// The screen in the window's dump: what was asked, the hits by name and where the keys are.
    pub(crate) fn words_json(&self) -> Value {
        let Some(w) = self.words_ref() else { return Value::Null };
        let hits: Vec<Value> = w.hits.iter().map(|h| json!({"handle": h.handle, "program": h.program, "title": h.title, "folder": h.folder, "said": h.said, "open": h.session, "ssh_host": h.ssh_host})).collect();
        json!({"there": w.there, "asked": w.asked, "page": w.trail.len(), "matched": w.matched, "hits": hits, "next": w.next, "focus": w.focus, "pending": w.pending != 0, "cut": w.cut, "unindexed": w.index_state == IndexState::NotReady, "updating": w.index_state == IndexState::Updating, "index_state": w.index_state.as_str(), "unreadable": w.unreadable, "retry_scheduled": w.retry_at.is_some(), "failure": w.failure})
    }
}

#[cfg(test)]
#[path = "words_ui_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "words_ui_persist_tests.rs"]
mod persist_tests;

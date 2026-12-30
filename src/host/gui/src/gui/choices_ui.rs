//! The model and the effort of a live session in one window (`M25-P14b`). The owner asked for `/model` typed in the chat of any agent to open one window that changes the model and the effort,
//! the same for Claude, Codex and agy. This file is what the window knows: the host's answer to `session.choices` kept as a small state, what the pictures and the lines say about it, the keys, the
//! word typed with the command (`/model sonnet`), and the two calls to the host (`session.choices` and `session.choose`, both on a worker thread, so the window never stands still while the host waits
//! for a program). Nothing here reads a provider's files and the window asks the host nothing else. The pictures are `choices_cards.rs`; the text lines are the model, as on the sign-in screen
//! (the keys, the dump and the words the tests read), and they show alone when the window is too small for the pictures.

use serde_json::{json, Value};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::super::App;
use super::{AsyncJob, Step};

#[path = "choices_roles.rs"]
mod choices_roles;
pub(crate) use choices_roles::{Roles, WhoView, WHO};
#[path = "choices_next.rs"]
mod choices_next;
pub(crate) use choices_next::Next;

/// How many model cards one page shows (a program may offer more: the host keeps at most 64); the page follows the cursor.
pub(crate) const PAGE: usize = 12;

/// The name of Claude's orchestration, on its picture and typed after `/effort`.
pub(crate) const ULTRACODE: &str = "Ultracode";

/// How many seconds the window waits for a switch: the host may be waiting on a program for ten (`session/set_config_option`).
const CHOOSE_SECONDS: u64 = 14;

/// Which row of the window the keys are on. The first row is there only for an Orchestrator of agy: whose model and effort the two other rows show (`choices_roles.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum Group {
    Who,
    #[default]
    Model,
    Effort,
}

impl Group {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Group::Who => "who",
            Group::Model => "model",
            Group::Effort => "effort",
        }
    }
}

/// One model the program offers, with the efforts it takes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Offer {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) efforts: Vec<String>,
}

/// What the window holds for the open session: the host's last answer and where the keys are.
#[derive(Clone, Debug, Default)]
pub(crate) struct Choices {
    pub(crate) session: String,
    pub(crate) generation: i64,
    pub(crate) provider: String,
    pub(crate) ready: bool,
    pub(crate) busy: bool,
    /// The model and the effort it runs on now (empty: the program's own choice, or none).
    pub(crate) model: String,
    pub(crate) effort: String,
    pub(crate) models: Vec<Offer>,
    pub(crate) efforts: Vec<String>,
    /// Whether Claude's orchestration is on; none when the program does not offer it (`M31-P07y`). Its picture is the last of the efforts' row.
    pub(crate) ultra: Option<bool>,
    /// What was chosen while a turn runs, and is used when it ends (`choices_next.rs`).
    pub(crate) next: Next,
    /// The call on its way is the window's own, because the turn ended.
    pub(crate) follows: bool,
    /// A call to the host is on its way: nothing more is asked until it comes back.
    pub(crate) loading: bool,
    /// The highest request the window sent (an older answer is not taken); 0 before the first.
    pub(crate) latest: u64,
    /// What the last call changed, kept for the sentence that tells it.
    pub(crate) asked: Option<(Group, String)>,
    /// A word typed with the command (`/model sonnet`), applied once the lists are here.
    pub(crate) want: Option<(Group, String)>,
    /// One sentence under the pictures: what happened, or why nothing can be switched now.
    pub(crate) sentence: String,
    pub(crate) group: Group,
    pub(crate) model_at: usize,
    pub(crate) effort_at: usize,
    /// The two roles of an Orchestrator of agy (none for any other session), whose model and effort the rows show now (0 the session's own, 1 the planner's, 2 the executor's), and the cursor of that row.
    pub(crate) roles: Option<Roles>,
    pub(crate) who: usize,
    pub(crate) who_at: usize,
}

/// A model card as the window shows it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CardView {
    pub(crate) index: usize,
    pub(crate) name: String,
    pub(crate) current: bool,
    /// Chosen, and in use when the turn that runs has ended.
    pub(crate) next: bool,
    pub(crate) focused: bool,
    pub(crate) enabled: bool,
}

/// An effort as a picture of bars: `lit` of `of` are filled.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LevelView {
    pub(crate) index: usize,
    pub(crate) name: String,
    pub(crate) lit: u8,
    pub(crate) of: u8,
    pub(crate) current: bool,
    /// Chosen, and in use when the turn that runs has ended.
    pub(crate) next: bool,
    pub(crate) focused: bool,
    pub(crate) enabled: bool,
}

/// What the window draws: the cards of the page the cursor is on, the efforts, and which page of how many.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct View {
    pub(crate) whos: Vec<WhoView>,
    pub(crate) cards: Vec<CardView>,
    pub(crate) levels: Vec<LevelView>,
    pub(crate) page: (usize, usize),
}

/// How tall the pictures are, in lines of text: the label, two lines for each row of cards, then (when there are efforts) a label and the row of the pictures of the wizard's height.
pub(crate) const LABEL_LINES: usize = 1;
pub(crate) const CARD_ROW_LINES: usize = 2;
pub(crate) const TILE_LINES: usize = 6;
/// The row of three of an Orchestrator of agy: a card holds two lines (the name, and what it is on under it).
pub(crate) const WHO_ROW_LINES: usize = 3;

/// How many columns the cards of a page are in: a few models in one column, up to eight in two, more in three.
pub(crate) fn card_cols(n: usize) -> usize {
    match n {
        0..=3 => 1,
        4..=8 => 2,
        _ => 3,
    }
}

/// The words of a command typed in the chat, `/model` or `/effort` alone or with a word (`/model sonnet`). Any other text, a longer name (`/models`), or more than one line is not this command.
pub(crate) fn parse_slash(text: &str) -> Option<(Group, Option<String>)> {
    let text = text.trim();
    if text.contains('\n') {
        return None;
    }
    let (head, rest) = text.split_once(char::is_whitespace).map_or((text, ""), |(h, r)| (h, r.trim()));
    let group = match head {
        "/model" => Group::Model,
        "/effort" => Group::Effort,
        _ => return None,
    };
    Some((group, (!rest.is_empty()).then(|| rest.chars().take(80).collect())))
}

/// The sentence for a word the host answered with.
fn error_sentence(error: &str) -> String {
    match error {
        "busy" => "A turn is running or an approval waits. Try again when it is done.".into(),
        "stale_generation" => "The session was started again. Close this window and open it again.".into(),
        "option_unavailable" => "The program does not offer that.".into(),
        "session_exited" => "The session has ended.".into(),
        "session_disconnected" => "The session is not connected: reconnect it first.".into(),
        "unknown_session" => "The session is gone.".into(),
        "read_only" => "Another program has this conversation open: it is read only here.".into(),
        "host_timeout" | "host_unreachable" => "The host did not answer in time.".into(),
        other => format!("Not changed: {}.", lico_gui_primitives::words::clause(other)),
    }
}

impl Choices {
    /// The state for a session that is being asked about now: nothing is known until the host answers.
    pub(crate) fn asking(session: &str, generation: i64, provider: &str, group: Group, want: Option<(Group, String)>) -> Choices {
        Choices { session: session.into(), generation, provider: provider.into(), loading: true, group, want, sentence: "Asking the program...".into(), ..Choices::default() }
    }

    /// Takes the host's body (the answer to `session.choices`, which is also the answer to `session.choose`): the lists, what runs now, whether it can be switched.
    pub(crate) fn absorb(&mut self, reply: &Value) {
        let word = |v: &Value| v.as_str().map(str::to_string);
        self.generation = reply["generation"].as_i64().unwrap_or(self.generation);
        self.ready = reply["ready"] == json!(true);
        self.busy = reply["busy"] == json!(true);
        self.model = word(&reply["model"]).unwrap_or_default();
        self.effort = word(&reply["effort"]).unwrap_or_default();
        self.models = reply["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| {
                let id = word(&m["id"])?;
                let name = word(&m["name"]).filter(|n| !n.is_empty()).unwrap_or_else(|| id.clone());
                let efforts = m["efforts"].as_array().into_iter().flatten().filter_map(word).collect();
                Some(Offer { id, name, efforts })
            })
            .collect();
        self.efforts = reply["efforts"].as_array().into_iter().flatten().filter_map(word).take(8).collect();
        self.list_what_runs();
        self.ultra = reply["ultracode"].as_bool();
        self.next = Next::of(&reply["chosen_next"]);
        self.cursors();
        if self.group == Group::Effort && self.count(Group::Effort) == 0 {
            self.group = Group::Model;
        }
        self.roles_absorb(reply);
    }

    /// A session may run on a model by a name the program does not list (`claude-opus-5-6`, where Claude lists `opus`): it gets a card of its own after the others.
    fn list_what_runs(&mut self) {
        if !self.model.is_empty() && !self.models.is_empty() && self.current_offer().is_none() {
            let efforts = self.unlisted().to_vec();
            self.models.push(Offer { id: self.model.clone(), name: self.model.clone(), efforts });
        }
    }

    /// The efforts of a model that is not in the list, or that nobody named, as the host sees it (`lico_offered::check`): with Claude those of the first model, with the others every effort there is.
    fn unlisted(&self) -> &[String] {
        if self.provider == "claude" { self.models.first().map_or(&[], |first| &first.efforts) } else { &self.efforts }
    }

    /// The offer of the model that runs now.
    pub(crate) fn current_offer(&self) -> Option<&Offer> {
        self.models.iter().find(|m| m.id == self.model)
    }

    /// The name to show for a model id (the id itself when the lists do not have it).
    pub(crate) fn name_of(&self, id: &str) -> String {
        self.models.iter().find(|m| m.id == id).map_or_else(|| id.to_string(), |m| m.name.clone())
    }

    /// The offer of the model an effort is for: the one that waits for the end of the turn, else the one that runs now.
    fn offer_to_come(&self) -> Option<&Offer> {
        self.next_shown().0.map_or_else(|| self.current_offer(), |id| self.models.iter().find(|m| m.id == id))
    }

    /// Whether that model takes effort `name`.
    pub(crate) fn takes(&self, name: &str) -> bool {
        self.offer_to_come().map_or_else(|| self.unlisted(), |m| &m.efforts).iter().any(|e| e == name)
    }

    /// Whether anything can be chosen now: while a turn runs too, for the time after it.
    pub(crate) fn live(&self) -> bool {
        self.ready
    }

    /// The first card of the page the cursor is on.
    pub(crate) fn first_card(&self) -> usize {
        self.model_at / PAGE * PAGE
    }

    /// The cards and the efforts as the window draws them.
    pub(crate) fn view(&self) -> View {
        let live = self.live();
        let first = self.first_card();
        let (next_model, next_effort) = self.next_shown();
        let cards = self
            .models
            .iter()
            .enumerate()
            .skip(first)
            .take(PAGE)
            .map(|(i, m)| CardView { index: i, name: m.name.clone(), current: m.id == self.model, next: next_model.as_ref() == Some(&m.id), focused: self.group == Group::Model && i == self.model_at, enabled: live })
            .collect();
        let of = self.efforts.len().min(8) as u8;
        let levels = self
            .efforts
            .iter()
            .enumerate()
            .take(8)
            .map(|(i, e)| LevelView { index: i, name: e.clone(), lit: i as u8 + 1, of, current: *e == self.effort, next: next_effort.as_ref() == Some(e), focused: self.group == Group::Effort && i == self.effort_at, enabled: live && self.takes(e) })
            .chain(self.ultra.map(|on| LevelView { index: self.efforts.len(), name: ULTRACODE.into(), lit: of.max(1), of: of.max(1), current: on, next: self.who == 0 && self.next.ultra.is_some(), focused: self.group == Group::Effort && self.effort_at == self.efforts.len(), enabled: live }))
            .collect();
        View { whos: self.whos(), cards, levels, page: (first / PAGE + 1, self.models.len().div_ceil(PAGE).max(1)) }
    }

    /// Moves the cursor of the row the keys are on by `by` places (clamped at the ends, no wrap: a pick must be deliberate).
    pub(crate) fn step(&mut self, by: isize) {
        let n = self.count(self.group);
        let at = match self.group {
            Group::Who => &mut self.who_at,
            Group::Model => &mut self.model_at,
            Group::Effort => &mut self.effort_at,
        };
        if n > 0 {
            *at = (*at as isize + by).clamp(0, n as isize - 1) as usize;
        }
    }

    /// How many places the row has (the efforts are at most eight pictures, and one for the orchestration).
    pub(crate) fn count(&self, group: Group) -> usize {
        match group {
            Group::Who => self.roles.as_ref().map_or(0, |_| WHO.len()),
            Group::Model => self.models.len(),
            Group::Effort => self.efforts.len().min(8) + usize::from(self.ultra.is_some()),
        }
    }

    /// The next row that has anything in it (after the last, the first again).
    pub(crate) fn switch_group(&mut self) {
        let order = [Group::Who, Group::Model, Group::Effort];
        let at = order.iter().position(|g| *g == self.group).unwrap_or(1);
        if let Some(next) = (1..order.len()).map(|k| order[(at + k) % order.len()]).find(|g| self.count(*g) > 0) {
            self.group = next;
        }
    }

    /// The sentence that says why nothing can be switched, or none when something can.
    pub(crate) fn why_not(&self) -> Option<&'static str> {
        if !self.ready {
            Some("The program has not said what it offers yet. Try again in a moment.")
        } else if self.models.is_empty() {
            Some("This program offers nothing to switch.")
        } else {
            None
        }
    }

    /// How many lines the band of the window has: the text of the cards and the efforts, or the room the pictures need, whichever is more (the pictures are painted over the first of the lines).
    pub(crate) fn band_lines(&self) -> usize {
        let v = self.view();
        let rows = v.cards.len().div_ceil(card_cols(v.cards.len()));
        let pictures = WHO_ROW_LINES * usize::from(!v.whos.is_empty()) + LABEL_LINES + CARD_ROW_LINES * rows + if v.levels.is_empty() { 0 } else { LABEL_LINES + TILE_LINES };
        pictures.max(self.lines().len())
    }

    /// The lines of the window as text: what runs now, each model with its number, each effort with its number, then the sentence. (The model of the keys, the dump and the tests; under the
    /// pictures when there are pictures.) A model or an effort that is the one the keys are on starts with `>`, the one that runs now ends with `(now)`, the one
    /// that is used when the turn has ended with `(next)`.
    pub(crate) fn lines(&self) -> Vec<String> {
        let v = self.view();
        let mut out: Vec<String> = v.whos.iter().map(|w| format!("{} {}  {}: {}{}", if w.focused { ">" } else { " " }, w.index + 1, w.name, w.on, if w.shown { "  (shown)" } else { "" })).collect();
        let mark = |now: bool, next: bool| if now { "  (now)" } else if next { "  (next)" } else { "" };
        let shown = |s: &str| if s.is_empty() { "the program's own choice".to_string() } else { s.to_string() };
        out.push(format!("Model: {}", self.role_text().unwrap_or_else(|| if self.model.is_empty() { shown("") } else { self.name_of(&self.model) })));
        for c in &v.cards {
            out.push(format!("{} {}  {}{}", if c.focused { ">" } else { " " }, c.index + 1, c.name, mark(c.current, c.next)));
        }
        if v.page.1 > 1 {
            out.push(format!("  page {} of {}", v.page.0, v.page.1));
        }
        if !v.levels.is_empty() {
            out.push(format!("Effort: {}", if self.effort.is_empty() { "none chosen".to_string() } else { self.effort.clone() }));
            for l in &v.levels {
                out.push(format!("{} {}  {}{}{}", if l.focused { ">" } else { " " }, l.index + 1, l.name, match (l.name == ULTRACODE, l.current) {
                    (true, on) if l.next => if on { "  (on, next: off)" } else { "  (next: on)" },
                    (true, true) => "  (on)",
                    (_, now) => mark(now, l.next),
                }, if l.enabled || !self.live() { "" } else { "  (this model does not take it)" }));
            }
        }
        out
    }
}

impl App {
    /// Why the window of the model and the effort cannot open now, or none: a session of Claude, Codex or agy that has not ended must be open.
    pub(crate) fn choices_reason(&self) -> Option<&'static str> {
        match self.selected_row() {
            None => Some("no session is open"),
            Some(r) if !matches!(r.provider.as_str(), "claude" | "codex" | "agy") => Some("only a Claude, Codex or agy session has a model to switch"),
            Some(r) if r.state == "exited" => Some("the session has ended"),
            Some(_) => None,
        }
    }

    /// Opens the window for the open session on row `group`, and asks the host what it offers. `word` is what was typed after the command (`/model sonnet`). A session that cannot be switched
    /// (a terminal, a local model, an ended session) opens nothing and says why on the line at the bottom.
    pub(crate) fn choices_open(&mut self, group: Group, word: Option<String>) {
        if let Some(reason) = self.choices_reason() {
            self.ui.flash = Some(format!("Model and effort: {reason}."));
            self.dirty = true;
            return;
        }
        let Some((session, generation, provider)) = self.selected_row().map(|r| (r.session.clone(), r.generation, r.provider.clone())) else { return };
        self.panel_open(Step::Choices);
        let want = word.map(|w| (group, w));
        if let Some(p) = self.ui.panel.as_mut() {
            p.choices = Some(Choices::asking(&session, generation, &provider, group, want));
        }
        self.choices_call(json!({"op": "session.choices", "session": session}), 8, None);
    }

    /// One call to the host for the open window: the reply comes back as `AsyncJob::Choices`.
    fn choices_call(&mut self, request: Value, seconds: u64, asked: Option<(Group, String)>) {
        if let Some(c) = self.ui.panel.as_mut().and_then(|p| p.choices.as_mut()) {
            c.loading = true;
            c.asked = asked;
        }
        let has_proxy = self.ui.proxy.is_some();
        let req_id = self.spawn_host_call(request, seconds, |req_id| AsyncJob::Choices { req_id });
        if has_proxy {
            if let Some(c) = self.ui.panel.as_mut().and_then(|p| p.choices.as_mut()) {
                c.latest = req_id; // the answer of an older request is not taken
            }
        }
    }

    /// The host's answer: the lists (or the sentence for what went wrong), then the word typed with the command, once.
    pub(crate) fn on_choices_async(&mut self, req_id: u64, reply: Value) {
        let Some(c) = self.ui.panel.as_mut().filter(|p| p.step == Step::Choices).and_then(|p| p.choices.as_mut()) else { return };
        if c.latest != 0 && c.latest != req_id {
            return;
        }
        let (asked, follows) = (c.asked.take(), std::mem::take(&mut c.follows));
        c.loading = false;
        if follows && reply["ok"] == json!(1) {
            c.followed(&reply);
        } else if reply["ok"] == json!(1) {
            c.absorb(&reply);
            c.sentence = match (&asked, c.why_not()) {
                (Some((group, name)), _) => c.picked_sentence(*group, name),
                (None, Some(why)) => why.to_string(),
                (None, None) if c.models.iter().all(|m| m.efforts.is_empty()) && !c.efforts.is_empty() => "This program has no effort to switch.".into(),
                (None, None) => c.turn_sentence(),
            };
        } else {
            c.busy &= !follows; // the window's own question is not asked again and again
            c.sentence = error_sentence(reply["error"].as_str().unwrap_or("unknown"));
        }
        let ok = reply["ok"] == json!(1);
        let word = if ok && asked.is_none() { c.want.take() } else { None };
        if ok && asked.is_some() {
            self.send("{\"op\":\"status\"}"); // the header names the model and the effort: ask for it again
        }
        if let Some((group, w)) = word {
            self.choices_word(group, &w);
        }
        self.dirty = true;
    }

    /// `/model sonnet`: the model (or the effort) of that name or id when the program offers it; otherwise the window stays open with a sentence.
    fn choices_word(&mut self, group: Group, word: &str) {
        let Some(c) = self.ui.panel.as_mut().and_then(|p| p.choices.as_mut()) else { return };
        let same = |a: &str| a.eq_ignore_ascii_case(word);
        let at = match group {
            Group::Who => None,
            Group::Model => c.models.iter().position(|m| same(&m.id) || same(&m.name)),
            Group::Effort if same(ULTRACODE) && c.ultra.is_some() => Some(c.efforts.len()),
            Group::Effort => c.efforts.iter().position(|e| same(e)),
        };
        let Some(at) = at else {
            c.sentence = format!("The program does not offer \"{word}\" as {}.", if group == Group::Model { "a model" } else { "an effort" });
            return;
        };
        c.group = group;
        match group {
            Group::Who => {}
            Group::Model => c.model_at = at,
            Group::Effort => c.effort_at = at,
        }
        if at == c.efforts.len() && c.ultra_to_come() == Some(true) && group == Group::Effort {
            c.sentence = format!("{ULTRACODE} is on already. Enter turns it off."); // the word asks for it, a second one does not take it away
            return;
        }
        self.choices_pick();
    }

    /// Switches to what the keys are on (the Enter key, a number, or a click).
    pub(crate) fn choices_pick(&mut self) {
        let Some(c) = self.ui.panel.as_mut().and_then(|p| p.choices.as_mut()) else { return };
        if c.loading {
            return;
        }
        if c.group == Group::Who {
            c.show(c.who_at); // whose model the rows show: nothing is asked of the host
            (c.group, c.sentence) = (Group::Model, String::new());
            return;
        }
        if let Some(why) = c.why_not() {
            c.sentence = why.into();
            return;
        }
        let (session, generation) = (c.session.clone(), c.generation);
        let (key, value, name) = match c.group {
            Group::Who => return,
            Group::Model => match c.models.get(c.model_at) {
                Some(m) if m.id == c.model && !c.waits_in(Group::Model) => {
                    c.sentence = format!("Already on {}.", m.name);
                    return;
                }
                Some(m) => ("model", m.id.clone(), m.id.clone()),
                None => return,
            },
            Group::Effort => match c.efforts.get(c.effort_at) {
                Some(e) if *e == c.effort && !c.waits_in(Group::Effort) && c.offer_to_come() == c.current_offer() => {
                    c.sentence = format!("Effort is already {e}.");
                    return;
                }
                Some(e) if !c.takes(e) => {
                    c.sentence = format!("{} does not take the effort {e}.", c.offer_to_come().map_or("This model".to_string(), |m| m.name.clone()));
                    return;
                }
                Some(e) => ("effort", e.clone(), e.clone()),
                None if c.ultra.is_some() => ("ultracode", String::new(), ULTRACODE.to_string()),
                None => return,
            },
        };
        let group = c.group;
        let turned = c.ultra_to_come().map(|on| json!(!on)).filter(|_| key == "ultracode");
        let (key, value) = c.role_asked(group, &value).unwrap_or((key, value)); // a role is asked for by its own name, as one value of a model and a level
        let mut request = json!({"op": "session.choose", "session": session, "generation": generation});
        request[key] = turned.unwrap_or(json!(value));
        self.choices_call(request, CHOOSE_SECONDS, Some((group, name)));
    }

    /// A click on card `i` or on effort `i`: the same as moving the keys there and pressing Enter.
    pub(crate) fn choices_click_at(&mut self, group: Group, i: usize) {
        let Some(c) = self.ui.panel.as_mut().filter(|p| p.step == Step::Choices).and_then(|p| p.choices.as_mut()) else { return };
        c.group = group;
        match group {
            Group::Who => c.who_at = i.min(WHO.len() - 1),
            Group::Model => c.model_at = i.min(c.models.len().saturating_sub(1)),
            Group::Effort => c.effort_at = i.min(c.count(Group::Effort).saturating_sub(1)),
        }
        self.choices_pick();
        self.dirty = true;
    }

    /// A key while the window is open: Tab switches the row, the arrows move, Enter or a number (1 to 9) switches. Esc is the panel's own (it closes the window); any other key is not taken.
    pub(crate) fn choices_key(&mut self, event: &KeyEvent) -> bool {
        let Some(c) = self.ui.panel.as_ref().filter(|p| p.step == Step::Choices).and_then(|p| p.choices.as_ref()) else { return false };
        if self.ui.mods.control_key() || self.ui.mods.alt_key() {
            return false;
        }
        let cols = if c.group == Group::Model { card_cols(c.view().cards.len()) as isize } else { 1 };
        let digit = match &event.logical_key {
            Key::Character(t) => t.chars().next().and_then(|ch| ch.to_digit(10)).filter(|d| *d >= 1).map(|d| d as usize - 1),
            _ => None,
        };
        match (&event.logical_key, digit) {
            (Key::Named(NamedKey::Enter), _) | (_, Some(_)) if event.repeat => {}
            (Key::Named(NamedKey::Enter), _) => self.choices_pick(),
            (_, Some(i)) => {
                let group = c.group;
                if i < c.count(group) {
                    self.choices_click_at(group, i); // a number the row does not have is not a pick (a click's clamp is for a click)
                }
            }
            (Key::Named(NamedKey::Tab), _) => {
                if let Some(c) = self.ui.panel.as_mut().and_then(|p| p.choices.as_mut()) {
                    c.switch_group();
                }
            }
            (Key::Named(NamedKey::ArrowLeft), _) => self.choices_step(-1),
            (Key::Named(NamedKey::ArrowRight), _) => self.choices_step(1),
            (Key::Named(NamedKey::ArrowUp), _) => self.choices_step(-cols),
            (Key::Named(NamedKey::ArrowDown), _) => self.choices_step(cols),
            _ => return false,
        }
        self.dirty = true;
        true
    }

    fn choices_step(&mut self, by: isize) {
        if let Some(c) = self.ui.panel.as_mut().and_then(|p| p.choices.as_mut()) {
            c.step(by);
        }
    }

    /// The title and the lines of the window: the text of the cards and the efforts (padded with blank lines to the room the pictures need), the sentence, and the keys.
    pub(crate) fn choices_view(&self, p: &super::Panel) -> (String, Vec<String>) {
        let Some(c) = p.choices.as_ref() else { return ("Model and effort".into(), Vec::new()) };
        let mut lines = c.lines();
        while lines.len() < c.band_lines() {
            lines.push(" ".into()); // blank lines (an empty one has no height) for the pictures
        }
        if !c.sentence.is_empty() {
            lines.push(c.sentence.clone());
        }
        lines.push(format!("Tab  the {} row   Arrows  move   Enter or 1 to 9  switch", if c.roles.is_some() { "next" } else { "other" }));
        (format!("Model and effort: {}", c.provider), lines)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/choices_ui_tests.rs"]
mod tests;

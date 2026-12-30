//! `M25-P19b`: a conversation goes on in a new session of another program, from the window (the host's side is `session.continue`, `ipc/continued.rs`). The person chooses `Continue in...` in the
//! Session menu or on the right-click menu of a Chats card; a screen of two pictures (the other two of Claude, agy and Codex, the size of the New session pictures) asks which program; a click, Enter
//! or Space on one sends the request and shows the new session, whose strip then says `Reading...` until the host has written what it saw (`[continued yes]` or `[continued no]` in the new session's
//! record): `Continued` or `Not read`. `Send again` (a line of the Session menu) sends the same to the same new session with a new file and a new code. Both words are what the host saw, never "understood".
//! A card of Chats whose conversation is not open in Lico (it began outside, `M25-P20`) is continued the same way, from the program's own files: the request names the program and the program's
//! number of the conversation (and its account) and the host reads them; such a continuation cannot be sent again. Nothing here reads a program's files and the window asks the host nothing but
//! `session.continue`; what was made is kept in memory only, so a window that is closed forgets which sessions were continuations.

use serde_json::{json, Value};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::panel::{Panel, Step};
use super::App;

/// The programs a conversation can go on in, in the order of the New session pictures.
pub(crate) const PROGRAMS: [&str; 3] = ["claude", "agy", "codex"];
/// The blank lines the screen keeps for the pictures (the window paints them over these); the same room as the New session screen.
pub(crate) const TILE_LINES: usize = 6;
/// How long the window waits for the host to read the record and make the session (a long record is read in pages).
const CALL_SECONDS: u64 = 30;
/// How long the strip says `Reading...` when no verdict comes (the host waits fifteen minutes for a first answer, and writes nothing when the turn fails).
const WAIT_SECONDS: u64 = 16 * 60;
/// The reasons that are the bottom line's, as the owner confirmed them (card OD-171).
pub(crate) const ONLY: &str = "only a Claude, Codex or agy session can be continued";
pub(crate) const NOTHING: &str = "this session has nothing recorded yet";
const NOT_READ: &str = "only a continuation that was not read can be sent again";
const OUTSIDE_AGAIN: &str = "a conversation from outside Lico is continued again from its card";
/// Why a conversation that is on another machine is not continued from here: its record is not where this host can read it.
pub(crate) const ELSEWHERE: &str = "a conversation on another machine cannot be read here";

/// What the screen of pictures holds: the session being continued, its program and the picture the keys are on.
#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub from: String,
    pub provider: String,
    pub focus: usize,
    /// The conversation, when it began outside Lico and the host reads the program's own files for it (`from` is then the program's own number of it).
    pub outside: Option<Outside>,
}

/// A conversation of a Chats card that is not open in Lico: what the host needs to find the program's own record of it. The name and the folder of the new session are the host's to take from
/// that record (the folder only when it is still there), so the window sends neither.
#[derive(Clone, Debug, PartialEq)]
pub struct Outside {
    pub program: String,
    pub id: String,
    pub account: Option<String>,
}

/// One continuation this window asked for: the new session, the old one, the program it is in, when it was asked and what the host saw (`Some(true)` read, `Some(false)` not read).
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    pub new: String,
    pub from: String,
    pub kind: &'static str,
    pub at: u64,
    pub verdict: Option<bool>,
    /// It was made from a conversation of the program's own files: there is no session of Lico to send again from.
    pub outside: bool,
}

/// The pictures offered for a conversation in `provider`: the other two programs.
pub(crate) fn others(provider: &str) -> Vec<&'static str> {
    PROGRAMS.iter().copied().filter(|k| *k != provider).collect()
}

fn word(kind: &str) -> &'static str {
    match kind {
        "agy" => "agy",
        "codex" => "Codex",
        _ => "Claude",
    }
}

/// Why a session of `provider` cannot be continued, if it cannot.
pub(crate) fn reason_of(provider: &str) -> Option<&'static str> {
    (!PROGRAMS.contains(&provider)).then_some(ONLY)
}

/// What the host's refusal says in the bottom line's words.
pub(crate) fn refusal(code: &str) -> String {
    match code {
        "no_conversation_yet" => NOTHING.into(),
        "option_unavailable" => ONLY.into(),
        "unknown_session" => "the session is gone".into(),
        "session_exited" | "session_disconnected" => "the new session has ended".into(),
        "busy" => "the host is busy with other continuations; try again".into(),
        "record_not_found" => "the record of this conversation is gone".into(),
        "record_ambiguous" => "more than one record has this number".into(),
        "record_unreadable" => "the record of this conversation cannot be read".into(),
        "too_large" => "the record of this conversation is too large to read".into(),
        "unknown_record_version" => "this conversation was written by a version of the program that Lico has not been tried with".into(),
        "record_compressed" => "the record of this conversation is compressed in a way Lico does not decode".into(),
        "unknown_account" => "the account of this conversation is gone".into(),
        "host_unreachable" | "host_timeout" => "the host did not answer in time".into(),
        other => lico_gui_primitives::words::clause(other),
    }
}

/// What a key does on the screen of pictures (`focus` is the picture the keys are on, `count` how many there are).
#[derive(Debug, PartialEq)]
pub(crate) enum Press {
    Move(usize),
    Pick(usize),
    /// Taken and does nothing: a held key is not a second press, and a digit with no picture is not an answer.
    Held,
    /// Not this screen's (Esc is the panel's own).
    Other,
}

pub(crate) fn press_of(key: &Key, repeat: bool, focus: usize, count: usize) -> Press {
    match key {
        Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowUp) => Press::Move(focus.saturating_sub(1)),
        Key::Named(NamedKey::ArrowRight | NamedKey::ArrowDown) => Press::Move((focus + 1).min(count.saturating_sub(1))),
        Key::Named(NamedKey::Tab) => Press::Move((focus + 1) % count.max(1)),
        Key::Named(NamedKey::Enter | NamedKey::Space) if repeat => Press::Held,
        Key::Named(NamedKey::Enter | NamedKey::Space) => Press::Pick(focus),
        Key::Character(t) => match t.chars().next().and_then(|ch| ch.to_digit(10)).filter(|d| *d >= 1) {
            Some(d) if !repeat && (d as usize) <= count => Press::Pick(d as usize - 1),
            Some(_) => Press::Held,
            None => Press::Other,
        },
        _ => Press::Other,
    }
}

/// What the strip says of a continuation: `Reading...` until the host has written its line (and for no longer than the host waits), then `Continued` or `Not read`.
pub(crate) fn sentence(made: &Made, now: u64) -> Option<&'static str> {
    match made.verdict {
        Some(true) => Some("Continued"),
        Some(false) => Some("Not read"),
        None if now.saturating_sub(made.at) < WAIT_SECONDS => Some("Reading..."),
        None => None,
    }
}

impl App {
    fn made_here(&self) -> Option<&Made> {
        self.ui.continued.iter().find(|m| m.new == self.session)
    }

    /// Why a conversation of session `id` cannot be continued (a session the window does not list has nothing of Lico's recorded).
    pub(crate) fn continue_reason_for(&self, id: &str) -> Option<&'static str> {
        match self.ui.rows.iter().find(|r| r.session == id) {
            Some(r) => reason_of(&r.provider),
            None => Some(NOTHING),
        }
    }

    /// Why the open session cannot be continued (the menu greys the line with this), if it cannot.
    pub(crate) fn continue_reason(&self) -> Option<&'static str> {
        match self.selected_row() {
            None => Some("no session is open"),
            Some(r) => reason_of(&r.provider),
        }
    }

    /// Why the open session cannot be sent again, if it cannot: it is a continuation and the host saw no code.
    pub(crate) fn again_reason(&self) -> Option<&'static str> {
        match self.made_here() {
            Some(m) if m.outside => Some(OUTSIDE_AGAIN),
            Some(m) if m.verdict == Some(false) => None,
            _ => Some(NOT_READ),
        }
    }

    /// The menu line and the card's line: the screen of pictures opens for the open session, or the bottom line says why not.
    pub(crate) fn continue_ask(&mut self) {
        let id = self.session.clone();
        self.continue_open(&id);
    }

    /// The screen of pictures for session `id` (a card of Chats names the session it is open in; none when it is not open).
    pub(crate) fn continue_open(&mut self, id: &str) {
        if let Some(reason) = self.continue_reason_for(id) {
            self.ui.flash = Some(format!("Continue in: {reason}"));
            self.dirty = true;
            return;
        }
        let provider = self.ui.rows.iter().find(|r| r.session == id).map(|r| r.provider.clone()).unwrap_or_default();
        self.panel_open(Step::Continue);
        if let Some(p) = self.ui.panel.as_mut() {
            p.cont = Some(Pick { from: id.to_string(), provider, focus: 0, outside: None });
        }
    }

    /// The screen of pictures for a conversation of a Chats card that is not open in Lico, or the bottom line says why it cannot be continued.
    pub(crate) fn continue_open_outside(&mut self, conversation: Result<Outside, &'static str>) {
        match conversation {
            Err(reason) => {
                self.ui.flash = Some(format!("Continue in: {reason}"));
                self.dirty = true;
            }
            Ok(outside) => {
                self.panel_open(Step::Continue);
                if let Some(p) = self.ui.panel.as_mut() {
                    p.cont = Some(Pick { from: outside.id.clone(), provider: outside.program.clone(), focus: 0, outside: Some(outside) });
                }
            }
        }
    }

    /// The pictures of the screen, as the wizard's icons are: the program, whether the keys are on it and whether the pointer is. None when the screen is not open.
    pub(crate) fn continue_tile_set(&self) -> Option<Vec<(&'static str, bool, bool)>> {
        let c = self.ui.panel.as_ref().filter(|p| p.step == Step::Continue)?.cont.as_ref()?;
        let hover = self.ui.toolbar_geom.tile_hover;
        Some(others(&c.provider).into_iter().enumerate().map(|(i, k)| (k, c.focus == i, hover == Some(i))).collect())
    }

    /// The title and the lines of the screen: blank lines for the pictures, the name of the one the keys are on, and the keys.
    pub(crate) fn continue_view(&self, p: &Panel) -> (String, Vec<String>) {
        let Some(c) = p.cont.as_ref() else { return ("Continue in".into(), Vec::new()) };
        let mut lines = vec![" ".to_string(); TILE_LINES];
        lines.push(others(&c.provider).get(c.focus).map_or(String::new(), |k| word(k).to_string()));
        lines.push("Arrows  move   Enter  continue here".into());
        ("Continue in".into(), lines)
    }

    /// A click, Enter or Space on picture `i`: the request is sent. False when the screen is not open (the wizard's pictures are another screen).
    pub(crate) fn continue_touch(&mut self, i: usize) -> bool {
        let Some(c) = self.ui.panel.as_ref().filter(|p| p.step == Step::Continue).and_then(|p| p.cont.clone()) else { return false };
        if let Some(kind) = others(&c.provider).get(i).copied() {
            self.continue_go(&c.from, kind, None, c.outside.as_ref());
        }
        true
    }

    /// The keys of the screen: the arrows and Tab move between the two pictures, Enter, Space or 1 and 2 continue in one; Esc is the panel's own.
    pub(crate) fn continue_key(&mut self, event: &KeyEvent) -> bool {
        let Some(c) = self.ui.panel.as_ref().filter(|p| p.step == Step::Continue).and_then(|p| p.cont.as_ref()) else { return false };
        if self.ui.mods.control_key() || self.ui.mods.alt_key() {
            return false;
        }
        match press_of(&event.logical_key, event.repeat, c.focus, others(&c.provider).len()) {
            Press::Move(to) => {
                if let Some(c) = self.ui.panel.as_mut().and_then(|p| p.cont.as_mut()) {
                    c.focus = to;
                }
            }
            Press::Pick(i) => {
                self.continue_touch(i);
            }
            Press::Held => {}
            Press::Other => return false,
        }
        self.dirty = true;
        true
    }

    /// The Session menu's `Send again`: the same request to the same new session, with a new file and a new code, in the program it is in.
    pub(crate) fn continue_again(&mut self) {
        if let Some(reason) = self.again_reason() {
            self.ui.flash = Some(format!("Send again: {reason}"));
            self.dirty = true;
            return;
        }
        if let Some(m) = self.made_here().cloned() {
            self.continue_go(&m.from, m.kind, Some(&m.new), None);
        }
    }

    /// Asks the host asynchronously, closing the panel immediately and guarding against duplicate submissions.
    fn continue_go(&mut self, from: &str, kind: &'static str, again: Option<&str>, outside: Option<&Outside>) {
        self.panel_close();
        if !self.ui.inflight.cont.insert(from.to_string()) {
            self.ui.flash = Some("Continue in: already in progress.".into());
            self.dirty = true;
            return;
        }
        let mut request = json!({"op": "session.continue", "session": from, "kind": kind});
        if let Some(o) = outside {
            request = json!({"op": "session.continue", "conversation": {"program": o.program, "id": o.id}, "kind": kind});
            if let Some(account) = &o.account {
                request["conversation"]["account"] = json!(account);
            }
        }
        if let Some(new) = again {
            request["again"] = json!(new);
        }
        self.ui.flash = Some("Continuing conversation...".into());
        self.dirty = true;
        let (from_owned, is_outside) = (from.to_string(), outside.is_some());
        let _ = self.spawn_host_call(request, CALL_SECONDS, move |_| super::jobs::AsyncJob::SessionContinue { from: from_owned, kind, outside: is_outside });
    }

    pub(crate) fn on_continue_done(&mut self, from: String, kind: &'static str, outside: bool, reply: Value) {
        self.ui.inflight.cont.remove(&from);
        self.continue_done(&from, kind, reply, outside);
    }

    fn continue_done(&mut self, from: &str, kind: &'static str, reply: Value, outside: bool) {
        self.panel_close();
        self.dirty = true;
        if reply["ok"] != json!(1) {
            self.ui.flash = Some(format!("Continue in: {}", refusal(reply["error"].as_str().unwrap_or("unknown"))));
            return;
        }
        if self.ui.flash.as_deref() == Some("Continuing conversation...") {
            self.ui.flash = None;
        }
        let new = reply["session"].as_str().unwrap_or("").to_string();
        let made = Made { new: new.clone(), from: from.to_string(), kind, at: self.clock_now(), verdict: None, outside };
        match self.ui.continued.iter_mut().find(|m| m.new == new) {
            Some(m) => *m = made,
            None => self.ui.continued.push(made),
        }
        self.send("{\"op\":\"status\"}");
        if self.session != new {
            (self.ui.scroll, self.ui.scroll_cut) = (0, 0);
            self.show(&new, None);
        }
    }

    /// A line of the open session came in (`push_line`): what the host wrote about a continuation is what the strip then says.
    pub(crate) fn continue_note(&mut self, text: &str) {
        let yes = match text {
            "[continued yes]" => true,
            "[continued no]" => false,
            _ => return,
        };
        let id = self.session.clone();
        if let Some(m) = self.ui.continued.iter_mut().find(|m| m.new == id) {
            m.verdict = Some(yes);
            self.dirty = true;
        }
    }

    /// What the strip says of the open session as a continuation, if it is one.
    pub(crate) fn continue_words(&self) -> Option<String> {
        let ended = self.selected_row().map_or(true, |r| r.state == "exited" || r.state == "disconnected");
        self.made_here().filter(|m| m.verdict.is_some() || !ended).and_then(|m| sentence(m, self.clock_now())).map(String::from)
    }

    /// The screen and what was made, in the window's dump.
    pub(crate) fn continue_json(&self) -> Value {
        let screen = self.ui.panel.as_ref().filter(|p| p.step == Step::Continue).and_then(|p| p.cont.as_ref()).map_or(Value::Null, |c| {
            let tiles: Vec<Value> = others(&c.provider).iter().enumerate().map(|(i, k)| json!({"provider": k, "word": word(k), "focus": c.focus == i, "rect": self.ui.toolbar_geom.tiles.get(i)})).collect();
            json!({"from": c.from, "tiles": tiles})
        });
        let made: Vec<Value> = self.ui.continued.iter().map(|m| json!({"new": m.new, "from": m.from, "kind": m.kind, "verdict": m.verdict.map(|v| if v { "yes" } else { "no" }), "says": sentence(m, self.clock_now())})).collect();
        json!({"screen": screen, "made": made, "says": self.continue_words()})
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/continue_ui_tests.rs"]
mod tests;

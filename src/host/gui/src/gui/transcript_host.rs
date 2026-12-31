//! Thin host adapter connecting `lico_gui_transcript` pure models to `App`, `lico_host`, and `winit`.

use std::sync::mpsc::Sender;
use std::sync::OnceLock;
use std::time::Duration;

use serde_json::Value;

use super::block_fold::{apply as apply_block_fold, foldable, Entry, MAX_FOLDED};
use super::call_link::names_a_call;
use super::ui::filelink::filetitle;
use super::long_line;
use super::blocks::{block_span, gutter_px, kind_of, Kind};
use super::tool_fold::{apply as apply_tool_fold, card_head_seq_for_raw, MAX_EXPANDED};
use super::transcript::{compute_visible_transcript_with, filter_chat_only, is_user_prompt, starts_new_card};
use super::App;
use lico_gui_transcript::marks;

/// Host bridge for `lico_gui_transcript`: strips `[call done]` markers via `lico_host` and wakes `Ev::Fast`.
pub(crate) struct GuiTranscriptHost;

impl lico_gui_transcript::TranscriptHost for GuiTranscriptHost {
    fn strip_call_done_display_line(&self, line: &str) -> Option<String> {
        lico_host::call_room::strip_call_done_display_line(line)
    }

    fn request_fast_times(&self) {
        wake();
    }
}

/// What a frame that shows lines whose times are not known sends to, so that the loop asks for them at once (`M25-P33`): set by `spawn_fast`, nothing before it and in the tests.
static WAKE: OnceLock<Sender<()>> = OnceLock::new();
/// How long after the first frame the request is made: the frames of one scroll are taken together.
const FAST_DELAY: Duration = Duration::from_millis(30);

fn wake() {
    if let Some(tx) = WAKE.get() {
        let _ = tx.send(());
    }
}

/// Starts the thread that turns the wakes of the frames into one `Ev::Fast` each (about 30 ms after the first of them). It waits on a channel, so a window with nothing to ask for has no wakeup of its own.
pub(super) fn spawn_fast(proxy: winit::event_loop::EventLoopProxy<super::Ev>) {
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    if WAKE.set(tx).is_err() {
        return;
    }
    std::thread::spawn(move || {
        while rx.recv().is_ok() {
            std::thread::sleep(FAST_DELAY);
            while rx.try_recv().is_ok() {}
            if proxy.send_event(super::Ev::Fast).is_err() {
                break;
            }
        }
    });
}

/// A line of the person or of another session, or the end of a turn: what is under it is of the turn that runs.
fn turn_begins(text: &str) -> bool {
    is_user_prompt(text) || text == "[peer turn started]" || text == "[turn completed]"
}

impl App {
    pub(crate) fn toggle_show_events(&mut self) {
        self.ui.show_events = !self.ui.show_events;
        self.ui.sel = None; // a line marked among the events would stay marked where nobody sees it, and take the next Esc
        self.ui.tx_sel = None;
        self.ui.tx_drag_anchor = None;
        self.ui.composed = None;
        let says = if self.ui.show_events { "Click the lit bubble at the top right to hide the internal events." } else { "Internal events: hidden." };
        self.ui.flash = Some(says.into());
        self.dirty = true;
    }

    pub(crate) fn toggle_chat_verbosity(&mut self) {
        let next = !self.ui.chat_detail;
        let word = if next { "detail" } else { "chat" };
        let reply = self.host_call(serde_json::json!({"op": "settings.set", "chat_verbosity": word}));
        let ok = reply["ok"] == serde_json::json!(1);
        if ok {
            self.sync_settings(&reply["settings"]);
        } else {
            self.ui.chat_detail = next;
        }
        self.ui.sel = None;
        self.ui.tx_sel = None;
        self.ui.tx_drag_anchor = None;
        self.ui.composed = None;
        let desc = if self.ui.chat_detail { "Chat view: detail (tools shown)" } else { "Chat view: chat only (tools hidden)" };
        self.ui.flash = Some(if ok { format!("{desc}.") } else { format!("{desc} (not kept: the host did not answer).") });
        self.dirty = true;
    }

    /// The transcript as it is drawn: a line that takes many rows is several entries (`long_line.rs`), so that the screen can begin and end within it.
    pub(crate) fn visible_transcript_lines(&self, raw_end: usize) -> Vec<Entry> {
        let whole = self.whole_transcript_lines(raw_end);
        let here = self.selected_row().is_some_and(|row| row.ssh_host.is_empty()) && !self.ui.show_events && !self.active_call_open(); // (where the names of files are links)
        let calls = self.call_marks();
        let whole = if self.ui.show_events { whole } else { marks::mark(whole, |line| names_a_call(line, &calls)) };
        long_line::split(if here { filetitle::shorten(whole) } else { whole }, self.ui.fill.1)
    }

    /// The same with every line as one entry: what is copied and what a click takes.
    pub(crate) fn whole_transcript_lines(&self, raw_end: usize) -> Vec<Entry> {
        let Some(view) = self.view.as_ref() else { return Vec::new() };
        let base = compute_visible_transcript_with(&view.lines, raw_end, self.ui.show_events, &GuiTranscriptHost);
        if self.ui.show_events {
            base
        } else if self.active_call_open() {
            let mut call = base;
            super::call_link::the_person_speaks(&mut call);
            apply_block_fold(call, &self.ui.block_fold.folded, &self.fold_key(), true) // (a call is opened to be read: nothing in it begins folded)
        } else if self.ui.chat_detail {
            let cards = apply_tool_fold(base, &self.ui.expanded_tools, &self.session);
            apply_block_fold(cards, &self.ui.block_fold.folded, &self.session, self.ui.block_fold.start_open)
        } else {
            let chat = filter_chat_only(base);
            apply_block_fold(chat, &self.ui.block_fold.folded, &self.session, self.ui.block_fold.start_open)
        }
    }

    /// Whose blocks are folded: the call in front, or the session.
    fn fold_key(&self) -> String {
        self.ui.calls.active_call.clone().filter(|_| self.active_call_open()).unwrap_or_else(|| self.session.clone())
    }

    /// What a turn did since the person or a session last spoke, when the chat hides it: how many steps, so that a long turn of commands is seen to go on (`M31-P07y`).
    pub(crate) fn steps_so_far(&self) -> String {
        if self.ui.chat_detail || self.ui.show_events { return String::new() }
        let steps = self.view.as_ref().map_or(0, |v| v.lines.iter().rev().map(|(_, text)| text).take_while(|text| !turn_begins(text)).filter(|text| starts_new_card(text)).count());
        match steps { 0 => String::new(), 1 => ", 1 step so far".into(), n => format!(", {n} steps so far") }
    }

    pub(crate) fn shown_lines_dump(&self) -> Vec<String> {
        let Some(view) = self.view.as_ref() else { return Vec::new() };
        self.whole_transcript_lines(view.lines.len())
            .into_iter()
            .map(|(_, _, text, _)| text)
            .collect()
    }

    pub(crate) fn try_toggle_tool_card(&mut self, raw_idx: usize) -> bool {
        if self.ui.show_events || !self.ui.chat_detail || self.active_call_open() || self.ui.panel.is_some() || self.session.is_empty() {
            return false;
        }
        let head_seq = {
            let Some(view) = self.view.as_ref() else { return false };
            let vis = compute_visible_transcript_with(&view.lines, view.lines.len(), false, &GuiTranscriptHost);
            card_head_seq_for_raw(&vis, raw_idx)
        };
        let Some(seq) = head_seq else { return false };
        let key = (self.session.clone(), seq);
        if !self.ui.expanded_tools.remove(&key) {
            if self.ui.expanded_tools.len() >= MAX_EXPANDED {
                self.ui.expanded_tools.clear();
            }
            self.ui.expanded_tools.insert(key);
        }
        self.ui.sel = None;
        self.ui.tx_sel = None;
        self.ui.tx_drag_anchor = None;
        self.ui.composed = None;
        self.dirty = true;
        true
    }

    /// A stationary click on the line `raw_idx` of the transcript; true when it was a click on a block of the person, a peer or the agent (and is handled).
    /// A block that is not the selection becomes the selection, the whole of it (and is not copied); the block that is the selection is folded, or unfolded when it is folded.
    pub(crate) fn try_block_click(&mut self, raw_idx: usize) -> bool {
        let of = self.fold_key();
        if self.ui.show_events || self.ui.panel.is_some() || of.is_empty() {
            return false;
        }
        let total = self.view.as_ref().map_or(0, |view| view.lines.len());
        let Some((vis, first, last)) = self.block_of(raw_idx, total) else { return false };
        let mut range = (vis[first].0, vis[last].0);
        if self.ui.block_fold.before == Some(range) && foldable(&vis[first..=last]) {
            let key = (of, vis[first].1);
            if !self.ui.block_fold.folded.remove(&key) {
                if self.ui.block_fold.folded.len() >= MAX_FOLDED {
                    self.ui.block_fold.folded.clear();
                }
                self.ui.block_fold.folded.insert(key);
            }
            if let Some((now, a, b)) = self.block_of(range.0, total) {
                range = (now[a].0, now[b].0); // the block as it shows now
            }
        }
        self.ui.tx_sel = None;
        self.ui.tx_drag_anchor = None;
        self.ui.sel = Some(range);
        self.ui.composed = None;
        self.dirty = true;
        true
    }

    /// The lines of the block whose folded line has the raw index `raw`, as they are when it is open: what a selection that holds the folded line copies and sends (`M25-P09`: with the answers folded
    /// to begin with, a copy of "the lines the person selected" must not be the one line `▸ first words  / 12 lines`).
    pub(super) fn open_block_lines(&self, raw: usize, total: usize) -> Vec<String> {
        let Some(view) = self.view.as_ref() else { return Vec::new() };
        let visible = compute_visible_transcript_with(&view.lines, total, self.ui.show_events, &GuiTranscriptHost);
        let base = if !self.ui.show_events && !self.active_call_open() {
            if self.ui.chat_detail {
                apply_tool_fold(visible, &self.ui.expanded_tools, &self.session)
            } else {
                filter_chat_only(visible)
            }
        } else {
            let mut call = visible;
            if self.active_call_open() {
                super::call_link::the_person_speaks(&mut call);
            }
            call
        };
        let Some(pos) = base.iter().position(|line| line.0 == raw) else { return Vec::new() };
        let roles: Vec<u16> = base.iter().map(|line| line.3).collect();
        let (first, last) = block_span(&roles, pos).unwrap_or((pos, pos));
        base[first..=last].iter().map(|line| line.2.clone()).collect()
    }

    /// The visible lines, and the first and last of those of the block of the person, a peer or the agent that holds the line `raw_idx`.
    fn block_of(&self, raw_idx: usize, total: usize) -> Option<(Vec<Entry>, usize, usize)> {
        let vis = self.whole_transcript_lines(total);
        let pos = vis.iter().position(|line| line.0 == raw_idx)?;
        let roles: Vec<u16> = vis.iter().map(|line| line.3).collect();
        if !matches!(kind_of(roles[pos]), Kind::User | Kind::Voice | Kind::Peer | Kind::Sent | Kind::Response) {
            return None;
        }
        let (first, last) = block_span(&roles, pos)?;
        Some((vis, first, last))
    }

    /// The pixels kept at the right of the transcript of a session for the time of each block (0: none) and the width of a column: the area has the columns for it, and it is the
    /// transcript of a session (not a panel or the start lines; a browser or terminal tab is shown only with no session selected, so it is no session's either).
    pub(crate) fn times_gutter(&self, main_w: usize, s: f32) -> (usize, f32) {
        let col_px = self.char_w() * s;
        if self.ui.panel.is_some() || self.session.is_empty() {
            return (0, col_px);
        }
        (gutter_px(main_w.saturating_sub((4 + 4) * s as usize), col_px), col_px)
    }

    /// Once a tick: asks for the times of the lines the view holds and does not know yet (the lines on the screen first).
    pub(crate) fn times_tick(&mut self) {
        self.times_ask(false);
    }

    /// A frame showed lines whose times are not known (`M25-P33`): asks at once, without waiting for the tick.
    pub(crate) fn times_fast(&mut self) {
        self.times_ask(true);
    }

    fn times_ask(&mut self, fast: bool) {
        let have = self.view.as_ref().and_then(|view| Some((view.lines.front()?.0, view.lines.back()?.0 + 1)));
        if let Some(request) = self.ui.times.next(&self.session, have, self.ui.ticks) {
            self.ui.times.fast += u64::from(fast);
            self.send(&request);
        }
    }

    /// The host's answer to a `stamps` request; when it was the one awaited the window is drawn again, so that the times it brought show.
    pub(crate) fn ui_stamps(&mut self, line: &str) {
        if let Ok(value) = serde_json::from_str::<Value>(line) {
            self.dirty |= self.ui.times.on_reply(&value);
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/transcript_host_tests.rs"]
mod tests;

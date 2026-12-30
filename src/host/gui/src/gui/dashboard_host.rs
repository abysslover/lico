//! `M27-P04c-S2`: the Dashboard's talks with the host. One page of the tab on the screen is read by `decision.list` with the tab, the cursor of the page and what the height holds; the counts of all tabs come
//! with it. The window keeps one page of cards and nothing else: a card's body and options are asked with `decision.get` when it is opened. While the Dashboard is open one more request waits at
//! the host (`after_rev`, `hold_ms`) and comes back when the board changes or after `HOLD_MS`: the screen is read again only then, so an open Dashboard that nobody touches wakes nothing.

use serde_json::{json, Value};

use super::board_ui::page_rows;
use super::dashboard_ui::{refusal, CardView, Dashboard, OTHER};
use super::jobs::AsyncJob;
use super::numbers_ui::NUMBERS;
use super::panel::Step;
use super::reports_view::SEARCH;
use super::App;

/// How long the host holds the request that waits for a change of the board (it allows 25 seconds).
const HOLD_MS: u64 = 20_000;
/// How long the window waits for that request (the hold and a margin).
const HOLD_WAIT: u64 = 30;
/// The lines of the screen that are not rows of a page: the top rows, the title, the 3 top tabs, the compact summary, the sub-tabs, a line of words, the two edges of the page and the room between them.
const CHROME_LINES: usize = 24;
/// The lines of a card of the list: its own and the room under it.
const CARD_LINES: usize = 2;
/// The most rows a page holds, whatever the height.
const MOST_ROWS: usize = 30;

impl App {
    /// Whether the non-solo Dashboard tab is open (active or parked).
    pub(crate) fn dashboard_tab_open(&self) -> bool {
        self.dashboard_tab_active() || self.ui.dashboard_tab.is_some()
    }

    /// Whether the non-solo Dashboard tab is currently displayed.
    pub(crate) fn dashboard_tab_active(&self) -> bool {
        self.dashboard_ref().is_some_and(|d| !d.solo)
    }

    /// Activates the Dashboard tab (restoring parked state & note draft if present, else opening for the active folder).
    pub(crate) fn dashboard_tab_activate(&mut self) {
        if self.dashboard_tab_active() {
            return;
        }
        if let Some(d) = self.ui.dashboard_tab.take() {
            let restore_note = d.takes_a_note().then(|| d.note_draft.clone());
            self.panel_open(Step::Dashboard);
            let live = self.live_auto_state();
            if let Some(p) = self.ui.panel.as_mut() {
                let mut dash = d;
                dash.reports.sync_live_auto(live.0, live.1, live.2);
                p.dashboard = Some(dash);
            }
            if let Some(note) = restore_note {
                self.ed.set(note);
            }
            if self.ui.proxy.is_some() {
                self.dashboard_load();
            } else {
                self.dashboard_fit();
            }
            self.dirty = true;
            return;
        }
        let Some(dir) = self.project_dir() else {
            self.ui.flash = Some("Dashboard: open a session in a folder first".into());
            self.dirty = true;
            return;
        };
        self.dashboard_open(dir, 0);
    }

    /// Closes the Dashboard tab explicitly (dropping parked state and hiding the panel if active).
    pub(crate) fn dashboard_tab_close(&mut self) {
        self.ui.dashboard_tab = None;
        if self.dashboard_tab_active() {
            if let Some(p) = self.ui.panel.as_mut() {
                p.dashboard = None; // prevent panel_close() from re-parking it
            }
            self.panel_close();
        }
        self.dirty = true;
    }

    /// The button of the bar: hides the Dashboard to chat while keeping its tab open, or opens/restores the Dashboard of the folder.
    pub(crate) fn dashboard_toggle(&mut self) {
        if self.dashboard_tab_active() {
            self.panel_close();
            return;
        }
        if self.dashboard_ref().is_none() && self.question_from_the_icon() {
            return;
        }
        let Some(dir) = self.project_dir() else {
            self.ui.flash = Some("Dashboard: open a session in a folder first".into());
            self.dirty = true;
            return;
        };
        if self.ui.dashboard_tab.as_ref().is_some_and(|d| d.dir == dir) {
            self.dashboard_tab_activate();
            return;
        }
        self.dashboard_open(dir, 0);
    }

    /// The Dashboard of the project of `dir`, at the tab `tab`.
    pub(crate) fn dashboard_open(&mut self, dir: String, tab: usize) {
        self.panel_open(Step::Dashboard);
        self.ui.dashboard_tab = None;
        let live = self.live_auto_state();
        if let Some(p) = self.ui.panel.as_mut() {
            let mut dash = Dashboard { dir, tab, card_tab_idx: if tab < NUMBERS { tab } else { 0 }, tell: true, ..Dashboard::default() };
            dash.reports.sync_live_auto(live.0, live.1, live.2);
            p.dashboard = Some(dash);
        }
        self.dashboard_load();
    }

    /// How many rows the window can hold: what the height of the window gives, less the lines that are not rows (none known yet: the screen's own default).
    fn dashboard_fit(&mut self) {
        let lines = self.window.as_ref().map_or(0, |w| (w.inner_size().height as f32 / (self.line_h() * self.ui.scale.max(1.0))) as usize);
        let per = if lines == 0 { 0 } else { page_rows(lines, CHROME_LINES, CARD_LINES, MOST_ROWS) };
        if let Some(d) = self.dashboard_mut() {
            d.per_page = per;
        }
    }

    /// Asks the host for the page of the tab on the screen, then for the card that is open in it (its words may have changed), and sets the watch for the next change.
    pub(crate) fn dashboard_load(&mut self) {
        self.dashboard_fit();
        let Some(d) = self.dashboard_ref() else { return };
        if d.solo {
            self.dashboard_refresh_open_card();
            self.dirty = true;
            return;
        }
        if d.tab == NUMBERS {
            self.numbers_ask(false);
            self.dirty = true;
            return;
        }
        if d.tab == SEARCH {
            self.reports_ask(true);
            self.dirty = true;
            return;
        }
        let mut request = json!({"op": "decision.list", "dir": d.dir, "tab": d.card_tab(), "limit": d.per()});
        if let Some(cursor) = d.trail.last() {
            request["cursor"] = json!(cursor);
        }
        let reply = self.host_call(request);
        self.dashboard_absorb(&reply, true);
        self.dashboard_refresh_open_card();
        self.dashboard_watch();
        if self.ui.proxy.is_some() {
            self.reports_ask(false);
        }
        self.dirty = true;
    }

    /// Takes the host's reply: the counts and the revision always, the page when `page` (the reply is for the page on the screen), the sentence for a refusal.
    fn dashboard_absorb(&mut self, reply: &Value, page: bool) {
        let failure = (reply["ok"] != json!(1)).then(|| refusal(reply["error"].as_str().unwrap_or("unknown")));
        let Some(d) = self.dashboard_mut() else { return };
        if let Some(why) = failure {
            d.line = why;
            return;
        }
        let count = |k: &str| reply["counts"][k].as_u64();
        if let (Some(a), Some(b), Some(c), Some(all)) = (count("unanswered"), count("recorded"), count("decided"), count("all")) {
            d.counts = Some([a, b, c, all, count("automatic").unwrap_or(0)]);
        }
        d.rev = reply["rev"].as_u64().unwrap_or(d.rev);
        if page {
            let kept = d.expanded.and_then(|id| d.cards.iter().find(|c| c.id == id)).cloned();
            d.cards = reply["rows"].as_array().into_iter().flatten().filter_map(CardView::from_json).collect();
            if let Some(full) = kept {
                if let Some(slot) = d.cards.iter_mut().find(|c| c.id == full.id) {
                    *slot = CardView { state: slot.state.clone(), delivery: slot.delivery.clone(), answer: slot.answer.clone(), automatic: slot.automatic, ..full };
                }
            }
            d.next = reply["next"].as_str().filter(|n| !n.is_empty()).map(str::to_string);
            d.top = 0;
            if d.expanded.is_some_and(|id| !d.cards.iter().any(|c| c.id == id)) {
                (d.expanded, d.chosen, d.changing) = (None, None, false);
            }
        }
    }

    /// The card that is open is read again with `decision.get` (its options and the answer it has now), since the page holds only the slim row.
    pub(crate) fn dashboard_refresh_open_card(&mut self) {
        let Some((dir, id)) = self.dashboard_ref().and_then(|d| d.expanded.map(|id| (d.dir.clone(), id))) else { return };
        let reply = self.host_call(json!({"op": "decision.get", "dir": dir, "card": id}));
        self.dashboard_fill_card(id, &reply);
    }

    fn dashboard_fill_card(&mut self, id: i64, reply: &Value) {
        let earlier = reply["answer"]["option"].as_str().map(str::to_string);
        let note = reply["answer"]["note"].as_str().unwrap_or_default().to_string();
        let full = (reply["ok"] == json!(1)).then(|| CardView::from_json(reply)).flatten();
        if let Some(d) = self.dashboard_mut() {
            if let (Some(full), Some(slot)) = (full, d.cards.iter_mut().find(|c| c.id == id)) {
                *slot = CardView { answer: std::mem::take(&mut slot.answer), ..full }; // (the list's words of the answer: the whole card has its answer beside it)
            }
            if d.expanded == Some(id) {
                (d.earlier, d.earlier_note) = (earlier, note);
            }
        }
    }

    /// Starts the request that waits at the host for the board to change, unless one is waiting already. Without the window's event loop (the tests of the model) nothing waits: it would hold the caller.
    pub(crate) fn dashboard_watch(&mut self) {
        if self.ui.proxy.is_none() {
            return;
        }
        let Some(d) = self.dashboard_ref().filter(|d| d.held == 0) else { return };
        let request = json!({"op": "decision.list", "dir": d.dir, "tab": d.card_tab(), "limit": d.per(), "after_rev": d.rev, "hold_ms": HOLD_MS});
        let id = self.spawn_host_call(request, HOLD_WAIT, |req_id| AsyncJob::Dashboard { req_id });
        if let Some(d) = self.dashboard_mut() {
            d.held = id;
        }
    }

    /// The held request came back: the board changed (read the screen again), nothing changed in the hold (ask again), or the host could not be reached (stop asking until the person does something).
    pub(crate) fn on_dashboard_async(&mut self, req_id: u64, reply: Value) {
        let Some(d) = self.dashboard_mut().filter(|d| d.held == req_id) else { return };
        d.held = 0;
        if self.numbers_came(&reply) {
            return;
        }
        if reply["ok"] != json!(1) {
            return;
        }
        if reply["unchanged"] != json!(true) {
            if self.dashboard_ref().is_some_and(|d| d.tab == NUMBERS) {
                self.dashboard_absorb(&reply, false); // (the counts of the other tabs)
                self.dashboard_watch();
                self.dirty = true;
                return;
            }
            self.dashboard_load();
        } else {
            self.dashboard_watch();
        }
    }

    /// A tab is chosen: its first page.
    pub(crate) fn dashboard_tab(&mut self, to: usize) {
        let to = to.min(SEARCH);
        let Some(d) = self.dashboard_mut() else { return };
        if d.tab == to {
            if to < NUMBERS && d.reports.dec_drill {
                d.reports.dec_drill = false;
                d.reports.dec_details = false;
                d.reports.dec_bucket = None;
                self.dirty = true;
            }
            return;
        }
        (d.tab, d.top, d.expanded, d.chosen, d.changing, d.earlier, d.line) = (to, 0, None, None, false, None, String::new());
        if to < NUMBERS {
            d.card_tab_idx = to;
            d.reports.dec_drill = false;
        }
        (d.held, d.numbers.asking) = (0, false); // (what is out was asked for the tab before)
        d.trail.clear();
        self.dashboard_load();
    }

    /// The pages turn: within the cards held, else by the host's cursor (one page forward, or back to the cursor before).
    pub(crate) fn dashboard_turn(&mut self, later: bool) {
        let Some(d) = self.dashboard_mut().filter(|d| d.tab < NUMBERS && !d.reports.dec_drill) else { return };
        d.focus = None;
        let per = d.per();
        if later {
            if d.top + per < d.cards.len() {
                d.top += per;
                return;
            }
            let Some(next) = d.next.clone() else { return };
            d.trail.push(next);
        } else if d.top > 0 {
            d.top = d.top.saturating_sub(per);
            return;
        } else if d.trail.pop().is_none() {
            return;
        }
        (d.expanded, d.chosen, d.changing, d.earlier) = (None, None, false, None);
        self.dashboard_load();
    }

    /// A card opens: it is shown alone, read whole with `decision.get` (the page holds only its slim row). Its note begins empty.
    pub(crate) fn dashboard_expand(&mut self, i: usize) {
        let Some(id) = self.dashboard_ref().and_then(|d| d.cards.get(i)).map(|c| c.id) else { return };
        self.dashboard_show(Some(id));
        self.dashboard_refresh_open_card();
    }

    /// From a card back to the list.
    pub(crate) fn dashboard_back(&mut self) {
        self.dashboard_show(None);
    }

    fn dashboard_show(&mut self, card: Option<i64>) {
        if let Some(d) = self.dashboard_mut() {
            (d.expanded, d.chosen, d.changing, d.earlier, d.scroll, d.focus, d.tell) = (card, None, false, None, [0; 2], None, true);
            (d.line, d.earlier_note) = (String::new(), String::new());
        }
        self.ed.clear();
        self.preedit.clear();
    }

    /// Enter in the box of the note sends when an option is chosen; what was typed stays when it could not be sent.
    pub(crate) fn dashboard_submit(&mut self, text: &str) {
        self.ed.set(text.to_string());
        self.dashboard_send("");
    }

    /// Sends the answer (or the change): the option chosen on the open card and the note in its box (the person's own words when `Other` is chosen).
    pub(crate) fn dashboard_send(&mut self, typed: &str) {
        let Some(d) = self.dashboard_ref().cloned() else { return };
        let Some(card) = d.expanded.and_then(|id| d.cards.iter().find(|c| c.id == id)).cloned() else { return };
        let Some(option) = d.chosen.clone() else {
            self.dashboard_say("Choose an option first.");
            return;
        };
        let note = if typed.is_empty() { self.ed.text().to_string() } else { typed.to_string() };
        let note = note.trim().to_string();
        if option == OTHER && note.is_empty() {
            self.dashboard_say("Write your own words in the note first.");
            return;
        }
        let change = card.state != "open";
        let mut request = json!({"op": if change { "decision.change" } else { "decision.answer" }, "dir": d.dir, "card": card.id, "option": option, "via": "window"});
        if !note.is_empty() {
            request["note"] = json!(note);
        }
        if change {
            request["tell"] = json!(d.tell);
        }
        let reply = self.host_call(request);
        if reply["ok"] != json!(1) {
            self.dashboard_say(&refusal(reply["error"].as_str().unwrap_or("unknown")));
            self.dashboard_load();
            return;
        }
        self.ed.clear();
        let who = self.session_word(&card.asker);
        let word = card.options.iter().find(|o| o.id == option).map_or_else(|| "your own words".to_string(), |o| o.id.to_uppercase());
        let line = match (change, d.tell) {
            (false, _) => format!("Answered: {word}. Delivered to {who}."),
            (true, true) => format!("Changed to {word}. The session is told in one line."),
            (true, false) => format!("Changed to {word}. The session is not told."),
        };
        if d.solo {
            self.question_next(Some(&card.asker));
            self.ui.flash = Some(line);
            return;
        }
        if let Some(dd) = self.dashboard_mut() {
            (dd.chosen, dd.changing, dd.expanded) = (None, false, None);
        }
        self.dashboard_load();
        if !change && self.dashboard_ref().is_some_and(|d| d.tab_counts()[0] == 0) && self.ui.rows.iter().any(|r| r.session == card.asker) {
            self.panel_close(); // the last open card of the project: to the conversation that asked, where the answer arrives (M31-P07m)
            self.go_to_the_asker(&card.asker);
            self.ui.flash = Some(line);
            return;
        }
        self.dashboard_say(&line);
    }

    /// The automatic decision of the open card is what the person wants: it is theirs from now on, and the session goes on undisturbed.
    pub(super) fn dashboard_keep(&mut self) {
        let Some(d) = self.dashboard_ref().cloned() else { return };
        let (Some(card), Some(option)) = (d.expanded, d.earlier) else { return };
        let reply = self.host_call(json!({"op": "decision.change", "dir": d.dir, "card": card, "option": option, "tell": false, "via": "window"}));
        let line = if reply["ok"] == json!(1) { format!("Kept: {}.", option.to_uppercase()) } else { refusal(reply["error"].as_str().unwrap_or("unknown")) };
        if reply["ok"] == json!(1) {
            self.dashboard_back();
        }
        self.dashboard_load();
        self.dashboard_say(&line);
    }

    pub(crate) fn dashboard_say(&mut self, text: &str) {
        if let Some(d) = self.dashboard_mut() {
            d.line = text.to_string();
        }
        self.dirty = true;
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/dashboard_host_tests.rs"]
mod tests;

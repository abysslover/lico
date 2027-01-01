//! The first view of the primary client (`--ui`): a list of sessions with their real state and any
//! pending approval, the selected session with provider, account and model beside the input, older
//! history read on demand, and line-wise selection with an explicit copy. The host is the source of
//! every fact shown here; nothing is inferred from a quiet stream.

use std::collections::HashMap;
use std::io::Write;
use std::num::NonZeroU32;
use std::sync::{mpsc, Arc};
use std::time::Instant;

use cosmic_text::{Buffer, BufferLine, Color, FontSystem, LineEnding, Metrics, Scroll, Shaping, SwashCache};
use serde_json::{json, Value};
use softbuffer::Surface;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::Window;

use super::controls::{self, Action, Controls};
pub(in crate::gui) use lico_gui_primitives::icons;
#[cfg(test)]
pub(in crate::gui) use lico_gui_primitives::pixels::blit;
pub(in crate::gui) use lico_gui_primitives::pixels::{self, blit_with, rect};
#[path = "attn.rs"]
mod attn;
#[path = "ui_compose.rs"]
mod compose;
#[path = "row.rs"]
pub(crate) mod row;
#[path = "reconnect.rs"]
pub(super) mod reconnect;
pub(crate) use row::{back_at, clock_text, ctxrow, icon_argb, icon_of, memrow, Row};
#[path = "clip.rs"]
pub(super) mod clip;
#[path = "search.rs"]
pub(crate) mod search;
#[path = "tabs.rs"]
mod tabs;
#[path = "tab_drag.rs"]
pub(crate) mod tab_drag; // a tab is moved by dragging it (`M29-P18`)
#[path = "folder_tabs.rs"]
pub(crate) mod folder_tabs; // the strip shows the tabs of the folder of the left side (`M29-P19`)
#[path = "telemetry.rs"]
pub(crate) mod telemetry;
#[path = "toolbar.rs"]
pub(crate) mod toolbar;
#[path = "statusline.rs"] pub(crate) mod statusline; #[path = "filelink.rs"] pub(crate) mod filelink; use super::menu::MenuGeom;
use super::scroll::{self, Cause, Composed, Extent, LineRec, Overlay};
use super::{clean, fill_rect, json_escape, App, BACKGROUND};

pub const LIST_W: usize = 330; // wide enough for the longest state and the memory figure at the right end of a row
pub(super) const HISTORY_PAGE: i64 = 200; // the most the host gives in one answer
pub(super) const SCROLLBACK_CAP: usize = 5000; // lines kept while reading older history; beyond it the newest are let go
pub(crate) const COPY_LIMIT: usize = 60 * 1024; // one X11 property transfer, no INCR

#[derive(Clone)]
pub enum ListItem {
    Heading(String),
    Row(String, String, Option<memrow::Cell>), // session id, text, memory figure
}

/// What the frames cost, measured by the window itself (microseconds, since the start): the numbers the dump shows so a cost is read, not guessed.
#[derive(Default, Clone)]
pub struct FrameStats {
    pub frames: u64,
    pub total_us: u64,
    pub layout_us: u64, // placing the transcript lines (shaping new text)
    pub paint_us: u64, // controls, bar, text blits
    pub present_us: u64,
    pub last_us: u64,
    pub causes: [u64; Cause::ALL.len()], // how each frame was drawn: a shift, or the cause of a full repaint (see scroll.rs)
    pub kept_rows: u64, // pixel rows that a shift kept instead of drawing
    pub listings: u64, // the lists of the sessions taken from the host so far
    pub listing_wanted: u64, // the last of them that left a frame to draw (a list that changes nothing leaves none)
    pub listing_drawn: u64, // the last of them a frame was drawn after: behind `listing_wanted` while that frame is owed
}

#[derive(Default)]
pub struct UiState {
    /// Whether the pointer is on the button in front of the title of a screen (`back_button`).
    pub back_lit: bool,
    pub browser: super::browser_view::BrowserState, pub terminal: super::terminal::TermState, pub terminal_return: Option<String>, pub times: super::times::Times,
    pub stats: FrameStats,
    pub faces: super::fonts::Faces,
    pub enabled: bool,
    pub markers: bool,
    pub workbench: bool,
    pub maximized_requested: bool,
    pub path_bar: super::pathbar::PathBar, // the status bar of the full path on the last row (`M14`)
    pub rows: Vec<Row>,
    pub labels: HashMap<String, String>, pub ssh_hosts: HashMap<String, String>, pub account_kinds: Option<Vec<String>>, // the providers of the accounts the host listed (none until it has answered)
    pub quotas: HashMap<String, (Option<u8>, Option<u8>)>,
    pub signin: super::signin_ui::State, pub provider_install: super::provider_install_ui::State, // which accounts are signed out and for which sessions the sign-in opened by itself (`M25-P23b`); on-demand provider auto-installer (`M34-P09`)
    pub quota_resets: HashMap<String, (Option<u64>, Option<u64>)>,
    pub list_sig: String,
    pub list_swash: Option<SwashCache>,
    pub surface: Option<Surface<Arc<Window>, Arc<Window>>>,
    pub scroll: usize,
    pub scroll_cut: usize, // of the line that ends at the bottom of the screen, how many of its pieces are below it (`long_line.rs`)
    pub behind: bool, pub newest: super::newest::Newest, pub helpers: super::helpers::Board, pub tasks: super::tasks::Board, pub limits: super::limits::Limits, pub look: super::look::Look, pub drafts: super::drafts::Drafts, pub goal: Option<super::controls::Rect>, pub parted: super::parted::Parted, // what is held does not end at the newest line: the newest ones are aside (`newest.rs`)
    pub oldest_known: i64,
    pub history_pending: bool, pub history_before: i64, pub fill: (usize, usize), pub unfilled: bool, pub ask_mark: Option<usize>, pub ask_more: usize, // the rows and columns the transcript was laid out in; a screen that is not full (`scroll_rows.rs`)
    pub history_requests: u64,
    pub history_lines: u64,
    pub sel: Option<(usize, usize)>,
    pub tx_sel: Option<super::tx_sel::TextRange>,
    pub tx_rows: Vec<super::tx_sel::TxRowMeta>,
    pub tx_drag_anchor: Option<super::tx_sel::SelPos>,
    pub tx_bounds: (f32, f32),
    pub tx_text_x: (f32, f32),
    pub tx_shorten: bool,
    pub tx_last_autoscroll: Option<Instant>,
    pub dragging: bool,
    pub drag_origin: Option<(f32, f32, Option<usize>, bool)>,
    pub drag_moved: bool,
    pub mouse: (f64, f64),
    pub mods: ModifiersState,
    pub hit_lines: Vec<(f32, f32, usize, u16)>,
    pub controls: Controls, // every drawn box and what a click on it means
    pub list_items: Vec<ListItem>,
    pub menu: bool, // the bar is shown (the product window; the measurement client only with --menu)
    pub menu_open: Option<usize>,
    pub(crate) questions: super::question::State, pub(crate) auto: super::auto_decide::State, pub(crate) over: super::overchat::State, pub(crate) chat_bar: super::chatbar::State, pub(crate) files_bar: super::scrollbar::Bar, pub(crate) wheel_rest: f64, pub(crate) peek: super::imagepeek::State, pub(crate) tip: super::hovertip::Tip, pub chatmenu: Option<super::chatmenu::ChatMenu>, pub continued: Vec<super::continue_ui::Made>, // the right-click menu of the chat (`M25-P14c`); the continuations this window asked for (`M25-P19b`)
    pub menu_sel: usize,
    pub menu_geom: MenuGeom,
    pub toolbar_geom: toolbar::ToolbarGeom,
    pub(crate) files_back: Option<Box<super::panel::files_ui::Explorer>>, // the files window that a question of its own stands over (`files_press.rs`)
    pub tab_scroll: usize, pub tab_ensure_visible: bool, pub tab_drag: Option<tab_drag::TabDrag>, pub folder_tabs: folder_tabs::FolderTabs, pub tabs_geom: tabs::TabsGeom, pub telemetry_geom: telemetry::TelemetryGeom, pub sidebar: super::sidebar::SidebarState, pub calls: super::call_view::CallViewState, pub voice: super::voice::VoiceState, pub ncue: toolbar::CompanionState, pub dcue: toolbar::CompanionState, pub mention: super::mention_popup::MentionPopupState, pub sandbox: Option<super::sandbox_ui::SandboxUi>, pub expanded_tools: std::collections::HashSet<(String, i64)>, pub block_fold: super::block_fold::State, pub theme: super::theme_host::State, pub language: lico_gui_primitives::lang::Lang, pub(crate) lang_box: super::lang_box::LangBox, pub links: filelink::State,
    pub ticks: u64, pub said: super::state_line::Said, // the state line written last (`M30-P05`)
    pub copied: u64,
    pub clip_tx: Option<mpsc::Sender<clip::Job>>,
    pub header: String,
    pub bar: Option<String>,
    pub window_span: (usize, usize),
    pub proxy: Option<winit::event_loop::EventLoopProxy<super::Ev>>, // for the answer of a paste, which is fetched off the event loop
    pub paste_pending: bool,
    pub drag: super::drop_ui::Dragging,
    pub numbered: Vec<String>, // the sessions in the order of the list: Alt+1..9 pick by this number
    pub host_notice: Option<String>, // the host runs another build than this window (or was replaced): one line
    pub host_silent: u64, // the seconds since the host last said its state, though it was asked each second (`host_silence`)
    pub host_notice_ends: Option<u64>, // the tick at which that line goes away; none: it stays until another line takes its place
    pub flash: Option<String>, // a one-line notice outside the panels, until the next key
    pub panel: Option<super::panel::Panel>, // new session, accounts and sign-in, in place of the transcript
    pub scale: f32, // the display scale factor; every size here is a logical size times this
    pub composed: Option<Composed>, // the last frame in the surface's buffer, for the scroll step
    pub no_scroll_step: bool, // measurement client only: every frame is a full repaint
    pub fonts_gen: u64, // changes when the font system is replaced
    pub fixed_now: Option<u64>, // tests only: the second that the clocks of working sessions count from
    pub clock: Option<Instant>, // tests only: the instant that the dwell of a card counts to
    pub card_seen: Option<(String, i64, Instant)>, // the card of the host's own that was last drawn: its session, its id, and the instant of its first frame
    pub clicked: Option<(std::time::Instant, String)>, // the last click on a row of the list, or the one on the speech bubble that ended the internal events: a second one soon after is a double click
    pub mem: memrow::Look, // the host's and the window's own memory, and the row under the mouse
    pub clipboard_write: bool, pub agent_talk_asks: bool, pub opened_at: u64, pub focus_seq: u64, pub agent_panes_off: bool, pub agent_panes_paused: Option<u64>, pub pane_cues: Vec<super::pane_cue::PaneCue>, // the host's setting `clipboard_write` (whether the agent tool is offered); `agent_panes` false: the person switched the agents' control of the panes off (on is the default), or paused it for `agent_panes_paused` more seconds (`M24-P07`); what agents did lately in which pane tab, as the last `status` said (`M24-P05b`)
    pub notifications_off: bool, pub claude_chrome: bool, pub agy_chrome_off: bool, pub compacts_instead: bool, pub rules_stay_out: bool, pub claude_ai: bool, pub group_by_workspace: bool, pub font_px: u8, pub show_events: bool, pub chat_detail: bool, pub show_hidden: bool, // view settings
    pub line_styles: Vec<u8>, // per-buffer-line style tag (`0` non-transcript, `1 + (role & STYLE_MASK)` transcript, `filetitle::TAG` more with titles of files, and `transcript::whose`)
    pub seen_finished: HashMap<String, i64>, // last seen `finished_seq` per viewed session
    pub window_title: String, // last X11 title set by `sync_window_title`
    pub search: search::SearchBar, // on-demand find bar (`Ctrl+F` / `Ctrl+Shift+F`)
    pub words: super::words_ui::WordsStore, // persisted machine-wide word search state across session switches (`M33-P32`)
    pub words_tab_open: bool, // dedicated Search tab remains open in the tab bar (`M33-P78`)
    pub dashboard_tab: Option<super::dashboard_ui::Dashboard>, // parked non-solo Dashboard tab state (`M33-P78`)
    pub(crate) files_tab: Option<Box<super::panel::files_ui::Explorer>>, // parked open file preview/editor across session switches (`M33-P108`)
    pub real_screen: Vec<super::realbar::RealEntry>, // active time-bounded real-screen grants
    pub saved_cwd: String, pub saved_view: String, pub saved_session: String, pub restored_once: bool, pub panel_rows: usize, pub panel_cols: usize, pub async_seq: u64, pub(crate) inflight: super::jobs::InFlight, // M05/M06 workspace & async state
}

pub(super) fn display_cols(text: &str) -> usize {
    text.chars().map(|c| if super::editor::wide(c) { 2 } else { 1 }).sum()
}

impl App {
    /// The second that the clocks count from (the wall clock; a test may fix it so that two windows read the same one).
    pub(crate) fn clock_now(&self) -> u64 {
        self.ui.fixed_now.unwrap_or_else(now_secs)
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl App {
    // ------------------------------------------------------------------ what the host says
    pub(crate) fn ui_status(&mut self, line: &str) {
        let Ok(value) = serde_json::from_str::<Value>(line) else { return };
        let rows: Vec<Row> = value["sessions"].as_array().into_iter().flatten().filter_map(Row::of_status).collect(); // synthetic sessions are not shown in this view
        for r in &rows {
            if !r.account.is_empty() && (r.weekly_remaining_pct.is_some() || r.short_remaining_pct.is_some()) {
                self.ui.quotas.insert(r.account.clone(), (r.weekly_remaining_pct, r.short_remaining_pct));
            }
            if !r.account.is_empty() && (r.weekly_resets_at.is_some() || r.short_resets_at.is_some()) {
                self.ui.quota_resets.insert(r.account.clone(), (r.weekly_resets_at, r.short_resets_at));
            }
        }
        // a stable order: sessions keep the host's order, groups appear in the order of their first session
        let stood = self.selected_row().map(|_| self.active_session_scope());
        let prev_session = self.session.clone();
        let was_unarchived = self.selected_row().is_some_and(|r| r.held_by != row::ARCHIVED);
        let told = |rows: &[Row]| rows.iter().map(|r| (r.session.clone(), r.name.clone(), r.auto_title.clone(), r.state.clone(), r.tab_closed)).collect::<Vec<_>>();
        let chats_changed = told(&self.ui.rows) != told(&rows);
        let front = self.front_state();
        self.ui.rows = rows; self.part_with_the_gone();
        self.dirty |= front != self.front_state(); self.waiting_follow(); self.choices_follow();
        if chats_changed {
            self.chats_follow();
        }
        if stood.is_some_and(|was| self.selected_row().is_some() && was != self.active_session_scope()) {
            self.sidebar_sync_to_active_session(); // the conversation in front was moved (pinned in a folder, let go, its folder renamed): the left side and the address follow it
        }
        self.ui.stats.listings += 1;
        self.limits_said(&value); self.look_follow(); self.drafts_keep();
        self.ui.mem.read(&value);
        self.sync_settings(&value["settings"]);
        self.sync_providers_installed(&value);
        self.sync_calls_from_status(&value); self.sync_pane_cues(&value);
        let real_next: Vec<super::realbar::RealEntry> = value["real_screen"].as_array().into_iter().flatten().filter_map(super::realbar::RealEntry::of_json).collect();
        if real_next != self.ui.real_screen {
            self.ui.real_screen = real_next;
            self.dirty = true;
        }
        if let Some(row) = self.ui.rows.iter().find(|r| r.session == self.session) {
            self.generation = row.generation; // the target's generation, so an input or an answer is never aimed at a stale one
        }
        self.refresh_list(); self.sync_opened(&value); self.sync_focus(&value);
        if was_unarchived && self.session == prev_session && self.pending_show.is_none() {
            self.step_off_externally_archived();
        }
        self.questions_sync(&value["decisions"]); // a question an agent asked comes up (`M31-P07m`)
        self.auto_sync(&value["automatic"]); // the switch beside the Call tab (`M33-P48`)
        self.context_watch(); // the conversation in front went over the person's limit (`M31-P07v`)
        self.signin_watch(); // a failed login opens the sign-in of the session in front, once (`M25-P23b`)
        self.maybe_restore_workspace();
        self.maybe_init_sidebar();
        if self.dirty {
            self.ui.stats.listing_wanted = self.ui.stats.listings;
        }
    }

    pub(crate) fn ui_accounts(&mut self, line: &str) {
        let Ok(value) = serde_json::from_str::<Value>(line) else { return };
        self.sync_accounts_value(&value);
        self.refresh_list();
    }

    pub(crate) fn ui_history(&mut self, line: &str) {
        let Ok(value) = serde_json::from_str::<Value>(line) else { return };
        if value["session"].as_str() != Some(self.session.as_str()) {
            return;
        }
        if !self.page_fits(&value) { return; } // it was asked for above a line that is not the first one any more (`newest.rs`)
        self.ui.history_pending = false;
        self.ui.oldest_known = value["oldest"].as_i64().unwrap_or(0);
        let Some(view) = self.view.as_mut() else { return };
        let entries: Vec<(i64, String)> = value["lines"].as_array().into_iter().flatten().filter_map(|e| Some((e[0].as_i64()?, super::clean_line(e[1].as_str()?)))).collect();
        self.ui.history_lines += entries.len() as u64;
        if entries.is_empty() {
            self.ui.oldest_known = view.lines.front().map_or(0, |f| f.0); // a page with nothing in it: nothing is above, whatever number was named
        }
        if view.lines.len() + entries.len() > SCROLLBACK_CAP { self.newest_aside(); } // the newest are let go of below: they wait aside
        let Some(view) = self.view.as_mut() else { return };
        for (seq, text) in entries.into_iter().rev() {
            if view.lines.front().map_or(true, |f| seq < f.0) {
                view.lines.push_front((seq, text));
            }
        }
        if view.lines.len() > SCROLLBACK_CAP {
            while view.lines.len() > SCROLLBACK_CAP {
                view.lines.pop_back(); // the newest are let go; they come back when the view returns to the bottom
                self.ui.scroll = self.ui.scroll.saturating_sub(1); // counted from the last line held: what is on the screen does not move
            }
        }
        self.join(); // (what was kept of it, when this page reaches down to it)
        self.dirty = true;
        self.fill_on();
    }

    pub(crate) fn ui_tick(&mut self) {
        self.ui.ticks += 1;
        if self.ui.ncue.poll_exited() || self.ui.dcue.poll_exited() {
            self.dirty = true;
        }
        self.panel_tick(); self.provider_install_tick(); self.words_tick(); self.host_notice_tick(); self.host_silence_tick();
        self.card_tick(); self.times_tick(); self.theme_tick(); self.sidebar_heal();
        self.send("{\"op\":\"status\"}");
        if self.ui.ticks % 5 == 1 {
            self.send("{\"op\":\"account.list\"}");
        }
    }

    /// The last line of the transcript while the selected session works: "… working (37 s)", or how long it has said nothing.
    /// Not part of the transcript (nothing is stored or copied); shown only at the live end and not behind a panel.
    pub(crate) fn status_line(&self, panel_shown: bool) -> Option<String> {
        if let Some(cs) = self.active_call_status_line(panel_shown) {
            return Some(cs);
        }
        if panel_shown { return None; }
        if let Some(older) = self.newest_line() { return Some(older); }
        let row = self.selected_row()?;
        let now = self.clock_now();
        let turn = match (row.working_for(now), row.silent_for(now)) {
            _ if row.limit_until(now).is_some() => row.limit_until(now).map(|at| format!("… waits for the limit until {}", back_at(now, at))),
            (Some(w), Some(q)) => Some(format!("… no output for {} (working {})", clock_text(q), clock_text(w))),
            (Some(w), None) => Some(format!("… working ({}){}", clock_text(w), self.steps_so_far())),
            _ => self.waiting_line(),
        };
        self.goal_line(self.helpers_line(turn))
    }

    pub(crate) fn selected_row(&self) -> Option<&Row> {
        self.ui.rows.iter().find(|r| r.session == self.session)
    }

    /// The target beside the input: provider, account, model and state of the selected session, as the host reports them.
    pub(crate) fn header_text(&self) -> String {
        let mut text = self.header_base();
        if self.terminal_active() { return text; } // its notices stand under the grid
        if let Some(n) = &self.ui.host_notice {
            text = format!("{text} | {n}");
        }
        if let Some(flash) = &self.ui.flash {
            text = format!("{text} | {flash}");
        }
        text
    }

    fn header_base(&self) -> String {
        if let Some(h) = self.browser_header().or_else(|| self.terminal_header()) {
            return h;
        }
        if let Some(ch) = self.active_call_header() {
            return ch;
        }
        match self.selected_row() {
            Some(r) => r.header_line(&self.row_label(r), self.clock_now(), self.ui.menu, self.ui.quotas.get(&r.account).copied()),
            None if self.session.is_empty() => "select a session".into(),
            None => format!("{} | not listed", self.session),
        }
    }

    pub(crate) fn label_of(&self, account: &str) -> String {
        if account.is_empty() { return "no account".into(); }
        let base = self.ui.labels.get(account).cloned().unwrap_or_else(|| account.to_string());
        self.ui.ssh_hosts.get(account).map_or_else(|| base.clone(), |h| format!("{base} [ssh: {h}]"))
    }

    // ------------------------------------------------------------------ lines of the selected session
    pub(crate) fn push_line(&mut self, seq: i64, text: String) {
        let turn_edge = self.ui.enabled && text.starts_with("[turn "); self.continue_note(&text);
        if self.newest_add(seq, &text) { return; } // far into older words: it goes to the ones put aside (`newest.rs`)
        let Some(view) = self.view.as_mut() else { return };
        view.lines.push_back((seq, text));
        if self.ui.scroll > 0 || self.ui.scroll_cut > 0 {
            self.ui.scroll += 1; // reading older lines: what is on screen does not move
        }
        while view.lines.len() > SCROLLBACK_CAP {
            view.lines.pop_front();
        }
        view.seq_rgb = 0xFF00_0000 | (seq as u32 & 0xFF_FFFF);
        self.cursor = seq;
        self.dirty = true;
        if turn_edge {
            self.send("{\"op\":\"status\"}"); // a turn began or ended: the clock is told so now, not at the next tick
        }
    }

    pub(crate) fn scroll_by(&mut self, lines: isize) {
        self.ui.chat_bar.want = None;
        let Some(view) = self.view.as_ref() else { return };
        let len = view.lines.len();
        let next = (self.ui.scroll as isize + lines).clamp(0, len.saturating_sub(1) as isize) as usize;
        (self.ui.scroll, self.ui.scroll_cut) = (next, 0);
        if next == 0 { self.newest_back(); } // at the bottom after reading far: the newest lines are there at once (`newest.rs`)
        if next + 2 * 30 >= self.view.as_ref().map_or(0, |v| v.lines.len()) {
            self.ask_older(); // near the top of what is held (`scroll_rows.rs`)
        }
        self.dirty = true;
    }

    // ------------------------------------------------------------------ approvals, copy
    /// Put text on the clipboard: the result of a person's own key, mouse selection, or `lico clipboard write`.
    pub(crate) fn copy_text(&mut self, text: String) {
        if text.len() > COPY_LIMIT {
            return; // larger than one transfer; refused rather than cut
        }
        if self.clip_sender().send(clip::Job::text(text)).is_ok() {
            self.ui.copied += 1;
        }
    }

    // ------------------------------------------------------------------ events
    pub(crate) fn ui_window_event(&mut self, event: &WindowEvent) -> bool {
        match event {
            WindowEvent::HoveredFile(_) | WindowEvent::HoveredFileCancelled | WindowEvent::DroppedFile(_) => {
                self.on_file_event(event);
                return true;
            }
            WindowEvent::Resized(_) => {
                self.lang_box_close(); self.ui.composed = None;
                self.ui.list_sig.clear();
                if let Some(view) = self.view.as_ref() { self.ui.scroll = self.ui.scroll.min(view.lines.len().saturating_sub(1)); }
                self.dirty = true;
                false
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.lang_box_close(); self.ui.scale = *scale_factor as f32;
                self.ui.list_sig.clear(); // every label is shaped again at the new size (the controls notice the scale)
                let s = self.ui.scale.max(1.0);
                let (fp, lh) = (self.font_px() * s, self.line_h() * s);
                if let Some(view) = self.view.as_mut() { view.buffer.lines.clear(); view.buffer.set_metrics(Metrics::new(fp, lh)); }
                self.dirty = true;
                false // the window's own handling still runs
            }
            WindowEvent::CursorLeft { .. } => { self.dirty |= self.hover_tip_gone() | self.lang_box_left() | self.editor_token_left() | self.bars_hover(None); false }
            WindowEvent::Focused(false) => {
                self.dirty |= self.ui.tab_drag.take().is_some_and(|d| d.moving);
                self.ui.dragging = false;
                self.ui.drag_origin = None;
                self.ui.drag_moved = false;
                self.ui.tx_drag_anchor = None;
                false
            } // the release of a held tab may go to the window that took the focus: the drag ends here
            WindowEvent::ModifiersChanged(m) => {
                self.ui.mods = m.state();
                true
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.ui.mouse = (position.x, position.y);
                self.browser_move(); self.terminal_drag();
                self.dirty |= self.tab_drag_move();
                self.browser_pointer();
                self.dirty |= self.bars_hover(Some((position.x as f32, position.y as f32))) | self.hover_moved() | self.hover_tip_moved() | self.back_hover_moved() | self.path_hover_moved() | self.limits_hover_moved() | self.lang_box_hover_moved() | self.toolbar_hover_moved() | self.file_link_moved() | self.editor_token_moved() | self.numbers_hover_moved() | self.reports_hover_moved();
                if self.bars_drag(position.y as f32) || self.files_edit_mouse_drag(position.x as f32, position.y as f32) || self.ed_mouse_drag(position.x as f32, position.y as f32) {
                    return true;
                }
                self.main_mouse_drag(position.x as f32, position.y as f32);
                true
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                let (x, y) = (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32);
                if *state == ElementState::Pressed {
                    self.ui.flash = None;
                    self.dirty |= self.hover_tip_pressed();
                    let hit = self.ui.controls.hit_at(x, y);
                    if !matches!(&hit, Some(Action::Session(_) | Action::Tab(_) | Action::Toolbar("chat_verbosity"))) { self.ui.clicked = None; }
                    if !matches!(hit, Some(Action::Item(..) | Action::Menu(_) | Action::Toolbar("copy"))) && (self.ui.menu_open.is_some() || hit.is_some() || !self.ed.contains(x, y)) { self.ed.clear_selection(); } // the menus and the Copy button act on the selection (Copy, Cut): a click on them keeps it (M22-P04a, M28-P09)
                    if self.chatmenu_click(hit.clone()) || self.lang_box_press(&hit) || (self.ui.menu_open.is_none() && self.panel_bar_press(&hit, x, y)) || (matches!(hit, None | Some(Action::ModalBackdrop | Action::OverChat(_))) && self.card_name_press(false)) {
                    } else if let Some(open) = self.ui.menu_open {
                        match hit {
                            Some(Action::Item(m, i)) => self.menu_row_run(m, i),
                            Some(Action::Menu(m)) if m == open => self.menu_close(),
                            Some(Action::Menu(m)) => self.menu_open_at(m),
                            _ => self.menu_close(), // a click elsewhere only closes the menu
                        }
                    } else if self.host_popup_click(hit.clone()) || self.sidebar_popup_click(hit.clone()) || self.wizard_host_popup_click(hit.clone()) || self.limits_click(&hit) {
                    } else {
                        if !matches!(&hit, Some(Action::SidebarFilter)) { self.ui.sidebar.filter_focused = false; }
                        match hit {
                            Some(ref a) if self.auto_click(a) || self.llm_click(a) || self.sandbox_click(a) || self.path_click(a) || self.sidebar_click(a) || self.wizard_click(a) || self.account_click(a) || self.signin_click(a) || self.choices_click(a) || self.board_click(a) || self.over_chat_click(a) => {}
                            Some(Action::Menu(m)) => self.menu_open_at(m),
                            Some(Action::Toolbar(id)) => self.toolbar_click(id),
                            Some(Action::Tab(id)) => { self.tab_drag_arm(&id, x, y); self.row_click(id) }
                            Some(Action::Session(id)) => self.row_click(id),
                            Some(Action::CloseTab(id)) => self.close_tab_by_id(id),
                            Some(Action::CallTab(cid)) if cid.is_empty() => self.open_call_page(),
                            Some(Action::CallTab(cid)) => self.open_call_tab(&cid),
                            Some(Action::CallName(sid)) => self.write_call_name(&sid),
                            Some(Action::CallHangup) => self.hangup_active_call(),
                            Some(Action::CallJumpSession(sid)) => self.switch_to(&sid),
                            Some(Action::MentionItem(i)) => { let _ = self.complete_mention_index(i); }
                            Some(Action::TabScroll(d)) => self.step_tab_scroll(d),
                            Some(Action::BrowserTab(id)) => self.browser_activate(&id),
                            Some(Action::CloseBrowserTab(id)) => self.browser_close_ui(&id), Some(Action::TerminalTab(id)) => self.terminal_activate(&id), Some(Action::CloseTerminalTab(id)) => self.terminal_close_ui(&id),
                            Some(Action::DashboardTab) => self.dashboard_tab_activate(),
                            Some(Action::CloseDashboardTab) => self.dashboard_tab_close(),
                            Some(Action::SearchTab) => self.words_tab_activate(),
                            Some(Action::CloseSearchTab) => self.words_tab_close(),
                            Some(Action::FileTab) => self.files_tab_activate(),
                            Some(Action::CloseFileTab) => self.files_tab_close(),
                            Some(Action::FocusSessionDir) => self.focus_active_session_dir(),
                            Some(Action::Context(id)) => self.context_open(&id),
                            Some(Action::Allow) => self.answer_approval(true),
                            Some(Action::Deny) => self.answer_approval(false),
                            Some(Action::ReadCard) => self.card_open(),
                            Some(Action::AutoDecide(_) | Action::AutoLeft | Action::AccountAct(_) | Action::LoginAct(_) | Action::SignIn(_) | Action::ChatMenuItem(_) | Action::ChoiceModel(_) | Action::ChoiceEffort(_) | Action::ChoiceWho(_) | Action::BoardTab(_) | Action::OverChat(_) | Action::ProviderPick(_) | Action::ModalBackdrop | Action::LlmScan | Action::LlmClose | Action::LlmAllUsers | Action::LlmMore | Action::LlmHostPrev | Action::LlmHostNext | Action::LlmHostPopup | Action::LlmHostItem(_) | Action::LlmPick(_) | Action::SandboxAct(_) | Action::SandboxPick(_) | Action::WizardPick(_) | Action::WizardChoose(..) | Action::WizardChipStep(..) | Action::WizardHostPopup | Action::WizardHostItem(_) | Action::PathCopy | Action::PathReveal | Action::LimitsClick(_) | Action::LimitsPopover | Action::LimitsOpenUrl(_) | Action::LimitsRefresh(_) | Action::LimitsReset(..) | Action::LanguageBox | Action::LanguageItem(_)) => {}
                            Some(Action::StopRealScreen) => self.stop_real_screen(),
                            Some(Action::StopTurn) => self.turn_stop(),
                            Some(Action::StepBack) => self.step_back(),
                            Some(Action::Files(spot)) => self.files_spot(spot),
                            Some(Action::Item(..) | Action::HostItem(..) | Action::SidebarHostItem(..) | Action::SidebarTab(..) | Action::SidebarHost | Action::SidebarDotfiles | Action::SidebarRefresh | Action::SidebarNewHere | Action::SidebarFilter | Action::SidebarFilterClear | Action::SidebarParent | Action::SidebarEntry(..) | Action::SidebarChatEntry(..) | Action::SidebarPage(..) | Action::SidebarNavBack | Action::SidebarNavForward | Action::SidebarBookmarkToggle | Action::SidebarBookmarksBtn | Action::SidebarBookmarkItem(..) | Action::SidebarBookmarkRemove(..) | Action::DirMenuItem(..)) => {}
                            None if x < self.effective_list_w(self.ui.scale) as f32 => {}
                            None if self.browser_mouse_button(true) || self.terminal_mouse_button(true) => {}
                            None if self.chat_bar_press(x, y) || self.newest_press(x, y) || self.helpers_press(x, y) || self.tasks_press(x, y) || self.goal_press(x, y) || self.files_edit_mouse_press(x, y) || self.ed_mouse_press(x, y) => {}
                            None => self.main_mouse_press(x, y),
                        }
                    }
                    self.dirty = true;
                } else {
                    self.tab_drag_drop();
                    if !self.browser_mouse_button(false) && !self.terminal_mouse_button(false) && !self.files_edit_mouse_release() { if !self.bars_release() { self.main_mouse_release(); } }
                }
                true
            }
            WindowEvent::MouseInput { state, button, .. } if *button != MouseButton::Left => { self.dirty |= *state == ElementState::Pressed && self.hover_tip_pressed(); self.lang_box_button(*state) || self.dirmenu_button(*state, *button) || self.chatmenu_button(*state, *button) || self.browser_other_button(*state, *button) || self.middle_press(*state, *button) } // the middle button over the box pastes the primary selection
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = self.wheel_lines(delta);
                if self.lang_box_covers(self.ui.mouse.0 as f32, self.ui.mouse.1 as f32) || self.mention_wheel(lines) || self.helpers_wheel(lines) || self.tasks_wheel(lines) || self.browser_wheel(delta) || self.terminal_wheel(delta) || self.llm_wheel(lines) || self.wizard_host_popup_wheel(lines) { return true; }
                if !self.sidebar_wheel(lines) && !self.files_wheel(lines) && !self.card_wheel(lines) { self.scroll_rows(lines); }
                true
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                self.dirty |= self.ui.flash.is_some();
                (self.ui.flash, self.ui.clicked) = (None, None);
                if self.tab_drag_key(event) || self.chatmenu_key(event) || self.lang_box_key(event) || self.sandbox_key(event) || self.browser_hotkey(event) || self.terminal_hotkey(event) || self.llm_key(event) || self.real_screen_hotkey(event) || self.menu_key(event) || self.sidebar_key(event) || self.panel_key(event) || self.search_key(event) || self.paste_key(event) || self.approval_key(event) || self.call_hotkey(event) || self.mention_key(event) || self.helpers_key(event) || self.tasks_key(event) || self.edit_key(event) || self.nav_key(event) {
                    return true;
                }
                let ctrl = self.ui.mods.control_key() && !self.ui.mods.alt_key();
                let chord = ctrl && self.ui.mods.shift_key();
                let letter = super::key_letter(event);
                match &event.logical_key {
                    _ if ctrl && letter == Some('c') => {
                        if !event.repeat { self.copy_selection(); }
                        true
                    }
                    Key::Named(NamedKey::Insert) if ctrl && !self.ui.mods.shift_key() => {
                        if !event.repeat { self.copy_selection(); }
                        true
                    }
                    _ if chord && letter == Some('p') => {
                        if !event.repeat { self.capture_to_input(); }
                        true
                    }
                    Key::Named(NamedKey::Escape) => {
                        self.on_escape(event.repeat);
                        true
                    }
                    Key::Named(NamedKey::PageUp) => { self.scroll_page(true); true }
                    Key::Named(NamedKey::PageDown) => { self.scroll_page(false); true }
                    Key::Named(NamedKey::End) => { self.to_newest(); true }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    /// Go to a session: its view is attached, the one before is detached (its draft stays with it).
    pub(crate) fn switch_to(&mut self, id: &str) {
        self.words_clear_lit_if_other(id);
        self.park_active_call_draft();
        self.tab_opened_again(id);
        (self.ui.scroll, self.ui.scroll_cut) = (0, 0);
        self.ui.sel = None;
        self.ui.tx_sel = None;
        self.ui.tx_drag_anchor = None;
        self.ui.behind = false;
        self.ui.history_pending = false;
        self.ui.chat_bar.want = None;
        self.show(id, None);
        self.sync_active_tab_scroll();
        self.remember_session_view(id);
        self.sidebar_sync_to_active_session();
        if self.ui.search.open && !self.ui.search.scope_all && self.ui.search.pending_jump.is_none() && !self.ui.search.query.is_empty() {
            self.run_search();
        }
        self.dirty = true;
    }

    pub(crate) fn on_escape(&mut self, repeat: bool) {
        if self.ui.sel.is_some() || self.ui.tx_sel.is_some() {
            self.ui.sel = None; // Esc with a selection only drops the selection
            self.ui.tx_sel = None;
            self.ui.tx_drag_anchor = None;
        } else if self.ed.clear_selection() {
        } else if self.drop_chip() || !self.preedit.is_empty() || repeat { // a picture waiting in the box goes first; a key held down does one thing
        } else if self.ui.limits.close() {
            // Dismiss an open bottom-bar quota popover before closing companions, stopping a turn, or leaving the session (`M33-P94`)
        } else if self.close_ncue() || self.close_dcue() {
            // While a companion window (ncue/dcue) is open, Esc closes it first without interrupting a running turn or leaving the session (`M33-P90`, `M33-P93`)
        } else if !self.ed.is_empty() {
        } else if self.turn_runs() {
            self.turn_stop(); // the session works: Esc ends the turn and nothing else (`M31-P07r`)
        } else if self.active_call_open() || !self.session.is_empty() {
            self.go_start(); // an empty input line: back to the start screen (the session keeps running)
        }
        self.dirty = true;
    }

    /// Back to the start screen: no session is shown, nothing is ended.
    pub(crate) fn go_start(&mut self) {
        self.ui.words.lit_session = None;
        self.park_active_call_draft();
        (self.ui.scroll, self.ui.scroll_cut) = (0, 0);
        self.ui.sel = None;
        self.ui.tx_sel = None;
        self.ui.tx_drag_anchor = None;
        self.ui.behind = false;
        self.ui.history_pending = false;
        self.hide();
        self.remember_start_view();
        self.dirty = true;
    }

    /// Ctrl+Tab and Ctrl+Shift+Tab: next and previous session of the list (wrapping); Alt+1..9: the session with that number.
    pub(crate) fn nav_key(&mut self, event: &winit::event::KeyEvent) -> bool {
        if self.ui.numbered.is_empty() {
            return false;
        }
        let ids = self.ui.numbered.clone();
        let target = match &event.logical_key {
            Key::Named(NamedKey::Tab) if self.ui.mods.control_key() => {
                if !event.repeat {
                    self.panel_close();
                    self.step_session(if self.ui.mods.shift_key() { -1 } else { 1 });
                }
                return true;
            }
            Key::Character(c) if self.ui.mods.alt_key() && !self.ui.mods.control_key() => c.chars().next().and_then(|d| d.to_digit(10)).filter(|d| *d >= 1).map(|d| d as usize - 1).filter(|i| *i < ids.len()),
            _ => None,
        };
        match target {
            Some(i) if !event.repeat => {
                self.panel_close();
                if ids[i] != self.session {
                    self.switch_to(&ids[i]);
                }
                true
            }
            Some(_) => true,
            None => false,
        }
    }

    /// The next (or previous) session of the list, wrapping; the first (or last) when none is shown.
    pub(crate) fn step_session(&mut self, delta: isize) {
        let ids = self.ui.numbered.clone();
        let n = ids.len() as isize;
        if n == 0 {
            return;
        }
        let here = ids.iter().position(|id| *id == self.session).map(|i| i as isize);
        let i = match (here, delta > 0) {
            (None, true) => 0,
            (None, false) => n - 1,
            (Some(i), _) => (i + delta).rem_euclid(n),
        };
        if ids[i as usize] != self.session {
            self.switch_to(&ids[i as usize]);
        }
    }

    fn line_at(&self, y: f32) -> Option<usize> {
        self.ui.hit_lines.iter().find(|l| y >= l.0 && y < l.1).map(|l| l.2)
    }

    // ------------------------------------------------------------------ the model, for tests and inspection
    pub(crate) fn ui_dump(&self) {
        let rows = self.rows_dump_json();
        let view = self.view.as_ref();
        let causes: serde_json::Map<String, Value> = Cause::ALL.iter().zip(self.ui.stats.causes).map(|(c, n)| (c.name().to_string(), json!(n))).collect();
        let frame = json!({
            "frames": self.ui.stats.frames, "total_us": self.ui.stats.total_us, "layout_us": self.ui.stats.layout_us, "paint_us": self.ui.stats.paint_us,
            "present_us": self.ui.stats.present_us, "last_us": self.ui.stats.last_us, "lines_shaped": self.ui.faces.lines, "lines_exact": self.ui.faces.exact,
            "words_exact": self.ui.faces.w_old, "probes": self.ui.faces.probes, "label_shapes": self.ui.controls.shapes, "kept_rows": self.ui.stats.kept_rows, "listings": self.ui.stats.listings, "listing_wanted": self.ui.stats.listing_wanted, "listing_drawn": self.ui.stats.listing_drawn,
            "scroll_step": !self.ui.no_scroll_step, "causes": causes,
        });
        let layout = json!({
            "list_w": self.effective_list_w(self.ui.scale),
            "window_size": self.window.as_ref().map(|w| [w.inner_size().width, w.inner_size().height]),
            "maximized": self.window.as_ref().is_some_and(|w| w.is_maximized()),
            "maximized_requested": self.ui.maximized_requested,
            "rows": self.ui.controls.hits.iter().filter_map(|h| match &h.action { Action::Session(id) => Some(json!([h.rect[1], h.rect[3], id])), _ => None }).collect::<Vec<_>>(),
            "dim": self.ui.controls.dimmed,
            "allow": self.ui.controls.hits.iter().find(|h| h.action == Action::Allow).map(|h| h.rect),
            "deny": self.ui.controls.hits.iter().find(|h| h.action == Action::Deny).map(|h| h.rect),
            "lines": self.ui.hit_lines.iter().map(|l| json!([l.0, l.1, l.2])).collect::<Vec<_>>(), "chat_top": self.ui.composed.as_ref().map(|c| c.top), // M24-P11f: where the conversation starts, under the border
        });
        let settings = json!({"clipboard_write": self.ui.clipboard_write, "agent_panes": !self.ui.agent_panes_off && self.ui.agent_panes_paused.is_none(), "pane_cues": self.ui.pane_cues.iter().map(|c| json!({"tab": c.tab, "by": c.by, "did": c.did})).collect::<Vec<_>>(), "notifications": !self.ui.notifications_off, "group_by": if self.ui.group_by_workspace { "workspace" } else { "account" }, "font_px": self.font_px() as i64, "show_events": self.ui.show_events, "chat_verbosity": if self.ui.chat_detail { "detail" } else { "chat" }});
        let shown_lines = self.shown_lines_dump();
        let memory = json!({"total": memrow::total(&self.ui.rows, &self.ui.mem), "hover": self.ui.mem.hover});
        let mut dump = json!({
            "ev": "ui", "rows": rows, "selected": self.session, "header": self.header_text(), "activity_line": self.status_line(self.full_panel_view().is_some()).unwrap_or_default(),
            "approval_bar": self.approval_row_any_panel().and_then(|r| r.approvals.first().map(|(id, prompt)| format!("approval {id}: {prompt}"))),
            "card_seen": self.ui.card_seen.is_some(), "card_ready": self.card_ready(),
            "scroll": self.ui.scroll, "behind": self.ui.behind, "lines_buffered": view.map_or(0, |v| v.lines.len()), "shown_lines": shown_lines,
            "first_seq": view.and_then(|v| v.lines.front().map(|l| l.0)), "history_requests": self.ui.history_requests, "history_lines": self.ui.history_lines,
            "visible": [self.ui.window_span.0, self.ui.window_span.1], "selection": self.selection_text(), "copied": self.ui.copied,
            "panel": self.panel_json(), "menu": self.menu_json(), "toolbar": self.toolbar_json(), "tabs": self.tabs_json(), "telemetry": self.telemetry_json(), "sidebar": self.sidebar_json(), "calls": self.calls_json(), "mention_popup": self.mention_popup_json(), "frame": frame,
            "path_bar": self.path_bar_json(), "language_box": self.lang_box_json(), "hint": self.hint_text(1200 * 2, 1.0), "list_text": self.ui.list_sig, "window_title": self.desired_window_title(),
            "search": self.search_json(), "memory": memory, "settings": super::pane_cue::with_pause(settings, self.ui.agent_panes_paused), "workspace_state": self.workspace_state_json(), "real_screen": self.real_screen_json(),
            "input": self.shown_input(), "editor": self.editor_json(),
            "start_screen": if self.ui.panel.is_none() && self.session.is_empty() && !self.active_call_open() { self.start_lines().join("\n") } else { String::new() },
            "layout": layout,
        });
        dump["drag"] = self.ui.drag.json(); dump["look"] = self.look_json(); dump["state_line"] = self.ui.said.json(); dump["tip"] = self.hover_tip_json();
        dump["screen"] = json!(self.screen_dump()); dump["turn_stop"] = self.turn_stop_json(); dump["fill"] = json!([self.ui.fill.0, self.ui.fill.1]); dump["unfilled"] = json!(self.ui.unfilled); dump["chat_bar"] = self.chat_bar_json(); dump["newest"] = self.newest_json(); dump["helpers"] = self.helpers_json(); dump["tasks"] = self.tasks_json(); dump["limits"] = self.limits_json(); dump["goal"] = self.goal_json(); dump["history_pending"] = json!(self.ui.history_pending); dump["chatmenu"] = self.chatmenu_json(); dump["continue"] = self.continue_json(); dump["signin"] = self.signin_json(); dump["browser"] = self.browser_json(); dump["terminal"] = self.terminal_json(); dump["sandbox"] = self.sandbox_json(); dump["times"] = self.ui.times.json(); dump["blocks"] = self.ui.block_fold.json(&self.session, self.ui.sel); dump["theme"] = self.ui.theme.json(); dump["links"] = self.file_link_json();
        println!("{dump}");
        let _ = std::io::stdout().flush();
        let _ = json_escape; // (kept for the line-oriented commands)
    }

    // ------------------------------------------------------------------ drawing
    pub(crate) fn draw_ui(&mut self) {
        let started = Instant::now();
        let Some(window) = self.window.clone() else { return };
        let size = window.inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else { return };
        let Some(mut surface) = self.ui.surface.take() else { return };
        let mut drawn = None;
        if surface.resize(w, h).is_ok() {
            if let Ok(mut buf) = surface.buffer_mut() {
                let age = buf.age();
                if let Some((laid_out, painted)) = self.compose(&mut buf, w.get() as usize, h.get() as usize, age) {
                    window.pre_present_notify();
                    drawn = Some((laid_out, painted, buf.present().is_ok()));
                }
            }
        }
        self.ui.surface = Some(surface);
        self.fill_older();
        let Some((laid_out, painted, presented)) = drawn else { return };
        if !presented {
            self.ui.composed = None; // what the buffer holds is not known
        }
        self.card_frame(presented);
        self.browser_after_paint(); self.terminal_after_paint();
        let done = Instant::now();
        let us = |a: Instant, b: Instant| b.duration_since(a).as_micros() as u64;
        let stats = &mut self.ui.stats;
        stats.frames += 1;
        stats.listing_drawn = stats.listings;
        stats.layout_us += us(started, laid_out);
        stats.paint_us += us(laid_out, painted);
        stats.present_us += us(painted, done);
        stats.last_us = us(started, done);
        stats.total_us += stats.last_us;
    }

}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/ui_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/ui_pixels_tests.rs"]
mod pixels_tests;

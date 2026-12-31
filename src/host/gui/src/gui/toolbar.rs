//! Top menu bar and clickable primary-action toolbar (`M04-P01`).
//!
//! Draws both the top menu bar (`File`, `Session`, `View`, `Help`) and the action toolbar beneath it,
//! plus any open dropdown menu on top, keeping `ui.rs` compact and exposing exact hit-boxes in `ui_dump()["toolbar"]`.

use cosmic_text::{Color, SwashCache};
use serde_json::{json, Value};

use super::super::controls::{self, Action};
use super::icons::{self, Icon};
use super::super::menu::{Cmd, MenuRow, RowKind, TITLES};
use super::super::App;

#[path = "picker.rs"]
mod picker;
#[path = "wizard_cards.rs"]
mod wizard_cards;
#[path = "account_cards.rs"]
mod account_cards;
#[path = "login_cards.rs"]
mod login_cards;
#[path = "choices_cards.rs"]
mod choices_cards;
#[path = "board_cards.rs"]
pub(crate) mod board_cards;
mod numbers_paint;
mod reports_paint;
#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/toprows_tests.rs"]
mod toprows_tests;

pub struct ToolBtn {
    pub label: String,
    pub id: &'static str,
    pub cmd: Cmd,
    pub active: bool,
    pub reason: Option<&'static str>,
    /// An icon button (`M22-P04`): square, drawn by the window; `label` is its word (the state, the hover line). `None`: a text button.
    pub icon: Option<Icon>,
    /// A gap of half an icon's width before this button: it starts a group of the bar (`M27-P04`: Account, Bot and New session, Search words and Open browser, Dashboard).
    pub gap_before: bool,
    /// The button stays at the right edge of the bar and is not one of the groups (the theme, `M27-P04`).
    pub at_right: bool,
}

#[derive(Default)]
pub struct ToolbarGeom {
    pub rects: Vec<[f32; 4]>,
    /// The names of the buttons of `rects`, in step with it: the buttons of the frame the window drew last. The row of buttons changes between two frames (Copy is there only while something is marked),
    /// so a box, a press and the pointer are tied to a button by its name and never by its place in the row (`M28-P09`).
    pub ids: Vec<&'static str>,
    pub host_items: Vec<(usize, [f32; 4])>,
    /// The button the pointer is over (its word is shown beside the buttons).
    pub hover: Option<&'static str>,
    /// The icons of the wizard's first step as the window drew them last, and the one the pointer is over (`M22-P04b`, see `picker.rs`).
    pub tiles: Vec<[f32; 4]>,
    pub tile_hover: Option<usize>,
    /// The boxes of the wizard's second and third step as the window drew them last: for each row's line, `(item_index, rect)` (`M22-P07`, see `wizard_cards.rs`).
    pub cards: Vec<(usize, Vec<(usize, [f32; 4])>)>,
    /// Wizard Local LLM Host row controls (`<`, `All (N) v`, `>`) and open dropdown items (`M29-P05`).
    pub wizard_host_prev: Option<[f32; 4]>,
    pub wizard_host_btn: Option<[f32; 4]>,
    pub wizard_host_next: Option<[f32; 4]>,
    pub wizard_host_items: Vec<(usize, [f32; 4])>,
    /// The cards of the account list as the window drew them last (`M24-P03`); the pictures of an account's page are in `tiles`.
    pub acct: Vec<[f32; 4]>,
    /// The boxes and buttons of the sign-in screen as the window drew them last, by name (`M25-P13`, see `login_cards.rs`); empty when it painted none.
    pub login: Vec<(&'static str, [f32; 4])>,
    /// The cards of the models and the pictures of the efforts of the window `Model and effort` as it drew them last: the row (`model` or `effort`), the index in the program's list and the box (`M25-P14b`, see `choices_cards.rs`).
    pub choices: Vec<(&'static str, usize, [f32; 4])>,
    /// The boxes of the board as the window drew them last: the part (`tab`), its index and its box (`M27-P04c`, see `board_cards.rs`).
    pub board: Vec<(&'static str, usize, [f32; 4])>,
    /// The places of the files window as it was drawn last, and the one the pointer is over (`M32`, see `files_paint.rs`).
    pub files: Vec<(super::controls::FileSpot, [f32; 4])>,
    pub file_hover: Option<super::controls::FileSpot>,
}

impl ToolbarGeom {
    /// The box of the button `id` in the frame the window drew last; none when that frame had no such button or no room for it.
    pub(crate) fn rect_of(&self, id: &str) -> Option<[f32; 4]> {
        let at = self.ids.iter().position(|drawn| *drawn == id)?;
        self.rects.get(at).copied().filter(|r| r[2] > r[0])
    }
}

/// The height of a text button of the toolbar (the Files panel's words): one line and a pixel, as the icons were before `M24-P09`.
fn text_button_h(s: f32, line_h: f32) -> f32 {
    line_h * s + s
}

/// The side of an icon button (`M24-P09`, the owner's word of 2026-11-25): twice what it was, in width and in height. The window draws the icon the height of the second block of the top rows
/// less 3 units above and below (`top_rows`, `M24-P11g`); the tests pin that this is the number.
#[cfg(test)]
fn icon_side(s: f32, line_h: f32) -> f32 {
    2.0 * text_button_h(s, line_h)
}

/// The rectangle of a toolbar button at `x` of width `w` in a row that starts at `y` and is `side` high: an icon is a square of `w` (the whole row at its full size), a text button keeps its own height `text_h`, both centred in the row
/// (`M24-P09`: the owner asked for the icons to grow, not the words).
pub(super) fn button_rect(icon: bool, x: f32, w: f32, y: f32, side: f32, text_h: f32) -> [f32; 4] {
    // an icon is a square of its width (the whole row when the row has the room, `icon_fit`), a text button keeps its own height
    let h = if icon { w.min(side) } else { text_h.min(side) };
    let top = y + (side - h) * 0.5;
    [x, top, x + w, top + h]
}

/// The rows at the top of the window (`M24-P11g`, the owner's words of 2026-11-26): the menu bar at the right and the tabs of the left column are one row high (`first`), and under it the row of
/// icons at the right and the two rows of the left column (the nav row and the host row, in the Chats tab the host row and the filter row) are one block high (`second`), so that the line under
/// the first row and the line under the block run across the window at one height. `row` is the height of a row of the block (a text button's), `gap` what is above, between and below the rows.
/// `lh` is the height of a line in physical pixels (`line_h * s`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TopRows {
    pub first: f32,
    pub row: f32,
    pub gap: f32,
    pub second: f32,
}

pub(crate) fn top_rows(s: f32, lh: f32) -> TopRows {
    let (row, gap) = (lh + s, 2.0 * s);
    TopRows { first: lh + 6.0 * s, row, gap, second: 2.0 * row + 3.0 * gap }
}

/// Returns `(menu_h, total_top_h)` in physical pixels (`(0.0, 0.0)` when `--menu` is off). The menu bar is the height of the left column's tabs and the toolbar row is the height of the two rows under
/// them (`top_rows`, `M24-P11g`): the icon is its side with 3 units of the scale above and below.
pub fn bar_heights(menu_shown: bool, scale: f32, line_h: f32) -> (f32, f32) {
    if !menu_shown {
        return (0.0, 0.0);
    }
    let s = scale.max(1.0);
    let rows = top_rows(s, line_h * s);
    (rows.first, rows.first + rows.second)
}

/// The band behind the second block of the left column (`M24-P11g`): the nav row and the host row (in the Chats tab the host row and the filter row) stand on the toolbar's own tone, and the line
/// under it is the toolbar's line, at the height of the line under the icons at the right.
pub(crate) fn draw_left_block(buf: &mut [u32], width: usize, height: usize, x_right: f32, tab_y1: f32, rows: TopRows) {
    let bottom = tab_y1 + rows.second;
    controls::fill(buf, width, height, [0.0, tab_y1, x_right, bottom], 0xFF16_1D27);
    controls::fill(buf, width, height, [0.0, bottom - 1.0, x_right, bottom], 0xFF2B_3440);
}

/// How the toolbar's row is spaced, as `(padding of a text button, gap between buttons)` in units of the scale. `widths` are the widths of the buttons before padding (an icon is its side, a text
/// button its text), `texts` how many of them are text buttons, `room` the width from the first button to the right edge. At the usual spacing when the row fits; when it does not the padding and
/// the gap are tightened first, so that a large text size does not hide the buttons at the end of the row (the page buttons of the Files panel) before it has to (`M22-P04b`: the account icon).
pub(super) fn toolbar_spacing(widths: &[f32], texts: usize, room: f32, s: f32) -> (f32, f32) {
    let need = |pad: f32, gap: f32| widths.iter().sum::<f32>() + texts as f32 * pad * s + widths.len().saturating_sub(1) as f32 * gap * s;
    if need(14.0, 5.0) <= room { (14.0, 5.0) } else { (6.0, 3.0) }
}

/// The width of an icon button when the row is narrow (`M24-P09`): its full side while the row fits at the tightest spacing, else smaller, as small as `least` (the old side), so that the
/// buttons at the end of the row (the Files panel's page buttons) are not pushed out by the bigger icons. `text_widths` is the sum of the text buttons' texts, `texts` their number, `room` the
/// width from the first button to the right edge.
pub(super) fn icon_fit(full: f32, least: f32, icons: usize, text_widths: f32, texts: usize, room: f32, s: f32) -> f32 {
    if icons == 0 {
        return full;
    }
    let rest = text_widths + texts as f32 * 6.0 * s + (icons + texts).saturating_sub(1) as f32 * 3.0 * s;
    if icons as f32 * full + rest <= room {
        return full;
    }
    ((room - rest) / icons as f32).floor().clamp(least.min(full), full)
}

/// The ground of an icon, a little different for each group: light-green Accounts, teal New session, external tools, Dashboard, word search, view controls.
pub(super) fn ground(id: &str) -> u32 {
    match id {
        "accounts" => 0xFF2D_4220,
        "new_session" => 0xFF20_383A,
        "new_browser" | "new_terminal" => 0xFF30_2E48,
        "dashboard" => 0xFF42_3724,
        "ncue" => 0xFF20_3846,
        "dcue" => 0xFF20_3D36,
        "words" => 0xFF25_3545,
        "call_tab" | "voice" | "fold_answers" | "chat_verbosity" | "theme" => 0xFF2C_2F34,
        _ => 0xFF23_2E3E,
    }
}

/// Where the button of the Dashboard begins (the owner's words of 2026-12-27: in the middle of the window, so that it is told apart and easy to press): `wide` in the middle of `width`, or right after
/// the icons, which end at `icons_end`, where the middle is theirs. `texts` are the widths of the text buttons that follow, which go round it. `None`: they would not fit any more before `stop`.
pub(super) fn dashboard_at(width: f32, wide: f32, icons_end: f32, texts: &[f32], gap: f32, stop: f32) -> Option<f32> {
    let at = ((width - wide) * 0.5).max(icons_end).round();
    let mut x = icons_end;
    for w in texts {
        x = around(x, *w, at, wide, gap) + w + gap;
    }
    (at + wide <= stop && x - gap <= stop).then_some(at)
}

/// Where a button of width `w` goes that would begin at `x`: past the Dashboard when it would touch it.
fn around(x: f32, w: f32, at: f32, wide: f32, gap: f32) -> f32 {
    if x + w + gap > at && x < at + wide + gap { at + wide + gap } else { x }
}

/// Tracks a single companion GUI (`ncue` or `dcue`) launched from the toolbar so clicking again toggles it closed (`M33-P90`, `M33-P93`).
#[derive(Default)]
pub struct CompanionState {
    pub(crate) child: Option<std::process::Child>,
}

impl CompanionState {
    pub(crate) fn is_open(&self) -> bool { self.child.is_some() }

    pub(crate) fn poll_exited(&mut self) -> bool {
        let done = self.child.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(Some(_)) | Err(_)));
        if done { self.child = None; }
        done
    }

    pub(crate) fn close(&mut self) -> bool {
        self.poll_exited();
        let Some(child) = self.child.take() else { return false };
        stop_companion_child(child);
        true
    }
}

impl Drop for CompanionState {
    fn drop(&mut self) {
        if let Some(child) = self.child.take() { stop_companion_child(child); }
    }
}

#[cfg(windows)]
fn hide_console(cmd: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
}

#[cfg(not(windows))]
fn hide_console(_cmd: &mut std::process::Command) {}

fn stop_companion_child(mut child: std::process::Child) {
    std::thread::spawn(move || {
        let mut grace = {
            #[cfg(unix)]
            {
                let mut c = std::process::Command::new("kill");
                c.args(["-TERM", &child.id().to_string()]);
                c
            }
            #[cfg(windows)]
            {
                let mut c = std::process::Command::new("taskkill");
                c.args(["/PID", &child.id().to_string()]);
                hide_console(&mut c);
                c
            }
        };
        let _ = grace.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(400);
        while std::time::Instant::now() < deadline {
            if matches!(child.try_wait(), Ok(Some(_)) | Err(_)) { return; }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let _ = child.kill();
        let _ = child.wait();
    });
}

impl App {
    /// The folder the Dashboard acts on: the folder of the open session, else the folder the Directories tab shows. None for a session with no folder, on another machine, or in global scope.
    pub(crate) fn project_dir(&self) -> Option<String> {
        if let Some(row) = self.selected_row() {
            if !row.ssh_host.is_empty() {
                return None;
            }
            let dir = if row.worktree_repo.is_empty() { row.cwd.as_str() } else { row.worktree_repo.as_str() };
            return (!dir.is_empty()).then(|| dir.to_string());
        }
        let sidebar = &self.ui.sidebar;
        (!sidebar.global_scope && sidebar.ssh_host.is_none() && !sidebar.cwd.is_empty()).then(|| sidebar.cwd.clone())
    }

    pub(crate) fn dashboard_reason(&self) -> Option<&'static str> {
        self.project_dir().is_none().then_some("open a session in a folder first")
    }

    fn caller_xy(&self) -> Option<String> {
        let w = self.window.as_ref()?;
        let pos = w.outer_position().ok()?;
        let size = w.outer_size();
        Some(format!("{},{}", i64::from(pos.x) + i64::from(size.width) / 2, i64::from(pos.y) + i64::from(size.height) / 2))
    }

    pub(crate) fn close_ncue(&mut self) -> bool { self.close_companion("ncue") }
    pub(crate) fn close_dcue(&mut self) -> bool { self.close_companion("dcue") }

    fn close_companion(&mut self, name: &str) -> bool {
        let closed = if name == "dcue" { self.ui.dcue.close() } else { self.ui.ncue.close() };
        if closed {
            self.ui.flash = Some(format!("Closed {name}."));
            self.dirty = true;
        }
        closed
    }

    pub(crate) fn open_ncue(&mut self) { self.open_companion("ncue", "NCUE_CALLER_XY"); }
    pub(crate) fn open_dcue(&mut self) { self.open_companion("dcue", "DCUE_CALLER_XY"); }

    fn open_companion(&mut self, name: &str, env_xy: &str) {
        if self.close_companion(name) { return; }
        let Some(bin) = super::super::voice::find_program(name) else {
            self.ui.flash = Some(format!("{name} not found on PATH"));
            self.dirty = true;
            return;
        };
        self.spawn_companion_with(name, env_xy, &bin);
    }

    #[cfg(test)]
    pub(crate) fn toggle_ncue_with(&mut self, bin: &std::path::Path) {
        if !self.close_ncue() { self.spawn_companion_with("ncue", "NCUE_CALLER_XY", bin); }
    }

    #[cfg(test)]
    pub(crate) fn toggle_dcue_with(&mut self, bin: &std::path::Path) {
        if !self.close_dcue() { self.spawn_companion_with("dcue", "DCUE_CALLER_XY", bin); }
    }

    fn spawn_companion_with(&mut self, name: &str, env_xy: &str, bin: &std::path::Path) {
        let mut cmd = std::process::Command::new(bin);
        cmd.arg("--fg").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        hide_console(&mut cmd);
        if let Some(xy) = self.caller_xy() { cmd.env(env_xy, xy); }
        match cmd.spawn() {
            Ok(child) => {
                if name == "dcue" { self.ui.dcue.child = Some(child); } else { self.ui.ncue.child = Some(child); }
                self.ui.flash = Some(format!("Opened {name}."));
            }
            Err(e) => self.ui.flash = Some(format!("{name} failed to start: {e}")),
        }
        self.dirty = true;
    }

    /// The toolbar: Accounts (light-green), New session (robot icon, adjacent with no gap), (Open browser, Open terminal), centered [Dashboard, ncue], and Search words + Relay + Voice + view controls at the right edge.
    pub(crate) fn toolbar_entries(&self) -> Vec<ToolBtn> {
        let icon_btn = |label: &str, id: &'static str, cmd: Cmd, icon: Icon| ToolBtn { label: label.into(), id, cmd, active: false, reason: None, icon: Some(icon), gap_before: false, at_right: false };
        let none_yet = self.ui.account_kinds.as_ref().is_some_and(Vec::is_empty);
        let mut accounts = icon_btn(if none_yet { "Accounts: none yet, add one to use Claude or Codex" } else { "Accounts" }, "accounts", Cmd::Accounts, Icon::Account);
        accounts.active = none_yet;
        let after_gap = |mut b: ToolBtn| {
            b.gap_before = true;
            b
        };
        let mut dashboard = icon_btn("Dashboard", "dashboard", Cmd::Dashboard, Icon::Dashboard);
        dashboard.reason = self.dashboard_reason();
        if let Some(word) = self.questions_word() {
            (dashboard.label, dashboard.active, dashboard.reason) = (word, true, None); // a question waits: the icon is lit, in every folder (`M31-P07m`)
        }
        let mut ncue = icon_btn(if self.ui.ncue.is_open() { "ncue monitor: open (click to close)" } else { "Open ncue monitor" }, "ncue", Cmd::Ncue, Icon::Ncue);
        ncue.active = self.ui.ncue.is_open();
        let mut dcue = icon_btn(if self.ui.dcue.is_open() { "dcue catalog: open (click to close)" } else { "Open dcue catalog" }, "dcue", Cmd::Dcue, Icon::Dcue);
        dcue.active = self.ui.dcue.is_open();
        // Account + New session (robot icon, adjacent), (Open browser, Open terminal), [Dashboard, ncue, dcue] in the middle, and Search words + Relay + Voice + view controls at the right edge
        let mut out = vec![
            accounts,
            icon_btn("New session", "new_session", Cmd::NewSession, Icon::Bot),
            after_gap(icon_btn("Open browser", "new_browser", Cmd::NewBrowser, Icon::Browser)),
            icon_btn("Open terminal", "new_terminal", Cmd::NewTerminal, Icon::Terminal),
            after_gap(dashboard),
            ncue,
            dcue,
        ];
        let in_files = self.ui.panel.as_ref().is_some_and(|p| p.step == super::super::panel::Step::Files);
        if in_files {
            let (has_prev, has_next) = self.files_page_nav_state();
            let hidden_label = if self.ui.show_hidden { "Hidden: on" } else { "Hidden: off" };
            let (host_label, host_active, host_reason) = self.files_host_toolbar_state();
            let new_here_reason = self.files_new_here_reason();
            let text = |label: String, id: &'static str, cmd: Cmd, active: bool, reason: Option<&'static str>| ToolBtn { label, id, cmd, active, reason, icon: None, gap_before: false, at_right: false };
            out.extend([
                text(host_label, "files_host", Cmd::CycleFilesHost, host_active, host_reason),
                text("+ New here".into(), "new_here", Cmd::NewInViewedDir, false, new_here_reason),
                text("Refresh".into(), "refresh_files", Cmd::RefreshFiles, false, None),
                text(hidden_label.into(), "toggle_hidden", Cmd::ToggleHiddenFiles, self.ui.show_hidden, None),
                text("< Prev".into(), "prev_page", Cmd::FilesPrevPage, false, if has_prev { None } else { Some("already on first page") }),
                text("Next >".into(), "next_page", Cmd::FilesNextPage, false, if has_next { None } else { Some("already on last page") }),
            ]);
        }
        if self.can_copy() {
            out.push(ToolBtn { label: "Copy".into(), id: "copy", cmd: Cmd::Copy, active: false, reason: None, icon: None, gap_before: false, at_right: false });
        }
        // Search words stands on the right just ahead of Call tab, separated from the view toggles by a group gap
        let mut words = icon_btn("Search words", "words", Cmd::Words, Icon::Search);
        words.at_right = true;
        out.push(words);
        // the relay icon, first of what says how the window looks (`M33-P15`, renamed in `M33-P87`): the Relay tab is shown or not
        let mut calls = after_gap(icon_btn(if self.ui.calls.hidden { "Relay tab: hidden" } else { "Relay tab: shown" }, "call_tab", Cmd::ToggleCallTab, Icon::Relay));
        calls.active = !self.ui.calls.hidden;
        calls.at_right = true;
        out.push(calls);
        // the telephone icon (`M33-P87`): on-demand live voice STT dictation into the chat composer
        let mut voice = icon_btn(self.ui.voice.label(), "voice", Cmd::ToggleVoice, Icon::Phone);
        voice.active = self.ui.voice.is_active();
        voice.at_right = true;
        out.push(voice);
        let mut fold_btn = icon_btn(
            if self.ui.block_fold.start_open { "Answers: expanded (all open)" } else { "Answers: folded (click to open)" },
            "fold_answers",
            Cmd::ToggleFoldAnswers,
            if self.ui.block_fold.start_open { Icon::Unfold } else { Icon::Fold },
        );
        fold_btn.active = !self.ui.block_fold.start_open;
        fold_btn.at_right = true;
        out.push(fold_btn);
        // the internal events lie over the chat view and leave its setting out of account: while they are shown the button says so and ends them, and the chat view is what it was (`M33-P60`)
        let (says, cmd, icon) = if self.ui.show_events {
            ("Internal events: shown (click to hide)", Cmd::ToggleEvents, Icon::ChatEvents)
        } else if self.ui.chat_detail {
            ("Chat view: detail (tools shown)", Cmd::ToggleChatVerbosity, Icon::ChatDetail)
        } else {
            ("Chat view: chat only (tools hidden)", Cmd::ToggleChatVerbosity, Icon::ChatOnly)
        };
        let mut verbosity = icon_btn(says, "chat_verbosity", cmd, icon);
        verbosity.active = self.ui.chat_detail || self.ui.show_events;
        verbosity.at_right = true;
        out.push(verbosity);
        let mut theme = icon_btn(&self.ui.theme.label(), "theme", Cmd::CycleTheme, self.ui.theme.icon());
        theme.at_right = true;
        out.push(theme);
        out
    }

    /// A press on the button `id` of the frame the window drew last. A button that is no longer one (the row changed since that frame) does nothing: it never becomes the press of another button.
    pub(crate) fn toolbar_click(&mut self, id: &str) {
        let entries = self.toolbar_entries();
        let Some(btn) = entries.iter().find(|b| b.id == id) else { return };
        let (cmd, label, reason) = (btn.cmd, btn.label.clone(), btn.reason);
        // the press that ends the internal events is remembered: one that follows it at once (a double click, or a conversation that is drawn late) is part of it and does not go on to the chat view, which would be kept (`M33-P60`)
        let again = cmd == Cmd::ToggleChatVerbosity && self.clicked_again(id);
        self.ui.clicked = (again || cmd == Cmd::ToggleEvents).then(|| (std::time::Instant::now(), id.to_string()));
        if again {
            return;
        }
        self.menu_close();
        self.close_files_host_popup();
        if let Some(why) = reason {
            self.ui.flash = Some(format!("{label}: {why}"));
            self.dirty = true;
            return;
        }
        if self.ui.panel.is_some()
            && !matches!(
                cmd,
                Cmd::NewSession
                    | Cmd::NewTerminal
                    | Cmd::Dashboard
                    | Cmd::Ncue
                    | Cmd::Dcue
                    | Cmd::Accounts
                    | Cmd::ToggleFoldAnswers
                    | Cmd::ToggleCallTab
                    | Cmd::ToggleVoice
                    | Cmd::ToggleChatVerbosity
                    | Cmd::ToggleEvents
                    | Cmd::CycleTheme
                    | Cmd::Words
                    | Cmd::Files
                    | Cmd::RefreshFiles
                    | Cmd::NewInViewedDir
                    | Cmd::FilesPrevPage
                    | Cmd::FilesNextPage
                    | Cmd::ToggleHiddenFiles
                    | Cmd::CycleFilesHost
                    | Cmd::Copy
            )
        {
            self.panel_close();
        }
        self.run_cmd(cmd);
        self.dirty = true;
    }

    /// Moves the hover to the button under the pointer; true when it changed (the window then redraws).
    pub(crate) fn toolbar_hover_moved(&mut self) -> bool {
        let (x, y) = (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32);
        let over = self.ui.toolbar_geom.rects.iter().filter(|_| !self.lang_box_covers(x, y)).position(|r| x >= r[0] && x < r[2] && y >= r[1] && y < r[3]).and_then(|at| self.ui.toolbar_geom.ids.get(at).copied());
        let tile = self.ui.toolbar_geom.tiles.iter().position(|r| x >= r[0] && x < r[2] && y >= r[1] && y < r[3]);
        let changed = over != self.ui.toolbar_geom.hover || tile != self.ui.toolbar_geom.tile_hover;
        (self.ui.toolbar_geom.hover, self.ui.toolbar_geom.tile_hover) = (over, tile);
        changed
    }

    pub(crate) fn host_popup_click(&mut self, hit: Option<Action>) -> bool {
        if !self.files_host_popup_open() {
            return false;
        }
        match hit {
            Some(Action::HostItem(idx)) => self.select_files_host_index(idx),
            Some(Action::Menu(m)) => self.menu_open_at(m),
            _ => self.close_files_host_popup(),
        }
        true
    }

    pub(crate) fn toolbar_json(&self) -> Value {
        let buttons: Vec<Value> = self
            .toolbar_entries()
            .into_iter()
            .map(|b| {
                json!({
                    "id": b.id,
                    "label": b.label,
                    "icon": b.icon.map(Icon::name),
                    "enabled": b.reason.is_none(),
                    "active": b.active,
                    "reason": b.reason,
                    "rect": self.ui.toolbar_geom.rect_of(b.id),
                })
            })
            .collect();
        let hover = self.ui.toolbar_geom.hover.and_then(|id| self.toolbar_entries().into_iter().find(|b| b.id == id)).map(|b| b.label);
        json!({"shown": self.ui.menu, "buttons": buttons, "hover": hover, "questions": self.questions_badge_json(), "host_popup": self.files_host_popup_json()})
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_top_bars(
        &mut self,
        buf: &mut [u32],
        width: usize,
        height: usize,
        left: f32,
        menu_h: f32,
        bar_h: f32,
        menu_open: Option<usize>,
        menu_sel: usize,
        menu_entries: &[MenuRow],
        tool_entries: &[ToolBtn],
    ) {
        self.ui.menu_geom.titles.clear();
        self.ui.menu_geom.items.clear();
        self.ui.toolbar_geom.rects.clear();
        self.ui.toolbar_geom.ids.clear();
        self.ui.toolbar_geom.host_items.clear();
        if !self.ui.menu {
            return;
        }
        let host_popup = if menu_open.is_none() { self.files_host_popup_draw_state() } else { None };
        let badge = self.questions_badge();
        let s = self.ui.scale.max(1.0);
        let line_h = self.line_h();
        let lh = line_h * s;
        let Some(fs) = self.font_system.as_mut() else { return };
        let ink = Color::rgb(0xE0, 0xE0, 0xE0);
        let dim = super::super::panel::sendto::DIM;
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        let x0 = left; // the left column (the sidebar) is not the menu's: everything here is to its right

        // 1. Menu bar (y = 0 .. menu_h)
        controls::fill(buf, width, height, [x0, 0.0, width as f32, menu_h], 0xFF1C_2430);
        let mut x = x0 + 4.0 * s;
        for (i, title) in TITLES.iter().enumerate() {
            let w = controls.width(fs, title) + 16.0 * s;
            let r = [x, 0.0, x + w, menu_h];
            if menu_open == Some(i) {
                controls::fill(buf, width, height, r, 0xFF2C_4A78);
            }
            controls.text(fs, swash, buf, width, height, x + 8.0 * s, 3.0 * s, r[2] as i32, title, ink);
            controls.target(r, Action::Menu(i));
            self.ui.menu_geom.titles.push(r);
            x += w;
        }
        controls::fill(buf, width, height, [x0, menu_h - 1.0, width as f32, menu_h], 0xFF2B_3646); // the line under the menu bar, level with the one under the left column's tabs (`M24-P11g`)

        self.ui.lang_box.draw((&mut *controls, &mut *fs, &mut *swash), (&mut *buf, width, height), (x, menu_h), self.ui.language, s);

        // 2. Action toolbar (y = menu_h .. bar_h)
        controls::fill(buf, width, height, [x0, menu_h, width as f32, bar_h], 0xFF16_1D27);
        controls::fill(buf, width, height, [x0, bar_h - 1.0, width as f32, bar_h], 0xFF2B_3440);
        let mut tx = x0 + 6.0 * s;
        let (by0, by1) = (menu_h + 3.0 * s, bar_h - 3.0 * s);
        let side = (by1 - by0).max(1.0);
        let text_h = text_button_h(s, line_h);
        let hover = self.ui.toolbar_geom.hover;
        let texts = tool_entries.iter().filter(|b| b.icon.is_none()).count();
        let edge = width as f32 - 4.0 * s;
        let left_groups = tool_entries.iter().filter(|b| !b.at_right && b.gap_before).count() as f32;
        let groups = tool_entries.iter().filter(|b| b.gap_before).count() as f32;
        let has_right = tool_entries.iter().any(|b| b.at_right);
        let right_sep = if has_right { 8.0 * s } else { 0.0 };
        let room = edge - tx - groups * 0.5 * side;
        let text_widths: f32 = tool_entries.iter().filter(|b| b.icon.is_none()).map(|b| controls.width(fs, &b.label)).sum();
        let icon_w = icon_fit(side, text_button_h(s, line_h), tool_entries.len() - texts, text_widths, texts, edge - tx, s);
        let widths: Vec<f32> = tool_entries.iter().map(|b| if b.icon.is_some() { icon_w } else { controls.width(fs, &b.label) }).collect();
        let (mut pad, mut gap) = toolbar_spacing(&widths, texts, room, s);
        // a comma of the owner's words: half an icon; when the row is tight, shrink the comma cleanly before dropping the theme or any panel button
        let used = |pad: f32, gap: f32, gap_of_group: f32| {
            widths.iter().sum::<f32>() + texts as f32 * pad * s + widths.len().saturating_sub(1) as f32 * gap * s + groups * gap_of_group
        };
        let group_gap = if groups <= 0.0 {
            0.0
        } else if used(pad, gap, 0.5 * icon_w) + (0.5 * icon_w).min(right_sep) <= edge - tx {
            0.5 * icon_w
        } else {
            let avail = edge - tx - used(pad, gap, 0.0) - right_sep;
            if avail > 0.0 { ((avail - 0.5).max(0.0) / groups).floor().min(0.5 * icon_w) } else { 0.0 }
        };
        // what stands at the right edge takes its place first; the others close up from the left and stop where it begins
        let right_sum = |gap: f32, gg: f32| -> f32 {
            tool_entries.iter().zip(&widths).filter(|(b, _)| b.at_right).map(|(b, w)| *w + gap * s + if b.gap_before { gg } else { 0.0 }).sum()
        };
        let right_count = tool_entries.iter().filter(|b| b.at_right).count();
        let right_w = right_sum(gap, group_gap);
        // the panel's own buttons come before the right-edge controls (`words`, `call_tab`, `fold_answers`, `chat_verbosity`, and `theme`): when the row is narrow, right-edge controls yield cleanly so no Files button is pushed out (`M27-P04`)
        let left_w = used(pad, gap, group_gap) - right_w;
        let theme_out = texts > 0 && left_w + right_w + group_gap.min(right_sep) > edge - tx;
        if theme_out && left_w > edge - tx {
            // OD-226 B: after the right-edge controls give way, tighten text-button padding and inter-button gap once more before pushing Files page buttons off the right edge at large font sizes.
            (pad, gap) = (2.0, 1.0);
        }
        let right_w = if theme_out || right_count == 0 { 0.0 } else { right_sum(gap, group_gap) - gap * s };
        let stop = edge - if theme_out || right_count == 0 { 0.0 } else { right_sum(gap, group_gap) + group_gap.min(right_sep) };
        let mut right_x = edge - right_w;
        let center_trio = |b: &ToolBtn| matches!(b.id, "dashboard" | "ncue" | "dcue");
        let wide = 3.0 * icon_w + 2.0 * gap * s;
        let ends = |keep: fn(&ToolBtn) -> bool| tool_entries.iter().zip(&widths).filter(move |(b, _)| !b.at_right && keep(b)).map(|(_, w)| *w);
        let icons_end = tx + ends(|b| b.icon.is_some() && !matches!(b.id, "dashboard" | "ncue" | "dcue")).map(|w| w + gap * s).sum::<f32>() + left_groups * group_gap;
        let after: Vec<f32> = ends(|b| b.icon.is_none()).map(|w| w + pad * s).collect();
        let middle = dashboard_at(width as f32, wide, icons_end, &after, gap * s, stop);
        self.ui.toolbar_geom.ids.extend(tool_entries.iter().map(|b| b.id));
        for (i, btn) in tool_entries.iter().enumerate() {
            let centred = middle.filter(|_| center_trio(btn)).map(|at| match btn.id {
                "ncue" => at + icon_w + gap * s,
                "dcue" => at + 2.0 * (icon_w + gap * s),
                _ => at,
            });
            let bw = if btn.icon.is_some() { icon_w } else { widths[i] + pad * s };
            if btn.at_right && theme_out {
                self.ui.toolbar_geom.rects.push([0.0; 4]);
                continue;
            }
            let x = if btn.at_right {
                if btn.gap_before {
                    right_x += group_gap;
                }
                right_x
            } else {
                if btn.gap_before && i > 0 {
                    tx += group_gap;
                }
                if let (Some(at), true) = (middle, btn.icon.is_none()) {
                    tx = around(tx, bw, at, wide, gap * s);
                }
                centred.unwrap_or(tx)
            };
            if !btn.at_right && x + bw > stop {
                self.ui.toolbar_geom.rects.push([0.0; 4]); // it does not fit: no box, so no click and no hover (the boxes stay in step with the names)
                continue;
            }
            let r = button_rect(btn.icon.is_some(), x, bw, by0, side, text_h);
            let (fill, col) = if btn.reason.is_some() {
                (0xFF1B_222D, dim)
            } else if btn.id == "voice" && btn.active {
                (self.ui.voice.ground(), ink)
            } else if btn.active || (btn.icon.is_some() && hover == Some(btn.id)) {
                (0xFF2C_4A78, ink)
            } else {
                (ground(btn.id), ink)
            };
            match btn.icon {
                Some(icon) => {
                    controls::fill(buf, width, height, r, fill);
                    icons::draw(buf, width, height, icon, r, if btn.reason.is_some() { 0xFF70_7880 } else { 0xFFE0_E0E0 }, fill);
                    controls.target(r, Action::Toolbar(btn.id));
                }
                None => controls.button(fs, swash, buf, width, height, r, &btn.label, fill, col, Action::Toolbar(btn.id)),
            }
            self.ui.toolbar_geom.rects.push(r);
            if btn.at_right {
                right_x += bw + gap * s;
            } else if centred.is_none() {
                tx += bw + gap * s;
            }
        }
        // the number of the questions that wait, over the corner of the Dashboard icon (`M31-P07m`)
        self.ui.questions.badge = badge.zip(self.ui.toolbar_geom.rect_of("dashboard")).map(|(number, r)| {
            let pill = super::super::question::paint_badge(controls, (&mut *fs, &mut *swash), (&mut *buf, width, height), r, s, &number);
            (number, pill)
        });

        // 3. Open dropdown menu OR Files Host combo-box popup (on top of toolbar and main area)
        if let Some(m) = menu_open {
            let (ih, pad) = (lh + 2.0 * s, 8.0 * s);
            let mut inner = 0.0f32;
            let mut lefts = Vec::new();
            for e in menu_entries {
                let mark = match e.kind {
                    RowKind::Group(_, true) => "v ",
                    RowKind::Group(_, false) => "> ",
                    RowKind::Entry(_) => "",
                };
                let left = match e.reason {
                    Some(reason) => format!("{mark}{}   ({reason})", e.label),
                    None => format!("{mark}{}", e.label),
                };
                let key_w = if e.key.is_empty() { 0.0 } else { controls.width(fs, e.key) };
                inner = inner.max(controls.width(fs, &left) + 24.0 * s + key_w + 14.0 * s * f32::from(e.depth));
                lefts.push(left);
            }
            let w = inner + 2.0 * pad;
            let x = self.ui.menu_geom.titles[m][0].min(width as f32 - 4.0 * s - w).max(x0 + 4.0 * s);
            let panel = [x, menu_h, x + w, menu_h + ih * menu_entries.len() as f32 + 4.0 * s];
            controls::fill(buf, width, height, [panel[0] - 1.0, panel[1], panel[2] + 1.0, panel[3] + 1.0], 0xFF3A_4A60);
            controls::fill(buf, width, height, panel, 0xFF1C_2430);
            for (i, e) in menu_entries.iter().enumerate() {
                let r = [x, menu_h + 2.0 * s + ih * i as f32, x + w, menu_h + 2.0 * s + ih * (i + 1) as f32];
                if i == menu_sel && e.reason.is_none() {
                    controls::fill(buf, width, height, r, 0xFF2C_4A78);
                }
                let colour = if e.reason.is_none() { ink } else { dim };
                controls.text(fs, swash, buf, width, height, x + pad + 14.0 * s * f32::from(e.depth), r[1] + s, r[2] as i32, &lefts[i], colour);
                if !e.key.is_empty() {
                    let key_w = controls.width(fs, e.key);
                    controls.text(fs, swash, buf, width, height, r[2] - pad - key_w, r[1] + s, r[2] as i32, e.key, colour);
                }
                controls.target(r, Action::Item(m, i));
                self.ui.menu_geom.items.push(r);
            }
        } else if let Some((choices, cur_host, sel, top)) = host_popup {
            let (ih, pad) = (lh + 2.0 * s, 8.0 * s);
            let host_btn_idx = tool_entries.iter().position(|b| b.id == "files_host").unwrap_or(3);
            let (anchor_x, btn_w) = self
                .ui
                .toolbar_geom
                .rects
                .get(host_btn_idx)
                .map_or((80.0 * s, 120.0 * s), |r| (r[0], r[2] - r[0]));
            let max_vis = super::super::panel::files_ui::HOST_POPUP_MAX_VIS;
            let start = top.min(choices.len().saturating_sub(1));
            let end = (start + max_vis).min(choices.len());
            let mut inner = (btn_w - 2.0 * pad).max(0.0);
            let mut rows_txt: Vec<(usize, String)> = Vec::with_capacity(end.saturating_sub(start));
            for (idx, ch) in choices.iter().enumerate().take(end).skip(start) {
                let active = *ch == cur_host;
                let mark = if active { "* " } else { "  " };
                let label = match ch {
                    None => format!("{mark}local (this machine)"),
                    Some(h) => format!("{mark}ssh: {h}"),
                };
                inner = inner.max(controls.width(fs, &label) + 12.0 * s);
                rows_txt.push((idx, label));
            }
            let footer = (choices.len() > max_vis).then(|| {
                let ft = format!("  Up/Down or wheel  ({}/{})", sel + 1, choices.len());
                inner = inner.max(controls.width(fs, &ft) + 12.0 * s);
                ft
            });
            let w = inner + 2.0 * pad;
            let x = anchor_x.min(width as f32 - 4.0 * s - w).max(x0 + 4.0 * s);
            let total_rows = rows_txt.len() + usize::from(footer.is_some());
            let box_r = [x, bar_h, x + w, bar_h + ih * total_rows as f32 + 4.0 * s];
            controls::fill(buf, width, height, [box_r[0] - 1.0, box_r[1], box_r[2] + 1.0, box_r[3] + 1.0], 0xFF3A_4A60);
            controls::fill(buf, width, height, box_r, 0xFF1C_2430);
            for (vis_i, (idx, label)) in rows_txt.iter().enumerate() {
                let r = [x, bar_h + 2.0 * s + ih * vis_i as f32, x + w, bar_h + 2.0 * s + ih * (vis_i + 1) as f32];
                if *idx == sel {
                    controls::fill(buf, width, height, r, 0xFF2C_4A78);
                }
                controls.text(fs, swash, buf, width, height, x + pad, r[1] + s, r[2] as i32, label, ink);
                controls.target(r, Action::HostItem(*idx));
                self.ui.toolbar_geom.host_items.push((*idx, r));
            }
            if let Some(ft) = footer {
                let fy = bar_h + 2.0 * s + ih * rows_txt.len() as f32;
                controls.text(fs, swash, buf, width, height, x + pad, fy + s, (x + w) as i32, &ft, dim);
            }
        }
    }
}

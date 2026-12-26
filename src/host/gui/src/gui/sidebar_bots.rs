//! `M27-P04`: the third tab of the left side, `Bots` (the owner's words of 2026-12-09: the open Bots, the most recently connected on top; a click goes to that workspace; the global Bots after the
//! project Bots under the line `Global`; the last line makes a global Bot). The list is a pure function of the rows the window already holds (the sessions that are a pinned Bot), so no call is
//! made to draw it and nothing is polled; whether a Bot's folder is gone is looked at once when the tab opens.

use cosmic_text::{Color, SwashCache};

use super::controls::{self, Action};
use super::ui::Row;
use super::sidebar::SidebarGeom;
use super::sidebar_render::{clip_cols, tail_path};
use super::ui::memrow;
use super::App;

/// What the empty tab says.
pub(crate) const EMPTY: &str = "No Bots yet. Press the robot to make one for this folder.";
/// The group line of the Bots that belong to no folder.
pub(crate) const GLOBAL: &str = "Global";
/// The last line: it makes a global Bot.
pub(crate) const NEW_GLOBAL: &str = "New global Bot";

/// One line of the tab.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BotLine {
    pub session: String,
    pub name: String,
    /// The end of the folder's path, `folder missing` when the folder is gone, empty for a global Bot.
    pub place: String,
    /// `running`, `resting` or `blocked`.
    pub mark: &'static str,
    pub global: bool,
}

#[derive(Default)]
pub struct BotsTab {
    /// The folders of the Bots that were not there when the tab opened.
    pub missing: Vec<String>,
    /// The sessions of the lines on the screen, in order, for a click.
    pub shown: Vec<String>,
}

/// `running` while the program works, `blocked` while it waits for the person or has stalled, else `resting`.
pub(crate) fn mark_of(row: &Row) -> &'static str {
    if !row.approvals.is_empty() || !row.asks.is_empty() || row.stalled {
        "blocked"
    } else if row.state == "running" {
        "running"
    } else {
        "resting"
    }
}

/// The last component of a folder, or the whole path when it has none.
fn end_of(dir: &str) -> String {
    let trimmed = dir.trim_end_matches('/');
    trimmed.rsplit('/').next().filter(|s| !s.is_empty()).unwrap_or(trimmed).to_string()
}

/// The lines of the tab: the Bots of folders first, then the global ones, each group with the most recently connected on top.
pub(crate) fn lines(rows: &[Row], missing: &[String]) -> Vec<BotLine> {
    // a Bot is a session pinned to a folder, or a session of the Bots place (no folder; the global Bots); a Local LLM session is neither
    let mut bots: Vec<&Row> = rows.iter().filter(|r| r.ssh_host.is_empty() && r.provider != "local" && (!r.bot.is_empty() || r.is_global())).collect();
    bots.sort_by_key(|r| (r.cwd.is_empty(), std::cmp::Reverse(r.last_active_at), r.session.clone()));
    bots.into_iter()
        .map(|r| BotLine {
            session: r.session.clone(),
            name: if r.name.is_empty() { "Bot".to_string() } else { r.name.clone() },
            place: if r.cwd.is_empty() { String::new() } else if missing.contains(&r.cwd) { "folder missing".to_string() } else { end_of(&r.cwd) },
            mark: mark_of(r),
            global: r.cwd.is_empty(),
        })
        .collect()
}

impl App {
    /// The tab opens: which folders of the Bots are gone is looked at once.
    pub(crate) fn bots_tab_opened(&mut self) {
        self.ui.sidebar.bots.missing = self.ui.rows.iter().filter(|r| !r.bot.is_empty() && !r.cwd.is_empty() && r.ssh_host.is_empty() && lico_reach::is_dir(std::path::Path::new(&r.cwd), lico_reach::GLANCE) == Some(false)).map(|r| r.cwd.clone()).collect();
    }

    /// A click on a line: the Directories tab shows the project's directory and the Bot's tab is focused. The last line makes a global Bot.
    pub(crate) fn bots_activate(&mut self, index: usize) {
        let Some(session) = self.ui.sidebar.bots.shown.get(index).cloned() else { return };
        if session.is_empty() {
            self.form_open_wizard(true);
            return;
        }
        self.sidebar_select_tab(0);
        self.show(&session, None);
        self.sidebar_sync_to_active_session();
    }

    pub(super) fn draw_bots_sidebar(&mut self, buf: &mut [u32], width: usize, height: usize, x_right: f32, tab_y1: f32, hint_y: f32, total_mem: &str, mut geom: SidebarGeom) {
        let s = self.ui.scale.max(1.0);
        let lh = self.line_h() * s;
        let char_w = self.char_w();
        let max_cols = ((x_right - 12.0 * s) / (char_w * s)).max(12.0) as usize;
        let rows = super::ui::toolbar::top_rows(s, lh);
        let mut y = tab_y1 + rows.gap + 2.0 * s;
        let mem_y = hint_y - lh;
        let lines = lines(&self.ui.rows, &self.ui.sidebar.bots.missing);
        let cur = self.session.clone();
        let mut shown: Vec<String> = Vec::new();
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        let ink = Color::rgb(0xEA, 0xF0, 0xF7);
        let muted = Color::rgb(0x98, 0xA6, 0xB8);
        let dim = Color::rgb(0x5E, 0x6C, 0x7E);
        let limit = mem_y - lh;
        let row_h = lh + 6.0 * s;
        if lines.is_empty() {
            controls.text(fs, swash, buf, width, height, 6.0 * s, y, x_right as i32, &super::sidebar_render::clip_said(EMPTY, max_cols), dim);
        }
        let mut group_global = false;
        let mut line_no = 0usize;
        for line in &lines {
            if line.global && !group_global {
                group_global = true;
                if y + lh > limit {
                    break;
                }
                controls.text(fs, swash, buf, width, height, 6.0 * s, y + 2.0 * s, x_right as i32, GLOBAL, dim);
                y += lh + 4.0 * s;
            }
            if y + row_h > limit {
                break;
            }
            let r = [3.0 * s, y, x_right - 3.0 * s, y + row_h - 2.0 * s];
            let on = line.session == cur;
            controls::fill(buf, width, height, r, if on { 0xFF1F_334B } else if line_no % 2 == 0 { 0xFF15_1E29 } else { 0xFF13_1B25 });
            if on {
                controls::fill(buf, width, height, [r[0], r[1], r[0] + 3.0 * s, r[3]], 0xFF56_B4FF);
            }
            let tone = match line.mark {
                "running" => Color::rgb(0x6E, 0xD0, 0x8C),
                "blocked" => Color::rgb(0xF0, 0x76, 0x76),
                _ => muted,
            };
            let mark_w = controls.width(fs, line.mark) + 8.0 * s;
            controls.text(fs, swash, buf, width, height, r[2] - mark_w, y + 3.0 * s, r[2] as i32, line.mark, tone);
            let text = if line.place.is_empty() { line.name.clone() } else { format!("{}  {}", line.name, tail_path(&line.place, 24)) };
            let avail = (((r[2] - mark_w - r[0] - 8.0 * s).max(32.0)) / (char_w * s)) as usize;
            let own = lico_gui_primitives::lang::as_is();
            controls.text(fs, swash, buf, width, height, r[0] + 7.0 * s, y + 3.0 * s, (r[2] - mark_w) as i32, &clip_cols(&text, avail), ink);
            drop(own);
            controls.target(r, Action::SidebarBotEntry(shown.len()));
            shown.push(line.session.clone());
            line_no += 1;
            y += row_h;
        }
        if y + row_h <= limit {
            let r = [3.0 * s, y + 2.0 * s, x_right - 3.0 * s, y + row_h];
            controls::fill(buf, width, height, r, 0xFF21_364B);
            controls.text(fs, swash, buf, width, height, r[0] + 7.0 * s, r[1] + 3.0 * s, r[2] as i32, NEW_GLOBAL, ink);
            controls.target(r, Action::SidebarBotEntry(shown.len()));
            shown.push(String::new());
        }
        self.ui.sidebar.bots.shown = shown;
        memrow::draw_total(controls, fs, swash, buf, width, height, [4.0 * s, mem_y, x_right - 2.0, hint_y], total_mem, muted);
        geom.list_rect = None;
        self.ui.sidebar.geom = geom;
    }
}

#[cfg(test)]
#[path = "sidebar_bots_tests.rs"]
mod tests;

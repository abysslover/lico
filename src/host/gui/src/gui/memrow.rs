//! The memory of a session as the window shows it: a short figure at the right end of its row (the RSS of the whole tree; orange from 400 MB and red
//! from 500 MB of its largest process, as the host sends the limits), a sentence in the hint line while the mouse is over the row (the figure of its own,
//! `RssAnon` plus `RssShmem`, and the RSS beside it), and one line at the bottom of the list with the sessions together, the host and this window (when the
//! machine runs low it starts with the machine's available share). The host and window figures use the host's definition (see `lico_host::memory`): what a
//! program holds of its own, never PSS; the window's own figure is read the same way from its own `/proc` entry.

use cosmic_text::{Color, FontSystem, SwashCache};
use serde_json::Value;

use super::Row;
use crate::gui::controls::{Action, ChatKey, Controls, Rect};
use crate::gui::App;
use lico_host::memory::Figure;

const NAME_COLS: usize = 24; // the longest name the hint sentence repeats
const FLOOR_COLS: usize = 6; // the shortest it is cut to, so that the figures and the caveats stay in view

/// What the list drew last time and what the mouse is over.
#[derive(Default)]
pub struct Look {
    pub host: Figure,
    pub window: Figure,
    pub hover: Option<String>, // the session under the mouse
    pub chat_hover: Option<ChatKey>, // the card of the Chats tab under the mouse (`M22-P04c`: its hint is the sentence of the card)
    pub chat_sig: String,          // the state and level of every tab as the cards of the Chats tab drew them: the window draws again when it changes
    /// The machine's `MemAvailable` and `MemTotal` in kB as the host last said (none until it does).
    pub machine: Option<(u64, u64)>,
    reads: u64,
}

/// A figure at the right end of a row, with the colour it is drawn in.
#[derive(Clone)]
pub struct Cell {
    pub text: String,
    pub ink: Color,
    /// The level of the conversation, for the square left of the figure (`ctxrow`).
    pub context: Option<lico_memguard::Level>,
}

/// The colour of a mark that has nothing to say against it.
pub const GREEN: Color = Color::rgb(0x68, 0xE0, 0xA8);

/// "<1M", "62M", "350M" (to the nearest ten, so that a figure that wobbles by a few MiB does not redraw the list), "1.2G", "12G".
pub fn short(kb: u64) -> String {
    let mib = kb as f64 / 1024.0;
    match mib {
        m if m < 1.0 => "<1M".into(),
        m if m < 100.0 => format!("{}M", m.round() as u64),
        m if m < 1000.0 => format!("{}M", (m / 10.0).round() as u64 * 10),
        m if m < 10.0 * 1024.0 => format!("{:.1}G", m / 1024.0),
        m => format!("{}G", (m / 1024.0).round() as u64),
    }
}

/// The same for a sentence: "350 MiB", "1.2 GiB".
pub fn long(kb: u64) -> String {
    let mib = kb as f64 / 1024.0;
    if mib < 1024.0 {
        format!("{} MiB", mib.round() as u64)
    } else {
        format!("{:.1} GiB", mib / 1024.0)
    }
}

// The worst level among the rows at the last `total` call (0 ok, 1 orange, 2 red): the colour of the line under the list. Per thread: the window draws on one thread, and the unit tests
// that call `total` run on their own threads, so one cannot colour the line another test draws (the scroll oracle compared two frames across such a call once).
thread_local! {
    static WORST: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

/// The worst level among the rows.
pub fn worst(rows: &[Row]) -> lico_memguard::Level {
    let now = now_secs();
    rows.iter().map(|r| if stalled(r, now) { level(r).max(lico_memguard::Level::Orange) } else { level(r) }).max().unwrap_or(lico_memguard::Level::Ok)
}

/// The colour of the total line: orange or red when a session is, else `plain`.
pub fn total_ink(plain: Color) -> Color {
    match WORST.with(std::cell::Cell::get) {
        2 => ink(lico_memguard::Level::Red, plain),
        1 => ink(lico_memguard::Level::Orange, plain),
        _ => plain,
    }
}

/// The warning level and the limit in MB the host sent (the defaults until it does).
static WARN_MB: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(400);
static LIMIT_MB: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(500);
static STALL_SECS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(lico_memguard::DEFAULT_STALL_MIN * 60);

/// Seconds without activity after which a working session is stalled (what the host sent; 0: off).
pub fn stall_secs() -> u64 {
    STALL_SECS.load(std::sync::atomic::Ordering::Relaxed)
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Seconds since the session's last activity at `now`.
pub fn quiet_secs(row: &Row, now: u64) -> u64 {
    now.saturating_sub(row.last_active_at)
}

/// A working session with no activity for the set time.
pub fn stalled(row: &Row, now: u64) -> bool {
    row.last_active_at > 0 && lico_memguard::stalled(row.activity == "working" && !row.waits, quiet_secs(row, now), stall_secs())
}

pub fn limits() -> lico_memguard::Limits {
    lico_memguard::Limits { warn_mb: WARN_MB.load(std::sync::atomic::Ordering::Relaxed), limit_mb: LIMIT_MB.load(std::sync::atomic::Ordering::Relaxed) }
}

/// Takes the limits of a `status` reply when they are usable.
pub fn set_limits(status: &Value) {
    let l = lico_memguard::Limits { warn_mb: status["memory_limits"]["warn_mb"].as_u64().unwrap_or(0), limit_mb: status["memory_limits"]["limit_mb"].as_u64().unwrap_or(0) };
    if let Some(s) = status["memory_limits"]["stall_s"].as_u64() {
        STALL_SECS.store(s, std::sync::atomic::Ordering::Relaxed);
    }
    if l.valid() {
        WARN_MB.store(l.warn_mb, std::sync::atomic::Ordering::Relaxed);
        LIMIT_MB.store(l.limit_mb, std::sync::atomic::Ordering::Relaxed);
    }
}

/// The level of a session for the memory guard: its largest single process against the warning level and the limit (400 and 500 MB unless the owner's setting says otherwise).
pub fn level(row: &Row) -> lico_memguard::Level {
    limits().level(row.max_rss_kb)
}

/// The colour of a figure: the row's own below the warning level, orange from it, red from the limit.
pub fn ink(level: lico_memguard::Level, normal: Color) -> Color {
    match level {
        lico_memguard::Level::Red => Color::rgb(0xF0, 0x70, 0x70),
        lico_memguard::Level::Orange => Color::rgb(0xF0, 0x98, 0x40),
        lico_memguard::Level::Ok => normal,
    }
}

/// The figure of a row, none while the host has not given one (a session that is not running holds nothing).
pub fn cell(row: &Row) -> Option<Cell> {
    (row.memory_kb > 0).then(|| Cell { text: short(if row.rss_kb > 0 { row.rss_kb } else { row.memory_kb }), ink: ink(if stalled(row, now_secs()) { level(row).max(lico_memguard::Level::Orange) } else { level(row) }, Color::rgb(0x9A, 0xA4, 0xB0)), context: super::ctxrow::level(row) })
}

/// The row's text with its figure: what tells the list that it has to be drawn again.
pub fn sig(text: &str, cell: &Option<Cell>) -> String {
    format!("{text}{}", cell.as_ref().map_or(String::new(), |c| format!("\t{}\t{}", c.text, c.context.map_or("", super::ctxrow::name))))
}

/// Draw the figure at the right end of a row (the row's own text stops before it: the list is wide enough for both).
#[allow(clippy::too_many_arguments)]
pub fn draw(controls: &mut Controls, fs: &mut FontSystem, swash: &mut SwashCache, buf: &mut [u32], width: usize, height: usize, r: Rect, cell: &Option<Cell>) {
    if let Some(c) = cell {
        let w = controls.width(fs, &c.text);
        controls.text(fs, swash, buf, width, height, r[2] - 4.0 * controls.scale - w, r[1], r[2] as i32, &c.text, c.ink);
        if let Some(level) = c.context {
            let side = (r[3] - r[1]) * 0.55;
            let (right, top) = (r[2] - 8.0 * controls.scale - w, r[1] + ((r[3] - r[1]) - side) * 0.5);
            super::ctxrow::draw(buf, width, height, [right - side, top, right, top + side], level);
        }
    }
}

/// The line under the list: the running sessions together, the host and this window.
pub fn total(rows: &[Row], look: &Look) -> String {
    WORST.with(|w| w.set(worst(rows).max(look.machine_level()) as u8)); // the line is drawn after this call in the same frame, by four callers that each pass their own plain colour
    let sessions: u64 = rows.iter().map(|r| if r.rss_kb > 0 { r.rss_kb } else { r.memory_kb }).sum();
    if let Some(pct) = look.machine_percent().filter(|_| look.machine_level() != lico_memguard::Level::Ok) {
        // the machine runs low: its figure comes first, and the line is as short as the list allows (at most 39 columns)
        let (sessions, window) = (short(sessions), short(look.window.private_kb));
        let with_host = format!("free {pct}% sessions {sessions} host {} win {window}", short(look.host.private_kb));
        return if look.host.private_kb > 0 && with_host.chars().count() <= 39 { with_host } else { format!("free {pct}% sessions {sessions} win {window}") }; // the host figure is the first to go when the line is too long
    }
    let host = if look.host.private_kb > 0 { format!("  host {}", short(look.host.private_kb)) } else { String::new() };
    format!("mem sessions {}{host}  window {}", short(sessions), short(look.window.private_kb)) // at most 39 columns: what the list is wide enough for
}

/// The next shorter form of the total line, none when there is no shorter one: the host figure goes first (`  host 4M`, ` host 4M`), then the word `mem ` or the machine's `free 15% `. The figure of the window
/// is the last thing on the line and is never the part that goes (M25-P24: a list narrower than the 39 columns the line was made for cut it after its first digit).
pub fn shorter(text: &str) -> Option<String> {
    if let Some(at) = text.find(" host ") {
        let start = text[..at].trim_end_matches(' ').len(); // the separator before `host`: one space or two
        let end = text[at + 6..].find(' ').map_or(text.len(), |n| at + 6 + n); // the figure after it
        return Some(format!("{}{}", &text[..start], &text[end..]));
    }
    if let Some(rest) = text.strip_prefix("mem ") {
        return Some(rest.to_string());
    }
    if let Some(rest) = text.strip_prefix("free ").and_then(|t| t.split_once("% ")) {
        return Some(rest.1.to_string());
    }
    None
}

/// The longest form of the line that is at most `avail` pixels wide by `width_of` (the whole line when it fits; the shortest form when none does).
pub fn fit(text: &str, avail: f32, mut width_of: impl FnMut(&str) -> f32) -> String {
    let mut line = text.to_string();
    while width_of(&line) > avail {
        match shorter(&line) {
            Some(next) => line = next,
            None => break,
        }
    }
    line
}

/// The total line above the hint line, when the list leaves room for it (`at`: left, top, right edge of the list, and the bottom of its last row). The line is as long as the list is wide and no
/// longer: what does not fit goes by `shorter`, so that the figure of the window is whole.
#[allow(clippy::too_many_arguments)]
pub fn draw_total(controls: &mut Controls, fs: &mut FontSystem, swash: &mut SwashCache, buf: &mut [u32], width: usize, height: usize, at: [f32; 4], text: &str, ink: Color) {
    if at[1] >= at[3] {
        let line = fit(text, at[2] - at[0], |t| controls.width(fs, t));
        controls.text(fs, swash, buf, width, height, at[0], at[1], at[2] as i32, &line, total_ink(ink));
    }
}

/// The sentence for the hint line while the mouse is over a row, cut to `cols` columns.
pub fn sentence(row: &Row, cols: usize) -> Option<String> {
    if row.memory_kb == 0 {
        return None;
    }
    let processes = if row.processes == 1 { "1 process".to_string() } else { format!("{} processes", row.processes) };
    let rest = format!(": {} own (RSS {}), {processes}; detached programs not counted; memory shared between processes counts in each", long(row.memory_kb), long(row.rss_kb));
    let rest = format!(": {}", lico_gui_primitives::lang::say(&rest[2..]));
    let room = cols.saturating_sub(crate::gui::ui::display_cols(&rest)).clamp(FLOOR_COLS, NAME_COLS); // the name gives way, the figures and the caveats do not
    let name = row.name();
    let name = if name.chars().count() > room { name.chars().take(room - 1).chain(['…']).collect() } else { name };
    let quiet = if row.last_active_at > 0 && row.activity == "working" { format!("; {}", lico_memguard::quiet_text(quiet_secs(row, now_secs()))) } else { String::new() };
    Some(cut_cols(&format!("{name}{rest}{}", lico_gui_primitives::lang::say(&quiet)), cols))
}

/// As much of a line from its start as `cols` columns hold.
pub fn cut_cols(text: &str, cols: usize) -> String {
    let mut used = 0;
    text.chars().take_while(|c| { used += crate::gui::ui::display_cols(c.encode_utf8(&mut [0; 4])); used <= cols }).collect()
}

/// The warning for the person starting a session while the machine runs low on memory (a warning, never a block); none while it is well.
pub fn new_session_warning(look: &Look) -> Option<String> {
    let pct = look.machine_percent()?;
    match look.machine_level() {
        lico_memguard::Level::Ok => None,
        lico_memguard::Level::Orange => Some(format!("Memory on this machine is getting low ({pct}% available). The new session may fail; consider closing a heavy session.")),
        lico_memguard::Level::Red => Some(format!("Memory on this machine is very low ({pct}% available): the system may kill sessions. Close a heavy session first if you can.")),
    }
}

impl Look {
    /// The share of the machine's memory that is available, in percent.
    pub fn machine_percent(&self) -> Option<u64> {
        self.machine.map(|(avail, total)| avail.saturating_mul(100) / total.max(1))
    }

    /// The machine's level: orange under 20 percent available, red under 10 (ok while the host has not said).
    pub fn machine_level(&self) -> lico_memguard::Level {
        self.machine.map_or(lico_memguard::Level::Ok, |(avail, total)| lico_memguard::machine_level(avail, total))
    }

    /// A status reply: the host's figure, and this window's own (read every third time; one small file).
    pub fn read(&mut self, status: &Value) {
        set_limits(status);
        super::ctxrow::set_limits(status);
        let m = &status["machine_memory"];
        self.machine = m["total_kb"].as_u64().filter(|t| *t > 0).map(|t| (m["available_kb"].as_u64().unwrap_or(0), t));
        let kb = |k: &str| status["host_memory"][k].as_u64().unwrap_or(0);
        self.host = Figure { private_kb: kb("private_kb"), rss_kb: kb("rss_kb"), max_rss_kb: kb("rss_kb"), main_rss_kb: kb("rss_kb"), processes: 1 };
        if self.reads % 3 == 0 {
            self.window = lico_host::memory::own();
        }
        self.reads += 1;
    }
}

impl App {
    /// The mouse moved: which session's row it is over (none outside the list); true when that changed, and the hint line has to be drawn again.
    pub(crate) fn hover_moved(&mut self) -> bool {
        let (x, y) = (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32);
        let hit = self.ui.controls.hit_at(x, y);
        let popup_changed = match &hit {
            Some(Action::HostItem(idx)) => self.hover_files_host_item(*idx),
            Some(Action::SidebarHostItem(idx)) => self.hover_sidebar_host_item(*idx),
            Some(Action::SidebarBookmarkItem(idx)) => self.hover_sidebar_bookmark_item(*idx),
            Some(Action::DirMenuItem(idx)) => self.dirmenu_hover(*idx),
            Some(Action::ChatMenuItem(idx)) => self.chatmenu_hover(*idx),
            _ => false,
        } | self.files_hover(&hit);
        let chat = match &hit {
            Some(Action::SidebarChatEntry(key)) => Some(key.clone()),
            _ => None,
        };
        let over = match hit {
            Some(Action::Session(id) | Action::Tab(id)) => Some(id),
            _ => None,
        };
        let changed = over != self.ui.mem.hover || chat != self.ui.mem.chat_hover;
        self.ui.mem.hover = over;
        self.ui.mem.chat_hover = chat;
        changed || popup_changed
    }

    /// The memory sentence of the row under the mouse, in place of the keys.
    pub(crate) fn hover_hint(&self, cols: usize) -> Option<String> {
        if self.ui.mem.chat_hover.is_some() {
            return self.chat_hover_hint(cols);
        }
        let id = self.ui.mem.hover.as_ref()?;
        sentence(self.ui.rows.iter().find(|r| &r.session == id)?, cols)
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/memrow_tests.rs"]
mod tests;

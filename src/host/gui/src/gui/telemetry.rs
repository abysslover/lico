//! Color-coded bottom session telemetry strip and multi-account status summary (`M07-P01`).
//!
//! Renders a single compact telemetry row directly beneath the session prompt (`> `):
//!   `Model (Effort)  |  Ctx:62% (124k/200k)  |  Tok: in:... out:...  |  5h:XX% (reset) / Wk:YY% (reset)  |  Working Directory / Global`
//! without allocating any extra rendering surface or polling providers.

use cosmic_text::{Color, SwashCache};
use serde_json::{json, Value};

use super::super::controls::{self, Action, Rect};
use super::super::editor;
use super::super::menu::{group_of, RowKind, TITLES};
use super::super::signin_ui::{self, Mark};
use super::super::App;
use super::icons::{self, Icon};
use super::{ctxrow, Row};

#[derive(Default)]
pub struct TelemetryGeom {
    pub shown: bool,
    pub rect: Option<[f32; 4]>,
    pub cwd_rect: Option<[f32; 4]>,
    pub model_text: String,
    pub fill_text: String,
    pub fill_level: &'static str,
    pub fill_rect: Option<Rect>, // where a click asks what is to be done about the conversation
    pub tokens_text: String,
    pub quota_text: String,
    pub quota_level: &'static str,
    pub cwd_text: String,
    pub global: bool,
    /// `M24-P11f`: the state part at the left of the strip (provider, account, state, mode, issue) and the notices after it, as drawn.
    pub status_text: String,
    pub notice_text: String,
    /// `M25-P25`: the key of the login at the left of the strip (`lost`, `in`, or empty) and its click target.
    pub key: &'static str,
    pub key_rect: Option<[f32; 4]>,
}

/// Where a Bot session is, for the bottom bar (M25-P18): `Bots  lico://bots`, or `Bots [ssh:HOST]` on an ssh host.
pub(crate) fn bots_place(ssh_host: &str) -> String {
    if ssh_host.is_empty() { crate::gui::sidebar::BOTS_LABEL.to_string() } else { format!("Bots [ssh:{ssh_host}]") }
}

/// Whether the strip leaves the place out because the path bar says it (`M27-P04`, the owner's words of 2026-12-09: the path bar is the one source of the folder and the strip no longer shows it). The one
/// place the strip keeps is that of a Bot session on another machine, `Bots [ssh:HOST]`, which the bar does not say.
pub(crate) fn place_is_said_by_the_bar(global: bool, ssh_host: &str) -> bool {
    !(global && !ssh_host.is_empty())
}

pub fn fmt_tokens(n: u64) -> String {
    if n < 1_000 {
        n.to_string()
    } else if n < 100_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else if n < 1_000_000 {
        format!("{}k", n / 1_000)
    } else {
        format!("{:.2}M", n as f64 / 1_000_000.0)
    }
}

pub fn fmt_reset(now: u64, resets_at: Option<u64>) -> String {
    let Some(ts) = resets_at.filter(|&t| t > now) else { return String::new() };
    let rem = ts - now;
    if rem >= 86_400 {
        format!(" ({}d{}h)", rem / 86_400, (rem % 86_400) / 3_600)
    } else if rem >= 3_600 {
        format!(" ({}h{:02}m)", rem / 3_600, (rem % 3_600) / 60)
    } else {
        format!(" ({}m)", (rem / 60).max(1))
    }
}

/// How full the conversation is (M31-P07f): the words, their level and its colour. The words say the part of the model's window; the colour follows the person's own limit, as the square of the session
/// does (M31-P07v): 301k in a window of a million are 29 percent, and over a limit of 300k. Where the program makes it shorter by itself, the words say from where on (M31-P07x). Without a size there is no part to say, so the tokens alone stand there.
pub(crate) fn fill_part(fill: Option<(u64, Option<u64>)>, compacts_at: Option<u64>) -> (String, &'static str, Color) {
    let Some((used, size)) = fill else { return ("Ctx:--".into(), "unknown", Color::rgb(0x88, 0x94, 0xA4)) };
    let (level, ink) = match ctxrow::level_of((used, size), compacts_at) {
        lico_memguard::Level::Red => ("critical", Color::rgb(0xF6, 0x6E, 0x6E)),
        lico_memguard::Level::Orange => ("low", Color::rgb(0xF5, 0xBD, 0x58)),
        lico_memguard::Level::Ok => ("ok", Color::rgb(0x6B, 0xDC, 0x9B)),
    };
    let itself = compacts_at.map_or(String::new(), |at| format!(", compacts itself at {}", ctxrow::tokens(at)));
    let words = match size {
        None => format!("Ctx:{}{itself}", fmt_tokens(used)),
        Some(size) => format!("Ctx:{}% ({}/{}){itself}", (used as f64 * 100.0 / size.max(1) as f64).round() as u64, fmt_tokens(used), fmt_tokens(size)),
    };
    (words, level, ink)
}

fn title_case(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn middle_elide(text: &str, max_cols: usize) -> String {
    let w = |c: char| if editor::wide(c) { 2 } else { 1 };
    let total: usize = text.chars().map(w).sum();
    if total <= max_cols || max_cols < 8 {
        return text.to_string();
    }
    let keep = max_cols.saturating_sub(1);
    let head_budget = keep / 3;
    let tail_budget = keep.saturating_sub(head_budget);
    let mut head = String::new();
    let mut hc = 0;
    for c in text.chars() {
        let cw = w(c);
        if hc + cw > head_budget {
            break;
        }
        head.push(c);
        hc += cw;
    }
    let mut tail_chars = Vec::new();
    let mut tc = 0;
    for c in text.chars().rev() {
        let cw = w(c);
        if tc + cw > tail_budget {
            break;
        }
        tail_chars.push(c);
        tc += cw;
    }
    tail_chars.reverse();
    let tail: String = tail_chars.into_iter().collect();
    format!("{head}\u{2026}{tail}")
}

impl App {
    pub(crate) fn start_lines(&self) -> Vec<String> {
        let mut lines = vec![
            "No session is open.".to_string(),
            "Ctrl+N  new session   /   Ctrl+Shift+N  new Bot session".to_string(),
            "Ctrl+A  accounts and sign-in".to_string(),
            "Ctrl+E  working directory files".to_string(),
        ];
        if !self.ui.saved_cwd.is_empty() {
            lines.push(format!("Working directory: {}   (Ctrl+E or Files to open)", self.ui.saved_cwd));
        }
        if !self.ui.numbered.is_empty() {
            lines.push("Alt+1 to Alt+9, Ctrl+Tab or a click on the tabs/list opens a session; they keep running when you leave them.".to_string());
        }
        lines
    }

    pub(crate) fn hint_text(&self, width: usize, scale: f32) -> String {
        let cols = (width as f32 / (self.char_w() * scale)) as usize;
        if let Some(text) = self.hover_hint(cols) {
            return text;
        }
        let escape = if self.ui.panel.is_some() {
            Some("Esc back out")
        } else if self.turn_runs() && self.ed.is_empty() {
            Some("Esc stop")
        } else if !self.session.is_empty() {
            Some("Esc session list")
        } else {
            None
        };
        let mut items = if self.terminal_active() { self.terminal_hint_items() } else { vec!["Ctrl+N new session", "Ctrl+A accounts", "Ctrl+Tab next session", "Alt+1-9 session by number"] };
        if let Some(e) = escape {
            items.insert(2, e);
        }
        if self.ui.panel.is_none() && self.running_peer_count() > 0 {
            items.insert(2, "Ctrl+Shift+S send to session");
        }
        if self.can_copy() {
            items.insert(0, "Ctrl+C copy selection");
        }
        if self.selected_row().map_or(false, |r| !r.approvals.is_empty()) {
            items.insert(0, self.approval_hint());
        }
        if let Some(item) = self.disconnected_hint(cols) {
            items.insert(0, item);
        }
        let mut text = String::new();
        for item in items {
            let next = if text.is_empty() { item.to_string() } else { format!("{text}   {item}") };
            if next.chars().count() > cols {
                break;
            }
            text = next;
        }
        text
    }

    pub(crate) fn menu_json(&self) -> Value {
        let titles: Vec<Value> = TITLES
            .iter()
            .enumerate()
            .map(|(i, t)| json!({"label": t, "rect": self.ui.menu_geom.titles.get(i)}))
            .collect();
        let items: Vec<Value> = match self.ui.menu_open {
            Some(m) => {
                let entries = self.menu_entries(m);
                self.menu_rows(m)
                    .iter()
                    .enumerate()
                    .map(|(i, e)| {
                        let (kind, open, group) = match e.kind {
                            RowKind::Group(g, open) => ("group", json!(open), json!(g)),
                            RowKind::Entry(at) => ("entry", Value::Null, json!(group_of(entries[at].cmd))),
                        };
                        json!({"label": e.label, "key": e.key, "enabled": e.reason.is_none(), "reason": e.reason, "rect": self.ui.menu_geom.items.get(i), "kind": kind, "depth": e.depth, "open": open, "group": group})
                    })
                    .collect()
            }
            None => Vec::new(),
        };
        // every group of the open dropdown with the labels it holds, so that a test (or a person who reads the state) can tell which heading leads to an entry
        let groups: Vec<Value> = match self.ui.menu_open {
            Some(m) => {
                let entries = self.menu_entries(m);
                let mut names: Vec<&str> = Vec::new();
                entries.iter().filter_map(|e| group_of(e.cmd)).for_each(|g| if !names.contains(&g) { names.push(g) });
                names.iter().map(|g| json!({"label": g, "entries": entries.iter().filter(|e| group_of(e.cmd) == Some(g)).map(|e| e.label.clone()).collect::<Vec<_>>()})).collect()
            }
            None => Vec::new(),
        };
        json!({"shown": self.ui.menu, "titles": titles, "open": self.ui.menu_open, "selected": self.ui.menu_sel, "items": items, "groups": groups})
    }

    pub(crate) fn show_telemetry_bar(&self) -> bool {
        self.ui.workbench && self.ui.menu && !self.session.is_empty() && (self.ui.panel.is_none() || self.over_chat())
    }

    pub(crate) fn focus_active_session_dir(&mut self) {
        let Some(row) = self.selected_row().cloned() else { return };
        if self.ui.sidebar.collapsed {
            self.ui.sidebar.collapsed = false;
            self.ui.composed = None;
        }
        self.sidebar_sync_to_active_session();
        if row.provider == "local" {
            self.ui.flash = Some("A local session has no folder.".into());
            self.dirty = true;
            return;
        }
        if row.is_global() {
            self.ui.flash = Some("Bot session (no fixed working directory).".into());
            self.dirty = true;
            return;
        }
        self.files_open();
    }

    pub(crate) fn rows_dump_json(&self) -> Vec<Value> {
        self.ui
            .rows
            .iter()
            .map(|r| {
                json!({
                    "session": r.session,
                    "provider": r.provider,
                    "account": r.account,
                    "label": self.row_label(r),
                    "model": r.model,
                    "chosen_model": if r.chosen_model.is_empty() { Value::Null } else { json!(r.chosen_model) },
                    "effort": if r.effort.is_empty() { Value::Null } else { json!(r.effort) },
                    "tokens": r.tokens.map(|(i, o)| json!({"input": i, "output": o})),
                    "context": r.fill.map(|(used, size)| json!({"used": used, "size": size})),
                    "global": r.is_global(),
                    "bot": if r.bot.is_empty() { Value::Null } else { json!(r.bot) },
                    "cwd": if r.cwd.is_empty() { Value::Null } else { json!(r.cwd) },
                    "ssh_host": if r.ssh_host.is_empty() { Value::Null } else { json!(r.ssh_host) },
                    "display_name": r.name(),
                    "auto_title": if r.auto_title.is_empty() { Value::Null } else { json!(r.auto_title) },
                    "last_active_at": r.last_active_at,
                    "weekly_remaining_pct": r.weekly_remaining_pct,
                    "short_remaining_pct": r.short_remaining_pct,
                    "weekly_resets_at": r.weekly_resets_at,
                    "short_resets_at": r.short_resets_at,
                    "state": r.state,
                    "generation": r.generation,
                    "state_text": r.state_text(),
                    "activity": r.activity,
                    "approvals": r.approvals.iter().map(|a| json!([a.0, a.1])).collect::<Vec<_>>(),
                    "virtual_display": if r.virtual_display.is_empty() { Value::Null } else { json!(r.virtual_display) },
                    "unread": self.row_unread(r),
                    "worktree": if r.worktree_branch.is_empty() { Value::Null } else { json!({"branch": r.worktree_branch, "repo": r.worktree_repo, "exists": r.worktree_exists}) },
                    "selected": r.session == self.session,
                })
            })
            .collect()
    }

    pub(crate) fn telemetry_json(&self) -> Value {
        let g = &self.ui.telemetry_geom;
        let row = self.selected_row();
        json!({
            "shown": g.shown,
            "model_text": g.model_text,
            "tokens": row.and_then(|r| r.tokens.map(|(i, o)| json!({"input": i, "output": o}))),
            "context_text": g.fill_text,
            "context_level": g.fill_level,
            "context_rect": g.fill_rect,
            "tokens_text": g.tokens_text,
            "quota_text": g.quota_text,
            "quota_level": if g.quota_level.is_empty() { "unknown" } else { g.quota_level },
            "cwd_text": g.cwd_text,
            "global": g.global,
            "status_text": g.status_text,
            "notice_text": g.notice_text,
            "rect": g.rect,
            "cwd_rect": g.cwd_rect,
            "key": g.key,
            "key_rect": g.key_rect,
        })
    }

    fn session_telemetry_parts(&self, row: &Row) -> (String, String, String, &'static str, Color, String, bool) {
        let base_model = if !row.model.is_empty() {
            row.model.clone()
        } else if !row.chosen_model.is_empty() {
            row.chosen_model.clone()
        } else {
            format!("{} (default)", row.provider)
        };
        let model_text = if !row.effort.is_empty() {
            format!("{base_model} ({})", title_case(&row.effort))
        } else {
            base_model
        };

        let tokens_text = match row.tokens {
            Some((inp, out)) => format!("Tok: in:{} out:{}", fmt_tokens(inp), fmt_tokens(out)),
            None => "Tok: in:-- out:--".to_string(),
        };

        let now = self.clock_now();
        let fb_pct = self.ui.quotas.get(&row.account).copied();
        let fb_res = self.ui.quota_resets.get(&row.account).copied();
        let w_pct = row.weekly_remaining_pct.or_else(|| fb_pct.and_then(|q| q.0));
        let s_pct = row.short_remaining_pct.or_else(|| fb_pct.and_then(|q| q.1));
        let w_res = row.weekly_resets_at.or_else(|| fb_res.and_then(|q| q.0));
        let s_res = row.short_resets_at.or_else(|| fb_res.and_then(|q| q.1));

        let mut qparts = Vec::new();
        if let Some(s) = s_pct {
            qparts.push(format!("5h:{s}%{}", fmt_reset(now, s_res)));
        }
        if let Some(w) = w_pct {
            qparts.push(format!("Wk:{w}%{}", fmt_reset(now, w_res)));
        }
        let quota_text = if qparts.is_empty() { "Wk:--".to_string() } else { qparts.join(" / ") };
        let min_pct = match (w_pct, s_pct) {
            (Some(w), Some(s)) => Some(w.min(s)),
            (Some(w), None) => Some(w),
            (None, Some(s)) => Some(s),
            (None, None) => None,
        };
        let (quota_level, quota_col) = match min_pct {
            Some(p) if p < 10 => ("critical", Color::rgb(0xF6, 0x6E, 0x6E)),
            Some(p) if p < 25 => ("low", Color::rgb(0xF5, 0xBD, 0x58)),
            Some(_) => ("ok", Color::rgb(0x6B, 0xDC, 0x9B)),
            None => ("unknown", Color::rgb(0x88, 0x94, 0xA4)),
        };

        let global = row.is_global();
        let cwd_text = if row.provider == "local" {
            "Local (no files)".to_string()
        } else if global {
            bots_place(&row.ssh_host)
        } else {
            let host_prefix = if row.ssh_host.is_empty() { String::new() } else { format!("ssh:{}:", row.ssh_host) };
            let base = if !row.cwd.is_empty() { row.cwd.as_str() } else { row.worktree_repo.as_str() };
            let branch = if row.worktree_branch.is_empty() {
                String::new()
            } else {
                format!(" ({})", row.worktree_branch)
            };
            format!("{host_prefix}{base}{branch}")
        };

        (model_text, tokens_text, quota_text, quota_level, quota_col, cwd_text, global)
    }

    pub(crate) fn draw_telemetry_bar(
        &mut self,
        buf: &mut [u32],
        width: usize,
        height: usize,
        list_w: usize,
        telem_y: f32,
        hint_y: f32,
    ) {
        self.ui.telemetry_geom = TelemetryGeom::default();
        if !self.show_telemetry_bar() || list_w >= width || hint_y <= telem_y {
            return;
        }
        // M24-P11f: what the top line of a conversation said (provider, account, state, mode, issue; the host's notice and the message) stands first
        let head = self.status_at_bottom(false);
        let (forms, notices) = if head { (self.status_forms(), self.notice_list()) } else { (Vec::new(), Vec::new()) };
        let parts = self.selected_row().cloned().map(|row| self.session_telemetry_parts(&row));
        if parts.is_none() && !head {
            return;
        }
        let listed = parts.is_some();
        let (fill_text, fill_level, fill_col) = fill_part(self.selected_row().and_then(|r| r.fill), self.selected_row().and_then(|r| r.compacts_at));
        let (model_text, tokens_text, quota_text, quota_level, quota_col, raw_cwd, global) = parts.unwrap_or_else(|| (String::new(), String::new(), String::new(), "", Color::rgb(0, 0, 0), String::new(), false));
        let s = self.ui.scale.max(1.0);
        let char_w = self.char_w() * s;
        // M25-P25: the key of the login of the session's account (red lost, green signed in, none when not known) stands first; the place of a Bot session is left out when the path bar says it
        let (account, ssh_host) = self.selected_row().map(|r| (r.account.clone(), r.ssh_host.clone())).unwrap_or_default();
        let mark = self.signin_mark(&account);
        let key_side = (hint_y - telem_y - 2.0 * s).max(8.0);
        let key_w = if mark == Mark::None { 0.0 } else { key_side + 4.0 * s };
        let hide_place = place_is_said_by_the_bar(global, &ssh_host);
        // the longest form of the state part that leaves the notices their columns and the folder its own
        let cols = |text: &str| super::display_cols(text);
        let form = |fill: &str, model: &str| {
            // (the columns kept for the folder are free when the path bar says it: how full the conversation is takes them before it takes any of the state's)
            let fill = (cols(fill) + cols(super::statusline::SEP)).saturating_sub(if hide_place { super::statusline::CWD_COLS } else { 0 });
            super::statusline::strip_form(&forms, &notices, (width - list_w) as f32 - key_w, s, char_w, listed.then(|| [cols(model), fill + cols(&tokens_text), cols(&quota_text)])).to_string()
        };
        let short = fill_text.split(" (").next().unwrap_or_default();
        // an effort that nobody chose stands beside the model only when the state gives up nothing for it
        let bare = match self.selected_row().filter(|r| r.effort_own).and_then(|_| model_text.rsplit_once(" (")) {
            Some((name, effort)) if !effort.starts_with("default") => name.to_string(),
            _ => model_text.clone(),
        };
        let status_text = form(short, &bare);
        let model_text = if form(short, &model_text) == status_text { model_text } else { bare };
        let fill_text = if form(&fill_text, &model_text) == status_text { fill_text } else { short.to_string() }; // the two sizes stand beside the percentage only when the state gives up nothing for them
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;

        let bar_rect = [list_w as f32, telem_y, width as f32, hint_y];
        controls::fill(buf, width, height, bar_rect, 0xFF14_1C26);
        controls::fill(buf, width, height, [bar_rect[0], telem_y, bar_rect[2], telem_y + 1.0], 0xFF28_3444);

        let sep = super::statusline::SEP;
        let sep_col = Color::rgb(0x56, 0x64, 0x76);
        let model_col = Color::rgb(0x7C, 0xC4, 0xFF);
        let tok_col = Color::rgb(0xBA, 0xE2, 0xF2);
        let cwd_col = if global {
            Color::rgb(0x5E, 0xDF, 0xC8)
        } else {
            Color::rgb(0xE2, 0xD2, 0x9E)
        };

        let mut x = bar_rect[0] + 6.0 * s;
        let clip_r = (width as f32 - 6.0 * s) as i32;
        let mut key_rect = None;
        if mark != Mark::None {
            let (target, ink) = signin_ui::strip_key(x, telem_y + s, key_side);
            icons::draw(buf, width, height, Icon::Key, ink, if mark == Mark::Lost { signin_ui::KEY_LOST } else { signin_ui::KEY_IN }, 0xFF14_1C26);
            if mark == Mark::Lost {
                controls.target(target, Action::SignIn(account.clone())); // the red key opens the sign-in of the account, and Esc or a success comes back
            }
            key_rect = Some(target);
            x += key_w;
        }
        let head_texts = [(status_text.as_str(), super::statusline::STATE_INK)].into_iter().chain(notices.iter().map(|n| (n.as_str(), super::statusline::WARM_INK)));
        for (text, ink) in head_texts.filter(|(text, _)| !text.is_empty()) {
            x += controls.text(fs, swash, buf, width, height, x, telem_y + s, clip_r, text, ink);
            x += controls.text(fs, swash, buf, width, height, x, telem_y + s, clip_r, sep, sep_col);
        }
        if !listed {
            self.ui.telemetry_geom = TelemetryGeom { shown: true, rect: Some(bar_rect), status_text, notice_text: notices.join(" | "), key: mark.name(), key_rect, ..Default::default() }; // a session the host does not list: the state alone
            return;
        }
        x += controls.text(fs, swash, buf, width, height, x, telem_y + s, clip_r, &model_text, model_col);
        x += controls.text(fs, swash, buf, width, height, x, telem_y + s, clip_r, sep, sep_col);
        let fill_w = controls.text(fs, swash, buf, width, height, x, telem_y + s, clip_r, &fill_text, fill_col);
        let fill_rect = [x, telem_y, x + fill_w, hint_y];
        controls.target(fill_rect, Action::Context(self.session.clone()));
        x += fill_w;
        x += controls.text(fs, swash, buf, width, height, x, telem_y + s, clip_r, sep, sep_col);
        x += controls.text(fs, swash, buf, width, height, x, telem_y + s, clip_r, &tokens_text, tok_col);
        x += controls.text(fs, swash, buf, width, height, x, telem_y + s, clip_r, sep, sep_col);
        x += controls.text(fs, swash, buf, width, height, x, telem_y + s, clip_r, &quota_text, quota_col);
        if !hide_place {
            x += controls.text(fs, swash, buf, width, height, x, telem_y + s, clip_r, sep, sep_col);
        }

        let rem_px = (width as f32 - 8.0 * s - x).max(0.0);
        let rem_cols = (rem_px / char_w.max(1.0)) as usize;
        let shown_cwd = middle_elide(&raw_cwd, rem_cols.max(10));
        let mut cwd_rect = None;
        if !hide_place && rem_px >= 40.0 * s {
            let cw = controls.text(fs, swash, buf, width, height, x, telem_y + s, clip_r, &shown_cwd, cwd_col);
            let cr = [x, telem_y, (x + cw + 4.0 * s).min(width as f32), hint_y];
            controls.target(cr, Action::FocusSessionDir);
            cwd_rect = Some(cr);
        }

        self.ui.telemetry_geom = TelemetryGeom {
            shown: true,
            rect: Some(bar_rect),
            cwd_rect,
            model_text,
            fill_text,
            fill_level,
            fill_rect: Some(fill_rect),
            tokens_text,
            quota_text,
            quota_level,
            cwd_text: if hide_place { String::new() } else { raw_cwd },
            global,
            status_text,
            notice_text: notices.join(" | "),
            key: mark.name(),
            key_rect,
        };
    }

    /// Renders a compact right-aligned multi-account quota summary on the bottom status bar when space permits.
    pub(crate) fn draw_global_quota_summary(&mut self, buf: &mut [u32], width: usize, height: usize, hint_y: f32, left_used_px: f32) {
        if !self.ui.workbench || !self.ui.menu || self.ui.quotas.is_empty() {
            return;
        }
        let mut entries: Vec<(String, Option<u8>, Option<u8>)> = self
            .ui
            .quotas
            .iter()
            .map(|(acc, &(w, s))| (self.label_of(acc), w, s))
            .collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        let parts: Vec<String> = entries
            .into_iter()
            .take(3)
            .filter_map(|(lbl, w, s)| match (s, w) {
                (Some(sv), Some(wv)) => Some(format!("{lbl} 5h:{sv}% Wk:{wv}%")),
                (None, Some(wv)) => Some(format!("{lbl} Wk:{wv}%")),
                (Some(sv), None) => Some(format!("{lbl} 5h:{sv}%")),
                (None, None) => None,
            })
            .collect();
        if parts.is_empty() {
            return;
        }
        let summary = parts.join("  /  ");
        let s = self.ui.scale.max(1.0);
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        let tw = controls.width(fs, &summary);
        let x = width as f32 - 8.0 * s - tw;
        if x > left_used_px + 24.0 * s {
            controls.text(fs, swash, buf, width, height, x, hint_y, width as i32, &summary, Color::rgb(0x8E, 0xA8, 0xC4));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strip_shows_no_folder_and_keeps_only_the_place_of_a_bot_on_another_machine() {
        // (global, ssh host) -> left out
        let table = [(true, "", true), (true, "gpu-box", false), (false, "", true), (false, "gpu-box", true)];
        for (global, host, left_out) in table {
            assert_eq!(place_is_said_by_the_bar(global, host), left_out, "global {global}, host {host:?}");
        }
    }

    #[test]
    fn the_key_of_the_strip_is_a_square_at_the_left_and_its_picture_is_half_as_big_again_about_its_centre() {
        let (target, ink) = signin_ui::strip_key(10.0, 20.0, 16.0);
        assert_eq!(target, [10.0, 20.0, 26.0, 36.0], "the click target is the square");
        assert_eq!(ink, [6.0, 16.0, 30.0, 40.0], "24 wide about the centre (18, 28)");
    }

    #[test]
    fn a_bot_session_says_bots_in_the_bottom_bar_with_its_address_here_and_its_host_on_ssh() {
        assert_eq!(bots_place(""), "Bots  lico://bots");
        assert_eq!(bots_place("gpu-box"), "Bots [ssh:gpu-box]");
    }

    #[test]
    fn the_strip_says_how_full_the_conversation_is_in_the_colours_of_the_persons_limit_and_no_part_without_a_size() {
        let said = |fill| { let (text, level, _) = fill_part(fill, None); (text, level) };
        let table = [
            (None, "Ctx:--", "unknown"),
            (Some((334_000, None)), "Ctx:334k", "critical"),
            (Some((124_000, Some(200_000))), "Ctx:62% (124k/200k)", "ok"),
            (Some((140_000, Some(200_000))), "Ctx:70% (140k/200k)", "low"),
            (Some((301_000, Some(1_050_000))), "Ctx:29% (301k/1.05M)", "critical"),
            (Some((250_000, Some(1_050_000))), "Ctx:24% (250k/1.05M)", "low"),
            (Some((182_000, Some(200_000))), "Ctx:91% (182k/200k)", "critical"),
        ];
        for (fill, text, level) in table {
            assert_eq!(said(fill), (text.to_string(), level));
        }
        let (text, level, _) = fill_part(Some((230_000, Some(1_000_000))), Some(267_000));
        assert_eq!((text.as_str(), level), ("Ctx:23% (230k/1.00M), compacts itself at 267k", "low"));
    }

    #[test]
    fn token_and_reset_formatting_stays_compact_and_exact() {
        assert_eq!(fmt_tokens(0), "0");
        assert_eq!(fmt_tokens(942), "942");
        assert_eq!(fmt_tokens(1_250), "1.2k");
        assert_eq!(fmt_tokens(95_700), "95.7k");
        assert_eq!(fmt_tokens(245_000), "245k");
        assert_eq!(fmt_tokens(2_510_000), "2.51M");

        assert_eq!(fmt_reset(1_000, None), "");
        assert_eq!(fmt_reset(1_000, Some(900)), "");
        assert_eq!(fmt_reset(1_000, Some(1_000 + 45 * 60)), " (45m)");
        assert_eq!(fmt_reset(1_000, Some(1_000 + 3_600 + 16 * 60)), " (1h16m)");
        assert_eq!(fmt_reset(1_000, Some(1_000 + 4 * 86_400 + 9 * 3_600)), " (4d9h)");
    }

    #[test]
    fn a_local_session_shows_its_model_and_says_it_has_no_folder() {
        let mut a = super::super::super::scroll_oracle::app(1.0, false);
        a.session = "s".into();
        a.ui.rows = vec![crate::gui::ui::Row { session: "s".into(), provider: "local".into(), chosen_model: "qwen-small".into(), state: "running".into(), ..Default::default() }];
        let parts = a.session_telemetry_parts(&a.ui.rows[0].clone());
        assert_eq!((parts.0.as_str(), parts.5.as_str()), ("qwen-small", "Local (no files)"));
        a.focus_active_session_dir();
        assert_eq!(a.ui.flash.as_deref(), Some("A local session has no folder."));
    }
}

//! `M31-P16`: what is left of the limits of every program, at the right end of the last line of the window: `Claude 5h:93% (4h2m) Wk:87% (2d5h) | Codex 5h:40% (1h12m) Wk:69% (3d2h)`. It is about the accounts
//! and not about the conversation, so it stands there always, once, and goes before the hints of the keys. Each part has the colour of what is left.

use cosmic_text::Color;
use lico_gui_primitives::lang;
use serde_json::{json, Value};

use super::controls::{self, Action, Rect};
use super::jobs::AsyncJob;
use super::ui::back_at;
use super::ui::telemetry::fmt_reset;
use super::{clean, App};

const BETWEEN: &str = " | ";
const NAME_INK: Color = Color::rgb(0xB4, 0xC2, 0xD2);
const BETWEEN_INK: Color = Color::rgb(0x56, 0x64, 0x76);
const POPOVER_BG: u32 = 0xFF16_202D;
const POPOVER_BORDER: u32 = 0xFF3E_5268;
const POPOVER_RULE: u32 = 0xFF28_3444;
const SEG_OPEN_LINE: u32 = 0xFF5A_A2F0;
const SEG_HOVER_LINE: u32 = 0xFF4A_607A;
/// The part of the line the limits may take before they say less.
const MOST_OF_THE_LINE: f32 = 0.9;

/// One window of a limit: the percentage that is left, and when it begins anew.
type Window = Option<(u8, Option<u64>)>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Limit {
    pub(crate) who: String,
    pub(crate) short: Window,
    pub(crate) week: Window,
    pub(crate) third_short: Window,
    pub(crate) third_week: Window,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LimitAccount {
    pub(crate) who: String,
    pub(crate) provider_id: String,
    pub(crate) account: String,
    pub(crate) account_id: Option<String>,
    pub(crate) label: String,
    pub(crate) short: Window,
    pub(crate) week: Window,
    pub(crate) third_short: Window,
    pub(crate) third_week: Window,
    pub(crate) reset_available: Option<u32>,
    pub(crate) reset_claimable: Option<u32>,
    pub(crate) reset_next_id: Option<String>,
    pub(crate) reset_expires_at: Option<u64>,
    pub(crate) reset_can_consume: bool,
    pub(crate) updated_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PopoverRow {
    label: String,
    provider_id: String,
    account_id: Option<String>,
    short_text: String,
    short_level: Level,
    week_text: String,
    week_level: Level,
    third_short: Option<(String, Level)>,
    third_week: Option<(String, Level)>,
    resets_text: String,
    resets_ink: Color,
    reset_available: Option<u32>,
    reset_expires_at: Option<u64>,
    show_reset_btn: bool,
    updated_at: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Level {
    Ok,
    Low,
    Critical,
    Unknown,
}

impl Level {
    fn of(left: u8) -> Level {
        match left {
            0..=9 => Level::Critical,
            10..=24 => Level::Low,
            _ => Level::Ok,
        }
    }
    pub(crate) fn word(self) -> &'static str {
        match self {
            Level::Ok => "ok",
            Level::Low => "low",
            Level::Critical => "critical",
            Level::Unknown => "unknown",
        }
    }
    fn ink(self) -> Color {
        match self {
            Level::Ok => Color::rgb(0x6B, 0xDC, 0x9B),
            Level::Low => Color::rgb(0xF5, 0xBD, 0x58),
            Level::Critical => Color::rgb(0xF6, 0x6E, 0x6E),
            Level::Unknown => Color::rgb(0x88, 0x94, 0xA4),
        }
    }
}

fn parse_window(usage: &Value, name: &str) -> Window {
    let left = usage[format!("{name}_remaining_pct")].as_u64()?;
    Some((left.min(100) as u8, usage[format!("{name}_resets_at")].as_u64().filter(|&at| at > 0)))
}

/// The limits of the host's status, one for each program and without the names of the accounts: a program that runs with an account of Lico's and without one is listed twice by the host, mostly with
/// the same limit. What was said last counts; what each account has left stands in the panel of the accounts.
pub(crate) fn of(status: &Value) -> Vec<Limit> {
    let mut newest: Vec<(&str, &Value)> = Vec::new();
    for entry in status["limits"].as_array().into_iter().flatten() {
        let (provider, usage) = (entry["provider"].as_str().unwrap_or(""), &entry["usage"]);
        match newest.iter_mut().find(|(name, _)| *name == provider) {
            Some((_, known)) if usage["updated_at"].as_u64() > known["updated_at"].as_u64() => *known = usage,
            Some(_) => {}
            None => newest.push((provider, usage)),
        }
    }
    newest.into_iter().map(|(provider, usage)| Limit { who: titled(&clean(provider)), short: parse_window(usage, "short"), week: parse_window(usage, "weekly"), third_short: parse_window(usage, "third_party_short"), third_week: parse_window(usage, "third_party_weekly") }).collect()
}

/// Per-account quota entries retained from `status["limits"]` for the interactive reset popover (`M33-P94`, `M33-P97`).
pub(crate) fn accounts_of(status: &Value) -> Vec<LimitAccount> {
    status["limits"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
            let usage = &entry["usage"];
            let provider_id = clean(entry["provider"].as_str().unwrap_or("")).to_ascii_lowercase();
            let account = clean(entry["account"].as_str().unwrap_or(""));
            let account_id = (!account.is_empty()).then(|| account.clone());
            let reset_available = usage["reset_credits_available"]
                .as_u64()
                .map(|n| n.min(u32::MAX as u64) as u32);
            let reset_claimable = usage["reset_credits_claimable"]
                .as_u64()
                .map(|n| n.min(u32::MAX as u64) as u32);
            let reset_next_id = usage["reset_credits_next_id"]
                .as_str()
                .map(clean)
                .filter(|s| !s.is_empty());
            let reset_expires_at = usage["reset_credits_expires_at"].as_u64().filter(|&at| at > 0);
            let reset_can_consume = usage["reset_credits_can_consume"].as_bool().unwrap_or(false);
            let updated_at = usage["updated_at"].as_u64().unwrap_or(0);
            LimitAccount {
                who: titled(&provider_id),
                provider_id,
                account,
                account_id,
                label: clean(entry["label"].as_str().unwrap_or("")),
                short: parse_window(usage, "short"),
                week: parse_window(usage, "weekly"),
                third_short: parse_window(usage, "third_party_short"),
                third_week: parse_window(usage, "third_party_weekly"),
                reset_available,
                reset_claimable,
                reset_next_id,
                reset_expires_at,
                reset_can_consume,
                updated_at,
            }
        })
        .collect()
}

/// `Claude` for `claude`.
fn titled(name: &str) -> String {
    let mut chars = name.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// How much is said when the window is narrow: all of it, without the times, and for each program only the window that has the least left.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Say {
    All,
    NoTimes,
    Least,
}

/// A window whose time has come began anew, and what is left of the new one is not known until the program says so.
fn part(name: &str, (left, resets): (u8, Option<u64>), now: u64, times: bool) -> (String, Level) {
    match resets {
        Some(at) if at <= now => (format!("{name}:reset"), Level::Ok),
        _ => (format!("{name}:{left}%{}", if times { fmt_reset(now, resets) } else { String::new() }), Level::of(left)),
    }
}

/// Both windows, always in the same order; `--` stands for one the program has not told.
fn parts(limit: &Limit, now: u64, say: Say) -> Vec<(String, Level)> {
    let mut windows = vec![("5h", limit.short), ("Wk", limit.week)];
    if limit.third_short.is_some() {
        windows.push(("3P 5h", limit.third_short));
    }
    if limit.third_week.is_some() {
        windows.push(("3P Wk", limit.third_week));
    }
    if say == Say::Least {
        windows.sort_by_key(|(_, window)| window.map_or(101, |(left, resets)| if resets.is_some_and(|at| at <= now) { 100 } else { left }));
        windows.truncate(1);
    }
    windows.into_iter().map(|(name, window)| window.map_or_else(|| (format!("{name}:--"), Level::Unknown), |known| part(name, known, now, say == Say::All))).collect()
}

fn fmt_window_detail(name: &str, window: Window, now: u64) -> (String, Level) {
    match window {
        None => (format!("{name}: --"), Level::Unknown),
        Some((_, Some(at))) if at <= now => (format!("{name}: reset ({})", back_at(now, at)), Level::Ok),
        Some((left, Some(at))) => (format!("{name}: {left}% reset {}{}", back_at(now, at), fmt_reset(now, Some(at))), Level::of(left)),
        Some((left, None)) => (format!("{name}: {left}%"), Level::of(left)),
    }
}

fn short_date(at: u64) -> String {
    let c = lico_util::time::civil(at as i64, lico_util::time::utc_offset(at as i64));
    format!("{}/{}", c.month, c.day)
}

fn fmt_reset_credits(available: Option<u32>, expires_at: Option<u64>) -> (String, Color) {
    let prefix = lang::say("Resets:");
    match available {
        Some(n) if n > 0 => {
            let exp = expires_at.map(|at| format!(" (exp {})", short_date(at))).unwrap_or_default();
            (format!("{prefix} {n}{exp}"), Color::rgb(0x88, 0xD4, 0xFF))
        }
        Some(n) => (format!("{prefix} {n}"), Color::rgb(0x88, 0x94, 0xA4)),
        None => (format!("{prefix} --"), Color::rgb(0x88, 0x94, 0xA4)),
    }
}

fn fmt_updated_age(updated_at: u64, now: u64) -> Option<String> {
    if updated_at == 0 {
        return None;
    }
    let age = now.saturating_sub(updated_at);
    let raw = if age < 60 {
        "just now".to_string()
    } else if age < 3_600 {
        format!("{}m ago", age / 60)
    } else if age < 86_400 {
        format!("{}h ago", age / 3_600)
    } else {
        format!("{}d ago", age / 86_400)
    };
    Some(format!("{} ({})", lang::say("Cached"), lang::say(&raw)))
}

fn popover_rows(limits: &Limits, who: &str, now: u64) -> Vec<PopoverRow> {
    let third = |s: Window, w: Window| if s.is_some() || w.is_some() { (Some(fmt_window_detail("5h", s, now)), Some(fmt_window_detail("Wk", w, now))) } else { (None, None) };
    let mut rows: Vec<PopoverRow> = limits
        .accounts
        .iter()
        .filter(|a| a.who == who)
        .map(|a| {
            let label = if !a.label.is_empty() { a.label.clone() } else if !a.account.is_empty() { a.account.clone() } else { lang::say("Default").into_owned() };
            let ((short_text, short_level), (week_text, week_level)) = (fmt_window_detail("5h", a.short, now), fmt_window_detail("Wk", a.week, now));
            let (third_short, third_week) = third(a.third_short, a.third_week);
            let (resets_text, resets_ink) = fmt_reset_credits(a.reset_available, a.reset_expires_at);
            PopoverRow { label, provider_id: a.provider_id.clone(), account_id: a.account_id.clone(), short_text, short_level, week_text, week_level, third_short, third_week, resets_text, resets_ink, reset_available: a.reset_available, reset_expires_at: a.reset_expires_at, show_reset_btn: a.reset_can_consume && a.reset_available.unwrap_or(0) > 0, updated_at: a.updated_at }
        })
        .collect();
    if rows.is_empty() {
        if let Some(l) = limits.list.iter().find(|l| l.who == who) {
            let ((short_text, short_level), (week_text, week_level)) = (fmt_window_detail("5h", l.short, now), fmt_window_detail("Wk", l.week, now));
            let (third_short, third_week) = third(l.third_short, l.third_week);
            let (resets_text, resets_ink) = fmt_reset_credits(None, None);
            rows.push(PopoverRow { label: lang::say("Default").into_owned(), provider_id: who.to_ascii_lowercase(), account_id: None, short_text, short_level, week_text, week_level, third_short, third_week, resets_text, resets_ink, reset_available: None, reset_expires_at: None, show_reset_btn: false, updated_at: 0 });
        }
    }
    rows
}

/// The pieces of the line grouped by provider, in the longest form that takes no more than `cols` columns; the shortest when none does.
fn line_segs(limits: &[Limit], now: u64, cols: usize) -> Vec<(String, Vec<(String, Color)>)> {
    let mut segs = Vec::new();
    for say in [Say::All, Say::NoTimes, Say::Least] {
        segs.clear();
        let mut total_cols = 0usize;
        for (i, limit) in limits.iter().enumerate() {
            if i > 0 {
                total_cols += super::ui::display_cols(BETWEEN);
            }
            let mut pieces = vec![(limit.who.clone(), NAME_INK)];
            pieces.extend(parts(limit, now, say).into_iter().map(|(text, level)| (format!(" {text}"), level.ink())));
            total_cols += pieces.iter().map(|(text, _)| super::ui::display_cols(&lang::say(text))).sum::<usize>();
            segs.push((limit.who.clone(), pieces));
        }
        if total_cols <= cols {
            break;
        }
    }
    segs
}

#[cfg(test)]
fn line(limits: &[Limit], now: u64, cols: usize) -> Vec<(String, Color)> {
    let mut pieces = Vec::new();
    for (i, (_, seg)) in line_segs(limits, now, cols).into_iter().enumerate() {
        if i > 0 {
            pieces.push((BETWEEN.to_string(), BETWEEN_INK));
        }
        pieces.extend(seg);
    }
    pieces
}

/// The limits as the window has them: the host's last word, the line as drawn last, and per-provider popover state (`M33-P94`, `M33-P97`).
#[derive(Default)]
pub(crate) struct Limits {
    list: Vec<Limit>,
    accounts: Vec<LimitAccount>,
    minute: u64,
    text: String,
    rect: Option<Rect>,
    popover: Option<String>,
    popover_rect: Option<Rect>,
    seg_rects: Vec<(String, Rect)>,
    hover: Option<String>,
    pub(crate) confirm_reset: Option<(String, Option<String>)>,
    pub(crate) busy_refresh: bool,
    pub(crate) busy_reset: bool,
}

impl Limits {
    pub(crate) fn is_open(&self) -> bool {
        self.popover.is_some()
    }

    pub(crate) fn close(&mut self) -> bool {
        self.popover_rect = None;
        self.confirm_reset = None;
        self.popover.take().is_some()
    }
}

impl App {
    /// The host said its status, about once a second: the line is drawn again when it says something new, and each minute for its times.
    pub(crate) fn limits_said(&mut self, status: &Value) {
        let (list, accounts, minute) = (of(status), accounts_of(status), self.clock_now() / 60);
        let has_at = |ws: [Window; 4]| ws.iter().flatten().any(|(_, at)| at.is_some());
        let counts = list.iter().any(|l| has_at([l.short, l.week, l.third_short, l.third_week]))
            || accounts.iter().any(|a| has_at([a.short, a.week, a.third_short, a.third_week]));
        self.dirty |= list != self.ui.limits.list || accounts != self.ui.limits.accounts || (counts && minute != self.ui.limits.minute);
        (self.ui.limits.list, self.ui.limits.accounts, self.ui.limits.minute) = (list, accounts, minute);
        if self.ui.limits.popover.as_ref().is_some_and(|who| !self.ui.limits.list.iter().any(|l| &l.who == who)) {
            self.ui.limits.close();
        }
    }

    fn start_quota_refresh(&mut self, who: &str) {
        if self.socket.is_empty() || self.ui.limits.busy_refresh {
            return;
        }
        let provider = who.to_ascii_lowercase();
        let label = who.to_string();
        self.ui.limits.busy_refresh = true;
        self.dirty = true;
        let req = json!({"op": "quota.refresh", "provider": provider});
        let _ = self.spawn_host_call(req, 15, move |_| AsyncJob::QuotaRefresh { who: label });
    }

    fn start_quota_reset(&mut self, provider_id: &str, account_id: Option<&str>) {
        if self.socket.is_empty() || self.ui.limits.busy_reset {
            return;
        }
        let credit_id = self
            .ui
            .limits
            .accounts
            .iter()
            .find(|a| a.provider_id == provider_id && a.account_id.as_deref() == account_id)
            .and_then(|a| a.reset_next_id.clone());
        let mut req = json!({"op": "quota.reset", "provider": provider_id});
        if let Some(acct) = account_id {
            req["account"] = json!(acct);
        }
        if let Some(cid) = credit_id {
            req["credit_id"] = json!(cid);
        }
        let who = provider_id.to_string();
        let account = account_id.map(str::to_string);
        self.ui.limits.busy_reset = true;
        self.dirty = true;
        let _ = self.spawn_host_call(req, 20, move |_| AsyncJob::QuotaReset { who, account });
    }

    pub(crate) fn on_quota_refresh_done(&mut self, _who: &str, reply: Value) {
        self.ui.limits.busy_refresh = false;
        if reply["ok"] == json!(1) {
            if reply["limits"].is_array() {
                self.limits_said(&json!({"limits": reply["limits"]}));
            }
            self.ui.flash = Some("Quota refreshed.".to_string());
        } else {
            self.ui.flash = Some("Quota refresh failed.".to_string());
        }
        self.dirty = true;
    }

    pub(crate) fn on_quota_reset_done(&mut self, _who: &str, _account: Option<&str>, reply: Value) {
        self.ui.limits.busy_reset = false;
        self.ui.limits.confirm_reset = None;
        if reply["ok"] == json!(1) {
            if reply["limits"].is_array() {
                self.limits_said(&json!({"limits": reply["limits"]}));
            }
            let msg = match reply["outcome"].as_str().unwrap_or("") {
                "reset" => "Reset applied.",
                "alreadyRedeemed" => "Already redeemed.",
                "nothingToReset" => "Nothing to reset right now.",
                "noCredit" => "No reset credits available.",
                _ => "Reset applied.",
            };
            self.ui.flash = Some(msg.to_string());
        } else {
            let err = reply["error"].as_str().unwrap_or("unknown");
            let msg = if err == "provider_reset_unsupported" {
                "Direct reset is not exposed by this provider CLI yet.".to_string()
            } else {
                format!("Reset failed: {err}")
            };
            self.ui.flash = Some(msg);
        }
        self.dirty = true;
    }

    pub(crate) fn limits_hover_moved(&mut self) -> bool {
        let (x, y) = (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32);
        let now = match self.ui.controls.hit_at(x, y) {
            Some(Action::LimitsClick(who)) => Some(who),
            _ => None,
        };
        let changed = now != self.ui.limits.hover;
        self.ui.limits.hover = now;
        changed
    }

    /// Handles left-clicks on provider limit segments, popover actions, and backdrop dismissal.
    pub(crate) fn limits_click(&mut self, hit: &Option<Action>) -> bool {
        if let Some(Action::LimitsOpenUrl(who)) = hit {
            self.ui.limits.close();
            if let Some(url) = provider_usage_url(who) {
                self.open_external_target(url, who);
                self.ui.flash = Some(format!("Opened {who} usage / reset page."));
            }
            self.dirty = true;
            return true;
        }
        if let Some(Action::LimitsRefresh(who)) = hit {
            self.start_quota_refresh(who);
            return true;
        }
        if let Some(Action::LimitsReset(provider_id, account_id)) = hit {
            if self.ui.limits.busy_reset {
                return true;
            }
            let key = (provider_id.clone(), account_id.clone());
            if self.ui.limits.confirm_reset.as_ref() == Some(&key) {
                self.start_quota_reset(provider_id, account_id.as_deref());
            } else {
                self.ui.limits.confirm_reset = Some(key);
                self.dirty = true;
            }
            return true;
        }
        if let Some(Action::LimitsClick(who)) = hit {
            if self.ui.limits.popover.as_deref() == Some(who.as_str()) {
                self.ui.limits.close();
            } else {
                self.ui.limits.confirm_reset = None;
                self.ui.limits.popover = Some(who.clone());
            }
            self.dirty = true;
            return true;
        }
        if self.ui.limits.popover.is_some() {
            if matches!(hit, Some(Action::LimitsPopover)) {
                return true;
            }
            self.ui.limits.close();
            self.dirty = true;
            return true;
        }
        false
    }

    /// Draws the limits at the right end of the line at `y` and says where they begin; the width of the window when there are none.
    pub(crate) fn draw_limits(&mut self, buf: &mut [u32], width: usize, height: usize, y: f32, s: f32) -> f32 {
        (self.ui.limits.rect, self.ui.limits.text) = (None, String::new());
        self.ui.limits.seg_rects.clear();
        if !self.ui.workbench || !self.ui.menu || self.ui.limits.list.is_empty() {
            return width as f32;
        }
        let cols = (width as f32 * MOST_OF_THE_LINE / (self.char_w() * s).max(1.0)) as usize;
        let (segs, line_h) = (line_segs(&self.ui.limits.list, self.clock_now(), cols), self.line_h() * s);
        let Some(fs) = self.font_system.as_mut() else { return width as f32 };
        let swash = self.ui.list_swash.get_or_insert_with(super::SwashCache::new);
        let controls = &mut self.ui.controls;
        let between_w = controls.width(fs, BETWEEN);
        let mut text = String::new();
        let mut wide = 0.0f32;
        for (i, (_, pieces)) in segs.iter().enumerate() {
            if i > 0 {
                text.push_str(BETWEEN);
                wide += between_w;
            }
            for (part_text, _) in pieces {
                text.push_str(part_text);
                wide += controls.width(fs, part_text);
            }
        }
        let left = (width as f32 - 8.0 * s - wide).max(4.0 * s);
        let thick = (1.5 * s).max(1.0);
        let mut x = left;
        for (i, (who, pieces)) in segs.into_iter().enumerate() {
            if i > 0 {
                x += controls.text(fs, swash, buf, width, height, x, y, width as i32, BETWEEN, BETWEEN_INK);
            }
            let seg_x0 = x;
            for (part_text, ink) in &pieces {
                x += controls.text(fs, swash, buf, width, height, x, y, width as i32, part_text, *ink);
            }
            let seg_rect = [seg_x0, y, x, y + line_h];
            let line_color = if self.ui.limits.popover.as_deref() == Some(who.as_str()) {
                Some(SEG_OPEN_LINE)
            } else if self.ui.limits.hover.as_deref() == Some(who.as_str()) {
                Some(SEG_HOVER_LINE)
            } else {
                None
            };
            if let Some(color) = line_color {
                controls::fill(buf, width, height, [seg_rect[0], seg_rect[3] - thick, seg_rect[2], seg_rect[3]], color);
            }
            controls.target(seg_rect, Action::LimitsClick(who.clone()));
            self.ui.limits.seg_rects.push((who, seg_rect));
        }
        (self.ui.limits.rect, self.ui.limits.text) = (Some([left, y, x, y + line_h]), text);
        left
    }

    /// Draws the floating per-account quota/reset popover above the clicked provider segment (`M33-P94`, `M33-P97`).
    pub(crate) fn draw_limits_popover(&mut self, buf: &mut [u32], width: usize, height: usize, s: f32) {
        self.ui.limits.popover_rect = None;
        if !self.ui.workbench || !self.ui.menu {
            return;
        }
        let Some(who) = self.ui.limits.popover.clone() else { return };
        let anchor = self.ui.limits.seg_rects.iter().find(|(w, _)| w == &who).map(|(_, r)| *r).or(self.ui.limits.rect);
        let Some(anchor) = anchor else { return };
        let now = self.clock_now();
        let rows = popover_rows(&self.ui.limits, &who, now);
        let title = lang::say(&format!("{who} quota / reset")).into_owned();
        let freshest_updated = rows.iter().map(|r| r.updated_at).max().unwrap_or(0);
        let age_suffix = fmt_updated_age(freshest_updated, now).map(|a| format!("  {a}"));
        let empty = lang::say("No quota reported yet").into_owned();
        let refresh_label = lang::say(if self.ui.limits.busy_refresh { "Refreshing..." } else { "Refresh" }).into_owned();
        let usage_btn = provider_usage_url(&who).map(|_| lang::say("Open usage / reset page").into_owned());
        let reset_idle = lang::say("Reset now").into_owned();
        let reset_confirm = lang::say("Confirm reset?").into_owned();
        let reset_busy = lang::say("Resetting...").into_owned();
        let third_hdr = format!("  {}", lang::say("3P (Claude / GPT)"));
        let confirm_state = self.ui.limits.confirm_reset.clone();
        let busy_reset = self.ui.limits.busy_reset;
        let lh = self.line_h() * s;
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(super::SwashCache::new);
        let controls = &mut self.ui.controls;
        let _own = lang::as_is();
        let pad_x = (10.0 * s).round();
        let pad_y = (6.0 * s).round();
        let row_gap = (4.0 * s).round();
        let btn_gap = (6.0 * s).round();
        let btn_h = (lh + 2.0 * s).ceil();
        let refresh_w = controls.width(fs, &refresh_label) + 12.0 * s;
        let usage_w = usage_btn.as_ref().map_or(0.0, |b| controls.width(fs, b) + 12.0 * s);
        let footer_side_by_side_w = if usage_btn.is_some() { refresh_w + btn_gap + usage_w } else { refresh_w };
        let mut widest = (controls.width(fs, &title) + age_suffix.as_ref().map_or(0.0, |a| controls.width(fs, a))).max(footer_side_by_side_w);
        if rows.is_empty() {
            widest = widest.max(controls.width(fs, &empty));
        } else {
            for r in &rows {
                widest = widest.max(controls.width(fs, &r.label));
                widest = widest.max(controls.width(fs, &format!("  {}", r.short_text)));
                widest = widest.max(controls.width(fs, &format!("  {}", r.week_text)));
                if let (Some(ts), Some(tw)) = (&r.third_short, &r.third_week) {
                    widest = widest.max(controls.width(fs, &third_hdr)).max(controls.width(fs, &format!("    {}", ts.0))).max(controls.width(fs, &format!("    {}", tw.0)));
                }
                widest = widest.max(controls.width(fs, &format!("  {}", r.resets_text)));
                if r.show_reset_btn {
                    let is_conf = confirm_state.as_ref().is_some_and(|(p, a)| p == &r.provider_id && a == &r.account_id);
                    let rlabel = if is_conf && busy_reset { &reset_busy } else if is_conf { &reset_confirm } else { &reset_idle };
                    widest = widest.max(controls.width(fs, rlabel) + 16.0 * s);
                }
            }
        }
        let margin = 4.0 * s;
        let card_w = (widest + 2.0 * pad_x).ceil().min((width as f32 - 2.0 * margin).max(40.0));
        let inner_w = (card_w - 2.0 * pad_x).max(20.0);
        let stack_footer = usage_btn.is_some() && inner_w < footer_side_by_side_w;
        let body_h = if rows.is_empty() {
            lh
        } else {
            rows.iter()
                .map(|r| 4.0 * lh + if r.third_short.is_some() || r.third_week.is_some() { 3.0 * lh } else { 0.0 } + if r.show_reset_btn { 2.0 * s + btn_h } else { 0.0 })
                .sum::<f32>()
                + rows.len().saturating_sub(1) as f32 * row_gap
        };
        let footer_btns_h = if stack_footer { btn_h * 2.0 + row_gap } else { btn_h };
        let footer_h = row_gap + 1.0 + row_gap + footer_btns_h;
        let card_h = (pad_y * 2.0 + lh + row_gap + 1.0 + body_h + footer_h).ceil();
        let x0 = (anchor[2] - card_w).min(width as f32 - margin - card_w).max(margin).floor();
        let y0 = (anchor[1] - margin - card_h).min(height as f32 - margin - card_h).max(margin).floor();
        let pop = [x0, y0, (x0 + card_w).min(width as f32 - margin), (y0 + card_h).min(height as f32 - margin)];
        controls::fill(buf, width, height, [pop[0] - 1.0, pop[1] - 1.0, pop[2] + 1.0, pop[3] + 1.0], POPOVER_BORDER);
        controls::fill(buf, width, height, pop, POPOVER_BG);
        controls.target(pop, Action::LimitsPopover);
        let clip = (pop[2] - 2.0 * s) as i32;
        let mut y = pop[1] + pad_y;
        let tx = pop[0] + pad_x + controls.text(fs, swash, buf, width, height, pop[0] + pad_x, y, clip, &title, Color::rgb(0xEC, 0xF2, 0xF8));
        if let Some(ref age) = age_suffix {
            controls.text(fs, swash, buf, width, height, tx, y, clip, age, Color::rgb(0x88, 0x94, 0xA4));
        }
        y += lh + (row_gap * 0.5).floor();
        controls::fill(buf, width, height, [pop[0] + pad_x, y, pop[2] - pad_x, y + 1.0], POPOVER_RULE);
        y += 1.0 + (row_gap * 0.5).ceil();
        if rows.is_empty() {
            controls.text(fs, swash, buf, width, height, pop[0] + pad_x, y, clip, &empty, Color::rgb(0x88, 0x94, 0xA4));
            y += lh;
        } else {
            let label_ink = Color::rgb(0xD8, 0xE2, 0xEE);
            for (i, r) in rows.iter().enumerate() {
                if i > 0 {
                    y += row_gap;
                }
                controls.text(fs, swash, buf, width, height, pop[0] + pad_x, y, clip, &r.label, label_ink);
                y += lh;
                controls.text(fs, swash, buf, width, height, pop[0] + pad_x, y, clip, &format!("  {}", r.short_text), r.short_level.ink());
                y += lh;
                controls.text(fs, swash, buf, width, height, pop[0] + pad_x, y, clip, &format!("  {}", r.week_text), r.week_level.ink());
                y += lh;
                if let (Some(ts), Some(tw)) = (&r.third_short, &r.third_week) {
                    controls.text(fs, swash, buf, width, height, pop[0] + pad_x, y, clip, &third_hdr, label_ink);
                    y += lh;
                    controls.text(fs, swash, buf, width, height, pop[0] + pad_x, y, clip, &format!("    {}", ts.0), ts.1.ink());
                    y += lh;
                    controls.text(fs, swash, buf, width, height, pop[0] + pad_x, y, clip, &format!("    {}", tw.0), tw.1.ink());
                    y += lh;
                }
                controls.text(fs, swash, buf, width, height, pop[0] + pad_x, y, clip, &format!("  {}", r.resets_text), r.resets_ink);
                y += lh;
                if r.show_reset_btn {
                    y += 2.0 * s;
                    let is_conf = confirm_state.as_ref().is_some_and(|(p, a)| p == &r.provider_id && a == &r.account_id);
                    let (rlabel, bg, ink, border) = if is_conf && busy_reset {
                        (&reset_busy, 0xFF3A_3020, Color::rgb(0xF5, 0xBD, 0x58), Some(0xFFA8_7C32))
                    } else if is_conf {
                        (&reset_confirm, 0xFF5A_3816, Color::rgb(0xFF, 0xDE, 0x94), Some(0xFFF5_BD58))
                    } else {
                        (&reset_idle, 0xFF1F_3D58, Color::rgb(0xA8, 0xDA, 0xFF), None)
                    };
                    let rx0 = pop[0] + pad_x + 4.0 * s;
                    let rw = (controls.width(fs, rlabel) + 12.0 * s).min((pop[2] - pad_x - rx0).max(20.0));
                    let rrect = [rx0, y, (rx0 + rw).min(pop[2] - pad_x), (y + btn_h).min(pop[3] - 2.0 * s)];
                    if let Some(bc) = border {
                        controls::fill(buf, width, height, [rrect[0] - 1.0, rrect[1] - 1.0, rrect[2] + 1.0, rrect[3] + 1.0], bc);
                    }
                    controls::fill(buf, width, height, rrect, bg);
                    controls.text(fs, swash, buf, width, height, rrect[0] + 6.0 * s, rrect[1] + s, rrect[2] as i32, rlabel, ink);
                    controls.target(rrect, Action::LimitsReset(r.provider_id.clone(), r.account_id.clone()));
                    y += btn_h;
                }
            }
        }
        y += row_gap;
        controls::fill(buf, width, height, [pop[0] + pad_x, y, pop[2] - pad_x, y + 1.0], POPOVER_RULE);
        y += 1.0 + row_gap;
        let max_y = pop[3] - 2.0 * s;
        if stack_footer {
            let ref_rect = [pop[0] + pad_x, y, pop[2] - pad_x, (y + btn_h).min(max_y)];
            controls::fill(buf, width, height, ref_rect, 0xFF22_3348);
            controls.text(fs, swash, buf, width, height, ref_rect[0] + 6.0 * s, ref_rect[1] + s, ref_rect[2] as i32, &refresh_label, Color::rgb(0x9E, 0xD0, 0xFF));
            controls.target(ref_rect, Action::LimitsRefresh(who.clone()));
            if let Some(btn) = usage_btn {
                let uy = ref_rect[3] + row_gap;
                let url_rect = [pop[0] + pad_x, uy, pop[2] - pad_x, (uy + btn_h).min(max_y)];
                controls::fill(buf, width, height, url_rect, 0xFF22_3348);
                controls.text(fs, swash, buf, width, height, url_rect[0] + 6.0 * s, url_rect[1] + s, url_rect[2] as i32, &btn, Color::rgb(0x9E, 0xD0, 0xFF));
                controls.target(url_rect, Action::LimitsOpenUrl(who));
            }
        } else {
            let ref_x1 = if usage_btn.is_some() { (pop[0] + pad_x + refresh_w).min(pop[2] - pad_x) } else { pop[2] - pad_x };
            let ref_rect = [pop[0] + pad_x, y, ref_x1, (y + btn_h).min(max_y)];
            controls::fill(buf, width, height, ref_rect, 0xFF22_3348);
            controls.text(fs, swash, buf, width, height, ref_rect[0] + 6.0 * s, ref_rect[1] + s, ref_rect[2] as i32, &refresh_label, Color::rgb(0x9E, 0xD0, 0xFF));
            controls.target(ref_rect, Action::LimitsRefresh(who.clone()));
            if let Some(btn) = usage_btn {
                let ux0 = ref_rect[2] + btn_gap;
                let url_rect = [ux0, y, pop[2] - pad_x, (y + btn_h).min(max_y)];
                controls::fill(buf, width, height, url_rect, 0xFF22_3348);
                controls.text(fs, swash, buf, width, height, url_rect[0] + 6.0 * s, url_rect[1] + s, url_rect[2] as i32, &btn, Color::rgb(0x9E, 0xD0, 0xFF));
                controls.target(url_rect, Action::LimitsOpenUrl(who));
            }
        }
        self.ui.limits.popover_rect = Some(pop);
    }

    /// The last line of the window: the limits at its right end, and the hints of the keys in the room before them.
    pub(crate) fn draw_last_line(&mut self, buf: &mut [u32], width: usize, height: usize, y: f32, s: f32) {
        let room = self.draw_limits(buf, width, height, y, s) - 24.0 * s;
        let hint = self.hint_text(room.max(0.0) as usize, s);
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(super::SwashCache::new);
        self.ui.controls.text(fs, swash, buf, width, height, 4.0 * s, y, room as i32, &hint, Color::rgb(0x9A, 0xA4, 0xB0));
    }

    pub(crate) fn limits_json(&self) -> Value {
        let now = self.clock_now();
        let levels: Vec<Value> = self.ui.limits.list.iter().map(|l| json!({"who": l.who, "parts": parts(l, now, Say::All).iter().map(|(text, level)| json!([text, level.word()])).collect::<Vec<_>>()})).collect();
        let popover = match &self.ui.limits.popover {
            None => json!({"open": false}),
            Some(who) => {
                let popover_rows_data = popover_rows(&self.ui.limits, who, now);
                let freshest = popover_rows_data.iter().map(|r| r.updated_at).max().unwrap_or(0);
                let rows: Vec<Value> = popover_rows_data
                    .into_iter()
                    .map(|r| {
                        let mut obj = json!({"label": r.label, "short": r.short_text, "short_level": r.short_level.word(), "week": r.week_text, "week_level": r.week_level.word(), "resets": r.resets_text, "reset_credits_available": r.reset_available, "reset_credits_expires_at": r.reset_expires_at, "can_reset": r.show_reset_btn, "updated_at": r.updated_at});
                        if let (Some((ts, tl)), Some((tw, wl))) = (&r.third_short, &r.third_week) {
                            (obj["third_short"], obj["third_short_level"], obj["third_week"], obj["third_week_level"]) = (json!(ts), json!(tl.word()), json!(tw), json!(wl.word()));
                        }
                        obj
                    })
                    .collect();
                json!({"open": true, "who": who, "rect": self.ui.limits.popover_rect, "updated_at": freshest, "rows": rows})
            }
        };
        json!({"text": self.ui.limits.text, "rect": self.ui.limits.rect, "list": levels, "popover": popover})
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/limits_tests.rs"]
mod tests;

/// Official web usage / quota-reset page for a known provider (opened in the person's own browser).
pub(crate) fn provider_usage_url(who: &str) -> Option<&'static str> {
    match who.to_ascii_lowercase().as_str() {
        "claude" => Some("https://claude.ai/settings/usage"),
        "codex" => Some("https://chatgpt.com/codex/settings/usage"),
        "agy" => Some("https://antigravity.google/account"),
        _ => None,
    }
}

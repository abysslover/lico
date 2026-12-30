//! A card of the Chats tab, one line (M33-P39, the owner's words of 2026-12-28; two lines since `M22-P04c`): a small picture of the provider, the title, a square for how much the conversation holds, the state as
//! a picture (a disc while the chat is open, green, orange or red by its memory; a ring when its tab is closed; a square when it ended) and the time of the last access in a colour that says how old it is. What
//! was said last, and the whole title, are in the box beside the card under the pointer (`talktip.rs`); the folder is on the line at the bottom and in the hint row. The list, its fetch and its paging stay in
//! `sidebar_chats.rs`; this file is what a card says and how it is laid out and drawn.

use cosmic_text::{Color, FontSystem, SwashCache};
use serde_json::{json, Value};

use super::controls::{fill, Controls, Rect};
use super::sidebar::HOME_PATH;
use super::sidebar_chats::ChatEntry;
use super::sidebar_render::clip_cols;
use super::ui::icons::{self, Icon};
use super::ui::{ctxrow, icon_argb, icon_of, memrow, Row};
use super::App;

const GOLD: Color = Color::rgb(0xFA, 0xD2, 0x6E);
const GREY: Color = Color::rgb(0x98, 0xA6, 0xB8);
/// The key of a lost login: the red of the window's other things that went wrong.
const LOST: Color = Color::rgb(0xF0, 0x76, 0x76);

/// How old a chat is, in four steps: the colour of its time. One colour beyond a week: nobody follows the age of an old chat any finer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum AgeClass {
    Fresh, // under an hour
    Today, // under a day
    Week,  // under a week
    Old,
}

impl AgeClass {
    pub(super) fn name(self) -> &'static str {
        match self {
            AgeClass::Fresh => "fresh",
            AgeClass::Today => "today",
            AgeClass::Week => "week",
            AgeClass::Old => "old",
        }
    }

    pub(super) fn ink(self) -> Color {
        match self {
            AgeClass::Fresh => Color::rgb(0x5C, 0xC8, 0xFF),
            AgeClass::Today => Color::rgb(0x8F, 0xB4, 0xD8),
            AgeClass::Week => Color::rgb(0x8C, 0x98, 0xA8),
            AgeClass::Old => Color::rgb(0x5E, 0x6C, 0x7E),
        }
    }
}

/// The time of the last access in at most four characters: `now`, `5m`, `3h`, `4d`, `3w`, `5mo`, `1y`. Nothing is finer than a minute; beyond a week it is weeks, then months, then years.
pub(super) fn age_label(now: u64, updated_at: u64) -> String {
    if updated_at == 0 || now < updated_at + 60 {
        return "now".into();
    }
    let d = now - updated_at;
    match d {
        d if d < 3_600 => format!("{}m", d / 60),
        d if d < 86_400 => format!("{}h", d / 3_600),
        d if d < 7 * 86_400 => format!("{}d", d / 86_400),
        d if d < 30 * 86_400 => format!("{}w", d / (7 * 86_400)),
        d if d < 365 * 86_400 => format!("{}mo", d / (30 * 86_400)),
        d => format!("{}y", d / (365 * 86_400)),
    }
}

/// The day an archived conversation was last spoken in (`12-26`; `2025-12` of another year): an age would go on growing, and the person archived it to have it stand still (`M31-P07w`).
pub(super) fn day_label(now: u64, at: u64, offset: i64) -> String {
    let (day, today) = (lico_util::time::civil(at as i64, offset), lico_util::time::civil(now as i64, offset));
    if day.year == today.year { format!("{:02}-{:02}", day.month, day.day) } else { format!("{}-{:02}", day.year, day.month) }
}

/// The exact local date and time of a unix timestamp (`YYYY-MM-DD HH:MM:SS`), for hover details on archived cards.
pub(super) fn exact_time(at: u64, offset: i64) -> String {
    let c = lico_util::time::civil(at as i64, offset);
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", c.year, c.month, c.day, c.hour, c.minute, c.second)
}

/// The exact local date and time of `at` in the system's timezone at that moment; none when unknown (`at == 0`).
pub(super) fn exact_time_local(at: u64) -> Option<String> {
    (at > 0).then(|| exact_time(at, lico_util::time::utc_offset(at as i64)))
}

/// The time of a card: the age, and the day for one that is archived.
fn time_label(now: u64, it: &ChatEntry) -> String {
    if it.archived && it.updated_at > 0 { day_label(now, it.updated_at, lico_util::time::utc_offset(it.updated_at as i64)) } else { age_label(now, it.updated_at) }
}

pub(super) fn age_class(now: u64, updated_at: u64) -> AgeClass {
    let d = now.saturating_sub(updated_at);
    match d {
        _ if updated_at == 0 => AgeClass::Old,
        d if d < 3_600 => AgeClass::Fresh,
        d if d < 86_400 => AgeClass::Today,
        d if d < 7 * 86_400 => AgeClass::Week,
        _ => AgeClass::Old,
    }
}

/// The age in a sentence: `just now`, `10m ago`.
fn age_words(now: u64, updated_at: u64) -> String {
    match age_label(now, updated_at).as_str() {
        "now" => "just now".to_string(),
        short => format!("{short} ago"),
    }
}

/// What a card says of its chat's session: open in a tab of this window (and how its memory is), its tab closed, or ended; nothing for a chat that is not open.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum State {
    None,
    Open(lico_memguard::Level),
    Closed,
    Ended,
}

impl State {
    pub(super) fn name(self) -> &'static str {
        match self {
            State::None => "none",
            State::Open(_) => "open",
            State::Closed => "closed",
            State::Ended => "ended",
        }
    }

    /// The memory level of an open chat, as the word of the window state.
    pub(super) fn memory_name(self) -> Option<&'static str> {
        match self {
            State::Open(lico_memguard::Level::Ok) => Some("ok"),
            State::Open(lico_memguard::Level::Orange) => Some("orange"),
            State::Open(lico_memguard::Level::Red) => Some("red"),
            _ => None,
        }
    }

    /// The colour of the picture: the memory colours of the tab list for an open chat (green while it is fine).
    pub(super) fn ink(self) -> Color {
        match self {
            State::Open(level) => memrow::ink(level, memrow::GREEN),
            State::Closed => GOLD,
            State::Ended | State::None => GREY,
        }
    }
}

/// The state of a card. A chat that is open in a tab takes it from the tab list (the window has the figures; a stalled session is at least orange); a chat whose tab the list does not
/// know falls back to what the fetch said.
pub(super) fn state_of(it: &ChatEntry, row: Option<&Row>, now: u64) -> State {
    let state = row.map(|r| r.state.as_str()).or(it.open_state.as_deref());
    match state {
        Some("running") => State::Open(row.map_or(lico_memguard::Level::Ok, |r| {
            let level = memrow::level(r);
            if memrow::stalled(r, now) { level.max(lico_memguard::Level::Orange) } else { level }
        })),
        Some("disconnected") => State::Closed,
        Some("exited") => State::Ended,
        _ => State::None,
    }
}

/// What tells the list that a card has to be drawn again: the session, its state and its level, for every row.
pub(super) fn rows_sig(rows: &[Row], now: u64) -> String {
    rows.iter().map(|r| format!("{}:{}:{}:{}", r.session, r.state, memrow::level(r) as u8 + 4 * ctxrow::level(r).map_or(0, |l| 1 + l as u8), u8::from(memrow::stalled(r, now)))).collect::<Vec<_>>().join(",")
}

/// Who a card belongs to, when that is worth a word: another account of the provider, or an ssh host. The provider's own default home says nothing.
fn who_of(it: &ChatEntry) -> Option<&str> {
    it.account_label.as_deref().or(it.ssh_host.as_deref()).filter(|l| !l.starts_with("Native ("))
}

/// Where a session is, short: `lico://home` for a global session, else the last two components of its folder (`work/api`), whole when it has only one (`/srv`).
pub(super) fn folder_of(it: &ChatEntry) -> Option<String> {
    if it.global {
        return Some(HOME_PATH.to_string());
    }
    let cwd = it.cwd.as_deref()?;
    let mut tail: Vec<&str> = cwd.rsplit('/').filter(|c| !c.is_empty()).take(2).collect();
    tail.reverse();
    (!tail.is_empty()).then(|| tail.join("/"))
}

/// The sentence of the hint row for a card under the pointer: the title, the time, the state in words with its memory figure, the folder, who, the id; cut to `cols` columns with the title
/// giving way first.
pub(super) fn hint_of(it: &ChatEntry, state: State, row: Option<&Row>, now: u64, cols: usize) -> String {
    let rest = if it.provider == "browser" {
        format!("{} / {}", age_words(now, it.updated_at), it.provider_session) // a remembered page: the whole address, and a click opens it
    } else {
        session_rest(it, state, row, now)
    };
    let rest = rest.split(" / ").map(lico_gui_primitives::lang::say).collect::<Vec<_>>().join(" / ");
    let room = cols.saturating_sub(super::ui::display_cols(&rest) + 3).max(12);
    memrow::cut_cols(&format!("{} / {rest}", clip_cols(&it.title, room)), cols)
}

/// The hint row of a session after its title: the time, the state in words with its memory figure, the folder, who, the id.
fn session_rest(it: &ChatEntry, state: State, row: Option<&Row>, now: u64) -> String {
    let mut rest = vec![if it.archived {
        match exact_time_local(it.updated_at) {
            Some(exact) => format!("last spoken in on {exact}"),
            None => format!("last spoken in on {}", time_label(now, it)),
        }
    } else {
        age_words(now, it.updated_at)
    }];
    if it.deleted {
        rest.push("deleted: the record of the conversation is gone".into());
    }
    if it.archived {
        rest.push("archived: a click opens it to be read, the right button takes it out".into());
    }
    if it.subagents > 0 {
        rest.push(format!("{} sub-agent{}", it.subagents, if it.subagents == 1 { "" } else { "s" }));
    }
    let figure = row.map(|r| if r.rss_kb > 0 { r.rss_kb } else { r.memory_kb }).filter(|kb| *kb > 0).map(memrow::long);
    match state {
        State::Open(level) => {
            let tail = match level {
                lico_memguard::Level::Ok => "",
                lico_memguard::Level::Orange => ", memory high",
                lico_memguard::Level::Red => ", memory over the limit",
            };
            rest.extend(row.and_then(ctxrow::hint));
            rest.push(format!("open{}{tail}", figure.map(|f| format!(", {f}")).unwrap_or_default()));
        }
        State::Closed if it.archived => {}
        State::Closed => rest.push("tab closed, a click opens it again".into()),
        State::Ended => rest.push("ended".into()),
        State::None if it.running_elsewhere => rest.push("written by another program, cannot be resumed here".into()),
        State::None => {}
    }
    rest.extend(folder_of(it));
    rest.extend(who_of(it).map(str::to_string));
    rest.push(format!("#{}", &it.provider_session[..it.provider_session.len().min(8)]));
    rest.join(" / ")
}

/// The height of a card at scale `s` with lines `lh` high, the gap under it with it.
pub(super) fn card_h(s: f32, lh: f32) -> f32 {
    (lh + 4.0 * s).max(8.0)
}

/// Where the parts of a card are, from the left: the picture, the title, the key, the number, the square, the state and the time.
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct Layout {
    pub icon: Rect,
    pub title: Rect,
    pub time: Rect,
    pub glyph: Rect,
    /// Where the key of a lost login is (`M25-P23b`), all zero for a card whose account is fine.
    pub key: Rect,
    /// The number of sub-agents (`M25-P27`), all zero for a conversation with none.
    pub count: Rect,
    /// The square of the context (`M31-P07v`), left of the state's picture; all zero while it is not known how much the conversation holds.
    pub context: Rect,
}

impl Layout {
    /// The left end of what stands right of the title.
    fn edge(&self) -> f32 {
        [self.key, self.count, self.context].iter().filter(|r| r[2] > 0.0).fold(self.glyph[0], |x, r| x.min(r[0]))
    }

    /// A part `w` wide and `h` high left of the others, `gap` apart from them; the title gives the room up.
    fn add(&mut self, w: f32, h: f32, gap: f32, s: f32) -> Rect {
        let right = self.edge() - gap;
        let middle = (self.title[1] + self.title[3]) * 0.5;
        self.title[2] = self.title[2].min((right - w - 6.0 * s).max(self.title[0]));
        [right - w, middle - h * 0.5, right, middle + h * 0.5]
    }
}

/// The parts of a card `card` at scale `s`, its line `lh` high, with a time column `time_w` wide.
pub(super) fn layout(card: Rect, s: f32, lh: f32, time_w: f32) -> Layout {
    let middle = (card[1] + card[3]) * 0.5;
    let (icon, mark) = ((lh * 0.75).round().max(6.0), (lh * 0.6).round().max(6.0));
    let x = card[0] + 5.0 * s;
    let text_x = x + icon + 5.0 * s;
    let right = card[2] - 6.0 * s;
    let (top, bottom) = (middle - lh * 0.5, middle + lh * 0.5);
    let time = [right - time_w, top, right, bottom];
    let glyph = [time[0] - 5.0 * s - mark, middle - mark * 0.5, time[0] - 5.0 * s, middle + mark * 0.5];
    Layout { icon: [x, middle - icon * 0.5, x + icon, middle + icon * 0.5], title: [text_x, top, (glyph[0] - 6.0 * s).max(text_x), bottom], time, glyph, ..Layout::default() }
}

/// The layout of a card whose conversation's size is known: the square stands left of the state's picture.
pub(super) fn squared(mut lay: Layout, s: f32) -> Layout {
    let side = lay.glyph[2] - lay.glyph[0];
    lay.context = lay.add(side, side, 4.0 * s, s);
    lay
}

/// What a card says of its sub-agents: their number, `99+` when more, nothing when none.
pub(super) fn count_text(n: u32) -> String {
    match n {
        0 => String::new(),
        1..=99 => n.to_string(),
        _ => "99+".into(),
    }
}

/// The layout of a card whose conversation had sub-agents (`M25-P27`): the number, `w` wide.
pub(super) fn counted(mut lay: Layout, w: f32, s: f32) -> Layout {
    lay.count = lay.add(w, lay.title[3] - lay.title[1], 6.0 * s, s);
    lay
}

/// The layout of a card whose account has lost its login (`M25-P23b`): a key as high as the line (it is a wide shape and fills little of its square).
pub(super) fn keyed(mut lay: Layout, s: f32) -> Layout {
    let size = lay.title[3] - lay.title[1];
    lay.key = lay.add(size, size, 4.0 * s, s);
    lay
}

fn argb(c: Color) -> u32 {
    0xFF00_0000 | (u32::from(c.r()) << 16) | (u32::from(c.g()) << 8) | u32::from(c.b())
}

/// The picture of a state in `r`: a disc, a ring (`ground` is the colour of the card under it) or a small square; nothing for no state. Nothing is drawn outside `r`.
pub(super) fn draw_glyph(buf: &mut [u32], width: usize, height: usize, state: State, r: Rect, ground: u32) {
    let ink = argb(state.ink());
    let d = (r[2] - r[0]).min(r[3] - r[1]);
    let (cx, cy) = ((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5);
    let disc = |buf: &mut [u32], radius: f32, col: u32| {
        for i in 0..(2.0 * radius).ceil() as usize {
            let y = (cy - radius).round() + i as f32;
            let half = (radius * radius - (y + 0.5 - cy).powi(2)).max(0.0).sqrt();
            fill(buf, width, height, [(cx - half).round().max(r[0]), y.max(r[1]), (cx + half).round().min(r[2]), (y + 1.0).min(r[3])], col);
        }
    };
    match state {
        State::None => {}
        State::Open(_) => disc(buf, d * 0.5, ink),
        State::Closed => {
            disc(buf, d * 0.5, ink);
            disc(buf, d * 0.5 - (d * 0.22).max(1.5), ground);
        }
        State::Ended => {
            let q = (d * 0.16).round();
            fill(buf, width, height, [(cx - d * 0.5 + q).round(), (cy - d * 0.5 + q).round(), (cx + d * 0.5 - q).round(), (cy + d * 0.5 - q).round()], ink);
        }
    }
}

/// What was drawn for a card: what the window state and the tests read.
#[derive(Clone, Default)]
pub(super) struct Shown {
    pub layout: Layout,
    pub icon: &'static str,
    pub title_shown: String, // cut to the line; the whole one is in the box beside the card
    pub age: String,
    pub age_class: &'static str,
    pub state: &'static str,
    pub memory: Option<&'static str>,
    pub context: Option<&'static str>, // the colour of the square: how much the conversation holds against the person's limit
    pub lost: bool, // the account of the chat has lost its login: the key is drawn and a click on it opens the sign-in (`M25-P23b`)
    pub count: String, // the number of sub-agents as drawn (`M25-P27`), empty for none
    pub deleted: bool, // the card of sub-agents whose conversation's record is gone: its title is dim and a click opens nothing
    pub archived: bool, // put away: its title is dim
}

impl Shown {
    pub(super) fn add_to(&self, v: &mut Value) {
        v["icon"] = json!(self.icon);
        v["title_shown"] = json!(self.title_shown);
        v["age"] = json!(self.age);
        v["age_class"] = json!(self.age_class);
        v["state"] = json!(self.state);
        v["memory"] = json!(self.memory);
        v["context"] = json!(self.context);
        v["context_rect"] = json!(self.layout.context);
        v["icon_rect"] = json!(self.layout.icon);
        v["title_rect"] = json!(self.layout.title);
        v["time_rect"] = json!(self.layout.time);
        v["glyph_rect"] = json!(self.layout.glyph);
        v["lost"] = json!(self.lost);
        v["key_rect"] = json!(self.layout.key);
        v["count"] = json!(self.count);
        v["count_rect"] = json!(self.layout.count);
        v["deleted"] = json!(self.deleted);
        v["archived"] = json!(self.archived);
    }
}

/// Draws a card (`r`, on `fill`) and says what it drew. `col_w` is the width of one column at the window's scale.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_card(controls: &mut Controls, fs: &mut FontSystem, swash: &mut SwashCache, buf: &mut [u32], width: usize, height: usize, r: Rect, ground: u32, it: &ChatEntry, state: State, context: Option<lico_memguard::Level>, lost: bool, now: u64, s: f32, lh: f32, col_w: f32) -> Shown {
    let time_w = controls.width(fs, if it.archived { "2025-12" } else { "12mo" });
    let count = count_text(it.subagents);
    let lay = layout(r, s, lh, time_w);
    let lay = if context.is_some() { squared(lay, s) } else { lay };
    let lay = if count.is_empty() { lay } else { counted(lay, controls.width(fs, &count), s) };
    let lay = if lost { keyed(lay, s) } else { lay };
    let ink = Color::rgb(0xEA, 0xF0, 0xF7);
    icons::draw(buf, width, height, icon_of(&it.provider), lay.icon, icon_argb(&it.provider), ground);
    let cols = |r: Rect| ((r[2] - r[0]).max(24.0) / col_w) as usize;
    let title_ink = if it.deleted || it.archived { GREY } else { ink };
    let title_shown = clip_cols(it.title.trim(), cols(lay.title));
    let own = lico_gui_primitives::lang::as_is(); // the title is the person's or the program's
    controls.text(fs, swash, buf, width, height, lay.title[0], lay.title[1], lay.title[2] as i32, &title_shown, title_ink);
    drop(own);
    if !count.is_empty() {
        controls.text(fs, swash, buf, width, height, lay.count[0], lay.count[1], lay.count[2] as i32 + 1, &count, GREY);
    }
    let (age, class) = (time_label(now, it), if it.archived { AgeClass::Old } else { age_class(now, it.updated_at) });
    let w = controls.width(fs, &age);
    controls.text(fs, swash, buf, width, height, lay.time[2] - w, lay.time[1], r[2] as i32, &age, class.ink());
    draw_glyph(buf, width, height, state, lay.glyph, ground);
    if let Some(level) = context {
        ctxrow::draw(buf, width, height, lay.context, level);
    }
    if lost {
        icons::draw(buf, width, height, Icon::Key, lay.key, argb(LOST), ground);
    }
    Shown { layout: lay, icon: icon_of(&it.provider).name(), title_shown, age, age_class: class.name(), state: state.name(), memory: state.memory_name(), context: context.map(ctxrow::name), lost, count, deleted: it.deleted, archived: it.archived }
}

impl App {
    /// The hint row's sentence for the card under the pointer.
    pub(crate) fn chat_hover_hint(&self, cols: usize) -> Option<String> {
        let key = self.ui.mem.chat_hover.as_ref()?;
        let it = self.ui.sidebar.chats.entry_by_key(key)?;
        let row = it.open_session.as_ref().and_then(|sid| self.ui.rows.iter().find(|r| &r.session == sid));
        let now = self.clock_now();
        Some(hint_of(it, state_of(it, row, now), row, now, cols))
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/chatcard_tests.rs"]
mod tests;

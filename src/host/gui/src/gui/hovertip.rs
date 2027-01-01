//! The box that says what the pointer is on (M33-P37, the owner's words of 2026-12-28): the marks of a session say its memory and its context, and a picture or a sign without a word says what it is and
//! what a click on it does. It stands beside what it is about, takes no click, and is not there where another box lies over the thing. What a button means is said in `word_of`; a picture that is no button
//! leaves a note where it is drawn (`Controls::note`).

use cosmic_text::{Color, SwashCache};
use serde_json::{json, Value};

use super::chatcard::{self, State};
use super::contextlines;
use super::controls::{self, Action, FileSpot, Rect};
use super::marktip::{self, Mark};
use super::menu::Cmd;
use super::talktip::{self, Talk};
use super::ui::{ctxrow, toolbar::ToolBtn};
use super::App;
use lico_gui_primitives::lang;
use lico_gui_terminal::screen;
use lico_memguard::Level;

const GROUND: u32 = 0xFF16_202D;
const DIVIDER: u32 = 0xFF2C_3D52;
/// A name takes at most this many lines of the box.
const NAME: usize = 3;

/// Visual section kinds for grouping consecutive tooltip lines into tinted bands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    Header,
    Meta,
    Context,
    Health(Level),
    UserSaid,
    AgentSaid,
}

#[derive(Clone, Copy)]
struct BandStyle {
    bg: u32,
    stripe: Option<u32>,
    ink: Color,
}

impl Section {
    fn of(index: usize, mark: Mark) -> Section {
        match mark {
            Mark::Name => Section::Header,
            Mark::Meta => Section::Meta,
            Mark::ContextLine => Section::Context,
            Mark::Memory(State::Open(level)) | Mark::Context(level) | Mark::Warn(level) => Section::Health(level),
            Mark::Memory(_) => Section::Meta,
            Mark::Said { person: true } => Section::UserSaid,
            Mark::Said { person: false } => Section::AgentSaid,
            Mark::None if index == 0 => Section::Header,
            Mark::None => Section::Meta,
        }
    }

    fn style(self) -> BandStyle {
        match self {
            Section::Header => BandStyle { bg: 0xFF1E_2C3E, stripe: None, ink: Color::rgb(0xEC, 0xF2, 0xF8) },
            Section::Meta => BandStyle { bg: 0xFF15_1E2A, stripe: Some(0xFF4A_6078), ink: Color::rgb(0xA2, 0xB2, 0xC4) },
            Section::Context => BandStyle { bg: 0xFF14_2336, stripe: Some(0xFF4A_90D9), ink: Color::rgb(0xBC, 0xDA, 0xF6) },
            Section::Health(Level::Ok) => BandStyle { bg: 0xFF12_2729, stripe: Some(0xFF3A_A090), ink: Color::rgb(0xD8, 0xF0, 0xEC) },
            Section::Health(Level::Orange) => BandStyle { bg: 0xFF2B_2114, stripe: Some(0xFFE0_9040), ink: Color::rgb(0xFA, 0xDC, 0xB2) },
            Section::Health(Level::Red) => BandStyle { bg: 0xFF2D_161A, stripe: Some(0xFFE5_5C5C), ink: Color::rgb(0xFC, 0xC8, 0xCE) },
            Section::UserSaid => BandStyle { bg: 0xFF26_1F16, stripe: Some(0xFFE6_A85C), ink: Color::rgb(0xF6, 0xCE, 0x98) },
            Section::AgentSaid => BandStyle { bg: 0xFF13_222E, stripe: Some(0xFF56_B2D6), ink: Color::rgb(0xD4, 0xE4, 0xF0) },
        }
    }
}

struct Band {
    kind: Section,
    start: usize,
    end: usize,
}

fn group_bands(lines: &[(Mark, String)]) -> Vec<Band> {
    let mut bands: Vec<Band> = Vec::new();
    for (i, (mark, _)) in lines.iter().enumerate() {
        let kind = Section::of(i, *mark);
        if let Some(last) = bands.last_mut().filter(|b| b.kind == kind) {
            last.end = i + 1;
        } else {
            bands.push(Band { kind, start: i, end: i + 1 });
        }
    }
    bands
}

/// Which side of the thing the box stands on: beside a card of the list, so that the cards under it stay in sight; under (or over) anything else.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Side {
    Right,
    Under,
}

/// What is said, and of what.
#[derive(Clone, Debug, PartialEq)]
struct Said {
    at: Rect,
    side: Side,
    lines: Vec<(Mark, String)>,
    /// The conversation whose last words these are (`talktip.rs`).
    talk: Option<String>,
}

impl Said {
    fn new(at: Rect, side: Side, lines: Vec<(Mark, String)>) -> Said {
        Said { at, side, lines, talk: None }
    }
}

#[derive(Default)]
pub(crate) struct Tip {
    now: Option<Said>,
    /// The tab that was pressed: it says nothing more until the pointer has left it, as the box would lie over what the press opened.
    pressed: Option<Rect>,
    rect: Option<Rect>,
    lines: Vec<String>,
    pub(super) talk: Talk,
}

fn inside(r: Rect, x: f32, y: f32) -> bool {
    x >= r[0] && x < r[2] && y >= r[1] && y < r[3]
}

fn words(lines: &[&str]) -> Vec<(Mark, String)> {
    lines.iter().filter(|l| !l.is_empty()).map(|l| (Mark::None, l.to_string())).collect()
}

fn titled_words(lines: &[&str]) -> Vec<(Mark, String)> {
    lines.iter().filter(|l| !l.is_empty()).enumerate().map(|(i, l)| (if i == 0 { Mark::None } else { Mark::Meta }, l.to_string())).collect()
}

/// What a picture of the toolbar is for, under its name.
fn use_of(button: &ToolBtn) -> &'static str {
    match button.id {
        "accounts" => "Sign in, and choose the account a session runs on",
        "new_session" => "Start Claude, Codex, agy or a local model in a folder",
        "words" => "Find what was said in any conversation",
        "new_browser" => "A web page in a tab",
        "new_terminal" => "A shell in a tab",
        "dashboard" => "The questions that wait for your decision",
        "ncue" => "Open node and activity monitor",
        "dcue" => "Open workspace and data catalog",
        "call_tab" => "What sessions relay to each other; a click shows or hides it",
        "voice" => "Live speech-to-text dictation into the chat box",
        "fold_answers" => "A click folds or opens the answers",
        "chat_verbosity" if button.cmd == Cmd::ToggleEvents => "Every internal line and all tools; a click goes back to the chat view",
        "chat_verbosity" => "A click shows or hides what the tools did",
        "theme" => "A click changes the look of the window",
        _ => "",
    }
}

/// The name of the program of a session.
pub(super) fn program(provider: &str) -> &'static str {
    match provider {
        "claude" => "Claude",
        "codex" => "Codex",
        "agy" => "agy",
        "local" => "Local LLM",
        "browser" => "Web page",
        _ => "",
    }
}

/// What a button that has only a sign on it is, and what a click does; empty for one that has its word.
fn word_of(action: &Action) -> [&'static str; 2] {
    match action {
        Action::CloseTab(_) => ["Close this tab", "The conversation stays in Chats"],
        Action::CloseBrowserTab(_) | Action::CloseTerminalTab(_) | Action::CloseDashboardTab | Action::CloseSearchTab | Action::CloseFileTab => ["Close this tab", ""],
        Action::AutoDecide(on) => [if *on { "Automatic decisions: off" } else { "Automatic decisions: on" }, "On, every question is answered as the agent recommends while you are away"],
        Action::AutoLeft => ["Decisions made since Automatic was turned on", "Resets to 0 when turned off; a click opens Automatic decisions"],
        Action::TabScroll(d) => [if *d < 0 { "The tabs before" } else { "The tabs after" }, ""],
        Action::SidebarNavBack => ["The folder you were in before", ""],
        Action::SidebarNavForward => ["The folder you went back from", ""],
        Action::SidebarBookmarkToggle => ["Keep this folder in Marks", "A click on a lit star takes it out"],
        Action::SidebarBookmarkRemove(_) => ["Take this folder out of Marks", ""],
        Action::SidebarDotfiles => ["Names that begin with a dot", "A click shows or hides them"],
        Action::SidebarRefresh => ["Read the list again", ""],
        Action::SidebarNewHere => ["New session in this folder", ""],
        Action::SidebarFilterClear => ["Clear the filter", ""],
        Action::SidebarPage(d) => [if *d < 0 { "The page before" } else { "The next page" }, ""],
        Action::LanguageBox => ["Language of the window (\u{c5b8}\u{c5b4})", "A click shows the languages"], // (in both, for whoever cannot read the one)
        Action::SignIn(_) => ["The login of this account is lost", "A click signs in again"],
        Action::Files(FileSpot::Back) => ["Back", ""],
        Action::Files(FileSpot::Forward) => ["Forward", ""],
        Action::Files(FileSpot::Up) => ["Up one folder", ""],
        Action::Files(FileSpot::Edit) => ["Edit", "Toggle live-preview editing (E)"],
        Action::Files(FileSpot::Save) => ["Save", "Write changes to disk (Ctrl+S)"],
        Action::Files(FileSpot::Shape) => ["Display mode", "Toggle rendered page or raw text (T)"],
        Action::Files(FileSpot::Fmt(fmt)) => fmt_tip(*fmt),
        Action::Files(FileSpot::OpenExternal) | Action::PathReveal => ["Open in system file manager", ""],
        Action::LimitsClick(_) => ["Quota / reset details", "Click to view per-account reset times"],
        _ => ["", ""],
    }
}

fn fmt_tip(fmt: lico_gui_primitives::controls::MdFmt) -> [&'static str; 2] {
    use lico_gui_primitives::controls::MdFmt;
    match fmt {
        MdFmt::H1 => ["Heading 1", "Toggle # prefix on current line(s)"],
        MdFmt::H2 => ["Heading 2", "Toggle ## prefix on current line(s)"],
        MdFmt::H3 => ["Heading 3", "Toggle ### prefix on current line(s)"],
        MdFmt::Bold => ["Bold", "Toggle **bold** (Ctrl+B)"],
        MdFmt::Italic => ["Italic", "Toggle *italic* (Ctrl+I)"],
        MdFmt::Strike => ["Strikethrough", "Toggle ~~strike~~ (Ctrl+Shift+S)"],
        MdFmt::Code => ["Code", "Inline code or fenced block (Ctrl+Shift+C)"],
        MdFmt::Quote => ["Quote", "Toggle > quote prefix"],
        MdFmt::Bullet => ["Bullet list", "Toggle - list prefix"],
        MdFmt::Ordered => ["Numbered list", "Toggle 1. list prefix"],
        MdFmt::Check => ["Checklist", "Cycle [ ] / [x] / none"],
        MdFmt::Link => ["Link", "Insert or wrap [text](url) (Ctrl+K)"],
        MdFmt::Rule => ["Horizontal rule", "Insert --- divider"],
        MdFmt::Undo => ["Undo", "Undo last edit (Ctrl+Z)"],
        MdFmt::Redo => ["Redo", "Redo last edit (Ctrl+Y)"],
    }
}

/// Where the box of `size` stands for a thing at `at`, whole inside the window and never over the thing.
fn place(at: Rect, side: Side, size: (f32, f32), gap: f32, (width, height): (f32, f32)) -> Rect {
    let (x, y) = if side == Side::Right && at[2] + gap + size.0 <= width {
        (at[2] + gap, at[1].min(height - gap - size.1))
    } else {
        (at[0].min(width - gap - size.0), if at[3] + gap + size.1 <= height { at[3] + gap } else { at[1] - gap - size.1 })
    };
    let (x, y) = (x.max(0.0).floor(), y.max(0.0).floor());
    [x, y, x + size.0, y + size.1]
}

impl App {
    fn marks_of(&self, session: &str) -> Vec<(Mark, String)> {
        self.ui.rows.iter().find(|r| r.session == session).map_or_else(Vec::new, |r| marktip::lines(r, self.clock_now()))
    }

    /// The contexts of a session, the one that goes on first (`M33-P59`). A session that does not run has them too.
    pub(super) fn contexts_of(&self, session: &str) -> Vec<(Mark, String)> {
        let row = self.ui.rows.iter().find(|r| r.session == session);
        row.map_or_else(Vec::new, |r| contextlines::lines(r, self.clock_now(), |account| self.label_of(account))).into_iter().map(|line| (Mark::ContextLine, line)).collect()
    }

    /// What the marks of a session say, and then its contexts.
    fn marks_and_contexts(&self, session: &str) -> Vec<(Mark, String)> {
        let marks = self.marks_of(session);
        if marks.is_empty() { marks } else { [marks, self.contexts_of(session)].concat() }
    }

    /// The parts of a card of the Chats tab: its picture at the left, and the marks at its right end (as wide as the click on the square is).
    fn said_of_card(&self, x: f32, y: f32) -> Option<Said> {
        let s = self.ui.scale.max(1.0);
        let g = self.ui.sidebar.chats.entries_geom.iter().find(|g| inside(g.rect, x, y))?;
        let lay = &g.card.layout;
        let marks = if lay.context[2] > 0.0 { lay.context[0] } else { lay.glyph[0] } - 3.0 * s;
        let lines = if inside(lay.icon, x, y) {
            titled_words(&[program(&g.provider), g.account_label.as_deref().unwrap_or("")])
        } else if lay.count[2] > 0.0 && inside(lay.count, x, y) {
            titled_words(&[&format!("{} sub-agent{}", g.card.count, if g.card.count == "1" { "" } else { "s" })])
        } else if x >= marks && x < lay.time[0] && g.card.state != "none" {
            match (g.open_session.as_deref().map(|id| self.marks_and_contexts(id)).unwrap_or_default(), g.card.state) {
                (lines, _) if !lines.is_empty() => lines,
                (_, "closed") => vec![(Mark::Memory(State::Closed), "The tab is closed; a click opens it again".to_string())],
                (_, "ended") => vec![(Mark::Memory(State::Ended), "The session ended".to_string())],
                _ => Vec::new(),
            }
        } else {
            // by its names: a list that came after the cards were drawn may have another conversation at that place
            let it = self.ui.sidebar.chats.items.iter().find(|it| (&it.provider, &it.provider_session, &it.account) == (&g.provider, &g.provider_session, &g.account))?;
            return Some(Said { talk: Some(talktip::name_of(it)), ..Said::new(g.rect, Side::Right, self.talk_lines(it)) });
        };
        Some(Said::new(g.rect, Side::Right, lines))
    }

    /// A tab says its whole name, however short the strip has cut it, and then what it is: the program with its marks, a web page, or a terminal and its folder. Nothing while a tab is dragged.
    fn lines_of_tab(&self, action: &Action) -> Vec<(Mark, String)> {
        if self.ui.tab_drag.as_ref().is_some_and(|d| d.moving) {
            return Vec::new();
        }
        let named = |name: &str| -> Vec<(Mark, String)> { talktip::rows(name.trim(), NAME).into_iter().filter(|row| !row.is_empty()).map(|row| (Mark::Name, row)).collect() };
        match action {
            Action::Tab(id) => self.ui.rows.iter().find(|r| r.session == *id).map_or_else(Vec::new, |row| {
                let mut contexts = self.contexts_of(id);
                let before = contexts.split_off(contexts.len().min(1));
                let stands = if contexts.is_empty() { words(&[program(&row.provider)]) } else { contexts }; // (its line names the program)
                [named(&row.name()), stands, before, self.marks_of(id)].concat()
            }),
            Action::BrowserTab(id) => {
                let row = self.ui.browser.tabs.iter().find(|t| t.id == *id).map(|t| &t.row);
                let name = row.and_then(|row| ["title", "url"].into_iter().find_map(|key| row[key].as_str().filter(|text| !text.is_empty())));
                [named(name.unwrap_or("")), words(&["Web page"])].concat()
            }
            Action::TerminalTab(id) => self.ui.terminal.tabs.iter().find(|t| t.id == *id).map_or_else(Vec::new, |tab| {
                let title = if tab.screen.title.trim().is_empty() { &tab.title } else { &tab.screen.title };
                [named(title), named(&screen::ssh_place(tab.ssh_host.as_deref(), &tab.cwd)), words(&["Terminal"])].concat()
            }),
            Action::DashboardTab => {
                let dir = self.dashboard_ref().filter(|d| !d.solo).or(self.ui.dashboard_tab.as_ref()).map(|d| d.dir.as_str()).unwrap_or("");
                if dir.is_empty() { words(&["Dashboard"]) } else { [named(dir), words(&["Dashboard"])].concat() }
            }
            Action::SearchTab => {
                let q = self.ui.words.current().map(|w| w.asked.as_str()).unwrap_or("");
                if q.is_empty() { words(&["Search words"]) } else { [named(q), words(&["Search words"])].concat() }
            }
            Action::FileTab => {
                let path = self
                    .files_ref()
                    .and_then(|ex| ex.preview.as_ref())
                    .or_else(|| self.ui.files_tab.as_ref().and_then(|ex| ex.preview.as_ref()))
                    .map(|pv| pv.path.as_str())
                    .unwrap_or("");
                if path.is_empty() { words(&["File"]) } else { [named(path), words(&["File"])].concat() }
            }
            _ => Vec::new(),
        }
    }

    /// What is under the pointer and has something to say.
    fn said_under_pointer(&self) -> Option<Said> {
        let (x, y) = (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32);
        if let Some((at, note)) = self.ui.controls.note_at(x, y) {
            return Some(Said::new(at, Side::Under, words(&[note])));
        }
        let hit = self.ui.controls.hit_box_at(x, y)?;
        let under = |lines| Some(Said::new(hit.rect, Side::Under, lines));
        let said = match &hit.action {
            Action::Toolbar(id) => {
                let button = self.toolbar_entries().into_iter().find(|b| b.id == *id && b.icon.is_some())?;
                under(titled_words(&[&button.label, use_of(&button), button.reason.unwrap_or("")]))
            }
            Action::SidebarChatEntry(_) => self.said_of_card(x, y),
            Action::Context(_) if self.ui.sidebar.chats.entries_geom.iter().any(|g| inside(g.rect, x, y)) => self.said_of_card(x, y),
            Action::Context(id) => under(self.marks_and_contexts(id)), // the `Ctx` of the line at the bottom
            Action::Tab(_) | Action::BrowserTab(_) | Action::TerminalTab(_) | Action::DashboardTab | Action::SearchTab | Action::FileTab => under(self.lines_of_tab(&hit.action)),
            Action::LanguageBox if self.lang_box_open() => None, // (it would lie over the list)
            Action::LimitsClick(_) if self.ui.limits.is_open() => None,
            action => under(titled_words(&word_of(action))),
        };
        said.filter(|s| !s.lines.is_empty())
    }

    /// The pointer moved: true when it came to something else that is said, or left it.
    pub(crate) fn hover_tip_moved(&mut self) -> bool {
        self.ui.tip.pressed = self.ui.tip.pressed.filter(|r| inside(*r, self.ui.mouse.0 as f32, self.ui.mouse.1 as f32));
        let now = if self.ui.tip.pressed.is_some() { None } else { self.said_under_pointer() };
        let changed = now != self.ui.tip.now;
        let came = now.as_ref().and_then(|s| s.talk.as_ref()).is_some_and(|talk| self.talk_under_pointer() != Some(talk));
        self.ui.tip.now = now;
        if came {
            self.talk_ask();
        }
        changed
    }

    /// The conversation whose card is under the pointer.
    pub(super) fn talk_under_pointer(&self) -> Option<&str> {
        self.ui.tip.now.as_ref()?.talk.as_deref()
    }

    /// A button of the mouse went down: on a tab, its box goes. True when there was one.
    pub(crate) fn hover_tip_pressed(&mut self) -> bool {
        let hit = self.ui.controls.hit_box_at(self.ui.mouse.0 as f32, self.ui.mouse.1 as f32);
        self.ui.tip.pressed = hit.filter(|h| matches!(h.action, Action::Tab(_) | Action::BrowserTab(_) | Action::TerminalTab(_) | Action::DashboardTab | Action::SearchTab | Action::FileTab)).map(|h| h.rect);
        self.ui.tip.pressed.is_some() && self.ui.tip.now.take().is_some()
    }

    /// The pointer left the window: true when a box has to go.
    pub(crate) fn hover_tip_gone(&mut self) -> bool {
        self.ui.tip.pressed = None;
        self.ui.tip.now.take().is_some()
    }

    /// Whether this frame has the box, or the last one had it: it may lie over the conversation, whose lines are then drawn whole.
    pub(crate) fn hover_tip_shown(&self) -> bool {
        self.ui.tip.now.is_some() || self.ui.tip.rect.is_some()
    }

    /// Draws the box of what the pointer came to, with the figures of this moment. A thing that came under a pointer that rests is said when the pointer moves.
    pub(crate) fn draw_hover_tip(&mut self, buf: &mut [u32], width: usize, height: usize) {
        (self.ui.tip.rect, self.ui.tip.lines) = (None, Vec::new());
        if self.ui.tip.now.is_none() {
            return;
        }
        self.ui.tip.now = self.said_under_pointer();
        let s = self.ui.scale.max(1.0);
        let lh = self.line_h() * s;
        let (Some(said), Some(fs)) = (self.ui.tip.now.as_ref(), self.font_system.as_mut()) else { return };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        let texts: Vec<String> = said.lines.iter().map(|(mark, text)| if said.talk.is_some() || *mark == Mark::Name { text.clone() } else { lang::say(text).into_owned() }).collect(); // (what was said, and a name, is shown as it is)
        let _own = lang::as_is(); // said already
        let pad = 7.0 * s;
        let bands = group_bands(&said.lines);
        let stripe_w = (3.0 * s).round().max(2.0);
        let has_stripe = bands.iter().any(|b| b.kind.style().stripe.is_some());
        let left_pad = if has_stripe { pad + stripe_w } else { pad };
        let section_gap = if bands.len() >= 2 { (4.0 * s).round() } else { 0.0 };
        let side = if said.lines.iter().any(|(m, _)| matches!(m, Mark::Memory(_) | Mark::Context(_))) { (lh * 0.6).round() + pad } else { 0.0 }; // the pictures stand in a column of their own
        let widest = texts.iter().map(|l| controls.width(fs, l)).fold(0.0f32, f32::max);
        let total_h = (texts.len() as f32 * lh + pad + bands.len().saturating_sub(1) as f32 * section_gap).ceil();
        let rect = place(said.at, said.side, ((widest + side + left_pad + pad).ceil(), total_h), 3.0 * s, (width as f32, height as f32));
        controls::fill(buf, width, height, [rect[0] - 1.0, rect[1] - 1.0, rect[2] + 1.0, rect[3] + 1.0], 0xFF3E_5268);
        controls::fill(buf, width, height, rect, GROUND);
        let mut band_y0 = rect[1];
        let mut line_y = rect[1] + pad * 0.5;
        for (b_idx, band) in bands.iter().enumerate() {
            let count = (band.end - band.start) as f32;
            let band_y1 = if b_idx + 1 == bands.len() { rect[3] } else { (line_y + count * lh + (section_gap - 1.0) * 0.5).round() };
            let style = band.kind.style();
            controls::fill(buf, width, height, [rect[0], band_y0, rect[2], band_y1], style.bg);
            if let Some(stripe) = style.stripe {
                controls::fill(buf, width, height, [rect[0], band_y0, rect[0] + stripe_w, band_y1], stripe);
            }
            for idx in band.start..band.end {
                let y = line_y + (idx - band.start) as f32 * lh;
                let wide = side - pad;
                let picture = [rect[0] + left_pad, y + (lh - wide) * 0.5, rect[0] + left_pad + wide, y + (lh + wide) * 0.5];
                match said.lines[idx].0 {
                    Mark::Memory(state) => chatcard::draw_glyph(buf, width, height, state, picture, style.bg),
                    Mark::Context(level) => ctxrow::draw(buf, width, height, picture, level),
                    Mark::Warn(_) | Mark::Said { .. } | Mark::Name | Mark::Meta | Mark::ContextLine | Mark::None => {}
                }
                controls.text(fs, swash, buf, width, height, rect[0] + left_pad + side, y, rect[2] as i32, &texts[idx], style.ink);
            }
            if b_idx + 1 < bands.len() {
                controls::fill(buf, width, height, [rect[0], band_y1, rect[2], band_y1 + 1.0], DIVIDER);
                band_y0 = band_y1 + 1.0;
            }
            line_y += count * lh + section_gap;
        }
        (self.ui.tip.rect, self.ui.tip.lines) = (Some(rect), texts);
    }

    pub(crate) fn hover_tip_json(&self) -> Value {
        json!({"rect": self.ui.tip.rect, "lines": self.ui.tip.lines})
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/hovertip_tests.rs"]
mod tests;

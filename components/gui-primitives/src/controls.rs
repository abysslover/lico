//! The small shared control set of the hand-drawn window: text labels (cached once shaped), buttons and list rows, each drawn and hit-tested
//! here and nowhere else. The menu bar and its entries, the Allow / Deny buttons, the session list and the hint line all go through it, so
//! a box that is drawn is exactly the box a click is tested against.

use std::collections::HashMap;

use cosmic_text::{Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, Style, SwashCache, Weight, Wrap};

use crate::pixels::{blit, rect};
use crate::{lang, wide, FONT_PX};

pub type Rect = [f32; 4]; // x0, y0, x1, y1 in window pixels

/// Stable identity of a drawn Chats sidebar card so clicks and hovers never resolve to a different chat after a list refresh.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatKey {
    pub provider: String,
    pub provider_session: String,
    pub account: Option<String>,
    pub ssh_host: Option<String>,
    pub deleted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Menu(usize),
    Item(usize, usize),
    /// A button of the toolbar, by its name (`ToolBtn::id`): the row of buttons is not the same in every frame, so a place in it says nothing (`M28-P09`).
    Toolbar(&'static str),
    HostItem(usize),
    Session(String),
    Tab(String),
    CloseTab(String),
    /// The slide of the automatic decisions, to on or to off, and the picture beside it, which opens the decisions nobody has looked at (`M33-P48`).
    AutoDecide(bool),
    AutoLeft,
    /// The Call tab, at the call of this id; an empty one is a press on the tab itself.
    CallTab(String),
    /// `M33-P15`: a session in the column of the Call tab whose `@name` goes into the box.
    CallName(String),
    CallHangup,
    CallJumpSession(String),
    TabScroll(isize),
    BrowserTab(String),
    CloseBrowserTab(String),
    TerminalTab(String),
    CloseTerminalTab(String),
    DashboardTab,
    CloseDashboardTab,
    SearchTab,
    CloseSearchTab,
    FileTab,
    CloseFileTab,
    FocusSessionDir,
    SidebarTab(u8),
    SidebarHost,
    SidebarHostItem(usize),
    SidebarDotfiles,
    SidebarRefresh,
    SidebarNewHere,
    LlmScan,
    LlmClose,
    LlmAllUsers,
    LlmMore,
    LlmHostPrev,
    LlmHostNext,
    LlmHostPopup,
    LlmHostItem(usize),
    SandboxAct(u8),
    SandboxPick(usize),
    PathCopy,
    /// Click on the right-edge reveal button of the bottom path bar (`M33-P95`).
    PathReveal,
    /// Left-click on a provider segment of the bottom status-bar limits line (`M33-P94`).
    LimitsClick(String),
    /// Click inside the floating quota/reset popover so it never passes through (`M33-P94`).
    LimitsPopover,
    /// Click on the usage/reset page button inside the quota popover (`M33-P94`).
    LimitsOpenUrl(String),
    /// Click on the Refresh button inside the quota/reset popover (`M33-P97`).
    LimitsRefresh(String),
    /// Click on a per-account direct reset button inside the quota/reset popover (`M33-P97`).
    LimitsReset(String, Option<String>),
    /// The box of the language at the right end of the menu row, and line `.0` of the list it opens (`M33-P61`).
    LanguageBox,
    LanguageItem(usize),
    LlmPick(usize),
    WizardPick(usize),
    WizardChipStep(usize, i8),
    WizardHostPopup,
    WizardHostItem(usize),
    /// A click on one of the five pictures of an account's page, which is the key `.0` (`M24-P03`).
    AccountAct(char),
    /// A click on picture `.0` of the providers (Claude, agy, Codex) on the screen of a new account (`M25-P11`).
    ProviderPick(usize),
    /// A click on a button of the sign-in screen, which is the key `.0` (`o` open the address, `c` copy it, `v` paste, `g` send the code, `r` try again; `M25-P13`).
    LoginAct(char),
    /// A click on the key of a lost login (a card of the Chats tab or of the list of accounts): the sign-in screen of account `.0` (`M25-P23b`).
    SignIn(String),
    /// A click on the card of model `.0` / on the picture of effort `.0` (the index in the program's list) of the window `Model and effort` (`M25-P14b`).
    ChoiceModel(usize),
    ChoiceEffort(usize),
    /// A click on card `.0` of the first row of that window for an Orchestrator of agy: whose model and effort the rows show (0 the session, 1 the planner, 2 the executor; `M31-P07b`).
    ChoiceWho(usize),
    /// A click on tab `.0` of the Dashboard's drawn tabs (`M27-P04c`).
    BoardTab(usize),
    /// A click on line `.0` of a question that lies over the conversation (`M31-P07m`).
    OverChat(usize),
    /// The square of a session, or the `Ctx` of the status line: how much its conversation holds and what can be done about it.
    Context(String),
    /// A click on box `.1` of the row at line `.0` of the wizard's second or third step (`M22-P07`).
    WizardChoose(usize, usize),
    SidebarFilter,
    SidebarFilterClear,
    SidebarParent,
    SidebarEntry(usize),
    SidebarChatEntry(ChatKey),
    SidebarPage(isize),
    SidebarNavBack,
    SidebarNavForward,
    SidebarBookmarkToggle,
    SidebarBookmarksBtn,
    SidebarBookmarkItem(usize),
    SidebarBookmarkRemove(usize),
    DirMenuItem(usize),
    /// A click on line `.0` of the right-click menu of the chat (`M25-P14c`).
    ChatMenuItem(usize),
    MentionItem(usize),
    Allow,
    Deny,
    ReadCard,
    ModalBackdrop,
    StopRealScreen,
    /// The button beside the line that says that the session works: its turn is to end (`M31-P07r`).
    StopTurn,
    /// The button `< Back` in front of the title of a screen (`M33-P31`).
    StepBack,
    /// A place of the files window (`M32`).
    Files(FileSpot),
}

/// Formatting actions for the Markdown live-preview toolbar (`M33-P103`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MdFmt {
    H1,
    H2,
    H3,
    Bold,
    Italic,
    Strike,
    Code,
    Quote,
    Bullet,
    Ordered,
    Check,
    Link,
    Rule,
    Undo,
    Redo,
}

impl MdFmt {
    pub const ALL: [MdFmt; 15] = [
        MdFmt::H1,
        MdFmt::H2,
        MdFmt::H3,
        MdFmt::Bold,
        MdFmt::Italic,
        MdFmt::Strike,
        MdFmt::Code,
        MdFmt::Quote,
        MdFmt::Bullet,
        MdFmt::Ordered,
        MdFmt::Check,
        MdFmt::Link,
        MdFmt::Rule,
        MdFmt::Undo,
        MdFmt::Redo,
    ];

    pub fn id(self) -> &'static str {
        match self {
            MdFmt::H1 => "h1",
            MdFmt::H2 => "h2",
            MdFmt::H3 => "h3",
            MdFmt::Bold => "bold",
            MdFmt::Italic => "italic",
            MdFmt::Strike => "strike",
            MdFmt::Code => "code",
            MdFmt::Quote => "quote",
            MdFmt::Bullet => "bullet",
            MdFmt::Ordered => "ordered",
            MdFmt::Check => "check",
            MdFmt::Link => "link",
            MdFmt::Rule => "rule",
            MdFmt::Undo => "undo",
            MdFmt::Redo => "redo",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MdFmt::H1 => "H1",
            MdFmt::H2 => "H2",
            MdFmt::H3 => "H3",
            MdFmt::Bold => "B",
            MdFmt::Italic => "I",
            MdFmt::Strike => "S",
            MdFmt::Code => "</>",
            MdFmt::Quote => ">",
            MdFmt::Bullet => "-",
            MdFmt::Ordered => "1.",
            MdFmt::Check => "[x]",
            MdFmt::Link => "Link",
            MdFmt::Rule => "---",
            MdFmt::Undo => "Undo",
            MdFmt::Redo => "Redo",
        }
    }
}

/// What can be pressed in the files window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileSpot {
    Back,
    Forward,
    Up,
    /// Part `.0` of the path.
    Crumb(usize),
    /// The heading of column `.0`.
    Heading(usize),
    /// Entry `.0` of the list.
    Entry(usize),
    /// The empty place under the entries.
    Ground,
    /// The button that shows a page as it is written, and back (`M33`).
    Shape,
    /// Link `.0` of the page that is shown.
    Link(usize),
    /// Open the current folder (or reveal the selected file) in the system file manager (`M33-P95`).
    OpenExternal,
    /// Enter or leave in-place editing of a local text or Markdown file (`M33-P101`).
    Edit,
    /// Save the edited file buffer to disk (`M33-P101`).
    Save,
    /// Markdown formatting toolbar button (`M33-P103`).
    Fmt(MdFmt),
}

/// The letters of a text that is not in the window's own plain ones (`M33`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Dress {
    pub bold: bool,
    pub italic: bool,
    /// How large they are, in hundredths.
    pub large: u16,
}

pub struct Hit {
    pub rect: Rect,
    pub action: Action,
}

const LABELS_CAP: usize = 600;
const DRESSED_CAP: usize = 4096;

#[derive(Default)]
pub struct Controls {
    pub hits: Vec<Hit>,
    /// What a picture that is no button is, where it was drawn, and how many boxes there were then: one drawn later lies over it.
    notes: Vec<(usize, Rect, &'static str)>,
    labels: HashMap<String, (Buffer, f32)>,
    dressed: HashMap<Dress, HashMap<String, (Buffer, f32)>>,
    dressed_count: usize,
    pub scale: f32,
    pub font_px: f32,
    /// How many labels were shaped since the start (a label whose text and scale are unchanged is shaped once and reused).
    pub shapes: u64,
    /// The Allow and Deny buttons of the last frame were drawn dimmed (a card that may not be answered yet).
    pub dimmed: bool,
}

impl Controls {
    /// Start a frame: the boxes of the last one are forgotten, and shaped labels are dropped when the scale or text size changed or too many piled up.
    pub fn begin(&mut self, scale: f32, font_px: f32) {
        self.hits.clear();
        self.notes.clear();
        self.dimmed = false;
        let fp = if font_px <= 0.0 { FONT_PX } else { font_px };
        if (self.scale - scale).abs() > f32::EPSILON || (self.font_px - fp).abs() > f32::EPSILON {
            self.labels.clear();
            self.dressed.clear();
            self.dressed_count = 0;
        } else {
            if self.labels.len() > LABELS_CAP {
                self.labels.clear();
            }
            if self.dressed_count > DRESSED_CAP {
                self.dressed.clear();
                self.dressed_count = 0;
            }
        }
        self.scale = scale;
        self.font_px = fp;
    }

    /// The text as the window says it (`lang`), shaped; `written` when it is what a person types, which stays as it is.
    fn label(&mut self, fs: &mut FontSystem, text: &str) -> &mut (Buffer, f32) {
        self.written(fs, &lang::say(text))
    }

    fn written(&mut self, fs: &mut FontSystem, text: &str) -> &mut (Buffer, f32) {
        let s = self.scale;
        let fp = if self.font_px <= 0.0 { FONT_PX } else { self.font_px };
        let lh = fp + 4.0;
        if !self.labels.contains_key(text) {
            let mut b = Buffer::new(fs, Metrics::new(fp * s, lh * s));
            b.set_wrap(Wrap::None);
            b.set_size(Some(4000.0), Some(lh * s));
            b.set_text(text, &Attrs::new().family(Family::Monospace), Shaping::Advanced, None);
            b.shape_until_scroll(fs, true);
            let width = b.layout_runs().map(|r| r.line_w).fold(0.0, f32::max);
            self.shapes += 1;
            self.labels.insert(text.to_string(), (b, width));
        }
        self.labels.get_mut(text).unwrap()
    }

    /// Where each glyph of `text` is when it is drawn at x = 0: (first byte, end byte, left, right). The address bar's caret and mouse boxes are made from them (M22-P05a).
    pub fn glyph_spans(&mut self, fs: &mut FontSystem, text: &str) -> Vec<(usize, usize, f32, f32)> {
        self.written(fs, text).0.layout_runs().flat_map(|r| r.glyphs.iter().map(|g| (g.start, g.end, g.x, g.x + g.w)).collect::<Vec<_>>()).collect()
    }

    /// Shapes `text` as one row (if not already cached) and returns its buffer for callers that compute editor geometry.
    pub fn label_buffer(&mut self, fs: &mut FontSystem, text: &str) -> &Buffer {
        &self.written(fs, text).0
    }

    /// The width a text takes when drawn.
    pub fn width(&mut self, fs: &mut FontSystem, text: &str) -> f32 {
        self.label(fs, text).1
    }

    /// A text with its top left at (x, y), cut at `clip_x`; returns its width.
    pub fn text(&mut self, fs: &mut FontSystem, swash: &mut SwashCache, buf: &mut [u32], width: usize, height: usize, x: f32, y: f32, clip_x: i32, text: &str, ink: Color) -> f32 {
        let entry = self.label(fs, text);
        let w = entry.1;
        blit(&mut entry.0, fs, swash, buf, width, height, x as i32, y as i32, clip_x, ink);
        w
    }

    fn dress(&mut self, fs: &mut FontSystem, text: &str, dress: Dress) -> &mut (Buffer, f32) {
        let s = self.scale * dress.large as f32 / 100.0;
        let fp = if self.font_px <= 0.0 { FONT_PX } else { self.font_px };
        let bucket = self.dressed.entry(dress).or_default();
        if !bucket.contains_key(text) {
            let mut b = Buffer::new(fs, Metrics::new(fp * s, (fp + 4.0) * s));
            b.set_wrap(Wrap::None);
            b.set_size(Some(4000.0), Some((fp + 4.0) * s));
            let attrs = Attrs::new().family(Family::Monospace).weight(if dress.bold { Weight::BOLD } else { Weight::NORMAL }).style(if dress.italic { Style::Italic } else { Style::Normal });
            b.set_text(text, &attrs, Shaping::Advanced, None);
            b.shape_until_scroll(fs, true);
            self.shapes += 1;
            let width = b.layout_runs().map(|r| r.line_w).fold(0.0, f32::max);
            bucket.insert(text.to_string(), (b, width));
            self.dressed_count += 1;
        }
        bucket.get_mut(text).unwrap()
    }

    /// The width a text takes when it is drawn in these letters.
    pub fn dressed_width(&mut self, fs: &mut FontSystem, text: &str, dress: Dress) -> f32 {
        self.dress(fs, text, dress).1
    }

    /// Where each glyph of `text` is when it is drawn in these letters at x = 0: `(first_byte, end_byte, left, right)` and total `line_w`.
    pub fn dressed_glyph_spans(&mut self, fs: &mut FontSystem, text: &str, dress: Dress) -> (Vec<(usize, usize, f32, f32)>, f32) {
        let entry = self.dress(fs, text, dress);
        let line_w = entry.1;
        let spans = entry
            .0
            .layout_runs()
            .flat_map(|r| r.glyphs.iter().map(|g| (g.start, g.end, g.x, g.x + g.w)).collect::<Vec<_>>())
            .collect();
        (spans, line_w)
    }

    /// `text`, in other letters, clipped at `clip_x`; shapes/looks up once and returns its width.
    pub fn draw_dressed(&mut self, fs: &mut FontSystem, swash: &mut SwashCache, buf: &mut [u32], width: usize, height: usize, x: f32, y: f32, clip_x: i32, text: &str, dress: Dress, ink: Color) -> f32 {
        let entry = self.dress(fs, text, dress);
        let w = entry.1;
        blit(&mut entry.0, fs, swash, buf, width, height, x as i32, y as i32, clip_x, ink);
        w
    }

    /// `text`, in other letters.
    pub fn dressed(&mut self, fs: &mut FontSystem, swash: &mut SwashCache, buf: &mut [u32], width: usize, height: usize, x: f32, y: f32, clip_x: i32, text: &str, dress: Dress, ink: Color) {
        let _ = self.draw_dressed(fs, swash, buf, width, height, x, y, clip_x, text, dress, ink);
    }

    /// A filled box with its label inside, and the action a click on it means.
    pub fn button(&mut self, fs: &mut FontSystem, swash: &mut SwashCache, buf: &mut [u32], width: usize, height: usize, r: Rect, label: &str, fill: u32, ink: Color, action: Action) {
        rect(buf, width, height, r[0] as i32, r[1] as i32, (r[2] - r[0]) as i32, (r[3] - r[1]) as i32, fill);
        let tw = self.width(fs, label);
        let pad = ((r[2] - r[0] - tw).max(0.0) * 0.5).min(6.0 * self.scale);
        self.text(fs, swash, buf, width, height, r[0] + pad, r[1], r[2] as i32, label, ink);
        self.hits.push(Hit { rect: r, action });
    }

    /// A row of a list: highlighted when selected, its text cut at the row's right edge.
    pub fn row(&mut self, fs: &mut FontSystem, swash: &mut SwashCache, buf: &mut [u32], width: usize, height: usize, r: Rect, label: &str, selected: bool, ink: Color, action: Action) {
        if selected {
            rect(buf, width, height, r[0] as i32, r[1] as i32, (r[2] - r[0]) as i32, (r[3] - r[1]) as i32, 0xFF22_3A58);
        }
        let pad = 4.0 * self.scale;
        self.text(fs, swash, buf, width, height, r[0] + pad, r[1], (r[2] - 2.0) as i32, label, ink);
        self.hits.push(Hit { rect: r, action });
    }

    /// Only a hit box; for a thing that was drawn some other way.
    pub fn target(&mut self, r: Rect, action: Action) {
        self.hits.push(Hit { rect: r, action });
    }

    /// What a click at (x, y) means: the box drawn last (on top) wins.
    pub fn hit_at(&self, x: f32, y: f32) -> Option<Action> {
        self.hit_box_at(x, y).map(|h| h.action.clone())
    }

    /// The box itself, the one drawn last where boxes lie over each other.
    pub fn hit_box_at(&self, x: f32, y: f32) -> Option<&Hit> {
        self.hits.iter().rev().find(|h| x >= h.rect[0] && x < h.rect[2] && y >= h.rect[1] && y < h.rect[3])
    }

    /// Says what the picture in `r` is, for the pointer that comes to it (after the box it stands in, if any).
    pub fn note(&mut self, r: Rect, text: &'static str) {
        self.notes.push((self.hits.len(), r, text));
    }

    /// The note under the point, unless a box that was drawn later lies there.
    pub fn note_at(&self, x: f32, y: f32) -> Option<(Rect, &'static str)> {
        let over = |r: &Rect| x >= r[0] && x < r[2] && y >= r[1] && y < r[3];
        let (boxes, r, text) = self.notes.iter().rev().find(|(_, r, _)| over(r))?;
        (!self.hits[(*boxes).min(self.hits.len())..].iter().any(|h| over(&h.rect))).then_some((*r, *text))
    }
}

/// Fill a box (used for backgrounds that belong to a control but carry no text).
pub fn fill(buf: &mut [u32], width: usize, height: usize, r: Rect, color: u32) {
    rect(buf, width, height, r[0] as i32, r[1] as i32, (r[2] - r[0]) as i32, (r[3] - r[1]) as i32, color);
}

/// Geometry of a pill-shaped slide switch (right edge at `x_right` in `switch_place`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwitchPlace {
    pub hit: Rect,
    pub track: Rect,
    pub knob: Rect,
}

/// Compute pill slide switch geometry with its track right edge at `x_right` vertically centered in `y_top..y_bot`.
pub fn switch_place(x_right: f32, y_top: f32, y_bot: f32, scale: f32, on: bool) -> SwitchPlace {
    let h = (14.0 * scale).min((y_bot - y_top - 4.0 * scale).max(6.0));
    let cy = (y_top + y_bot) / 2.0;
    let track = [x_right - 26.0 * scale, cy - h / 2.0, x_right, cy + h / 2.0];
    let pad = 2.0 * scale;
    let d = h - 2.0 * pad;
    let knob_x = if on { track[2] - pad - d } else { track[0] + pad };
    let knob = [knob_x, track[1] + pad, knob_x + d, track[3] - pad];
    SwitchPlace { hit: [track[0] - 2.0 * scale, y_top, track[2] + 2.0 * scale, y_bot], track, knob }
}

/// Draw a horizontal rounded pill filled with `color`, clipped to frame bounds.
pub fn draw_pill(buf: &mut [u32], width: usize, height: usize, r: Rect, color: u32) {
    let h = r[3] - r[1];
    if h <= 0.0 || r[2] <= r[0] {
        return;
    }
    let radius = h / 2.0;
    let rows = h.ceil() as i32;
    for i in 0..rows {
        let y = r[1] + i as f32;
        let dy = (i as f32 + 0.5 - radius).abs().min(radius);
        let cut = radius - (radius * radius - dy * dy).sqrt();
        fill(buf, width, height, [r[0] + cut, y, r[2] - cut, (y + 1.0).min(r[3])], color);
    }
}

/// Draw a pill slide switch using caller-supplied track and knob colors.
pub fn draw_switch(buf: &mut [u32], width: usize, height: usize, place: SwitchPlace, track_color: u32, knob_color: u32) {
    draw_pill(buf, width, height, place.track, track_color);
    draw_pill(buf, width, height, place.knob, knob_color);
}

/// Wrap `text` into lines of at most `max_cols` display columns (`2` for wide CJK/emoji, `1` otherwise),
/// breaking at spaces when possible so approval prompts never run under the right-aligned Allow/Deny buttons.
pub fn wrap_cols(text: &str, max_cols: usize) -> Vec<String> {
    let cap = max_cols.max(12);
    let col_w = |c: char| if wide(c) { 2 } else { 1 };
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut cur_cols = 0usize;
    let mut last_space: Option<(usize, usize)> = None; // (byte_pos_of_space, cols_before_space)
    for ch in text.chars() {
        let w = col_w(ch);
        if cur_cols + w > cap && !cur.is_empty() {
            if ch == ' ' {
                out.push(std::mem::take(&mut cur));
                cur_cols = 0;
                last_space = None;
                continue;
            }
            if let Some((sp_byte, _)) = last_space.take() {
                let tail = cur[sp_byte + 1..].to_string();
                cur.truncate(sp_byte);
                out.push(std::mem::take(&mut cur));
                cur_cols = tail.chars().map(col_w).sum();
                cur = tail;
            } else {
                out.push(std::mem::take(&mut cur));
                cur_cols = 0;
            }
        }
        if ch == ' ' && !cur.is_empty() {
            last_space = Some((cur.len(), cur_cols));
        }
        cur.push(ch);
        cur_cols += w;
    }
    if !cur.is_empty() || out.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
#[path = "../../../tests/components/gui-primitives/unit/controls_tests.rs"]
mod tests;

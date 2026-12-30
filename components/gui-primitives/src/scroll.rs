//! The scroll step: a frame whose transcript only moved up (tail-follow) keeps the rows it has and draws the rows that changed.
//!
//! The previous frame is the softbuffer buffer itself, when its age says that it holds the last presented frame. After a frame the
//! window keeps a `Composed` record of it (size, scale, what was open, and for every line of the text area its text, its rows and the
//! pixel rows its glyph bitmaps reached). `decide` compares the record with the new layout and answers either a `Shift` (which pixel rows
//! are kept, and by how much they move) or the `Cause` of a full repaint, which is the path that always existed.
//!
//! Default-deny: a frame is a shift only if everything that can change pixels is in a state that is known to be harmless. A change
//! to the window that this file does not know about (a new overlay, say) is a full repaint until it is named here.
//!
//! Why the pixel rows are taken from glyph extents and not from line boxes: an emoji, a stacked accent or a descender reaches into
//! the row of its neighbour, and the full repaint blends the lines in order. A kept row must have been touched only by lines that are kept
//! (in both frames), or the move would keep a pixel the full repaint does not have, or lose one it does.

/// Why a frame was drawn the way it was. `Shift` is the cheap path; every other value is a full repaint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Shift,
    First,
    BufferAge,
    Size,
    Scale,
    Fonts,
    Menu,
    Selection,
    Search,
    Panel,
    Approval,
    Preedit,
    Scrollback,
    LineChanged,
    NothingInCommon,
    RowHeight,
    Overhang,
    Disabled,
}

impl Cause {
    pub const ALL: [Cause; 18] = [
        Cause::Shift, Cause::First, Cause::BufferAge, Cause::Size, Cause::Scale, Cause::Fonts, Cause::Menu, Cause::Selection, Cause::Search, Cause::Panel,
        Cause::Approval, Cause::Preedit, Cause::Scrollback, Cause::LineChanged, Cause::NothingInCommon, Cause::RowHeight, Cause::Overhang, Cause::Disabled,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Cause::Shift => "shift",
            Cause::First => "first",
            Cause::BufferAge => "buffer_age",
            Cause::Size => "size",
            Cause::Scale => "scale",
            Cause::Fonts => "fonts",
            Cause::Menu => "menu",
            Cause::Selection => "selection",
            Cause::Search => "search",
            Cause::Panel => "panel",
            Cause::Approval => "approval",
            Cause::Preedit => "preedit",
            Cause::Scrollback => "scrollback",
            Cause::LineChanged => "line_changed",
            Cause::NothingInCommon => "nothing_in_common",
            Cause::RowHeight => "row_height",
            Cause::Overhang => "overhang",
            Cause::Disabled => "disabled",
        }
    }
}

/// The pixel rows `[top, bottom)` that the glyph bitmaps of one line reached (before any clipping to the window), and the smallest
/// column among them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    pub top: i32,
    pub bottom: i32,
    pub left: i32,
}

impl Extent {
    pub const EMPTY: Extent = Extent { top: i32::MAX, bottom: i32::MIN, left: i32::MAX };

    pub fn add(&mut self, x: i32, top: i32, bottom: i32) {
        self.top = self.top.min(top);
        self.bottom = self.bottom.max(bottom);
        self.left = self.left.min(x);
    }

    pub fn is_empty(&self) -> bool {
        self.top >= self.bottom
    }

    pub fn shifted(self, dy: i32) -> Extent {
        if self.is_empty() {
            self
        } else {
            Extent { top: self.top + dy, bottom: self.bottom + dy, left: self.left }
        }
    }

    pub fn touches(&self, rows: &[(i32, i32)]) -> bool {
        !self.is_empty() && rows.iter().any(|&(a, b)| self.top < b && a < self.bottom)
    }
}

/// What a line of the text area is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Header,
    Transcript(i64),
    Status, // the line "… working (37 s)" between the transcript and the prompt; not a record
    Prompt,
}

/// One line of the text area as it was laid out: its text, the pixel rows of its row boxes, and (once drawn) the rows its glyphs reached.
#[derive(Clone, Debug, PartialEq)]
pub struct LineRec {
    pub key: Key,
    pub role: u16,
    pub text: String,
    pub top: f32,
    pub bottom: f32,
    pub rows: usize,
    pub ext: Extent,
}

/// Everything besides the lines that can put other pixels into the text area. All false is the only state in which a shift is allowed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Overlay {
    pub menu: bool,
    pub selection: bool,
    pub search: bool,
    pub panel: bool,
    pub approval: bool,
    pub preedit: bool,
    pub scrollback: bool,
}

impl Overlay {
    /// The cause that names the first thing open now or in the previous frame (opening and closing both repaint everything).
    fn cause(&self, prev: &Overlay) -> Option<Cause> {
        let either = |a: bool, b: bool| a || b;
        if either(self.menu, prev.menu) {
            Some(Cause::Menu)
        } else if either(self.selection, prev.selection) {
            Some(Cause::Selection)
        } else if either(self.search, prev.search) {
            Some(Cause::Search)
        } else if either(self.panel, prev.panel) {
            Some(Cause::Panel)
        } else if either(self.approval, prev.approval) {
            Some(Cause::Approval)
        } else if either(self.preedit, prev.preedit) {
            Some(Cause::Preedit)
        } else if either(self.scrollback, prev.scrollback) {
            Some(Cause::Scrollback)
        } else {
            None
        }
    }
}

/// The frame as it was left in the buffer.
#[derive(Clone, Debug, PartialEq)]
pub struct Composed {
    pub width: usize,
    pub height: usize,
    pub scale: f32,
    pub fonts: u64,
    pub list_w: usize,
    pub top: i32,    // the first pixel row of the text area
    pub hint_y: i32, // the first pixel row of the hint line: nothing of the text area is kept from there on
    pub corner: i32, // the pixel rows from the top that the measurement client's marker squares cover (0 in the product window): nothing is kept there
    pub overlay: Overlay,
    pub lines: Vec<LineRec>,
}

/// The new frame, as far as the decision needs it.
pub struct Now<'a> {
    pub allowed: bool,
    pub age: u8,
    pub row_height: f32,
    pub composed: &'a Composed, // the layout of the new frame; `ext` is empty except for the header, whose extent is needed
}

/// A shift: the pixel rows `[lo, hi)` of the old frame are kept and move by `dy` rows; `kept` are the new lines that stay as they are
/// (the first of them was line `old_first` of the old frame).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shift {
    pub lo: i32,
    pub hi: i32,
    pub dy: i32,
    pub kept: std::ops::Range<usize>, // indexes into the new frame's `lines`
    pub old_first: usize,
}

impl Shift {
    /// Every row of the new frame that is not kept: above the first kept row and below the last one. They are cleared to the background
    /// and drawn again, whatever is in them (the bar, the hint line and the lines that are new included).
    pub fn cleared(&self, height: i32) -> Vec<(i32, i32)> {
        let mut rows = Vec::new();
        if self.lo + self.dy > 0 {
            rows.push((0, self.lo + self.dy));
        }
        if self.hi + self.dy < height {
            rows.push((self.hi + self.dy, height));
        }
        rows
    }
}

/// One function says how a frame is drawn. `Err(cause)` is a full repaint.
pub fn decide(prev: Option<&Composed>, now: &Now) -> Result<Shift, Cause> {
    let new = now.composed;
    if !now.allowed {
        return Err(Cause::Disabled);
    }
    let Some(old) = prev else { return Err(Cause::First) };
    if now.age != 1 {
        return Err(Cause::BufferAge);
    }
    if old.scale != new.scale {
        return Err(Cause::Scale);
    }
    if old.fonts != new.fonts {
        return Err(Cause::Fonts);
    }
    if old.width != new.width || old.height != new.height || old.list_w != new.list_w || old.top != new.top || old.hint_y != new.hint_y || old.corner != new.corner {
        return Err(Cause::Size);
    }
    if let Some(cause) = new.overlay.cause(&old.overlay) {
        return Err(cause);
    }
    // the transcript lines of both frames
    let old_t: Vec<usize> = (0..old.lines.len()).filter(|&i| matches!(old.lines[i].key, Key::Transcript(_))).collect();
    let new_t: Vec<usize> = (0..new.lines.len()).filter(|&i| matches!(new.lines[i].key, Key::Transcript(_))).collect();
    if old_t.is_empty() || new_t.is_empty() {
        return Err(Cause::NothingInCommon);
    }
    // the old lines from j on are the first lines of the new frame, and everything after them is new
    let same = |a: &LineRec, b: &LineRec| a.key == b.key && a.role == b.role && a.text == b.text && a.rows == b.rows && a.rows > 0;
    let aligned = |j: usize| {
        let kept = old_t.len() - j;
        kept <= new_t.len() && (0..kept).all(|i| same(&old.lines[old_t[j + i]], &new.lines[new_t[i]]))
    };
    let Some(j) = (0..old_t.len()).find(|&j| aligned(j)) else {
        let first_new = new.lines[new_t[0]].key;
        let last_new = new.lines[*new_t.last().unwrap()].key;
        let overlap = |k: Key| match (k, first_new, last_new) {
            (Key::Transcript(n), Key::Transcript(a), Key::Transcript(b)) => (a..=b).contains(&n),
            _ => false,
        };
        return Err(if old_t.iter().any(|&i| overlap(old.lines[i].key)) { Cause::LineChanged } else { Cause::NothingInCommon });
    };
    let kept = old_t.len() - j;
    if now.row_height <= 0.0 || (now.row_height * 16.0).fract() != 0.0 {
        return Err(Cause::RowHeight); // sums of row heights would round differently in the two frames
    }
    let (a, b) = (&old.lines[old_t[j]], &new.lines[new_t[0]]);
    let dy_f = b.top - a.top;
    if dy_f.fract() != 0.0 {
        return Err(Cause::RowHeight);
    }
    let dy = dy_f as i32;
    if (0..kept).any(|i| new.lines[new_t[i]].top - old.lines[old_t[j + i]].top != dy_f) {
        return Err(Cause::LineChanged);
    }
    // a glyph that reaches left into the list column cannot be kept: that column is drawn again
    let list_w = old.list_w as i32;
    if (0..kept).any(|i| {
        let e = old.lines[old_t[j + i]].ext;
        !e.is_empty() && e.left < list_w
    }) {
        return Err(Cause::Overhang);
    }
    // the kept pixel rows: the row boxes of the kept lines, less every row that a line which is not kept touched
    let last = &old.lines[old_t[old_t.len() - 1]];
    let mut lo = a.top.ceil() as i32;
    let mut hi = (last.bottom.floor() as i32).min(old.hint_y - dy.max(0));
    for line in &old.lines[..old_t[j]] {
        if !line.ext.is_empty() {
            lo = lo.max(line.ext.bottom); // the old header and the dropped lines, in front
        }
    }
    for line in &old.lines[old_t[old_t.len() - 1] + 1..] {
        if !line.ext.is_empty() {
            hi = hi.min(line.ext.top); // the old prompt, behind
        }
    }
    for line in &new.lines[..new_t[0]] {
        if !line.ext.is_empty() {
            lo = lo.max(line.ext.bottom - dy); // the new header, in front
        }
    }
    lo = lo.max(old.top).max(new.corner);
    if lo >= hi || lo + dy < 0 || hi + dy > old.height as i32 {
        return Err(Cause::Overhang);
    }
    Ok(Shift { lo, hi, dy, kept: new_t[0]..new_t[kept - 1] + 1, old_first: old_t[j] })
}

#[cfg(test)]
#[path = "../../../tests/components/gui-primitives/unit/scroll__tests.rs"]
mod tests;

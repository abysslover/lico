//! A terminal as bytes and back (`Term::keep`, `Term::kept`): all of its state, also a sequence that is half read, so that another build of the host goes on with a program that does not know of
//! it (M31-P12). The bytes are not trusted on the way back: what is not a state this module can be in gives nothing.

use std::collections::VecDeque;

use crate::grid::fix_slice;
use crate::parser::Parser;
use crate::term::{Charset, Line, Pen, Saved, Screen, Term};
use crate::types::{Attrs, Cell, Color, Modes, MouseMode};
use crate::{MAX_COLS, MAX_REPLY, MAX_ROWS, MAX_SCROLLBACK, MAX_SCROLLBACK_CELLS, MAX_TITLE};

/// The first bytes: this form and no other.
const FORM: &[u8; 4] = b"LVT1";

pub(crate) struct Put(Vec<u8>);

impl Put {
    pub fn n(&mut self, n: u64) {
        self.0.extend_from_slice(&n.to_le_bytes());
    }
    pub fn short(&mut self, n: u16) {
        self.0.extend_from_slice(&n.to_le_bytes());
    }
    pub fn yes(&mut self, yes: bool) {
        self.0.push(yes as u8);
    }
    pub fn bytes(&mut self, bytes: &[u8]) {
        self.n(bytes.len() as u64);
        self.0.extend_from_slice(bytes);
    }
    fn letter(&mut self, c: char) {
        self.0.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
    }
    fn color(&mut self, color: Color) {
        self.0.extend_from_slice(&match color {
            Color::Default => [0; 4],
            Color::Indexed(n) => [1, n, 0, 0],
            Color::Rgb(r, g, b) => [2, r, g, b],
        });
    }
    fn pen(&mut self, pen: Pen) {
        self.color(pen.fg);
        self.color(pen.bg);
        self.short(pen.attrs.bits());
    }
    /// The cells as runs of one style: how many, the style, the characters.
    fn cells(&mut self, cells: &[Cell]) {
        self.n(cells.len() as u64);
        let style = |c: &Cell| Pen { fg: c.fg, bg: c.bg, attrs: c.attrs };
        for run in cells.chunk_by(|a, b| style(a) == style(b)) {
            self.n(run.len() as u64);
            self.pen(style(&run[0]));
            run.iter().for_each(|c| self.letter(c.ch));
        }
    }
    fn charsets(&mut self, g: [Charset; 2], shift: usize) {
        g.iter().for_each(|set| self.yes(*set == Charset::Line));
        self.yes(shift == 1);
    }
}

pub(crate) struct Get<'a>(&'a [u8]);

impl<'a> Get<'a> {
    fn some(&mut self, count: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(head)
    }
    pub fn n(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.some(8)?.try_into().ok()?))
    }
    /// A count that is at most `most`.
    pub fn count(&mut self, most: usize) -> Option<usize> {
        usize::try_from(self.n()?).ok().filter(|n| *n <= most)
    }
    pub fn short(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.some(2)?.try_into().ok()?))
    }
    pub fn yes(&mut self) -> Option<bool> {
        match self.some(1)? {
            [0] => Some(false),
            [1] => Some(true),
            _ => None,
        }
    }
    pub fn bytes(&mut self, most: usize) -> Option<&'a [u8]> {
        let count = self.count(most)?;
        self.some(count)
    }
    fn letter(&mut self) -> Option<char> {
        let long = match self.0.first()? {
            0..=0x7F => 1,
            0xC2..=0xDF => 2,
            0xE0..=0xEF => 3,
            _ => 4,
        };
        std::str::from_utf8(self.some(long)?).ok()?.chars().next()
    }
    fn color(&mut self) -> Option<Color> {
        match self.some(4)? {
            [0, 0, 0, 0] => Some(Color::Default),
            [1, n, 0, 0] => Some(Color::Indexed(*n)),
            [2, r, g, b] => Some(Color::Rgb(*r, *g, *b)),
            _ => None,
        }
    }
    fn pen(&mut self) -> Option<Pen> {
        Some(Pen { fg: self.color()?, bg: self.color()?, attrs: Attrs::of_bits(self.short()?)? })
    }
    fn cells(&mut self, most: usize) -> Option<Vec<Cell>> {
        let count = self.count(most)?;
        let mut cells = Vec::with_capacity(count);
        while cells.len() < count {
            let run = self.count(count - cells.len()).filter(|n| *n > 0)?;
            let Pen { fg, bg, attrs } = self.pen()?;
            for _ in 0..run {
                cells.push(Cell { ch: self.letter()?, fg, bg, attrs });
            }
        }
        Some(cells)
    }
    fn charsets(&mut self) -> Option<([Charset; 2], usize)> {
        let mut set = || self.yes().map(|line| if line { Charset::Line } else { Charset::Ascii });
        Some(([set()?, set()?], self.yes()? as usize))
    }
}

const MICE: [MouseMode; 4] = [MouseMode::Off, MouseMode::Press, MouseMode::Drag, MouseMode::Any];

impl Term {
    /// All of the terminal's state as bytes, for `kept`: what is on both screens and in the scrollback, the cursor, the modes, and a sequence or a character that is half read.
    pub fn keep(&self) -> Vec<u8> {
        let mut to = Put(FORM.to_vec());
        [self.cols, self.rows, self.row, self.col, self.top, self.bottom].into_iter().for_each(|n| to.short(n));
        for screen in &self.screens {
            to.cells(&screen.cells);
            screen.wrapped.iter().for_each(|w| to.yes(*w));
        }
        self.tabs.iter().for_each(|t| to.yes(*t));
        to.n(self.sb_max as u64);
        to.n(self.sb.len() as u64);
        for line in &self.sb {
            to.cells(&line.cells);
            to.yes(line.wrapped);
        }
        to.yes(self.pending);
        to.pen(self.pen);
        to.charsets(self.g, self.shift);
        to.yes(self.saved.is_some());
        if let Some(s) = self.saved {
            to.short(s.row);
            to.short(s.col);
            to.pen(s.pen);
            to.yes(s.origin);
            to.charsets(s.g, s.shift);
            to.yes(s.pending);
        }
        let m = self.modes;
        [m.app_cursor, m.app_keypad, m.bracketed_paste, m.cursor_visible, m.alt_screen, m.autowrap, m.origin, m.insert, m.focus_events, m.mouse_sgr].into_iter().for_each(|on| to.yes(on));
        to.n(MICE.iter().position(|mouse| *mouse == m.mouse).unwrap_or(0) as u64);
        to.bytes(self.title.as_bytes());
        to.n(self.bells);
        to.n(self.generation);
        to.bytes(&self.reply);
        to.yes(self.last.is_some());
        self.last.into_iter().for_each(|c| to.letter(c));
        self.p.keep(&mut to);
        to.0
    }

    /// The terminal that `keep` said; nothing when the bytes are not one.
    pub fn kept(bytes: &[u8]) -> Option<Term> {
        let mut from = Get(bytes.strip_prefix(FORM)?);
        let (cols, rows, row, col, top, bottom) = (from.short()?, from.short()?, from.short()?, from.short()?, from.short()?, from.short()?);
        let whole = top == 0 && bottom.checked_add(1) == Some(rows);
        if !(1..=MAX_COLS).contains(&cols) || !(1..=MAX_ROWS).contains(&rows) || row >= rows || col >= cols || bottom >= rows || !(whole || top < bottom) {
            return None;
        }
        let size = cols as usize * rows as usize;
        let mut screen = || {
            let mut cells = from.cells(size).filter(|cells| cells.len() == size)?;
            cells.chunks_mut(cols as usize).for_each(fix_slice);
            Some(Screen { cells, wrapped: (0..rows).map(|_| from.yes()).collect::<Option<_>>()? })
        };
        let screens = [screen()?, screen()?];
        let tabs = (0..cols).map(|_| from.yes()).collect::<Option<Vec<bool>>>()?;
        let sb_max = from.count(MAX_SCROLLBACK)?;
        let (mut sb, mut sb_cells) = (VecDeque::new(), 0);
        for _ in 0..from.count(sb_max)? {
            let mut cells = from.cells(MAX_COLS as usize)?;
            fix_slice(&mut cells);
            sb_cells += cells.len().max(1);
            sb.push_back(Line { cells, wrapped: from.yes()? });
        }
        if sb_cells > MAX_SCROLLBACK_CELLS {
            return None;
        }
        let pending = from.yes()?;
        let pen = from.pen()?;
        let (g, shift) = from.charsets()?;
        let saved = if from.yes()? {
            let (row, col, pen, origin) = (from.short()?, from.short()?, from.pen()?, from.yes()?);
            let (g, shift) = from.charsets()?;
            Some(Saved { row, col, pen, origin, g, shift, pending: from.yes()? })
        } else {
            None
        };
        let modes = Modes {
            app_cursor: from.yes()?,
            app_keypad: from.yes()?,
            bracketed_paste: from.yes()?,
            cursor_visible: from.yes()?,
            alt_screen: from.yes()?,
            autowrap: from.yes()?,
            origin: from.yes()?,
            insert: from.yes()?,
            focus_events: from.yes()?,
            mouse_sgr: from.yes()?,
            mouse: MICE[from.count(MICE.len() - 1)?],
        };
        let title = String::from_utf8(from.bytes(4 * MAX_TITLE)?.to_vec()).ok().filter(|title| title.chars().count() <= MAX_TITLE)?;
        let (bells, generation) = (from.n()?, from.n()?);
        let reply = from.bytes(MAX_REPLY)?.to_vec();
        let last = if from.yes()? { Some(from.letter()?) } else { None };
        let p = Parser::kept(&mut from)?;
        from.0.is_empty().then_some(Term { cols, rows, screens, row, col, pending, pen, g, shift, saved, top, bottom, tabs, sb, sb_cells, sb_max, modes, title, bells, generation, reply, last, p })
    }
}

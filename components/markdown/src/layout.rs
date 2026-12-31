//! The blocks laid out: each row is one line on the screen, with its words at the cell they stand on.

use super::blocks::{Block, Kind, Parsed, Side};
use super::words::{Ink, Style, Word};

/// What a row stands on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ground {
    #[default]
    Bare,
    /// Code, from the cell `Row::from` to the end of the row.
    Code,
    /// The head of a table, as wide as the table is (`Row::from`, `Row::to`).
    Head,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub at: usize,
    pub text: String,
    pub style: Style,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub pieces: Vec<Piece>,
    pub ground: Ground,
    pub from: usize,
    pub to: usize,
    /// A line is drawn under the row, from `from` to `to`.
    pub under: bool,
    /// The cells at which a bar of a quote stands.
    pub bars: Vec<usize>,
    /// How large the letters are, in hundredths; a cell is wider by as much.
    pub large: u16,
    /// The line of the text the row comes from, the first is 0.
    pub line: usize,
}

impl Row {
    /// The words of the row without their style, each at its cell.
    pub fn text(&self, cells: fn(char) -> usize) -> String {
        let (mut out, mut at) = (String::new(), 0);
        for bar in &self.bars {
            out.extend(std::iter::repeat_n(' ', bar.saturating_sub(at)));
            out.push('|');
            at = at.max(*bar) + 1;
        }
        for p in &self.pieces {
            out.extend(std::iter::repeat_n(' ', p.at.saturating_sub(at)));
            out.push_str(&p.text);
            at = at.max(p.at) + p.text.chars().map(cells).sum::<usize>();
        }
        out
    }
}

/// A text laid out, and where its links go (`Style::link` is the place in `links`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub rows: Vec<Row>,
    pub links: Vec<String>,
}

impl Page {
    /// The row that shows the line `line` of the text, or the last one before it.
    pub fn row_of(&self, line: usize) -> usize {
        self.rows.iter().rposition(|r| r.line <= line).map_or(0, |at| self.rows[..at].iter().rposition(|r| r.line != self.rows[at].line).map_or(0, |b| b + 1))
    }
}

/// Fewer cells than this are not asked for: what is narrower is cut by the window.
const LEAST: usize = 16;
/// The cells between two columns of a table.
const BETWEEN: usize = 3;

type Cells = fn(char) -> usize;

struct Lay {
    rows: Vec<Row>,
    cells: Cells,
}

/// Where a block stands: from which cell to which, and the bars of the quotes it is in.
#[derive(Clone)]
struct Place {
    from: usize,
    to: usize,
    bars: Vec<usize>,
}

impl Place {
    fn wide(&self) -> usize {
        self.to.saturating_sub(self.from).max(LEAST)
    }

    fn row(&self, line: usize) -> Row {
        Row { from: self.from, to: self.from + self.wide(), bars: self.bars.clone(), large: 100, line, ..Row::default() }
    }
}

pub(crate) fn lay(text: &Parsed, cols: usize, cells: Cells) -> Page {
    let mut lay = Lay { rows: Vec::new(), cells };
    lay.blocks(&text.blocks, &Place { from: 0, to: cols.max(LEAST), bars: Vec::new() }, Ink::Plain);
    Page { rows: lay.rows, links: text.links.clone() }
}

fn large(level: u8) -> u16 {
    match level {
        1 => 130,
        2 => 115,
        _ => 100,
    }
}

impl Lay {
    fn width(&self, text: &str) -> usize {
        text.chars().map(self.cells).sum()
    }

    fn blocks(&mut self, blocks: &[Block], place: &Place, ink: Ink) {
        for (i, block) in blocks.iter().enumerate() {
            if block.apart && i > 0 {
                let line = self.rows.last().map_or(0, |r| r.line);
                self.rows.push(place.row(line));
            }
            self.block(block, place, ink);
        }
    }

    fn block(&mut self, block: &Block, place: &Place, ink: Ink) {
        let line = block.line;
        match &block.kind {
            Kind::Heading(level, words) => {
                let size = large(*level);
                let wide = place.wide() * 100 / size as usize;
                let rows = self.wrap(words, wide, |mut s| {
                    s.bold = true;
                    if s.ink == Ink::Plain {
                        s.ink = Ink::Head(*level);
                    }
                    s
                });
                let last = rows.len().saturating_sub(1);
                for (i, mut pieces) in rows.into_iter().enumerate() {
                    let from = place.from * 100 / size as usize;
                    pieces.iter_mut().for_each(|p| p.at += from);
                    self.rows.push(Row { pieces, large: size, under: *level <= 2 && i == last, ..place.row(line) });
                }
            }
            Kind::Text(words) => {
                for mut pieces in self.wrap(words, place.wide(), |mut s| {
                    if s.ink == Ink::Plain {
                        s.ink = ink;
                    }
                    s
                }) {
                    pieces.iter_mut().for_each(|p| p.at += place.from);
                    self.rows.push(Row { pieces, ..place.row(line) });
                }
            }
            Kind::Code(lines) => {
                let style = Style { ink: Ink::Code, ..Style::default() };
                let none = [String::new()];
                for (n, l) in if lines.is_empty() { &none[..] } else { lines }.iter().enumerate() {
                    for part in self.pieces_of(l, place.wide().saturating_sub(2)) {
                        let pieces = if part.is_empty() { Vec::new() } else { vec![Piece { at: place.from + 1, text: part, style }] };
                        self.rows.push(Row { pieces, ground: Ground::Code, ..place.row(line + n) });
                    }
                }
            }
            Kind::Rule => self.rows.push(Row { under: true, ..place.row(line) }),
            Kind::Quote(blocks) => {
                let mut inside = Place { from: place.from + 2, ..place.clone() };
                inside.bars.push(place.from);
                self.blocks(blocks, &inside, if ink == Ink::Plain { Ink::Quote } else { ink });
            }
            Kind::Item(mark, blocks) => {
                let first = self.rows.len();
                let inside = Place { from: place.from + self.width(mark) + 1, ..place.clone() };
                self.blocks(blocks, &inside, ink);
                if self.rows.len() == first {
                    self.rows.push(place.row(line));
                }
                self.rows[first].pieces.insert(0, Piece { at: place.from, text: mark.clone(), style: Style { ink: Ink::Mark, ..Style::default() } });
            }
            Kind::Table { sides, rows } => self.table(sides, rows, place, ink),
        }
    }

    fn table(&mut self, sides: &[Side], rows: &[(usize, Vec<Vec<Word>>)], place: &Place, ink: Ink) {
        let room = place.wide().saturating_sub((sides.len() - 1) * BETWEEN);
        let mut wide: Vec<usize> = (0..sides.len()).map(|c| rows.iter().map(|r| self.longest(&r.1[c])).max().unwrap_or(0).max(1)).collect();
        // what is too wide is taken from the widest column, a cell at a time, and never below four
        let mut over = wide.iter().sum::<usize>().saturating_sub(room);
        while over > 0 {
            let (most, at) = wide.iter().enumerate().map(|(i, w)| (*w, i)).max().unwrap_or((0, 0));
            let next = wide.iter().copied().filter(|w| *w < most).max().unwrap_or(0).max(4);
            if most <= 4 {
                break;
            }
            let less = (most - next).clamp(1, over);
            wide[at] -= less;
            over -= less;
        }
        let whole = wide.iter().sum::<usize>() + (sides.len() - 1) * BETWEEN;
        for (n, (line, row)) in rows.iter().enumerate() {
            let mut cells: Vec<Vec<Vec<Piece>>> = row
                .iter()
                .zip(&wide)
                .map(|(words, w)| {
                    self.wrap(words, *w, |mut s| {
                        s.bold = s.bold || n == 0;
                        if s.ink == Ink::Plain {
                            s.ink = ink;
                        }
                        s
                    })
                })
                .collect();
            let tall = cells.iter().map(Vec::len).max().unwrap_or(1).max(1);
            for k in 0..tall {
                let (mut pieces, mut from) = (Vec::new(), place.from);
                for ((cell, w), side) in cells.iter_mut().zip(&wide).zip(sides) {
                    if let Some(row) = cell.get_mut(k) {
                        let long = row.last().map_or(0, |p| p.at + self.width(&p.text));
                        let left = w.saturating_sub(long);
                        let shift = match side {
                            Side::Left => 0,
                            Side::Middle => left / 2,
                            Side::Right => left,
                        };
                        let mut moved = std::mem::take(row);
                        for p in &mut moved {
                            p.at += from + shift;
                        }
                        pieces.append(&mut moved);
                    }
                    from += w + BETWEEN;
                }
                self.rows.push(Row { pieces, ground: if n == 0 { Ground::Head } else { Ground::Bare }, under: k + 1 == tall, to: place.from + whole, ..place.row(*line) });
            }
        }
    }

    fn longest(&self, words: &[Word]) -> usize {
        let (mut most, mut now) = (0, 0);
        for w in words {
            match w {
                Word::Text(t, _) => now += self.width(t),
                Word::Break => now = 0,
            }
            most = most.max(now);
        }
        most
    }

    /// A line cut wherever it is `wide`, for code.
    fn pieces_of(&self, l: &str, wide: usize) -> Vec<String> {
        let (mut out, mut now, mut used) = (Vec::new(), String::new(), 0);
        for c in l.chars() {
            let w = (self.cells)(c);
            if used + w > wide && used > 0 {
                out.push(std::mem::take(&mut now));
                used = 0;
            }
            now.push(c);
            used += w;
        }
        out.push(now);
        out
    }

    /// The words in rows of `wide` cells: a row ends at a space, or between two wide characters, or anywhere in a word that is longer than a row.
    fn wrap(&self, words: &[Word], wide: usize, restyle: impl Fn(Style) -> Style) -> Vec<Vec<Piece>> {
        let wide = wide.max(2);
        let (mut rows, mut row, mut used): (Vec<Vec<Piece>>, Vec<Piece>, usize) = (Vec::new(), Vec::new(), 0);
        // what cannot be parted, with its styles; a word may go on over a change of its style
        let mut held: Vec<(char, Style, usize)> = Vec::new();
        let put = |row: &mut Vec<Piece>, used: &mut usize, c: char, style: Style, w: usize| {
            match row.last_mut() {
                Some(p) if p.style == style => p.text.push(c),
                _ => row.push(Piece { at: *used, text: c.to_string(), style }),
            }
            *used += w;
        };
        let place = |held: &mut Vec<(char, Style, usize)>, rows: &mut Vec<Vec<Piece>>, row: &mut Vec<Piece>, used: &mut usize| {
            let long: usize = held.iter().map(|h| h.2).sum();
            if *used > 0 && *used + long > wide {
                rows.push(trim(std::mem::take(row)));
                *used = 0;
            }
            for (c, style, w) in held.drain(..) {
                if *used > 0 && *used + w > wide {
                    rows.push(std::mem::take(row));
                    *used = 0;
                }
                put(row, used, c, style, w);
            }
        };
        for word in words {
            match word {
                Word::Break => {
                    place(&mut held, &mut rows, &mut row, &mut used);
                    rows.push(trim(std::mem::take(&mut row)));
                    used = 0;
                }
                Word::Text(text, style) => {
                    let style = restyle(*style);
                    for c in text.chars() {
                        let w = (self.cells)(c);
                        if c.is_whitespace() {
                            place(&mut held, &mut rows, &mut row, &mut used);
                            if used > 0 && used < wide {
                                put(&mut row, &mut used, ' ', style, 1);
                            }
                        } else if w == 2 {
                            if held.last().is_some_and(|h| h.2 == 2) {
                                place(&mut held, &mut rows, &mut row, &mut used);
                            }
                            held.push((c, style, w));
                        } else if !c.is_control() {
                            held.push((c, style, w));
                        }
                    }
                }
            }
        }
        place(&mut held, &mut rows, &mut row, &mut used);
        if !row.is_empty() || rows.is_empty() {
            rows.push(trim(row));
        }
        rows
    }
}

/// Without the spaces at the end.
fn trim(mut row: Vec<Piece>) -> Vec<Piece> {
    while let Some(p) = row.last_mut() {
        p.text.truncate(p.text.trim_end().len());
        if !p.text.is_empty() {
            break;
        }
        row.pop();
    }
    row
}

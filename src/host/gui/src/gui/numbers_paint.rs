//! `M33-P21`: the tab `Usage` of the Dashboard as a picture over its lines (`numbers_ui.rs` has what it says). Four boxes with a number each; the span to choose; a column for each day, week or month,
//! the programs one on the other in colours of their own; and under it the numbers, a line for each program, so nothing is told by a colour alone. The column under the pointer says its numbers.

use cosmic_text::{Color, FontSystem, SwashCache};

use super::super::super::controls::{fill, Action, Controls, Dress};
use super::super::super::numbers_view::{grouped, short, work, Used, View, PROGRAMS, SPAN, SPANS};
use super::super::super::theme::{mode, tone, Mode};
use super::super::super::BACKGROUND;
use super::login_cards::DIM;
use super::picker::{FILL, INK, LIT, RING};
use lico_gui_primitives::lang::say;

/// The colours of the programs: told apart by people who do not see all colours (checked with the validator on both grounds). The light look mirrors a colour, so its own are mirrored first.
const DARK: [u32; 4] = [0xFFE7_6624, 0xFF00_A888, 0xFF33_8CED, 0xFFC4_952A];
const LIGHT: [u32; 4] = [0xFFD9_5F1E, 0xFF00_9376, 0xFF25_7DE0, 0xFFA8_7800];
const HAIR: u32 = 0xFF24_2C38;
/// The widest a column is, and the room between two parts of it, in points.
const WIDEST: f32 = 24.0;
const PART: f32 = 2.0;
const BIG: Dress = Dress { bold: true, italic: false, large: 150 };

fn colour(program: usize) -> u32 {
    if mode() == Mode::Light { tone(LIGHT[program]) } else { DARK[program] }
}

/// The least of 1, 2 and 5 times a power of ten that is not under `most`: the top of the picture.
pub(crate) fn top_of(most: u64) -> u64 {
    let mut ten = 1u64;
    loop {
        for step in [1, 2, 5] {
            if ten.saturating_mul(step) >= most.max(10) {
                return ten.saturating_mul(step);
            }
        }
        ten = ten.saturating_mul(10);
    }
}

/// Where the columns stand between `x0` and `x1`: the left edge of each one's place, how wide a place is, and how wide the column in the middle of it.
pub(crate) fn places(x0: f32, x1: f32, count: usize, s: f32) -> (f32, f32) {
    let place = ((x1 - x0) / count.max(1) as f32).min(4.0 * WIDEST * s);
    (place, (place - PART * s).clamp(1.0, WIDEST * s).min(place * 0.8).floor().max(1.0))
}

pub(super) struct Canvas<'a> {
    pub buf: &'a mut [u32],
    pub size: (usize, usize),
    pub fs: &'a mut FontSystem,
    pub swash: &'a mut SwashCache,
    pub controls: &'a mut Controls,
    pub mouse: (f32, f32),
    pub s: f32,
}

impl Canvas<'_> {
    fn fill(&mut self, r: [f32; 4], colour: u32) {
        fill(self.buf, self.size.0, self.size.1, r, colour);
    }

    /// Words at `x`, `y` that end before `end`; how wide they are.
    fn text(&mut self, x: f32, y: f32, end: f32, words: &str, ink: u32) -> f32 {
        self.controls.text(self.fs, self.swash, self.buf, self.size.0, self.size.1, x, y, end as i32, words, Color(ink))
    }

    /// Words that end at `x`.
    fn right(&mut self, x: f32, y: f32, words: &str, ink: u32) {
        let w = self.controls.width(self.fs, words);
        self.text(x - w, y, x + 1.0, words, ink);
    }

    fn over(&self, r: &[f32; 4]) -> bool {
        self.mouse.0 >= r[0] && self.mouse.0 < r[2] && self.mouse.1 >= r[1] && self.mouse.1 < r[3]
    }

    /// The square of a program and its name; where they end.
    fn program(&mut self, x: f32, y: f32, h: f32, program: usize) -> f32 {
        let (side, lift) = ((9.0 * self.s).round(), (h - 9.0 * self.s) * 0.5);
        self.fill([x, y + lift, x + side, y + lift + side], colour(program));
        let from = x + side + 6.0 * self.s;
        let _own = lico_gui_primitives::lang::as_is();
        from + self.text(from, y, self.size.0 as f32, PROGRAMS[program].1, INK)
    }

    /// One box with a word, a large number and what is said beside it.
    fn tile(&mut self, r: [f32; 4], h: f32, word: &str, number: &str, beside: &str) {
        let pad = (10.0 * self.s).round();
        self.fill(r, FILL);
        self.text(r[0] + pad, r[1] + pad * 0.6, r[2] - pad, word, DIM);
        let y = r[1] + pad * 0.6 + h * 1.15;
        self.controls.dressed(self.fs, self.swash, self.buf, self.size.0, self.size.1, r[0] + pad, y, r[2] as i32, number, BIG, Color(INK));
        let w = self.controls.dressed_width(self.fs, number, BIG);
        self.text(r[0] + pad + w + pad, y + h * 0.35, r[2] - pad * 0.5, beside, DIM);
    }
}

/// Draws the tab between `x0` and `x1`, from `y0` to `y1`, in lines `line` high with letters `h` high; the boxes that can be pressed go into `geom`.
pub(super) fn paint(c: &mut Canvas<'_>, view: &View, [x0, y0, x1, y1]: [f32; 4], (line, h): (f32, f32), geom: &mut Vec<(&'static str, usize, [f32; 4])>) {
    let s = c.s;
    let (pad, gap) = ((8.0 * s).round(), (10.0 * s).round());
    c.fill([x0 - 3.0 * s, y0, c.size.0 as f32, y1], BACKGROUND);

    let wide = ((x1 - x0 - 3.0 * gap) / 4.0).floor();
    let tiles_end = y0 + 3.0 * line;
    let number = |n: Option<u64>| n.map_or_else(|| "\u{2013}".to_string(), grouped);
    let at_work = view.sessions.filter(|n| n[1] > 0).map_or_else(String::new, |n| format!("{} at work", n[1]));
    let (held, beside) = match view.index {
        Some((building, held, of)) if of > 0 => (format!("{}%", (held * 100).checked_div(of).unwrap_or(0)), if building { "being built".to_string() } else { format!("{} of {}", grouped(held), grouped(of)) }),
        _ => ("\u{2013}".into(), String::new()),
    };
    let tiles = [("Open now", number(view.sessions.map(|n| n[0])), at_work), ("Ended", number(view.sessions.map(|n| n[2])), String::new()), ("Put away", number(view.sessions.map(|n| n[3])), String::new()), ("In the search index", held, beside)];
    for (i, (word, number, beside)) in tiles.iter().enumerate() {
        let x = x0 + i as f32 * (wide + gap);
        c.tile([x, y0, x + wide, tiles_end], h, word, number, beside);
    }

    // the three spans, and at the right what each colour is
    let (top, bottom) = (y0 + 3.75 * line, y0 + 5.1 * line);
    let ty = top + (bottom - top - h) * 0.5;
    let mut x = x0;
    for (i, (word, _)) in SPAN.iter().enumerate() {
        let r = [x, top, x + c.controls.width(c.fs, word) + 2.0 * pad, bottom];
        if view.focused && i == view.span {
            c.fill([r[0] - PART * s, r[1] - PART * s, r[2] + PART * s, r[3] + PART * s], RING);
        }
        let lit = i == view.span || c.over(&r);
        c.fill(r, if lit { LIT } else { FILL });
        if i == view.span {
            c.fill([r[0], r[3] - PART * s, r[2], r[3]], RING);
        }
        c.text(r[0] + pad, ty, r[2], word, INK);
        c.controls.target(r, Action::BoardTab(SPANS + i));
        geom.push(("span", i, r));
        x = r[2] + pad;
    }
    let mut seen: Vec<usize> = Vec::new();
    for p in 0..PROGRAMS.len() {
        if p < 2 || view.columns.iter().flatten().any(|col| work(&col.used[p]) > 0) {
            seen.push(p);
        }
    }
    x += pad;
    for p in &seen {
        x = c.program(x, ty, h, *p) + 2.0 * pad;
    }
    if let Some(percent) = view.counting {
        c.right(x1, ty, &say(&format!("Reading the records of the programs: {percent}%")), DIM);
    }

    let table = (seen.len() + 1) as f32 * line;
    let (said, high, low) = (bottom + 0.4 * line, bottom + 1.8 * line, y1 - table - 1.9 * line);
    if let Some(columns) = view.columns.as_ref().filter(|_| low - high > 2.0 * line) {
        let most = top_of(columns.iter().map(|col| col.used.iter().map(work).sum::<u64>()).max().unwrap_or(0));
        let left = x0 + c.controls.width(c.fs, "000M") + pad;
        for part in 0..=2 {
            let y = (low - (low - high) * part as f32 / 2.0).round();
            c.fill([left, y, x1, y + s.max(1.0).floor()], HAIR);
            c.right(left - pad * 0.7, y - h * 0.55, &short(most / 2 * part), DIM);
        }
        let (place, thick) = places(left, x1, columns.len(), s);
        let every = (c.controls.width(c.fs, "2026-12") * 1.25 / place).ceil().max(1.0) as usize;
        let mut told: Option<&super::super::super::numbers_view::Column> = None;
        for (i, col) in columns.iter().enumerate() {
            let from = left + i as f32 * place;
            let spot = [from, high, from + place, low + 1.3 * line];
            if c.over(&spot) {
                c.fill([from, high, from + place, low], FILL);
                told = Some(col);
            }
            geom.push(("column", i, spot));
            let at = (from + (place - thick) * 0.5).round();
            let mut y = low;
            for p in 0..PROGRAMS.len() {
                let tall = work(&col.used[p]) as f32 / most as f32 * (low - high);
                if work(&col.used[p]) > 0 {
                    let tall = tall.max(1.5 * s);
                    let room = if y < low { PART * s } else { 0.0 };
                    if tall > room {
                        c.fill([at, (y - tall).round(), at + thick, (y - room).round()], colour(p));
                    }
                    y -= tall;
                }
            }
            if (columns.len() - 1 - i) % every == 0 {
                let w = c.controls.width(c.fs, &col.name);
                let ink = if c.over(&spot) { INK } else { DIM };
                c.text((from + (place - w) * 0.5).min(x1 - w).max(left - pad), low + 0.25 * line, x1 + pad, &col.name, ink);
            }
        }
        match told {
            Some(col) => {
                let mut x = left + c.text(left, said, x1, &col.name, INK) + 2.0 * pad;
                for p in seen.iter().copied().filter(|p| work(&col.used[*p]) > 0) {
                    x = c.program(x, said, h, p) + pad;
                    x += c.text(x, said, x1, &short(work(&col.used[p])), INK) + 2.0 * pad;
                }
            }
            None => {
                c.text(left, said, x1, "Tokens that were new to the model or written by it", DIM);
            }
        }
    }
    paint_table(c, &view.sums, &seen, [x0, y1 - table, x1], (line, h));
}

/// The numbers under the picture: a line for each program with today, this week and this month, and what was read again from the cache, which the columns leave out.
fn paint_table(c: &mut Canvas<'_>, sums: &[Used; 3], seen: &[usize], [x0, y, x1]: [f32; 3], (line, h): (f32, f32)) {
    let edge = |k: usize| x0 + (x1 - x0) * [0.32, 0.48, 0.64, 1.0][k]; // (the last one has the longest words)
    let middle = |row: usize| y + row as f32 * line + (line - h) * 0.5;
    for (k, word) in ["Today", "This week", "This month", "From the cache, this month"].iter().enumerate() {
        c.right(edge(k), middle(0), &say(word), DIM);
    }
    for (row, p) in seen.iter().copied().enumerate() {
        let ty = middle(row + 1);
        c.fill([x0, y + (row + 1) as f32 * line, x1, y + (row + 1) as f32 * line + c.s.max(1.0).floor()], HAIR);
        c.program(x0, ty, h, p);
        for (k, sum) in sums.iter().enumerate() {
            c.right(edge(k), ty, &short(work(&sum[p])), INK);
        }
        c.right(edge(3), ty, &short(sums[2][p][1]), DIM);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_top_of_the_picture_is_a_round_number_that_holds_every_column() {
        assert_eq!([0, 10, 11, 21, 4_900_000, 5_000_001].map(top_of), [10, 10, 20, 50, 5_000_000, 10_000_000]);
        assert!(top_of(u64::MAX - 1) >= 10_000_000_000_000_000_000, "the largest number ends too");
    }

    #[test]
    fn the_columns_stay_in_their_places_and_are_never_wider_than_a_column_may_be() {
        for (count, s) in [(1, 1.0), (7, 1.0), (31, 1.0), (31, 2.0), (190, 1.0)] {
            let (place, thick) = places(50.0, 850.0, count, s);
            assert!(place * count as f32 <= 800.5 && thick <= WIDEST * s && thick >= 1.0 && thick <= place, "{count} at {s}: {place} {thick}");
        }
    }
}

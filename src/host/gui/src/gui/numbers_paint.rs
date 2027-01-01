//! `M33-P21` / `M33-P104`: the tab `Usage` of the Dashboard as a picture over its lines (`numbers_ui.rs` has what it says). Four boxes with a number each; span, mode (`By tier` / `By program`),
//! `Cached` visibility toggle and program filter; stacked bars showing API billing tiers (`Output`, `Cache write`, `Input`, `Cached read`) or per-program work plus `Cached read`; and a 6-column
//! summary table at the bottom. The column under the pointer says its numbers.

use cosmic_text::{Color, FontSystem, SwashCache};

use super::super::super::controls::{fill, Action, Controls, Dress};
use super::super::super::numbers_view::{
    cache_write, cached_read, grouped, short, tier_totals, total_with_cache, uncached_read, work, written,
    Column, Used, View, CACHE_TOGGLE, MODES, MODES_LABEL, PROGRAMS, PROG_FILTER, SPAN, SPANS,
};
use super::super::super::theme::{mode, tone, Mode};
use super::super::super::BACKGROUND;
use super::login_cards::DIM;
use super::picker::{FILL, INK, LIT, RING};
use lico_gui_primitives::lang::say;

/// Program colours for `By program` mode (dark ground and light-mirrored ground).
const DARK: [u32; 4] = [0xFFE7_6624, 0xFF00_A888, 0xFF33_8CED, 0xFFC4_952A];
const LIGHT: [u32; 4] = [0xFFD9_5F1E, 0xFF00_9376, 0xFF25_7DE0, 0xFFA8_7800];
/// Color-blind-safe 4-tier billing palette (bottom-to-top: Output, Cache write, Input, Cached read).
const DARK_TIER: [u32; 4] = [0xFFE7_6624, 0xFF9B_6BFF, 0xFF33_8CED, 0xFF2B_B5A3];
const LIGHT_TIER: [u32; 4] = [0xFFD9_5F1E, 0xFF7B_46DC, 0xFF25_7DE0, 0xFF15_9182];
const TIER_NAMES: [&str; 4] = ["Output (Write)", "Cache write", "Input (Read)", "Cached read"];
const TIER_SHORT: [&str; 4] = ["Out", "C.Wr", "In", "Cached"];
const MUTED_SWATCH: u32 = 0xFF39_4250;
const HAIR: u32 = 0xFF24_2C38;
/// The widest a column is, and the room between two parts of it, in points.
const WIDEST: f32 = 24.0;
const PART: f32 = 2.0;
const BIG: Dress = Dress { bold: true, italic: false, large: 150 };

fn colour(program: usize) -> u32 {
    if mode() == Mode::Light { tone(LIGHT[program]) } else { DARK[program] }
}

pub(crate) fn tier_colour(tier: usize) -> u32 {
    if mode() == Mode::Light { tone(LIGHT_TIER[tier]) } else { DARK_TIER[tier] }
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

/// Where the columns stand between `x0` and `x1`: how wide a place is, and how wide the column in the middle of it.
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

    /// A coloured square and a label; where they end.
    fn swatch_label(&mut self, x: f32, y: f32, h: f32, swatch: u32, label: &str, ink: u32, own: bool) -> f32 {
        let (side, lift) = ((9.0 * self.s).round(), (h - 9.0 * self.s) * 0.5);
        self.fill([x, y + lift, x + side, y + lift + side], swatch);
        let from = x + side + 6.0 * self.s;
        if own {
            let _own = lico_gui_primitives::lang::as_is();
            from + self.text(from, y, self.size.0 as f32, label, ink)
        } else {
            from + self.text(from, y, self.size.0 as f32, &say(label), ink)
        }
    }

    /// The square of a program and its name; where they end.
    fn program(&mut self, x: f32, y: f32, h: f32, program: usize) -> f32 {
        self.swatch_label(x, y, h, colour(program), PROGRAMS[program].1, INK, true)
    }

    /// A clickable pill button; returns its right edge.
    fn pill(
        &mut self,
        x: f32,
        band: [f32; 3],
        pad: f32,
        label: &str,
        style: (bool, Option<u32>, u32),
        hit: (Action, &'static str, usize),
        geom: &mut Vec<(&'static str, usize, [f32; 4])>,
    ) -> f32 {
        let [top, bottom, ty] = band;
        let (active, accent, ink) = style;
        let (action, kind, idx) = hit;
        let w = self.controls.width(self.fs, label);
        let r = [x, top, x + w + 2.0 * pad, bottom];
        let lit = active || self.over(&r);
        self.fill(r, if lit { LIT } else { FILL });
        if let Some(bar) = accent {
            self.fill([r[0], r[3] - PART * self.s, r[2], r[3]], bar);
        }
        self.text(r[0] + pad, ty, r[2], label, ink);
        self.controls.target(r, action);
        geom.push((kind, idx, r));
        r[2]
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
    let tiles_end = y0 + 2.85 * line;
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

    // Control strip: spans, mode switch, Cached toggle, optional program filter
    let (top, bottom) = (y0 + 3.35 * line, y0 + 4.55 * line);
    let ty = top + (bottom - top - h) * 0.5;
    let band = [top, bottom, ty];
    let mut x = x0;
    for (i, (word, _)) in SPAN.iter().enumerate() {
        if view.focused && i == view.span {
            let w = c.controls.width(c.fs, word) + 2.0 * pad;
            c.fill([x - PART * s, top - PART * s, x + w + PART * s, bottom + PART * s], RING);
        }
        let accent = (i == view.span).then_some(RING);
        x = c.pill(x, band, pad, word, (i == view.span, accent, INK), (Action::BoardTab(SPANS + i), "span", i), geom) + pad;
    }
    x += pad * 0.8;
    for (i, word) in MODES_LABEL.iter().enumerate() {
        let active = view.mode.min(1) == i;
        let accent = active.then_some(RING);
        let label = say(word);
        x = c.pill(x, band, pad, &label, (active, accent, if active { INK } else { DIM }), (Action::BoardTab(MODES + i), "mode", i), geom) + pad;
    }
    x += pad * 0.8;
    let cached_accent = view.show_cached.then(|| tier_colour(3));
    let cached_word = say("Cached");
    x = c.pill(x, band, pad, &cached_word, (view.show_cached, cached_accent, if view.show_cached { INK } else { DIM }), (Action::BoardTab(CACHE_TOGGLE), "cached", 0), geom) + pad;
    if view.mode == 0 {
        let filter_label = view.program.map_or_else(|| say("All"), |p| std::borrow::Cow::Borrowed(PROGRAMS[p].1));
        let active = view.program.is_some();
        c.pill(x, band, pad, &filter_label, (active, active.then_some(RING), if active { INK } else { DIM }), (Action::BoardTab(PROG_FILTER), "filter", 0), geom);
    }

    let mut seen: Vec<usize> = Vec::new();
    for p in 0..PROGRAMS.len() {
        if p < 2 || view.columns.iter().flatten().any(|col| total_with_cache(&col.used[p]) > 0) {
            seen.push(p);
        }
    }

    // Legend row (separate from control strip so pills and counting status never collide)
    let legend_y = bottom + 0.35 * line;
    let mut lx = x0;
    if view.mode == 0 {
        for (t, name) in TIER_NAMES.iter().enumerate() {
            let muted = t == 3 && !view.show_cached;
            let sw = if muted { MUTED_SWATCH } else { tier_colour(t) };
            lx = c.swatch_label(lx, legend_y, h, sw, name, if muted { DIM } else { INK }, false) + 2.0 * pad;
        }
    } else {
        for p in &seen {
            lx = c.program(lx, legend_y, h, *p) + 2.0 * pad;
        }
        let muted = !view.show_cached;
        let sw = if muted { MUTED_SWATCH } else { tier_colour(3) };
        c.swatch_label(lx, legend_y, h, sw, "Cached read", if muted { DIM } else { INK }, false);
    }
    if let Some(percent) = view.counting {
        c.right(x1, legend_y, &say(&format!("Reading the records of the programs: {percent}%")), DIM);
    }

    let table = (seen.len() + 1) as f32 * line;
    let (said, high, low) = (legend_y + 1.15 * line, legend_y + 2.45 * line, y1 - table - 1.9 * line);
    if let Some(columns) = view.columns.as_ref().filter(|_| low - high > 2.0 * line) {
        let col_total = |col: &Column| -> u64 {
            if view.mode == 0 {
                let mut t = tier_totals(&col.used, view.program);
                if !view.show_cached {
                    t[3] = 0;
                }
                t.iter().fold(0u64, |a, b| a.saturating_add(*b))
            } else {
                col.used.iter().fold(0u64, |a, u| {
                    a.saturating_add(work(u)).saturating_add(if view.show_cached { cached_read(u) } else { 0 })
                })
            }
        };
        let most = top_of(columns.iter().map(col_total).max().unwrap_or(0));
        let left = x0 + c.controls.width(c.fs, "000M") + pad;
        for part in 0..=2 {
            let y = (low - (low - high) * part as f32 / 2.0).round();
            c.fill([left, y, x1, y + s.max(1.0).floor()], HAIR);
            c.right(left - pad * 0.7, y - h * 0.55, &short(most / 2 * part), DIM);
        }
        let (place, thick) = places(left, x1, columns.len(), s);
        let every = (c.controls.width(c.fs, "2026-12") * 1.25 / place).ceil().max(1.0) as usize;
        let mut told: Option<&Column> = None;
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
            let mut stack = |val: u64, fill_col: u32| {
                if val > 0 {
                    let tall = (val as f32 / most as f32 * (low - high)).max(1.5 * s);
                    let room = if y < low { PART * s } else { 0.0 };
                    if tall > room {
                        c.fill([at, (y - tall).round(), at + thick, (y - room).round()], fill_col);
                    }
                    y -= tall;
                }
            };
            if view.mode == 0 {
                let mut t = tier_totals(&col.used, view.program);
                if !view.show_cached {
                    t[3] = 0;
                }
                for (tier, val) in t.iter().enumerate() {
                    stack(*val, tier_colour(tier));
                }
            } else {
                for p in 0..PROGRAMS.len() {
                    stack(work(&col.used[p]), colour(p));
                }
                if view.show_cached {
                    let cached = col.used.iter().fold(0u64, |a, u| a.saturating_add(cached_read(u)));
                    stack(cached, tier_colour(3));
                }
            }
            if (columns.len() - 1 - i) % every == 0 {
                let w = c.controls.width(c.fs, &col.name);
                let ink = if c.over(&spot) { INK } else { DIM };
                c.text((from + (place - w) * 0.5).min(x1 - w).max(left - pad), low + 0.25 * line, x1 + pad, &col.name, ink);
            }
        }
        paint_said(c, view, &seen, told, [left, said, x1], h, pad);
    }
    paint_table(c, &view.sums, &seen, view.mode, view.program, [x0, y1 - table, x1], (line, h));
}

fn paint_said(c: &mut Canvas<'_>, view: &View, seen: &[usize], told: Option<&Column>, [left, said, x1]: [f32; 3], h: f32, pad: f32) {
    let Some(col) = told else {
        let msg = if view.mode == 0 {
            if view.show_cached {
                "Billing tiers: Output (write) / Cache write / Input (read) / Cached read"
            } else {
                "Billing tiers: Output (write) / Cache write / Input (read) (cached hidden)"
            }
        } else if view.show_cached {
            "By program: uncached work + cached read (teal)"
        } else {
            "By program: uncached work (cached hidden)"
        };
        c.text(left, said, x1, &say(msg), DIM);
        return;
    };
    let mut x = left + c.text(left, said, x1, &col.name, INK) + 2.0 * pad;
    if view.mode == 0 {
        if let Some(p) = view.program {
            let _own = lico_gui_primitives::lang::as_is();
            x += c.text(x, said, x1, PROGRAMS[p].1, DIM) + 2.0 * pad;
        }
        let tiers = tier_totals(&col.used, view.program);
        for (t, val) in tiers.iter().enumerate() {
            let ink = if t == 3 && !view.show_cached { DIM } else { INK };
            x = c.swatch_label(x, said, h, tier_colour(t), TIER_SHORT[t], ink, false) + pad * 0.8;
            x += c.text(x, said, x1, &short(*val), ink) + 2.0 * pad;
        }
    } else {
        for p in seen.iter().copied().filter(|p| work(&col.used[*p]) > 0) {
            x = c.program(x, said, h, p) + pad * 0.8;
            x += c.text(x, said, x1, &short(work(&col.used[p])), INK) + 2.0 * pad;
        }
        let cached = col.used.iter().fold(0u64, |a, u| a.saturating_add(cached_read(u)));
        if cached > 0 {
            let ink = if view.show_cached { INK } else { DIM };
            x = c.swatch_label(x, said, h, tier_colour(3), "Cached", ink, false) + pad * 0.8;
            c.text(x, said, x1, &short(cached), ink);
        }
    }
}

/// Summary table below the chart: `Today` and `Week` (billable work) plus this month's 4 API billing tiers.
fn paint_table(c: &mut Canvas<'_>, sums: &[Used; 3], seen: &[usize], mode_idx: usize, filter: Option<usize>, [x0, y, x1]: [f32; 3], (line, h): (f32, f32)) {
    let edge = |k: usize| x0 + (x1 - x0) * [0.32, 0.44, 0.58, 0.72, 0.86, 1.0][k];
    let middle = |row: usize| y + row as f32 * line + (line - h) * 0.5;
    for (k, word) in ["Today", "Week", "In (Read)", "Cache Wr", "Cached Rd", "Out (Write)"].iter().enumerate() {
        c.right(edge(k), middle(0), &say(word), DIM);
    }
    let cached_tint = tier_colour(3);
    for (row, p) in seen.iter().copied().enumerate() {
        let row_y = y + (row + 1) as f32 * line;
        if mode_idx == 0 && filter == Some(p) {
            c.fill([x0, row_y, x1, row_y + line], FILL);
        }
        let ty = middle(row + 1);
        c.fill([x0, row_y, x1, row_y + c.s.max(1.0).floor()], HAIR);
        c.program(x0, ty, h, p);
        c.right(edge(0), ty, &short(work(&sums[0][p])), INK);
        c.right(edge(1), ty, &short(work(&sums[1][p])), INK);
        let month = &sums[2][p];
        let in_read = uncached_read(month);
        let cw = cache_write(month);
        let cr = cached_read(month);
        let out = written(month);
        c.right(edge(2), ty, &short(in_read), if in_read > 0 { INK } else { DIM });
        c.right(edge(3), ty, if cw > 0 { short(cw) } else { "-".into() }.as_str(), if cw > 0 { INK } else { DIM });
        c.right(edge(4), ty, &short(cr), if cr > 0 { cached_tint } else { DIM });
        c.right(edge(5), ty, &short(out), if out > 0 { INK } else { DIM });
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/numbers_paint_tests.rs"]
mod tests;

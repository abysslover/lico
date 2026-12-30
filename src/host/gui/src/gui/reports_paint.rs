//! Integer pixel renderer for Dashboard Decision Analytics (`Decisions`) and Indexed Conversation
//! Reports (`Search`). Zero textures / zero image buffers, matching `numbers_paint.rs` for `< 50 MiB` RSS.

use cosmic_text::{Color, FontSystem, SwashCache};

use super::super::super::controls::{fill, Action, Controls, Dress};
use super::super::super::numbers_view::{grouped, short, PROGRAMS};
use super::super::super::reports_view::{
    exact_ms_local, folder_tail, short_secs_local, DecisionDrillView, DecisionSummaryView, ReportKind, ReportView, SearchView, BY_FILTER, DEC_BAR_BASE, DEC_BY, DEC_DETAILS, DEC_ITEM_BASE,
    DEC_NEXT, DEC_PERIOD, DEC_PERIODS, DEC_PREV, SEARCH_NEXT, SEARCH_PERIOD, SEARCH_PERIODS, SEARCH_PREV, SEARCH_WORDS, TALK_ITEM_BASE,
};
use super::super::super::theme::{mode, tone, Mode};
use super::super::super::BACKGROUND;
use super::login_cards::DIM;
use super::numbers_paint::{places, top_of};
use super::picker::{FILL, INK, LIT, RING};
use lico_gui_primitives::lang::{as_is, say};

const HAIR: u32 = 0xFF24_2C38;
const MANUAL_DARK: u32 = 0xFF00_A888;
const MANUAL_LIGHT: u32 = 0xFF00_9376;
const AUTO_DARK: u32 = 0xFFF6_BD58;
const AUTO_LIGHT: u32 = 0xFFC4_8B18;
const TALK_DARK: u32 = 0xFF33_8CED;
const TALK_LIGHT: u32 = 0xFF25_7DE0;
const AUTO_BG: u32 = 0xFF2A_2414;
const PART: f32 = 2.0;
const BIG: Dress = Dress { bold: true, italic: false, large: 140 };

fn manual_col() -> u32 {
    if mode() == Mode::Light { tone(MANUAL_LIGHT) } else { MANUAL_DARK }
}

fn auto_col() -> u32 {
    if mode() == Mode::Light { tone(AUTO_LIGHT) } else { AUTO_DARK }
}

fn talk_col() -> u32 {
    if mode() == Mode::Light { tone(TALK_LIGHT) } else { TALK_DARK }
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

    fn text(&mut self, x: f32, y: f32, end: f32, words: &str, ink: u32) -> f32 {
        self.controls.text(self.fs, self.swash, self.buf, self.size.0, self.size.1, x, y, end as i32, words, Color(ink))
    }

    fn raw_text(&mut self, x: f32, y: f32, end: f32, words: &str, ink: u32) -> f32 {
        let _own = as_is();
        self.text(x, y, end, words, ink)
    }

    fn right(&mut self, x: f32, y: f32, words: &str, ink: u32) {
        let w = self.controls.width(self.fs, words);
        self.text(x - w, y, x + 1.0, words, ink);
    }

    fn over(&self, r: &[f32; 4]) -> bool {
        self.mouse.0 >= r[0] && self.mouse.0 < r[2] && self.mouse.1 >= r[1] && self.mouse.1 < r[3]
    }

    fn pill(
        &mut self,
        x: f32,
        [top, bottom]: [f32; 2],
        h: f32,
        word: &str,
        active: bool,
        action_id: usize,
        geom: &mut Vec<(&'static str, usize, [f32; 4])>,
    ) -> f32 {
        let pad = (8.0 * self.s).round();
        let r = [x, top, x + self.controls.width(self.fs, word) + 2.0 * pad, bottom];
        let lit = active || self.over(&r);
        self.fill(r, if lit { LIT } else { FILL });
        if active {
            self.fill([r[0], r[3] - PART * self.s, r[2], r[3]], RING);
        }
        let ty = top + (bottom - top - h) * 0.5;
        self.text(r[0] + pad, ty, r[2], word, INK);
        self.controls.target(r, Action::BoardTab(action_id));
        geom.push(("report_btn", action_id, r));
        r[2]
    }

    fn swatch(&mut self, x: f32, y: f32, h: f32, col: u32, label: &str) -> f32 {
        let side = (9.0 * self.s).round();
        let lift = (h - side) * 0.5;
        self.fill([x, y + lift, x + side, y + lift + side], col);
        let from = x + side + 5.0 * self.s;
        from + self.text(from, y, self.size.0 as f32, label, DIM)
    }

    fn tile(&mut self, r: [f32; 4], h: f32, word: &str, number: &str, beside: &str) {
        let pad = (10.0 * self.s).round();
        self.fill(r, FILL);
        self.text(r[0] + pad, r[1] + pad * 0.5, r[2] - pad, word, DIM);
        let y = r[1] + pad * 0.5 + h * 1.1;
        self.controls.dressed(self.fs, self.swash, self.buf, self.size.0, self.size.1, r[0] + pad, y, r[2] as i32, number, BIG, Color(INK));
        if !beside.is_empty() {
            let w = self.controls.dressed_width(self.fs, number, BIG);
            self.text(r[0] + pad + w + pad * 0.7, y + h * 0.3, r[2] - pad * 0.5, beside, DIM);
        }
    }
}

pub(super) fn paint(c: &mut Canvas<'_>, view: &ReportView, rect: [f32; 4], (line, h): (f32, f32), geom: &mut Vec<(&'static str, usize, [f32; 4])>) {
    let s = c.s;
    c.fill([rect[0] - 3.0 * s, rect[1], c.size.0 as f32, rect[3]], BACKGROUND);
    match &view.kind {
        ReportKind::DecisionSummary(v) => paint_decision_summary(c, v, rect, (line, h), geom),
        ReportKind::DecisionDrill(v) => paint_decision_drill(c, v, rect, (line, h), geom),
        ReportKind::Search(v) => paint_search(c, v, rect, (line, h), geom),
    }
}

fn paint_decision_summary(c: &mut Canvas<'_>, view: &DecisionSummaryView, [x0, y0, x1, y1]: [f32; 4], (line, h): (f32, f32), geom: &mut Vec<(&'static str, usize, [f32; 4])>) {
    let s = c.s;
    let pad = (8.0 * s).round();

    // Row 1: Manual vs Automatic proportion bar + live resettable Auto badge
    let badge = super::super::super::reports_ui::Reports::auto_badge(view.auto_on, view.auto_since, view.auto_since_count);
    let badge_w = c.controls.width(c.fs, &badge) + 2.0 * pad;
    let badge_r = [(x1 - badge_w).max(x0), y0, x1, y0 + line * 1.15];
    c.fill(badge_r, if view.auto_on { AUTO_BG } else { FILL });
    let ty1 = badge_r[1] + (badge_r[3] - badge_r[1] - h) * 0.5;
    c.text(badge_r[0] + pad, ty1, badge_r[2], &badge, if view.auto_on { auto_col() } else { DIM });

    let summary_text = format!("Manual {} / Automatic {}", grouped(view.selected.manual), grouped(view.selected.automatic));
    let bar_x0 = x0;
    let bar_x1 = (badge_r[0] - pad * 1.5).max(bar_x0 + 40.0 * s);
    let text_w = c.controls.width(c.fs, &summary_text);
    c.text(bar_x0, ty1, bar_x1, &summary_text, INK);
    let track_x0 = bar_x0 + text_w + pad * 1.2;
    if bar_x1 - track_x0 > 48.0 * s {
        let track_y0 = y0 + (line * 1.15 - 8.0 * s) * 0.5;
        let track = [track_x0, track_y0, bar_x1, track_y0 + 8.0 * s];
        c.fill(track, FILL);
        let tot = view.selected.total();
        if tot > 0 {
            let split = track[0] + (track[2] - track[0]) * (view.selected.manual as f32 / tot as f32);
            if view.selected.manual > 0 {
                c.fill([track[0], track[1], split.round(), track[3]], manual_col());
            }
            if view.selected.automatic > 0 {
                c.fill([split.round(), track[1], track[2], track[3]], auto_col());
            }
        }
    }

    // Row 2: Period switcher (Daily | Weekly | Monthly | Total) + legend + Details button
    let top2 = y0 + line * 1.55;
    let bot2 = top2 + line * 1.2;
    let ty2 = top2 + (bot2 - top2 - h) * 0.5;
    let mut x = x0;
    for (i, (_, label)) in DEC_PERIOD.iter().enumerate() {
        x = c.pill(x, [top2, bot2], h, label, i == view.period, DEC_PERIODS + i, geom) + pad * 0.7;
    }
    x += pad * 0.6;
    x = c.swatch(x, ty2, h, manual_col(), "Manual") + pad;
    let _ = c.swatch(x, ty2, h, auto_col(), "Automatic");

    let det_w = c.controls.width(c.fs, "Details") + 2.0 * pad;
    let det_x = (x1 - det_w).max(x0);
    c.pill(det_x, [top2, bot2], h, "Details", false, DEC_DETAILS, geom);

    // Rows 3..9: Stacked Manual / Automatic bar chart + hover tooltip
    let said_y = bot2 + 0.3 * line;
    let high = bot2 + 1.45 * line;
    let low = (y1 - 1.35 * line).max(high + line);
    if low - high < 1.5 * line {
        return;
    }
    let cols = &view.columns;
    let most = top_of(cols.iter().map(|col| col.manual.saturating_add(col.automatic)).max().unwrap_or(0));
    let left = x0 + c.controls.width(c.fs, "0000") + pad;
    for part in 0..=2 {
        let y = (low - (low - high) * part as f32 / 2.0).round();
        c.fill([left, y, x1, y + s.max(1.0).floor()], HAIR);
        c.right(left - pad * 0.6, y - h * 0.55, &short(most / 2 * part), DIM);
    }
    let mut hovered: Option<&super::super::super::reports_view::DecisionCol> = None;
    if !cols.is_empty() {
        let (place, thick) = places(left, x1, cols.len(), s);
        let every = (c.controls.width(c.fs, "2026-12") * 1.25 / place).ceil().max(1.0) as usize;
        for (i, col) in cols.iter().enumerate() {
            let from = left + i as f32 * place;
            let spot = [from, high, from + place, low + 1.1 * line];
            if c.over(&spot) {
                c.fill([from, high, from + place, low], FILL);
                hovered = Some(col);
            }
            if i < 60 {
                c.controls.target(spot, Action::BoardTab(DEC_BAR_BASE + i));
                geom.push(("report_bar", i, spot));
            }
            let at = (from + (place - thick) * 0.5).round();
            let mut y = low;
            for (val, col_px) in [(col.manual, manual_col()), (col.automatic, auto_col())] {
                if val > 0 {
                    let tall = (val as f32 / most as f32 * (low - high)).max(2.0 * s);
                    let gap = if y < low { PART * s } else { 0.0 };
                    if tall > gap {
                        c.fill([at, (y - tall).round(), at + thick, (y - gap).round()], col_px);
                    }
                    y -= tall;
                }
            }
            if (cols.len() - 1 - i) % every == 0 {
                let w = c.controls.width(c.fs, &col.label);
                c.text((from + (place - w) * 0.5).min(x1 - w).max(left - pad), low + 0.15 * line, x1 + pad, &col.label, if c.over(&spot) { INK } else { DIM });
            }
        }
    }
    match hovered {
        Some(col) => {
            let tip = format!("{}   Manual {}   Automatic {}", col.bucket, grouped(col.manual), grouped(col.automatic));
            c.text(left, said_y, x1, &tip, INK);
        }
        None if view.loading => {
            c.text(left, said_y, x1, "Loading report...", DIM);
        }
        None => {
            c.text(left, said_y, x1, "Click a bar or Details to inspect decided cards", DIM);
        }
    }
}

fn paint_decision_drill(c: &mut Canvas<'_>, view: &DecisionDrillView, [x0, y0, x1, y1]: [f32; 4], (line, h): (f32, f32), geom: &mut Vec<(&'static str, usize, [f32; 4])>) {
    let s = c.s;
    let pad = (8.0 * s).round();
    let bot = y0 + line * 1.25;
    let ty = y0 + (bot - y0 - h) * 0.5;

    let mut x = c.pill(x0, [y0, bot], h, "< Summary", false, DEC_DETAILS, geom) + pad;
    let label = match &view.bucket {
        Some(b) => format!("Decisions - {b}"),
        None => format!("Decisions - {}", DEC_PERIOD[view.period.min(3)].1),
    };
    x += c.text(x, ty, x1, &label, INK) + pad * 1.2;
    for (i, (_, word)) in BY_FILTER.iter().enumerate() {
        x = c.pill(x, [y0, bot], h, word, i == view.by, DEC_BY + i, geom) + pad * 0.6;
    }
    let mut rx = x1;
    if view.has_more {
        let w = c.controls.width(c.fs, "Next >") + 2.0 * pad;
        rx -= w;
        c.pill(rx, [y0, bot], h, "Next >", false, DEC_NEXT, geom);
        rx -= pad * 0.6;
    }
    if view.offset > 0 {
        let w = c.controls.width(c.fs, "< Prev") + 2.0 * pad;
        rx -= w;
        c.pill(rx, [y0, bot], h, "< Prev", false, DEC_PREV, geom);
    }

    let mut y = bot + line * 0.5;
    if view.items.is_empty() {
        let msg = if view.loading { "Loading report..." } else { "No decisions in this period." };
        c.text(x0 + pad, y, x1, msg, DIM);
        return;
    }
    let row_h = line * 1.2;
    for (i, item) in view.items.iter().enumerate() {
        if i >= 100 || y + row_h > y1 {
            break;
        }
        let r = [x0, y, x1, y + row_h - 2.0 * s];
        c.fill(r, if c.over(&r) { LIT } else { FILL });
        c.controls.target(r, Action::BoardTab(DEC_ITEM_BASE + i));
        geom.push(("report_btn", DEC_ITEM_BASE + i, r));

        let rty = r[1] + (r[3] - r[1] - h) * 0.5;
        let dot = (7.0 * s).round();
        c.fill([r[0] + pad, rty + (h - dot) * 0.5, r[0] + pad + dot, rty + (h + dot) * 0.5], if item.is_auto() { auto_col() } else { manual_col() });

        let when = exact_ms_local(item.at);
        let proj = folder_tail(&item.project_dir);
        let kind = say(if item.is_auto() { "Automatic" } else { "Manual" });
        let right_text = format!("{kind}  {proj}  {when}");
        let rw = c.controls.width(c.fs, &right_text);
        let right_x = (r[2] - pad - rw).max(r[0] + 180.0 * s);
        c.raw_text(right_x, rty, r[2] - pad, &right_text, DIM);

        let left_text = format!("#{}  {}  [{}]", item.card, item.title, item.option.to_uppercase());
        c.raw_text(r[0] + pad + dot + pad * 0.7, rty, right_x - pad, &left_text, INK);
        y += row_h;
    }
}

fn paint_search(c: &mut Canvas<'_>, view: &SearchView, [x0, y0, x1, y1]: [f32; 4], (line, h): (f32, f32), geom: &mut Vec<(&'static str, usize, [f32; 4])>) {
    let s = c.s;
    let (pad, gap) = ((8.0 * s).round(), (10.0 * s).round());

    // 1. Summary tiles (4 boxes matching Usage)
    let wide = ((x1 - x0 - 3.0 * gap) / 4.0).floor();
    let tiles_end = y0 + 2.7 * line;
    let top_prov = PROGRAMS
        .iter()
        .enumerate()
        .filter(|(i, _)| view.by_provider[*i] > 0)
        .map(|(i, (_, name))| format!("{name} {}", view.by_provider[i]))
        .take(2)
        .collect::<Vec<_>>()
        .join(" / ");
    let tiles = [
        ("Indexed conversations", grouped(view.total_indexed), String::new()),
        ("In period", grouped(view.period_total), String::new()),
        ("Sayings", grouped(view.period_sayings), String::new()),
        ("Providers", grouped(view.by_provider.iter().sum()), top_prov),
    ];
    for (i, (word, num, beside)) in tiles.iter().enumerate() {
        let tx = x0 + i as f32 * (wide + gap);
        c.tile([tx, y0, tx + wide, tiles_end], h, word, num, beside);
    }

    // 2. Period switcher (Daily | Weekly | Monthly | All) + Search words bridge + pagination
    let top2 = tiles_end + 0.55 * line;
    let bot2 = top2 + 1.2 * line;
    let mut x = x0;
    for (i, (_, label)) in SEARCH_PERIOD.iter().enumerate() {
        x = c.pill(x, [top2, bot2], h, label, i == view.period, SEARCH_PERIODS + i, geom) + pad * 0.7;
    }
    let mut rx = x1;
    let sw_w = c.controls.width(c.fs, "Search words...") + 2.0 * pad;
    rx -= sw_w;
    c.pill(rx, [top2, bot2], h, "Search words...", false, SEARCH_WORDS, geom);
    if view.has_more {
        let w = c.controls.width(c.fs, "Next >") + 2.0 * pad;
        rx -= w + pad * 0.6;
        c.pill(rx, [top2, bot2], h, "Next >", false, SEARCH_NEXT, geom);
    }
    if view.offset > 0 {
        let w = c.controls.width(c.fs, "< Prev") + 2.0 * pad;
        rx -= w + pad * 0.6;
        c.pill(rx, [top2, bot2], h, "< Prev", false, SEARCH_PREV, geom);
    }

    // 3. Compact mini bar chart + top folders strip
    let chart_top = bot2 + 0.4 * line;
    let chart_bot = chart_top + 2.8 * line;
    if !view.columns.is_empty() && chart_bot < y1 - 3.0 * line {
        let most = top_of(view.columns.iter().map(|col| col.count).max().unwrap_or(0));
        let (place, thick) = places(x0, x1, view.columns.len(), s);
        for (i, col) in view.columns.iter().enumerate() {
            let from = x0 + i as f32 * place;
            let spot = [from, chart_top, from + place, chart_bot];
            if c.over(&spot) {
                c.fill(spot, FILL);
            }
            geom.push(("report_bar", i, spot));
            if col.count > 0 {
                let tall = (col.count as f32 / most as f32 * (chart_bot - chart_top)).max(2.0 * s);
                let at = (from + (place - thick) * 0.5).round();
                c.fill([at, (chart_bot - tall).round(), at + thick, chart_bot], talk_col());
            }
        }
        c.fill([x0, chart_bot, x1, chart_bot + s.max(1.0).floor()], HAIR);
    }

    let mut y = chart_bot + 0.35 * line;
    if !view.by_folder.is_empty() && y + line < y1 {
        let folders = view
            .by_folder
            .iter()
            .take(5)
            .map(|f| format!("{} ({})", folder_tail(&f.folder), f.count))
            .collect::<Vec<_>>()
            .join("   ");
        let label_w = c.text(x0, y, x1, "Top folders", DIM);
        c.raw_text(x0 + label_w + pad, y, x1, &folders, DIM);
        y += line * 1.15;
    }

    // 4. Clickable paginated indexed conversation list
    if view.items.is_empty() {
        let msg = if view.loading { "Loading report..." } else if !view.ready { "Search index is still building." } else { "No indexed conversations in this period." };
        c.text(x0 + pad, y, x1, msg, DIM);
        return;
    }
    let row_h = line * 1.15;
    for (i, it) in view.items.iter().enumerate() {
        if i >= 100 || y + row_h > y1 {
            break;
        }
        let r = [x0, y, x1, y + row_h - 2.0 * s];
        c.fill(r, if c.over(&r) { LIT } else { FILL });
        c.controls.target(r, Action::BoardTab(TALK_ITEM_BASE + i));
        geom.push(("report_btn", TALK_ITEM_BASE + i, r));

        let rty = r[1] + (r[3] - r[1] - h) * 0.5;
        let when = short_secs_local(it.at);
        let folder = folder_tail(&it.folder);
        let meta = format!("{}  {}  {folder}  {when}", it.provider, it.sayings);
        let mw = c.controls.width(c.fs, &meta);
        let mx = (r[2] - pad - mw).max(r[0] + 160.0 * s);
        c.raw_text(mx, rty, r[2] - pad, &meta, DIM);
        c.raw_text(r[0] + pad, rty, mx - pad, &it.title, if it.gone { DIM } else { INK });
        y += row_h;
    }
}

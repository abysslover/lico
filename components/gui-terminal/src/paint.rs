//! Software pixel painting, header/status/strip formatting, and UI state JSON serialization for terminal tabs.

use cosmic_text::{Color, FontSystem, SwashCache};
use lico_gui_primitives::controls;
use lico_gui_primitives::icons::Icon;
use serde_json::{json, Value};

use super::screen::{self, Sel};
use super::view::{active, shown_tab, TermHost, TermState};

/// The header line of the terminal view.
pub fn header(host: &impl TermHost) -> Option<String> {
    let t = shown_tab(host)?;
    let title = if t.screen.title.is_empty() { t.title.as_str() } else { t.screen.title.as_str() };
    let place = screen::ssh_place(t.ssh_host.as_deref(), &t.cwd);
    Some(host.with_pane_cue(screen::header(title, &place), &t.id))
}

/// The one row under the grid.
pub fn status_row(host: &impl TermHost) -> String {
    shown_tab(host).map_or_else(String::new, |t| screen::status_row(t.scroll, host.preedit()))
}

/// The items of the hint line of the window while a terminal is shown (the window's own Ctrl+N and Ctrl+A are the shell's here).
pub fn hint_items() -> Vec<&'static str> {
    vec!["Terminal: your keys go to the shell", "Ctrl+Shift+C copy", "Ctrl+Shift+V paste", "Ctrl+Tab next session", "Ctrl+Shift+W close"]
}

/// The agent the host last named for the tab `id` (its list's row, then each watch of it), if any. A tab that is not shown is not watched, so it keeps the word it had.
pub fn tab_agent(term: &TermState, id: &str) -> Option<&'static str> {
    term.tabs.iter().find(|t| t.id == id)?.screen.agent
}

/// The picture of the tab `id` (`M29-P22`): the one of the agent that runs in it (`M23-P04a`), else the one of a terminal.
pub fn tab_picture(term: &TermState, id: &str) -> Icon {
    tab_agent(term, id).and_then(Icon::of_agent).unwrap_or(Icon::Terminal)
}

/// The tabs of the strip: the id, the caption, whether it is the one shown, and its picture.
pub fn strip(host: &impl TermHost) -> Vec<(String, String, bool, Icon)> {
    let term = host.term();
    tab_entries(host).into_iter().map(|(id, caption, shown)| { let picture = tab_picture(term, &id); (id, caption, shown, picture) }).collect()
}

/// The tabs of the row: the id, the caption, whether it is the one shown.
pub fn tab_entries(host: &impl TermHost) -> Vec<(String, String, bool)> {
    let term = host.term();
    let shown = active(host).then(|| term.active.clone()).flatten();
    term.tabs
        .iter()
        .map(|t| {
            let title = if t.screen.title.is_empty() { t.title.as_str() } else { t.screen.title.as_str() };
            (t.id.clone(), screen::caption(title, &screen::ssh_caption_place(t.ssh_host.as_deref(), &t.cwd), &t.id), shown.as_deref() == Some(t.id.as_str()))
        })
        .collect()
}

/// Places the grid (from `x`, the header's bottom to the bottom row's top) and paints the shown tab's screen in it: the grounds, the selection, the text a piece at its own cell, the
/// lines, and the cursor as a block with its character in the ground's colour.
#[allow(clippy::too_many_arguments)]
pub fn paint(
    term: &mut TermState,
    fs: &mut FontSystem,
    swash: &mut SwashCache,
    buf: &mut [u32],
    width: usize,
    height: usize,
    place: (f32, f32, f32),
    scale: f32,
    font_px: f32,
    cell_h: f32,
) {
    let s = scale.max(1.0);
    let (x0, top, bottom) = place;
    let rect = [x0, top, width as f32 - 4.0 * s, bottom.max(top)];
    term.rect = [x0 as i32, top as i32, (rect[2] - rect[0]) as i32, (rect[3] - rect[1]) as i32];
    controls::fill(buf, width, height, rect, screen::DEFAULT_BG);
    let _own = lico_gui_primitives::lang::as_is(); // what a program writes in its terminal is not a word of the window
    term.labels.begin(s, font_px);
    let cell_w = (term.labels.width(fs, &"M".repeat(16)) / 16.0).max(1.0); // the font's own advance, so that the columns are the font's
    term.cell = (cell_w, cell_h);
    term.grid = screen::grid_of(rect[2] - rect[0], rect[3] - rect[1] + 0.5, cell_w, cell_h);
    let grid = term.grid;
    let (sel, labels, first_pixel) = (term.sel, &mut term.labels, &mut term.first_pixel);
    let Some(t) = term.active.as_ref().and_then(|id| term.tabs.iter_mut().find(|t| &t.id == id)) else { return };
    t.painted += 1;
    *first_pixel = buf.get(top.max(0.0) as usize * width + x0.max(0.0) as usize).copied().unwrap_or(0);
    let sc = &t.screen;
    let ink = |rgb: u32| Color::rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
    let (cols, rows) = (usize::from(grid.0), usize::from(grid.1));
    let clip = (x0 + cols as f32 * cell_w) as i32;
    let x_of = |col: usize| x0 + col as f32 * cell_w;
    for (r, runs) in sc.lines.iter().enumerate().take(rows) {
        let y = top + r as f32 * cell_h;
        let spans = screen::spans(runs, cols);
        for sp in &spans {
            let lk = screen::look(runs[sp.run].fg, runs[sp.run].bg, runs[sp.run].attrs);
            if lk.paint_bg {
                controls::fill(buf, width, height, [x_of(sp.col), y, x_of(sp.col + sp.cols), y + cell_h], lk.bg);
            }
        }
        if let Some((a, b)) = sel.and_then(|sl| sl.span_on(sc.top + r, sc.cols.min(grid.0))) {
            controls::fill(buf, width, height, [x_of(usize::from(a)), y, x_of(usize::from(b) + 1), y + cell_h], screen::SELECTION_BG);
        }
        for p in screen::pieces(runs, cols) {
            let lk = screen::look(runs[p.run].fg, runs[p.run].bg, runs[p.run].attrs);
            labels.text(fs, swash, buf, width, height, x_of(p.col), y, clip, &p.text, ink(lk.fg));
        }
        for sp in &spans {
            let lk = screen::look(runs[sp.run].fg, runs[sp.run].bg, runs[sp.run].attrs);
            let thick = s.round().max(1.0);
            if lk.underline {
                controls::fill(buf, width, height, [x_of(sp.col), y + cell_h - thick - 1.0, x_of(sp.col + sp.cols), y + cell_h - 1.0], lk.fg);
            }
            if lk.strike {
                controls::fill(buf, width, height, [x_of(sp.col), y + cell_h * 0.5, x_of(sp.col + sp.cols), y + cell_h * 0.5 + thick], lk.fg);
            }
        }
    }
    if let Some((cr, cc)) = sc.cursor.filter(|_| sc.modes.cursor_visible && t.scroll == 0) {
        let (cr, cc) = (usize::from(cr), usize::from(cc));
        if cr < rows && cc < cols {
            let y = top + cr as f32 * cell_h;
            let under = sc.lines.get(cr).and_then(|l| screen::char_at(l, cc));
            let w = under.map_or(1, |(_, w)| w);
            controls::fill(buf, width, height, [x_of(cc), y, x_of(cc + w), y + cell_h], screen::DEFAULT_FG);
            if let Some((c, _)) = under.filter(|(c, _)| *c != ' ') {
                labels.text(fs, swash, buf, width, height, x_of(cc), y, clip, &c.to_string(), ink(screen::DEFAULT_BG));
            }
        }
    }
}

/// For the `ui` command on standard input: what a test reads.
pub fn to_json(host: &impl TermHost) -> Value {
    let t = host.term();
    let shown = shown_tab(host);
    let tabs: Vec<Value> = t.tabs.iter().map(|x| {
        let mut row = json!({
            "rect": t.tab_geom.iter().find(|g| g.0 == x.id).map(|g| g.1), "close_rect": t.tab_geom.iter().find(|g| g.0 == x.id).map(|g| g.2),
            "agent": x.screen.agent, "picture": tab_picture(t, &x.id).name(), "picture_rect": t.tab_geom.iter().find(|g| g.0 == x.id).and_then(|g| g.3),
            "id": x.id, "cwd": x.cwd, "caption": screen::caption(if x.screen.title.is_empty() { &x.title } else { &x.screen.title }, &screen::ssh_caption_place(x.ssh_host.as_deref(), &x.cwd), &x.id), "seq": x.seq, "gen": x.gen, "watching": x.watching,
            "scroll": x.scroll, "size": [x.size.0, x.size.1], "cols": x.screen.cols, "rows": x.screen.rows, "title": x.screen.title, "running": x.screen.running, "exit": x.screen.exit,
            "cursor": x.screen.cursor.map(|(r, c)| json!([r, c])), "top": x.screen.top, "total": x.screen.total, "painted": x.painted,
            "modes": {"app_cursor": x.screen.modes.app_cursor, "bracketed_paste": x.screen.modes.bracketed_paste, "alt_screen": x.screen.modes.alt_screen},
        });
        row["ssh_host"] = json!(x.ssh_host);
        row
    }).collect();
    json!({
        "active": t.active, "shown": active(host), "rect": t.rect, "grid": [t.grid.0, t.grid.1], "cell": [t.cell.0, t.cell.1], "listed": t.listed,
        "header": header(host), "status": shown.map(|_| status_row(host)), "queued": t.queue.len(), "inflight": t.input_inflight,
        "selection": t.sel.map(|s| json!({"anchor": [s.anchor.0, s.anchor.1], "focus": [s.focus.0, s.focus.1], "point": s.is_point()})), "dragging": t.dragging, "first_pixel": t.first_pixel,
        "lines": shown.map(|x| x.screen.plain_lines()),
        "tabs": tabs,
    })
}

/// The request for the text of a selection: its ends in the order of the text (a drag from the right to the left has its focus first).
pub fn text_request(tab: &str, sel: Sel) -> Value {
    let (a, b) = sel.ordered();
    json!({"op": "terminal.text", "tab": tab, "from": [a.0, a.1], "to": [b.0, b.1]})
}

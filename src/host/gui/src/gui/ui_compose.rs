//! The composing of one frame of the main view (moved out of `ui.rs` by M28-P07g so that it is under 800 lines): layout, the scroll step of `scroll.rs`, the painting.

use super::pixels::{keep_rows, line_extent, Lines, Mode};
use super::filelink::filetitle;
use super::*;
use lico_gui_primitives::lang;

impl App {
    /// Composes the window into `buf` (`age` as softbuffer says it: 1 when the buffer still holds the last presented frame) and says when the layout
    /// was done and the painting; none when nothing could be drawn. The scroll step (see scroll.rs) lives here.
    pub(crate) fn compose(&mut self, buf: &mut [u32], width: usize, height: usize, age: u8) -> Option<(Instant, Instant)> {
        let mut buf = buf; let _theme = super::super::theme::scoped(self.ui.theme.mode()); let _look = lico_gui_primitives::look::scoped(&self.ui.look.colors); let _language = lang::scoped(self.ui.language); // M24-P11d: every colour of this frame goes through the theme
        self.workspace_follow(); // M29-P19: the strip is the one of the folder the left side shows now
        if self.page_active() {
            self.ui.composed = None; // the page is painted over the frame: every frame is a full repaint
        }
        let s = self.ui.scale.max(1.0);
        let list_w = self.effective_list_w(s);
        let (fp, line_h) = (self.font_px(), self.line_h());
        let lh = line_h * s;
        let (menu_h, bar_h) = toolbar::bar_heights(self.ui.menu, s, line_h);
        let real_entries = self.ui.real_screen.clone();
        let top = bar_h + super::super::realbar::height_px_with(&real_entries, s, line_h);
        let tab_h = tabs::height_px(self.tabs_shown(), s, line_h);
        let chat_top = top + tab_h + statusline::edge(self.ui.menu, s); // M24-P11f: the conversation starts under the rule and the margin that follow the tabs
        let (side_top, list_top) = self.left_column_tops(top, s);
        let main_w = width.saturating_sub(list_w); let room_w = self.call_column_w(main_w, s); let (chat_l, main_w) = (list_w + room_w, main_w - room_w); // (`M33-P15`: the column of the Call tab stands before the messages)
        let (gutter, col_px) = self.times_gutter(main_w, s); // M24-P11b: the room at the right for the time of each block of a session
        self.refresh_list();
        // what the main area says: the target beside the input, an approval modal if pending, the transcript window, the draft
        let text_w = main_w.saturating_sub((4 + 4) * s as usize + gutter); // the text starts 4 logical pixels right of the list and keeps 4 from the window edge
        let cols = (text_w as f32 / (self.char_w() * s)).max(10.0) as usize;
        let area_rows = ((height as f32 - chat_top) / lh) as usize;
        let mut pv = self.prompt_view(cols, area_rows); // the input box and the line under it, or the one line of a panel
        if pv.caret.is_none() && self.ui.panel.is_none() {
            pv.rows.iter_mut().filter(|row| !row.starts_with("> ")).for_each(|row| *row = lang::say(row).into_owned()); // (a row of the window's: what the keys do, why nothing can be typed)
        }
        pv.note = pv.note.map(|note| lang::say(&note).into_owned());
        let n_prompt = pv.rows.len() + pv.note.is_some() as usize;
        if self.ui.panel.is_some() { (self.ui.panel_rows, self.ui.panel_cols) = (area_rows.saturating_sub(4 + n_prompt), cols); self.files_fit(); }
        let (panel_view, over_chat) = (self.full_panel_view(), self.over_chat());
        let show_telem = self.show_telemetry_bar(); let has_header = !self.status_at_bottom(panel_view.is_some()); // M24-P11f: the status of a conversation stands in the strip at the bottom, not in a line at its top
        let header = panel_view.as_ref().map_or_else(|| self.header_text(), |v| self.panel_header(v.0.clone()));
        let header = if panel_view.is_none() && self.terminal_active() { self.terminal_header_row(&header, cols) } else { header };
        let menu_open = self.ui.menu_open;
        let sb_mode = self.sidebar_shown();
        let overlay_menu = menu_open.is_some() || self.hover_tip_shown() || self.files_host_popup_open() || self.lang_box_open() || self.ui.limits.is_open() || self.sidebar_host_popup_open() || self.sidebar_bookmarks_popup_open() || self.active_call_open() || self.mention_popup_shown() || self.helpers_open() || self.tasks_open() || self.ui.sandbox.is_some() || self.ui.chatmenu.is_some() || self.ui.sidebar.dirmenu.is_some() || self.ui.sidebar.llm.is_some();
        let menu_sel = self.ui.menu_sel;
        let menu_entries = menu_open.map(|m| self.menu_rows(m)).unwrap_or_default();
        let tool_entries = if self.ui.menu { self.toolbar_entries() } else { Vec::new() };
        let list_items = self.ui.list_items.clone();
        let total = memrow::total(&self.ui.rows, &self.ui.mem);
        let session_sel = self.session.clone();
        let bar = if panel_view.is_some() { None } else { self.modal_approval_row().and_then(|r| r.approvals.first().map(|(id, prompt)| format!("approval {id}: {prompt}"))) };
        let search_bar = if self.ui.panel.is_some() { None } else { self.search_bar_line() };
        self.ui.header = header.clone();
        self.ui.bar = bar.clone();
        let status = self.status_line(panel_view.is_some());
        let rows_avail = area_rows.saturating_sub(3 + has_header as usize + search_bar.is_some() as usize + status.is_some() as usize + show_telem as usize + n_prompt - 1).saturating_sub(1); // one more row than before: the path bar
        let status_said = status.as_deref().map(lang::say);
        self.ui.fill = (rows_avail, cols);
        let is_tx = panel_view.is_none(); let (link_ctx, marks) = (self.file_link_ctx(panel_view.is_some()), self.call_marks());
        let covered_preview_rows = self.covered_preview_rows();
        let preview_toolbar = self.preview_toolbar_row();
        let ed_hover_active = self.ui.panel.is_none() && self.ui.chatmenu.is_none() && self.ui.menu_open.is_none() && !self.page_active();
        let session_images_dir = ed_hover_active.then(|| self.session_images_dir()).flatten();
        let browser_rows = if panel_view.is_none() && self.page_active() { Some(rows_avail) } else { None }; let on_bar = self.browser_active(); // (the browser view has its bar at the top: M22-P05a)
        let (lines, raw_end): (Vec<(usize, i64, String, u16)>, usize) = match &panel_view {
            Some((_, body)) => {
                let v: Vec<_> = self.panel_said(body).into_iter().enumerate().map(|(i, l)| (i, i as i64, l, 0u16)).collect();
                let n = v.len();
                (v, n)
            }
            None if browser_rows.is_some() => {
                // the page is painted over these rows: empty lines keep the address row at the bottom
                let n = browser_rows.unwrap_or(0);
                ((0..n).map(|i| (i, i as i64, " ".to_string(), 0u16)).collect(), n) // a space: an empty line would have no height
            }
            None => {
                let total_raw = self.view.as_ref().map_or(0, |v| v.lines.len());
                let re = total_raw.saturating_sub(self.ui.scroll.min(total_raw));
                (self.shown_above(re), re)
            }
        };
        let titled = self.titled(lang::say(&header)).into_owned();
        let voice_prompt = self.ui.panel.is_none()
            && !self.ed.text().is_empty()
            && self.ui.voice.has_draft(&self.prompt_target_id());
        let search_terms: Vec<String> = if is_tx && self.ui.search.open && !self.ui.search.query.is_empty() {
            search::highlight_terms(&self.ui.search.query, false)
        } else if is_tx && self.ui.words.lit_session.as_deref() == Some(session_sel.as_str()) {
            self.words_highlight_terms()
        } else if !is_tx && self.words_tab_active() {
            self.words_highlight_terms()
        } else {
            Vec::new()
        };
        let shorten_titles = is_tx && browser_rows.is_none() && link_ctx.as_ref().is_some_and(|ctx| !ctx.elsewhere);
        let tx_whole_map: HashMap<usize, String> = if is_tx && browser_rows.is_none() && !lines.is_empty() {
            let needed: std::collections::HashSet<usize> = lines.iter().map(|e| e.0).collect();
            self.whole_transcript_lines(raw_end)
                .into_iter()
                .filter(|e| needed.contains(&e.0))
                .map(|(raw, _, text, role)| {
                    let shown = if shorten_titles && role & super::super::transcript::STYLE_MASK == super::super::transcript::STYLE_AGENT && role & super::super::transcript::ROLE_BLOCK_FOLDED == 0 {
                        filetitle::shown(&text).map(|(s, _)| s).unwrap_or(text)
                    } else {
                        text
                    };
                    (raw, shown)
                })
                .collect()
        } else {
            HashMap::new()
        };
        let fs = self.font_system.as_mut()?;
        let (mut first, mut end, mut used) = if is_tx { (lines.len(), lines.len(), 0) } else { (0, 0, 0) };
        if is_tx {
            while first > 0 {
                let rows = (display_cols(&lines[first - 1].2).max(1) + cols - 1) / cols;
                if used + rows > rows_avail { break; }
                (used, first) = (used + rows, first - 1);
            }
        } else {
            while end < lines.len() {
                let rows = (display_cols(&lines[end].2).max(1) + cols - 1) / cols;
                if used + rows > rows_avail { break; }
                (used, end) = (used + rows, end + 1);
            }
        }
        self.ui.unfilled = is_tx && first == 0 && used < rows_avail;
        let mut text = if on_bar { " ".to_string() } else if has_header { titled } else { String::new() }; // the bar is painted over the first line
        if let Some(sb) = &search_bar {
            if has_header { text.push('\n'); }
            text.push_str(&lang::say(&clean(sb)));
        }
        let base = has_header as usize + search_bar.is_some() as usize; let top_lines = base > 0; // the header, then the search bar: the lines in front of the transcript's
        // Shaping a mixed-script line is what a frame costs (about 37 of its 39 ms), so a line whose text and style are unchanged keeps its
        // shaped layout: the buffer's lines are taken apart and put back by (style_tag, text), and only new text is shaped.
        let written = self.view.as_ref().filter(|_| is_tx && link_ctx.as_ref().is_some_and(|ctx| !ctx.elsewhere)).map(|v| &v.lines);
        let titles = filetitle::on_screen(&lines, first..end, |raw| written?.get(raw).map(|line| line.1.as_str()));
        let prompt_tokens: Vec<Vec<std::ops::Range<usize>>> = if self.ui.panel.is_none() {
            (0..pv.rows.len()).map(|i| self.ed.prompt_token_spans(i, &self.preedit)).collect()
        } else {
            Vec::new()
        };
        const SEARCH_HIT_TAG: u8 = 249;
        const PROMPT_TOKEN_TAG: u8 = 250;
        const PROMPT_VOICE_TAG: u8 = 251;
        let mut prev_styles = std::mem::take(&mut self.ui.line_styles);
        let faces = &mut self.ui.faces;
        let mut build = |first: usize, end: usize, blank: usize, text: &mut String, buffer: &mut Buffer, fs: &mut FontSystem| {
            let mut pool: HashMap<(u8, String), Vec<BufferLine>> = HashMap::new();
            for (idx, line) in std::mem::take(&mut buffer.lines).into_iter().enumerate() {
                let tag = prev_styles.get(idx).copied().unwrap_or(0);
                if tag != SEARCH_HIT_TAG {
                    pool.entry((tag, line.text().to_string())).or_default().push(line);
                }
            }
            let plain = |s| (0u8, 0u16, s, None, None, false);
            let mut wanted: Vec<(u8, u16, &str, Option<&Vec<filetitle::Title>>, Option<&[std::ops::Range<usize>]>, bool)> = if top_lines { text.split('\n').map(plain).collect() } else { Vec::new() };
            wanted.extend(lines[first..end].iter().enumerate().map(|(n, l)| {
                if covered_preview_rows.is_some_and(|stop| l.0 == 0 || (preview_toolbar && l.0 == 1) || (l.0 >= 2 && l.0 < stop)) {
                    return (0u8, 0u16, " ", None, None, false);
                }
                let titles = titles.get(&(first + n));
                let tag = if is_tx { 1 + (l.3 & super::super::transcript::STYLE_MASK) as u8 + titles.map_or(0, |_| filetitle::TAG) + super::super::transcript::whose(l.3) } else { 0 };
                (tag, l.3, l.2.as_str(), titles, None, true)
            }));
            wanted.extend(std::iter::repeat_n(plain(" "), blank)); // (a space: an empty line would have no height)
            wanted.extend(status_said.as_deref().map(plain));
            for (row_i, row_text) in pv.rows.iter().enumerate() {
                let spans = prompt_tokens.get(row_i).filter(|s| !s.is_empty()).map(Vec::as_slice);
                let (tag, role) = if voice_prompt {
                    (PROMPT_VOICE_TAG, super::super::transcript::STYLE_VOICE | super::super::transcript::ROLE_VOICE_BG)
                } else if spans.is_some() {
                    (PROMPT_TOKEN_TAG, 0)
                } else {
                    (0, 0)
                };
                wanted.push((tag, role, row_text.as_str(), None, spans, false));
            }
            if let Some(note) = &pv.note {
                wanted.push(plain(note.as_str()));
            }
            prev_styles.clear();
            prev_styles.reserve(wanted.len());
            for (tag, role, line_text, titles, token_spans, is_body) in wanted {
                let hl = if is_body && !search_terms.is_empty() { search::match_ranges(line_text, &search_terms) } else { Vec::new() };
                let eff_tag = if !hl.is_empty() { SEARCH_HIT_TAG } else { tag };
                prev_styles.push(eff_tag);
                let kept = if eff_tag == SEARCH_HIT_TAG { None } else { pool.get_mut(&(eff_tag, line_text.to_string())).and_then(Vec::pop) };
                let kept = kept.or_else(|| buffer.lines.last().filter(|l| eff_tag == 0 && line_text == " " && l.text() == " ").cloned()); // (the blank rows are one line, many times)
                let line = kept.unwrap_or_else(|| {
                    let tx_line = tag > 0 && tag != PROMPT_TOKEN_TAG && tag != PROMPT_VOICE_TAG;
                    let written = if tx_line { lico_gui_transcript::marks::written(line_text, role) } else { line_text.into() };
                    let attrs = faces.line(fs, &written);
                    let attrs = if tx_line || tag == PROMPT_VOICE_TAG { super::super::transcript::tint_role(attrs, &written, role) } else { attrs };
                    let attrs = if let Some(titles) = titles { filetitle::tint(attrs, titles) } else { attrs };
                    let attrs = if let Some(spans) = token_spans {
                        lico_gui_editor::tokens::tint_ranges(attrs, spans)
                    } else if tx_line && line_text.contains("[image_") {
                        lico_gui_editor::tokens::tint(attrs, line_text)
                    } else {
                        attrs
                    };
                    let attrs = if !hl.is_empty() { search::tint_match_ranges(attrs, &hl, search::KEYWORD_INK) } else { attrs };
                    BufferLine::new(line_text, LineEnding::None, attrs, Shaping::Advanced)
                });
                buffer.lines.push(line);
            }
            buffer.set_scroll(Scroll::default());
            buffer.set_size(Some(text_w as f32), Some(height as f32 - chat_top));
            buffer.shape_until_scroll(fs, true);
            // lines put in by hand are not all laid out by the call above (new lines in front of a reused one stayed unshaped and
            // the whole text vanished): every line of the screenful is laid out here
            for i in 0..buffer.lines.len() {
                buffer.line_layout(fs, i);
            }
        };
        let view = self.view.get_or_insert_with(|| {
            // no session selected yet: a text buffer still carries the header and the draft
            let buffer = Buffer::new(fs, Metrics::new(fp * s, lh));
            super::super::View { lines: Default::default(), surface: None, buffer, swash: SwashCache::new(), session_rgb: 0xFF00_0000, seq_rgb: 0xFF00_0000 }
        });
        // The box to write in stands at the bottom however little was said (`M31-P07n`): blank rows between the last line and the box take the room that is left.
        let full = rows_avail + base + n_prompt + status.is_some() as usize;
        let guess = if is_tx { rows_avail.saturating_sub(used) } else { 0 };
        let mut blank = if self.ui.chat_bar.blank.0 == guess { self.ui.chat_bar.blank.1 } else { guess }; // (what the same guess came to in the frame before: an unchanged frame is built once)
        build(first, end, blank, &mut text, &mut view.buffer, fs);
        // the estimate of wrapped rows can be off: the blank rows give or take the difference, and when none is left the trailing (panel) or oldest (transcript) line is dropped
        for _ in 0..8 {
            let runs = view.buffer.layout_runs().count();
            if runs < full && is_tx {
                blank += full - runs;
            } else if runs > full && blank > 0 {
                blank = blank.saturating_sub(runs - full);
            } else if runs <= full || first >= end {
                break;
            } else if is_tx {
                first += 1;
            } else {
                end -= 1;
            }
            build(first, end, blank, &mut text, &mut view.buffer, fs);
        }
        self.ui.line_styles = prev_styles;
        self.ui.links.titles = titles.into_iter().filter(|(at, _)| (first..end).contains(at)).map(|(at, titles)| (base + at - first, titles)).collect();
        self.ui.chat_bar.laid = (first, end, lines.len());
        self.ui.chat_bar.blank = (guess, blank);
        self.ui.window_span = (lines.get(first).map_or(raw_end, |l| l.0), if is_tx { raw_end } else { end });
        let laid_out = Instant::now();
        // click boxes of the lines on screen, from the layout that was just made
        self.ui.hit_lines.clear();
        let mut search_y: Option<(f32, f32)> = None;
        for run in view.buffer.layout_runs() {
            if search_bar.is_some() && run.line_i == base - 1 {
                let (y0, y1) = (run.line_top + chat_top, run.line_top + run.line_height + chat_top);
                search_y = Some(search_y.map_or((y0, y1), |(a, _)| (a, y1)));
            }
            if run.line_i >= base && first + (run.line_i - base) < end {
                let entry = &lines[first + (run.line_i - base)];
                let (raw_idx, role) = (entry.0, entry.3);
                match self.ui.hit_lines.last_mut() {
                    Some(last) if last.2 == raw_idx => last.1 = run.line_top + run.line_height + chat_top,
                    _ => self.ui.hit_lines.push((run.line_top + chat_top, run.line_top + run.line_height + chat_top, raw_idx, role)),
                }
            }
        }
        // the scroll step: what the frame is made of, and whether the last one can be kept in part
        let (ox, oy) = (chat_l as i32 + (4.0 * s) as i32, chat_top as i32); self.ui.links.marks = marks; self.ui.links.frame(link_ctx, (ox as f32, oy as f32), &view.buffer, &self.ui.hit_lines, self.ui.mouse);
        self.ui.tx_shorten = shorten_titles;
        if is_tx && browser_rows.is_none() {
            let bases = super::super::tx_sel::piece_bases(&lines, first..end, |raw, _, _| tx_whole_map.get(&raw).map(String::as_str));
            let geom = super::super::tx_sel::TxLayoutGeom { first, end, base, ox: ox as f32, oy: oy as f32, text_w: text_w as f32 };
            self.ui.tx_rows = super::super::tx_sel::build_rows(&view.buffer, &lines, geom, &bases);
            self.ui.tx_text_x = (ox as f32, ox as f32 + text_w as f32);
        } else {
            self.ui.tx_rows.clear();
            self.ui.tx_text_x = (0.0, 0.0);
        }
        let line_count = view.buffer.lines.len();
        self.ed.place(&view.buffer, (if on_bar { usize::MAX } else { line_count - n_prompt }, pv.rows.len(), pv.caret), [ox as f32, oy as f32, text_w as f32, s]);
        self.ui.peek.sync_editor_hover(ed_hover_active, &self.ed, session_images_dir.as_deref(), self.ui.mouse);
        let mut recs: Vec<LineRec> = (0..line_count)
            .map(|i| {
                let (key, role) = if i + n_prompt >= line_count {
                    (scroll::Key::Prompt, 0)
                } else if i + n_prompt + (status.is_some() as usize) + blank >= line_count {
                    (scroll::Key::Status, 0) // (and the blank rows above it)
                } else if i >= base && first + (i - base) < end {
                    let entry = &lines[first + (i - base)];
                    (scroll::Key::Transcript(entry.1), entry.3)
                } else {
                    (scroll::Key::Header, 0)
                };
                LineRec { key, role, text: view.buffer.lines[i].text().to_string(), top: 0.0, bottom: 0.0, rows: 0, ext: Extent::EMPTY }
            })
            .collect();
        for run in view.buffer.layout_runs() {
            let rec = &mut recs[run.line_i];
            if rec.rows == 0 {
                rec.top = run.line_top + oy as f32;
            }
            rec.bottom = run.line_top + run.line_height + oy as f32;
            rec.rows += 1;
        }
        if let Some(last) = self.ui.composed.as_ref().filter(|_| recs.first().is_some_and(|r| r.key == scroll::Key::Header)) {
            // the header's rows are needed to say which rows may be kept; it is the one line that is measured before the others are drawn
            recs[0].ext = match last.lines.first() {
                Some(l) if l.key == scroll::Key::Header && l.text == recs[0].text => l.ext,
                _ => line_extent(&mut view.buffer, fs, &mut view.swash, 0, ox, oy),
            };
        }
        let last_row_y = height as f32 - lh; // `M22-P04`: the hint line is the last row, the path bar the one above it (`hint_y_f`), the telemetry strip above that
        let hint_y_f = last_row_y - lh;
        let telem_y_f = hint_y_f - lh;
        self.ui.tx_bounds = (chat_top, if show_telem { telem_y_f } else { hint_y_f });
        let hint_row = (if show_telem { telem_y_f } else { hint_y_f }) as i32;
        let mut frame = Composed {
            width,
            height,
            scale: s,
            fonts: self.ui.fonts_gen,
            list_w,
            top: oy,
            hint_y: hint_row,
            corner: if self.ui.markers { 16 } else { 0 },
            overlay: Overlay {
                menu: overlay_menu,
                selection: self.ui.sel.is_some() || self.ui.tx_sel.is_some_and(|r| !r.is_empty()) || !self.ed.sel_rects.is_empty() || self.ui.links.hover.is_some() || self.ui.peek.editor_hover.is_some(), search: self.ui.search.open || search_bar.is_some() || !search_terms.is_empty(),
                panel: panel_view.is_some() || over_chat, // a question over the conversation dims it: rows kept from the last frame would be dimmed again
                approval: bar.is_some(),
                preedit: !self.preedit.is_empty(),
                scrollback: self.ui.scroll != 0 || self.ui.scroll_cut != 0,
            },
            lines: recs,
        };
        let plan = scroll::decide(self.ui.composed.as_ref(), &scroll::Now { allowed: !self.ui.no_scroll_step, age, row_height: lh, composed: &frame });
        let cause = plan.as_ref().map_or_else(|cause| *cause, |_| Cause::Shift);
        self.ui.stats.causes[Cause::ALL.iter().position(|c| *c == cause).unwrap_or(0)] += 1;
        let cleared = plan.as_ref().map_or_else(|_| Vec::new(), |shift| shift.cleared(height as i32));
        match &plan {
            Ok(shift) => {
                // the kept rows move, everything else is background again: from here on the frame is drawn as a full repaint is, over the kept rows
                let old = &self.ui.composed.as_ref().expect("a shift has a last frame").lines;
                for n in 0..shift.kept.len() {
                    frame.lines[shift.kept.start + n].ext = old[shift.old_first + n].ext.shifted(shift.dy);
                }
                keep_rows(buf, width, list_w, shift, &cleared);
                self.ui.stats.kept_rows += (shift.hi - shift.lo) as u64;
            }
            Err(_) => buf.fill(super::super::theme::tone(BACKGROUND)),
        }
        if self.ui.markers {
            // two 16-pixel squares (session and sequence colour) that the pixel-latency harness reads; the product window has none
            fill_rect(&mut buf, width, 0, 0, 16, view.session_rgb);
            fill_rect(&mut buf, width, 16, 0, 16, view.seq_rgb);
        }
        if list_w > 0 {
            for y in (side_top as usize)..height {
                let idx = y * width + list_w - 1;
                if let Some(px) = buf.get_mut(idx) {
                    *px = super::super::theme::tone(0xFF30_3840);
                }
            }
        }
        if is_tx {
            super::super::transcript::paint_transcript_decorations(super::super::transcript::Canvas { buf: &mut buf, width, height, list_w: chat_l, scale: s, top_y: oy, hint_y: hint_row }, &self.ui.hit_lines, plan.is_ok().then_some(cleared.as_slice()), super::super::transcript::Look { gutter, response: browser_rows.is_none() }); super::super::times::gutter_clear(&mut buf, super::super::times::GutterArea { width, height, gutter, col_px, top_y: oy, hint_y: hint_row }, &self.ui.hit_lines);
        }
        if let Some((sy0, sy1)) = search_y {
            rect(&mut buf, width, height, chat_l as i32, sy0 as i32, main_w as i32, (sy1 - sy0) as i32, 0xFF1E_2836);
        }
        if is_tx && self.ui.search.open {
            for (y0, y1, idx, _) in &self.ui.hit_lines {
                if let Some(active) = view.lines.get(*idx).and_then(|(seq, _)| self.ui.search.line_kind(&session_sel, *seq)) {
                    let bg = if active { search::MATCH_ROW_ACTIVE } else { search::MATCH_ROW_OTHER };
                    rect(&mut buf, width, height, chat_l as i32, *y0 as i32, main_w as i32, (*y1 - *y0) as i32, bg);
                }
            }
        }
        if !search_terms.is_empty() {
            let max_x = (chat_l + main_w) as f32;
            for run in view.buffer.layout_runs() {
                if run.line_i < base || first + (run.line_i - base) >= end {
                    continue;
                }
                let ranges = search::match_ranges(run.text, &search_terms);
                if ranges.is_empty() {
                    continue;
                }
                let active = is_tx && self.ui.search.open && lines.get(first + (run.line_i - base)).and_then(|l| self.ui.search.line_kind(&session_sel, l.1)) == Some(true);
                let pill_bg = if active { search::KEYWORD_BG_ACTIVE } else { search::KEYWORD_BG };
                let py = (oy as f32 + run.line_top).round() as i32;
                let ph = run.line_height.ceil().max(1.0) as i32;
                for (gx0, gx1) in search::span_x_boxes(run.glyphs.iter().map(|g| (g.start, g.end, g.x, g.x + g.w)), &ranges) {
                    let px0 = (ox as f32 + gx0 - 1.0).max(chat_l as f32);
                    let px1 = (ox as f32 + gx1 + 1.0).min(max_x);
                    if px1 > px0 {
                        rect(&mut buf, width, height, px0.floor() as i32, py, (px1 - px0).ceil() as i32, ph, pill_bg);
                    }
                }
            }
        }
        if let Some(range) = self.ui.tx_sel.filter(|r| !r.is_empty() && is_tx && browser_rows.is_none()) {
            for (rx, ry, rw, rh) in super::super::tx_sel::highlight_rects(&view.buffer, &self.ui.tx_rows, range, s) {
                let x0 = rx.floor() as i32;
                let y0 = ry.floor() as i32;
                let x1 = (rx + rw).ceil() as i32;
                let y1 = (ry + rh).ceil() as i32;
                rect(&mut buf, width, height, x0, y0, (x1 - x0).max(1), (y1 - y0).max(1), 0xFF2A_4A7A);
            }
        } else if let Some((a, b)) = self.ui.sel {
            let (lo, hi) = (a.min(b), a.max(b));
            for (y0, y1, idx, _) in &self.ui.hit_lines {
                if *idx >= lo && *idx <= hi {
                    rect(&mut buf, width, height, chat_l as i32, *y0 as i32, main_w as i32, (*y1 - *y0) as i32, 0xFF2A_4A7A);
                }
            }
        }
        for &r in &self.ed.sel_rects { controls::fill(&mut buf, width, height, r, 0xFF2A_4A7A); }
        let ink = Color::rgb(0xE0, 0xE0, 0xE0);
        let hint_ink = Color::rgb(0x9A, 0xA4, 0xB0);
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        controls.begin(s, fp);
        let mut y = list_top;
        if !sb_mode {
            for item in &list_items {
                match item {
                    ListItem::Heading(text) => {
                        controls.text(fs, swash, &mut buf, width, height, 4.0 * s, y, list_w as i32 - 2, text, ink);
                        y += lh;
                    }
                    ListItem::Row(id, text, cell) => {
                        controls.row(fs, swash, &mut buf, width, height, [0.0, y, list_w as f32 - 1.0, y + lh], text, *id == session_sel, ink, Action::Session(id.clone()));
                        memrow::draw(controls, fs, swash, &mut buf, width, height, [0.0, y, list_w as f32 - 1.0, y + lh], cell);
                        y += lh;
                    }
                }
            }
        }
        let modes: Vec<Mode> = (0..frame.lines.len())
            .map(|i| match &plan {
                Ok(shift) if shift.kept.contains(&i) => {
                    if frame.lines[i].ext.touches(&cleared) {
                        Mode::Rows(&cleared)
                    } else {
                        Mode::Skip
                    }
                }
                _ => Mode::All,
            })
            .collect();
        let mut extents: Vec<Extent> = frame.lines.iter().zip(&modes).map(|(l, m)| if matches!(m, Mode::All) { Extent::EMPTY } else { l.ext }).collect();
        blit_with(&mut view.buffer, fs, &mut view.swash, &mut buf, width, height, ox, oy, i32::MAX, ink, Some(Lines { modes: &modes, extents: &mut extents })); self.ui.times.paint(&mut super::super::times::GutterPainter { controls, fs, swash }, &mut buf, super::super::times::GutterArea { width, height, gutter, col_px, top_y: oy, hint_y: hint_row }, &self.ui.hit_lines, &|raw| view.lines.get(raw).map(|l| l.0), &super::super::transcript_host::GuiTranscriptHost); self.ui.links.paint(&view.buffer, &mut buf, width, height, s, ink);
        if self.ui.panel.is_none() {
            let thick = s.round().max(1.0);
            for &r in &self.ed.token_rects {
                let y = (r[3] - thick).round();
                controls::fill(&mut buf, width, height, [r[0].floor(), y, r[2].ceil(), y + thick], lico_gui_editor::tokens::TOKEN_ARGB);
            }
        }
        for (line, extent) in frame.lines.iter_mut().zip(extents) {
            line.ext = extent;
        }
        if let Some([x, y, w, h]) = self.ed.caret {
            controls::fill(&mut buf, width, height, [x, y, x + w, y + h], 0xFFE0_E0E0); // the caret of the input box: a bar, never blinking
        }
        // the permanent hint line, over whatever reaches the bottom row
        let hint_y = hint_y_f;
        controls::fill(&mut buf, width, height, [0.0, hint_y, width as f32, height as f32], 0xFF18_1E26);
        if !sb_mode {
            memrow::draw_total(controls, fs, swash, &mut buf, width, height, [4.0 * s, hint_y - lh, list_w as f32 - 2.0, y], &total, hint_ink);
        }
        super::super::realbar::draw(&real_entries, controls, fs, swash, &mut buf, width, height, bar_h, if self.ui.menu { list_w as f32 } else { 0.0 });
        if sb_mode {
            self.draw_sidebar(&mut buf, width, height, list_w, side_top, hint_y, &total);
        }
        self.draw_telemetry_bar(&mut buf, width, height, list_w, telem_y_f, hint_y);
        self.draw_path_bar(&mut buf, width, height, hint_y, lh, s, show_telem.then_some([list_w as f32, telem_y_f, width as f32, hint_y]));
        self.draw_last_line(&mut buf, width, height, last_row_y, s);
        self.paint_main_overlays(&mut buf, width, height, chat_l, s, (&frame, chat_top + lh, hint_y_f));
        self.draw_tab_bar(&mut buf, width, height, list_w, top, top + tab_h); self.draw_chat_edge(&mut buf, width, height, list_w, top + tab_h, s);
        self.draw_call_column(&mut buf, width, height, [list_w as f32, top + tab_h, chat_l as f32, if show_telem { telem_y_f } else { hint_y }]);
        self.draw_call_room_controls(&mut buf, width, height, chat_l, chat_top);
        self.draw_mention_popup(&mut buf, width, height, chat_l);
        self.draw_sidebar_host_popup(&mut buf, width, height);
        self.draw_wizard_host_popup(&mut buf, width, height);
        self.draw_sidebar_bookmarks_popup(&mut buf, width, height); self.draw_dirmenu(&mut buf, width, height); self.draw_image_peek(&mut buf, width, height, (chat_l as f32, chat_top, hint_y)); self.draw_chatmenu(&mut buf, width, height);
        self.draw_approval_modal(&mut buf, width, height, list_w, top, chat_top, hint_y);
        self.draw_over_chat(&mut buf, width, height, list_w, chat_top, if show_telem { telem_y_f } else { hint_y });
        self.draw_tasks(&mut buf, width, height, [list_w as f32, telem_y_f], s);
        self.draw_llm_find(&mut buf, width, height, top, chat_top, hint_y);
        self.draw_sandbox_modal(&mut buf, (width, height), [top, chat_top, hint_y]);
        self.draw_top_bars(&mut buf, width, height, list_w as f32, menu_h, bar_h, menu_open, menu_sel, &menu_entries, &tool_entries); self.draw_lang_list(&mut buf, width, height, menu_h);
        self.draw_limits_popover(&mut buf, width, height, s);
        self.draw_hover_tip(&mut buf, width, height);
        let framed = self.draw_drop_frame(&mut buf, width, height, [list_w as f32, top + tab_h, width as f32, if show_telem { telem_y_f } else { hint_y_f }], s);
        let painted = Instant::now();
        self.ui.composed = (!framed).then_some(frame); // the frame of a drag lies over the lines: the next picture is a full repaint
        Some((laid_out, painted))
    }
}

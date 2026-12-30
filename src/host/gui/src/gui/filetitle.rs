//! The files an answer names by a title (M31-P13, the owner's words of 2026-12-26: "I cannot look at a single one of them"): `[index.html](file:///srv/a/index.html)` is shown as `index.html`, in
//! the colour of a link and underlined, and a click opens the file. Only what is drawn is shorter: what is held, copied and searched is the line as it was written.

use std::collections::HashMap;
use std::ops::Range;

use cosmic_text::{AttrsList, Buffer, Color};

use super::{name_in, spans, weblink, Name};
use crate::gui::block_fold::Entry;
use crate::gui::transcript::{ROLE_BLOCK_FOLDED, STYLE_AGENT, STYLE_MASK};

/// The colour of a title, of the letters and of the line under them.
pub(crate) const INK: Color = Color::rgb(0x82, 0xCA, 0xFF);
/// What the tag of a line with titles has more than that of the same words without (`UiState::line_styles`): the two are drawn in other colours.
pub(crate) const TAG: u8 = 32;

/// A title where it stands in the text of a drawn line, and the file it names.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Title {
    pub start: usize,
    pub end: usize,
    pub file: Name,
}

/// The line as it is shown and its titles; none for a line that names no file by a title.
pub(crate) fn shown(text: &str) -> Option<(String, Vec<Title>)> {
    if !text.contains("](") && !text.contains("] (") {
        return None;
    }
    let (mut out, mut titles, mut from) = (String::with_capacity(text.len()), Vec::new(), 0);
    for ((start, end), (a, b)) in weblink::titled(text) {
        let title = text[start + 1..].split(']').next().unwrap_or("").trim_matches(['`', '*', ' ']);
        let file = name_in(&text[a..b], 0).filter(|name| name.end == b - a);
        let Some(file) = file.filter(|_| !title.is_empty() && start >= from) else { continue };
        out.push_str(text[from..start].strip_suffix('!').unwrap_or(&text[from..start])); // (`![title](picture)`)
        titles.push(Title { start: out.len(), end: out.len() + title.len(), file });
        out.push_str(title);
        from = end;
    }
    out.push_str(&text[from..]);
    (!titles.is_empty()).then_some((out, titles))
}

fn of_the_agent(role: u16) -> bool {
    role & STYLE_MASK == STYLE_AGENT && role & ROLE_BLOCK_FOLDED == 0
}

/// The lines as they are drawn: in what the agent says a title stands for its file.
pub(crate) fn shorten(mut entries: Vec<Entry>) -> Vec<Entry> {
    for entry in entries.iter_mut().filter(|e| of_the_agent(e.3)) {
        if let Some((text, _)) = shown(&entry.2) {
            entry.2 = text;
        }
    }
    entries
}

/// The titles of the entries `range`, by the number of the entry. `written` gives the line of an entry as it was written; a line that is drawn as several entries (`long_line`) has each of its
/// titles where it stands in the piece.
pub(crate) fn on_screen<'a>(entries: &[Entry], range: Range<usize>, written: impl Fn(usize) -> Option<&'a str>) -> HashMap<usize, Vec<Title>> {
    let mut found = HashMap::new();
    for at in range.filter(|at| of_the_agent(entries[*at].3)) {
        let raw = entries[at].0;
        let Some((text, titles)) = written(raw).and_then(shown) else { continue };
        let first = entries[..at].iter().rposition(|e| e.0 != raw).map_or(0, |before| before + 1);
        let mut offset = 0;
        for piece in &entries[first..at] {
            offset += piece.2.len();
            offset += usize::from(text.get(offset..).is_some_and(|rest| rest.starts_with(' ')));
        }
        let piece = entries[at].2.as_str();
        if text.get(offset..offset + piece.len()) != Some(piece) {
            continue; // (not the line as it is written: its marker was taken off)
        }
        let here: Vec<Title> = titles
            .into_iter()
            .filter(|t| t.end > offset && t.start < offset + piece.len())
            .map(|t| Title { start: t.start.max(offset) - offset, end: t.end.min(offset + piece.len()) - offset, file: t.file })
            .collect();
        if !here.is_empty() {
            found.insert(at, here);
        }
    }
    found
}

/// The letters of the titles in the colour of a link; their faces stay.
pub(crate) fn tint(list: AttrsList, titles: &[Title]) -> AttrsList {
    let mut out = AttrsList::new(&list.defaults());
    for (range, attrs) in list.spans_iter() {
        out.add_span(range.clone(), &attrs.as_attrs());
    }
    for title in titles {
        out.add_span(title.start..title.end, &list.defaults().color(INK));
        for (range, attrs) in list.spans_iter() {
            let both = range.start.max(title.start)..range.end.min(title.end);
            if both.start < both.end {
                out.add_span(both, &attrs.as_attrs().color(INK));
            }
        }
    }
    out
}

/// The line under each title, on every row it is on.
pub(crate) fn paint(titles: &HashMap<usize, Vec<Title>>, buffer: &Buffer, buf: &mut [u32], (width, height): (usize, usize), origin: (f32, f32), s: f32) {
    let argb = 0xFF00_0000 | u32::from(INK.r()) << 16 | u32::from(INK.g()) << 8 | u32::from(INK.b());
    for (line_i, titles) in titles {
        for sp in titles.iter().flat_map(|t| spans(buffer, *line_i, t.start, t.end)) {
            let y = (sp.line_y + origin.1 + (2.0 * s).round()).round();
            super::super::controls::fill(buf, width, height, [(sp.x0 + origin.0).floor(), y, (sp.x1 + origin.0).ceil(), y + s.round().max(1.0)], argb);
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/filetitle_tests.rs"]
mod tests;

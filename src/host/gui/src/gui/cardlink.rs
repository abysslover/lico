//! M33-P02: the names of files and web addresses in a decision card are links, as they are in a conversation (the owner's words of 2026-12-26: with the pointer on the name of a picture the picture
//! is to be seen). A card is drawn row by row and a long path takes several rows, so a name is found in the words of the card and then looked up on the rows, past the ends of the rows. The
//! rest is that of a conversation: the machine is asked when the pointer is on the name (`filelink.rs`), the picture stands beside it (`imagepeek.rs`), a click opens the menu. In the box of a
//! choice a click chooses, as everywhere in it.

use cosmic_text::{Color, FontSystem};
use serde_json::{json, Value};

use super::{names, quoted, weblink, Ctx, Hover, Kind, Name, State};
use super::super::super::controls::{self, Controls, Rect};
use super::super::super::App;

/// What a name stands for: a web address, or a file or folder that may be there.
#[derive(Clone, Debug, PartialEq)]
enum Target {
    Web(String),
    Name(Name),
}

/// A name on the card: where its rows are, and whether a press there is for a choice.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Spot {
    target: Target,
    rects: Vec<Rect>,
    chooses: bool,
}

/// The names of the card on the screen and where they are looked for.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Card {
    ctx: Ctx,
    /// The folders the card names, where a file that is named alone is looked for after `ctx` (M33-P29: `I made three in /a/b/: 1. x.jpg, 2. y.jpg`).
    folders: Vec<String>,
    spots: Vec<Spot>,
}

/// A row as it was drawn: its words, where they begin, its top and bottom, and whether a press on it is for a choice.
pub(crate) struct Drawn {
    pub words: String,
    pub x: f32,
    pub y: (f32, f32),
    pub chooses: bool,
}

/// The names in the words of a card, each with its letters without the spaces (a row may end at one).
fn targets(texts: &[String]) -> Vec<(String, Target)> {
    let mut found: Vec<(String, Target)> = Vec::new();
    for text in texts.iter().flat_map(|t| t.lines()).map(super::super::super::clean_line) {
        let web = weblink::addresses(&text);
        let files = quoted(&text).into_iter().chain(names(&text)).filter(|n| !web.iter().any(|a| n.start < a.end && a.start < n.end));
        let all = web.iter().map(|a| (a.start, a.end, Target::Web(a.url.clone()))).chain(files.map(|n| (n.start, n.end, Target::Name(n))));
        for (start, end, target) in all {
            let letters: String = text[start..end].chars().filter(|c| !c.is_whitespace()).collect();
            if !letters.is_empty() && !found.iter().any(|(l, _)| *l == letters) {
                found.push((letters, target));
            }
        }
    }
    found.sort_by_key(|(letters, _)| std::cmp::Reverse(letters.len())); // (a name that another begins with does not take its place)
    found
}

/// The folders that the whole paths of a card name: the path itself, or the folder of the file it is.
fn folders(targets: &[(String, Target)]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for (_, target) in targets {
        let Target::Name(name) = target else { continue };
        let Some((parent, last)) = name.path.rsplit_once('/').filter(|_| name.path.starts_with(['/', '~'])) else { continue };
        let folder = if super::extension(last) { parent } else { &name.path };
        if !folder.is_empty() && !found.iter().any(|f| f == folder) {
            found.push(folder.to_string());
        }
    }
    found
}

/// Where the names are on the rows: for each, the pieces `(row, from, to)` in bytes of the words of the rows.
fn places(rows: &[&str], targets: &[(String, Target)]) -> Vec<(usize, Vec<(usize, usize, usize)>)> {
    let mut letters = String::new();
    let mut from: Vec<(usize, usize, usize)> = Vec::new(); // (for each byte of `letters`: the row, and the bytes of its character there)
    for (row, words) in rows.iter().enumerate() {
        for (at, c) in words.char_indices().filter(|(_, c)| !c.is_whitespace()) {
            letters.push(c);
            from.extend(std::iter::repeat_n((row, at, at + c.len_utf8()), c.len_utf8()));
        }
    }
    let mut taken = vec![false; letters.len()];
    let mut out = Vec::new();
    for (i, (name, _)) in targets.iter().enumerate() {
        for (start, _) in letters.match_indices(name.as_str()) {
            if taken[start..start + name.len()].contains(&true) {
                continue;
            }
            taken[start..start + name.len()].fill(true);
            let mut pieces: Vec<(usize, usize, usize)> = Vec::new();
            for &(row, a, b) in &from[start..start + name.len()] {
                match pieces.last_mut() {
                    Some(last) if last.0 == row => last.2 = b,
                    _ => pieces.push((row, a, b)),
                }
            }
            out.push((i, pieces));
        }
    }
    out
}

fn spots(targets: &[(String, Target)], rows: &[Drawn], controls: &mut Controls, fs: &mut FontSystem) -> Vec<Spot> {
    if targets.is_empty() {
        return Vec::new();
    }
    let words: Vec<&str> = rows.iter().map(|r| r.words.as_str()).collect();
    let mut found = Vec::new();
    for (i, pieces) in places(&words, targets) {
        let mut rects = Vec::new();
        for &(row, a, b) in &pieces {
            let r = &rows[row];
            let x = r.x + controls.width(fs, &r.words[..a]);
            rects.push([x, r.y.0, x + controls.width(fs, &r.words[a..b]), r.y.1]);
        }
        let chooses = pieces.iter().any(|p| rows[p.0].chooses);
        found.push(Spot { target: targets[i].1.clone(), rects, chooses });
    }
    found
}

impl State {
    /// The name of the card under the pointer.
    pub(super) fn find_on_card(&mut self, card: &Card, (x, y): (f32, f32)) -> Option<Hover> {
        let inside = |r: &Rect| x >= r[0] && x < r[2] && y >= r[1] && y < r[3];
        let i = card.spots.iter().position(|s| s.rects.iter().any(inside))?;
        let hover = |name, path, kind, line| Hover { line_i: usize::MAX, start: i, end: i, name, path, kind, line };
        match &card.spots[i].target {
            Target::Web(url) => Some(hover(url.clone(), std::path::PathBuf::new(), Kind::Web, None)),
            Target::Name(name) => self.there_on_card(name, card).map(|(written, path, kind)| hover(written, path, kind, name.line)),
        }
    }

    /// A name where the card is from; one without a folder also in the folders the card names, in their order.
    fn there_on_card(&mut self, name: &Name, card: &Card) -> Option<(String, std::path::PathBuf, Kind)> {
        self.there(name, &card.ctx).or_else(|| {
            let alone = !name.path.contains('/');
            card.folders.iter().filter(|_| alone).find_map(|folder| {
                let cwd = super::resolve(folder, "", &card.ctx.home)?.to_string_lossy().into_owned();
                self.there(name, &Ctx { cwd, ..card.ctx.clone() })
            })
        })
    }

    /// The names of the card that was just drawn, and the line under the one the pointer is on.
    fn card_paint(&mut self, card: Card, mouse: (f32, f32), (buf, width, height): (&mut [u32], usize, usize), s: f32) {
        self.drawn.clear();
        self.gone = None;
        self.hover = self.find_on_card(&card, mouse);
        if let Some(h) = &self.hover {
            let ink = Color::rgb(0xEE, 0xF2, 0xF8);
            for r in &card.spots[h.start].rects {
                let y = (r[3] - 3.0 * s).round();
                let rect = [r[0].floor(), y, r[2].ceil(), y + s.round().max(1.0)];
                controls::fill(buf, width, height, rect, ink.0);
                self.drawn.push(rect);
            }
        }
        self.card = Some(card);
    }

    /// No card is on the screen.
    pub(crate) fn card_gone(&mut self) {
        if self.card.take().is_some() {
            self.hover = None;
        }
    }

    /// The names of the card for the window's dump.
    pub(super) fn card_json(&self) -> Option<Value> {
        let name = |t: &Target| match t {
            Target::Web(url) => (url.clone(), None),
            Target::Name(n) => (n.path.clone(), n.line),
        };
        let one = |s: &Spot| {
            let (name, line) = name(&s.target);
            json!({"name": name, "line": line, "rect": s.rects.first(), "rows": s.rects.len(), "chooses": s.chooses})
        };
        self.card.as_ref().map(|c| c.spots.iter().map(one).collect())
    }
}

impl App {
    /// The names in the words `texts` of the card that was drawn in `rows`; a relative one is looked for in `dir`.
    pub(crate) fn card_names(&mut self, buf: &mut [u32], (width, height): (usize, usize), (dir, texts): (String, &[String]), rows: &[Drawn]) {
        let s = self.ui.scale.max(1.0);
        let Some(fs) = self.font_system.as_mut() else { return };
        let targets = targets(texts);
        let spots = spots(&targets, rows, &mut self.ui.controls, fs);
        let ctx = Ctx { cwd: dir, home: std::env::var("HOME").unwrap_or_default(), elsewhere: false, images_dir: None };
        let mouse = (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32);
        self.ui.links.card_paint(Card { ctx, folders: folders(&targets), spots }, mouse, (buf, width, height), s);
        self.file_link_pointer();
    }

    /// A press on a name of the card: its menu. False for the left button in the box of a choice, where it chooses, and for a place that is no name. What is opened may take the place of the card: a question comes back after it.
    pub(crate) fn card_name_press(&mut self, right: bool) -> bool {
        let _ = self.file_link_moved();
        let Some(h) = self.ui.links.hover.as_ref() else { return false };
        if !self.ui.links.card.as_ref().is_some_and(|c| c.spots.get(h.start).is_some_and(|s| right || !s.chooses)) {
            return false;
        }
        self.question_comes_back();
        self.file_link_click()
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/cardlink_tests.rs"]
mod tests;

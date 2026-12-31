//! `M24-P11e`: a file or folder name in a conversation that is really there is a link. With the pointer over it the name is underlined and the pointer is a hand; a click, left or right, asks what to
//! do (`M31-P17`, `M33-P73`): for a file, `Run in a terminal` first when it runs (`runnable.rs`), `Open file` (or `Show as text`), `Open externally`, `Open folder`, and `Copy path`; for a folder,
//! `Open in Lico`, `Open in file manager`, `Open terminal here`, and `Copy path`. `Open file` shows the file in the
//! window's file viewer, at the line when the name carries one (`src/a.rs:12`). A web page, a film, a sound, a PDF or an office
//! file opens in the person's own program for it, as it does from the list of folders; a page with a line number is read as text at that line (M31-P07k). A picture opens there too, and is
//! shown beside its name (`imagepeek.rs`).
//!
//! The name is read from the text of the line under the pointer in the last frame's layout (nothing is sent anywhere); the machine is asked whether it is there (`std::fs::metadata`
//! on a short-lived thread that the window waits 30 ms for, so that a network mount that does not answer never freezes it); what the agent wrote is data: the viewer is a read-only
//! view, and a program or another file that is not text is shown as such in the viewer: it is never handed to the system, which could run it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use cosmic_text::{Buffer, Color};
use serde_json::{json, Value};

use super::super::chatmenu::{ChatMenu, Item, Kind as Line};
use super::super::{runnable, App};

#[path = "cardlink.rs"]
pub(crate) mod cardlink;
#[path = "weblink.rs"]
pub(crate) mod weblink;
#[path = "filetitle.rs"]
pub(crate) mod filetitle;

/// How long the window waits for the machine to say whether a name is there, how long an answer is kept, how many are kept and how many unanswered looks may be out at once.
pub(crate) const BUDGET: Duration = Duration::from_millis(30);
const KEEP: Duration = Duration::from_secs(5);
const TABLE: usize = 256;
const OUT: usize = 16;

/// The characters that end a name on both sides (a name is not found across them): a space and the marks of quotes, brackets, lists and options.
const MARKS: &[char] = &['"', '\'', '`', '<', '>', '(', ')', '[', ']', '{', '}', ',', ';', '|', '*', '='];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    File,
    Folder,
    /// A web address (`weblink.rs`): the name of the hover is the address.
    Web,
    /// The line of a message of another session (`call_link.rs`): it opens the Call tab of the two.
    Call,
}

/// A name found in the text of a line: its bytes there (the position after the path is part of it), the path as written and the line and column after it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Name {
    pub start: usize,
    pub end: usize,
    pub path: String,
    pub line: Option<u32>,
    pub column: Option<u32>,
}

/// The names in a text, in order.
pub(crate) fn names(text: &str) -> Vec<Name> {
    let mut found = Vec::new();
    let mut from: Option<usize> = None;
    for (i, c) in text.char_indices().chain(std::iter::once((text.len(), ' '))) {
        let cut = c.is_whitespace() || MARKS.contains(&c);
        match (from, cut) {
            (None, false) => from = Some(i),
            (Some(s), true) => {
                found.extend(name_in(&text[s..i], s));
                from = None;
            }
            _ => {}
        }
    }
    found
}

/// A name from one stretch of text without spaces or marks, at byte `base` of its line: the full stops, colons, exclamation and question marks at its end and a particle of
/// one to three Korean letters glued to it are not part of it; `:LINE` and `:LINE:COLUMN` are the position.
fn name_in(token: &str, base: usize) -> Option<Name> {
    let token = trim_end(token);
    if let Some(path) = token.strip_prefix("file://").map(|p| p.strip_prefix("localhost").unwrap_or(p)).filter(|p| lico_os::rooted(p)) {
        let (len, line, column) = position(path);
        return (len > 1).then(|| Name { start: base, end: base + token.len(), path: plain(&path[..len]), line, column });
    }
    let (path_len, line, column) = position(token);
    let path = &token[..path_len];
    is_path(path).then(|| Name { start: base, end: base + token.len(), path: path.to_string(), line, column })
}

/// (A particle is cut only after an ASCII letter or digit, which no mark follows: one pass takes the marks and then the particle, and there is nothing left for a second.)
fn trim_end(token: &str) -> &str {
    particle(token.trim_end_matches(['.', ':', '!', '?']))
}

/// `src/main.rs를`: one to three letters that are not ASCII after an ASCII letter or digit are the particle of the sentence, not of the name.
fn particle(s: &str) -> &str {
    let tail = s.chars().rev().take_while(|c| !c.is_ascii()).count();
    if (1..=3).contains(&tail) {
        let cut = s.len() - s.chars().rev().take(tail).map(char::len_utf8).sum::<usize>();
        if s[..cut].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric()) {
            return &s[..cut];
        }
    }
    s
}

/// The length of the path in `path:LINE`, `path:LINE:COLUMN`, `path:LINE-LINE`, `path#L12` and `path#L12-L20`, and the (first) line and the column.
pub(crate) fn position(s: &str) -> (usize, Option<u32>, Option<u32>) {
    if let Some((path, at)) = s.rsplit_once("#L") {
        let digits = at.len() - at.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if let (Ok(line), true) = (at[..digits].parse(), at[digits..].chars().all(|c| c.is_ascii_digit() || "-LC".contains(c))) {
            return (path.len(), Some(line), None);
        }
    }
    if let Some((path, (first, last))) = s.rsplit_once(':').and_then(|(path, lines)| Some((path, lines.split_once('-')?))) {
        if let (Ok(line), Ok(_)) = (first.parse::<u32>(), last.parse::<u32>()) {
            return (path.len(), Some(line), None);
        }
    }
    let (mut end, mut numbers) = (s.len(), Vec::new());
    while numbers.len() < 2 {
        match s[..end].rsplit_once(':') {
            Some((head, tail)) if tail.bytes().all(|b| b.is_ascii_digit()) && tail.parse::<u32>().is_ok() => {
                numbers.push(tail.parse().unwrap_or(0));
                end = head.len();
            }
            _ => break,
        }
    }
    (end, numbers.last().copied(), (numbers.len() == 2).then(|| numbers[0]))
}

/// A path is a name when it starts as a path does (`/`, `~/`, `./`, `../`, with something after it) or its last part has an extension; a web address is not one.
fn is_path(p: &str) -> bool {
    if p.contains("://") {
        return false;
    }
    let rooted = ["/", "~/", "./", "../"].iter().any(|r| p.starts_with(r) && p.len() > r.len());
    rooted || extension(p.rsplit('/').next().unwrap_or(p))
}

/// A path with `%20` and the like as the characters they stand for; as it was written when that is no text.
pub(crate) fn plain(path: &str) -> String {
    let bytes = path.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(bytes.len()), 0);
    while i < bytes.len() {
        let coded = (bytes[i] == b'%').then(|| path.get(i + 1..i + 3)).flatten().filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit())).and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(coded.unwrap_or(bytes[i]));
        i += if coded.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).ok().filter(|p| !p.contains('\0')).unwrap_or_else(|| path.to_string())
}

/// The names with a space in them, which only quotes around them tell: `the notes/of today.md` between two backticks or two double quotes.
fn quoted(text: &str) -> Vec<Name> {
    let mut found = Vec::new();
    for mark in ['`', '"'] {
        let at: Vec<usize> = text.match_indices(mark).map(|(i, _)| i).collect();
        found.extend(at.chunks_exact(2).filter_map(|p| spaced(text, p[0] + 1, p[1])));
    }
    found
}

/// The bytes `start..end` of a text as one name, when there is a space in it.
fn spaced(text: &str, start: usize, end: usize) -> Option<Name> {
    let whole = &text[start..end];
    whole.contains(' ').then(|| name_in(whole, start)).flatten()
}

/// The last part of a path has an extension: a stem, a full stop and one to eight ASCII letters and digits, at least one of them a letter (`0.8.2` and `1.5` are numbers).
fn extension(last: &str) -> bool {
    last.rsplit_once('.').is_some_and(|(stem, ext)| {
        !stem.is_empty() && (1..=8).contains(&ext.len()) && ext.bytes().all(|b| b.is_ascii_alphanumeric()) && ext.bytes().any(|b| b.is_ascii_alphabetic())
    })
}

/// Where a name is: `~/` is the home folder, a rooted path is itself and a relative one is the session's folder (none for a session with no folder).
pub(crate) fn resolve(path: &str, cwd: &str, home: &str) -> Option<PathBuf> {
    if let Some(rest) = path.strip_prefix("~/") {
        return (!home.is_empty()).then(|| Path::new(home).join(rest));
    }
    if lico_os::rooted(path) {
        return Some(PathBuf::from(path));
    }
    (!cwd.is_empty()).then(|| Path::new(cwd).join(path))
}

/// What the machine says of a path: a file, a folder, or nothing (a socket, a pipe and a missing path are not links).
pub(crate) fn probe(path: &Path) -> Option<Kind> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.is_dir() {
        Some(Kind::Folder)
    } else {
        meta.is_file().then_some(Kind::File)
    }
}

/// The kinds the list of folders hands to the system that are programs or parts of one: a name an agent wrote is never handed over for them.
const PROGRAMS: [&str; 9] = ["exe", "appimage", "deb", "rpm", "dmg", "so", "dylib", "dll", "wasm"];

/// A file that the person's own program for its kind shows (a browser, a player, a reader).
fn opens_outside(path: &str) -> bool {
    let ending = path.rsplit_once('.').map_or_else(String::new, |(_, e)| e.to_ascii_lowercase());
    lico_host_fs::fsview::uses_system_opener(path) && !PROGRAMS.contains(&ending.as_str())
}

/// Where names are looked for: the folder of the session (relative names), the home folder (`~/`), and the session's local image store.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Ctx {
    pub cwd: String,
    pub home: String,
    /// The session runs on another computer: its files and its `localhost` are not of this one.
    pub elsewhere: bool,
    /// Local image store directory for resolving `[image_NNNNNNNN]` tokens in transcripts (including local SSH mirrors).
    pub images_dir: Option<PathBuf>,
}

/// The name under the pointer: where it is in the layout (the line of the buffer and its bytes), what was written, where it is on the machine and what it is.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Hover {
    pub line_i: usize,
    pub start: usize,
    pub end: usize,
    pub name: String,
    pub path: PathBuf,
    pub kind: Kind,
    pub line: Option<u32>,
}

#[derive(Default)]
pub(crate) struct State {
    pub hover: Option<Hover>,
    ctx: Option<Ctx>,
    pub(crate) origin: (f32, f32),
    known: HashMap<PathBuf, (Instant, Option<Kind>)>,
    waiting: HashMap<PathBuf, mpsc::Receiver<Option<Kind>>>,
    pub(crate) hand: bool,
    pub(crate) text_cursor: bool,
    drawn: Vec<[f32; 4]>,
    /// The titles on the screen that stand for a file, by the line of the layout, and the file of the one under the pointer when it is not there.
    pub(crate) titles: HashMap<usize, Vec<filetitle::Title>>,
    gone: Option<String>,
    /// The short ids whose lines open a Call tab (`call_link.rs`).
    pub(crate) marks: Vec<String>,
    /// The names of the decision card on the screen; while there is one, the conversation behind it has no links.
    card: Option<cardlink::Card>,
}

impl State {
    /// Whether `path` is there, from the table when the answer is younger than `KEEP`, else from the machine: `probe` runs on a thread and is waited for `budget`. An answer that
    /// does not come in time is not an answer now (the name is not a link at this moment) and the thread's late one is taken by the next look at the same path.
    pub(crate) fn ask(&mut self, path: &Path, now: Instant, budget: Duration, probe: impl FnOnce(&Path) -> Option<Kind> + Send + 'static) -> Option<Kind> {
        if let Some(&(at, kind)) = self.known.get(path) {
            if now.duration_since(at) < KEEP {
                return kind;
            }
        }
        if let Some(rx) = self.waiting.get(path) {
            return match rx.try_recv() {
                Ok(kind) => {
                    self.waiting.remove(path);
                    self.keep(path, now, kind)
                }
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.waiting.remove(path);
                    None
                }
            };
        }
        if self.waiting.len() >= OUT {
            return None;
        }
        let (tx, rx) = mpsc::channel();
        let owned = path.to_path_buf();
        std::thread::spawn(move || {
            let _ = tx.send(probe(&owned));
        });
        match rx.recv_timeout(budget) {
            Ok(kind) => self.keep(path, now, kind),
            Err(_) => {
                self.waiting.insert(path.to_path_buf(), rx);
                None
            }
        }
    }

    fn keep(&mut self, path: &Path, now: Instant, kind: Option<Kind>) -> Option<Kind> {
        if self.known.len() >= TABLE {
            self.known.clear();
        }
        self.known.insert(path.to_path_buf(), (now, kind));
        kind
    }

    /// The names of a frame that was just laid out: where it is drawn from (`origin`), where names are looked for (`ctx`, none where there are no links), the lines of the
    /// conversation on the screen and the pointer. True when the name under the pointer is another one than before.
    pub(crate) fn frame(&mut self, ctx: Option<Ctx>, origin: (f32, f32), buffer: &Buffer, hit_lines: &[(f32, f32, usize, u16)], pointer: (f64, f64)) -> bool {
        self.ctx = ctx;
        self.origin = origin;
        self.refresh(buffer, hit_lines, pointer)
    }

    /// The name under the pointer, from the layout of the last frame. True when it changed.
    pub(crate) fn refresh(&mut self, buffer: &Buffer, hit_lines: &[(f32, f32, usize, u16)], pointer: (f64, f64)) -> bool {
        let found = self.find(buffer, hit_lines, pointer);
        let changed = found != self.hover;
        self.hover = found;
        changed
    }

    fn find(&mut self, buffer: &Buffer, hit_lines: &[(f32, f32, usize, u16)], pointer: (f64, f64)) -> Option<Hover> {
        self.gone = None;
        if let Some(card) = self.card.take() {
            let found = self.find_on_card(&card, (pointer.0 as f32, pointer.1 as f32));
            self.card = Some(card);
            return found;
        }
        let ctx = self.ctx.clone()?;
        let (x, y) = (pointer.0 as f32, pointer.1 as f32);
        if !hit_lines.iter().any(|l| y >= l.0 && y < l.1) {
            return None; // not a row of the conversation (the strip, the prompt, the bars)
        }
        let (line_i, at) = under(buffer, (x - self.origin.0, y - self.origin.1))?;
        if let Some(title) = self.titles.get(&line_i).and_then(|titles| titles.iter().find(|t| (t.start..t.end).contains(&at))).cloned() {
            let found = self.there(&title.file, &ctx);
            self.gone = found.is_none().then(|| title.file.path.clone());
            return found.map(|(name, path, kind)| Hover { line_i, start: title.start, end: title.end, name, path, kind, line: title.file.line });
        }
        let text = buffer.lines.get(line_i)?.text();
        // a title stands for what is in the brackets behind it, and both are the link
        if let Some((whole, target)) = weblink::titled(text).into_iter().find(|(whole, _)| (whole.0..whole.1).contains(&at)) {
            if let Some(found) = self.link_at(text, line_i, target.0, &ctx).filter(|h| (h.start, h.end) == target) {
                return Some(Hover { start: whole.0, end: whole.1, ..found });
            }
        }
        let call = || Hover { line_i, start: 0, end: text.len(), name: String::new(), path: PathBuf::new(), kind: Kind::Call, line: None };
        self.link_at(text, line_i, at, &ctx).or_else(|| super::super::call_link::names_a_call(text, &self.marks).then(call))
    }

    /// The link at byte `at` of a line: a web address, an inline `[image_NNNNNNNN]` token in the session store, or the name of a file that is there.
    fn link_at(&mut self, text: &str, line_i: usize, at: usize, ctx: &Ctx) -> Option<Hover> {
        if let Some(a) = weblink::addresses(text).into_iter().find(|a| (a.start..a.end).contains(&at)) {
            let there = ctx.elsewhere && weblink::place(&a.url) == weblink::Place::Here { local: true };
            return (!there).then(|| Hover { line_i, start: a.start, end: a.end, name: a.url, path: PathBuf::new(), kind: Kind::Web, line: None });
        }
        if let Some(dir) = ctx.images_dir.as_deref() {
            if let Some(tok) = lico_host_guard::project_images::parse_tokens(text).into_iter().find(|t| (t.start..t.end).contains(&at)) {
                if let Some(path) = lico_host_guard::project_images::resolve_token(dir, tok.id) {
                    return Some(Hover { line_i, start: tok.start, end: tok.end, name: text[tok.start..tok.end].to_string(), path, kind: Kind::File, line: None });
                }
            }
        }
        if ctx.elsewhere {
            return None;
        }
        let titles = weblink::titled(text).into_iter().filter_map(|(_, (start, end))| spaced(text, start, end));
        let all: Vec<Name> = quoted(text).into_iter().chain(titles).chain(names(text)).filter(|n| (n.start..n.end).contains(&at)).collect();
        all.into_iter().find_map(|name| self.there(&name, ctx).map(|(written, path, kind)| Hover { line_i, start: name.start, end: name.end, name: written, path, kind, line: name.line }))
    }

    /// What a name names on the machine, when it is there: the path as written, where that is, and what it is.
    fn there(&mut self, name: &Name, ctx: &Ctx) -> Option<(String, PathBuf, Kind)> {
        [name.path.clone(), plain(&name.path)].into_iter().find_map(|written| {
            let path = resolve(&written, &ctx.cwd, &ctx.home)?;
            let kind = self.ask(&path, Instant::now(), BUDGET, probe)?;
            Some((written, path, kind))
        })
    }

    /// The underline of the name under the pointer: one pixel row (the scale) under its glyphs, on each row it is on, in the ink of the text (the colour the text is given: `rect` tones it
    /// for the light theme, as it does every colour it fills with, so it is not toned here).
    pub(crate) fn paint(&mut self, buffer: &Buffer, buf: &mut [u32], width: usize, height: usize, s: f32, ink: Color) {
        self.drawn.clear();
        filetitle::paint(&self.titles, buffer, buf, (width, height), self.origin, s);
        let Some(h) = &self.hover else { return };
        let argb = if lico_host_guard::project_images::parse_token_id(&h.name).is_some() {
            lico_gui_editor::tokens::TOKEN_ARGB
        } else {
            0xFF00_0000 | (ink.r() as u32) << 16 | (ink.g() as u32) << 8 | ink.b() as u32
        };
        for sp in spans(buffer, h.line_i, h.start, h.end) {
            let y = (sp.line_y + self.origin.1 + (2.0 * s).round()).round();
            let rect = [(sp.x0 + self.origin.0).floor(), y, (sp.x1 + self.origin.0).ceil(), y + s.round().max(1.0)]; // whole pixels: the stretch covers the glyphs' span, never less
            super::super::controls::fill(buf, width, height, rect, argb);
            self.drawn.push(rect);
        }
    }

    /// The file under the pointer.
    pub(crate) fn file(&self) -> Option<&Path> {
        self.hover.as_ref().filter(|h| h.kind == Kind::File).map(|h| h.path.as_path())
    }

    /// The box of the name under the pointer in the last frame, from the underline of its rows (`lh`: the height of a row).
    pub(crate) fn place(&self, lh: f32) -> Option<[f32; 4]> {
        let (first, last) = (self.drawn.first()?, self.drawn.last()?);
        Some([first[0], first[1] - lh, last[2], last[3] + lh / 4.0])
    }

    pub(crate) fn json(&self) -> Value {
        json!({
            "armed": self.ctx.is_some(),
            "hover": self.hover.as_ref().map(|h| json!({
                "name": h.name, "path": h.path.to_string_lossy(), "kind": match h.kind { Kind::File => "file", Kind::Folder => "folder", Kind::Web => "web", Kind::Call => "call" }, "line": h.line, "underline": self.drawn,
            })),
        })
    }
}

/// Where the bytes `start..end` of a line of the buffer stand, one stretch for each row they are on: the span of the glyphs and the row's baseline, top and bottom.
pub(crate) struct Span {
    pub x0: f32,
    pub x1: f32,
    pub line_y: f32,
    pub top: f32,
    pub bottom: f32,
}

pub(crate) fn spans(buffer: &Buffer, line_i: usize, start: usize, end: usize) -> Vec<Span> {
    let mut out = Vec::new();
    for run in buffer.layout_runs().filter(|r| r.line_i == line_i) {
        let mut span: Option<(f32, f32)> = None;
        for g in run.glyphs.iter().filter(|g| g.start >= start && g.end <= end) {
            span = Some(span.map_or((g.x, g.x + g.w), |(a, b)| (a.min(g.x), b.max(g.x + g.w))));
        }
        if let Some((x0, x1)) = span {
            out.push(Span { x0, x1, line_y: run.line_y, top: run.line_top, bottom: run.line_top + run.line_height });
        }
    }
    out
}

/// The line of the buffer and the byte of the glyph under a point given from the buffer's own origin.
pub(crate) fn under(buffer: &Buffer, (x, y): (f32, f32)) -> Option<(usize, usize)> {
    let run = buffer.layout_runs().find(|r| y >= r.line_top && y < r.line_top + r.line_height)?;
    let glyph = run.glyphs.iter().find(|g| x >= g.x && x < g.x + g.w)?;
    Some((run.line_i, glyph.start))
}

impl App {
    /// Where names are looked for in this frame: a conversation of the workbench (one on another computer has only web addresses) or a call; none for a panel, the browser or a terminal tab.
    pub(crate) fn file_link_ctx(&self, panel: bool) -> Option<Ctx> {
        // (a browser tab and a terminal tab are shown only with no session selected: there is no row for them, so they have no names either)
        if !self.ui.workbench || panel {
            return None;
        }
        let row = if self.active_call_open() { self.call_speaker(self.raw_under_pointer())? } else { self.selected_row()? };
        Some(Ctx { cwd: row.cwd.clone(), home: std::env::var("HOME").unwrap_or_default(), elsewhere: !row.ssh_host.is_empty(), images_dir: self.session_images_dir_for(&row.session) })
    }

    /// The line of the conversation the pointer is on.
    fn raw_under_pointer(&self) -> Option<usize> {
        let y = self.ui.mouse.1 as f32;
        self.ui.hit_lines.iter().find(|line| y >= line.0 && y < line.1).map(|line| line.2)
    }

    /// The dump's `links`: the hover and, for the names in the rows on the screen (looked at or not), where each stands in the window.
    pub(crate) fn file_link_json(&self) -> Value {
        let mut json = self.ui.links.json();
        let mut found = Vec::new();
        if let (Some(view), true) = (self.view.as_ref(), self.ui.links.ctx.is_some()) {
            let (ox, oy) = self.ui.links.origin;
            for (i, line) in view.buffer.lines.iter().enumerate() {
                for t in self.ui.links.titles.get(&i).into_iter().flatten() {
                    if let Some(sp) = spans(&view.buffer, i, t.start, t.end).first() {
                        found.push(json!({"name": t.file.path, "title": line.text()[t.start..t.end], "line": t.file.line, "rect": [sp.x0 + ox, sp.top + oy, sp.x1 + ox, sp.bottom + oy]}));
                    }
                }
                for n in names(line.text()) {
                    if let Some(sp) = spans(&view.buffer, i, n.start, n.end).first() {
                        found.push(json!({"name": n.path, "line": n.line, "rect": [sp.x0 + ox, sp.top + oy, sp.x1 + ox, sp.bottom + oy]}));
                    }
                }
                for a in weblink::addresses(line.text()) {
                    if let Some(sp) = spans(&view.buffer, i, a.start, a.end).first() {
                        found.push(json!({"name": a.url, "line": null, "rect": [sp.x0 + ox, sp.top + oy, sp.x1 + ox, sp.bottom + oy]}));
                    }
                }
                for tok in lico_host_guard::project_images::parse_tokens(line.text()) {
                    if let Some(sp) = spans(&view.buffer, i, tok.start, tok.end).first() {
                        found.push(json!({"name": &line.text()[tok.start..tok.end], "line": null, "rect": [sp.x0 + ox, sp.top + oy, sp.x1 + ox, sp.bottom + oy]}));
                    }
                }
            }
        }
        json["names"] = self.ui.links.card_json().unwrap_or(Value::Array(found));
        json["peek"] = self.image_peek_json();
        json
    }

    /// The pointer moved: the name under it from the last frame, the pointer a hand over one. True when the picture must be drawn again.
    pub(crate) fn file_link_moved(&mut self) -> bool {
        if self.active_call_open() && self.ui.links.ctx.is_some() {
            self.ui.links.ctx = self.file_link_ctx(false); // (the message under the pointer may be the other session's, which is in another folder)
        }
        let Some(view) = self.view.as_ref() else { return false };
        let changed = self.ui.links.refresh(&view.buffer, &self.ui.hit_lines, self.ui.mouse);
        self.file_link_pointer();
        changed
    }

    /// The pointer is a hand over a link or inline image token, an I-beam over selectable transcript text, and default elsewhere.
    pub(crate) fn file_link_pointer(&mut self) {
        let on_link = self.ui.links.hover.is_some() || self.ui.peek.editor_hover.is_some();
        let (x, y) = (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32);
        let in_tx_text = !on_link
            && self.full_panel_view().is_none()
            && !self.page_active()
            && self.ui.menu_open.is_none()
            && self.ui.chatmenu.is_none()
            && self.ui.sandbox.is_none()
            && self.ui.sidebar.dirmenu.is_none()
            && self.ui.sidebar.llm.is_none()
            && !self.ui.tx_rows.is_empty()
            && x >= self.ui.tx_text_x.0
            && x < self.ui.tx_text_x.1
            && y >= self.ui.tx_bounds.0
            && y < self.ui.tx_bounds.1
            && self.ui.controls.hit_at(x, y).is_none()
            && !self.ed.contains(x, y);
        if on_link != self.ui.links.hand || in_tx_text != self.ui.links.text_cursor {
            self.ui.links.hand = on_link;
            self.ui.links.text_cursor = in_tx_text;
            if let Some(window) = &self.window {
                let icon = if on_link {
                    winit::window::CursorIcon::Pointer
                } else if in_tx_text {
                    winit::window::CursorIcon::Text
                } else {
                    winit::window::CursorIcon::Default
                };
                window.set_cursor(icon);
            }
        }
    }

    /// A stationary click with no Shift on a name that is there: the menu of a file, a folder, or a web address; the selected line is dropped. False for a click
    /// elsewhere, which keeps its other meanings.
    pub(crate) fn file_link_click(&mut self) -> bool {
        let _ = self.file_link_moved();
        if let Some(gone) = self.ui.links.gone.take() {
            self.ui.flash = Some(format!("There is no file at {gone} (any more)."));
            self.dirty = true;
            return true;
        }
        let Some(h) = self.ui.links.hover.clone() else { return false };
        match h.kind {
            Kind::Web => self.web_menu_open(h.name),
            Kind::Folder => self.folder_menu_open(h.path),
            Kind::File => self.file_menu_open(h.path, h.line),
            Kind::Call => return false, // (the click is of the line: `call_link.rs`)
        }
        self.ui.links.hover = None;
        self.file_link_pointer();
        true
    }

    /// The menu of a folder's name (`M33-P73`), where the pointer is.
    pub(crate) fn folder_menu_open(&mut self, path: PathBuf) {
        let entry = |kind, label: &str| Item { kind, label: label.into() };
        let items = vec![
            entry(Line::OpenDir, "Open in Lico"),
            entry(Line::OpenExternal, "Open in file manager"),
            entry(Line::OpenTerminal, "Open terminal here"),
            entry(Line::CopyPath, "Copy path"),
        ];
        let at = (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32);
        self.ui.sel = None;
        self.ui.tx_sel = None;
        self.ui.tx_drag_anchor = None;
        self.ui.chatmenu = Some(ChatMenu { at, items, file: Some((path, None)), ..ChatMenu::default() });
        self.dirty = true;
    }

    /// A line of the folder menu (`OpenDir`, `OpenTerminal`; `OpenExternal` and `CopyPath` share `file_menu_run`).
    pub(crate) fn folder_menu_run(&mut self, kind: Line, path: &Path) {
        let text = path.to_string_lossy().into_owned();
        match kind {
            Line::OpenDir => self.files_open_at(&text),
            Line::OpenTerminal => self.terminal_open(Some(text)),
            _ => self.file_menu_run(kind, path, None),
        }
        self.dirty = true;
    }

    /// The menu of a file's name, where the pointer is; `line` is the one the name carried.
    pub(crate) fn file_menu_open(&mut self, path: PathBuf, line: Option<u32>) {
        let entry = |kind, label: &str| Item { kind, label: label.into() };
        let mut items = vec![
            entry(Line::OpenFile, "Open file"),
            entry(Line::OpenExternal, "Open externally"),
            entry(Line::OpenFolder, "Open folder"),
            entry(Line::CopyPath, "Copy path"),
        ];
        let runs = runnable::command(&path).is_some();
        if runs {
            items[0].label = "Show as text".into();
            items.insert(0, entry(Line::Run, runnable::RUN));
        }
        let at = (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32);
        self.ui.sel = None; // (the press selected the line the name is on)
        self.ui.tx_sel = None;
        self.ui.tx_drag_anchor = None;
        self.ui.chatmenu = Some(ChatMenu { at, items, file: Some((path, line)), since: runs.then(Instant::now), ..ChatMenu::default() });
        self.dirty = true;
    }

    /// A line of that menu.
    pub(crate) fn file_menu_run(&mut self, kind: Line, path: &Path, line: Option<u32>) {
        let text = path.to_string_lossy().into_owned();
        let name = path.file_name().map_or_else(|| text.clone(), |n| n.to_string_lossy().into_owned());
        let dir = path.parent().map_or_else(|| "/".to_string(), |d| d.to_string_lossy().into_owned());
        match kind {
            Line::CopyPath => {
                self.copy_text(text);
                self.ui.flash = Some("Path copied.".into());
            }
            Line::OpenExternal => self.sidebar_open_external(&text, &name),
            Line::OpenFolder => {
                self.files_open_at(&dir);
                self.files_point_at(&name);
            }
            _ if super::super::imagepeek::is_picture(path) || (line.is_none() && opens_outside(&text)) => self.sidebar_open_external(&text, &name),
            _ if self.files_read_on(&text, line) => {}
            _ => {
                self.files_open_preview_from(None, &dir, &text, false);
                if let Some(n) = line {
                    self.files_preview_to_line(n);
                }
            }
        }
        self.dirty = true;
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/filelink_tests.rs"]
mod filelink_tests;

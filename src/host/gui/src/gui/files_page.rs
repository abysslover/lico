//! A file shown in the files window (`M33`): Markdown is laid out as it is meant to be read by `lico-markdown`, any other text is shown as it is written, and Markdown too when the person asks for it.
//! A link of the page is followed from here: a heading of the same page, another file (which asks what to open, as a file's name in a conversation does) or a web address (which asks where). A file
//! that was reached by a link has the one before it to go back to. What a page says is data: nothing opens before the person presses it, and only the kinds of address named here open at all.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use lico_gui_filelist::is_markdown;
use lico_markdown::{lay as md_lay, parse as md_parse, Ink};
use serde_json::{json, Value};

use super::super::controls::FileSpot;
use super::super::editor::{hidden, wide};
use super::super::ui::filelink::weblink::{place, Place};
use super::super::ui::filelink::{plain, position, probe, resolve, Kind};
use super::super::App;
use super::files_render::{calc_page_size, wrap_preview, WIDE};
use super::files_ui::{Explorer, FilePreview};

/// The longest line of a page, in cells: longer ones are hard to read.
const WIDEST: usize = 110;
/// How long a press on a link waits for the machine to say whether the file is there: longer than the pointer over a name does, for here the person is told when it is not.
const PATIENCE: Duration = Duration::from_millis(700);
/// How many files one can go back through.
const KEPT: usize = 50;

/// Where a file that is being opened is to be shown from.
#[derive(Clone, Debug, PartialEq)]
pub enum Land {
    Line(u32),
    Heading(String),
    /// The row it was left at, and whether it was shown as it is written.
    Row(usize, bool),
}

pub(in crate::gui) fn cells(c: char) -> usize {
    if hidden(c) {
        0
    } else if wide(c) {
        2
    } else {
        1
    }
}

/// The name a link gives a heading: its words in small letters with a stroke for each space and without the other marks.
fn slug(words: &str) -> String {
    words.trim().chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).flat_map(char::to_lowercase).map(|c| if c == ' ' { '-' } else { c }).collect()
}

impl FilePreview {
    pub(crate) fn new(reply: &Value, path: &str, cols: usize) -> Self {
        let said = |key: &str, or: &str| reply[key].as_str().unwrap_or(or).to_string();
        let binary = reply["binary"] == json!(true);
        let full_path = said("path", path);
        let fallback_cwd = Path::new(&full_path).parent().map_or_else(|| "/".to_string(), |d| d.to_string_lossy().into_owned());
        let text = if binary { String::new() } else { said("text", "") };
        let name = said("name", path.rsplit('/').next().unwrap_or(path));
        let parsed = (!binary && is_markdown(&name)).then(|| md_parse(&text));
        let mut pv = Self {
            path: full_path,
            cwd: said("cwd", &fallback_cwd),
            name,
            ssh_host: String::new(),
            size: reply["size"].as_u64().unwrap_or(0),
            mtime: reply["mtime"].as_u64(),
            binary,
            truncated: reply["truncated"] == json!(true),
            saved_text: text.clone(),
            text,
            written: false,
            parsed,
            shape: None,
            lines: Vec::new(),
            from: Vec::new(),
            cols,
            top: 0,
            editing: false,
            dirty: false,
            saving: false,
            edit_top: 0,
            edit_buf: None,
            edit_warn_esc: false,
            edit_geom: Default::default(),
            rich_geom: Default::default(),
            rich_stamp: 0,
        };
        pv.lay(cols);
        pv
    }

    /// Re-parses the Markdown AST after `text` changes (never called on resize-only relayout).
    pub(super) fn reparse(&mut self) {
        self.parsed = self.is_page().then(|| md_parse(&self.text));
    }

    /// The file can be shown as a page.
    pub(super) fn is_page(&self) -> bool {
        !self.binary && is_markdown(&self.name)
    }

    /// The rows for a window of `cols` cells; the line of the file that was at the top stays there.
    pub(super) fn lay(&mut self, cols: usize) {
        let line = self.from.get(self.top).copied().unwrap_or(0);
        self.cols = cols;
        let room = if cols == 0 { WIDE } else { cols.saturating_sub(1).min(WIDEST) };
        self.shape = if self.is_page() && !self.written {
            if self.parsed.is_none() {
                self.parsed = Some(md_parse(&self.text));
            }
            self.parsed.as_ref().map(|ast| md_lay(ast, room, cells))
        } else {
            None
        };
        (self.from, self.lines) = match &self.shape {
            _ if self.binary => (Vec::new(), Vec::new()),
            Some(shape) => shape.rows.iter().map(|r| (r.line, r.text(cells))).unzip(),
            None => wrap_preview(&self.text, cols).into_iter().unzip(),
        };
        self.top = self.row_at(line);
    }

    /// The first row of the line `line` (the first is 0), or of the last one before it that has a row.
    pub(super) fn row_at(&self, line: usize) -> usize {
        let past = self.from.partition_point(|l| *l <= line);
        past.checked_sub(1).map_or(0, |at| self.from.partition_point(|l| *l < self.from[at]))
    }

    /// The first row on the screen is never past the last page.
    pub(super) fn hold(&mut self, page: usize) {
        self.top = self.top.min(self.lines.len().saturating_sub(page));
    }

    /// The row of the heading a link calls `name`; the second of two alike is `name-1`.
    fn heading(&self, name: &str) -> Option<usize> {
        let (rows, want) = (&self.shape.as_ref()?.rows, slug(&plain(name)));
        let (mut seen, mut at) = (HashMap::<String, usize>::new(), 0);
        while at < rows.len() {
            let same = &rows[at..at + rows[at..].iter().take_while(|r| r.line == rows[at].line).count()];
            if same[0].pieces.iter().any(|p| matches!(p.style.ink, Ink::Head(_))) {
                let words = same.iter().map(|r| r.text(cells).trim().to_string()).collect::<Vec<_>>().join(" ");
                let base = slug(&words);
                let nth = seen.entry(base.clone()).or_default();
                if want == if *nth == 0 { base } else { format!("{base}-{nth}") } {
                    return Some(at);
                }
                *nth += 1;
            }
            at += same.len();
        }
        None
    }
}

impl Explorer {
    /// The file the host sent is shown; the one that was shown already stays where it was, and one that was opened by a link begins where the link goes.
    pub(crate) fn take_preview(&mut self, reply: &Value, path: &str, cols: usize, page: usize) {
        let mut pv = FilePreview::new(reply, path, cols);
        pv.ssh_host = self.ssh_host.clone().unwrap_or_default();
        let again = self.preview.take().filter(|old| old.path == pv.path).map(|old| Land::Row(old.top, old.written));
        match self.land.take().or(again) {
            Some(Land::Line(n)) => pv.top = pv.row_at(n.max(1) as usize - 1),
            Some(Land::Heading(name)) => pv.top = pv.heading(&name).unwrap_or(0),
            Some(Land::Row(top, written)) => {
                if written {
                    pv.written = true;
                    pv.lay(cols);
                }
                pv.top = top;
            }
            None => {}
        }
        pv.hold(page);
        self.preview = Some(pv);
        self.load_count += 1;
    }

    /// The file a link goes to was not there to be read: the one that is shown is not one to go back to.
    pub(super) fn not_taken(&mut self) {
        self.land = None;
        if self.preview.as_ref().is_some_and(|pv| self.read.last().is_some_and(|r| r.0 == pv.path)) {
            self.read.pop();
        }
    }
}

/// Where a link of a page goes.
#[derive(Debug, PartialEq)]
enum Goal {
    Heading(String),
    Web(String),
    Mail(String),
    File { path: String, line: Option<u32>, heading: Option<String> },
    /// An address of a kind that is not opened.
    Unknown(String),
}

fn goal(to: &str) -> Goal {
    if let Some(name) = to.strip_prefix('#') {
        return Goal::Heading(name.to_string());
    }
    if to.starts_with("//") {
        return Goal::Web(format!("https:{to}"));
    }
    let kind = to.split_once(':').filter(|(kind, _)| kind.len() > 1 && kind.starts_with(|c: char| c.is_ascii_alphabetic()) && kind.bytes().all(|b| b.is_ascii_alphanumeric() || b"+-".contains(&b)));
    let path = match kind.map(|(kind, rest)| (kind.to_ascii_lowercase(), rest)) {
        Some((kind, _)) if kind == "http" || kind == "https" => return Goal::Web(to.to_string()),
        Some((kind, _)) if kind == "mailto" => return Goal::Mail(to.to_string()),
        Some((kind, rest)) if kind == "file" => rest.strip_prefix("//").map_or(rest, |p| p.strip_prefix("localhost").unwrap_or(p)),
        // (`Makefile:12` is a file and its line)
        Some((kind, rest)) if !rest.starts_with(|c: char| c.is_ascii_digit()) => return Goal::Unknown(kind),
        _ => to,
    };
    let (len, line, _) = position(path);
    let (path, heading) = match path[..len].split_once('#').filter(|_| line.is_none()) {
        Some((path, name)) => (path, Some(name.to_string())),
        None => (&path[..len], None),
    };
    Goal::File { path: path.to_string(), line, heading }
}

/// A path without `.` and `..`.
fn tidy(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    out
}

impl App {
    /// Body row stop index when `files_page_paint` or `files_edit_paint` covers the preview region opaquely.
    pub(crate) fn covered_preview_rows(&self) -> Option<usize> {
        let pv = self.files_ref()?.preview.as_ref()?;
        let ps = calc_page_size(self.ui.panel_rows);
        if pv.editing {
            Some(2 + ps)
        } else if pv.shape.is_some() {
            Some(2 + pv.lines.len().saturating_sub(pv.top).min(ps))
        } else {
            None
        }
    }

    /// True when the preview renders the dedicated Markdown formatting toolbar in row 1 (`M33-P103`).
    pub(crate) fn preview_toolbar_row(&self) -> bool {
        self.files_ref().and_then(|ex| ex.preview.as_ref()).is_some_and(|pv| pv.is_page() && !pv.written)
    }

    /// A file that is shown is laid out again when the window has become wider or narrower.
    pub(crate) fn files_fit(&mut self) {
        let (cols, page) = (self.files_row_cols(), calc_page_size(self.ui.panel_rows));
        if let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()).filter(|pv| pv.cols != cols) {
            pv.lay(cols);
            pv.hold(page);
        }
    }

    /// A press on a place of the window while a file is shown in it.
    pub(super) fn files_page_spot(&mut self, spot: FileSpot) {
        let _ = self.files_hover(&None); // (what is under the pointer after it is another thing)
        match spot {
            FileSpot::Back => {
                if !self.files_edit_escape() {
                    self.files_leave_preview();
                }
            }
            FileSpot::Shape => {
                let page = calc_page_size(self.ui.panel_rows);
                let sync_rich = if let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()).filter(|pv| pv.is_page()) {
                    if pv.editing {
                        if let Some(ed) = pv.edit_buf.as_ref() {
                            pv.text = ed.text().to_string();
                            pv.rich_stamp = ed.stamp().wrapping_sub(1);
                        }
                    }
                    pv.written = !pv.written;
                    if pv.editing && !pv.written {
                        pv.reparse();
                    }
                    pv.lay(pv.cols);
                    pv.hold(page);
                    pv.editing && !pv.written
                } else {
                    false
                };
                if sync_rich {
                    self.files_rich_sync();
                }
            }
            FileSpot::Edit => self.files_edit_toggle(),
            FileSpot::Save => self.files_edit_save(),
            FileSpot::Fmt(fmt) => self.files_rich_apply(fmt),
            FileSpot::Link(n) => self.files_link(n),
            _ => {}
        }
    }

    /// Where the link `n` of the page that is shown goes, as it is written there.
    pub(super) fn files_link_to(&self, n: usize) -> Option<&str> {
        self.files_ref()?.preview.as_ref()?.shape.as_ref()?.links.get(n).map(String::as_str)
    }

    fn files_link(&mut self, n: usize) {
        let Some(to) = self.files_link_to(n).map(str::to_string) else { return };
        let Some((shown, far)) = self.files_ref().and_then(|ex| Some((ex.preview.as_ref()?.path.clone(), ex.ssh_host.is_some()))) else { return };
        match goal(&to) {
            Goal::Heading(name) => {
                let page = calc_page_size(self.ui.panel_rows);
                let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()) else { return };
                match if name.is_empty() { Some(0) } else { pv.heading(&name) } {
                    Some(row) => {
                        pv.top = row;
                        pv.hold(page);
                        self.files_say(String::new());
                    }
                    None => self.files_say(format!("This page has no heading {}.", plain(&name))),
                }
            }
            Goal::Web(url) if far && place(&url) == (Place::Here { local: true }) => self.files_say(format!("{url} is an address of the other computer.")),
            Goal::Web(url) => self.web_menu_open(url),
            Goal::Mail(url) => self.sidebar_open_external(&url, &url),
            Goal::Unknown(kind) => self.files_say(format!("Lico does not open addresses of the kind {kind}:")),
            Goal::File { path, line, heading } => self.files_link_file(&path, line, heading, &shown, far),
        }
    }

    /// A link to a file, which is named from the folder of the one that is shown.
    fn files_link_file(&mut self, to: &str, line: Option<u32>, heading: Option<String>, shown: &str, far: bool) {
        let dir = Path::new(shown).parent().map_or_else(|| "/".to_string(), |d| d.to_string_lossy().into_owned());
        let home = std::env::var("HOME").ok().filter(|_| !far).unwrap_or_default();
        let places: Vec<PathBuf> = [to.to_string(), plain(to)].iter().filter_map(|p| resolve(p, &dir, &home)).map(|p| tidy(&p)).collect();
        let found = if far { places.last().map(|p| (p.clone(), Kind::File)) } else { places.iter().find_map(|p| Some((p.clone(), self.ui.links.ask(p, Instant::now(), PATIENCE, probe)?))) };
        let Some((path, kind)) = found else { return self.files_say(format!("There is no file at {}, or its disk does not answer.", places.last().map_or_else(|| to.to_string(), |p| p.to_string_lossy().into_owned()))) };
        let text = path.to_string_lossy().into_owned();
        if let Some(ex) = self.files_mut() {
            ex.asked = heading.map(|name| (text.clone(), name));
        }
        match kind {
            _ if far => {
                self.files_read_on(&text, line);
            }
            Kind::Folder => self.files_go(&text, |ex, to| {
                let from = ex.cwd.clone();
                ex.trail.went(&from, to);
            }),
            _ => self.file_menu_open(path, line),
        }
    }

    /// Another file takes the place of the one that is shown, which is the one to go back to. False when no file is shown in the files window.
    pub(crate) fn files_read_on(&mut self, path: &str, line: Option<u32>) -> bool {
        let Some(ex) = self.files_mut() else { return false };
        let Some(from) = ex.preview.as_ref().map(|pv| (pv.path.clone(), pv.top, pv.written)) else { return false };
        let heading = ex.asked.take().filter(|(of, _)| of == path).map(|(_, name)| Land::Heading(name));
        ex.land = line.map(Land::Line).or(heading);
        ex.read.push(from);
        if ex.read.len() > KEPT {
            ex.read.remove(0);
        }
        if !self.files_load_preview(path, false) {
            if let Some(ex) = self.files_mut() {
                ex.not_taken();
            }
        }
        true
    }

    /// Back to the file a link was followed from. False when there is none.
    pub(super) fn files_read_back(&mut self) -> bool {
        let Some(ex) = self.files_mut() else { return false };
        let Some((path, top, written)) = ex.read.pop() else { return false };
        ex.land = Some(Land::Row(top, written));
        if !self.files_load_preview(&path, false) {
            if let Some(ex) = self.files_mut() {
                ex.land = None;
            }
        }
        true
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/files_page_tests.rs"]
mod tests;

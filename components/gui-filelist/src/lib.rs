//! The model of a window that lists the files of a folder (`M32`), without pixels, a window or a file system: the caller reads the folder and draws. Every function is a plain rule that a test can
//! ask; the small states (`Trail`, `Order`, `Press`) are what such a window remembers.

use std::cmp::Ordering;
use std::time::{Duration, Instant};

/// Two presses on one entry within this time are a double click.
pub const DOUBLE: Duration = Duration::from_millis(500);

/// The picture an entry is shown with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Folder,
    Text,
    Picture,
    Film,
    Sound,
    Archive,
    Web,
    Program,
    /// A link that leads nowhere, or something that is neither a file nor a folder.
    Broken,
    /// Any other file.
    Other,
}

/// What opening an entry does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opening {
    /// The window goes into the folder.
    Enter,
    /// The window shows it itself.
    Here,
    /// The program the system has for it.
    System,
    /// It cannot be opened, and why.
    Not(&'static str),
}

fn ending(name: &str) -> String {
    name.rsplit_once('.').filter(|(stem, _)| !stem.is_empty()).map_or_else(String::new, |(_, e)| e.to_ascii_lowercase())
}

/// A Markdown text by its name.
pub fn is_markdown(name: &str) -> bool {
    matches!(ending(name).as_str(), "md" | "markdown")
}

/// The picture of an entry: `kind` is what the host says it is (`dir`, `file`, `link`).
pub fn sort_of(kind: &str, name: &str) -> Sort {
    match kind {
        "dir" => return Sort::Folder,
        "file" => {}
        _ => return Sort::Broken,
    }
    match ending(name).as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico" | "tif" | "tiff" | "avif" | "heic" => Sort::Picture,
        "mp4" | "webm" | "mkv" | "mov" | "avi" => Sort::Film,
        "mp3" | "wav" | "ogg" | "flac" | "m4a" | "aac" => Sort::Sound,
        "zip" | "tar" | "gz" | "tgz" | "bz2" | "tbz2" | "xz" | "txz" | "zst" | "7z" | "rar" => Sort::Archive,
        "html" | "htm" | "xhtml" => Sort::Web,
        "sh" | "exe" | "appimage" | "deb" | "rpm" | "dmg" | "so" | "dll" | "dylib" | "wasm" => Sort::Program,
        "txt" | "md" | "markdown" | "rst" | "log" | "csv" | "tsv" | "json" | "jsonl" | "toml" | "yaml" | "yml" | "xml" | "ini" | "conf" | "cfg" | "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "c" | "h" | "cpp" | "hpp"
        | "java" | "go" | "rb" | "r" | "sql" | "css" | "lock" | "tex" | "pdf" | "doc" | "docx" | "odt" | "rtf" | "epub" => Sort::Text,
        _ => Sort::Other,
    }
}

/// What opening an entry does; `far`: it is on another computer, whose files the programs of this one cannot open; `outside`: it is no text.
pub fn opening(kind: &str, name: &str, outside: bool, far: bool) -> Opening {
    match kind {
        "dir" => Opening::Enter,
        "file" if far && outside => Opening::Not("it is on another computer, and only text can be shown from there"),
        "file" if far || is_markdown(name) => Opening::Here,
        "file" => Opening::System,
        _ => Opening::Not("the link leads nowhere, or it is no file"),
    }
}

/// One part of a path that can be pressed: its words and the folder it stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crumb {
    pub label: String,
    pub path: String,
}

/// The parts of the absolute path `cwd`, the root first. The person's home folder is one part, `Home`, and what is above it is not shown.
pub fn crumbs(cwd: &str, home: Option<&str>) -> Vec<Crumb> {
    let home = home.map(|h| h.trim_end_matches('/')).filter(|h| !h.is_empty() && (cwd == *h || cwd.strip_prefix(h).is_some_and(|r| r.starts_with('/'))));
    let (mut at, rest, first) = match home {
        Some(h) => (h.to_string(), &cwd[h.len()..], Crumb { label: "Home".into(), path: h.to_string() }),
        None => (String::new(), cwd, Crumb { label: "/".into(), path: "/".into() }),
    };
    let mut out = vec![first];
    for name in rest.split('/').filter(|n| !n.is_empty()) {
        at = format!("{at}/{name}");
        out.push(Crumb { label: name.to_string(), path: at.clone() });
    }
    out
}

/// Which parts of a path are shown when all of them do not fit: the index of the first one, so that those from it on, each `widths[i]` wide with `gap` after it, take no more than `room`. The last part
/// is always shown.
pub fn fit(widths: &[f32], gap: f32, room: f32) -> usize {
    let mut used = 0.0;
    for i in (0..widths.len()).rev() {
        used += widths[i] + gap;
        if used > room {
            return (i + 1).min(widths.len() - 1);
        }
    }
    0
}

/// When something was changed, in words that are read at a glance: the clock for today and yesterday, the date before that; nothing when it is not known. `offset` is the seconds east of UTC.
pub fn changed(at: Option<i64>, now: i64, offset: i64) -> String {
    let Some(at) = at else { return String::new() };
    let c = lico_util::time::civil(at, offset);
    let day = |t: i64| (t + offset).div_euclid(86_400);
    match day(now) - day(at) {
        0 => format!("Today {:02}:{:02}", c.hour, c.minute),
        1 => format!("Yesterday {:02}:{:02}", c.hour, c.minute),
        _ => format!("{:04}-{:02}-{:02}", c.year, c.month, c.day),
    }
}

/// The column the list is in the order of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Column {
    #[default]
    Name,
    Size,
    Changed,
}

impl Column {
    pub const ALL: [Column; 3] = [Column::Name, Column::Size, Column::Changed];
}

/// The order of the list: by a column, `down` for the other way round. Folders always come before files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Order {
    pub by: Column,
    pub down: bool,
}

/// What the order looks at.
pub struct Facts<'a> {
    pub name: &'a str,
    pub folder: bool,
    pub size: u64,
    pub changed: Option<i64>,
}

impl Order {
    /// The heading of `column` was pressed: the list is ordered by it (the biggest and the newest first), or the other way round when it already was.
    pub fn press(&mut self, column: Column) {
        *self = if self.by == column { Order { by: column, down: !self.down } } else { Order { by: column, down: column != Column::Name } };
    }

    /// The order of two entries; what is alike in the column goes by its name.
    pub fn compare(&self, a: &Facts, b: &Facts) -> Ordering {
        let name = || a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.name.cmp(b.name));
        let way = |o: Ordering| if self.down { o.reverse() } else { o };
        b.folder.cmp(&a.folder).then_with(|| match self.by {
            Column::Name => way(name()),
            Column::Size => way(a.size.cmp(&b.size)).then_with(name),
            Column::Changed => way(a.changed.cmp(&b.changed)).then_with(name),
        })
    }
}

/// How many folders are remembered each way.
const KEPT: usize = 100;

/// The folders the window has been in, for the buttons back and forward.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Trail {
    behind: Vec<String>,
    ahead: Vec<String>,
}

impl Trail {
    /// The window goes from one folder to another by a press on a folder (not by back or forward).
    pub fn went(&mut self, from: &str, to: &str) {
        if from == to || from.is_empty() {
            return;
        }
        self.behind.push(from.to_string());
        if self.behind.len() > KEPT {
            self.behind.remove(0);
        }
        self.ahead.clear();
    }

    pub fn can_back(&self) -> bool {
        !self.behind.is_empty()
    }

    pub fn can_forward(&self) -> bool {
        !self.ahead.is_empty()
    }

    /// The folder to go back to from `now`, which can then be come back to.
    pub fn back(&mut self, now: &str) -> Option<String> {
        let to = self.behind.pop()?;
        self.ahead.push(now.to_string());
        Some(to)
    }

    /// The folder to go forward to from `now`.
    pub fn forward(&mut self, now: &str) -> Option<String> {
        let to = self.ahead.pop()?;
        self.behind.push(now.to_string());
        Some(to)
    }
}

/// The first line shown when `total` lines are moved by `by` from `top` with `page` lines on the screen: never past the last page.
pub fn scrolled(top: usize, by: isize, total: usize, page: usize) -> usize {
    top.saturating_add_signed(by).min(total.saturating_sub(page.max(1)))
}

/// The first line shown so that line `cursor` is on the screen, moved as little as possible.
pub fn following(top: usize, cursor: usize, total: usize, page: usize) -> usize {
    let page = page.max(1);
    scrolled(top.clamp((cursor + 1).saturating_sub(page), cursor), 0, total, page)
}

/// Where the thumb of the scroll bar stands in a bar `height` high (its top and its end), at least `least` high; none when all lines are on the screen.
pub fn thumb(top: usize, total: usize, page: usize, height: f32, least: f32) -> Option<(f32, f32)> {
    if page == 0 || total <= page || height <= least {
        return None;
    }
    let h = (height * page as f32 / total as f32).max(least);
    let y = (height - h) * (top as f32 / (total - page) as f32).min(1.0);
    Some((y, y + h))
}

/// The last press on an entry, to know a double click.
#[derive(Clone, Debug, Default)]
pub struct Press {
    last: Option<(Instant, String)>,
}

impl Press {
    /// A press on `name` at `now`: whether it is the second of a double click. A third press begins anew.
    pub fn on(&mut self, name: &str, now: Instant) -> bool {
        let second = self.last.as_ref().is_some_and(|(at, last)| last == name && now.saturating_duration_since(*at) < DOUBLE);
        self.last = (!second).then(|| (now, name.to_string()));
        second
    }

    pub fn forget(&mut self) {
        self.last = None;
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

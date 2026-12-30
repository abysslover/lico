//! `M31-P20`: the look of the window from a file that is read while it runs, `look.json` in the folder of the state: `{"colors": {"#101418": "#0b0e12"}, "line_gap": 2}`. A change is seen within a
//! second and needs no build and no new start; without the file the window looks as it is made. `colors` says for a colour of the program the one to paint in its place, `line_gap` how many pixels
//! more (0 to 12) stand between two lines. The words of the window are not in it: what a button says and what it does must not come apart through a file.
//!
//! The file is looked at when the host says its status, about once a second (`stat`, no more while it is the same). One that cannot be used changes nothing, and the window says why, once.

use lico_os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use lico_gui_primitives::look::{parse, Table};
use serde_json::{json, Value};

use super::App;

const NAME: &str = "look.json";
const LARGEST: u64 = 64 * 1024;
const MOST_GAP: u64 = 12;

/// What a file is known by: its number, its size and when it was written.
type Stamp = (u64, u64, i64, i64);

#[derive(Default)]
pub(crate) struct Look {
    pub(crate) colors: Rc<Table>,
    pub(crate) line_gap: u8,
    seen: Option<Stamp>,
    /// How often another file was taken up, for the account of the window.
    read: u64,
    trouble: Option<String>,
}

/// The folder of the state, as the window gives it to the host it starts (`update.rs`).
pub(super) fn state_folder() -> Option<PathBuf> {
    let state = std::env::var("XDG_STATE_HOME").ok().map(PathBuf::from).or_else(|| std::env::var("HOME").ok().map(|home| Path::new(&home).join(".local/state")));
    state.map(|state| state.join("lico"))
}

fn stamp(path: &Path) -> Option<Stamp> {
    let of = std::fs::metadata(path).ok()?;
    Some((of.ino(), of.size(), of.mtime(), of.mtime_nsec()))
}

/// The colours and the gap of a file, or why it cannot be used.
fn read(path: &Path) -> Result<(Table, u8), String> {
    let of = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if !of.is_file() || of.size() > LARGEST {
        return Err(format!("it is not a file of at most {} KiB", LARGEST / 1024));
    }
    if of.mode() & 0o022 != 0 {
        return Err("others may write it (chmod 600)".into());
    }
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    said(&serde_json::from_str(&text).map_err(|e| format!("it is not JSON: {e}"))?)
}

fn said(value: &Value) -> Result<(Table, u8), String> {
    let (mut colors, mut gap) = (Table::new(), 0);
    for (key, value) in value.as_object().ok_or("it is not an object")? {
        match key.as_str() {
            "colors" => {
                for (from, to) in value.as_object().ok_or("colors is not an object")? {
                    let to = to.as_str().unwrap_or("");
                    let pair = parse(from).zip(parse(to)).ok_or_else(|| format!("a colour is written #1a2b3c, not {from:?}: {to:?}"))?;
                    colors.insert(pair.0, pair.1);
                }
            }
            "line_gap" => gap = value.as_u64().filter(|n| *n <= MOST_GAP).ok_or_else(|| format!("line_gap is a whole number from 0 to {MOST_GAP}"))? as u8,
            other => return Err(format!("it knows colors and line_gap, not {other:?}")),
        }
    }
    Ok((colors, gap))
}

impl App {
    /// The host said its status: the file is looked at, and read when it is another one than the last time.
    pub(crate) fn look_follow(&mut self) {
        if let Some(folder) = state_folder() {
            self.look_read(&folder.join(NAME));
        }
    }

    fn look_read(&mut self, path: &Path) {
        let now = stamp(path);
        if now == self.ui.look.seen {
            return;
        }
        self.ui.look.seen = now;
        self.ui.look.read += 1;
        let found = if now.is_some() { read(path) } else { Ok((Table::new(), 0)) };
        self.ui.look.trouble = None;
        match found {
            Ok((colors, gap)) => {
                self.ui.look.colors = Rc::new(colors);
                if gap != self.ui.look.line_gap {
                    self.ui.look.line_gap = gap;
                    self.text_size_changed();
                }
            }
            Err(why) => {
                self.ui.flash = Some(format!("{NAME} is not used: {why}."));
                self.ui.look.trouble = Some(why);
            }
        }
        self.ui.composed = None; // the kept frame is of the other look
        self.dirty = true;
    }

    pub(crate) fn look_json(&self) -> Value {
        json!({"colors": self.ui.look.colors.len(), "line_gap": self.ui.look.line_gap, "trouble": self.ui.look.trouble, "read": self.ui.look.read})
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/look_tests.rs"]
mod tests;

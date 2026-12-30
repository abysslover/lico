//! What stands in the input boxes and was not sent outlives the window (M33-P19, the owner's words of 2026-12-27: "채팅창에 적힌 글이라도 일단 다음 세션 시작할 때 복원되어서 그 상태 그대로 재현되는 걸
//! 바라기는 함"): the text of each tab and the place of its cursor, in `drafts.json` of the state's folder, a file of the person alone (0600).
//!
//! It is written when a draft became another one, looked at when the host says its status (about once a second), and once more when the window ends; it is read once, before the first tab is shown.
//! What a form or a sign-in is typing is in the box too while a panel is open, and is never written: the draft of the tab lies aside then (`Panel::stash`), and that one is. Two windows share the
//! file: each writes only the drafts that changed in it. A pasted picture is not kept.

use std::collections::BTreeMap;
use lico_os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use super::App;

const NAME: &str = "drafts.json";
/// More than the boxes of any window hold; a longer file is not one of ours.
const LARGEST: u64 = 16 * 1024 * 1024;

/// The tab (a session or a call) -> its text and the cursor in it, in bytes.
type All = BTreeMap<String, (String, usize)>;

#[derive(Default)]
pub(crate) struct Drafts {
    /// None: this window keeps none (a test that made no file for it).
    path: Option<PathBuf>,
    /// The drafts as this window wrote or read them last.
    known: All,
}

fn read(path: &Path) -> All {
    let fits = std::fs::metadata(path).is_ok_and(|of| of.is_file() && of.len() <= LARGEST);
    fits.then(|| std::fs::read(path).ok()).flatten().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// The whole file anew, beside the old one and then in its place: a window that ends in the middle leaves the old one whole.
fn write(path: &Path, all: &All) -> std::io::Result<()> {
    if all.is_empty() {
        return match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let beside = path.with_extension(format!("{}.new", std::process::id()));
    let mut file = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&beside)?;
    std::io::Write::write_all(&mut file, &serde_json::to_vec(all)?)?;
    std::fs::rename(&beside, path)
}

impl App {
    /// The drafts of the last time, laid aside for their tabs: each comes into the box when its tab is shown.
    pub(crate) fn drafts_read(&mut self, path: PathBuf) {
        let all = read(&path);
        for (tab, (text, cursor)) in &all {
            self.ed.lay_aside(tab, text, *cursor);
        }
        self.ui.drafts = Drafts { path: Some(path), known: all };
    }

    /// What stands in the boxes now. An address that is being typed (`browser:`) is no draft of a conversation.
    fn drafts_now(&self) -> All {
        let shown = self.prompt_target_id();
        let mut all: All = self.ed.laid_aside().map(|(tab, text, cursor)| (tab.to_string(), (text.to_string(), cursor))).collect();
        match self.ui.panel.as_ref() {
            Some(panel) => drop(all.insert(shown, (panel.stash.shown().0.to_string(), panel.stash.shown().1))),
            None => {
                let (mut text, mut cursor) = (self.ed.text().to_string(), self.ed.cursor());
                text.insert_str(cursor, &self.preedit); // a syllable that is still being composed
                cursor += self.preedit.len();
                all.insert(shown, (text, cursor));
            }
        }
        all.retain(|tab, (text, _)| !text.is_empty() && !tab.is_empty() && !tab.starts_with("browser:"));
        all
    }

    /// Writes what became another draft since the last time; nothing while all are the same.
    pub(crate) fn drafts_keep(&mut self) {
        let Some(path) = self.ui.drafts.path.clone() else { return };
        let now = self.drafts_now();
        if now == self.ui.drafts.known {
            return;
        }
        let mut all = read(&path);
        all.retain(|tab, _| now.contains_key(tab) || !self.ui.drafts.known.contains_key(tab));
        for (tab, draft) in now.iter().filter(|(tab, draft)| self.ui.drafts.known.get(*tab) != Some(draft)) {
            all.insert(tab.clone(), draft.clone());
        }
        if write(&path, &all).is_ok() {
            self.ui.drafts.known = now; // else: tried again the next time
        }
    }
}

/// The file of this window's drafts.
pub(super) fn file() -> Option<PathBuf> {
    super::look::state_folder().map(|folder| folder.join(NAME))
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/drafts_tests.rs"]
mod tests;

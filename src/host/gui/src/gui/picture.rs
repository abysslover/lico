//! Inline streaming image paste and capture (`M37` Slice 5).
//!
//! Ctrl+V in an open chat asks for clipboard text first; only when there is no text does it stream `image/png`, `image/jpeg`, or `image/webp`
//! directly into the session's image store (`<project>/.lico/images/image_NNNNNNNN.<ext>`, or `<state>/images/...` for scratch/Bot/SSH) with
//! zero forced downscaling and zero full-image RAM buffer. A `.thumbs/image_NNNNNNNN.png` sidecar is generated asynchronously off the UI thread,
//! and the atomic 16-byte token `[image_NNNNNNNN]` is inserted inline at the editor cursor.

use std::path::{Path, PathBuf};
use std::time::Duration;

use lico_host_guard::project_images::{self, SavedImage};
use lico_screen::clipboard::image_file::read_image_to_file;
use lico_screen::clipboard::{read_selection, ClipError, ReadLimits, Selection, Want};
use lico_screen::fit::{thumb_to_file, SOURCE_MAX, THUMB_MAX_SIDE};
use serde_json::Value;

use super::editor::Prompt;
use super::look::state_folder;
use super::ui::clip::fetch_selection;
use super::ui::reconnect::input_note;
use super::ui::Row;
use super::App;

/// Whole read deadline for a clipboard image paste.
const READ_TIME: Duration = Duration::from_secs(5);

const NO_PICTURES: &str = "This chat does not take pictures.";
const BAD_IMAGE: &str = "Paste refused: that is not a usable image.";
const FORMAT: &str = "Nothing to paste: only text and images (PNG, JPEG, WebP) can be pasted.";
const TIMEOUT: &str = "Paste: the owner of the selection did not answer.";
const NOTHING: &str = "Nothing to paste.";
const DISK_FULL: &str = "Could not save image: disk is full.";
const SAVE_FAILED: &str = "Could not save image.";

/// Zero-RAM `PictureStore` implementation (images live on disk as `[image_NNNNNNNN]` tokens, never buffered in GUI RAM).
#[derive(Default)]
pub(crate) struct Pictures;

impl Pictures {
    pub(crate) fn forget(&mut self, _session: &str) {}
    pub(crate) fn let_go(&mut self) {}
}

/// Answer delivered from a background paste, screen-capture, or multi-image drop thread.
pub(crate) enum Pasted {
    Text(Result<String, &'static str>),
    ImageFile { session: String, result: Result<SavedImage, &'static str> },
    ImageBatch { session: String, result: Result<Vec<SavedImage>, &'static str> },
}

/// Maps an I/O error while saving an image to a concise user-facing message (highlighting `ENOSPC`).
pub(crate) fn save_error_message(err: &std::io::Error) -> &'static str {
    if err.kind() == std::io::ErrorKind::StorageFull || err.raw_os_error() == Some(28) {
        DISK_FULL
    } else {
        SAVE_FAILED
    }
}

fn clip_error_message(err: &ClipError) -> &'static str {
    match err.reason {
        "timeout" => TIMEOUT,
        "bad_image" => BAD_IMAGE,
        "unsupported_format" => FORMAT,
        "disk_full" => DISK_FULL,
        "write_failed" if err.detail.to_ascii_lowercase().contains("no space") || err.detail.to_ascii_lowercase().contains("disk") => DISK_FULL,
        "write_failed" => SAVE_FAILED,
        _ => NOTHING,
    }
}

/// Resolves the Lico state directory (matching `hostd` / `look.rs`).
pub(crate) fn gui_state_dir() -> PathBuf {
    state_folder().unwrap_or_else(|| std::env::temp_dir().join("lico"))
}

/// Resolves the local image store directory for a session row (identical to `hostd::image_store::session_dir`).
pub(crate) fn image_dir_for_row(row: &Row) -> PathBuf {
    let state = gui_state_dir();
    project_images::session_images_dir(
        &state,
        &row.session,
        (!row.cwd.is_empty()).then_some(row.cwd.as_str()),
        (!row.worktree_repo.is_empty()).then_some(row.worktree_repo.as_str()),
        (!row.ssh_host.is_empty()).then_some(row.ssh_host.as_str()),
    )
}

/// Spawns a background thread to generate `.thumbs/image_NNNNNNNN.png` for a stored image file.
pub(crate) fn spawn_thumb(saved_path: PathBuf) {
    let Some(dst) = project_images::thumb_path_for(&saved_path) else { return };
    let Some(dir) = saved_path.parent().map(Path::to_path_buf) else { return };
    std::thread::spawn(move || {
        if project_images::ensure_thumbs_dir(&dir).is_ok() {
            let _ = thumb_to_file(&saved_path, &dst, THUMB_MAX_SIDE, THUMB_MAX_SIDE);
        }
    });
}

/// Paste thread work: reads text first; only when clipboard has no text and `image_target` is `Some((session, dir))`,
/// streams `image/png` / `image/jpeg` / `image/webp` straight to disk in `dir` with zero downscaling.
pub(super) fn fetch_pasted(display: Option<&str>, selection: &[u8], limit: usize, image_target: Option<(String, PathBuf)>) -> Pasted {
    let limits = ReadLimits { text_max: 0, image_max: SOURCE_MAX, deadline: READ_TIME };
    let want_image = image_target.is_some();
    let lists_no_text = want_image && matches!(read_selection(display, Selection::Clipboard, Want::Text, &limits), Err(e) if e.reason == "unsupported_format");
    if !lists_no_text {
        let text = fetch_selection(display, selection, limit);
        if !want_image || text != Err("empty") {
            return Pasted::Text(text);
        }
    }
    let Some((session, dir)) = image_target else {
        return Pasted::Text(Err("empty"));
    };
    let result = stream_clip_to_store(display, &dir, READ_TIME);
    Pasted::ImageFile { session, result }
}

fn stream_clip_to_store(display: Option<&str>, dir: &Path, deadline: Duration) -> Result<SavedImage, &'static str> {
    project_images::ensure_images_dir(dir).map_err(|e| save_error_message(&e))?;
    let temp = read_image_to_file(display, dir, deadline).map_err(|e| clip_error_message(&e))?;
    let saved = project_images::commit_temp(dir, &temp.temp_path).map_err(|e| save_error_message(&e))?;
    spawn_thumb(saved.path.clone());
    Ok(saved)
}

impl App {
    /// Local image store directory for `session`, if the session row is known.
    pub(crate) fn session_images_dir_for(&self, session: &str) -> Option<PathBuf> {
        self.row_of(session).map(image_dir_for_row)
    }

    /// Local image store directory for the currently open session.
    pub(crate) fn session_images_dir(&self) -> Option<PathBuf> {
        self.session_images_dir_for(&self.session)
    }

    /// Inserts one or more `[image_NNNNNNNN]` tokens inline at the editor cursor, cleanly spaced from surrounding text.
    pub(crate) fn insert_image_tokens(&mut self, tokens: &[String]) {
        if tokens.is_empty() {
            return;
        }
        let joined = tokens.join(" ");
        let cur = self.ed.cursor().min(self.ed.text().len());
        let text = self.ed.text();
        let need_before = cur > 0 && text[..cur].chars().next_back().is_some_and(|c| !c.is_whitespace());
        let need_after = cur < text.len() && text[cur..].chars().next().is_some_and(|c| !c.is_whitespace());
        let insert = format!("{}{joined}{}", if need_before { " " } else { "" }, if need_after { " " } else { "" });
        self.ed.paste(&insert);
        self.dirty = true;
    }

    /// Saves raw image bytes verbatim into the active session's image store and inserts its `[image_NNNNNNNN]` token at cursor.
    pub(crate) fn save_bytes_as_token(&mut self, bytes: &[u8]) -> Option<&'static str> {
        if !self.chat_takes_pictures() {
            return Some(NO_PICTURES);
        }
        let Some(dir) = self.session_images_dir() else { return Some(SAVE_FAILED) };
        match project_images::save_image_bytes(bytes, &dir) {
            Ok(saved) => {
                if self.ui.proxy.is_some() {
                    spawn_thumb(saved.path.clone());
                }
                self.insert_image_tokens(&[saved.token]);
                None
            }
            Err(e) => {
                let msg = if e.kind() == std::io::ErrorKind::InvalidData { BAD_IMAGE } else { save_error_message(&e) };
                if msg == DISK_FULL {
                    self.ui.flash = Some(msg.into());
                }
                Some(msg)
            }
        }
    }

    /// Handles the completion of a background paste, capture, or multi-image drop.
    pub(crate) fn on_paste_answer(&mut self, answer: Pasted) {
        match answer {
            Pasted::Text(result) => self.on_paste(result),
            Pasted::ImageFile { session, result } => self.on_image_file_paste(&session, result),
            Pasted::ImageBatch { session, result } => self.on_image_batch(&session, result),
        }
    }

    fn on_image_file_paste(&mut self, session: &str, result: Result<SavedImage, &'static str>) {
        self.ui.paste_pending = false;
        if !self.paste_allowed() || self.ui.panel.is_some() || self.session != session {
            return;
        }
        match result {
            Ok(saved) => self.insert_image_tokens(&[saved.token]),
            Err(why) => {
                if why == DISK_FULL {
                    self.ui.flash = Some(why.into());
                }
                self.ed.say(why);
            }
        }
        self.dirty = true;
    }

    fn on_image_batch(&mut self, session: &str, result: Result<Vec<SavedImage>, &'static str>) {
        if !self.paste_allowed() || self.ui.panel.is_some() || self.session != session {
            return;
        }
        match result {
            Ok(list) => {
                let tokens: Vec<String> = list.into_iter().map(|s| s.token).collect();
                self.insert_image_tokens(&tokens);
            }
            Err(why) => {
                if why == DISK_FULL {
                    self.ui.flash = Some(why.into());
                }
                self.ed.say(why);
            }
        }
        self.dirty = true;
    }

    pub(crate) fn capture_input_reason(&self) -> Option<&'static str> {
        if self.session.is_empty() {
            Some("no session is open")
        } else if !self.preedit.is_empty() {
            Some("finish composing text first")
        } else if self.ui.paste_pending {
            Some("a picture is already being read")
        } else if !self.chat_takes_pictures() {
            Some("this chat does not take pictures")
        } else {
            None
        }
    }

    /// Captures the whole screen off the UI thread, stores it in the session's image store, and inserts `[image_NNNNNNNN]`.
    pub(crate) fn capture_to_input(&mut self) {
        if self.ui.panel.is_some() || self.session.is_empty() || !self.preedit.is_empty() || self.ui.paste_pending {
            return;
        }
        if !self.chat_takes_pictures() {
            self.ed.say(NO_PICTURES);
            self.dirty = true;
            return;
        }
        let (Some(proxy), Some(dir)) = (self.ui.proxy.clone(), self.session_images_dir()) else { return };
        let session = self.session.clone();
        self.ui.paste_pending = true;
        std::thread::spawn(move || {
            let result = lico_screen::capture::screen_png(None)
                .map_err(|_| "Could not capture the screen.")
                .and_then(|(bytes, _, _)| {
                    let saved = project_images::save_image_bytes(&bytes, &dir).map_err(|e| save_error_message(&e))?;
                    spawn_thumb(saved.path.clone());
                    Ok(saved)
                });
            let _ = proxy.send_event(super::Ev::Paste(Pasted::ImageFile { session, result }));
        });
    }

    /// True when the currently open chat accepts inline image tokens.
    pub(crate) fn chat_takes_pictures(&self) -> bool {
        self.ui.calls.active_call.is_none() && self.row_of(&self.session).is_some_and(|r| matches!(r.provider.as_str(), "claude" | "codex" | "agy" | "local"))
    }

    fn row_of(&self, session: &str) -> Option<&Row> {
        self.ui.rows.iter().find(|r| r.session == session)
    }

    /// No separate RAM chip tray remains; tokens are deleted inline with Backspace/Delete.
    pub(crate) fn drop_chip(&mut self) -> bool {
        false
    }

    /// Input box prompt rows with any in-flight SSH file-copy note under the box.
    pub(crate) fn chip_prompt(&mut self, cols: usize, rows: usize) -> Prompt {
        let mut prompt = self.ed.prompt(cols, rows, &self.preedit);
        if prompt.note.is_none() {
            prompt.note = self.ui.drag.copy_line(&self.session);
        }
        prompt
    }

    /// Editor dump (keeps `picture`/`chip` keys as null for UI dump compatibility).
    pub(crate) fn dump_with_chip(&self) -> Value {
        let mut dump = self.ed.dump(&self.session);
        (dump["picture"], dump["chip"]) = (Value::Null, Value::Null);
        dump
    }

    /// Messages with inline `[image_NNNNNNNN]` tokens go through the normal `input` path; no `picture.slot` round-trip.
    pub(crate) fn picture_send(&mut self) -> bool {
        false
    }

    pub(crate) fn on_picture_reply(&mut self, _line: &str) -> bool {
        false
    }

    pub(crate) fn input_taken(&mut self, id: &str) {
        self.pending_inputs.remove(id);
    }

    pub(crate) fn input_refused(&mut self, id: &str, _session: &str, error: &str) -> String {
        match error {
            "attachment_gone" => "The picture file vanished; paste it again.".to_string(),
            "attachment_too_large" => "The picture is over 3 MiB.".to_string(),
            "bad_image" => "That is not a usable picture.".to_string(),
            "attachment_unsupported" => "This session cannot take pictures.".to_string(),
            _ => input_note(id, error),
        }
    }

    pub(crate) fn slot_replaced(&mut self, _id: &str, _session: &str) -> String {
        "Not sent: the host was replaced while the message was being sent.".into()
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/picture_tests.rs"]
mod tests;

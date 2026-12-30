//! What is dragged onto the window and let go there goes into the chat that is open (M29-P14, updated in Slice 5 for verbatim multi-image storage):
//!
//! - 1 or N dropped image files (PNG/JPEG/WebP/GIF, by magic header), or a picture dragged from a web page, in a chat that takes pictures:
//!   copied verbatim (`io::copy` 64 KiB buffer, zero downscaling) into `.lico/images/image_NNNNNNNN.<ext>` (or session/SSH store), thumbnail generated
//!   asynchronously, and `[image_NNNNNNNN]` tokens inserted inline at the cursor in drop order;
//! - any other files: their paths at the cursor, quoted as a shell reads them (or copied via `files.place` on SSH chats);
//! - text: the ordinary paste.

use std::fs::OpenOptions;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use lico_host_guard::project_images::{self, SavedImage};
use lico_os::unix::ffi::OsStrExt as _;
use lico_os::unix::fs::OpenOptionsExt as _;
use lico_screen::clipboard::drag::{listen, Dropped, Shows, Signal, FILES_MAX};
use lico_screen::clipboard::{ClipError, ReadLimits};
use lico_screen::fit::SOURCE_MAX;
use lico_util::flags::O_NONBLOCK;
use serde_json::{json, Value};
use winit::event::WindowEvent;
use winit::event_loop::EventLoopProxy;
use winit::window::Window;

use super::editor::PASTE_FETCH;
use super::jobs::AsyncJob;
use super::picture::{save_error_message, spawn_thumb, Pasted};
use super::{controls, App, Ev};

/// Whole read deadline for an XDND drop.
const READ_TIME: Duration = Duration::from_secs(3);
const FRAME: u32 = 0xFF56_B4FF; // the blue of the shown tab
const COPY_WAIT: u64 = 125;

const ODD_NAME: &str = "The name of that file cannot be typed here.";
const TOO_LARGE: &str = "Not taken: it is too large.";
const TIMEOUT: &str = "The program it came from did not answer.";
const UNKNOWN: &str = "That cannot be dropped here.";

#[derive(Default)]
pub(crate) struct Dragging {
    over: bool,
    files_over: bool,
    let_go: Vec<PathBuf>,
    takes: Arc<AtomicBool>,
    copying: Vec<Copying>,
    copies: u64,
    arrived: Vec<(Copying, String)>,
}

/// Files that are copied to the computer a chat works on.
#[derive(Clone, Debug)]
pub(crate) struct Copying {
    number: u64,
    session: String,
    host: String,
    after: Option<&'static str>,
}

impl Dragging {
    /// Starts the thread that receives drags for `window`; nothing on a display that is not X11.
    pub(super) fn listen(&self, window: &Window, proxy: Option<&EventLoopProxy<Ev>>) {
        let (Some(id), Some(proxy)) = (super::windowstate::x11_id(window), proxy.cloned()) else { return };
        let takes = self.takes.clone();
        std::thread::spawn(move || {
            let limits = ReadLimits { text_max: PASTE_FETCH, image_max: SOURCE_MAX, deadline: READ_TIME };
            if let Err(e) = listen(None, id, &limits, &takes, &|signal| proxy.send_event(Ev::Drag(signal)).is_ok()) {
                eprintln!("lico: nothing can be dragged onto the window: {}: {}", e.reason, e.detail);
            }
        });
    }

    pub(super) fn copy_line(&self, session: &str) -> Option<String> {
        self.copying.iter().find(|c| c.session == session).map(|c| format!("Copying to {} ...", c.host))
    }

    fn held(&self) -> bool {
        self.over || self.files_over
    }

    pub(super) fn json(&self) -> Value {
        json!({"over": self.held(), "takes": self.takes.load(Ordering::Relaxed)})
    }
}

/// True when `path` is a readable regular image file (verified by PNG/JPEG/WebP/GIF magic header, zero pixel decode).
pub(crate) fn is_image_file(path: &Path) -> bool {
    let Ok(mut file) = OpenOptions::new().read(true).custom_flags(O_NONBLOCK).open(path) else { return false };
    if !file.metadata().is_ok_and(|m| m.file_type().is_file() && m.len() >= 8) {
        return false;
    }
    let mut head = [0u8; 16];
    let n = file.read(&mut head).unwrap_or(0);
    n >= 8 && project_images::detect_ext(&head[..n]).is_some()
}

/// Copies a slice of image files verbatim into `dir` in order, spawning async thumbnails when `async_thumbs` is true.
fn copy_dropped_images(paths: &[PathBuf], dir: &Path, async_thumbs: bool) -> Result<Vec<SavedImage>, &'static str> {
    let mut saved = Vec::with_capacity(paths.len());
    for path in paths {
        let item = project_images::copy_image_file(path, dir).map_err(|e| save_error_message(&e))?;
        if async_thumbs {
            spawn_thumb(item.path.clone());
        }
        saved.push(item);
    }
    Ok(saved)
}

/// The paths as a shell reads them, separated by a space; none when a name holds a control character or is not UTF-8.
fn quoted(paths: &[PathBuf]) -> Option<String> {
    let plain = |c: char| c.is_alphanumeric() || "/._-+,:@%=".contains(c);
    let one = |path: &PathBuf| {
        let name = typed(path)?;
        Some(if name.chars().all(plain) { name.to_string() } else { format!("'{}'", name.replace('\'', r"'\''")) })
    };
    paths.iter().map(one).collect::<Option<Vec<_>>>().map(|all| all.join(" "))
}

fn typed(path: &PathBuf) -> Option<&str> {
    std::str::from_utf8(path.as_os_str().as_bytes()).ok().filter(|name| !name.chars().any(char::is_control))
}

fn not_copied(code: &str, host: &str) -> String {
    match code {
        "too_large" => "Not copied: more than 256 MiB at once.".to_string(),
        "file_not_regular" => "A folder cannot be copied there. Drop the files that are in it.".to_string(),
        "file_missing" | "file_unreadable" | "folder_protected" => "That file cannot be read.".to_string(),
        "remote_full" => format!("Not copied: there is no room left on {host}."),
        "remote_unsupported" => format!("Not copied: {host} cannot run the small program the copy needs (Linux on Intel, AMD or ARM)."),
        "remote_timeout" | "host_timeout" => format!("Not copied: {host} took too long."),
        "ssh_unreachable" => format!("Not copied: {host} did not answer."),
        _ => format!("Not copied: {host} did not take it."),
    }
}

fn refusal(error: &ClipError) -> &'static str {
    match error.reason {
        "too_large" => TOO_LARGE,
        "timeout" => TIMEOUT,
        _ => UNKNOWN,
    }
}

impl App {
    fn chat_takes_a_drop(&self) -> bool {
        self.paste_allowed() && self.ui.panel.is_none() && !self.sandbox_text_mode() && !self.page_active()
    }

    pub(crate) fn on_drag(&mut self, signal: Signal) {
        let over = matches!(signal, Signal::Over);
        self.dirty |= self.ui.drag.over != over;
        self.ui.drag.over = over;
        let Signal::Let(result) = signal else { return };
        if !self.chat_takes_a_drop() {
            return;
        }
        self.dirty = true;
        let said = match result {
            Err(error) => Some(refusal(&error)),
            Ok(Dropped::Text(text)) => {
                self.box_paste(Ok(text));
                None
            }
            Ok(Dropped::Picture(image)) => self.save_bytes_as_token(&image.bytes),
            Ok(Dropped::Files { paths, shows }) => self.handle_dropped_files(paths, shows),
        };
        if let Some(line) = said {
            self.ed.say(line);
        }
    }

    fn handle_dropped_files(&mut self, paths: Vec<PathBuf>, shows: Shows) -> Option<&'static str> {
        if !self.chat_takes_pictures() {
            return self.drop_paths(&paths, None);
        }
        let (images, others): (Vec<PathBuf>, Vec<PathBuf>) = paths.into_iter().partition(|p| is_image_file(p));
        if !images.is_empty() {
            let Some(dir) = self.session_images_dir() else { return Some("Could not save image.") };
            if let Some(proxy) = self.ui.proxy.clone() {
                let session = self.session.clone();
                std::thread::spawn(move || {
                    let result = copy_dropped_images(&images, &dir, true);
                    let _ = proxy.send_event(Ev::Paste(Pasted::ImageBatch { session, result }));
                });
            } else {
                match copy_dropped_images(&images, &dir, false) {
                    Ok(list) => {
                        let tokens: Vec<String> = list.into_iter().map(|s| s.token).collect();
                        self.insert_image_tokens(&tokens);
                    }
                    Err(msg) => {
                        if msg.contains("disk is full") {
                            self.ui.flash = Some(msg.into());
                        }
                        return Some(msg);
                    }
                }
            }
            if !others.is_empty() {
                return self.drop_paths(&others, None);
            }
            return None;
        }
        if let Shows::Picture(image) = shows {
            return self.save_bytes_as_token(&image.bytes);
        }
        self.drop_paths(&others, None)
    }

    pub(super) fn on_file_event(&mut self, event: &WindowEvent) {
        let drag = &mut self.ui.drag;
        let over = matches!(event, WindowEvent::HoveredFile(_));
        self.dirty |= drag.files_over != over;
        drag.files_over = over;
        if let WindowEvent::DroppedFile(path) = event {
            if drag.let_go.len() < FILES_MAX {
                drag.let_go.push(path.clone());
            }
        }
    }

    /// The round of the event loop is over, so winit's dropped files are complete: pass paths straight through without `fit()` downscaling.
    pub(super) fn take_dropped_files(&mut self) {
        if self.ui.drag.let_go.is_empty() {
            return;
        }
        let paths = std::mem::take(&mut self.ui.drag.let_go);
        let Some(proxy) = self.ui.proxy.clone() else { return };
        std::thread::spawn(move || proxy.send_event(Ev::Drag(Signal::Let(Ok(Dropped::Files { paths, shows: Shows::Nothing })))).is_ok());
    }

    fn drop_paths(&mut self, paths: &[PathBuf], after: Option<&'static str>) -> Option<&'static str> {
        let Some(names) = quoted(paths) else { return Some(ODD_NAME) };
        let host = self.selected_row().filter(|_| self.ui.calls.active_call.is_none()).map(|r| r.ssh_host.clone()).unwrap_or_default();
        if host.is_empty() {
            self.put_names(&names);
            return after;
        }
        self.ui.drag.copies += 1;
        let copying = Copying { number: self.ui.drag.copies, session: self.session.clone(), host, after };
        self.ui.drag.copying.push(copying.clone());
        let request = json!({"op": "files.place", "session": self.session, "paths": paths.iter().filter_map(typed).collect::<Vec<_>>()});
        self.spawn_host_call(request, COPY_WAIT, |_| AsyncJob::Placed(copying));
        None
    }

    fn put_names(&mut self, names: &str) {
        let glued = self.ed.text()[..self.ed.cursor()].chars().next_back().is_some_and(|c| !c.is_whitespace());
        self.box_paste(Ok(format!("{}{names} ", if glued { " " } else { "" })));
    }

    pub(crate) fn on_placed(&mut self, copying: Copying, reply: &Value) {
        self.ui.drag.copying.retain(|c| c.number != copying.number);
        self.dirty = true;
        let paths: Option<Vec<PathBuf>> = reply["paths"].as_array().map(|list| list.iter().filter_map(Value::as_str).map(PathBuf::from).collect());
        match paths.as_deref().and_then(quoted).filter(|names| !names.is_empty()) {
            Some(names) => {
                self.ui.drag.arrived.push((copying, names));
                self.put_arrived();
            }
            None => self.ed.say(not_copied(reply["error"].as_str().unwrap_or(""), &copying.host)),
        }
    }

    pub(super) fn put_arrived(&mut self) {
        if self.ui.drag.arrived.is_empty() || !self.chat_takes_a_drop() || self.ui.calls.active_call.is_some() {
            return;
        }
        let (mine, others): (Vec<_>, Vec<_>) = std::mem::take(&mut self.ui.drag.arrived).into_iter().partition(|(c, _)| c.session == self.session);
        self.ui.drag.arrived = others.into_iter().filter(|(c, _)| self.ui.rows.iter().any(|r| r.session == c.session)).collect();
        for (copying, names) in mine {
            self.put_names(&names);
            if let Some(line) = copying.after {
                self.ed.say(line);
            }
        }
    }

    pub(super) fn draw_drop_frame(&mut self, buf: &mut [u32], width: usize, height: usize, [x0, y0, x1, y1]: controls::Rect, s: f32) -> bool {
        let takes = self.chat_takes_a_drop();
        self.ui.drag.takes.store(takes, Ordering::Relaxed);
        if !(takes && self.ui.drag.held()) {
            return false;
        }
        let t = (4.0 * s).round();
        for side in [[x0, y0, x1, y0 + t], [x0, y1 - t, x1, y1], [x0, y0, x0 + t, y1], [x1 - t, y0, x1, y1]] {
            controls::fill(buf, width, height, side, FRAME);
        }
        true
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/drop_ui_tests.rs"]
mod tests;

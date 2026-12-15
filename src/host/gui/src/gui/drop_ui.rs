//! What is dragged onto the window and let go there goes into the chat that is open (M29-P14). The receiving side of the protocol is `lico_screen::clipboard::drag`, on a thread
//! of its own; this module says whether a chat is there to take it, shows that with a bright frame round the conversation, and puts what came where a paste would go:
//!
//! - one picture, as a file or out of a web page, in a chat that takes pictures: the chip under the box, exactly as Ctrl+V of a picture;
//! - any other files: their paths at the cursor, quoted as a shell reads them; never sent;
//! - text: the ordinary paste.
//!
//! Nowhere else (a terminal, a web page, a form) is anything taken: the pointer of the source says so.

use std::os::unix::ffi::OsStrExt as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use lico_screen::clipboard::drag::{files, listen, Dropped, Image, Signal, FILES_MAX};
use lico_screen::clipboard::{ClipError, ReadLimits};
use serde_json::{json, Value};
use winit::event::WindowEvent;
use winit::event_loop::EventLoopProxy;
use winit::window::Window;

use super::editor::PASTE_FETCH;
use super::picture::{Picture, IMAGE_MAX};
use super::{controls, App, Ev};

/// The whole read of what was let go, from the request to the last chunk.
const READ_TIME: Duration = Duration::from_secs(3);
const FRAME: u32 = 0xFF56_B4FF; // the blue of the shown tab

const ELSEWHERE: &str = "This session runs on another computer and cannot open that file.";
const ODD_NAME: &str = "The name of that file cannot be typed here.";
const TOO_LARGE: &str = "Not taken: it is over 3 MiB or 8000 pixels on a side.";
const TIMEOUT: &str = "The program it came from did not answer.";
const UNKNOWN: &str = "That cannot be dropped here.";

#[derive(Default)]
pub(crate) struct Dragging {
    /// Something is held over the window, by the word of our own receiver.
    over: bool,
    /// Files are held over it, by winit's word: a GTK 4 program (the file manager of GNOME) speaks to our receiver first and then to winit, so each has its own mark.
    files_over: bool,
    /// The files winit named so far: one event each, all within one round of the event loop, and none that says it was the last.
    let_go: Vec<PathBuf>,
    /// Whether a chat is open that can take it: read by the thread that answers the source.
    takes: Arc<AtomicBool>,
}

impl Dragging {
    /// Starts the thread that receives drags for `window`; nothing on a display that is not X11.
    pub(super) fn listen(&self, window: &Window, proxy: Option<&EventLoopProxy<Ev>>) {
        let (Some(id), Some(proxy)) = (super::windowstate::x11_id(window), proxy.cloned()) else { return };
        let takes = self.takes.clone();
        std::thread::spawn(move || {
            let limits = ReadLimits { text_max: PASTE_FETCH, image_max: IMAGE_MAX, deadline: READ_TIME };
            if let Err(e) = listen(None, id, &limits, &takes, &|signal| proxy.send_event(Ev::Drag(signal)).is_ok()) {
                eprintln!("lico: nothing can be dragged onto the window: {}: {}", e.reason, e.detail);
            }
        });
    }

    fn held(&self) -> bool {
        self.over || self.files_over
    }

    pub(super) fn json(&self) -> Value {
        json!({"over": self.held(), "takes": self.takes.load(Ordering::Relaxed)})
    }
}

/// The paths as a shell reads them, separated by a space; none when a name holds a control character or is not UTF-8 (it could not be typed as it is).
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

fn refusal(error: &ClipError) -> &'static str {
    match error.reason {
        "too_large" => TOO_LARGE,
        "timeout" => TIMEOUT,
        _ => UNKNOWN,
    }
}

impl App {
    /// A chat is open and its box can be written in: no form, page or terminal is shown, nobody else drives the session and no letter is being composed.
    fn chat_takes_a_drop(&self) -> bool {
        self.paste_allowed() && self.ui.panel.is_none() && !self.sandbox_text_mode() && !self.page_active()
    }

    pub(crate) fn on_drag(&mut self, signal: Signal) {
        let over = matches!(signal, Signal::Over);
        self.dirty |= self.ui.drag.over != over;
        self.ui.drag.over = over;
        let Signal::Let(result) = signal else { return };
        if !self.chat_takes_a_drop() {
            return; // the person moved on while the source was answering
        }
        self.dirty = true;
        let said = match result {
            Err(error) => Some(refusal(&error)),
            Ok(Dropped::Text(text)) => {
                self.box_paste(Ok(text));
                None
            }
            Ok(Dropped::Picture(image)) => self.drop_picture(image),
            Ok(Dropped::Files { picture: Some(image), .. }) if self.chat_takes_pictures() => self.drop_picture(image),
            Ok(Dropped::Files { paths, .. }) => self.drop_paths(&paths),
        };
        if let Some(line) = said {
            self.ed.say(line);
        }
    }

    /// winit's word on files that are dragged (see `Dragging::files_over`).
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

    /// The round of the event loop is over, so the files are complete: they are looked at on a thread of their own and come back as any other drop.
    pub(super) fn take_dropped_files(&mut self) {
        if self.ui.drag.let_go.is_empty() {
            return;
        }
        let paths = std::mem::take(&mut self.ui.drag.let_go);
        let Some(proxy) = self.ui.proxy.clone() else { return };
        std::thread::spawn(move || proxy.send_event(Ev::Drag(Signal::Let(Ok(files(paths))))).is_ok());
    }

    fn drop_picture(&mut self, image: Image) -> Option<&'static str> {
        self.put_chip(Picture { bytes: image.bytes, width: image.width, height: image.height })
    }

    fn drop_paths(&mut self, paths: &[PathBuf]) -> Option<&'static str> {
        if self.ui.calls.active_call.is_none() && self.selected_row().is_some_and(|r| !r.ssh_host.is_empty()) {
            return Some(ELSEWHERE);
        }
        let Some(names) = quoted(paths) else { return Some(ODD_NAME) };
        let glued = self.ed.text()[..self.ed.cursor()].chars().next_back().is_some_and(|c| !c.is_whitespace());
        self.box_paste(Ok(format!("{}{names} ", if glued { " " } else { "" })));
        None
    }

    /// The frame round the chat a drop would go to, while something is held over the window; true when it was drawn. Also the moment the thread learns whether there is one.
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
#[path = "drop_ui_tests.rs"]
mod tests;

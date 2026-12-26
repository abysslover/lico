//! M31-P07g: the picture a name in the conversation stands for is shown over the conversation while the pointer is on the name, and a left click on the name opens a small menu
//! (Copy path, Open with default app, Show in folder), the popup of `chatmenu.rs`. The name is found by `filelink.rs`; the file is read and made small on a thread of its own, one at
//! a time (the pixels of a whole picture are never the work of the window's thread), and what is shown is dropped as soon as the pointer leaves, so a name always shows the file as it is now.

use std::path::{Path, PathBuf};

use cosmic_text::{Color, SwashCache};
use lico_screen::fit::{view, View};
use serde_json::{json, Value};

use super::chatmenu::{ChatMenu, Item, Kind};
use super::controls::{self, Rect};
use super::App;

/// The endings of the names that are taken for pictures (a kind that cannot be drawn here says so and still has the menu).
const ENDINGS: [&str; 9] = ["png", "jpg", "jpeg", "webp", "gif", "bmp", "svg", "tif", "tiff"];
/// The most a picture takes of the window, before the scale.
const ROOM: (f32, f32) = (560.0, 420.0);

pub(crate) fn is_picture(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| ENDINGS.contains(&e.to_ascii_lowercase().as_str()))
}

type Answer = Result<View, &'static str>;

/// A picture that was asked for, and what came of it.
pub(crate) struct Peeked {
    path: PathBuf,
    answer: Answer,
}

#[derive(Default)]
pub(crate) struct State {
    /// The name under the pointer, and what is known of its picture.
    path: Option<PathBuf>,
    answer: Option<Answer>,
    /// A thread is reading a picture.
    busy: bool,
    rect: Option<Rect>,
}

/// Where a popup of `size` stands for a name at `name`: under it when there is room, else over it, and never over the name; inside `bounds` from left to right.
fn beside(name: Rect, size: (f32, f32), gap: f32, bounds: Rect) -> (f32, f32) {
    let x = name[0].min(bounds[2] - size.0).max(bounds[0]);
    if name[3] + gap + size.1 <= bounds[3] { (x, name[3] + gap) } else { (x, name[1] - gap - size.1) }
}

/// `1920 x 1080, 245 KB`
fn caption(v: &View) -> String {
    let size = if v.bytes >= 1024 * 1024 { format!("{:.1} MB", v.bytes as f64 / (1024.0 * 1024.0)) } else { format!("{} KB", v.bytes.div_ceil(1024)) };
    format!("{} x {}, {size}", v.whole.0, v.whole.1)
}

impl App {
    /// The menu of a picture's name, where the pointer is.
    pub(super) fn picture_menu_open(&mut self, path: PathBuf) {
        let line = |kind, label: &str| Item { kind, label: label.into() };
        let items = vec![line(Kind::CopyPath, "Copy path"), line(Kind::OpenDefault, "Open with default app"), line(Kind::ShowFolder, "Show in folder")];
        let at = (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32);
        self.ui.sel = None;
        self.ui.chatmenu = Some(ChatMenu { at, items, sel: 0, rect: [0.0; 4], rects: Vec::new(), card: None, outside: None, filed: None, picture: Some(path) });
        self.dirty = true;
    }

    /// A line of that menu.
    pub(super) fn picture_menu_run(&mut self, kind: Kind, path: &Path) {
        let text = path.to_string_lossy().into_owned();
        match kind {
            Kind::CopyPath => {
                self.copy_text(text);
                self.ui.flash = Some("Path copied.".into());
            }
            Kind::OpenDefault => {
                let name = path.file_name().map_or_else(|| text.clone(), |n| n.to_string_lossy().into_owned());
                self.sidebar_open_external(&text, &name);
            }
            _ => self.files_open_at(&path.parent().map_or_else(|| "/".to_string(), |d| d.to_string_lossy().into_owned())),
        }
    }

    /// The thread's answer. One for a name the pointer has left is dropped, and the next frame asks for the name it is on now.
    pub(super) fn on_image_peek(&mut self, peeked: Peeked) {
        let peek = &mut self.ui.peek;
        peek.busy = false;
        if peek.path.as_ref() == Some(&peeked.path) {
            peek.answer = Some(peeked.answer);
        }
        self.dirty = true;
    }

    /// The picture of the name under the pointer: asked for when it is another name than in the last frame, drawn when it is there. `top` and `bottom` bound the conversation.
    pub(super) fn draw_image_peek(&mut self, buf: &mut [u32], width: usize, height: usize, (left, top, bottom): (f32, f32, f32)) {
        let s = self.ui.scale.max(1.0);
        let hover = self.ui.links.file().filter(|path| self.ui.chatmenu.is_none() && is_picture(path)).map(Path::to_path_buf);
        self.ui.peek.rect = None;
        if self.ui.peek.path != hover {
            self.ui.peek.path = hover;
            self.ui.peek.answer = None;
        }
        let lh = self.line_h() * s;
        let (Some(path), Some(name)) = (self.ui.peek.path.clone(), self.ui.links.place(lh)) else { return };
        let (pad, gap) = (6.0 * s, 4.0 * s);
        let bounds = [left + gap, top + gap, width as f32 - gap, bottom - gap];
        if self.ui.peek.answer.is_none() {
            let high = (bounds[3] - name[3]).max(name[1] - bounds[1]) - gap - 2.0 * pad - lh;
            let room = ((ROOM.0 * s).min(bounds[2] - bounds[0] - 2.0 * pad).max(1.0) as u32, (ROOM.1 * s).min(high).max(1.0) as u32);
            self.image_peek_ask(path, room);
            return;
        }
        let (Some(answer), Some(fs)) = (self.ui.peek.answer.as_ref(), self.font_system.as_mut()) else { return };
        let words = answer.as_ref().map_or_else(|why| (*why).to_string(), caption);
        let (iw, ih) = answer.as_ref().map_or((0, 0), |v| (v.width, v.height));
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        let size = (controls.width(fs, &words).max(iw as f32) + 2.0 * pad, ih as f32 + lh + 2.0 * pad);
        let (x0, y0) = beside(name, size, gap, bounds);
        let (x0, y0) = (x0.floor(), y0.floor());
        let rect = [x0, y0, x0 + size.0, y0 + size.1];
        controls::fill(buf, width, height, [x0 - 1.0, y0 - 1.0, rect[2] + 1.0, rect[3] + 1.0], 0xFF3E_5268);
        controls::fill(buf, width, height, rect, 0xFF16_202D);
        if let Ok(v) = answer {
            paste(buf, width, height, ((x0 + pad) as i32, (y0 + pad) as i32), v);
        }
        controls.text(fs, swash, buf, width, height, x0 + pad, y0 + pad + ih as f32, rect[2] as i32, &words, Color::rgb(0xEC, 0xF2, 0xF8));
        self.ui.peek.rect = Some(rect);
    }

    fn image_peek_ask(&mut self, path: PathBuf, room: (u32, u32)) {
        if self.ui.peek.busy {
            return; // (the answer that is awaited has the window drawn again, and that frame asks)
        }
        let Some(proxy) = self.ui.proxy.clone() else { return };
        self.ui.peek.busy = true;
        std::thread::spawn(move || {
            let answer = view(&path, room);
            let _ = proxy.send_event(super::Ev::Peek(Peeked { path, answer }));
        });
    }

    pub(super) fn image_peek_json(&self) -> Value {
        let p = &self.ui.peek;
        let view = p.answer.as_ref().and_then(|a| a.as_ref().ok());
        json!({
            "path": p.path.as_ref().map(|x| x.to_string_lossy()), "rect": p.rect, "why": p.answer.as_ref().and_then(|a| a.as_ref().err()),
            "whole": view.map(|v| [v.whole.0, v.whole.1]), "shown": view.map(|v| [v.width, v.height]),
        })
    }
}

/// The pixels as they are (no theme tones a picture), cut at the edges of the window.
fn paste(buf: &mut [u32], width: usize, height: usize, (x0, y0): (i32, i32), v: &View) {
    for (row, line) in v.rgb.chunks_exact(v.width as usize * 3).enumerate() {
        let y = y0 + row as i32;
        if y < 0 || y as usize >= height {
            continue;
        }
        for (col, p) in line.chunks_exact(3).enumerate() {
            let x = x0 + col as i32;
            if x >= 0 && (x as usize) < width {
                buf[y as usize * width + x as usize] = 0xFF00_0000 | u32::from(p[0]) << 16 | u32::from(p[1]) << 8 | u32::from(p[2]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_popup_stands_under_the_name_or_over_it_and_never_on_it() {
        let bounds = [100.0, 50.0, 900.0, 700.0];
        assert_eq!(beside([200.0, 100.0, 300.0, 120.0], (400.0, 300.0), 4.0, bounds), (200.0, 124.0));
        assert_eq!(beside([700.0, 600.0, 800.0, 620.0], (400.0, 300.0), 4.0, bounds), (500.0, 296.0));
        assert!(is_picture(Path::new("/a/B.PNG")) && !is_picture(Path::new("/a/png")) && !is_picture(Path::new("/a/b.txt")));
    }
}

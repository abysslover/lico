//! Hover image preview for BOTH transcript links/tokens and inline editor `[image_NNNNNNNN]` tokens (`M31-P07g`, upgraded in Slice 5):
//!
//! - Tier 1 (disk `.thumbs/image_NNNNNNNN.png`): preferred by `lico_screen::fit::view` and lazily populated on first hover when absent.
//! - Tier 2 (GUI LRU cache `PeekCache`): bounded to `CACHE_MAX_ENTRIES = 8` and `CACHE_MAX_BYTES = 4 MiB` total RGB, keyed by
//!   `(path, mtime, len, room)`, calling `lico_util::heap::trim_heap()` on eviction so repeat hovers render in 0 ms within `< 50 MiB` RSS.
//! - 0-decode metadata fallback (`PeekContent::Meta`) for unsupported / bomb-guard formats (WebP, GIF, progressive JPEG, Adam7 PNG) showing
//!   `name - WxH - size - Click to open`.
//! - Dual positioning: pops up cleanly above the input box for editor token hovers, and beside (under or over) links in the transcript.

use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};

use cosmic_text::{Color, SwashCache};
use lico_host_guard::project_images;
use lico_os::unix::fs::{MetadataExt, OpenOptionsExt};
use lico_screen::fit::{thumb_to_file, view, View, THUMB_MAX_SIDE};
use lico_util::flags::O_NOFOLLOW;
use serde_json::{json, Value};

use super::controls::{self, Rect};
use super::editor::Editor;
use super::App;

const ENDINGS: [&str; 9] = ["png", "jpg", "jpeg", "webp", "gif", "bmp", "svg", "tif", "tiff"];
const ROOM: (f32, f32) = (560.0, 420.0);

/// Tier-2 GUI LRU cache bounds (`<= 8` entries and `<= 4 MiB` total RGB pixels).
pub(crate) const CACHE_MAX_ENTRIES: usize = 8;
pub(crate) const CACHE_MAX_BYTES: usize = 4 * 1024 * 1024;

pub(crate) fn is_picture(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| ENDINGS.contains(&e.to_ascii_lowercase().as_str()))
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct CacheKey {
    pub path: PathBuf,
    pub mtime: (i64, i64),
    pub len: u64,
    pub room: (u32, u32),
}

impl CacheKey {
    pub(crate) fn for_file(path: &Path, room: (u32, u32)) -> Self {
        let (mtime, len) = std::fs::metadata(path)
            .map(|m| ((m.mtime(), m.mtime_nsec()), m.len()))
            .unwrap_or(((0, 0), 0));
        Self { path: path.to_path_buf(), mtime, len, room }
    }
}

/// Decoded preview or 0-decode metadata card for unsupported/bomb-guard image formats.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PeekContent {
    Image(View),
    Meta { name: String, dims: Option<(u32, u32)>, bytes: u64 },
}

impl PeekContent {
    fn rgb_bytes(&self) -> usize {
        match self {
            PeekContent::Image(v) => v.rgb.len(),
            PeekContent::Meta { .. } => 0,
        }
    }
}

pub(crate) type Answer = Result<PeekContent, &'static str>;

/// Bounded Tier-2 LRU cache of rendered previews (`<= CACHE_MAX_ENTRIES`, `<= CACHE_MAX_BYTES`).
#[derive(Default)]
pub(crate) struct PeekCache {
    entries: VecDeque<(CacheKey, PeekContent)>,
    total_bytes: usize,
}

impl PeekCache {
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(crate) fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    pub(crate) fn get(&mut self, key: &CacheKey) -> Option<PeekContent> {
        let pos = self.entries.iter().position(|(k, _)| k == key)?;
        let pair = self.entries.remove(pos)?;
        let val = pair.1.clone();
        self.entries.push_back(pair);
        Some(val)
    }

    pub(crate) fn insert(&mut self, key: CacheKey, content: PeekContent) {
        let add = content.rgb_bytes();
        let mut evicted = false;
        if let Some(pos) = self.entries.iter().position(|(k, _)| k == &key) {
            if let Some((_, old)) = self.entries.remove(pos) {
                self.total_bytes = self.total_bytes.saturating_sub(old.rgb_bytes());
                evicted = true;
            }
        }
        if add > CACHE_MAX_BYTES {
            if evicted {
                lico_util::heap::trim_heap();
            }
            return;
        }
        while self.entries.len() >= CACHE_MAX_ENTRIES || self.total_bytes + add > CACHE_MAX_BYTES {
            let Some((_, old)) = self.entries.pop_front() else { break };
            self.total_bytes = self.total_bytes.saturating_sub(old.rgb_bytes());
            evicted = true;
        }
        self.total_bytes += add;
        self.entries.push_back((key, content));
        if evicted {
            lico_util::heap::trim_heap();
        }
    }
}

pub(crate) struct Peeked {
    pub(crate) path: PathBuf,
    pub(crate) key: CacheKey,
    pub(crate) answer: Answer,
}

#[derive(Default)]
pub(crate) struct State {
    path: Option<PathBuf>,
    key: Option<CacheKey>,
    answer: Option<Answer>,
    busy: bool,
    rect: Option<Rect>,
    /// Active editor `[image_NNNNNNNN]` token hover (`(token, resolved_path, pixel_rect)`).
    pub(crate) editor_hover: Option<(String, PathBuf, Rect)>,
    pub(crate) cache: PeekCache,
}

impl State {
    /// Updates `editor_hover` from the laid-out editor without borrowing the whole `App`.
    pub(crate) fn sync_editor_hover(&mut self, active: bool, ed: &Editor, images_dir: Option<&Path>, mouse: (f64, f64)) -> bool {
        let found = if active {
            ed.token_hit_at_point(mouse.0 as i32, mouse.1 as i32).and_then(|(token, rect)| {
                let id = project_images::parse_token_id(&token)?;
                let dir = images_dir?;
                let path = project_images::resolve_token(dir, id)?;
                Some((token, path, rect))
            })
        } else {
            None
        };
        let changed = found != self.editor_hover;
        self.editor_hover = found;
        changed
    }
}

/// Positions a transcript popup under or over `name` without covering it.
fn beside(name: Rect, size: (f32, f32), gap: f32, bounds: Rect) -> (f32, f32) {
    let x = name[0].min(bounds[2] - size.0).max(bounds[0]);
    if name[3] + gap + size.1 <= bounds[3] { (x, name[3] + gap) } else { (x, (name[1] - gap - size.1).max(bounds[1])) }
}

/// Positions an editor token popup cleanly above the input box anchor.
fn above_editor(anchor: Rect, size: (f32, f32), gap: f32, bounds: Rect) -> (f32, f32) {
    let x = anchor[0].min(bounds[2] - size.0).max(bounds[0]);
    let y = (anchor[1] - gap - size.1).max(bounds[1]);
    (x, y)
}

fn format_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

fn caption(v: &View) -> String {
    format!("{} x {}, {}", v.whole.0, v.whole.1, format_size(v.bytes))
}

pub(crate) fn meta_caption(name: &str, dims: Option<(u32, u32)>, bytes: u64) -> String {
    let size = format_size(bytes);
    match dims {
        Some((w, h)) => format!("{name} - {w}x{h} - {size} - Click to open"),
        None => format!("{name} - {size} - Click to open"),
    }
}

/// Loads a preview via `.thumbs/` sidecar or streaming decode, lazily populating `.thumbs/` when absent,
/// and falling back to a 0-decode metadata card for unsupported/bomb-guard formats (WebP, GIF, progressive JPEG, Adam7 PNG).
pub(crate) fn load_peek(path: &Path, room: (u32, u32)) -> Answer {
    if let Some(thumb) = project_images::thumb_path_for(path) {
        if !thumb.exists() {
            if let Some(dir) = path.parent() {
                if project_images::ensure_thumbs_dir(dir).is_ok() {
                    let _ = thumb_to_file(path, &thumb, THUMB_MAX_SIDE, THUMB_MAX_SIDE);
                }
            }
        }
    }
    match view(path, room) {
        Ok(v) => Ok(PeekContent::Image(v)),
        Err(why) if why.starts_with("Lico cannot show") || why.contains("too large") => {
            let meta = std::fs::metadata(path).map_err(|_| why)?;
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("image").to_string();
            let dims = OpenOptions::new()
                .read(true)
                .custom_flags(O_NOFOLLOW)
                .open(path)
                .ok()
                .and_then(lico_frame::probe_dimensions);
            Ok(PeekContent::Meta { name, dims, bytes: meta.len() })
        }
        Err(why) => Err(why),
    }
}

impl App {
    /// Updates editor `[image_NNNNNNNN]` hover state on pointer motion; returns true when repaint is needed.
    pub(crate) fn editor_token_moved(&mut self) -> bool {
        let active = self.ui.panel.is_none() && self.ui.chatmenu.is_none() && self.ui.menu_open.is_none() && !self.page_active();
        let dir = active.then(|| self.session_images_dir()).flatten();
        let changed = self.ui.peek.sync_editor_hover(active, &self.ed, dir.as_deref(), self.ui.mouse);
        if changed {
            self.file_link_pointer();
        }
        changed
    }

    /// Clears editor token hover when pointer leaves the window.
    pub(crate) fn editor_token_left(&mut self) -> bool {
        let had = self.ui.peek.editor_hover.take().is_some();
        if had {
            self.file_link_pointer();
        }
        had
    }

    pub(super) fn on_image_peek(&mut self, peeked: Peeked) {
        let peek = &mut self.ui.peek;
        peek.busy = false;
        if let Ok(content) = &peeked.answer {
            peek.cache.insert(peeked.key.clone(), content.clone());
        }
        if peek.key.as_ref() == Some(&peeked.key) || (peek.path.as_ref() == Some(&peeked.path) && peeked.key.room == (0, 0)) {
            peek.answer = Some(peeked.answer);
        }
        self.dirty = true;
    }

    pub(super) fn draw_image_peek(&mut self, buf: &mut [u32], width: usize, height: usize, (left, top, bottom): (f32, f32, f32)) {
        let s = self.ui.scale.max(1.0);
        let lh = self.line_h() * s;
        let blocked = self.ui.chatmenu.is_some() || self.ui.menu_open.is_some();
        let target_path: Option<(PathBuf, Option<Rect>, bool)> = if blocked {
            None
        } else if let Some((_, path, rect)) = self.ui.peek.editor_hover.as_ref() {
            Some((path.clone(), Some(*rect), true))
        } else {
            self.ui.links.file().filter(|p| is_picture(p)).map(|p| (p.to_path_buf(), self.ui.links.place(lh), false))
        };
        self.ui.peek.rect = None;
        let Some((path, anchor_opt, from_editor)) = target_path else {
            self.ui.peek.path = None;
            self.ui.peek.key = None;
            self.ui.peek.answer = None;
            return;
        };
        if self.ui.peek.path.as_ref() != Some(&path) {
            self.ui.peek.path = Some(path.clone());
            self.ui.peek.key = None;
            self.ui.peek.answer = None;
        }
        let Some(anchor) = anchor_opt else { return };
        let (pad, gap) = (6.0 * s, 4.0 * s);
        let bounds = [left + gap, top + gap, width as f32 - gap, bottom - gap];
        let high = if from_editor {
            (anchor[1] - bounds[1]) - gap - 2.0 * pad - lh
        } else {
            (bounds[3] - anchor[3]).max(anchor[1] - bounds[1]) - gap - 2.0 * pad - lh
        };
        let room = ((ROOM.0 * s).min(bounds[2] - bounds[0] - 2.0 * pad).max(1.0) as u32, (ROOM.1 * s).min(high).max(1.0) as u32);
        let key = CacheKey::for_file(&path, room);
        if self.ui.peek.key.as_ref() != Some(&key) {
            self.ui.peek.path = Some(path.clone());
            self.ui.peek.key = Some(key.clone());
            self.ui.peek.answer = self.ui.peek.cache.get(&key).map(Ok);
        }
        if self.ui.peek.answer.is_none() {
            self.image_peek_ask(path, key);
            return;
        }
        let (Some(answer), Some(fs)) = (self.ui.peek.answer.as_ref(), self.font_system.as_mut()) else { return };
        let (words, iw, ih) = match answer {
            Ok(PeekContent::Image(v)) => (caption(v), v.width, v.height),
            Ok(PeekContent::Meta { name, dims, bytes }) => (meta_caption(name, *dims, *bytes), 0, 0),
            Err(why) => ((*why).to_string(), 0, 0),
        };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        let size = (controls.width(fs, &words).max(iw as f32) + 2.0 * pad, ih as f32 + lh + 2.0 * pad);
        let (x0, y0) = if from_editor { above_editor(anchor, size, gap, bounds) } else { beside(anchor, size, gap, bounds) };
        let (x0, y0) = (x0.floor(), y0.floor());
        let rect = [x0, y0, x0 + size.0, y0 + size.1];
        controls::fill(buf, width, height, [x0 - 1.0, y0 - 1.0, rect[2] + 1.0, rect[3] + 1.0], 0xFF3E_5268);
        controls::fill(buf, width, height, rect, 0xFF16_202D);
        if let Ok(PeekContent::Image(v)) = answer {
            paste(buf, width, height, ((x0 + pad) as i32, (y0 + pad) as i32), v);
        }
        controls.text(fs, swash, buf, width, height, x0 + pad, y0 + pad + ih as f32, rect[2] as i32, &words, Color::rgb(0xEC, 0xF2, 0xF8));
        self.ui.peek.rect = Some(rect);
    }

    fn image_peek_ask(&mut self, path: PathBuf, key: CacheKey) {
        if self.ui.peek.busy {
            return;
        }
        let Some(proxy) = self.ui.proxy.clone() else { return };
        self.ui.peek.busy = true;
        let room = key.room;
        std::thread::spawn(move || {
            let answer = load_peek(&path, room);
            let _ = proxy.send_event(super::Ev::Peek(Peeked { path, key, answer }));
        });
    }

    pub(super) fn image_peek_json(&self) -> Value {
        let p = &self.ui.peek;
        let view = p.answer.as_ref().and_then(|a| match a { Ok(PeekContent::Image(v)) => Some(v), _ => None });
        let meta = p.answer.as_ref().and_then(|a| match a { Ok(PeekContent::Meta { name, dims, bytes }) => Some((name, dims, bytes)), _ => None });
        json!({
            "path": p.path.as_ref().map(|x| x.to_string_lossy()),
            "editor_token": p.editor_hover.as_ref().map(|(t, _, _)| t),
            "rect": p.rect,
            "why": p.answer.as_ref().and_then(|a| a.as_ref().err()),
            "whole": view.map(|v| [v.whole.0, v.whole.1]).or_else(|| meta.and_then(|(_, d, _)| d.map(|(w, h)| [w, h]))),
            "shown": view.map(|v| [v.width, v.height]),
            "meta": meta.map(|(n, _, b)| json!({"name": n, "bytes": b})),
            "cache_entries": p.cache.len(),
            "cache_bytes": p.cache.total_bytes(),
        })
    }
}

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
impl Peeked {
    pub(crate) fn refused(path: &Path) -> Self {
        let key = CacheKey::for_file(path, (0, 0));
        Peeked { path: path.to_path_buf(), key, answer: Err("cannot show it") }
    }
}

#[cfg(test)]
impl State {
    pub(crate) fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/imagepeek_tests.rs"]
mod tests;

//! The box of the language at the right end of the menu row (`M33-P61`, the owner's words of 2026-12-30): it says the language that is on by its own name, and a click opens a list with every
//! language of `Lang::ALL`, of which a click chooses one. It stands where the icon was that made the window smaller, which the title bar of the window manager right above it does too.
//!
//! The list lies over the window as the menus do: a press while it is open is its own, on a line, on a title of the menu (which opens instead) or anywhere else (which only closes it). The names of
//! the languages are never translated, so whoever cannot read the window finds the own one. The line of the menu (`lang_host.rs`) stays: it is the way by the keys and by the search.

use std::time::Instant;

use cosmic_text::{Color, FontSystem, SwashCache};
use lico_gui_primitives::icons::{self, Icon};
use lico_gui_primitives::lang::{self, Lang};
use serde_json::{json, Value};
use winit::event::{ElementState, Ime, KeyEvent};
use winit::keyboard::{Key, NamedKey};

use super::chatmenu::step;
use super::controls::{self, Action, Controls, Hit, Rect};
use super::App;

/// In front of a name in the list: the room of the mark at the one that is on.
const ROOM: &str = "   ";
const INK: u32 = 0xFFE0_E0E0;

/// The box and its list as the last frame drew them.
#[derive(Default)]
pub(crate) struct LangBox {
    rect: Option<Rect>,
    /// The row had no room for the whole name.
    short: bool,
    hover: bool,
    /// The line the keys are on, while the list is open.
    open: Option<usize>,
    list: Option<Rect>,
    items: Vec<Rect>,
    /// When and where the last choice was made: the second press of a double click there belongs to it.
    chosen: Option<(Instant, (f64, f64))>,
    /// The key that closed the list, as long as it may still be down: its repeats would send the draft or close the panel behind the list.
    closed_by: Option<Key>,
    /// The input method was composing something when the list was opened: that text is still to come and is not typed at the list.
    composing: bool,
}

fn inside(r: Rect, x: f32, y: f32) -> bool {
    x >= r[0] && x < r[2] && y >= r[1] && y < r[3]
}

/// The place of the box in a menu row that is free from `from` on, for names that are `widths` wide (whole, short), and whether it is the short one. None when not even that fits: a title of the
/// menu is never covered, and the menu has the language too.
fn place(from: f32, width: f32, menu_h: f32, widths: [f32; 2], s: f32) -> Option<(Rect, bool)> {
    let right = width - 6.0 * s;
    let left = |wide: f32| (right - wide - 26.0 * s).floor(); // 7 before the name, 6 and the arrow of 7 and 6 after it
    let short = left(widths[0]) < from + 6.0 * s;
    let x = left(widths[usize::from(short)]);
    (x >= from + 6.0 * s).then_some(([x, 2.0 * s, right, menu_h - 2.0 * s], short))
}

impl LangBox {
    /// Draws the box right of `from`, where the titles of the menu end. It is as wide as the widest name, so that it stays where it is when the language changes.
    pub(crate) fn draw(&mut self, (controls, fs, swash): (&mut Controls, &mut FontSystem, &mut SwashCache), (buf, width, height): (&mut [u32], usize, usize), (from, menu_h): (f32, f32), on: Lang, s: f32) {
        let _names = lang::as_is();
        let mut widest = |name: fn(Lang) -> &'static str| Lang::ALL.into_iter().map(|l| controls.width(fs, name(l))).fold(0.0f32, f32::max);
        let widths = [widest(Lang::name), widest(Lang::short)];
        let Some((r, short)) = place(from, width as f32, menu_h, widths, s) else {
            (self.rect, self.open) = (None, None);
            return;
        };
        (self.rect, self.short) = (Some(r), short);
        let line = s.round().max(1.0);
        controls::fill(buf, width, height, r, 0xFF3E_5268);
        controls::fill(buf, width, height, [r[0] + line, r[1] + line, r[2] - line, r[3] - line], if self.hover || self.open.is_some() { 0xFF2C_4A78 } else { 0xFF16_202D });
        // (on the line of the titles; the box goes a little further down than their letters do)
        controls.text(fs, swash, buf, width, height, r[0] + 7.0 * s, 3.0 * s, r[2] as i32, self.word(on), Color(INK));
        let (middle, half) = ((r[2] - 9.5 * s).round(), (4.0 * s).round());
        let top = ((r[1] + r[3] - half) * 0.5).round();
        for row in 0..half as usize {
            let (y, wide) = (top + row as f32, half - row as f32);
            controls::fill(buf, width, height, [middle - wide, y, middle + wide, y + 1.0], INK);
        }
        controls.target(r, Action::LanguageBox);
    }

    fn word(&self, on: Lang) -> &'static str {
        if self.short { on.short() } else { on.name() }
    }
}

impl App {
    pub(crate) fn lang_box_open(&self) -> bool {
        self.ui.lang_box.open.is_some()
    }

    pub(crate) fn lang_box_close(&mut self) -> bool {
        let was = self.ui.lang_box.open.take().is_some();
        self.dirty |= was;
        was
    }

    /// Opens the list with the keys on the language that is on. One popup at a time.
    fn lang_box_show(&mut self) {
        self.menu_close();
        self.close_files_host_popup();
        self.close_sidebar_host_popup();
        self.close_sidebar_bookmarks_popup();
        self.dirmenu_close();
        if self.wizard_host_popup_open() {
            self.wizard_host_popup_close();
        }
        self.ui.lang_box.open = Lang::ALL.iter().position(|l| *l == self.ui.language);
        self.ui.lang_box.composing = !self.preedit.is_empty() || self.stale_pending;
        self.ui.lang_box.chosen = None;
        self.dirty = true;
    }

    /// Line `at` of the list: the language is changed as by the line of the menu; the one that is on already is only looked at.
    fn lang_box_choose(&mut self, at: usize) {
        self.lang_box_close();
        if let Some(lang) = Lang::ALL.get(at).copied().filter(|l| *l != self.ui.language) {
            self.choose_language(lang);
        }
    }

    /// Whether a press is the second one of a double click that chose a line: what lay under that line gets nothing of it. A pointer that went on to a button there means the button, however soon.
    fn lang_box_again(&mut self) -> bool {
        let ((x, y), near) = (self.ui.mouse, f64::from(5.0 * self.ui.scale.max(1.0)));
        let again = self.ui.lang_box.chosen.is_some_and(|(at, place)| (x - place.0).abs() <= near && (y - place.1).abs() <= near && at.elapsed() < lico_gui_filelist::DOUBLE);
        if !again {
            self.ui.lang_box.chosen = None;
        }
        again
    }

    /// A left press: true when it was the box's, which is every press while the list is open.
    pub(crate) fn lang_box_press(&mut self, hit: &Option<Action>) -> bool {
        match hit {
            Some(Action::LanguageBox) if !self.lang_box_open() => self.lang_box_show(),
            _ if !self.lang_box_open() => return self.lang_box_again(),
            Some(Action::LanguageItem(at)) => {
                self.lang_box_choose(*at);
                self.ui.lang_box.chosen = Some((Instant::now(), self.ui.mouse)); // (from now on: the host may have taken its time)
            }
            Some(Action::Menu(menu)) => self.menu_open_at(*menu), // (closes the list)
            _ => {
                self.lang_box_close();
            }
        }
        true
    }

    /// Another button of the mouse went down while the list is open: it closes and the press goes no further.
    pub(crate) fn lang_box_button(&mut self, state: ElementState) -> bool {
        state == ElementState::Pressed && self.lang_box_close()
    }

    pub(crate) fn lang_box_key(&mut self, event: &KeyEvent) -> bool {
        self.lang_box_typed(&event.logical_key, event.repeat)
    }

    /// The keys of the open list: Up and Down, Enter and Space choose, Escape closes, and that press is the list's until the key is up. A key that opens a menu, goes to another session or ends the
    /// window closes it and does what it does; every other one is the list's, so that nothing is written behind it (what an input method writes: `lang_box_ime`).
    fn lang_box_typed(&mut self, key: &Key, repeat: bool) -> bool {
        if !repeat {
            self.ui.lang_box.closed_by = None;
        } else if self.ui.lang_box.closed_by.as_ref() == Some(key) {
            return true;
        }
        let Some(at) = self.ui.lang_box.open else { return false };
        match key {
            Key::Named(NamedKey::ArrowUp | NamedKey::ArrowDown) => {
                self.ui.lang_box.open = Some(step(Lang::ALL.len(), at, *key == Key::Named(NamedKey::ArrowDown)));
                self.dirty = true;
            }
            Key::Named(NamedKey::Enter | NamedKey::Space) if !repeat => {
                self.lang_box_choose(at);
                self.ui.lang_box.closed_by = Some(key.clone());
            }
            Key::Named(NamedKey::Escape) if !self.ui.mods.control_key() => {
                self.lang_box_close();
                self.ui.lang_box.closed_by = Some(key.clone());
            }
            Key::Named(NamedKey::Alt | NamedKey::Control | NamedKey::Shift | NamedKey::Super) => {}
            Key::Named(NamedKey::F10) => return !self.lang_box_close(),
            _ if self.ui.mods.alt_key() || self.ui.mods.control_key() => return !self.lang_box_close(),
            _ => {}
        }
        true
    }

    /// The input method composes or writes, which goes to the input line and not to the list: the list closes, so that the person sees where it goes. What was being composed before the list was
    /// opened only comes to its end (the next key does that, also one that is for the list) and leaves it open.
    pub(crate) fn lang_box_ime(&mut self, ime: &Ime) {
        let typed = match ime {
            Ime::Preedit(text, _) => !text.is_empty() && *text != self.preedit,
            Ime::Commit(_) => !std::mem::take(&mut self.ui.lang_box.composing),
            Ime::Enabled | Ime::Disabled => false,
        };
        if typed {
            self.lang_box_close();
        }
    }

    /// Whether the list lies over this point: what is under it has no pointer on it.
    pub(crate) fn lang_box_covers(&self, x: f32, y: f32) -> bool {
        self.lang_box_open() && self.ui.lang_box.list.is_some_and(|r| inside(r, x, y))
    }

    /// The pointer moved: true when it came onto the box or left it, or came to another line of the list.
    pub(crate) fn lang_box_hover_moved(&mut self) -> bool {
        let hit = self.ui.controls.hit_box_at(self.ui.mouse.0 as f32, self.ui.mouse.1 as f32).map(|h| &h.action);
        let over = hit == Some(&Action::LanguageBox);
        let line = if let Some(Action::LanguageItem(at)) = hit { Some(*at) } else { None };
        let it = &mut self.ui.lang_box;
        let line = it.open.map(|now| line.unwrap_or(now));
        let changed = over != it.hover || line != it.open;
        (it.hover, it.open) = (over, line);
        changed
    }

    /// The pointer left the window, which it does right over the box: true when it was on it.
    pub(crate) fn lang_box_left(&mut self) -> bool {
        std::mem::take(&mut self.ui.lang_box.hover)
    }

    /// Draws the open list under the box, its right edge at the box's, over everything else.
    pub(crate) fn draw_lang_list(&mut self, buf: &mut [u32], width: usize, height: usize, menu_h: f32) {
        (self.ui.lang_box.list, self.ui.lang_box.items) = (None, Vec::new());
        let (Some(at), Some(r)) = (self.ui.lang_box.open, self.ui.lang_box.rect) else { return };
        let _names = lang::as_is();
        let names: Vec<(String, bool)> = Lang::ALL.iter().map(|l| (format!("{ROOM}{}", l.name()), true)).collect();
        let under = self.ui.controls.hits.len();
        let Some((list, items)) = self.draw_popup_lines(buf, width, height, (r[2], menu_h), &names, at, [0.0, 0.0, r[2], height as f32], Action::LanguageItem) else { return };
        // the edge of the list is no line of it, and what is under the edge is covered all the same
        self.ui.controls.hits.insert(under, Hit { rect: [list[0] - 1.0, list[1] - 1.0, list[2] + 1.0, list[3] + 1.0], action: Action::ModalBackdrop });
        if let Some((on, line)) = Lang::ALL.iter().position(|l| *l == self.ui.language).and_then(|on| Some((on, items.get(on)?))) {
            let side = line[3] - line[1];
            let mark = [line[0] + 5.0 * self.ui.scale.max(1.0), line[1], line[0] + 5.0 * self.ui.scale.max(1.0) + side, line[3]];
            icons::draw(buf, width, height, Icon::Check, mark, INK, if on == at { 0xFF28_4260 } else { 0xFF16_202D });
        }
        (self.ui.lang_box.list, self.ui.lang_box.items) = (Some(list), items);
    }

    /// The box in the window's dump; `items` is empty while the list is closed.
    pub(crate) fn lang_box_json(&self) -> Value {
        let it = &self.ui.lang_box;
        let items: Vec<Value> = Lang::ALL.iter().enumerate().filter(|_| it.open.is_some()).map(|(i, l)| json!({"label": l.name(), "on": *l == self.ui.language, "rect": it.items.get(i)})).collect();
        json!({"rect": it.rect, "label": it.word(self.ui.language), "open": it.open.is_some(), "selected": it.open, "items": items, "hover": it.hover})
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/lang_box_tests.rs"]
mod tests;

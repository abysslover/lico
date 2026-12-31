//! `App` integration for `Editor`: keys (`Shift` selection, `Ctrl+C`/`Ctrl+X`, `Ctrl+Z`/`Ctrl+Y`), mouse drag, paste, and send.

use std::thread;

use serde_json::{json, Value};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::super::picture::fetch_pasted;
use super::super::sidebar_render::clip_cols;
use super::super::{emit_ime, jstr, App, Ev};
use super::{Move, Prompt, MAX_ROWS, PASTE_FETCH};

/// How many columns the one row of the note of a card has for the editor: more than any note is long.
const NOTE_COLS: usize = 1 << 20;

impl App {
    /// The editor's part of the dump. While a panel owns the line (a sign-in code is typed or pasted into it) the dump has the length and not the text.
    pub(crate) fn editor_json(&self) -> Value {
        let mut dump = self.dump_with_chip();
        if self.ui.panel.is_some() {
            (dump["text"], dump["cursor"], dump["selection"], dump["selection_range"], dump["len"]) =
                (Value::Null, Value::Null, Value::Null, Value::Null, json!(self.ed.text().len()));
        }
        dump
    }

    /// The name of the other process that drives the conversation of the open session, when one does (`M25-P30`): the session is read-only here, its box takes no key, no paste and no
    /// composition, and nothing is sent. Not for a call, a page, a terminal or a panel: they have no conversation of a program to share.
    pub(crate) fn read_only_by(&self) -> Option<&str> {
        if self.ui.panel.is_some() || self.ui.calls.active_call.is_some() || self.browser_active() || self.terminal_active() {
            return None;
        }
        self.selected_row().map(|r| r.held_by.as_str()).filter(|name| !name.is_empty())
    }

    /// A text the input method committed: to the search when it is open, to the box otherwise; to neither while another process drives this conversation (`M25-P30`).
    pub(crate) fn ime_commit_text(&mut self, text: &str) {
        if self.ui.enabled && (self.sandbox_put_text(text) || self.files_edit_commit(text)) {
            self.preedit.clear();
            return;
        }
        if self.ui.enabled && self.ui.search.open && self.ui.panel.is_none() {
            self.preedit.clear();
            self.search_put(text);
        } else if self.read_only_by().is_some() {
            emit_ime("ignored", text);
            self.preedit.clear();
        } else {
            emit_ime("commit", text);
            self.voice_clear_span();
            self.words_focus(None); // the word search: the keys follow the text to the input line, as they do for a letter that comes as a key
            self.ed.put(text);
            self.preedit.clear();
            emit_ime("text", self.ed.text());
        }
    }

    /// What the prompt of this frame is: the rows of the input box with the line under it, or the one line of a panel (a sign-in code is never drawn).
    pub(crate) fn prompt_view(&mut self, cols: usize, area_rows: usize) -> Prompt {
        let line = |text: String| Prompt { rows: vec![text], note: None, caret: None };
        if let Some(name) = self.read_only_by() {
            // no box, no caret: what the program of another process says is read here, and nothing is sent to it; the line under it says what brings the box back
            let rows = vec![format!("읽기 전용 ({name})")];
            Prompt { rows, note: self.selected_row().and_then(|r| r.read_only_note()).map(|note| clip_cols(note, cols)), caret: None }
        } else if self.terminal_active() {
            line(self.terminal_status_row(cols)) // the one row under the grid: what the keys do, or a notice of the window
        } else if self.code_entry() {
            line(if self.login_pictured() { " ".into() } else { format!("> {}", self.shown_input()) }) // the painted box is where a code is pasted (`M25-P13`)
        } else if self.browser_active() {
            self.ui.browser.row = self.header_text(); // the one row under the page: where typing goes, the page's state, the notices; the address is the bar at the top (M22-P05a)
            line(self.ui.browser.row.clone())
        } else if self.dashboard_ref().is_some() {
            let _ = self.ed.prompt(NOTE_COLS, 1, ""); // one row, however long the note is
            line(" ".into()) // the note is typed in its own box on the card
        } else if self.text_mode() {
            if !self.preedit.is_empty() {
                self.words_focus(None); // the word search: the mark leaves the sorts or the hit as soon as a syllable is begun, before anything is committed
            }
            self.ed.prompt(cols, (area_rows.saturating_sub(6) / 2).clamp(1, MAX_ROWS), &self.preedit) // the text entry of a panel is edited as the box of a session is, and shows where the cursor stands
        } else if self.ui.panel.is_some() || !self.has_prompt_target() {
            line(format!("> {}[{}]", self.ed.text(), self.preedit)) // one line, with the composition in it
        } else {
            self.chip_prompt(cols, (area_rows.saturating_sub(6) / 2).clamp(1, MAX_ROWS))
        }
    }

    /// True when either conversation/panel lines or prompt editor text are selected and copyable.
    pub(crate) fn can_copy(&self) -> bool {
        self.selection_text().is_some() || (!self.code_entry() && self.ed.has_selection())
    }

    pub(crate) fn can_cut(&self) -> bool {
        self.edits_a_line() && self.ed.has_selection()
    }

    /// Copies conversation text/lines when selected; otherwise copies an active prompt editor selection.
    pub(crate) fn copy_selection(&mut self) {
        if let Some((text, expanded_block)) = self.selection_with_meta() {
            let before = self.ui.copied;
            let flash = if self.ui.copied < u64::MAX {
                crate::gui::tx_sel::format_copy_flash(&text, expanded_block)
            } else {
                "Copy refused: more than 64 KiB selected.".into()
            };
            self.copy_text(text);
            self.ui.flash = Some(if self.ui.copied > before {
                flash
            } else {
                "Copy refused: more than 64 KiB selected.".into()
            });
            self.dirty = true;
            return;
        }
        if !self.code_entry() {
            if let Some(text) = self.ed.selected_text() {
                let before = self.ui.copied;
                self.copy_text(text);
                self.ui.flash = Some(if self.ui.copied > before {
                    "Copied selection.".into()
                } else {
                    "Copy refused: more than 64 KiB selected.".into()
                });
                self.dirty = true;
            }
        }
    }

    /// Cuts the active prompt editor selection onto `CLIPBOARD` without losing text if over the single-transfer limit.
    pub(crate) fn cut_editor_selection(&mut self) -> bool {
        if !self.can_cut() {
            return false;
        }
        let Some(text) = self.ed.selected_text() else { return false };
        if text.len() > super::super::ui::COPY_LIMIT {
            self.ui.flash = Some("Cut refused: more than 60 KiB selected.".into());
            self.dirty = true;
            return true;
        }
        let before = self.ui.copied;
        self.copy_text(text);
        if self.ui.copied > before && self.ed.cut_selection().is_some() {
            emit_ime("text", self.ed.text());
            self.ui.flash = Some("Cut selection.".into());
        }
        self.dirty = true;
        true
    }

    pub(crate) fn ed_mouse_press(&mut self, x: f32, y: f32) -> bool {
        if self.dashboard_ref().is_some() || !self.edits_a_line() || !self.ed.contains(x, y) {
            return false;
        }
        self.ui.sel = None;
        self.ui.tx_sel = None;
        self.ui.tx_drag_anchor = None;
        self.ui.dragging = false;
        self.ui.drag_origin = None;
        self.ui.drag_moved = false;
        self.words_focus(None); // the word search: the press puts the cursor into the words, so the keys go there
        if self.ed.mouse_press(x, y, self.ui.mods.shift_key()) {
            self.dirty = true;
        }
        true
    }

    pub(crate) fn ed_mouse_drag(&mut self, x: f32, y: f32) -> bool {
        if !self.ed.selecting {
            return false;
        }
        if self.ed.mouse_drag(x, y) {
            self.dirty = true;
        }
        true
    }

    /// What the selection's owner sent, for the input box of a session: all of it, normalised, or the reason it was not taken.
    pub(crate) fn box_paste(&mut self, result: Result<String, &'static str>) {
        self.voice_clear_span();
        match result {
            Ok(text) => self.ed.paste(&text),
            Err("too_large") => self.ed.say(format!("Paste refused: more than {} KiB, or sent in pieces.", PASTE_FETCH / 1024)),
            Err("timeout") => self.ed.say("Paste: the owner of the selection did not answer."),
            Err(_) => self.ed.say("Nothing to paste."),
        }
        self.dirty = true;
    }

    /// Where a paste may go: the input line of a session or the text entry of a panel, never during a composition.
    pub(crate) fn paste_allowed(&self) -> bool {
        self.preedit.is_empty() && (self.sandbox_text_mode() || self.files_edit_active() || (self.read_only_by().is_none() && if self.ui.panel.is_some() { self.text_mode() } else { self.has_prompt_target() || self.terminal_active() }))
    }

    /// Ctrl+V and Ctrl+Shift+V paste the clipboard, Shift+Insert the primary selection; only on the person's own key.
    pub(crate) fn paste_key(&mut self, event: &KeyEvent) -> bool {
        let (ctrl, shift) = (self.ui.mods.control_key(), self.ui.mods.shift_key());
        let selection: &'static [u8] = match &event.logical_key {
            _ if ctrl && crate::gui::key_letter(event) == Some('v') => b"CLIPBOARD",
            Key::Named(NamedKey::Insert) if shift && !ctrl => b"PRIMARY",
            _ => return false,
        };
        if !event.repeat {
            self.start_paste(selection);
        }
        true
    }

    /// Ask the owner of a selection for its text (from the paste keys and the menu); nothing happens where no line can take text.
    pub(crate) fn start_paste(&mut self, selection: &'static [u8]) {
        if !self.paste_allowed() || self.ui.paste_pending {
            return;
        }
        let Some(proxy) = self.ui.proxy.clone() else { return };
        self.ui.paste_pending = true;
        let (limit, image_target) = if self.files_edit_active() {
            (PASTE_FETCH, None)
        } else if self.ui.panel.is_some() || self.sandbox_text_mode() {
            (8192, None)
        } else {
            let target = (selection == b"CLIPBOARD" && self.chat_takes_pictures())
                .then(|| self.session_images_dir().map(|dir| (self.session.clone(), dir)))
                .flatten();
            (PASTE_FETCH, target)
        };
        thread::spawn(move || {
            let _ = proxy.send_event(Ev::Paste(fetch_pasted(None, selection, limit, image_target)));
        });
    }

    /// What the selection's owner sent: it goes onto the input line (never echoed, never submitted).
    pub(crate) fn on_paste(&mut self, result: Result<String, &'static str>) {
        self.ui.paste_pending = false;
        if !self.paste_allowed() {
            return;
        }
        if self.sandbox_paste(&result) || self.files_edit_paste(&result) || self.browser_paste(&result) || self.terminal_paste(&result) {
            return;
        }
        if self.ui.panel.is_none() {
            return self.box_paste(result);
        }
        match result {
            Ok(text) => {
                let line: String = text.split(|c| c == '\n' || c == '\r').next().unwrap_or("").chars().filter(|c| !c.is_control()).collect();
                if line.is_empty() {
                    self.paste_notice("Nothing to paste.");
                } else {
                    self.words_focus(None); // the word search: the keys follow the text, as in `ime_commit_text`
                    self.ed.put(&line);
                }
            }
            Err("too_large") => self.paste_notice("Paste refused: more than 8 KiB."),
            Err("timeout") => self.paste_notice("Paste: the owner of the selection did not answer."),
            Err(_) => self.paste_notice("Nothing to paste."),
        }
        self.dirty = true;
    }

    /// True when the keys that move and edit belong to a line of text that shows what is typed: the box of a session or a call, or the text entry of an open panel (never the code of a sign-in, whose stars have no
    /// place to stand between). A panel takes no notice of the session behind it: that one may be read only.
    pub(crate) fn edits_a_line(&self) -> bool {
        self.preedit.is_empty() && if self.ui.panel.is_some() { self.text_mode() && !self.code_entry() } else { self.has_prompt_target() && self.read_only_by().is_none() }
    }

    /// The keys of the input box and of the text entry of a panel, when no composition is in progress (the input method owns the keys then).
    /// Note: `Ctrl+A` is intentionally never bound here — `panel_key` owns `Ctrl+A` for `Accounts`.
    pub(crate) fn edit_key(&mut self, event: &KeyEvent) -> bool {
        self.edit_press(&event.logical_key, crate::gui::key_letter(event), event.repeat)
    }

    pub(crate) fn edit_press(&mut self, key: &Key, letter: Option<char>, repeat: bool) -> bool {
        if self.ui.mods.alt_key() || !self.edits_a_line() {
            return false;
        }
        let (ctrl, shift, panel) = (self.ui.mods.control_key(), self.ui.mods.shift_key(), self.ui.panel.is_some());
        if ctrl && !shift && letter == Some('x') {
            if !repeat {
                let _ = self.cut_editor_selection();
            }
            return true;
        }
        let session = self.prompt_target_id();
        let ed = &mut self.ed;
        let (stamp, empty, note) = (ed.stamp(), ed.is_empty(), ed.take_note());
        let handled = match key {
            Key::Named(NamedKey::Enter) if shift && !ctrl => ed.put("\n") || true,
            Key::Named(NamedKey::ArrowLeft) => {
                ed.move_cursor(shift, if ctrl { Move::WordLeft } else { Move::Left });
                true
            }
            Key::Named(NamedKey::ArrowRight) => {
                ed.move_cursor(shift, if ctrl { Move::WordRight } else { Move::Right });
                true
            }
            Key::Named(NamedKey::Home) if !ctrl && !empty => {
                ed.move_cursor(shift, Move::Home);
                true
            }
            Key::Named(NamedKey::End) if !ctrl && !empty => {
                ed.move_cursor(shift, Move::End);
                true
            }
            Key::Named(NamedKey::ArrowUp | NamedKey::ArrowDown) if panel && !ctrl => {
                ed.move_cursor(shift, if *key == Key::Named(NamedKey::ArrowUp) { Move::Up } else { Move::Down }); // what was sent to the session is not called up into a panel
                true
            }
            Key::Named(NamedKey::ArrowUp) if !ctrl => {
                ed.up_or_recall(shift, &session);
                true
            }
            Key::Named(NamedKey::ArrowDown) if !ctrl => {
                ed.down_or_recall(shift, &session);
                true
            }
            Key::Named(NamedKey::Delete) if !ctrl => ed.delete() || true,
            Key::Named(NamedKey::Backspace) if ctrl => ed.delete_word_back() || true,
            _ if ctrl && !shift && letter == Some('k') => ed.kill_to_end() || true,
            _ if ctrl && !shift && letter == Some('u') => ed.clear() || true,
            _ if ctrl && letter == Some('z') => {
                if !repeat {
                    if shift {
                        ed.redo();
                    } else {
                        ed.undo();
                    }
                }
                true
            }
            _ if ctrl && !shift && letter == Some('y') => {
                if !repeat {
                    ed.redo();
                }
                true
            }
            _ => false,
        };
        if !handled {
            ed.restore_note(note);
            return false;
        }
        if self.ed.stamp() != stamp {
            self.voice_clear_span();
            emit_ime("text", self.ed.text());
        }
        self.dirty = true;
        true
    }

    /// Ctrl+U clears the whole input line (and only that); true when it did.
    pub(crate) fn ui_ctrl_u(&mut self, event: &KeyEvent) -> bool {
        if self.ui.mods.control_key() && crate::gui::key_letter(event) == Some('u') && self.preedit.is_empty() {
            self.ed.clear();
            true
        } else {
            false
        }
    }

    /// The keys that reach the box last: Enter sends, Backspace removes a character/selection, Ctrl+U clears, anything else that is text goes in.
    pub(crate) fn typed_key(&mut self, event: &KeyEvent) {
        if event.state != winit::event::ElementState::Pressed {
            return;
        }
        if self.read_only_by().is_some() {
            return; // another process drives this conversation: the keys do nothing here (`M25-P30`)
        }
        let key = &event.logical_key;
        if *key == Key::Named(NamedKey::Enter) {
            self.voice_clear_span();
            self.send_draft();
        } else if *key == Key::Named(NamedKey::Backspace) {
            if self.preedit.is_empty() && self.ed.backspace() {
                self.voice_clear_span();
                emit_ime("text", self.ed.text());
                self.dirty = true;
            }
        } else if self.ui_ctrl_u(event) {
            self.voice_clear_span();
            emit_ime("text", self.ed.text());
            self.dirty = true;
        } else if let Some(text) = &event.text {
            if !text.chars().any(char::is_control) {
                self.voice_clear_span();
                self.ed.put(text);
                emit_ime("text", self.ed.text());
                self.dirty = true;
            }
        }
    }

    /// Send the draft of the visible session as one input with its own request id; `/exit` and `/quit` dismiss the tab locally instead of sending to the agent.
    pub(crate) fn send_draft(&mut self) {
        self.voice_clear_span();
        if let Some(name) = self.read_only_by().map(str::to_string) {
            self.ed.say(format!("읽기 전용 ({name})")); // nothing is sent to a second program on one conversation (`M25-P30`)
            self.dirty = true;
            return;
        }
        if self.browser_active() {
            self.browser_submit();
            return;
        }
        if let Some(cid) = self.ui.calls.active_call.clone() {
            if matches!(self.ed.text().trim(), "/exit" | "/quit") {
                self.ed.clear();
                emit_ime("text", "");
                self.close_call_tab(&cid);
                self.dirty = true;
                return;
            }
            if cid == super::super::call_column::HOME {
                self.begin_call_with();
                return;
            }
            let Some(text) = self.ed.prepare_send(&cid) else {
                self.dirty = true;
                return;
            };
            self.send_call_say(&cid, text);
            emit_ime("text", self.ed.text());
            self.dirty = true;
            return;
        }
        if self.session.is_empty() || self.picture_send() {
            return;
        }
        if matches!(self.ed.text().trim(), "/exit" | "/quit") {
            let sid = self.session.clone();
            self.ed.clear();
            emit_ime("text", "");
            self.close_tab_by_id(sid);
            self.dirty = true;
            return;
        }
        if let Some(slash_rename) = lico_host::mention::parse_slash_rename(self.ed.text()) {
            match slash_rename {
                Ok(None) => {
                    self.ed.clear();
                    emit_ime("text", "");
                    self.run_cmd(super::super::menu::Cmd::Rename);
                }
                Ok(Some(new_name)) => {
                    let sid = self.session.clone();
                    let reply = self.host_call(json!({"op": "session.rename", "session": sid, "name": new_name}));
                    if reply["ok"] == json!(1) {
                        let raw_sent = self.ed.text().to_string();
                        self.ed.clear();
                        emit_ime("sent", &raw_sent);
                        emit_ime("text", "");
                        self.send("{\"op\":\"status\"}");
                        self.ui.flash = Some(if new_name.trim().is_empty() {
                            "The name is taken away.".into()
                        } else {
                            format!("Renamed to '{}'.", new_name.trim())
                        });
                    } else {
                        self.ui.flash = Some("Rename refused: at most 60 characters.".into());
                    }
                }
                Err(_) => {
                    self.ui.flash = Some("Usage: /rename <name> (single line, at most 60 characters).".into());
                }
            }
            self.dirty = true;
            return;
        }
        if let (Some((group, word)), None) = (super::super::panel::choices_ui::parse_slash(self.ed.text()), self.choices_reason()) {
            // `/model` and `/effort` (also `/model sonnet`) are not sent to the agent: the window for the model and the effort opens instead (`M25-P14b`); a terminal and a local model get the text as it is
            self.ed.clear();
            emit_ime("text", "");
            self.choices_open(group, word);
            return;
        }
        if self.reconnect_instead() {
            return;
        }
        let Some(text) = self.ed.prepare_send(&self.session) else {
            self.dirty = true;
            return;
        };
        let (session, generation) = (self.session.clone(), self.generation);
        let voice_src = self.ui.voice.take_draft(&session).then_some("voice");
        self.send_input_source(&session, generation, text.clone(), false, &[], voice_src);
        emit_ime("sent", &text);
        emit_ime("text", self.ed.text());
        self.dirty = true;
    }

    /// A reply to one of our inputs carries its request id: a refused input returns to its draft, and a line says what the host said.
    pub(crate) fn on_input_reply(&mut self, line: &str) -> bool {
        let Some(id) = jstr(line, "id").filter(|id| id.starts_with("gui-")) else { return false };
        let id = id.to_string();
        if line.contains("\"ok\":0") {
            if let Some((session, text)) = self.pending_inputs.remove(&id) {
                let note = self.input_refused(&id, &session, jstr(line, "error").unwrap_or("refused"));
                self.give_back_to(&session, &text, note);
                self.dirty = true;
            }
        } else {
            self.input_taken(&id);
        }
        true
    }
}

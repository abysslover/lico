//! The right-click menu of the chat (`M25-P14c`): a right click in the conversation of a Claude, Codex or agy session opens a small menu of four lines, `Model: <the one that runs>`,
//! `Effort: <the one that runs>`, `Rename` (`M27-P04`: the field window of F2) and `Reset session...` (`M33-P09`: the one dialog that compacts, ends and goes on, `ctxask.rs`; a local model has these two); a click, Enter or Space on the first two opens the window of the model and the effort (`panel/choices_ui.rs`) with the keys on that row; Escape, a click elsewhere or another
//! mouse button closes it. A terminal, a browser tab, an ended session, an open screen and any other popup get no menu. The values on the lines are what the window already knows of
//! the session (what the program reported and what was chosen); the window then asks the host for the live ones.

use winit::event::{ElementState, KeyEvent, MouseButton};
use winit::keyboard::{Key, NamedKey};

use super::controls::{Action, Rect};
use super::panel::choices_ui::Group;
use super::App;
use serde_json::{json, Value};

/// How many characters of the value a line shows (a long model name is cut, the window shows it whole).
const VALUE_CHARS: usize = 28;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Model,
    Effort,
    /// The one line of the menu of a Chats card (`M25-P19b`): the conversation goes on in another program.
    Continue,
    /// The second line of that menu (`M31-P07o`): the conversation is put away, or taken out again.
    Archive,
    /// The third line of the chat's menu (`M27-P04`): the same field window as F2.
    Rename,
    /// Move the session's working folder (`session.move`), shown under `Rename` for local non-worktree sessions.
    MoveFolder,
    /// The last line of the chat's menu (`M33-P09`): compact, exit, or exit and go on, in one dialog.
    Reset,
    /// The calls of the session with other sessions (`M33-P11`, `call_link.rs`), and one of them when there are several.
    Calls,
    Call,
    /// The lines of the menu of a file's or folder's name (`M31-P17`, `M33-P73`, `filelink.rs`); `Run` only for a file that runs (`runnable.rs`).
    Run,
    OpenFile,
    OpenDir,
    OpenExternal,
    OpenFolder,
    OpenTerminal,
    CopyPath,
    /// The three lines of the menu of a web address (`M31-P09`, `weblink.rs`).
    OpenHere,
    OpenOutside,
    CopyAddress,
}

/// One line of the menu: what it opens and its words.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Item {
    pub kind: Kind,
    pub label: String,
}

/// The open menu: where the pointer was, its lines, the selected one, and where the last frame drew it (the window's own record: the tests and the hit boxes read it).
#[derive(Clone, Default)]
pub struct ChatMenu {
    pub at: (f32, f32),
    pub items: Vec<Item>,
    pub sel: usize,
    pub rect: Rect,
    pub rects: Vec<Rect>,
    /// The session a Chats card is open in (empty when it is not open in Lico): the menu is that card's and not the chat's (`M25-P19b`).
    pub card: Option<String>,
    /// When the card's conversation is not open in Lico (`M25-P20`): what the host needs to read the program's own record of it, or why it cannot be continued from here.
    pub outside: Option<Result<super::continue_ui::Outside, &'static str>>,
    /// The conversation of the card: its program, its id, whether it is archived now, and its display title.
    pub filed: Option<(String, String, bool, String)>,
    /// The file whose name was clicked, and the line the name carried: the menu is that name's.
    pub file: Option<(std::path::PathBuf, Option<u32>)>,
    /// When it opened, for the menu of a file that runs.
    pub since: Option<std::time::Instant>,
    /// The web address that was clicked: the menu is that address's.
    pub web: Option<String>,
    /// The calls of the lines: the menu asks which.
    pub calls: Vec<String>,
}

impl ChatMenu {
    /// The menu that asks which call: the names of the other sessions, the newest first.
    pub(crate) fn of_calls(at: (f32, f32), calls: &[(String, String)]) -> Self {
        let items = calls.iter().map(|(_, name)| Item { kind: Kind::Call, label: format!("\u{21c4} {name}") }).collect();
        ChatMenu { at, items, calls: calls.iter().map(|(id, _)| id.clone()).collect(), ..ChatMenu::default() }
    }
}

/// The lines for a session that runs `model` with `effort` (either may be unknown: the line is then only the name of the row).
#[cfg(test)]
pub(crate) fn items(model: &str, effort: &str) -> Vec<Item> {
    items_with_move(model, effort, false)
}

/// The lines for a session that runs `model` with `effort`, inserting `Move to folder...` under `Rename` when `can_move` is true.
pub(crate) fn items_with_move(model: &str, effort: &str, can_move: bool) -> Vec<Item> {
    let line = |name: &str, value: &str| {
        let value = value.trim();
        if value.is_empty() {
            name.to_string()
        } else if value.chars().count() > VALUE_CHARS {
            format!("{name}: {}...", value.chars().take(VALUE_CHARS - 3).collect::<String>())
        } else {
            format!("{name}: {value}")
        }
    };
    let mut lines = vec![Item { kind: Kind::Model, label: line("Model", model) }, Item { kind: Kind::Effort, label: line("Effort", effort) }];
    lines.extend(plain_items(can_move));
    lines
}

/// The lines every session with a conversation has, a local model's too (`Move to folder...` under `Rename` when eligible).
fn plain_items(can_move: bool) -> Vec<Item> {
    let mut lines = vec![Item { kind: Kind::Rename, label: "Rename".into() }];
    if can_move {
        lines.push(Item { kind: Kind::MoveFolder, label: "Move to folder...".into() });
    }
    lines.push(Item { kind: Kind::Reset, label: "Reset session...".into() });
    lines
}

/// The line after `from` going down or up; `from` at the ends (the selection stops there).
pub(crate) fn step(len: usize, from: usize, down: bool) -> usize {
    if down { (from + 1).min(len.saturating_sub(1)) } else { from.saturating_sub(1) }
}

/// The row of the window that a line opens.
pub(crate) fn group_of(kind: Kind) -> Group {
    match kind {
        Kind::Effort => Group::Effort,
        _ => Group::Model, // (only `Model` asks: the other lines open another screen or none)
    }
}

/// A card under the pointer: the session it is open in (empty for none), how its record is read when it is not, and the conversation when it can be archived.
type CardAt = (String, Option<Result<super::continue_ui::Outside, &'static str>>, Option<(String, String, bool, String)>);

/// The lines of the menu of a card: `archived` is none for one that cannot be put away; `runs`: its program is running; `busy`: a turn is at work, so archiving stops it after confirmation.
pub(crate) fn card_items(archived: Option<bool>, runs: bool, busy: bool) -> Vec<Item> {
    let mut lines = vec![Item { kind: Kind::Continue, label: "Continue in...".into() }];
    if let Some(archived) = archived {
        let label = match (archived, runs, busy) {
            (true, _, _) => "Take out of the archive",
            (false, true, true) => "Archive (stops current work)",
            (false, true, false) => "Archive (ends its program)",
            (false, false, _) => "Archive (read only)",
        };
        lines.push(Item { kind: Kind::Archive, label: label.into() });
    }
    lines
}

impl App {
    fn card_runs(&self, open: &str) -> bool {
        !open.is_empty() && self.ui.rows.iter().any(|r| r.session == open && r.state == "running")
    }

    fn card_busy(&self, open: &str) -> bool {
        !open.is_empty() && self.ui.rows.iter().any(|r| r.session == open && r.holds_a_turn())
    }

    pub(crate) fn chatmenu_close(&mut self) -> bool {
        let was = self.ui.chatmenu.take().is_some();
        self.dirty |= was;
        was
    }

    /// Whether some other screen or popup is open (the chat is then not where the click is aimed).
    fn chatmenu_blocked(&self) -> bool {
        self.ui.panel.is_some()
            || self.ui.menu_open.is_some()
            || self.ui.sidebar.dirmenu.is_some()
            || self.sidebar_host_popup_open()
            || self.ui.sidebar.nav.popup_open
            || self.mention_candidates().is_some()
    }

    /// A mouse button other than the left one. The right button in the chat of an agent session opens the menu there; any button while the menu is open closes it first (a right button then opens it again
    /// where it is now). True when the press was the menu's.
    pub(crate) fn chatmenu_button(&mut self, state: ElementState, button: MouseButton) -> bool {
        if state != ElementState::Pressed {
            return false;
        }
        let was = self.chatmenu_close();
        if button != MouseButton::Right {
            return was;
        }
        if self.card_name_press(true) {
            return true;
        }
        let (x, y) = (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32);
        if let Some((open, outside, filed)) = self.chatmenu_card_at(x, y) {
            if self.chatmenu_blocked() {
                return was;
            }
            self.ui.chatmenu = Some(ChatMenu { at: (x, y), items: card_items(filed.as_ref().map(|f| f.2), self.card_runs(&open), self.card_busy(&open)), card: Some(open), outside, filed, ..ChatMenu::default() });
            self.dirty = true;
            return true;
        }
        let top = self.ui.composed.as_ref().map_or(f32::MAX, |c| c.top as f32);
        let in_chat = x >= self.effective_list_w(self.ui.scale) as f32 && y >= top && !self.ed.contains(x, y) && self.ui.controls.hit_at(x, y).is_none();
        if in_chat && !self.chatmenu_blocked() && self.link_menu() {
            return true;
        }
        let Some(row) = self.selected_row().filter(|_| in_chat && !self.chatmenu_blocked()) else { return was };
        let can_move = self.move_session_reason().is_none();
        let mut items = match self.choices_reason() {
            None => items_with_move(if row.chosen_model.is_empty() { &row.model } else { &row.chosen_model }, &row.effort, can_move),
            Some(_) if row.provider == "local" && row.state != "exited" => plain_items(can_move),
            Some(_) => Vec::new(),
        };
        if !self.calls_of(&row.session).is_empty() {
            items.push(Item { kind: Kind::Calls, label: "Relays with other sessions".into() });
        }
        if items.is_empty() {
            return was;
        }
        self.ui.chatmenu = Some(ChatMenu { at: (x, y), items, ..ChatMenu::default() });
        self.dirty = true;
        true
    }

    /// The Chats card under the pointer, when it is a card of Claude, Codex or agy: the session it is open in (empty when it is not open in Lico) and, then, the conversation as the host reads it
    /// from the program's own files (`M25-P20`), or why it cannot be (a record on another machine, a record that is gone); none anywhere else.
    fn chatmenu_card_at(&self, x: f32, y: f32) -> Option<CardAt> {
        let Some(Action::SidebarChatEntry(key)) = self.ui.controls.hit_at(x, y) else { return None };
        let entry = self.ui.sidebar.chats.entry_by_key(&key)?;
        if !super::continue_ui::PROGRAMS.contains(&entry.provider.as_str()) {
            return None;
        }
        let open = entry.open_session.clone().unwrap_or_default();
        let outside = open.is_empty().then(|| match (&entry.ssh_host, entry.deleted) {
            (Some(_), _) => Err(super::continue_ui::ELSEWHERE),
            (None, true) => Err("the record of this conversation is gone"),
            (None, false) => Ok(super::continue_ui::Outside {
                program: entry.provider.clone(),
                id: entry.provider_session.clone(),
                account: entry.account.clone(),
            }),
        });
        let title = self.ui.rows
            .iter()
            .find(|r| !open.is_empty() && r.session == open)
            .map(|r| r.title(40).trim_end().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| {
                let raw = entry.title.trim();
                if raw.is_empty() { entry.provider_session.clone() } else { raw.chars().take(40).collect() }
            });
        let filed = (entry.ssh_host.is_none() && !entry.deleted).then(|| (entry.provider.clone(), entry.provider_session.clone(), entry.archived, title)); // (a record on another computer is not put away here)
        Some((open, outside, filed))
    }

    /// A left click while the menu is open: on a line it runs it, anywhere else it closes the menu and goes no further. False when no menu is open.
    pub(crate) fn chatmenu_click(&mut self, hit: Option<Action>) -> bool {
        if self.ui.chatmenu.is_none() {
            return false;
        }
        match hit {
            Some(Action::ChatMenuItem(i)) => self.chatmenu_run(i),
            _ => {
                self.chatmenu_close();
            }
        }
        true
    }

    pub(crate) fn chatmenu_hover(&mut self, i: usize) -> bool {
        match self.ui.chatmenu.as_mut() {
            Some(m) if i < m.items.len() && m.sel != i => {
                m.sel = i;
                true
            }
            _ => false,
        }
    }

    /// The keys of the open menu: Up and Down, Enter and Space run the selected line, Escape closes; every other key is the menu's too while it is open.
    pub(crate) fn chatmenu_key(&mut self, event: &KeyEvent) -> bool {
        let Some(m) = self.ui.chatmenu.as_mut() else { return false };
        match &event.logical_key {
            Key::Named(NamedKey::ArrowUp) => m.sel = step(m.items.len(), m.sel, false),
            Key::Named(NamedKey::ArrowDown) => m.sel = step(m.items.len(), m.sel, true),
            Key::Named(NamedKey::Escape) if !event.repeat => {
                self.chatmenu_close();
            }
            Key::Named(NamedKey::Enter | NamedKey::Space) if !event.repeat => {
                let sel = m.sel;
                self.chatmenu_run(sel);
            }
            _ => {}
        }
        self.dirty = true;
        true
    }

    /// Runs line `i`: the menu closes first, and the window of the model and the effort opens with the keys on that line's row.
    pub(crate) fn chatmenu_run(&mut self, i: usize) {
        if self.ui.chatmenu.as_ref().is_some_and(|m| m.items.get(i).is_some_and(|it| it.kind == Kind::Run) && super::runnable::too_soon(m.since)) {
            return;
        }
        let Some(menu) = self.ui.chatmenu.take() else { return };
        self.dirty = true;
        if let Some(item) = menu.items.get(i) {
            match item.kind {
                Kind::Continue => match menu.outside {
                    Some(conversation) => self.continue_open_outside(conversation),
                    None => self.continue_open(&menu.card.clone().unwrap_or_default()),
                },
                Kind::Archive => {
                    if let Some((provider, conversation, archived, title)) = menu.filed {
                        if !archived && menu.card.as_deref().is_some_and(|open| self.card_busy(open)) {
                            self.archive_confirm_open(provider, conversation, title);
                        } else {
                            self.put_away(provider, conversation, title, !archived, false);
                        }
                    }
                }
                Kind::Rename => self.ask_open(super::panel::confirm::Act::Rename),
                Kind::MoveFolder => self.open_session_move(),
                Kind::Reset => self.context_open(&self.session.clone()),
                Kind::Calls => self.calls_choose(menu.at),
                Kind::Call => self.open_call_tab(&menu.calls.get(i).cloned().unwrap_or_default()),
                Kind::Run => self.run_in_terminal(&menu.file.unwrap_or_default().0),
                Kind::OpenFile | Kind::OpenExternal | Kind::OpenFolder | Kind::CopyPath => {
                    let (path, line) = menu.file.unwrap_or_default();
                    self.file_menu_run(item.kind, &path, line);
                }
                Kind::OpenDir | Kind::OpenTerminal => {
                    let (path, _) = menu.file.unwrap_or_default();
                    self.folder_menu_run(item.kind, &path);
                }
                Kind::OpenHere | Kind::OpenOutside | Kind::CopyAddress => self.web_menu_run(item.kind, &menu.web.clone().unwrap_or_default()),
                kind => self.choices_open(group_of(kind), None),
            }
        }
    }

    /// The menu in the window's dump.
    pub(crate) fn chatmenu_json(&self) -> Value {
        match self.ui.chatmenu.as_ref() {
            None => json!({"open": false}),
            Some(m) => {
                let lines: Vec<Value> = m.items.iter().enumerate().map(|(i, it)| json!({"label": it.label, "rect": m.rects.get(i)})).collect();
                json!({"open": true, "selected": m.sel, "rect": m.rect, "items": lines})
            }
        }
    }

    /// Draws the menu at the pointer, kept inside the window, and records where its lines are (for the clicks, the hover and the dump).
    pub(crate) fn draw_chatmenu(&mut self, buf: &mut [u32], width: usize, height: usize) {
        let Some(menu) = self.ui.chatmenu.as_ref() else { return };
        let (at, labels, sel) = (menu.at, menu.items.iter().map(|i| (i.label.clone(), true)).collect::<Vec<_>>(), menu.sel);
        let drawn = self.draw_popup_lines(buf, width, height, at, &labels, sel, [0.0, 0.0, width as f32, height as f32], Action::ChatMenuItem);
        if let (Some((rect, rects)), Some(m)) = (drawn, self.ui.chatmenu.as_mut()) {
            (m.rect, m.rects) = (rect, rects);
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/chatmenu_tests.rs"]
mod tests;

//! The menu bar: File, Session, View, Help. Every entry is an action the window already has, with its key beside it; an entry that cannot act now is
//! greyed and says why. The keyboard (F10, Alt+letter, arrows, Enter, Esc) and the mouse reach the same entries.
//!
//! The menus are trees (`M22-P04a`): the entries of Session and View that the person has no fixed time to use are classified into groups (`Go to`, `This session`, `Share`, `Tools`, `Approvals`,
//! `Edit`, `Find`, `Scroll`, `Text size`, `Show`, `Settings`), each a heading that opens and closes in place; no entry was removed, and every key still works with the menu closed. `menu_entries`
//! stays the flat list of every entry (the rows of an open dropdown are `menu_rows`, headings and the entries of the groups that are open).

use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::panel::confirm::Act;
use super::panel::Step;
use super::App;

pub const TITLES: [&str; 5] = ["File", "Session", "View", "Help", "More"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    NewSession,
    /// The Dashboard of the work directory (`M27-P04`).
    Dashboard,
    /// Open the standalone `ncue` monitor beside Dashboard (`M33-P87`).
    Ncue,
    /// Open the standalone `dcue` catalog beside `ncue` (`M33-P93`).
    Dcue,
    NewBrowser,
    NewTerminal,
    NewLocalBrowser,
    ReopenTab,
    ForgetPages,
    Accounts,
    Quit,
    Next,
    Prev,
    Start,
    Allow,
    Deny,
    Resume,
    Rebind,
    ToggleMode,
    /// The window of the model and the effort of the open session (`M25-P14b`; `/model` in the chat opens the same).
    ModelEffort,
    Rename,
    MoveSession,
    Close,
    Delete,
    SendTo,
    HandOver,
    /// `Continue in...` and `Send again` (`M25-P19b`): a conversation goes on in another program, and is sent again when the host saw no code.
    ContinueIn,
    SendAgain,
    Copy,
    Cut,
    Paste,
    Older,
    Newer,
    Newest,
    FindConversation,
    SearchAll,
    Files,
    ToggleSidebar,
    RefreshFiles,
    NewInViewedDir,
    FilesPrevPage,
    FilesNextPage,
    ToggleHiddenFiles,
    CycleFilesHost,
    CaptureToInput,
    ToggleGroupBy,
    ToggleChatVerbosity,
    /// The Relay tab stands in the tab row or not (`M33-P15`, renamed in `M33-P87`).
    ToggleCallTab,
    /// Toggle live voice STT dictation into the chat composer (`M33-P87`).
    ToggleVoice,
    ToggleEvents,
    FontLarger,
    FontSmaller,
    FontReset,
    /// The theme button's press (`M24-P11d`): dark, light, system, and round again. It has no line in a menu, as the other buttons of the bar that are pictures.
    CycleTheme,
    /// The line of the Settings group that goes round the languages of the window (`M33-P06`).
    CycleLanguage,
    /// The word search of the whole machine (`M25-P28e`): the magnifier of the bar opens it, and presses it again to close it. It has no line in a menu either.
    Words,
    ToggleClipWrite,
    TogglePanes,
    ToggleTalk,
    ToggleNotifications,
    /// The conversation begins with the answers folded, or with every block open (`M25-P09`).
    ToggleFoldAnswers,
    FindLlm,
    SandboxRunner,
    MigrateProject,
    ToggleNativeClaude,
    /// The conversations of Claude may work in the person's own Chrome (`M33-P16`).
    ToggleClaudeChrome,
    /// Isolated agy account homes may read the person's Chrome `DevToolsActivePort` (`M33-P68`).
    ToggleAgyChrome,
    /// The conversations of Claude have the skills and connectors of the claude.ai account (`M33-P58`).
    ToggleClaudeAi,
    ToggleGoesOn,
    ToggleGlobalRules,
    ToggleNativeCodex,
    ToggleVirtualDisplay,
    FleetPauseAll,
    FleetRenewAll,
    FleetContinueStopped,
    FleetStatus,
    FleetCancel,
    StopRealScreen,
    Keys,
    About,
}

pub struct Entry {
    pub label: String,
    pub key: &'static str,
    pub cmd: Cmd,
    pub reason: Option<&'static str>, // why it cannot act now
}

#[derive(Default)]
pub struct MenuGeom {
    pub titles: Vec<[f32; 4]>,
    pub items: Vec<[f32; 4]>,
    /// The groups that are open in the open dropdown (it opens with none).
    pub groups_open: Vec<&'static str>,
}

/// One row of an open dropdown: an entry (at `depth` 1 inside an open group), or the heading of a group.
pub struct MenuRow {
    pub label: String,
    pub key: &'static str,
    pub reason: Option<&'static str>, // why it cannot act now (a heading always can)
    pub depth: u8,
    pub kind: RowKind,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RowKind {
    Entry(usize),           // the index in `menu_entries`
    Group(&'static str, bool), // the group and whether it is open
}

/// The group an entry is classified into, or none for an entry that stays on the dropdown itself. Only what the menu `More` holds is grouped (`M24-P04`): the four menus have a few entries each.
pub(crate) fn group_of(cmd: Cmd) -> Option<&'static str> {
    Some(match cmd {
        Cmd::ReopenTab | Cmd::ForgetPages => "Browser pages",
        Cmd::Resume | Cmd::Rebind | Cmd::Rename | Cmd::MoveSession | Cmd::Delete => "This session",
        Cmd::FindLlm | Cmd::SandboxRunner | Cmd::MigrateProject | Cmd::ToggleVirtualDisplay | Cmd::FleetPauseAll | Cmd::FleetRenewAll | Cmd::FleetContinueStopped | Cmd::FleetStatus | Cmd::FleetCancel => "Tools",
        Cmd::FontLarger | Cmd::FontSmaller | Cmd::FontReset => "Text size",
        Cmd::ToggleGroupBy | Cmd::ToggleChatVerbosity | Cmd::ToggleCallTab | Cmd::ToggleEvents => "Show",
        Cmd::ToggleClipWrite | Cmd::TogglePanes | Cmd::ToggleTalk | Cmd::ToggleNotifications | Cmd::ToggleFoldAnswers | Cmd::CycleLanguage | Cmd::ToggleClaudeChrome | Cmd::ToggleAgyChrome | Cmd::ToggleClaudeAi | Cmd::ToggleGoesOn | Cmd::ToggleGlobalRules | Cmd::ToggleNativeClaude | Cmd::ToggleNativeCodex => "Settings",
        _ => return None,
    })
}

/// What the menu does with a command (`M24-P04`, the owner's classification of 2026-11-24): `Show` stays on its menu, `Key` has no line (its key and the control of its pane stay), `Hide` goes to
/// the menu `More`. (The fourth place of the owner's classification, `Drop`, is not a place: the commands that were dropped are gone, with their lines.)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Place {
    Show,
    Key,
    Hide,
}

pub(crate) fn place_of(cmd: Cmd) -> Place {
    match cmd {
        Cmd::NewSession | Cmd::Accounts | Cmd::NewBrowser | Cmd::ToggleMode | Cmd::ModelEffort | Cmd::SendTo | Cmd::HandOver | Cmd::ContinueIn | Cmd::SendAgain | Cmd::Files | Cmd::Keys => Place::Show,
        Cmd::Quit
        | Cmd::Next
        | Cmd::Prev
        | Cmd::Close
        | Cmd::Allow
        | Cmd::Deny
        | Cmd::Copy
        | Cmd::Cut
        | Cmd::Paste
        | Cmd::StopRealScreen
        | Cmd::ToggleSidebar
        | Cmd::FindConversation
        | Cmd::SearchAll
        | Cmd::CycleTheme
        | Cmd::Words
        | Cmd::NewTerminal
        | Cmd::Dashboard
        | Cmd::Ncue
        | Cmd::Dcue
        | Cmd::ToggleVoice
        | Cmd::Older
        | Cmd::Newer
        | Cmd::Newest => Place::Key,
        _ => Place::Hide,
    }
}

impl App {
    fn entry(label: &str, key: &'static str, cmd: Cmd, reason: Option<&'static str>) -> Entry {
        Entry { label: label.to_string(), key, cmd, reason }
    }

    /// The entries of one menu: the four menus show only what the owner kept on show, and `More` (the fifth) holds what was hidden, from every menu, in the order they had.
    pub(crate) fn menu_entries(&self, menu: usize) -> Vec<Entry> {
        let want = if menu < 4 { Place::Show } else { Place::Hide };
        let from: Vec<usize> = if menu < 4 { vec![menu] } else { (0..4).collect() };
        from.into_iter().flat_map(|m| self.all_entries(m)).filter(|e| place_of(e.cmd) == want).collect()
    }

    /// The entries of one of the four menus as they were before the diet of `M24-P04`, each with what keeps it from acting now (if anything).
    pub(crate) fn all_entries(&self, menu: usize) -> Vec<Entry> {
        let panel = self.ui.panel.is_some();
        let sessions = self.ui.numbered.len();
        let shown = !self.session.is_empty();
        let panel_reason = if panel { Some("close the open panel first") } else { None };
        let none_open = if shown { None } else { Some("no session is open") };
        match menu {
            0 => vec![
                Self::entry("New session", "Ctrl+N", Cmd::NewSession, None),
                Self::entry("Accounts", "Ctrl+A", Cmd::Accounts, None),
                Self::entry("Quit", "Ctrl+Q", Cmd::Quit, None),
            ],
            1 => {
                let two = if sessions >= 2 { None } else { Some("needs two sessions") };
                let win_browser = cfg!(windows).then_some("not available on Windows; use your own browser");
                let win_only = cfg!(windows).then_some("not available on Windows");
                let mut v = vec![
                    Self::entry("New browser tab", "", Cmd::NewBrowser, panel_reason.or(win_browser)),
                    Self::entry("New local browser tab", "", Cmd::NewLocalBrowser, panel_reason.or(win_browser)),
                    Self::entry("Reopen closed tab", "", Cmd::ReopenTab, panel_reason),
                    Self::entry("Clear remembered pages", "", Cmd::ForgetPages, panel_reason),
                    Self::entry("Next session", "Ctrl+Tab", Cmd::Next, two),
                    Self::entry("Previous session", "Ctrl+Shift+Tab", Cmd::Prev, two),
                    Self::entry("Start screen", "Esc", Cmd::Start, panel_reason.or(none_open)),
                ];
                let pending = if self.approval_row_any_panel().is_some() { panel_reason.or(if self.answers_live() { None } else { Some("the card has just come up") }) } else { Some("no approval is pending") };
                let mode_label = match self.selected_row().map(|r| r.mode.as_str()) {
                    Some("default") => "Permission mode: approval",
                    _ => "Permission mode: auto",
                };
                v.push(Self::entry("Resume session", "Ctrl+R", Cmd::Resume, panel_reason.or(self.resume_reason())));
                v.push(Self::entry("Rebind account...", "Ctrl+Shift+B", Cmd::Rebind, panel_reason.or(self.rebind_reason())));
                v.push(Self::entry(mode_label, "Ctrl+Shift+M", Cmd::ToggleMode, panel_reason.or(self.mode_reason())));
                v.push(Self::entry("Model and effort...", "/model", Cmd::ModelEffort, panel_reason.or(self.choices_reason())));
                v.push(Self::entry("Rename session", "F2", Cmd::Rename, panel_reason.or(self.ask_reason(Act::Rename))));
                v.push(Self::entry("Move to folder...", "", Cmd::MoveSession, panel_reason.or(self.move_session_reason())));
                v.push(Self::entry("Close session", "Ctrl+Shift+W", Cmd::Close, panel_reason.or(self.ask_reason(Act::Close))));
                v.push(Self::entry("Delete session", "Ctrl+Delete", Cmd::Delete, panel_reason.or(self.ask_reason(Act::Delete))));
                v.push(Self::entry("Send to session...", "Ctrl+Shift+S", Cmd::SendTo, panel_reason.or(self.send_reason())));
                v.push(Self::entry("Hand over conversation...", "", Cmd::HandOver, panel_reason.or(self.hand_reason())));
                v.push(Self::entry("Continue in...", "", Cmd::ContinueIn, panel_reason.or(self.continue_reason())));
                v.push(Self::entry("Send again", "", Cmd::SendAgain, panel_reason.or(self.again_reason())));
                v.push(Self::entry("Find Local LLM servers...", "", Cmd::FindLlm, panel_reason));
                v.push(Self::entry("Sandbox Runner...", "", Cmd::SandboxRunner, panel_reason.or(win_only)));
                v.push(Self::entry("Migrate project...", "", Cmd::MigrateProject, panel_reason.or(self.migrate_project_reason())));
                v.push(Self::entry("Allow approval", "Y", Cmd::Allow, pending));
                v.push(Self::entry("Deny approval", "N", Cmd::Deny, pending));
                let copy_label = if self.ui.sel.is_none() && self.ui.tx_sel.is_none() && self.ui.panel.is_none() && self.ed.has_selection() { "Copy selected text" } else { "Copy selected lines" };
                v.push(Self::entry(copy_label, "Ctrl+C", Cmd::Copy, if self.can_copy() { None } else { Some("nothing is selected") }));
                v.push(Self::entry("Cut selection", "Ctrl+X", Cmd::Cut, if self.can_cut() { None } else { Some("no prompt text is selected") }));
                v.push(Self::entry("Paste", "Ctrl+V", Cmd::Paste, if self.paste_allowed() { None } else { Some("no text line to paste into") }));
                let vd_label = match self.selected_row().filter(|r| !r.virtual_display.is_empty()) {
                    Some(r) => format!("Virtual display: stop ({})", r.virtual_display),
                    None => "Virtual display: start".into(),
                };
                v.push(Entry { label: vd_label, key: "", cmd: Cmd::ToggleVirtualDisplay, reason: panel_reason.or(win_only).or(self.virtual_display_reason()) });
                v.push(Self::entry("Pause all sessions", "", Cmd::FleetPauseAll, panel_reason));
                v.push(Self::entry("Renew all sessions", "", Cmd::FleetRenewAll, panel_reason));
                v.push(Self::entry("Continue stopped sessions", "", Cmd::FleetContinueStopped, panel_reason));
                v.push(Self::entry("Fleet status", "", Cmd::FleetStatus, panel_reason));
                v.push(Self::entry("Cancel fleet job", "", Cmd::FleetCancel, panel_reason));
                v.push(Self::entry(
                    "Stop real-screen control",
                    "Ctrl+Alt+Esc",
                    Cmd::StopRealScreen,
                    if self.ui.real_screen.is_empty() { Some("not active") } else { None },
                ));
                v
            }
            2 => {
                let fpx = self.font_px() as i64;
                let mut v = vec![
                    Self::entry("Working directory files", "Ctrl+E", Cmd::Files, None),
                ];
                if self.sidebar_shown() {
                    v.push(Entry {
                        label: format!("Left sidebar: {}", if self.ui.sidebar.collapsed { "hidden" } else { "shown" }),
                        key: "Ctrl+B",
                        cmd: Cmd::ToggleSidebar,
                        reason: None,
                    });
                }
                v.extend([
                    Self::entry("Find in conversation", "Ctrl+F", Cmd::FindConversation, panel_reason.or(none_open)),
                    Self::entry("Search all sessions", "Ctrl+Shift+F", Cmd::SearchAll, panel_reason),
                    Self::entry("Older output", "Page Up", Cmd::Older, panel_reason.or(none_open)),
                    Self::entry("Newer output", "Page Down", Cmd::Newer, panel_reason.or(none_open)),
                    Self::entry("Newest output", "End", Cmd::Newest, panel_reason.or(none_open)),
                    Entry {
                        label: format!("Group sessions: {}", if self.ui.group_by_workspace { "workspace" } else { "account" }),
                        key: "Ctrl+Shift+G",
                        cmd: Cmd::ToggleGroupBy,
                        reason: panel_reason,
                    },
                    Entry {
                        label: format!("Chat view: {}", if self.ui.chat_detail { "detail (tools shown)" } else { "chat only" }),
                        key: "",
                        cmd: Cmd::ToggleChatVerbosity,
                        reason: panel_reason,
                    },
                    Entry { label: format!("Relay tab: {}", if self.ui.calls.hidden { "hidden" } else { "shown" }), key: "", cmd: Cmd::ToggleCallTab, reason: panel_reason },
                    Entry {
                        label: format!("Internal events: {}", if self.ui.show_events { "shown" } else { "hidden" }),
                        key: "",
                        cmd: Cmd::ToggleEvents,
                        reason: panel_reason,
                    },
                    Self::entry(
                        "Text size: larger",
                        "Ctrl+=",
                        Cmd::FontLarger,
                        panel_reason.or(if fpx >= 20 { Some("at maximum") } else { None }),
                    ),
                    Self::entry(
                        "Text size: smaller",
                        "Ctrl+-",
                        Cmd::FontSmaller,
                        panel_reason.or(if fpx <= 12 { Some("at minimum") } else { None }),
                    ),
                    Self::entry(
                        "Text size: 14 px (reset)",
                        "Ctrl+0",
                        Cmd::FontReset,
                        panel_reason.or(if fpx == 14 { Some("default size") } else { None }),
                    ),
                    Self::entry("Capture screen to input", "Ctrl+Shift+P", Cmd::CaptureToInput, panel_reason.or(self.capture_input_reason())),
                    Entry {
                        label: format!("Agent clipboard write: {}", if self.ui.clipboard_write { "on" } else { "off" }),
                        key: "",
                        cmd: Cmd::ToggleClipWrite,
                        reason: panel_reason,
                    },
                    Entry {
                        label: format!("Agent pane control: {}", if self.ui.agent_panes_paused.is_some() { "paused" } else if self.ui.agent_panes_off { "off" } else { "on" }),
                        key: "",
                        cmd: Cmd::TogglePanes,
                        reason: panel_reason,
                    },
                    Entry {
                        label: format!("Requests of sessions: {}", if self.ui.agent_talk_asks { "ask me" } else { "always allowed" }),
                        key: "",
                        cmd: Cmd::ToggleTalk,
                        reason: panel_reason,
                    },
                    Entry {
                        label: format!("Desktop notifications: {}", if self.ui.notifications_off { "off" } else { "on" }),
                        key: "",
                        cmd: Cmd::ToggleNotifications,
                        reason: panel_reason,
                    },
                    Entry {
                        label: format!("Start answers folded: {}", if self.ui.block_fold.start_open { "off" } else { "on" }),
                        key: "",
                        cmd: Cmd::ToggleFoldAnswers,
                        reason: panel_reason,
                    },
                    Entry { label: super::lang_host::label(self.ui.language), key: "", cmd: Cmd::CycleLanguage, reason: None },
                    Entry { label: format!("Claude may use my Chrome: {}", if self.ui.claude_chrome { "on" } else { "off" }), key: "", cmd: Cmd::ToggleClaudeChrome, reason: panel_reason },
                    Entry { label: format!("agy may use my Chrome: {}", if self.ui.agy_chrome_off { "off" } else { "on" }), key: "", cmd: Cmd::ToggleAgyChrome, reason: panel_reason },
                    Entry { label: format!("Claude has my claude.ai skills and connectors: {}", if self.ui.claude_ai { "on" } else { "off" }), key: "", cmd: Cmd::ToggleClaudeAi, reason: panel_reason },
                    Entry { label: format!("Long conversations go on by themselves: {}", if self.ui.compacts_instead { "off" } else { "on" }), key: "", cmd: Cmd::ToggleGoesOn, reason: panel_reason },
                    Entry { label: format!("Accounts read my global rules: {}", if self.ui.rules_stay_out { "off" } else { "on" }), key: "", cmd: Cmd::ToggleGlobalRules, reason: panel_reason },
                    Entry { label: self.native_menu_label("claude"), key: "", cmd: Cmd::ToggleNativeClaude, reason: panel_reason },
                    Entry { label: self.native_menu_label("codex"), key: "", cmd: Cmd::ToggleNativeCodex, reason: panel_reason },
                ]);
                v
            }
            _ => vec![Self::entry("Keys", "", Cmd::Keys, None), Self::entry("About Lico", "", Cmd::About, None)],
        }
    }

    /// The rows of an open dropdown: each entry that is not in a group, and for each group its heading (where its first entry is) and, when it is open, its entries after it.
    pub(crate) fn menu_rows(&self, menu: usize) -> Vec<MenuRow> {
        let entries = self.menu_entries(menu);
        let row = |i: usize, depth: u8| MenuRow { label: entries[i].label.clone(), key: entries[i].key, reason: entries[i].reason, depth, kind: RowKind::Entry(i) };
        let mut rows: Vec<MenuRow> = Vec::new();
        let mut done: Vec<&'static str> = Vec::new();
        for (i, e) in entries.iter().enumerate() {
            match group_of(e.cmd) {
                None => rows.push(row(i, 0)),
                Some(g) if done.contains(&g) => {}
                Some(g) => {
                    done.push(g);
                    let open = self.ui.menu_geom.groups_open.contains(&g);
                    rows.push(MenuRow { label: g.to_string(), key: "", reason: None, depth: 0, kind: RowKind::Group(g, open) });
                    if open {
                        rows.extend((0..entries.len()).filter(|j| group_of(entries[*j].cmd) == Some(g)).map(|j| row(j, 1)));
                    }
                }
            }
        }
        rows
    }

    /// Opens or closes a group of the open dropdown and keeps the selection on its heading.
    pub(crate) fn menu_group_set(&mut self, menu: usize, group: &'static str, open: bool) {
        self.ui.menu_geom.groups_open.retain(|g| *g != group);
        if open {
            self.ui.menu_geom.groups_open.push(group);
        }
        self.ui.menu_sel = self.menu_rows(menu).iter().position(|r| r.kind == RowKind::Group(group, open)).unwrap_or(0);
        self.dirty = true;
    }

    /// A click or Enter on a row of the open dropdown: a heading opens or closes, an entry runs.
    pub(crate) fn menu_row_run(&mut self, menu: usize, row: usize) {
        match self.menu_rows(menu).get(row).map(|r| r.kind) {
            Some(RowKind::Group(g, open)) => self.menu_group_set(menu, g, !open),
            Some(RowKind::Entry(i)) => self.menu_run(menu, i),
            None => {}
        }
    }

    pub(crate) fn menu_close(&mut self) {
        self.dirty |= self.ui.menu_open.take().is_some();
    }

    pub(crate) fn menu_open_at(&mut self, menu: usize) {
        self.close_files_host_popup(); self.lang_box_close();
        self.ui.menu_open = Some(menu);
        self.ui.menu_geom.groups_open.clear(); // a dropdown opens with its groups closed
        self.ui.menu_sel = self.menu_rows(menu).iter().position(|r| r.reason.is_none()).unwrap_or(0);
        self.dirty = true;
    }

    /// Run an entry. One that cannot act says why on the first row instead.
    pub(crate) fn menu_run(&mut self, menu: usize, index: usize) {
        let entries = self.menu_entries(menu);
        let Some(entry) = entries.get(index) else { return };
        self.menu_close();
        match entry.reason {
            Some(reason) => self.ui.flash = Some(format!("{}: {reason}", entry.label.split("  ").next().unwrap_or(""))),
            None => self.run_cmd(entry.cmd),
        }
        self.dirty = true;
    }

    pub(crate) fn run_cmd(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::NewSession => self.form_open_wizard(),
            Cmd::NewBrowser => self.browser_prompt(false),
            Cmd::NewTerminal => self.terminal_open_here(),
            Cmd::NewLocalBrowser => self.browser_prompt(true),
            Cmd::CycleTheme => self.cycle_theme(),
            Cmd::CycleLanguage => self.cycle_language(),
            Cmd::Words => self.words_toggle(),
            Cmd::Dashboard => self.dashboard_toggle(),
            Cmd::Ncue => self.open_ncue(),
            Cmd::Dcue => self.open_dcue(),
            Cmd::ToggleVoice => self.toggle_voice(),
            Cmd::ReopenTab => self.browser_reopen(),
            Cmd::ForgetPages => self.browser_forget_pages(),
            Cmd::Accounts => self.panel_open(Step::Accounts),
            Cmd::Quit => self.quit = true,
            Cmd::Next => {
                self.panel_close();
                self.step_session(1);
            }
            Cmd::Prev => {
                self.panel_close();
                self.step_session(-1);
            }
            Cmd::Start => self.go_start(),
            Cmd::Allow => self.answer_approval(true),
            Cmd::Deny => self.answer_approval(false),
            Cmd::Resume => self.resume_session_via("gui:menu"),
            Cmd::Rebind => self.open_rebind(),
            Cmd::ToggleMode => self.toggle_session_mode(),
            Cmd::ModelEffort => self.choices_open(super::panel::choices_ui::Group::Model, None),
            Cmd::Rename => self.ask_open(Act::Rename),
            Cmd::MoveSession => self.open_session_move(),
            Cmd::Close => self.ask_open(Act::Close),
            Cmd::Delete => self.ask_open(Act::Delete),
            Cmd::SendTo => self.send_ask(),
            Cmd::HandOver => self.hand_ask(),
            Cmd::ContinueIn => self.continue_ask(),
            Cmd::SendAgain => self.continue_again(),
            Cmd::Copy => self.copy_selection(),
            Cmd::Cut => {
                let _ = self.cut_editor_selection();
            }
            Cmd::Paste => self.start_paste(b"CLIPBOARD"),
            Cmd::Older => self.scroll_page(true),
            Cmd::Newer => self.scroll_page(false),
            Cmd::Newest => {
                let back = self.ui.scroll as isize;
                self.scroll_by(-back);
            }
            Cmd::FindConversation => self.open_search(false),
            Cmd::SearchAll => self.open_search(true),
            Cmd::Files => self.files_open(),
            Cmd::ToggleSidebar => self.toggle_sidebar_collapsed(),
            Cmd::RefreshFiles => self.files_refresh(),
            Cmd::NewInViewedDir => self.files_new_session_here(),
            Cmd::FilesPrevPage => self.files_step_page(-1),
            Cmd::FilesNextPage => self.files_step_page(1),
            Cmd::ToggleHiddenFiles => self.toggle_hidden_files(),
            Cmd::CycleFilesHost => self.toggle_files_host_popup(),
            Cmd::CaptureToInput => self.capture_to_input(),
            Cmd::ToggleGroupBy => self.toggle_group_by(),
            Cmd::ToggleChatVerbosity => self.toggle_chat_verbosity(),
            Cmd::ToggleCallTab => self.toggle_call_tab(),
            Cmd::ToggleEvents => self.toggle_show_events(),
            Cmd::FontLarger => self.step_font_px(1),
            Cmd::FontSmaller => self.step_font_px(-1),
            Cmd::FontReset => self.step_font_px(0),
            Cmd::ToggleClipWrite => self.toggle_clipboard_write(),
            Cmd::TogglePanes => self.toggle_agent_panes(),
            Cmd::ToggleTalk => self.toggle_agent_talk(),
            Cmd::ToggleNotifications => self.toggle_notifications(),
            Cmd::ToggleFoldAnswers => self.toggle_fold_answers(),
            Cmd::FindLlm => self.llm_find_open(),
            Cmd::SandboxRunner => self.sandbox_open(),
            Cmd::MigrateProject => self.open_project_migrate_here(),
            Cmd::ToggleClaudeChrome => self.toggle_claude_chrome(),
            Cmd::ToggleAgyChrome => self.toggle_agy_chrome(),
            Cmd::ToggleClaudeAi => self.toggle_claude_ai(),
            Cmd::ToggleGoesOn => self.toggle_goes_on(),
            Cmd::ToggleGlobalRules => self.toggle_global_rules(),
            Cmd::ToggleNativeClaude => self.toggle_native("claude"),
            Cmd::ToggleNativeCodex => self.toggle_native("codex"),
            Cmd::ToggleVirtualDisplay => self.toggle_virtual_display(),
            Cmd::FleetPauseAll => self.fleet_pause_all(),
            Cmd::FleetRenewAll => self.fleet_renew_all(),
            Cmd::FleetContinueStopped => self.fleet_continue_stopped(),
            Cmd::FleetStatus => self.fleet_status(),
            Cmd::FleetCancel => self.fleet_cancel(),
            Cmd::StopRealScreen => self.stop_real_screen(),
            Cmd::Keys => self.panel_open(Step::Keys),
            Cmd::About => self.panel_open(Step::About),
        }
    }

    /// F10 and Alt+letter open the bar, arrows move, Enter runs, Esc closes; Ctrl+Q quits. True when the key was taken.
    pub(crate) fn menu_key(&mut self, event: &KeyEvent) -> bool {
        let (ctrl, alt) = (self.ui.mods.control_key(), self.ui.mods.alt_key());
        let letter = super::key_letter(event);
        if ctrl && !alt && letter == Some('q') {
            self.quit = true;
            return true;
        }
        if !self.ui.menu {
            return false;
        }
        match &event.logical_key {
            Key::Named(NamedKey::F10) => {
                if self.ui.menu_open.is_some() {
                    self.menu_close();
                } else {
                    self.menu_open_at(0);
                }
                return true;
            }
            _ if alt && !ctrl => {
                if let Some(i) = letter.and_then(|ch| ['f', 's', 'v', 'h', 'm'].iter().position(|&l| l == ch)) {
                    self.menu_open_at(i);
                    return true;
                }
            }
            _ => {}
        }
        let Some(open) = self.ui.menu_open else { return false };
        let rows = self.menu_rows(open);
        let entries = self.menu_entries(open);
        let on = rows.get(self.ui.menu_sel).map(|r| r.kind);
        let group_here = match on {
            Some(RowKind::Group(g, o)) => Some((g, o)),
            Some(RowKind::Entry(i)) if rows[self.ui.menu_sel].depth > 0 => group_of(entries[i].cmd).map(|g| (g, true)),
            _ => None,
        };
        match &event.logical_key {
            Key::Named(NamedKey::Escape) => self.menu_close(),
            Key::Named(NamedKey::ArrowLeft) => match group_here {
                Some((g, true)) => self.menu_group_set(open, g, false), // a group that is open closes (from its heading or from an entry in it)
                _ => self.menu_open_at((open + TITLES.len() - 1) % TITLES.len()),
            },
            Key::Named(NamedKey::ArrowRight) => match group_here {
                Some((g, false)) => self.menu_group_set(open, g, true),
                _ => self.menu_open_at((open + 1) % TITLES.len()),
            },
            Key::Named(NamedKey::ArrowDown) | Key::Named(NamedKey::ArrowUp) => {
                let step: isize = if event.logical_key == Key::Named(NamedKey::ArrowDown) { 1 } else { -1 };
                let n = rows.len() as isize;
                let mut i = self.ui.menu_sel as isize;
                for _ in 0..n {
                    i = (i + step).rem_euclid(n);
                    if rows[i as usize].reason.is_none() {
                        break; // entries that cannot act are skipped by the arrows
                    }
                }
                self.ui.menu_sel = i as usize;
                self.dirty = true;
            }
            Key::Named(NamedKey::Enter) => self.menu_row_run(open, self.ui.menu_sel),
            _ => {} // while a menu is open nothing else reaches the window
        }
        true
    }

    fn toggle_clipboard_write(&mut self) {
        let next = !self.ui.clipboard_write;
        let reply = self.host_call(serde_json::json!({"op": "settings.set", "clipboard_write": next}));
        if reply["ok"] == serde_json::json!(1) {
            self.ui.clipboard_write = reply["settings"]["clipboard_write"] == serde_json::json!(true);
            self.send("{\"op\":\"status\"}");
            self.ui.flash = Some(if self.ui.clipboard_write {
                "Agent clipboard write is on (each write still asks you).".into()
            } else {
                "Agent clipboard write is off.".into()
            });
        } else {
            self.ui.flash = Some("Could not change the clipboard setting.".into());
        }
    }

    /// The setting `fold_answers` (`M25-P09`): the host keeps it; what the window shows changes when the host has said yes.
    pub(crate) fn toggle_fold_answers(&mut self) {
        let next = self.ui.block_fold.start_open; // open now: the next is folded to begin with
        let reply = self.host_call(serde_json::json!({"op": "settings.set", "fold_answers": next}));
        if reply["ok"] == serde_json::json!(1) {
            self.sync_settings(&reply["settings"]);
            self.send("{\"op\":\"status\"}");
            self.ui.flash = Some(if self.ui.block_fold.start_open {
                "Every block of a conversation begins open.".into()
            } else {
                "The answers of agents and peers begin folded: click one to open it.".into()
            });
        } else {
            self.ui.flash = Some("Could not change the setting.".into());
        }
    }

    /// The setting `agent_talk` (`M31-P07j`): whether sessions send to and read one another with no question.
    fn toggle_agent_talk(&mut self) {
        let reply = self.host_call(serde_json::json!({"op": "settings.set", "agent_talk": self.ui.agent_talk_asks}));
        if reply["ok"] == serde_json::json!(1) {
            self.sync_settings(&reply["settings"]);
            self.send("{\"op\":\"status\"}");
        }
        self.ui.flash = Some(match (reply["ok"] == serde_json::json!(1), self.ui.agent_talk_asks) {
            (false, _) => "Could not change the setting.".into(),
            (_, true) => "You are asked before a session writes to another or reads it.".into(),
            (_, false) => "Sessions write to and read one another without asking you.".into(),
        });
    }

    fn toggle_claude_chrome(&mut self) {
        let reply = self.host_call(serde_json::json!({"op": "settings.set", "claude_chrome": !self.ui.claude_chrome}));
        if reply["ok"] == serde_json::json!(1) {
            self.ui.claude_chrome = reply["settings"]["claude_chrome"] == serde_json::json!(true);
            self.send("{\"op\":\"status\"}");
            let said = if self.ui.claude_chrome { "Conversations of Claude that start from now on can work in your Chrome, signed in as you." } else { "Conversations of Claude that start from now on cannot use your Chrome." };
            self.ui.flash = Some(said.into());
        } else {
            self.ui.flash = Some("Could not change the Chrome setting.".into());
        }
    }

    fn toggle_agy_chrome(&mut self) {
        let reply = self.host_call(serde_json::json!({"op": "settings.set", "agy_chrome": self.ui.agy_chrome_off}));
        if reply["ok"] == serde_json::json!(1) {
            self.ui.agy_chrome_off = reply["settings"]["agy_chrome"] == serde_json::json!(false);
            self.send("{\"op\":\"status\"}");
            let said = if self.ui.agy_chrome_off {
                "Isolated agy accounts can no longer use your Chrome remote debugging port."
            } else {
                "Isolated agy accounts can now use your Chrome remote debugging port."
            };
            self.ui.flash = Some(said.into());
        } else {
            self.ui.flash = Some("Could not change the Chrome setting.".into());
        }
    }

    fn toggle_claude_ai(&mut self) {
        let reply = self.host_call(serde_json::json!({"op": "settings.set", "claude_ai": !self.ui.claude_ai}));
        if reply["ok"] == serde_json::json!(1) {
            self.ui.claude_ai = reply["settings"]["claude_ai"] == serde_json::json!(true);
            self.send("{\"op\":\"status\"}");
            let said = if self.ui.claude_ai { "Conversations of Claude that start from now on have the skills and connectors of your claude.ai account." } else { "Conversations of Claude that start from now on begin without the connectors of your claude.ai account and the skills of Anthropic there." };
            self.ui.flash = Some(said.into());
        } else {
            self.ui.flash = Some("Could not change the setting.".into());
        }
    }

    fn toggle_global_rules(&mut self) {
        let reply = self.host_call(serde_json::json!({"op": "settings.set", "global_rules": self.ui.rules_stay_out}));
        if reply["ok"] == serde_json::json!(1) {
            self.ui.rules_stay_out = reply["settings"]["global_rules"] == serde_json::json!(false);
            self.send("{\"op\":\"status\"}");
            let said = if self.ui.rules_stay_out { "Sessions of an account that start from now on do not read your global rules." } else { "Sessions of an account that start from now on read your global rules." };
            self.ui.flash = Some(said.into());
        } else {
            self.ui.flash = Some("Could not change the setting.".into());
        }
    }

    fn toggle_goes_on(&mut self) {
        let reply = self.host_call(serde_json::json!({"op": "settings.set", "goes_on": self.ui.compacts_instead}));
        if reply["ok"] == serde_json::json!(1) {
            self.ui.compacts_instead = reply["settings"]["goes_on"] == serde_json::json!(false);
            self.send("{\"op\":\"status\"}");
            let said = if self.ui.compacts_instead { "Long conversations are compacted by their programs again." } else { "A conversation that gets long goes on by itself in an empty context, with its last part." };
            self.ui.flash = Some(said.into());
        } else {
            self.ui.flash = Some("Could not change how long conversations go on.".into());
        }
    }

    fn toggle_notifications(&mut self) {
        let next = self.ui.notifications_off;
        let reply = self.host_call(serde_json::json!({"op": "settings.set", "notifications": next}));
        if reply["ok"] == serde_json::json!(1) {
            self.ui.notifications_off = reply["settings"]["notifications"] == serde_json::json!(false);
            self.send("{\"op\":\"status\"}");
            self.ui.flash = Some(if self.ui.notifications_off {
                "Desktop notifications are off.".into()
            } else {
                "Desktop notifications are on (when no window is open).".into()
            });
        } else {
            self.ui.flash = Some("Could not change the notification setting.".into());
        }
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/menu_tests.rs"]
mod tests;

//! What a press does in the files window (`M32`): an entry is selected by one click and opened by two, a folder is entered, Markdown is shown here and every other file goes to the program the system has
//! for it; the buttons over the list go back, forward and up; the right button opens a menu whose questions come back to the window they were asked from. What opening an entry does and which folder
//! comes next is decided by `lico-gui-filelist`.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use lico_gui_filelist::{crumbs, opening, Column, Crumb, Opening};
use serde_json::{json, Value};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::super::controls::{Action, FileSpot};
use super::super::dirmenu::{self, child_path, first_enabled, target_for, DirMenu, Item, Kind, Target};
use super::super::jobs::{AsyncDone, AsyncJob};
use super::super::{archive, dirops, runnable, App, Ev};
use super::confirm::Act;
use super::files_render::{calc_page_size, HEAD};
use super::files_ui::Explorer;
use super::Step;

/// A program that ends with an error this soon has not opened the file; one that ends later is a program the person closed.
const REFUSED_WITHIN: Duration = Duration::from_secs(5);

/// Hands `target` to `program`; when that says soon that it cannot open it, the window is told.
fn spawn_external(program: &str, target: &str, tell: Option<winit::event_loop::EventLoopProxy<Ev>>) -> bool {
    let began = Instant::now();
    let Ok(mut child) = Command::new(program).arg(target).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return false };
    let path = target.to_string();
    std::thread::spawn(move || {
        let failed = child.wait().is_ok_and(|s| !s.success()) && began.elapsed() < REFUSED_WITHIN;
        if let (true, Some(tell)) = (failed, tell) {
            let _ = tell.send_event(Ev::Async(AsyncDone { job: AsyncJob::Unopened { path }, reply: Value::Null }));
        }
    });
    true
}

impl Explorer {
    /// The parts of the path; the person's home folder is one of them on this computer.
    pub(super) fn crumbs(&self) -> Vec<Crumb> {
        let home = std::env::var("HOME").ok().filter(|_| self.ssh_host.is_none());
        crumbs(&self.cwd, home.as_deref())
    }

    /// A folder is listed (and not a file shown, a computer waited for or one that does not answer).
    pub(super) fn lists(&self) -> bool {
        self.preview.is_none() && !self.unreachable && !(self.loading.is_some() && self.entries.is_empty())
    }
}

impl App {
    pub(crate) fn files_ref(&self) -> Option<&Explorer> {
        self.ui.panel.as_ref().filter(|p| p.step == Step::Files).and_then(|p| p.files.as_ref())
    }

    /// A folder or a file is shown in the files window: Alt with the arrows and the side buttons of the mouse walk there and not in the left column.
    pub(crate) fn files_listed(&self) -> bool {
        self.files_ref().is_some_and(|ex| ex.lists() || ex.preview.is_some())
    }

    pub(super) fn files_mut(&mut self) -> Option<&mut Explorer> {
        self.ui.panel.as_mut().filter(|p| p.step == Step::Files).and_then(|p| p.files.as_mut())
    }

    pub(super) fn files_say(&mut self, words: String) {
        if let Some(p) = self.ui.panel.as_mut() {
            p.notice = words;
        }
        self.dirty = true;
    }

    /// The window goes to another folder; coming up out of a folder, the list stands on it.
    pub(super) fn files_go(&mut self, to: &str, step: fn(&mut Explorer, &str)) {
        let Some((from, trail)) = self.files_ref().map(|ex| (ex.cwd.clone(), ex.trail.clone())) else { return };
        if let Some(ex) = self.files_mut() {
            step(ex, to);
        }
        if !self.files_load_dir(to, false) {
            if let Some(ex) = self.files_mut() {
                ex.trail = trail; // the folder cannot be shown: the window is where it was
            }
            return;
        }
        if let Some((parent, name)) = from.rsplit_once('/') {
            if self.files_ref().is_some_and(|ex| ex.cwd == if parent.is_empty() { "/" } else { parent }) {
                self.files_point_at(name);
            }
        }
    }

    /// A press on a place of the files window.
    pub(crate) fn files_spot(&mut self, spot: FileSpot) {
        self.dirty = true;
        if self.files_ref().is_some_and(|ex| ex.preview.is_some()) {
            return self.files_page_spot(spot);
        }
        let Some(ex) = self.files_ref().filter(|ex| ex.lists()) else { return };
        let went: fn(&mut Explorer, &str) = |ex, to| {
            let from = ex.cwd.clone();
            ex.trail.went(&from, to);
        };
        match spot {
            FileSpot::Entry(i) => self.files_press_entry(i),
            FileSpot::Ground | FileSpot::Shape | FileSpot::Link(_) | FileSpot::Edit | FileSpot::Save | FileSpot::Fmt(_) => {}
            FileSpot::OpenExternal => {
                if ex.ssh_host.is_some() {
                    self.files_say(lico_gui_primitives::lang::say("this machine only").into_owned());
                    return;
                }
                let (path, is_dir) = match ex.selected_entry().filter(|e| e.kind == "file") {
                    Some(file) => (child_path(&ex.cwd, &file.name), false),
                    None => (ex.cwd.clone(), true),
                };
                self.files_say(super::super::reveal::reveal_status(&path, is_dir));
            }
            FileSpot::Up => {
                if let Some(up) = ex.parent.clone() {
                    self.files_go(&up, went);
                }
            }
            FileSpot::Crumb(i) => {
                if let Some(to) = ex.crumbs().into_iter().nth(i).map(|c| c.path).filter(|to| *to != ex.cwd) {
                    self.files_go(&to, went);
                }
            }
            FileSpot::Back => {
                if let Some(to) = ex.trail.clone().back(&ex.cwd) {
                    self.files_go(&to, |ex, _| {
                        let now = ex.cwd.clone();
                        ex.trail.back(&now);
                    });
                }
            }
            FileSpot::Forward => {
                if let Some(to) = ex.trail.clone().forward(&ex.cwd) {
                    self.files_go(&to, |ex, _| {
                        let now = ex.cwd.clone();
                        ex.trail.forward(&now);
                    });
                }
            }
            FileSpot::Heading(i) => {
                let page = calc_page_size(self.ui.panel_rows);
                if let (Some(column), Some(ex)) = (Column::ALL.get(i), self.files_mut()) {
                    let stood = ex.selected_entry().map(|e| e.name.clone());
                    ex.order.press(*column);
                    ex.arrange();
                    ex.point_at(&stood.unwrap_or_default());
                    ex.show_cursor(page);
                }
            }
        }
    }

    /// Whether the entry `name` of the list is a file of this computer that runs.
    fn files_runs(&self, name: &str) -> bool {
        self.files_ref().is_some_and(|ex| ex.ssh_host.is_none() && runnable::command(std::path::Path::new(&child_path(&ex.cwd, name))).is_some())
    }

    /// One click selects the entry, the second one opens it; a file that runs asks with its menu.
    fn files_press_entry(&mut self, i: usize) {
        let Some(ex) = self.files_mut() else { return };
        let Some(name) = ex.entries.get(i).map(|e| e.name.clone()) else { return };
        ex.cursor = i;
        if ex.press.on(&name, Instant::now()) {
            let (x, y) = (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32);
            if !(self.files_runs(&name) && self.files_menu_at(x, y)) {
                self.files_activate();
            }
        }
    }

    /// Alt with the arrows: back, forward and up, as in every files window.
    pub(super) fn files_walk_key(&mut self, event: &KeyEvent) -> bool {
        let spot = match &event.logical_key {
            Key::Named(NamedKey::ArrowLeft) => FileSpot::Back,
            Key::Named(NamedKey::ArrowRight) => FileSpot::Forward,
            Key::Named(NamedKey::ArrowUp) => FileSpot::Up,
            _ => return false,
        };
        if !event.repeat {
            self.files_spot(spot);
        }
        true
    }

    /// Hands a file to the program the system has for it (`LICO_OPEN_CMD` instead when it is set).
    pub(crate) fn open_external_target(&mut self, target: &str, display_name: &str) {
        let custom = std::env::var("LICO_OPEN_CMD").ok().filter(|s| !s.trim().is_empty());
        if let Some(p) = self.ui.panel.as_mut() {
            p.last_error.clear();
            if let Some(ex) = p.files.as_mut() {
                ex.last_opened = Some(target.to_string());
            }
        }
        let tell = self.ui.proxy.clone();
        self.files_say(if let Some(cmd) = custom {
            if spawn_external(&cmd, target, tell) {
                format!("Opened with system default: {display_name}")
            } else {
                format!("Could not run {cmd} for {display_name}.")
            }
        } else if std::env::var_os("LICO_NO_AUTO_OPEN").is_some() {
            format!("System open suppressed (LICO_NO_AUTO_OPEN): {display_name}")
        } else {
            #[cfg(windows)]
            {
                if lico_os::sys::open_url(target).is_ok() {
                    format!("Opened with system default: {display_name}")
                } else {
                    format!("Could not open with system default: {display_name}")
                }
            }
            #[cfg(not(windows))]
            {
                if spawn_external("xdg-open", target, tell) {
                    format!("Opened with system default: {display_name}")
                } else {
                    format!("xdg-open is not available: {target}")
                }
            }
        });
    }

    /// The system had no program for the file: a text is shown here, and of anything else it is said.
    pub(crate) fn on_unopened(&mut self, path: &str) {
        if !self.files_ref().is_some_and(|ex| ex.lists() && ex.last_opened.as_deref() == Some(path)) {
            return; // the person has gone on to something else
        }
        let name = path.rsplit('/').next().unwrap_or(path).to_string();
        let text = self.files_load_preview(path, false) && self.files_ref().and_then(|ex| ex.preview.as_ref()).is_some_and(|pv| !pv.binary);
        if text {
            return self.files_say(format!("This computer has no program for {name}, so its text is shown here."));
        }
        if let Some(ex) = self.files_mut() {
            ex.preview = None;
        }
        self.files_say(format!("This computer has no program that opens {name}."));
    }

    /// Opens what the list stands on (Enter, or the second click).
    pub(super) fn files_activate(&mut self) {
        let Some(ex) = self.files_ref() else { return };
        if ex.loading.is_some() && ex.entries.is_empty() && ex.preview.is_none() {
            return self.toggle_files_host_popup();
        }
        if ex.unreachable {
            if ex.cursor == 0 {
                self.toggle_files_host_popup();
            } else {
                let _ = self.restore_prev_files_host();
            }
            return;
        }
        let Some(item) = ex.selected_entry().cloned() else { return };
        let ssh = ex.ssh_host.clone();
        let full = child_path(&ex.cwd, &item.name);
        if item.kind == "file" && self.open_file_smart(ssh.as_deref(), &full, &item.name) {
            return;
        }
        match opening(&item.kind, &item.name, item.external, ssh.is_some()) {
            Opening::Enter => self.files_go(&full, |ex, to| {
                let from = ex.cwd.clone();
                ex.trail.went(&from, to);
            }),
            Opening::Here => {
                let _ = self.files_load_preview(&full, true);
            }
            Opening::System => self.open_external_target(&full, &item.name),
            Opening::Not(why) => self.files_say(format!("{} cannot be opened: {why}.", item.name)),
        }
    }

    /// The text of the file the list stands on, shown here whatever program the system has for it (Space, and a line of the menu).
    pub(super) fn files_show_here(&mut self) {
        let Some(ex) = self.files_ref().filter(|ex| ex.lists()) else { return };
        let Some(item) = ex.selected_entry().filter(|e| e.kind == "file").cloned() else { return };
        let full = child_path(&ex.cwd, &item.name);
        let _ = self.files_load_preview(&full, false);
    }

    /// A click on a line of the text: the lines of the list are the entries, as they are drawn.
    pub(crate) fn files_click(&mut self, line: usize) -> bool {
        let page = calc_page_size(self.ui.panel_rows);
        let Some(ex) = self.files_ref() else { return false };
        if ex.preview.is_some() {
            if line != 0 {
                return false;
            }
            self.files_leave_preview();
            return true;
        }
        let (start, end, _, _) = ex.page_window(page);
        if !ex.lists() {
            if line >= end {
                return false;
            }
            if let Some(ex) = self.files_mut() {
                ex.cursor = line;
            }
            self.files_activate();
            return true;
        }
        match line.checked_sub(HEAD).map(|row| start + row).filter(|i| *i < end) {
            Some(i) => self.files_spot(FileSpot::Entry(i)),
            None => return false,
        }
        true
    }

    /// Out of a file that was shown: to the one a link was followed from, to the list it was opened from, or to the conversation.
    pub(super) fn files_leave_preview(&mut self) {
        if self.files_read_back() {
            return;
        }
        if self.files_ref().is_some_and(|ex| ex.preview_from_sidebar) {
            if let Some(p) = self.ui.panel.as_mut() {
                p.files = None;
            }
            self.ui.files_tab = None;
            self.panel_close();
            self.sync_view_after_panel_close();
        } else {
            if let Some(ex) = self.files_mut() {
                ex.preview = None;
            }
            self.ui.files_tab = None;
            self.files_say(String::new());
        }
        self.dirty = true;
    }

    /// The right button in the files window: a menu for the entry under it, or for the folder.
    pub(crate) fn files_menu_at(&mut self, x: f32, y: f32) -> bool {
        if self.ui.menu_open.is_some() || self.files_host_popup_open() || x < self.effective_list_w(self.ui.scale) as f32 {
            return false;
        }
        let at = match self.ui.controls.hit_at(x, y) {
            Some(Action::Files(FileSpot::Entry(i))) => Some(i),
            Some(Action::Files(FileSpot::Ground)) => None,
            Some(Action::Files(spot @ FileSpot::Link(_))) => {
                self.files_spot(spot); // a link asks with either button
                return true;
            }
            _ => return false,
        };
        let Some(ex) = self.files_mut().filter(|ex| ex.lists()) else { return false };
        if let Some(i) = at {
            ex.cursor = i;
        }
        let row = at.and_then(|i| ex.entries.get(i)).map(|e| (e.name.clone(), e.kind.clone()));
        let (target, far) = (target_for(&ex.cwd, row.as_ref().map(|(n, k)| (n.as_str(), k.as_str()))), ex.ssh_host.is_some());
        let items = self.files_menu_items(&target, far);
        let sel = first_enabled(&items).unwrap_or(0);
        self.ui.sidebar.dirmenu = Some(DirMenu { at: (x, y), target, items, sel, rect: [0.0; 4], rects: Vec::new(), files: true, since: std::time::Instant::now() });
        self.dirty = true;
        true
    }

    /// The lines of that menu: only those that mean something for what is under the pointer, and the reason beside one that cannot be used now.
    fn files_menu_items(&self, target: &Target, far: bool) -> Vec<Item> {
        let line = |kind, label, reason| Item { kind, label, reason };
        let here = far.then_some("it is on another computer");
        let work = here.or(self.ui.sidebar.archive_busy.then_some("an archive is being made"));
        let Some((name, kind)) = &target.row else {
            return vec![
                line(Kind::NewFolder, "New folder", here),
                line(Kind::OpenTerminal, "Open terminal here", None),
                line(Kind::Reveal, "Open in file manager", here),
                line(Kind::CopyPath, "Copy path", None),
            ];
        };
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        let held = here.or_else(|| target.entry().is_some_and(|e| dirops::protected(std::path::Path::new(&e), home.as_deref())).then_some("it is your home folder, or one above it"));
        let mut lines = Vec::new();
        if kind == "file" && self.files_runs(name) {
            lines.push(line(Kind::Run, runnable::RUN, None));
        }
        lines.push(line(Kind::Open, "Open", None));
        if kind == "file" {
            lines.push(line(Kind::Look, "Show as text", None));
        }
        if matches!(kind.as_str(), "dir" | "file") {
            lines.push(line(Kind::OpenTerminal, "Open terminal here", None));
            lines.push(line(Kind::Reveal, "Open in file manager", here));
        }
        lines.extend([line(Kind::CopyPath, "Copy path", None), line(Kind::Rename, "Rename", held), line(Kind::Delete, "Delete", held)]);
        if let Some((format, _)) = archive::kind_of(name).filter(|_| kind == "file") {
            lines.push(line(Kind::Extract, "Extract", work.or_else(|| archive::tool_missing(format))));
        }
        lines.push(line(Kind::Compress, "Compress", work.or(archive::zip_missing().then_some("zip is not installed"))));
        lines
    }

    /// A line of that menu.
    pub(crate) fn files_menu_run(&mut self, kind: Kind, target: &Target) {
        match kind {
            Kind::Run => self.run_in_terminal(std::path::Path::new(&target.entry().unwrap_or_default())),
            Kind::Open => self.files_activate(),
            Kind::Look => self.files_show_here(),
            Kind::CopyPath => self.copy_text(target.entry().unwrap_or_else(|| target.folder.clone())),
            Kind::Reveal => {
                let (path, is_dir) = match &target.row {
                    Some((_, kind)) if kind == "file" => (target.entry().unwrap_or_else(|| target.folder.clone()), false),
                    _ => (target.folder.clone(), true),
                };
                self.files_say(super::super::reveal::reveal_status(&path, is_dir));
            }
            Kind::OpenTerminal => match self.files_ref().and_then(|ex| ex.ssh_host.clone()) {
                Some(host) => self.terminal_open_ssh(host, Some(target.folder.clone())),
                None => self.terminal_open(Some(target.folder.clone())),
            },
            Kind::Extract | Kind::Compress => self.archive_start(kind == Kind::Extract, target),
            Kind::NewFolder => self.files_question(|app| app.new_folder_ask(target.folder.clone())),
            Kind::Rename => self.files_question(|app| app.entry_ask(Act::RenameEntry, target)),
            Kind::Delete => self.files_question(|app| app.entry_ask(Act::DeleteEntry, target)),
            Kind::MigrateProject => self.files_question(|app| app.open_project_migrate(target.folder.clone())),
        }
    }

    /// F2 and Delete: the question of the menu about the entry the list stands on.
    pub(super) fn files_ask(&mut self, kind: Kind) {
        let Some(ex) = self.files_ref().filter(|ex| ex.lists()) else { return };
        let Some(e) = ex.selected_entry() else { return };
        let (target, far) = (target_for(&ex.cwd, Some((&e.name, &e.kind))), ex.ssh_host.is_some());
        match self.files_menu_items(&target, far).into_iter().find(|i| i.kind == kind) {
            Some(dirmenu::Item { reason: Some(why), label, .. }) => self.files_say(format!("{label}: {why}.")),
            Some(_) => self.files_menu_run(kind, &target),
            None => {}
        }
    }

    /// A question takes the place of the files window, which is kept until it is answered.
    fn files_question(&mut self, ask: impl FnOnce(&mut App)) {
        let kept = self.ui.panel.as_mut().and_then(|p| p.files.take());
        ask(self);
        match self.ui.panel.as_mut() {
            Some(p) if p.step == Step::Files => p.files = kept, // nothing was asked: what was to be asked about is gone
            _ => self.ui.files_back = kept.map(Box::new),
        }
    }

    /// A question ends: the panel closes, and the files window it was asked from comes back with what the folder holds now, on the entry `name` if there is one.
    pub(crate) fn files_ask_end(&mut self, name: Option<&str>) {
        let back = self.ui.files_back.take();
        self.panel_close();
        let Some(ex) = back else { return };
        self.panel_open(Step::Files);
        if let Some(p) = self.ui.panel.as_mut() {
            p.files = Some(*ex);
        }
        self.files_again(name);
    }

    /// The folder is read again, when one of this computer is shown.
    pub(crate) fn files_again(&mut self, name: Option<&str>) {
        let Some(cwd) = self.files_ref().filter(|ex| ex.lists() && ex.ssh_host.is_none()).map(|ex| ex.cwd.clone()) else { return };
        let _ = self.files_load_dir(&cwd, true);
        if let Some(name) = name {
            self.files_point_at(name);
        }
    }

    pub(crate) fn files_hover(&mut self, hit: &Option<Action>) -> bool {
        let over = match hit {
            Some(Action::Files(spot)) => Some(*spot),
            _ => None,
        };
        let was = std::mem::replace(&mut self.ui.toolbar_geom.file_hover, over);
        let changed = over != was;
        let hand = |spot| matches!(spot, Some(FileSpot::Link(_)));
        if let Some(window) = self.window.as_ref().filter(|_| hand(over) != hand(was)) {
            window.set_cursor(if hand(over) { winit::window::CursorIcon::Pointer } else { winit::window::CursorIcon::Default });
        }
        changed
    }

    /// The places of the window for its dump: what each is and where the last frame drew it.
    pub(super) fn files_spots_json(&self, ex: &Explorer) -> Value {
        let parts = ex.crumbs();
        let spots = self.ui.toolbar_geom.files.iter().map(|(spot, rect)| {
            let (what, name) = match spot {
                FileSpot::Back => ("back", String::new()),
                FileSpot::Forward => ("forward", String::new()),
                FileSpot::Up => ("up", String::new()),
                FileSpot::Crumb(i) => ("crumb", parts.get(*i).map(|c| c.label.clone()).unwrap_or_default()),
                FileSpot::Heading(i) => ("heading", ["name", "size", "changed"].get(*i).copied().unwrap_or_default().to_string()),
                FileSpot::Entry(i) => ("entry", ex.entries.get(*i).map(|e| e.name.clone()).unwrap_or_default()),
                FileSpot::Ground => ("ground", String::new()),
                FileSpot::Shape => ("shape", String::new()),
                FileSpot::Edit => ("edit", String::new()),
                FileSpot::Save => ("save", String::new()),
                FileSpot::Fmt(fmt) => ("fmt", fmt.id().to_string()),
                FileSpot::Link(n) => ("link", self.files_link_to(*n).unwrap_or_default().to_string()),
                FileSpot::OpenExternal => ("open_external", String::new()),
            };
            json!({"what": what, "name": name, "rect": rect})
        });
        Value::Array(spots.collect())
    }

    /// Whether the File tab is open (active or parked across session switches).
    pub(crate) fn files_tab_open(&self) -> bool {
        self.files_tab_active() || self.ui.files_tab.as_ref().is_some_and(|ex| ex.preview.is_some())
    }

    /// Whether the File tab preview/editor is currently displayed.
    pub(crate) fn files_tab_active(&self) -> bool {
        self.files_ref().is_some_and(|ex| ex.preview.is_some())
    }

    /// Short caption, dirty flag, and editing flag for the active or parked File tab.
    pub(crate) fn files_tab_caption(&self) -> Option<(String, bool, bool)> {
        let pv = self
            .files_ref()
            .and_then(|ex| ex.preview.as_ref())
            .or_else(|| self.ui.files_tab.as_ref().and_then(|ex| ex.preview.as_ref()))?;
        let name = if pv.name.is_empty() {
            pv.path.rsplit('/').next().unwrap_or("File")
        } else {
            pv.name.as_str()
        };
        let mut label = truncate_file_label(name, 24);
        if pv.dirty {
            label.push_str(" *");
        }
        Some((label, pv.dirty, pv.editing))
    }

    /// Activates the parked File tab, restoring its exact editor buffer, cursor, and unsaved edits.
    pub(crate) fn files_tab_activate(&mut self) {
        if self.files_tab_active() {
            return;
        }
        let Some(ex) = self.ui.files_tab.take() else { return };
        self.panel_open(Step::Files);
        if let Some(p) = self.ui.panel.as_mut() {
            p.files = Some(*ex);
        }
        if self.files_rich_live() {
            self.files_rich_sync();
        }
        self.dirty = true;
    }

    /// Closes the File tab; warns once if there are unsaved changes so edits are never silently discarded.
    pub(crate) fn files_tab_close(&mut self) {
        let needs_warn = self
            .files_ref()
            .and_then(|ex| ex.preview.as_ref())
            .or_else(|| self.ui.files_tab.as_ref().and_then(|ex| ex.preview.as_ref()))
            .is_some_and(|pv| pv.dirty && !pv.edit_warn_esc);
        if needs_warn {
            if !self.files_tab_active() {
                self.files_tab_activate();
            }
            if let Some(pv) = self.files_mut().and_then(|ex| ex.preview.as_mut()) {
                pv.edit_warn_esc = true;
            }
            self.files_say("Unsaved changes: press Ctrl+S to save or click close again to discard.".into());
            return;
        }
        let was_active = self.files_tab_active();
        self.ui.files_tab = None;
        if was_active {
            if let Some(p) = self.ui.panel.as_mut() {
                p.files = None;
            }
            self.panel_close();
            self.sync_view_after_panel_close();
        }
        self.dirty = true;
    }
}

fn truncate_file_label(name: &str, max_chars: usize) -> String {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= max_chars {
        return name.to_string();
    }
    let mut out: String = chars[..max_chars.saturating_sub(3)].iter().collect();
    out.push_str("...");
    out
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/files_press_tests.rs"]
mod tests;

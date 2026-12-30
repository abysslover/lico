//! `M33-P28`: which entries of the keyring of this computer the sessions of an account may read, on a screen of the account's page (the key `K`). The host says the names of the services the
//! keyring has entries of (`account.keys`), and each line switches one (`account.keys.set`). The input line is a filter. No value of an entry comes to the window: the host has none to give.
//!
//! `M33-P29`: a key is renewed or added here too (`Tab`): a service, whose key it is, and then the key from the clipboard. It is never typed and never shown, because what stands in an input line is on
//! the screen and may be kept; it goes from the window straight to the credential command, past the host, and the clipboard is emptied after it.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{json, Value};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::panel::{Panel, Step};
use super::App;

/// How many names are shown at a time: the screen has no scrolling, the arrows and the pages move over the list.
const PAGE: usize = 12;
/// The lines before the first name.
const HEAD: usize = 3;
const SECONDS: u64 = 15;
/// The longest key that is taken, as the credential command has it.
const LONGEST: usize = 8192;
const ADD: &str = "Add or renew a key...   Tab";
const KEEP: &str = "> Keep the key that is on the clipboard";

/// What the lines of the screen are.
#[derive(Clone, Copy, Default, PartialEq)]
enum Mode {
    /// The services, each allowed or not.
    #[default]
    Allow,
    /// The services, to choose the one whose key is added or renewed.
    Pick,
    /// The entries of the chosen service.
    Users,
    /// The key of the chosen entry.
    Keep,
}

#[path = "services_verify_ui.rs"]
mod verify;
pub use verify::VerifyBadge;

/// What the screen holds. The order of the names is the host's (the allowed ones first) and stays as it was read, so a name does not move away under the pointer when it is switched.
#[derive(Default)]
pub struct Services {
    pub names: Vec<(String, u64, bool)>, // the service, the number of its entries, whether the account may read them
    pub focus: usize,
    pub reading: bool,
    pub state: String, // of the keyring: `ready`, `closed` or `unknown`
    pub failure: String,
    mode: Mode,
    service: String,
    users: Vec<(String, u64)>, // whose entries the chosen service has, and when each was changed
    user: String,
    keeping: bool,
    pub verify_busy: Option<String>,
    pub verify_req_id: u64,
    pub verify_results: std::collections::HashMap<String, VerifyBadge>,
    pub host_auth_notice: Option<String>,
}

/// A name as the credential command takes one: a key that was typed by mistake is longer than that and is not offered as a name.
fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 128 && !name.chars().any(char::is_control)
}

fn day(at: u64) -> String {
    let at = i64::try_from(at).unwrap_or(0);
    let day = lico_util::time::civil(at, lico_util::time::utc_offset(at));
    format!("{:04}-{:02}-{:02}", day.year, day.month, day.day)
}

/// The key as it is kept: without the space around it that a copy often brings. What has several lines is something else that was copied.
fn key_of(copied: &str) -> Result<&str, &'static str> {
    match copied.trim() {
        "" => Err("Nothing was kept: the clipboard has no text."),
        key if key.contains(['\n', '\r']) => Err("Nothing was kept: the clipboard has several lines, not one key."),
        key => Ok(key),
    }
}

/// Gives `key` to the credential command `program`, on its standard input. The answer is one of the window's own: `ok` with `new`, or `error`.
fn keep(program: &Path, service: &str, user: &str, key: &mut [u8]) -> Value {
    let started = Command::new(program).args(["cred", "--data-dir", ".", "put", "--service", service, "--user", user]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let done = started.and_then(|mut child| {
        let given = child.stdin.take().map_or(Ok(()), |mut to| to.write_all(key)); // (the pipe closes here)
        child.wait_with_output().and_then(|out| given.map(|()| out))
    });
    key.fill(0);
    match done.map(|out| (out.status.code(), serde_json::from_slice::<Value>(&out.stdout))) {
        Ok((Some(0), Ok(said))) => json!({"ok": 1, "new": said["new"]}),
        Ok((Some(3), _)) => json!({"ok": 0, "error": "closed"}),
        _ => json!({"ok": 0, "error": "failed"}),
    }
}

impl Services {
    /// Whether the input line takes text: not where a key is kept, so that none is typed.
    pub(crate) fn types(&self) -> bool {
        self.mode != Mode::Keep
    }

    /// The names to choose from while a key is added: the ones that hold what was typed, and last what was typed itself when it is none of them.
    fn choices(&self, typed: &str) -> Vec<(String, String, bool)> {
        let typed = typed.trim();
        let all: Vec<(String, String)> = match self.mode {
            Mode::Users => self.users.iter().map(|(user, at)| (user.clone(), if *at == 0 { String::new() } else { format!("({})", day(*at)) })).collect(),
            _ => self.names.iter().map(|(name, entries, _)| (name.clone(), format!("({entries})"))).collect(),
        };
        let new = valid_name(typed) && !all.iter().any(|(name, _)| name == typed);
        let wanted = typed.to_lowercase();
        let mut found: Vec<_> = all.into_iter().filter(|(name, _)| name.to_lowercase().contains(&wanted)).map(|(name, more)| (name, more, false)).collect();
        if new && !self.reading {
            found.push((typed.to_string(), "+".into(), true));
        }
        found
    }

    /// The part of the choices the keys are on, where the keys are, and how many there are.
    fn choices_page(&self, typed: &str) -> (Vec<(String, String, bool)>, usize, usize) {
        let all = self.choices(typed);
        let (count, focus) = (all.len(), self.focus.min(all.len().saturating_sub(1)));
        (all.into_iter().skip(focus / PAGE * PAGE).take(PAGE).collect(), focus, count)
    }

    fn adding_lines(&self, typed: &str) -> Vec<String> {
        if self.mode == Mode::Keep {
            let doing = if self.keeping { "Keeping it..." } else { KEEP };
            return vec![format!("{}: {}", self.service, self.user), "Copy the key where it was made, then press Enter here or click the next line.".into(), " ".into(), doing.into(), " ".into(),
                "The key is not shown. It goes to the keyring of this computer, and the clipboard is emptied.".into()];
        }
        let (first, second) = match self.mode {
            Mode::Users => (format!("Whose key at {}?", self.service), "Choose one to renew it, or type a new name (an e-mail address, a user name)."),
            _ => ("Which service is the key for?".to_string(), "Choose one, or type the name of a new one as your tools ask for it."),
        };
        let mut lines = vec![first, second.into(), " ".into()];
        let (page, focus, count) = self.choices_page(typed);
        lines.extend(page.iter().enumerate().map(|(at, (name, more, new))| format!("{} {}{name}  {}", if at == focus % PAGE { ">" } else { " " }, if *new { "+ " } else { "" }, if *new { "" } else { more }).trim_end().to_string()));
        if page.is_empty() {
            lines.push(if self.reading { "Reading the names in the keyring..." } else { "There is none yet: type a name." }.into());
        }
        lines.push(" ".into());
        if count > PAGE {
            lines.push(format!("{} to {} of {count}", focus / PAGE * PAGE + 1, focus / PAGE * PAGE + page.len()));
        }
        lines.push("Do not type the key here: the next step takes it from the clipboard.".into());
        lines.push("Arrows  move   Enter or a click  choose".into());
        lines
    }

    /// The numbers of the names that hold `filter`, in the order of the list.
    fn shown(&self, filter: &str) -> Vec<usize> {
        let wanted = filter.trim().to_lowercase();
        (0..self.names.len()).filter(|&i| self.names[i].0.to_lowercase().contains(&wanted)).collect()
    }

    /// The page the keys are on: which names it has, and how many there are in all.
    fn page(&self, filter: &str) -> (Vec<usize>, usize, usize) {
        let shown = self.shown(filter);
        let focus = self.focus.min(shown.len().saturating_sub(1));
        (shown.iter().copied().skip(focus / PAGE * PAGE).take(PAGE).collect(), focus, shown.len())
    }

    fn lines(&self, filter: &str) -> Vec<String> {
        if self.mode != Mode::Allow {
            return self.adding_lines(filter);
        }
        let mut lines = vec!["What the sessions of this account may read of this computer's keyring.".to_string(), "They can only read. Lico keeps the names, never a key.".into(), " ".into()];
        let (page, focus, count) = self.page(filter);
        for (at, &i) in page.iter().enumerate() {
            let (name, entries, on) = &self.names[i];
            let suffix = verify::badge_suffix(self, name);
            lines.push(format!("{} [{}]  {name}  ({entries}){suffix}", if at == focus % PAGE { ">" } else { " " }, if *on { "x" } else { " " }));
        }
        if page.is_empty() {
            lines.push(match (self.reading, self.failure.as_str(), self.state.as_str()) {
                (true, ..) => "Reading the names in the keyring...".into(),
                (_, "option_unavailable", _) if cfg!(windows) => "Account keyring sharing is not available on Windows.".into(),
                (_, "option_unavailable", _) => "The sessions of this account run on another computer, where this keyring is not.".into(),
                (_, "", "closed") => "The keyring of this computer is locked, or there is none.".into(),
                (_, "", "ready") if self.names.is_empty() => "The keyring has no entry with the name of a service.".into(),
                (_, "", "ready") => "No name holds what you typed.".into(),
                (_, "", _) => "The keyring could not be read.".into(),
                (_, why, _) => format!("The keyring could not be read: {}.", lico_gui_primitives::words::clause(why)),
            });
        }
        lines.push(" ".into());
        if count > PAGE {
            lines.push(format!("{} to {} of {count}", focus / PAGE * PAGE + 1, focus / PAGE * PAGE + page.len()));
        }
        if matches!(self.state.as_str(), "ready") {
            lines.push(ADD.into());
        }
        if let Some(notice) = self.host_auth_notice.as_deref().filter(|n| !n.is_empty()) {
            lines.push(notice.to_string());
        }
        if let Some((_, line)) = verify::verify_action_line(self, filter) {
            lines.push(line);
        }
        if !cfg!(windows) && self.failure != "option_unavailable" {
            lines.push("Type to filter   Arrows  move   Enter or a click  allow, take away".into());
            lines.push("A session that is open now must be opened again before it sees its first key.".into());
        }
        lines
    }
}

impl App {
    fn services_ref(&self) -> Option<&Services> {
        self.ui.panel.as_ref().filter(|p| p.step == Step::Services).and_then(|p| p.services.as_ref())
    }

    fn services_mut(&mut self) -> Option<&mut Services> {
        self.ui.panel.as_mut().filter(|p| p.step == Step::Services).and_then(|p| p.services.as_mut())
    }

    /// From the account's page: the screen, with the names on their way.
    pub(super) fn services_open(&mut self) {
        let Some(p) = self.ui.panel.as_mut() else { return };
        let account = p.account.clone();
        (p.step, p.services, p.confirm) = (Step::Services, Some(Services { reading: true, ..Services::default() }), None);
        p.notice.clear();
        let _ = self.ed.take();
        self.preedit.clear();
        let of = account.clone();
        self.spawn_host_call(json!({"op": "account.keys", "account": account}), SECONDS, |_| super::jobs::AsyncJob::Services { account: of });
        self.dirty = true;
    }

    /// The host's answer; one for an account whose screen is not open any more is dropped.
    pub(crate) fn on_services_async(&mut self, account: &str, reply: &Value) {
        if self.ui.panel.as_ref().is_none_or(|p| p.account != account) {
            return;
        }
        let Some(s) = self.services_mut() else { return };
        s.reading = false;
        s.failure = if reply["ok"] == json!(1) { String::new() } else { reply["error"].as_str().unwrap_or("unknown").to_string() };
        s.state = reply["keyring"].as_str().unwrap_or("").to_string();
        s.names = reply["names"].as_array().into_iter().flatten().filter_map(|n| Some((n["name"].as_str()?.to_string(), n["entries"].as_u64()?, n["on"].as_bool()?))).collect();
        self.dirty = true;
    }

    pub(crate) fn services_view(&self, p: &Panel) -> (String, Vec<String>) {
        ("Keyring".into(), p.services.as_ref().map(|s| s.lines(&self.ed.text())).unwrap_or_default())
    }

    /// Allows the name `i` of the list, or takes it away.
    fn services_switch(&mut self, i: usize) {
        let account = self.ui.panel.as_ref().map(|p| p.account.clone()).unwrap_or_default();
        let Some((name, _, on)) = self.services_ref().and_then(|s| s.names.get(i)).cloned() else { return };
        let reply = self.host_call(json!({"op": "account.keys.set", "account": account, "name": name, "on": !on}));
        let done = reply["ok"] == json!(1);
        if let (true, Some(s)) = (done, self.services_mut()) {
            s.names[i].2 = !on;
        }
        if let Some(p) = self.ui.panel.as_mut() {
            let err = reply["error"].as_str().unwrap_or("unknown");
            p.notice = if done || err == "plaintext_disallowed" {
                String::new()
            } else {
                format!("Not changed: {}.", lico_gui_primitives::words::clause(err))
            };
        }
        if !done && reply["error"] == json!("plaintext_disallowed") {
            let msg = verify::plaintext_guidance(verify::gh_host_of(&name).unwrap_or("github.com"));
            if let Some(s) = self.services_mut() {
                s.host_auth_notice = Some(msg);
            }
        }
        self.dirty = true;
    }

    pub(crate) fn services_key(&mut self, event: &KeyEvent) -> bool {
        self.services_press(&event.logical_key, event.repeat)
    }

    /// Another part of the screen, with an empty input line.
    fn services_mode(&mut self, mode: Mode) {
        let _ = self.ed.take();
        self.preedit.clear();
        if let Some(s) = self.services_mut() {
            (s.mode, s.focus, s.keeping) = (mode, 0, false);
        }
        if let Some(p) = self.ui.panel.as_mut() {
            p.notice.clear();
        }
        self.dirty = true;
    }

    /// `Esc` inside the adding of a key: one step back. False where the screen itself is left.
    pub(crate) fn services_back(&mut self) -> bool {
        let before = match self.services_ref().map(|s| s.mode) {
            Some(Mode::Pick) => Mode::Allow,
            Some(Mode::Users) => Mode::Pick,
            Some(Mode::Keep) => Mode::Users,
            _ => return false,
        };
        self.services_mode(before);
        true
    }

    /// The name `at` of the page is chosen: a service, whose entries are asked for, or the one whose key it is.
    fn services_choose(&mut self, at: usize) {
        let typed = self.ed.text().to_string();
        let Some((mode, name)) = self.services_ref().and_then(|s| Some((s.mode, s.choices_page(&typed).0.get(at)?.0.clone()))) else { return };
        if mode == Mode::Users {
            self.services_mode(Mode::Keep);
            if let Some(s) = self.services_mut() {
                s.user = name;
            }
            return;
        }
        self.services_mode(Mode::Users);
        if let Some(s) = self.services_mut() {
            (s.service, s.users) = (name, Vec::new());
        }
        self.services_users();
    }

    fn services_users(&mut self) {
        let account = self.ui.panel.as_ref().map(|p| p.account.clone()).unwrap_or_default();
        let Some(s) = self.services_mut() else { return };
        s.reading = true;
        let service = s.service.clone();
        let request = json!({"op": "account.keys.entries", "account": account, "name": service});
        self.spawn_host_call(request, SECONDS, |_| super::jobs::AsyncJob::ServiceUsers { account, service });
    }

    pub(crate) fn on_service_users(&mut self, account: &str, service: &str, reply: &Value) {
        if self.ui.panel.as_ref().is_none_or(|p| p.account != account) {
            return;
        }
        let Some(s) = self.services_mut().filter(|s| s.service == service) else { return };
        s.reading = false;
        s.users = reply["entries"].as_array().into_iter().flatten().filter_map(|e| Some((e["user"].as_str()?.to_string(), e["changed"].as_u64()?))).collect();
        let read = reply["ok"] == json!(1) && reply["keyring"] == json!("ready");
        if let (false, Some(p)) = (read, self.ui.panel.as_mut()) {
            p.notice = "The keyring could not be read.".into();
        }
        self.dirty = true;
    }

    /// The key on the clipboard goes to the keyring, on a thread: the service may take its time.
    fn services_keep(&mut self) {
        if self.services_ref().is_none_or(|s| s.keeping) {
            return;
        }
        let copied = super::ui::clip::fetch_selection(None, b"CLIPBOARD", LONGEST).map_err(|why| if why == "empty" { "Nothing was kept: the clipboard has no text." } else { "Nothing was kept: what is on the clipboard is too long for a key." });
        let key = copied.as_deref().map_err(|why| *why).and_then(key_of).map(|key| key.as_bytes().to_vec());
        let own = if cfg!(windows) { std::env::current_exe().unwrap_or_default() } else { std::path::PathBuf::from("/proc/self/exe") };
        self.services_give(key, &own); // this very program, also when a newer one was installed in its place
    }

    fn services_give(&mut self, key: Result<Vec<u8>, &'static str>, program: &Path) {
        let mut key = match key {
            Ok(key) => key,
            Err(why) => {
                if let Some(p) = self.ui.panel.as_mut() {
                    p.notice = why.into();
                }
                self.dirty = true;
                return;
            }
        };
        let account = self.ui.panel.as_ref().map(|p| p.account.clone()).unwrap_or_default();
        let Some(s) = self.services_mut() else { return };
        s.keeping = true;
        let (service, user, program) = (s.service.clone(), s.user.clone(), program.to_path_buf());
        self.dirty = true;
        let job = super::jobs::AsyncJob::KeyKept { account };
        match self.ui.proxy.clone() {
            Some(proxy) => drop(std::thread::spawn(move || {
                let reply = keep(&program, &service, &user, &mut key);
                let _ = proxy.send_event(super::Ev::Async(super::jobs::AsyncDone { job, reply }));
            })),
            None => {
                let reply = keep(&program, &service, &user, &mut key);
                self.on_async_done(super::jobs::AsyncDone { job, reply });
            }
        }
    }

    pub(crate) fn on_key_kept(&mut self, account: &str, reply: &Value) {
        let kept = reply["ok"] == json!(1);
        if kept {
            self.copy_text(String::new()); // whoever looks at the clipboard next does not find the key
        }
        if self.ui.panel.as_ref().is_none_or(|p| p.account != account) || self.services_ref().is_none_or(|s| s.mode != Mode::Keep) {
            return;
        }
        if kept {
            self.services_mode(Mode::Users);
            self.services_users();
            if let Some(s) = self.services_mut().filter(|s| !s.names.iter().any(|(name, ..)| *name == s.service)) {
                s.names.push((s.service.clone(), 1, false));
            }
        } else if let Some(s) = self.services_mut() {
            s.keeping = false;
        }
        if let Some(p) = self.ui.panel.as_mut() {
            p.notice = match (kept, reply["new"] == json!(true), reply["error"].as_str()) {
                (true, true, _) => "The key was added, and the clipboard is empty. The sessions of an account read it once you allow its service (Back, twice).",
                (true, false, _) => "The key was renewed, and the clipboard is empty.",
                (_, _, Some("closed")) => "Nothing was kept: the keyring of this computer is locked, or there is none.",
                _ => "Nothing was kept: the keyring did not take it.",
            }.into();
        }
        self.dirty = true;
    }

    /// The keys while a key is added.
    fn services_adding(&mut self, key: &Key, repeat: bool) -> bool {
        let typed = self.ed.text().to_string();
        let Some(s) = self.services_mut() else { return false };
        let (_, focus, count) = s.choices_page(&typed);
        let last = count.saturating_sub(1);
        match (s.mode, key) {
            (Mode::Keep, Key::Named(NamedKey::Enter)) => {
                if !repeat {
                    self.services_keep();
                }
            }
            (Mode::Keep, Key::Named(NamedKey::Escape)) => return false,
            (Mode::Keep, _) => {} // nothing is typed here
            (_, Key::Named(NamedKey::ArrowDown)) => s.focus = (focus + 1).min(last),
            (_, Key::Named(NamedKey::ArrowUp)) => s.focus = focus.saturating_sub(1),
            (_, Key::Named(NamedKey::PageDown)) => s.focus = (focus + PAGE).min(last),
            (_, Key::Named(NamedKey::PageUp)) => s.focus = focus.saturating_sub(PAGE),
            (_, Key::Named(NamedKey::Tab)) => {}
            (_, Key::Named(NamedKey::Enter)) => {
                if !repeat {
                    self.services_choose(focus % PAGE);
                }
            }
            _ => return false,
        }
        self.dirty = true;
        true
    }

    /// The keys of the screen that are not the filter's.
    pub(crate) fn services_press(&mut self, key: &Key, repeat: bool) -> bool {
        if self.ui.mods.control_key() || self.ui.mods.alt_key() {
            return false;
        }
        if self.services_ref().is_some_and(|s| s.mode != Mode::Allow) {
            return self.services_adding(key, repeat);
        }
        let filter = self.ed.text().to_string();
        let Some(s) = self.services_mut() else { return false };
        let (page, focus, count) = s.page(&filter);
        let last = count.saturating_sub(1);
        match key {
            Key::Named(NamedKey::ArrowDown) => s.focus = (focus + 1).min(last),
            Key::Named(NamedKey::ArrowUp) => s.focus = focus.saturating_sub(1),
            Key::Named(NamedKey::PageDown) => s.focus = (focus + PAGE).min(last),
            Key::Named(NamedKey::PageUp) => s.focus = focus.saturating_sub(PAGE),
            Key::Named(NamedKey::Tab) if s.state == "ready" => {
                self.services_mode(Mode::Pick);
                return true;
            }
            Key::Character(c) if c.as_str() == "V" => {
                let target = verify::verify_target(s, &filter);
                if let Some(host) = target {
                    self.services_verify(&host);
                    return true;
                }
                return false;
            }
            Key::Named(NamedKey::Enter) => {
                if let (false, Some(&i)) = (repeat, page.get(focus % PAGE)) {
                    self.services_switch(i);
                }
            }
            _ => return false,
        }
        self.dirty = true;
        true
    }

    /// A click on a line of the screen: true when it was a name.
    pub(crate) fn services_click(&mut self, line: usize) -> bool {
        let filter = self.ed.text().to_string();
        let Some(s) = self.services_mut() else { return false };
        let clicked = s.lines(&filter).get(line).cloned().unwrap_or_default();
        match s.mode {
            Mode::Allow if clicked == ADD => {
                self.services_mode(Mode::Pick);
                return true;
            }
            Mode::Allow if verify::verify_action_line(s, &filter).is_some_and(|(_, line)| clicked == line) => {
                let host = verify::verify_target(s, &filter);
                if let Some(host) = host {
                    self.services_verify(&host);
                }
                return true;
            }
            Mode::Allow => {}
            Mode::Keep => {
                if clicked == KEEP {
                    self.services_keep();
                }
                return clicked == KEEP;
            }
            Mode::Pick | Mode::Users => {
                let at = line.checked_sub(HEAD).filter(|at| *at < s.choices_page(&filter).0.len());
                at.into_iter().for_each(|at| self.services_choose(at));
                return at.is_some();
            }
        }
        let (page, focus, _) = s.page(&filter);
        let Some((at, &i)) = line.checked_sub(HEAD).and_then(|at| Some((at, page.get(at)?))) else { return false };
        s.focus = focus / PAGE * PAGE + at;
        self.services_switch(i);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::scroll_oracle::app;

    fn open(names: &[(&str, bool)]) -> App {
        let mut app = app(1.0, false);
        app.panel_open(Step::Accounts);
        let p = app.ui.panel.as_mut().unwrap();
        (p.step, p.account) = (Step::Actions, "a1".into());
        app.panel_choice(Step::Actions, 'k');
        let list: Vec<Value> = names.iter().map(|(name, on)| json!({"name": name, "entries": 2, "on": on})).collect();
        app.on_services_async("a1", &json!({"ok": 1, "keyring": "ready", "names": list}));
        app
    }

    fn body(app: &App) -> Vec<String> {
        app.panel_view().unwrap().1
    }

    #[test]
    fn the_names_are_lines_with_a_mark_and_the_filter_is_what_is_typed() {
        let mut app = open(&[("atlassian-api", true), ("Bank", false), ("Mail", false)]);
        assert!(app.text_mode());
        assert_eq!(body(&app)[HEAD..HEAD + 3], ["> [x]  atlassian-api  (2)", "  [ ]  Bank  (2)", "  [ ]  Mail  (2)"]);
        app.ed.put("ma");
        assert_eq!(body(&app)[HEAD], "> [ ]  Mail  (2)");
        app.ed.put("zz");
        assert_eq!(body(&app)[HEAD], "No name holds what you typed.");
        assert!(app.services_press(&Key::Named(NamedKey::Enter), false), "nothing to switch");
    }

    #[test]
    fn a_switch_the_host_did_not_take_leaves_the_mark_and_is_said() {
        let mut app = open(&[("atlassian-api", false), ("Bank", false)]);
        assert!(app.services_click(HEAD + 1), "there is no host here");
        assert_eq!(body(&app)[HEAD..HEAD + 2], ["  [ ]  atlassian-api  (2)", "> [ ]  Bank  (2)"], "the keys follow the click");
        assert!(app.ui.panel.as_ref().unwrap().notice.starts_with("Not changed: "));
        assert!(!app.services_click(0) && !app.services_click(HEAD + 2), "the other lines are no name");
    }

    fn press(app: &mut App, key: NamedKey) {
        assert!(app.services_press(&Key::Named(key), false));
    }

    fn told(app: &mut App, service: &str, users: Value) {
        app.on_service_users("a1", service, &json!({"ok": 1, "keyring": "ready", "entries": users}));
    }

    #[test]
    fn a_key_is_added_in_three_steps_and_escape_goes_back_one_at_a_time() {
        let mut app = open(&[("atlassian-api", true), ("Bank", false)]);
        let at = body(&app).iter().position(|line| line == ADD).unwrap();
        assert!(app.services_click(at));
        assert_eq!(body(&app)[HEAD..HEAD + 2], ["> atlassian-api  (2)", "  Bank  (2)"]);
        app.ed.put("new-one");
        assert_eq!(body(&app)[HEAD], "> + new-one", "what was typed is a new service");
        assert!(app.services_back() && !app.services_back(), "the first step is left, then the screen");
        press(&mut app, NamedKey::Tab);
        press(&mut app, NamedKey::Enter);
        told(&mut app, "Bank", json!([{"user": "late", "changed": 0}]));
        told(&mut app, "atlassian-api", json!([{"user": "email", "changed": 1_700_000_000}, {"user": "token", "changed": 0}]));
        assert_eq!(body(&app)[HEAD..HEAD + 2], [format!("> email  ({})", day(1_700_000_000)), "  token".to_string()], "an answer for another service is dropped");
        assert!(app.services_click(HEAD + 1));
        assert_eq!((body(&app)[0].as_str(), app.text_mode()), ("atlassian-api: token", false), "no key is typed");
        assert!(app.services_press(&Key::Character("x".into()), false) && app.ed.text().is_empty());
        assert!(app.services_back() && app.text_mode() && body(&app)[HEAD].starts_with("> email"));
    }

    #[test]
    fn a_key_goes_to_the_command_on_its_input_and_what_came_of_it_is_said() {
        let dir = std::env::temp_dir().join(format!("lico-key-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = |name: &str, text: &str| {
            let path = dir.join(name);
            lico_testkit::stand_in(&path, text);
            path
        };
        let takes = script("takes", &format!("#!/bin/sh\necho \"$*\" > {0}/words\ncat > {0}/key\necho '{{\"new\":true}}'\n", dir.display()));
        let locked = script("locked", "#!/bin/sh\ncat > /dev/null\nexit 3\n");
        let mut app = open(&[("Bank", false)]);
        press(&mut app, NamedKey::Tab);
        app.ed.put("new-one");
        press(&mut app, NamedKey::Enter);
        told(&mut app, "new-one", json!([]));
        app.ed.put("me");
        press(&mut app, NamedKey::Enter);
        let notice = |app: &App| app.ui.panel.as_ref().unwrap().notice.clone();
        app.services_give(Err("Nothing was kept: the clipboard has no text."), &takes);
        assert!(notice(&app).contains("no text") && !dir.join("key").exists());
        app.services_give(Ok(b"made-up-value".to_vec()), &locked);
        assert!(notice(&app).contains("locked") && body(&app)[HEAD] == KEEP, "it can be tried again");
        app.services_give(Ok(b"made-up-value".to_vec()), &takes);
        assert!(notice(&app).starts_with("The key was added"), "{}", notice(&app));
        assert_eq!(std::fs::read_to_string(dir.join("key")).unwrap(), "made-up-value");
        assert_eq!(std::fs::read_to_string(dir.join("words")).unwrap(), "cred --data-dir . put --service new-one --user me\n", "the key is no argument");
        assert!(!body(&app).join("\n").contains("made-up"));
        app.services_back();
        app.services_back();
        assert!(body(&app).iter().any(|line| line.contains("[ ]  new-one  (1)")), "the new service can be allowed, and is not by itself");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_was_copied_is_one_line_without_the_space_around_it() {
        assert_eq!(key_of(" made-up \n"), Ok("made-up"));
        assert!(key_of(" \n").unwrap_err().contains("no text") && key_of("a\nb").unwrap_err().contains("several lines"));
        let long = "k".repeat(129);
        assert!(!valid_name(&long) && !valid_name("") && valid_name("me@example.org"), "a key that was typed as a name is not offered");
    }

    #[test]
    fn a_long_list_is_shown_a_page_at_a_time() {
        let names: Vec<String> = (0..30).map(|i| format!("s{i:02}")).collect();
        let mut app = open(&names.iter().map(|n| (n.as_str(), false)).collect::<Vec<_>>());
        let down = |app: &mut App, key| assert!(app.services_press(&Key::Named(key), false));
        assert!(body(&app).contains(&"1 to 12 of 30".to_string()));
        down(&mut app, NamedKey::PageDown);
        assert_eq!(body(&app)[HEAD], "> [ ]  s12  (2)");
        down(&mut app, NamedKey::PageDown);
        down(&mut app, NamedKey::PageDown);
        down(&mut app, NamedKey::ArrowDown);
        assert!(body(&app).contains(&"25 to 30 of 30".to_string()) && body(&app)[HEAD + 5] == "> [ ]  s29  (2)", "the end: {:?}", body(&app));
    }

    #[test]
    fn each_reason_for_no_list_is_said() {
        let mut app = open(&[]);
        let mut say = |reply: Value| {
            app.on_services_async("a1", &reply);
            body(&app)[HEAD].clone()
        };
        assert_eq!(say(json!({"ok": 1, "keyring": "ready", "names": []})), "The keyring has no entry with the name of a service.");
        assert_eq!(say(json!({"ok": 1, "keyring": "closed", "names": []})), "The keyring of this computer is locked, or there is none.");
        assert_eq!(say(json!({"ok": 0, "error": "option_unavailable"})), "The sessions of this account run on another computer, where this keyring is not.");
        assert!(say(json!({"ok": 0, "error": "host_timeout"})).starts_with("The keyring could not be read: "));
        app.on_services_async("a2", &json!({"ok": 1, "keyring": "closed", "names": []}));
        assert!(body(&app)[HEAD].starts_with("The keyring could not be read: "), "an answer for another account is dropped");
    }
}

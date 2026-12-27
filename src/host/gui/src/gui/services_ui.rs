//! `M33-P28`: which entries of the keyring of this computer the sessions of an account may read, on a screen of the account's page (the key `K`). The host says the names of the services the
//! keyring has entries of (`account.keys`), and each line switches one (`account.keys.set`). The input line is a filter. No value of an entry comes to the window: the host has none to give.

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

/// What the screen holds. The order of the names is the host's (the allowed ones first) and stays as it was read, so a name does not move away under the pointer when it is switched.
#[derive(Default)]
pub struct Services {
    pub names: Vec<(String, u64, bool)>, // the service, the number of its entries, whether the account may read them
    pub focus: usize,
    pub reading: bool,
    pub state: String, // of the keyring: `ready`, `closed` or `unknown`
    pub failure: String,
}

impl Services {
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
        let mut lines = vec!["What the sessions of this account may read of this computer's keyring.".to_string(), "They can only read. Lico keeps the names, never a key.".into(), " ".into()];
        let (page, focus, count) = self.page(filter);
        for (at, &i) in page.iter().enumerate() {
            let (name, entries, on) = &self.names[i];
            lines.push(format!("{} [{}]  {name}  ({entries})", if at == focus % PAGE { ">" } else { " " }, if *on { "x" } else { " " }));
        }
        if page.is_empty() {
            lines.push(match (self.reading, self.failure.as_str(), self.state.as_str()) {
                (true, ..) => "Reading the names in the keyring...".into(),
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
        lines.push("Type to filter   Arrows  move   Enter or a click  allow, take away".into());
        lines.push("A session that is open now must be opened again before it sees its first key.".into());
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
            p.notice = if done { String::new() } else { format!("Not changed: {}.", lico_gui_primitives::words::clause(reply["error"].as_str().unwrap_or("unknown"))) };
        }
        self.dirty = true;
    }

    pub(crate) fn services_key(&mut self, event: &KeyEvent) -> bool {
        self.services_press(&event.logical_key, event.repeat)
    }

    /// The keys of the screen that are not the filter's.
    pub(crate) fn services_press(&mut self, key: &Key, repeat: bool) -> bool {
        if self.ui.mods.control_key() || self.ui.mods.alt_key() {
            return false;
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

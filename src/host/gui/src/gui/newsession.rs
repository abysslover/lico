//! The new-session screen: one form that asks for everything a session needs (provider, account, folder, name, model, effort and
//! permission mode) with what the last session used already filled in. Rows are moved with Tab or Up and Down, a choice is changed
//! with Left and Right, Space or a click, the folder and the name are typed on the input line, and Enter starts the session. The
//! host decides what is valid; the form only says early what it can see without asking the disk (the folder is checked by the host).

use serde_json::{json, Value};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::super::editor::Parked;
use super::super::App;
use super::super::local_rows::{self, Server};
use super::{Panel, Step};

const RECENT_SHOWN: usize = 5; // of the ten folders the host keeps
const DEFAULT: &str = "default";
const PROVIDERS: [&str; 3] = ["claude", "codex", "local"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Field {
    Provider,
    Host,
    Server,
    Account,
    Folder,
    Recent(usize),
    Worktree,
    Branch,
    Name,
    /// Whether the name is this session's only, or the project's from now on (`newsession_keep.rs`).
    Keep,
    Model,
    Effort,
    Permission,
    SignIn,
    Start,
    /// The wizard (`M22-P04b`): one of the three icons of its first step, and the two rows that move between steps.
    Pick(usize),
    Back,
    Next,
}

impl Field {
    fn label(self) -> &'static str {
        match self {
            Field::Provider => "Provider",
            Field::Host => "Host",
            Field::Server => "Server",
            Field::Account => "Account",
            Field::Folder => "Folder",
            Field::Recent(0) => "recent",
            Field::Worktree => "Worktree",
            Field::Branch => "Branch",
            Field::Name => "Name",
            Field::Keep => "Name for",
            Field::Model => "Model",
            Field::Effort => "Effort",
            Field::Permission => "Permission",
            Field::Recent(_) | Field::SignIn | Field::Start | Field::Pick(_) | Field::Back | Field::Next => "",
        }
    }

    fn takes_text(self) -> bool {
        matches!(self, Field::Folder | Field::Branch | Field::Name)
    }
}

pub struct Form {
    pub focus: Field,
    pub folder: String, // the text of the text rows while another row has the focus
    pub is_git: bool,
    pub git_repo: String, pub project: String, // (the name the folder itself gives a session that is given none)
    pub checked_folder: String,
    pub worktree: bool,
    pub branch: String,
    pub name: String,
    pub(super) keep: keep::Keep,
    pub model: String, // "default" or one of `models`
    pub effort: String,
    pub models: Vec<String>, // what the program names (aliases), and the one the last session used
    pub efforts: Vec<String>,
    pub codex: [Vec<String>; 2], // the models and the efforts of Codex (`M31-P07y`)
    pub recent: Vec<String>,
    pub pending_start_req: u64, // non-zero while starting a session asynchronously
    pub(super) pending_options_req: u64, pub(super) folder_preset: bool, pub(super) user_touched: bool,
    /// The Local provider (M16-P07, M29-P02): host choice, discovered servers, and look state. Kept in the window only.
    pub(crate) local: bool,
    pub(super) local_hosts: Vec<Option<String>>,
    pub(super) local_host_idx: usize,
    pub(super) host_popup_open: bool,
    pub(super) host_popup_sel: usize,
    pub(super) host_popup_top: usize, pub(super) scan_host: Option<String>,
    pub(super) sidebar_host: Option<String>, pub(super) sidebar_cwd: Option<String>,
    pub(super) servers: Vec<Server>,
    pub(super) server: usize,
    pub(super) local_model: String,
    pub(super) kept: Option<Server>,
    pub(super) scanned: bool,
    pub(super) scan_req: u64,
    /// The wizard (`M22-P04b`): which step it is on; none for the one-page form.
    pub(crate) wiz: Option<wizard::Wiz>,
    /// The session (and its generation) that goes on in the local model that is chosen here, and then ends (`M33-P09`).
    pub(super) going_on: Option<(String, i64)>,
}

impl Form {
    /// The rows on screen: the one-page form's, or those of the wizard's step.
    pub(super) fn fields(&self) -> Vec<Field> {
        match self.wiz {
            Some(w) => self.page_rows(w),
            None => self.all_rows(),
        }
    }

    /// Every row of the one-page form (the wizard shares them out over its steps).
    pub(super) fn all_rows(&self) -> Vec<Field> {
        if self.local {
            return vec![Field::Provider, Field::Host, Field::Server, Field::Model, Field::Name, Field::Start];
        }
        let mut rows = vec![Field::Provider, Field::Account, Field::Folder];
        let shown = if self.is_git && self.worktree { 3 } else if self.is_git { 4 } else { RECENT_SHOWN };
        rows.extend((0..self.recent.len().min(shown)).map(Field::Recent));
        if self.is_git {
            rows.push(Field::Worktree);
            if self.worktree {
                rows.push(Field::Branch);
            }
        }
        rows.push(Field::Name);
        rows.extend(self.can_keep().then_some(Field::Keep));
        rows.extend([Field::Model, Field::Effort, Field::Permission, Field::SignIn, Field::Start]);
        rows
    }
}

/// The value after `current` in a list that wraps round, or its first value when `current` is not in it.
fn next<T: PartialEq + Clone>(list: &[T], current: &T, by: isize) -> T {
    let at = list.iter().position(|x| x == current).unwrap_or(0) as isize;
    list[(at + by).rem_euclid(list.len() as isize) as usize].clone()
}

impl Panel {
    /// The focused row takes typed text, so the input line is live.
    pub fn text_field(&self) -> bool {
        self.step == Step::NewSession && self.form.as_ref().map_or(false, |f| f.focus.takes_text())
    }

    /// The account the form would use: one of the chosen provider's, not whatever text an id has.
    fn chosen_account(&self) -> Option<&(String, String, String, bool)> {
        self.accounts.iter().find(|a| a.0 == self.account && a.1 == self.provider)
    }

    /// The provider's default account, else its first, else none (an empty id: "add a new account").
    fn first_account(&self) -> String {
        let mine = || self.accounts.iter().filter(|a| a.1 == self.provider);
        mine().find(|a| a.3).or_else(|| mine().next()).map_or_else(String::new, |a| a.0.clone())
    }
}

/// The request the form makes: a folder and a name only when given (a name may be any text, `default` too), a model and an effort only when not the default.
fn request_of(p: &Panel, f: &Form) -> Value {
    if let Some(renew) = local::going_on_request(f) {
        return renew;
    }
    if f.local {
        return f.servers.get(f.server).map_or_else(|| json!({"op": "session.create", "kind": "local"}), |s| local_rows::request(s, &f.local_model, &f.name, 0, local::local_cwd_for(f, s.ssh_host.as_deref())));
    }
    let mut request = json!({"op": "session.create", "kind": p.provider, "account": p.account, "mode": p.mode});
    for (key, value) in [("cwd", f.folder.trim()), ("name", f.name.trim()), ("model", f.model.as_str()), ("effort", f.effort.as_str())] {
        if !value.is_empty() && (value != DEFAULT || matches!(key, "cwd" | "name")) {
            request[key] = json!(value);
        }
    }
    if f.is_git && f.worktree && !f.branch.trim().is_empty() {
        request["worktree_branch"] = json!(f.branch.trim());
    }
    if f.keeps() {
        request["keep_name"] = json!(true);
    }
    request
}

/// Why a session name cannot be used (the host refuses the same ones).
fn name_problem(name: &str) -> Option<String> {
    if name.chars().any(char::is_control) {
        Some("the name has a line break or another control character".into())
    } else if lico_host::wire::shows_nothing(name) {
        Some("the name shows nothing (only characters that are not drawn)".into())
    } else if !lico_host::wire::valid_name(name) {
        Some("the name has more than 60 characters".into())
    } else {
        None
    }
}

impl App {
    /// File > New session, Ctrl+N: opens immediately and loads `session.options` asynchronously so the window never blocks.
    pub(crate) fn form_open(&mut self) {
        self.panel_open(Step::NewSession);
        self.load_accounts();
        self.load_ssh_hosts();
        if self.ui.proxy.is_some() {
            self.form_open_from(json!({"ok": 1}));
            let req_id = self.spawn_host_call(json!({"op": "session.options"}), 5, |req_id| super::AsyncJob::SessionOptions { req_id });
            self.with_form(|_, f| f.pending_options_req = req_id);
        } else {
            let _ = self.spawn_host_call(json!({"op": "session.options"}), 5, |req_id| super::AsyncJob::SessionOptions { req_id });
        }
    }

    /// The form from the host's answer to `session.options`. Nothing is looked for here: the servers are the one used last, until the person asks for a look.
    pub(super) fn form_open_from(&mut self, options: Value) {
        let words = |list: &Value| -> Vec<String> { list.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect() };
        let list = |key: &str| words(&options[key]);
        let last = &options["last"];
        let default_folder = if !self.ui.saved_cwd.is_empty() {
            self.ui.saved_cwd.clone()
        } else {
            last["cwd"].as_str().unwrap_or("").to_string()
        };
        let sidebar_host = self.ui.sidebar.ssh_host.clone();
        let sidebar_cwd = (!self.ui.sidebar.global_scope && !self.ui.sidebar.cwd.is_empty()).then(|| self.ui.sidebar.cwd.clone());
        let Some(p) = self.ui.panel.as_mut() else { return };
        let kind = match last["kind"].as_str() {
            Some(k) if PROVIDERS.contains(&k) => k,
            _ => PROVIDERS.iter().copied().find(|k| p.accounts.iter().any(|a| a.1 == *k)).unwrap_or(PROVIDERS[0]),
        };
        p.provider = kind.to_string();
        p.account = last["account"].as_str().filter(|id| p.accounts.iter().any(|a| a.0 == *id && a.1 == p.provider)).map_or_else(|| p.first_account(), str::to_string);
        let kept = local_rows::remembered(last);
        p.mode = if last["mode"] == json!("default") { "default" } else { "auto" };
        let again = matches!(kind, "claude" | "codex") && last["kind"] == json!(kind);
        let (mut models, mut efforts, mut codex) = (list("models"), list("efforts"), ["models", "efforts"].map(|k| words(&options["codex"][k])));
        let chosen = |key: &str, offered: &mut Vec<String>| match last[key].as_str() {
            Some(v) if again => {
                if !offered.iter().any(|o| o == v) {
                    offered.push(v.to_string());
                }
                v.to_string()
            }
            _ => DEFAULT.to_string(),
        };
        let [codex_models, codex_efforts] = &mut codex;
        let (of_model, of_effort) = if kind == "codex" { (codex_models, codex_efforts) } else { (&mut models, &mut efforts) };
        let (model, effort) = (chosen("model", of_model), chosen("effort", of_effort));
        p.notice = match (options["ok"] == json!(1), options["issue"].as_str()) {
            (false, _) => format!("Could not ask the host for the choices: {}.", lico_gui_primitives::words::clause(options["error"].as_str().unwrap_or("unknown"))),
            (true, Some("help_unreadable")) => "The claude program's own help could not be read: only the default model and effort are offered.".into(),
            (true, Some(_)) => "The claude program's help was not recognised: only the default model and effort are offered.".into(),
            _ => String::new(),
        };
        let (local_hosts, local_host_idx) = local::host_choices(&p.ssh_hosts, kept.as_ref(), sidebar_host.as_deref());
        let initial_host = local_hosts.get(local_host_idx).and_then(|h| h.as_deref());
        let kept_matches = kept.as_ref().is_some_and(|k| k.ssh_host.as_deref() == initial_host);
        p.form = Some(Form {
            focus: if kind == "local" { Field::Server } else { Field::Folder },
            folder: default_folder, is_git: false, git_repo: String::new(), project: String::new(), keep: keep::Keep::default(), checked_folder: "\x00".to_string(),
            worktree: false, branch: String::new(), name: String::new(), model, effort, models, efforts, codex,
            recent: list("recent"), pending_start_req: 0, pending_options_req: 0, folder_preset: false, user_touched: false, local: kind == "local", local_hosts, local_host_idx,
            host_popup_open: false, host_popup_sel: local_host_idx, host_popup_top: 0, scan_host: None, sidebar_host, sidebar_cwd,
            local_model: if kept_matches { kept.as_ref().map_or_else(String::new, |s| s.models[0].clone()) } else { String::new() },
            servers: if kept_matches { kept.iter().cloned().collect() } else { Vec::new() },
            server: 0, kept, scanned: false, scan_req: 0, wiz: None, going_on: None,
        });
        self.form_check_git();
        self.form_resume();
    }

    /// Opens the new-session form configured for a Global general session (no fixed working directory),
    /// focusing `Field::Model` directly so lightweight general Q&A sessions can be started in one keystroke.
    pub(crate) fn form_open_global(&mut self) {
        self.form_open();
        self.form_leave_local();
        self.with_form(|_, f| {
            f.folder.clear();
            f.folder_preset = true;
            f.checked_folder = "\x00".to_string();
            f.focus = Field::Model;
        });
        self.form_check_git();
        self.form_resume();
    }

    /// Opens the new-session form pre-populated with a specific working directory and optional SSH remote host target.
    pub(crate) fn form_open_at_host(&mut self, folder: String, ssh_host: Option<String>) {
        self.form_open();
        self.form_leave_local();
        let local_target = ssh_host.clone();
        if let Some(host) = ssh_host {
            let ssh_map = self.ui.ssh_hosts.clone();
            self.with_form(|p, _| {
                if let Some(found) = p
                    .accounts
                    .iter()
                    .find(|a| a.1 == p.provider && ssh_map.get(&a.0).map(String::as_str) == Some(host.as_str()))
                    .or_else(|| p.accounts.iter().find(|a| ssh_map.get(&a.0).map(String::as_str) == Some(host.as_str())))
                    .cloned()
                {
                    p.provider = found.1;
                    p.account = found.0;
                    p.new_ssh_host = None;
                } else {
                    p.account.clear();
                    p.new_ssh_host = Some(host);
                }
            });
        }
        self.with_form(|_, f| {
            f.sidebar_host = local_target.clone();
            f.sidebar_cwd = (!folder.trim().is_empty()).then(|| folder.clone());
            if let Some(host) = local_target.as_deref() {
                local::select_local_host_name(f, Some(host));
            }
            f.folder = folder;
            f.folder_preset = true;
            f.checked_folder = "\x00".to_string();
        });
        self.form_check_git();
        self.form_resume();
    }

    /// Refreshes whether `f.folder` is inside a local git repository when `f.folder` or account target changed.
    pub(crate) fn form_check_git(&mut self) {
        let Some((folder, already, is_ssh)) = self.ui.panel.as_ref().and_then(|p| {
            let f = p.form.as_ref()?;
            let is_ssh = self.ui.ssh_hosts.contains_key(&p.account) || (p.account.is_empty() && p.new_ssh_host.is_some());
            Some((f.folder.trim().to_string(), f.checked_folder.clone(), is_ssh))
        }) else {
            return;
        };
        let cache_key = if is_ssh { format!("ssh:{folder}") } else { folder.clone() };
        if cache_key == already {
            return;
        }
        let (is_git, repo, project, here) = if is_ssh || folder.is_empty() || !lico_os::rooted(&folder) || !lico_util::shape::valid_path_shape(&folder) || self.socket.is_empty() {
            (false, String::new(), String::new(), false)
        } else {
            let reply = self.host_call_within(json!({"op": "folder.git", "cwd": folder}), 2);
            (reply["ok"] == json!(1) && reply["is_git"] == json!(true), reply["repo"].as_str().unwrap_or("").to_string(), reply["project"].as_str().unwrap_or("").to_string(), keep::is_folder(&reply))
        };
        self.with_form(|_, f| {
            f.checked_folder = cache_key;
            f.is_git = is_git;
            (f.git_repo, f.project, f.keep.here) = (repo, project, here);
            if !is_git {
                f.worktree = false;
                if matches!(f.focus, Field::Worktree | Field::Branch) {
                    f.focus = Field::Folder;
                }
            }
        });
    }

    fn with_form<R>(&mut self, act: impl FnOnce(&mut Panel, &mut Form) -> R) -> Option<R> {
        let p = self.ui.panel.as_mut()?;
        let mut form = p.form.take()?;
        let result = act(p, &mut form);
        p.form = Some(form);
        Some(result)
    }

    /// The text of a text row: what is being typed when it has the focus on the form itself, else what it was left with.
    fn live(&self, p: &Panel, f: &Form, field: Field) -> String {
        match field {
            _ if f.focus == field && p.step == Step::NewSession => self.ed.text().to_string(),
            Field::Folder => f.folder.clone(),
            Field::Branch => f.branch.clone(),
            Field::Name => f.name.clone(),
            _ => String::new(),
        }
    }

    /// Why the session cannot be started yet, from what the form can see.
    fn form_problem(&self, p: &Panel, f: &Form) -> Option<String> {
        self.rows_problem(p, f).or_else(|| name_problem(self.live(p, f, Field::Name).trim()))
    }

    /// The same without the name's (the wizard's second step does not wait for a name: it is the last step's).
    pub(super) fn rows_problem(&self, p: &Panel, f: &Form) -> Option<String> {
        if f.local {
            return local_rows::problem(&f.servers, f.server, &f.local_model);
        }
        let folder = self.live(p, f, Field::Folder);
        let trimmed_folder = folder.trim();
        let is_ssh = self.ui.ssh_hosts.contains_key(&p.account);
        let folder_ok = lico_os::rooted(trimmed_folder)
            || (is_ssh && (trimmed_folder == "~" || trimmed_folder.starts_with("~/")));
        let branch = self.live(p, f, Field::Branch);
        if p.chosen_account().is_none() {
            Some("add an account first (Enter on the Account row)".into())
        } else if !trimmed_folder.is_empty() && !(folder_ok && lico_util::shape::valid_path_shape(trimmed_folder)) {
            Some("the folder must be a full path that starts with /".into())
        } else if f.is_git && f.worktree && branch.trim().is_empty() {
            Some("enter a new branch name on the Branch row".into())
        } else if f.is_git && f.worktree && !lico_host_fs::worktree::valid_branch_shape(branch.trim()) {
            Some("that branch name is not valid for git".into())
        } else {
            f.keep_problem(&self.live(p, f, Field::Name))
        }
    }

    /// One row of the form as a line: the mark of the focus, its word, its value.
    pub(super) fn row_line(&self, p: &Panel, f: &Form, field: Field) -> String {
        let value = match field {
            Field::Provider => local::modes_line(&p.provider),
            Field::Host => format!("< {} >", local::host_label(f.local_host())),
            Field::Server => f.servers.get(f.server).map_or("(none yet)".to_string(), |s| format!("< {} >", local_rows::line(s))),
            Field::Account => p.chosen_account().map_or("< add a new account >".to_string(), |a| format!("< {}{} >", self.acct_display(a), if a.3 { " (default)" } else { "" })),
            Field::Folder | Field::Name => match self.live(p, f, field) {
                t if t.is_empty() && field == Field::Folder => "(optional: scratch workspace if empty)".into(),
                t if t.is_empty() => if f.project.is_empty() || f.worktree { "(optional)".into() } else { format!("{}  (from the project)", f.project) },
                t => t,
            },
            Field::Recent(i) => f.recent[i].clone(),
            Field::Worktree => format!("< {} >", if f.worktree { "new worktree (isolated branch)" } else { "off (use folder directly)" }),
            Field::Keep => format!("< {} >", keep::CHOICES[usize::from(f.keep.chosen)]),
            Field::Branch => match self.live(p, f, Field::Branch) {
                t if t.is_empty() => "(required: new git branch name)".into(),
                t => t,
            },
            Field::Model if f.local => if f.local_model.is_empty() { "(none)".into() } else { format!("< {} >", f.local_model) },
            Field::Model => format!("< {} >", f.model),
            Field::Effort => format!("< {} >", f.effort),
            Field::Permission => format!("< {} >", if p.mode == "auto" { "Skip agent prompts" } else { "Ask for approval" }),
            Field::SignIn => "Sign in to this account first (Ctrl+L)".into(),
            Field::Start => self.form_problem(p, f).map_or("Start session".into(), |why| format!("Start session (not yet: {why})")),
            Field::Pick(_) | Field::Back | Field::Next => self.wizard_value(p, f, field),
        };
        format!("{} {:<11}{value}", if f.focus == field { '>' } else { ' ' }, field.label())
    }

    /// The rows of the form, one line each, then the line of keys.
    pub(crate) fn form_lines(&self, p: &Panel) -> Vec<String> {
        let Some(f) = p.form.as_ref() else { return Vec::new() };
        if f.wiz.is_some() {
            return self.wizard_lines(p, f);
        }
        let mut lines: Vec<String> = f.fields().into_iter().map(|field| self.row_line(p, f, field)).collect();
        lines.push(String::new());
        lines.push("Tab, Up, Down: move   Left, Right, Space or a click: change   Enter: start".into());
        if f.local {
            lines.extend(local::footer_lines(f));
            return lines;
        }
        lines.push(wizard::settings_note(&p.provider).into());
        lines.extend(self.provider_install_offer_lines(p));
        lines
    }

    /// The form as the dump shows it (never the input line itself while a sign-in code is typed).
    pub(crate) fn form_json(&self) -> Value {
        let Some((p, f)) = self.ui.panel.as_ref().and_then(|p| Some((p, p.form.as_ref()?))) else { return Value::Null };
        json!({
            "focus": format!("{:?}", f.focus), "rows": f.fields().iter().map(|x| format!("{x:?}")).collect::<Vec<_>>(), "provider": p.provider, "account": p.account,
            "folder": self.live(p, f, Field::Folder), "is_git": f.is_git, "git_repo": f.git_repo, "worktree": f.worktree, "branch": self.live(p, f, Field::Branch),
            "name": self.live(p, f, Field::Name), "project": f.project, "keep_name": f.keeps(), "model": f.model, "effort": f.effort, "mode": p.mode,
            "models": f.models, "efforts": f.efforts, "recent": f.recent, "problem": self.form_problem(p, f),
            "local": f.local, "local_host": f.local_host(), "local_hosts": f.local_hosts, "host_popup": self.wizard_host_popup_json(f), "servers": f.servers.iter().map(local_rows::line).collect::<Vec<_>>(), "server": f.server, "local_model": f.local_model, "scanned": f.scanned,
            "wizard": self.wizard_json(p, f), "tiles": self.tiles_json(), "cards": self.cards_json(),
        })
    }

    /// The input line takes the text of the focused row (and nothing on a row that takes none).
    fn form_resume(&mut self) {
        let text = self.ui.panel.as_ref().and_then(|p| p.form.as_ref().map(|f| (f, f.focus))).map(|(f, focus)| match focus {
            Field::Folder => f.folder.clone(),
            Field::Branch => f.branch.clone(),
            Field::Name => f.name.clone(),
            _ => String::new(),
        });
        self.ed.restore(Parked::typed(&text.unwrap_or_default()));
        self.preedit.clear();
        self.dirty = true;
    }

    /// The input line gives its text back to the row it belongs to; before any other screen takes the line.
    fn form_store(&mut self) {
        let text = self.ed.take().text();
        let was_folder = self.focused() == Some(Field::Folder);
        self.with_form(|_, f| match f.focus {
            Field::Folder => f.folder = text,
            Field::Branch => f.branch = text,
            Field::Name => f.name = text,
            _ => {}
        });
        if was_folder {
            self.form_check_git();
        }
    }

    fn form_focus(&mut self, to: Field) {
        self.form_store();
        self.with_form(|_, f| f.focus = if !f.is_git && matches!(to, Field::Worktree | Field::Branch) { Field::Folder } else { to });
        self.form_resume();
    }

    fn form_move(&mut self, by: isize) {
        if self.focused() == Some(Field::Folder) {
            self.form_store();
            self.form_resume();
        }
        let to = self.with_form(|_, f| {
            let rows = f.fields();
            let at = rows.iter().position(|x| *x == f.focus).unwrap_or(0) as isize;
            rows[(at + by).rem_euclid(rows.len() as isize) as usize]
        });
        if let Some(to) = to {
            self.form_focus(to);
        }
    }

    /// Left and Right (and Space and a click): the next or previous value of a choice.
    fn form_cycle(&mut self, by: isize) {
        let mut look = false;
        self.with_form(|p, f| {
            f.user_touched = true;
            match f.focus {
            Field::Provider => look = wizard::set_provider(p, f, &next(&PROVIDERS.map(String::from), &p.provider, by)),
            Field::Host if f.local => look = local::cycle_local_host(f, by),
            Field::Pick(i) => f.focus = Field::Pick((i as isize + by).rem_euclid(wizard::PICKS.len() as isize) as usize),
            Field::Server if f.local => {
                f.server = local_rows::step(f.servers.len(), f.server, by);
                keep_model(f);
            }
            Field::Model if f.local => {
                if let Some(s) = f.servers.get(f.server) {
                    f.local_model = local_rows::model_after(s, &f.local_model, by);
                }
            }
            Field::Account => {
                let mut ids: Vec<String> = p.accounts.iter().filter(|a| a.1 == p.provider).map(|a| a.0.clone()).collect();
                ids.push(String::new());
                p.account = next(&ids, &p.account, by);
            }
            Field::Worktree if f.is_git => f.worktree = !f.worktree,
            Field::Keep => f.keep.chosen = !f.keep.chosen,
            Field::Model => f.model = next(&p.model_choices(f, false), &f.model, by),
            Field::Effort => f.effort = next(&p.model_choices(f, true), &f.effort, by),
            Field::Permission => p.mode = if p.mode == "auto" { "default" } else { "auto" },
            _ => {}
            }
        });
        if look {
            self.form_scan();
        }
        self.form_check_git();
        self.dirty = true;
    }

    fn focused(&self) -> Option<Field> {
        self.ui.panel.as_ref().and_then(|p| p.form.as_ref()).map(|f| f.focus)
    }

    /// Space and a click on the focused row: a choice moves on, a folder is taken, the sign-in or the start is done.
    fn form_act(&mut self) {
        match self.focused() {
            Some(Field::Recent(_)) => self.form_pick(),
            Some(Field::SignIn) => self.form_sign_in(),
            Some(Field::Start) => self.form_start(),
            Some(Field::Server) => self.form_scan(),
            Some(Field::Pick(_) | Field::Back | Field::Next) => self.wizard_act(),
            Some(Field::Provider | Field::Host | Field::Account | Field::Worktree | Field::Keep | Field::Model | Field::Effort | Field::Permission) => self.form_cycle(1),
            _ => {}
        }
    }

    /// Enter: start the session, except where the row has its own meaning.
    fn form_enter(&mut self) {
        if self.wizard_enter() {
            return;
        }
        let adding = self.ui.panel.as_ref().map_or(false, |p| p.chosen_account().is_none());
        match self.focused() {
            Some(Field::Recent(_)) => self.form_pick(),
            Some(Field::SignIn) => self.form_sign_in(),
            Some(Field::Server) => self.form_scan(),
            Some(Field::Host) if self.ui.panel.as_ref().and_then(|p| p.form.as_ref()).is_some_and(|f| f.servers.is_empty()) => self.form_scan(),
            Some(Field::Account) if adding => self.form_new_account(),
            _ => self.form_start(),
        }
    }

    /// A click on a line of the form; false when the line is not a row (the click is then a selection of text).
    pub(crate) fn form_click(&mut self, line: usize) -> bool {
        let row = self.ui.panel.as_ref().filter(|p| p.step == Step::NewSession).and_then(|p| p.form.as_ref()).and_then(|f| f.row_at(line));
        let Some(row) = row else { return self.candidate_click(line) };
        self.form_focus(row);
        self.form_act();
        true
    }

    /// A recent folder is taken into the folder row.
    fn form_pick(&mut self) {
        let Some(Field::Recent(i)) = self.focused() else { return };
        self.with_form(|_, f| {
            f.folder = f.recent[i].clone();
            f.focus = Field::Folder;
        });
        self.form_check_git();
        self.form_resume();
    }

    pub(crate) fn form_new_account(&mut self) {
        self.form_store();
        self.load_ssh_hosts();
        if let Some(p) = self.ui.panel.as_mut() {
            if let Some(pre) = &p.new_ssh_host {
                if !p.ssh_hosts.iter().any(|h| h == pre) {
                    p.new_ssh_host = None;
                }
            }
            p.step = Step::Label;
            p.notice.clear();
        }
        self.dirty = true;
    }

    /// The account was made: back to the form with it chosen, and the sign-in next.
    pub(crate) fn form_account_added(&mut self, account: String) {
        self.with_form(|p, f| {
            p.account = account;
            p.step = Step::NewSession;
            p.notice = "Account added. Sign in to it (Enter on the Sign in row), then start.".into();
            f.focus = Field::SignIn;
        });
        self.form_resume();
    }

    fn form_sign_in(&mut self) {
        if self.focused().is_some() && self.ui.panel.as_ref().and_then(|p| p.form.as_ref()).is_some_and(|f| f.local) {
            if let Some(p) = self.ui.panel.as_mut() {
                p.notice = "A local session needs no sign-in.".into();
            }
            return;
        }
        if self.ui.panel.as_ref().map_or(true, |p| p.chosen_account().is_none()) {
            if let Some(p) = self.ui.panel.as_mut() {
                p.notice = "Choose an account, or add one, before signing in.".into();
            }
            return;
        }
        self.form_store(); // the line is a code's from here on, and the folder is not
        self.start_login("browser");
    }

    /// Back from the sign-in or the label entry to the form: an unfinished sign-in ends, a code that was typed is dropped.
    pub(crate) fn form_back(&mut self) {
        let signing_in = self.ui.panel.as_ref().filter(|p| p.step == Step::Login && !p.account.is_empty()).map(|p| p.account.clone());
        if let Some(account) = signing_in {
            self.host_call(json!({"op": "account.login.cancel", "account": account}));
        }
        self.ed.take();
        if let Some(p) = self.ui.panel.as_mut() {
            p.step = Step::NewSession;
            p.login = Value::Null;
            p.notice.clear();
            p.opened = false;
        }
        self.form_resume();
    }

    /// The sign-in succeeded in a form: back to it.
    pub(crate) fn form_signed_in(&mut self) {
        self.ed.take();
        if let Some(p) = self.ui.panel.as_mut() {
            p.step = Step::NewSession;
            p.notice = "Signed in.".into();
        }
        self.form_resume();
    }

    pub(super) fn form_start(&mut self) {
        self.form_start_inner(false);
    }

    pub(super) fn form_start_inner(&mut self, one_touch: bool) {
        if self.ui.panel.as_ref().and_then(|p| p.form.as_ref()).is_some_and(|f| f.pending_start_req != 0) {
            return;
        }
        self.form_store();
        self.form_resume(); // (the text stays on the input line while the form is shown)
        let Some((problem, request)) = self.ui.panel.as_ref().and_then(|p| Some((p, p.form.as_ref()?))).map(|(p, f)| {
            (self.form_problem(p, f), request_of(p, f))
        }) else {
            return;
        };
        if let Some(why) = problem {
            if let Some(p) = self.ui.panel.as_mut() { p.notice = format!("Not started yet: {why}."); }
            return;
        }
        let ssh_host = request.get("ssh_host").and_then(Value::as_str).map(str::to_string)
            .or_else(|| self.ui.panel.as_ref().and_then(|p| self.ui.ssh_hosts.get(&p.account).cloned()));
        if ssh_host.is_none() && self.provider_install_guard_session(&request) { return; }
        let renew_session = (request["op"] == json!("session.renew")).then(|| request["session"].as_str().unwrap_or("").to_string()).filter(|s| !s.is_empty());
        if let Some(ref sid) = renew_session {
            if !self.ui.inflight.renew.insert(sid.clone()) {
                if let Some(p) = self.ui.panel.as_mut() { p.notice = "Already renewing this session...".into(); }
                self.dirty = true;
                return;
            }
        }
        let created_cwd = if ssh_host.is_some() { None } else { request.get("cwd").and_then(Value::as_str).map(str::to_string) };
        let notice = match &ssh_host {
            Some(host) => format!("Connecting to ssh:{host} to start session..."),
            None if renew_session.is_some() => "Renewing session...".into(),
            None => "Starting session...".into(),
        };
        if let Some(p) = self.ui.panel.as_mut() { p.notice = notice; }
        self.dirty = true;
        let has_proxy = self.ui.proxy.is_some();
        let base_s = if ssh_host.is_some() && request.get("kind") == Some(&json!("local")) { 14 } else { 8 };
        let timeout = local::start_seconds(&request, base_s);
        let req_id = self.spawn_host_call(request, timeout, move |req_id| super::AsyncJob::SessionStart { req_id, created_cwd, one_touch, renew_session });
        if has_proxy {
            self.with_form(|_, f| if f.pending_start_req == 0 { f.pending_start_req = req_id; });
        }
    }

    pub(super) fn on_form_start_done(&mut self, req_id: u64, created_cwd: Option<String>, one_touch: bool, renew_session: Option<String>, reply: Value) {
        if let Some(sid) = renew_session { self.ui.inflight.renew.remove(&sid); }
        let matched = self.ui.panel.as_ref().filter(|p| p.step == Step::NewSession).and_then(|p| p.form.as_ref()).is_some_and(|f| f.pending_start_req == req_id || self.ui.proxy.is_none());
        if matched {
            self.with_form(|_, f| f.pending_start_req = 0);
            self.finish_form_start(created_cwd, one_touch, reply);
        } else if reply["ok"] == json!(1) {
            self.finish_form_start(created_cwd, false, reply);
        } else {
            self.ui.flash = Some(format!("The session was not started. {}", refusal(reply["error"].as_str().unwrap_or("unknown"))));
        }
        self.dirty = true;
    }

    fn finish_form_start(&mut self, created_cwd: Option<String>, one_touch: bool, reply: Value) {
        if reply["ok"] == json!(1) {
            let id = reply["session"].as_str().unwrap_or("").to_string();
            self.panel_close();
            self.send("{\"op\":\"status\"}");
            (self.ui.scroll, self.ui.scroll_cut) = (0, 0);
            self.show(&id, None);
            self.persist_workspace(created_cwd.as_deref(), Some("session"), Some(&id));
            if let Some(warning) = crate::gui::ui::memrow::new_session_warning(&self.ui.mem) { self.ui.flash = Some(warning); }
            if let Some(said) = keep::not_kept(&reply) { self.ui.flash = Some(said); }
        } else {
            let why = format!("The session was not started. {}", refusal(reply["error"].as_str().unwrap_or("unknown")));
            if one_touch && self.wizard_page() == Some(0) { self.wizard_go(1); }
            if let Some(p) = self.ui.panel.as_mut() { p.notice = why; }
        }
    }

    /// The keys of the form, and of the two screens it sends the person to (the label of a new account, the sign-in): true when taken.
    pub(crate) fn form_key(&mut self, event: &KeyEvent) -> bool {
        let Some(p) = self.ui.panel.as_ref().filter(|p| p.form.is_some()) else { return false };
        let (step, text_row) = (p.step, p.text_field());
        let (ctrl, shift) = (self.ui.mods.control_key(), self.ui.mods.shift_key());
        let key = &event.logical_key;
        match step {
            Step::Label | Step::Login if *key == Key::Named(NamedKey::Escape) => self.form_back(),
            Step::Label if matches!(key, Key::Named(NamedKey::ArrowUp)) => self.cycle_label_host(-1),
            Step::Label if matches!(key, Key::Named(NamedKey::ArrowDown)) => self.cycle_label_host(1),
            Step::Label if matches!(key, Key::Named(NamedKey::Tab)) => self.cycle_label_host(if shift { -1 } else { 1 }),
            Step::NewSession => {
                if self.wizard_host_popup_key(key, event.repeat) {
                    return true;
                }
                match key {
                    Key::Named(NamedKey::Escape) if self.wizard_escape() => {} // a step back
                    Key::Named(NamedKey::Escape) => return false, // the panel's own: close
                    Key::Named(NamedKey::Tab) => self.form_move(if shift { -1 } else { 1 }),
                    Key::Named(NamedKey::ArrowDown) => self.form_move(1),
                    Key::Named(NamedKey::ArrowUp) => self.form_move(-1),
                    Key::Named(NamedKey::ArrowLeft) if !text_row => self.form_cycle(-1),
                    Key::Named(NamedKey::ArrowRight) if !text_row => self.form_cycle(1),
                    Key::Named(NamedKey::Space) if !text_row && !event.repeat => self.form_act(),
                    Key::Named(NamedKey::Enter) if !event.repeat => self.form_enter(),
                    Key::Character(c) if ctrl && c.eq_ignore_ascii_case("l") && !event.repeat => self.form_sign_in(),
                    _ if text_row || ctrl => return false, // typing, the input method, paste and the other chords
                    _ => {}
                }
                self.dirty = true;
            }
            _ => return false,
        }
        true
    }
}

#[path = "newsession_keep.rs"]
mod keep;
#[path = "newsession_local.rs"]
mod local;
use local::{keep_model, refusal};
#[path = "newsession_wizard.rs"]
mod wizard;

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/newsession_tests.rs"]
mod tests;

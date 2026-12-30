//! The Local provider of the new-session form (M16-P07, M29-P02): host choice (this machine or SSH), server discovery (only on demand), and helpers kept out of `newsession.rs`.

use super::super::super::controls::Action;
use super::super::files_ui::HOST_POPUP_MAX_VIS;
use super::*;

pub(super) fn host_choices(ssh_hosts: &[String], kept: Option<&Server>, preferred: Option<&str>) -> (Vec<Option<String>>, usize) {
    let mut hosts: Vec<Option<String>> = vec![None];
    for h in ssh_hosts {
        if !hosts.iter().any(|x| x.as_deref() == Some(h.as_str())) {
            hosts.push(Some(h.clone()));
        }
    }
    if let Some(h) = kept.and_then(|k| k.ssh_host.as_deref()) {
        if !hosts.iter().any(|x| x.as_deref() == Some(h)) {
            hosts.push(Some(h.to_string()));
        }
    }
    if let Some(h) = preferred {
        if !h.is_empty() && !hosts.iter().any(|x| x.as_deref() == Some(h)) {
            hosts.push(Some(h.to_string()));
        }
    }
    let idx = preferred
        .and_then(|p| hosts.iter().position(|h| h.as_deref() == Some(p)))
        .or_else(|| kept.and_then(|k| hosts.iter().position(|h| h.as_deref() == k.ssh_host.as_deref())))
        .unwrap_or(0);
    (hosts, idx)
}

pub(super) fn select_local_host_name(f: &mut Form, host: Option<&str>) -> bool {
    if let Some(h) = host {
        if !h.is_empty() && !f.local_hosts.iter().any(|x| x.as_deref() == Some(h)) {
            f.local_hosts.push(Some(h.to_string()));
        }
    }
    let idx = host.and_then(|h| f.local_hosts.iter().position(|x| x.as_deref() == Some(h))).unwrap_or(0);
    set_local_host(f, idx)
}

pub(super) fn host_label(host: Option<&str>) -> String {
    match host {
        Some(h) => format!("ssh:{h}"),
        None => "This machine".into(),
    }
}

pub(super) fn set_local_host(f: &mut Form, idx: usize) -> bool {
    if f.local_hosts.is_empty() {
        return false;
    }
    let next_idx = idx % f.local_hosts.len();
    let changed = next_idx != f.local_host_idx;
    f.local_host_idx = next_idx;
    f.host_popup_sel = next_idx;
    if changed {
        f.scan_req = 0;
        f.scan_host = None;
        f.scanned = false;
        let host = f.local_host().map(str::to_string);
        f.servers = f
            .kept
            .as_ref()
            .filter(|k| k.ssh_host.as_deref() == host.as_deref())
            .cloned()
            .into_iter()
            .collect();
        f.server = 0;
        f.local_model = f.servers.first().and_then(|s| s.models.first()).cloned().unwrap_or_default();
    }
    changed
}

pub(super) fn cycle_local_host(f: &mut Form, by: isize) -> bool {
    let len = f.local_hosts.len();
    if len == 0 {
        return false;
    }
    let next = local_rows::step(len, f.local_host_idx, by);
    set_local_host(f, next)
}

impl Form {
    pub(crate) fn local_host(&self) -> Option<&str> {
        self.local_hosts.get(self.local_host_idx).and_then(|h| h.as_deref())
    }

    pub(super) fn sync_host_popup_scroll(&mut self, max_vis: usize) {
        let total = self.local_hosts.len();
        if total == 0 {
            self.host_popup_sel = 0;
            self.host_popup_top = 0;
            return;
        }
        let vis = max_vis.max(1).min(total);
        self.host_popup_sel = self.host_popup_sel.min(total - 1);
        let max_top = total.saturating_sub(vis);
        if self.host_popup_sel < self.host_popup_top {
            self.host_popup_top = self.host_popup_sel;
        } else if self.host_popup_sel >= self.host_popup_top + vis {
            self.host_popup_top = self.host_popup_sel + 1 - vis;
        }
        self.host_popup_top = self.host_popup_top.min(max_top);
    }
}

pub(crate) struct WizardHostPopupView {
    pub(crate) choices: Vec<Option<String>>,
    pub(crate) active_idx: usize,
    pub(crate) sel_idx: usize,
    pub(crate) top_idx: usize,
    pub(crate) host_line: Option<usize>,
}

impl App {
    pub(crate) fn wizard_host_popup_open(&self) -> bool {
        self.ui.panel.as_ref().filter(|p| p.step == Step::NewSession).and_then(|p| p.form.as_ref()).is_some_and(|f| f.local && f.host_popup_open)
    }

    pub(crate) fn wizard_host_popup_view(&self) -> Option<WizardHostPopupView> {
        let f = self.ui.panel.as_ref().filter(|p| p.step == Step::NewSession)?.form.as_ref().filter(|f| f.local && f.host_popup_open)?;
        let host_line = f.fields().iter().position(|r| *r == Field::Host);
        Some(WizardHostPopupView {
            choices: f.local_hosts.clone(),
            active_idx: f.local_host_idx,
            sel_idx: f.host_popup_sel,
            top_idx: f.host_popup_top,
            host_line,
        })
    }

    pub(crate) fn wizard_host_popup_close(&mut self) {
        self.with_form(|_, f| f.host_popup_open = false);
        self.dirty = true;
    }

    pub(crate) fn wizard_host_popup_toggle(&mut self) {
        if self.wizard_host_popup_open() {
            self.wizard_host_popup_close();
            return;
        }
        self.form_focus(Field::Host);
        self.with_form(|_, f| {
            if !f.local || f.local_hosts.is_empty() {
                return;
            }
            f.host_popup_sel = f.local_host_idx.min(f.local_hosts.len() - 1);
            f.sync_host_popup_scroll(HOST_POPUP_MAX_VIS);
            f.host_popup_open = true;
        });
        self.dirty = true;
    }

    pub(crate) fn wizard_host_popup_select(&mut self, idx: usize) {
        self.form_focus(Field::Host);
        let should_scan = self.with_form(|_, f| {
            f.host_popup_open = false;
            if !f.local || idx >= f.local_hosts.len() {
                return false;
            }
            let changed = set_local_host(f, idx);
            changed || !f.scanned
        }).unwrap_or(false);
        if should_scan {
            self.form_scan();
        }
        self.dirty = true;
    }

    pub(crate) fn wizard_host_popup_click(&mut self, hit: Option<Action>) -> bool {
        if !self.wizard_host_popup_open() {
            return false;
        }
        match hit {
            Some(Action::WizardHostItem(idx)) => self.wizard_host_popup_select(idx),
            _ => self.wizard_host_popup_close(),
        }
        true
    }

    pub(crate) fn wizard_host_popup_wheel(&mut self, lines: isize) -> bool {
        if !self.wizard_host_popup_open() || lines == 0 {
            return false;
        }
        let step = -lines;
        self.with_form(|_, f| {
            let max_idx = f.local_hosts.len().saturating_sub(1) as isize;
            f.host_popup_sel = (f.host_popup_sel as isize).saturating_add(step.clamp(-4, 4)).clamp(0, max_idx) as usize;
            f.sync_host_popup_scroll(HOST_POPUP_MAX_VIS);
        });
        self.dirty = true;
        true
    }

    pub(super) fn wizard_host_popup_key(&mut self, key: &Key, repeat: bool) -> bool {
        if !self.wizard_host_popup_open() {
            return false;
        }
        match key {
            Key::Named(NamedKey::Escape) if !repeat => self.wizard_host_popup_close(),
            Key::Named(NamedKey::Enter | NamedKey::Space) if !repeat => {
                let sel = self.ui.panel.as_ref().and_then(|p| p.form.as_ref()).map_or(0, |f| f.host_popup_sel);
                self.wizard_host_popup_select(sel);
            }
            Key::Named(NamedKey::ArrowUp) => {
                self.with_form(|_, f| {
                    f.host_popup_sel = f.host_popup_sel.saturating_sub(1);
                    f.sync_host_popup_scroll(HOST_POPUP_MAX_VIS);
                });
            }
            Key::Named(NamedKey::ArrowDown) => {
                self.with_form(|_, f| {
                    let max_i = f.local_hosts.len().saturating_sub(1);
                    f.host_popup_sel = (f.host_popup_sel + 1).min(max_i);
                    f.sync_host_popup_scroll(HOST_POPUP_MAX_VIS);
                });
            }
            Key::Named(NamedKey::PageUp) => {
                self.with_form(|_, f| {
                    f.host_popup_top = f.host_popup_top.saturating_sub(HOST_POPUP_MAX_VIS);
                    f.host_popup_sel = f.host_popup_sel.saturating_sub(HOST_POPUP_MAX_VIS);
                    f.sync_host_popup_scroll(HOST_POPUP_MAX_VIS);
                });
            }
            Key::Named(NamedKey::PageDown) => {
                self.with_form(|_, f| {
                    let total = f.local_hosts.len();
                    f.host_popup_top = (f.host_popup_top + HOST_POPUP_MAX_VIS).min(total.saturating_sub(HOST_POPUP_MAX_VIS));
                    f.host_popup_sel = (f.host_popup_sel + HOST_POPUP_MAX_VIS).min(total.saturating_sub(1));
                    f.sync_host_popup_scroll(HOST_POPUP_MAX_VIS);
                });
            }
            _ => {}
        }
        self.dirty = true;
        true
    }

    pub(super) fn wizard_host_popup_json(&self, f: &Form) -> Value {
        let geom = &self.ui.toolbar_geom;
        let items: Vec<Value> = geom
            .wizard_host_items
            .iter()
            .filter_map(|(idx, rect)| {
                let host = f.local_hosts.get(*idx)?;
                Some(json!({
                    "index": idx,
                    "host": host,
                    "text": host_label(host.as_deref()),
                    "selected": *idx == f.host_popup_sel,
                    "active": *idx == f.local_host_idx,
                    "rect": rect,
                }))
            })
            .collect();
        json!({
            "open": f.host_popup_open,
            "selected": f.host_popup_sel,
            "prev_rect": geom.wizard_host_prev,
            "button_rect": geom.wizard_host_btn,
            "next_rect": geom.wizard_host_next,
            "items": items,
        })
    }
}

impl App {
    /// The forms that name a folder or a host are for the other providers: a form that opened on Local (the last choice) goes to the first provider with an account.
    pub(super) fn form_leave_local(&mut self) {
        self.with_form(|p, f| {
            if f.local {
                (f.local, f.focus) = (false, Field::Folder);
                p.provider = PROVIDERS.iter().copied().filter(|k| *k != "local").find(|k| p.accounts.iter().any(|a| a.1 == *k)).unwrap_or(PROVIDERS[0]).to_string();
                p.account = p.first_account();
            }
        });
    }

    /// Looks for model servers on the selected host (`llm.discover`: this machine or an SSH host, read-only), only when asked.
    pub(super) fn form_scan(&mut self) {
        let Some((can_scan, host)) = self
            .ui
            .panel
            .as_ref()
            .and_then(|p| p.form.as_ref())
            .map(|f| (f.scan_req == 0, f.local_host().map(str::to_string)))
        else {
            return;
        };
        if !can_scan {
            return;
        }
        let place = host.as_deref().map_or("this machine".to_string(), |h| format!("ssh:{h}"));
        if let Some(p) = self.ui.panel.as_mut() {
            p.notice = format!("Looking for model servers on {place}...");
        }
        self.dirty = true;
        let mut req = json!({"op": "llm.discover", "all_users": false});
        let timeout = if let Some(h) = &host {
            req["ssh_host"] = json!(h);
            30
        } else {
            14
        };
        let has_proxy = self.ui.proxy.is_some();
        let req_id = self.spawn_host_call(req, timeout, |req_id| super::super::AsyncJob::LocalScan { req_id });
        if has_proxy {
            self.with_form(|_, f| {
                f.scan_req = req_id;
                f.scan_host = host;
            });
        }
    }

    pub(crate) fn on_local_scan(&mut self, req_id: u64, reply: Value) {
        let has_proxy = self.ui.proxy.is_some();
        self.with_form(|p, f| {
            if has_proxy && (f.scan_req != req_id || f.scan_host.as_deref() != f.local_host()) {
                return;
            }
            f.scan_req = 0;
            f.scan_host = None;
            if reply["ok"] != json!(1) {
                p.notice = format!("Could not look for servers: {}.", lico_gui_primitives::words::clause(reply["error"].as_str().unwrap_or("unknown")));
                return;
            }
            let host = f.local_host().map(str::to_string);
            let kept = f.kept.as_ref().filter(|k| k.ssh_host.as_deref() == host.as_deref());
            let found = local_rows::merge(local_rows::servers_for(&reply, host.as_deref()), kept);
            let (chosen, model) = (f.servers.get(f.server).map(|s| s.addr.clone()), f.local_model.clone());
            f.server = chosen.and_then(|a| found.iter().position(|s| s.addr == a)).unwrap_or(0);
            f.servers = found;
            f.local_model = model;
            keep_model(f);
            if f.servers.is_empty() {
                f.local_model.clear();
            }
            f.scanned = true;
            let n = f.servers.len();
            let place = host.as_deref().map_or("this machine".to_string(), |h| format!("ssh:{h}"));
            p.notice = if n == 0 { format!("No model server was found on {place}.") } else { format!("Found {n} server{}.", if n == 1 { "" } else { "s" }) };
        });
        self.dirty = true;
    }
}

/// After the server changed: the model stays when the new server lists it, else the server's first.
pub(super) fn keep_model(f: &mut Form) {
    if let Some(s) = f.servers.get(f.server) {
        if !s.models.contains(&f.local_model) {
            f.local_model = s.models.first().cloned().unwrap_or_default();
        }
    }
}

/// The three ways to start a session, all in sight on the Provider row, the chosen one in brackets (`M22-P04a`).
pub(super) fn modes_line(chosen: &str) -> String {
    let word = |k: &str| match k {
        "local" => "Local LLM",
        "codex" => "Codex",
        _ => "Claude",
    };
    PROVIDERS.iter().map(|k| if *k == chosen { format!("[{}]", word(k)) } else { format!(" {} ", word(k)) }).collect::<Vec<_>>().join(" ")
}

/// The candidates of Local LLM, one line each under the rows (the lines a click on a row of them chooses).
pub(super) fn candidate_lines(f: &Form) -> Vec<String> {
    let place = f.local_host().map_or("this machine".to_string(), |h| format!("ssh:{h}"));
    let head = if f.scan_req != 0 {
        format!("Model servers on {place}: looking...")
    } else if f.servers.is_empty() {
        format!("Model servers on {place}: none shown")
    } else if f.wiz.is_some() {
        format!("Model servers on {place} (click one to continue):")
    } else {
        format!("Model servers on {place} (a click chooses one):")
    };
    let mut lines = vec![String::new(), head];
    lines.extend(f.servers.iter().enumerate().map(|(i, s)| format!("{} {}", if i == f.server { '>' } else { ' ' }, local_rows::line(s))));
    lines
}

/// Context directory attached to a Local LLM session from the currently viewed sidebar host/directory.
pub(super) fn local_cwd_for<'a>(f: &'a Form, server_ssh_host: Option<&str>) -> Option<&'a str> {
    if server_ssh_host == f.sidebar_host.as_deref() {
        return f.sidebar_cwd.as_deref().map(str::trim).filter(|d| !d.is_empty() && (server_ssh_host.is_some() || lico_os::rooted(d)));
    }
    server_ssh_host.map(|_| "~")
}

/// The request when a conversation goes on in the chosen model (`M33-P09`): its name and its folder are the host's to give, the server and the model are the person's.
pub(super) fn going_on_request(f: &Form) -> Option<Value> {
    let (session, generation) = f.going_on.as_ref()?;
    let mut request = f.servers.get(f.server).map_or_else(|| json!({"kind": "local"}), |s| local_rows::request(s, &f.local_model, "", 0, None));
    (request["op"], request["session"], request["generation"]) = (json!("session.renew"), json!(session), json!(generation));
    Some(request)
}

/// How long the window waits for a start: going on ends a program besides.
pub(super) fn start_seconds(request: &Value, usual: u64) -> u64 {
    if request["op"] == json!("session.renew") { super::super::ctxask::RENEW_SECONDS } else { usual }
}

/// Explanatory footer line shared by the wizard and one-page Local LLM form.
pub(super) fn context_footer(f: &Form) -> String {
    if f.going_on.is_some() {
        return "The conversation goes on in the model that is chosen here, and the session it was in ends.".into();
    }
    match (f.local_host(), local_cwd_for(f, f.local_host())) {
        (Some(h), Some(dir)) => format!("Context directory: ssh:{h}:{dir} (no built-in file access or shell; terminal panes open here)."),
        (None, Some(dir)) => format!("Context directory: {dir} (no built-in file access or shell; terminal panes open here)."),
        _ => "A local session is chat-only with no attached folder, file access, or shell (it talks to the chosen host's model server only).".into(),
    }
}

/// Footer lines shown below the one-page Local LLM form.
pub(super) fn footer_lines(f: &Form) -> Vec<String> {
    let mut lines = candidate_lines(f);
    lines.extend(f.servers.get(f.server).and_then(local_rows::key_note));
    if f.servers.is_empty() && f.scan_req == 0 {
        lines.push(local_rows::empty_hint_for(f.local_host()));
    }
    lines.push(context_footer(f));
    lines
}

impl App {
    /// Applies asynchronous `session.options` results without blocking the event loop or clobbering edits the user already made.
    pub(crate) fn on_session_options_done(&mut self, req_id: u64, options: Value) {
        if self.ui.proxy.is_none() {
            self.form_open_from(options);
            return;
        }
        let matched = self.ui.panel.as_ref().filter(|p| p.step == Step::NewSession).and_then(|p| p.form.as_ref()).is_some_and(|f| f.pending_options_req == req_id);
        if !matched { return; }
        let words = |list: &Value| -> Vec<String> { list.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect() };
        let last = &options["last"];
        let saved_cwd = self.ui.saved_cwd.clone();
        let mut need_recheck = false;
        let mut update_wiz_focus = false;
        self.with_form(|p, f| {
            f.pending_options_req = 0;
            let (mut models, mut efforts, mut codex) = (words(&options["models"]), words(&options["efforts"]), ["models", "efforts"].map(|k| words(&options["codex"][k])));
            f.recent = words(&options["recent"]);
            let kept = local_rows::remembered(last);
            if p.notice.is_empty() {
                p.notice = match (options["ok"] == json!(1), options["issue"].as_str()) {
                    (false, _) => format!("Could not ask the host for the choices: {}.", lico_gui_primitives::words::clause(options["error"].as_str().unwrap_or("unknown"))),
                    (true, Some("help_unreadable")) => "The claude program's own help could not be read: only the default model and effort are offered.".into(),
                    (true, Some(_)) => "The claude program's help was not recognised: only the default model and effort are offered.".into(),
                    _ => String::new(),
                };
            }
            if !f.user_touched && f.going_on.is_none() && f.wiz.is_none_or(|w| w.page == 0) {
                if !f.folder_preset && saved_cwd.is_empty() {
                    if let Some(c) = last["cwd"].as_str().filter(|c| !c.is_empty()) {
                        f.folder = c.to_string();
                        f.checked_folder = "\x00".to_string();
                        need_recheck = true;
                    }
                }
                if let Some(k) = last["kind"].as_str().filter(|k| PROVIDERS.contains(k)) {
                    p.provider = k.to_string();
                    p.account = last["account"].as_str().filter(|id| p.accounts.iter().any(|a| a.0 == *id && a.1 == p.provider)).map_or_else(|| p.first_account(), str::to_string);
                    f.local = k == "local";
                    if f.wiz.is_none() { f.focus = if f.local { Field::Server } else { Field::Folder }; }
                    update_wiz_focus = f.wiz.is_some();
                }
                p.mode = if last["mode"] == json!("default") { "default" } else { "auto" };
                let again = matches!(p.provider.as_str(), "claude" | "codex") && last["kind"] == json!(p.provider);
                let chosen = |key: &str, offered: &mut Vec<String>| match last[key].as_str() {
                    Some(v) if again => {
                        if !offered.iter().any(|o| o == v) { offered.push(v.to_string()); }
                        v.to_string()
                    }
                    _ => DEFAULT.to_string(),
                };
                let [codex_models, codex_efforts] = &mut codex;
                let (of_model, of_effort) = if p.provider == "codex" { (codex_models, codex_efforts) } else { (&mut models, &mut efforts) };
                (f.model, f.effort) = (chosen("model", of_model), chosen("effort", of_effort));
            }
            (f.models, f.efforts, f.codex) = (models, efforts, codex);
            if kept.is_some() && !f.scanned && f.servers.is_empty() {
                let (local_hosts, local_host_idx) = host_choices(&p.ssh_hosts, kept.as_ref(), f.sidebar_host.as_deref());
                let initial_host = local_hosts.get(local_host_idx).and_then(|h| h.as_deref());
                if kept.as_ref().is_some_and(|k| k.ssh_host.as_deref() == initial_host) {
                    f.local_hosts = local_hosts;
                    f.local_host_idx = local_host_idx;
                    f.host_popup_sel = local_host_idx;
                    f.local_model = kept.as_ref().map_or_else(String::new, |s| s.models[0].clone());
                    f.servers = kept.iter().cloned().collect();
                    f.server = 0;
                }
            }
            f.kept = kept;
        });
        if update_wiz_focus {
            let pick = self.ui.panel.as_ref().map(|p| {
                let kind = if PROVIDERS.contains(&p.provider.as_str()) && self.wizard_tile_enabled(p, &p.provider) {
                    p.provider.as_str()
                } else {
                    PROVIDERS.iter().copied().find(|k| self.wizard_tile_enabled(p, k)).unwrap_or("local")
                };
                wizard::PICKS.iter().position(|k| *k == kind).unwrap_or(0)
            }).unwrap_or(0);
            self.with_form(|_, f| f.focus = Field::Pick(pick));
        }
        if need_recheck { self.form_check_git(); self.form_resume(); }
        self.dirty = true;
    }

    /// A click on a line of the candidates (under the rows and the line of keys, after a blank line and the heading) chooses that server (and advances to step 3 in the wizard); false when the line is none of them.
    pub(super) fn candidate_click(&mut self, line: usize) -> bool {
        let pick = self.with_form(|_, f| {
            let in_wizard = f.wiz.is_some_and(|w| w.page == 1);
            if !f.local || (f.wiz.is_some() && !in_wizard) {
                return None;
            }
            let i = line.checked_sub(f.fields().len() + 4).filter(|i| *i < f.servers.len())?;
            f.server = i;
            keep_model(f);
            Some(in_wizard)
        }).flatten();
        let Some(in_wizard) = pick else { return false };
        if in_wizard {
            self.wizard_next();
        }
        self.dirty = true;
        true
    }
}

/// The sentence for a word the host refused with.
pub(super) fn refusal(code: &str) -> String {
    match code {
        "folder_not_absolute" => "That folder is not a full path.".into(),
        "folder_missing" => "That folder does not exist.".into(),
        "folder_not_directory" => "That path is not a folder.".into(),
        "folder_unreadable" => "That folder cannot be read.".into(),
        "folder_not_answering" => super::super::files_render::SILENT.into(),
        "folder_protected" => "Lico keeps its own files there: choose another folder.".into(),
        "ssh_unreachable" => "Could not connect to that SSH host (unreachable, removed, or SSH auth failed).".into(),
        "worktree_needs_folder" => "Choose a git repository folder before asking for a worktree.".into(),
        "not_git_repo" => "That folder is not a git repository.".into(),
        "invalid_branch" => "Git refused that branch name.".into(),
        "branch_exists" => "That branch already exists in the repository: choose a new branch name.".into(),
        "worktree_failed" => "Git could not create the worktree there.".into(),
        "option_unavailable" => "The installed program does not offer that model or effort.".into(),
        "bad_request" => "The host does not understand this request: it is an older build.".into(),
        "busy" => "The host could not start it just now.".into(),
        other => local_rows::record_refusal(other).map_or_else(|| lico_gui_primitives::words::sentence(other), str::to_string),
    }
}

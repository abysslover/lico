//! The Local provider of the new-session form (M16-P07, M29-P02): host choice (this machine or SSH), server discovery (only on demand), and helpers kept out of `newsession.rs`.

use super::*;

pub(super) fn host_choices(ssh_hosts: &[String], kept: Option<&Server>) -> (Vec<Option<String>>, usize) {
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
    let idx = kept
        .and_then(|k| hosts.iter().position(|h| h.as_deref() == k.ssh_host.as_deref()))
        .unwrap_or(0);
    (hosts, idx)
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
                p.notice = format!("Could not look for servers: {}", reply["error"].as_str().unwrap_or("unknown"));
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
    } else {
        format!("Model servers on {place} (a click chooses one):")
    };
    let mut lines = vec![String::new(), head];
    lines.extend(f.servers.iter().enumerate().map(|(i, s)| format!("{} {}", if i == f.server { '>' } else { ' ' }, local_rows::line(s))));
    lines
}

/// Footer lines shown below the one-page Local LLM form.
pub(super) fn footer_lines(f: &Form) -> Vec<String> {
    let mut lines = candidate_lines(f);
    lines.extend(f.servers.get(f.server).and_then(local_rows::key_note));
    if f.servers.is_empty() && f.scan_req == 0 {
        lines.push(local_rows::empty_hint_for(f.local_host()));
    }
    lines.push("A local session asks the model server on the chosen host only; it has no access to files or a shell.".into());
    lines
}

impl App {
    /// A click on a line of the candidates (under the rows and the line of keys, after a blank line and the heading) chooses that server; false when the line is none of them.
    pub(super) fn candidate_click(&mut self, line: usize) -> bool {
        let at = self.ui.panel.as_ref().filter(|p| p.step == Step::NewSession).and_then(|p| p.form.as_ref()).filter(|f| f.local && f.wiz.map_or(true, |w| w.page == 1)).and_then(|f| line.checked_sub(f.fields().len() + 4).filter(|i| *i < f.servers.len()));
        let Some(i) = at else { return false };
        self.with_form(|_, f| {
            f.server = i;
            keep_model(f);
        });
        self.dirty = true;
        true
    }
}

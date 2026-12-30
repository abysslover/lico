//! In-window account rename, session rebind, and permission-mode toggle (`M03-P01`).

use serde_json::json;

use super::super::{clean, App};
use super::confirm::{Act, Ask};
use super::{Panel, Step, PROVIDER_LINES};

impl App {
    pub(crate) fn acct_display(&self, a: &(String, String, String, bool)) -> String {
        self.ui.ssh_hosts.get(&a.0).map_or_else(|| a.2.clone(), |h| format!("{} [ssh: {h}]", a.2))
    }

    pub(crate) fn account_name(&self, p: &Panel) -> String {
        p.accounts
            .iter()
            .find(|a| a.0 == p.account)
            .map_or_else(|| self.label_of(&p.account), |a| format!("{} / {}", a.1, self.acct_display(a)))
    }

    pub(super) fn load_ssh_hosts(&mut self) {
        let hosts: Vec<String> = if self.socket.is_empty() {
            Vec::new()
        } else {
            let reply = self.host_call_within(json!({"op": "ssh.hosts"}), 2);
            reply["hosts"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|h| h["host"].as_str().map(clean))
                .filter(|s| !s.is_empty())
                .collect()
        };
        if let Some(p) = self.ui.panel.as_mut() {
            p.ssh_hosts = hosts;
        }
    }

    pub(crate) fn cycle_label_host(&mut self, by: isize) {
        let Some(p) = self.ui.panel.as_mut() else { return };
        if p.ssh_hosts.is_empty() || p.provider == "agy" {
            p.new_ssh_host = None; // the program of agy runs on this machine only
            return;
        }
        let mut choices: Vec<Option<String>> = vec![None];
        choices.extend(p.ssh_hosts.iter().cloned().map(Some));
        let cur = choices.iter().position(|c| *c == p.new_ssh_host).unwrap_or(0) as isize;
        let idx = (cur + by).rem_euclid(choices.len() as isize) as usize;
        p.new_ssh_host = choices[idx].clone();
        self.dirty = true;
    }

    pub(crate) fn open_add_account_from_accounts(&mut self) {
        self.load_ssh_hosts();
        let _ = self.ed.take();
        self.preedit.clear();
        self.clear_provider_install_offer();
        self.agy_look(); // is there an `agy` on this machine: the picture of it is grey when there is none
        let chosen = self.ui.panel.as_ref().map(|p| {
            let cur = p.provider.as_str();
            if matches!(cur, "claude" | "agy" | "codex") && self.provider_is_installed_with_panel(p, cur) {
                cur.to_string()
            } else {
                ["claude", "codex", "agy"].into_iter().find(|k| self.provider_is_installed_with_panel(p, k)).unwrap_or("claude").to_string()
            }
        });
        if let (Some(p), Some(prov)) = (self.ui.panel.as_mut(), chosen) {
            p.provider = prov;
            p.new_ssh_host = None;
            p.step = Step::Label;
            p.notice.clear();
        }
        if let Some(prov) = self.ui.panel.as_ref().map(|p| p.provider.clone()) {
            if !self.provider_is_installed(&prov) {
                self.offer_provider_install(&prov);
            }
        }
        self.dirty = true;
    }

    pub(crate) fn accounts_or_label_click(&mut self, line: usize) -> bool {
        let Some(p) = self.ui.panel.as_ref() else { return false };
        match p.step {
            Step::Label => {
                if p.form.is_none() {
                    // the blank lines under the three pictures are no click; then the line of the provider, then the line of the host (none for the program of agy, which runs here only)
                    if line == PROVIDER_LINES {
                        self.cycle_label_provider(1);
                        return true;
                    }
                    if line == PROVIDER_LINES + 1 && p.provider != "agy" {
                        self.cycle_label_host(1);
                        return true;
                    }
                    return false;
                } else if line == 0 {
                    self.cycle_label_host(1);
                    return true;
                }
                false
            }
            Step::Accounts => {
                let n = p.accounts.len();
                if line < n && line < 9 {
                    let ch = char::from_digit((line + 1) as u32, 10).unwrap_or(' ');
                    self.panel_choice(Step::Accounts, ch);
                    return true;
                }
                let add_row = if n == 0 { 2 } else { n + 1 };
                if line == add_row {
                    self.open_add_account_from_accounts();
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    /// Start renaming the currently selected account inside `Step::Actions`.
    pub(super) fn account_rename_start(&mut self) {
        let current = self
            .ui
            .panel
            .as_ref()
            .and_then(|p| p.accounts.iter().find(|a| a.0 == p.account).map(|a| a.2.clone()))
            .unwrap_or_default();
        let _ = self.ed.take();
        self.preedit.clear();
        self.ed.put(&current);
        if let Some(p) = self.ui.panel.as_mut() {
            p.step = Step::AccountRename;
            p.notice.clear();
        }
    }

    /// Submit a new account label on `Enter` in `Step::AccountRename`.
    pub(super) fn account_rename_submit(&mut self, text: &str) {
        let account = self.ui.panel.as_ref().map(|p| p.account.clone()).unwrap_or_default();
        if !lico_host::wire::valid_label(&json!(text)) {
            self.ed.put(text);
            if let Some(p) = self.ui.panel.as_mut() {
                p.notice = "Not renamed: a label has 1 to 40 visible characters and no line break.".into();
            }
            return;
        }
        let reply = self.host_call(json!({"op": "account.rename", "account": account, "label": text}));
        if reply["ok"] == json!(1) {
            self.ui.labels.insert(account, clean(text));
            self.load_accounts();
            self.send("{\"op\":\"account.list\"}");
            self.refresh_list();
            if let Some(p) = self.ui.panel.as_mut() {
                p.step = Step::Actions;
                p.last_error.clear();
                p.notice = "Renamed.".into();
            }
        } else {
            self.ed.put(text);
            let err = reply["error"].as_str().unwrap_or("unknown").to_string();
            if let Some(p) = self.ui.panel.as_mut() {
                p.last_error = err.clone();
                p.notice = format!("Could not rename the account: {}.", lico_gui_primitives::words::clause(&err));
            }
        }
    }

    /// Why the open session cannot be rebound to another account right now (`None`: it can).
    pub(crate) fn rebind_reason(&self) -> Option<&'static str> {
        match self.selected_row() {
            None => Some("no session is open"),
            Some(r) if r.provider.is_empty() => Some("not a provider session"),
            Some(r) if r.provider == "local" => Some("a local session has no account"),
            Some(r) if r.provider == "agy" => Some("an agy session keeps the account it started with"),
            Some(r) if r.state == "running" => Some("close the session first"),
            Some(r) if r.state != "disconnected" => Some("the session has ended"),
            Some(_) => None,
        }
    }

    /// Open `Step::Rebind` for the open disconnected session (`Session > Rebind account...` / `Ctrl+Shift+B`).
    pub(crate) fn open_rebind(&mut self) {
        if let Some(reason) = self.rebind_reason() {
            self.ui.flash = Some(format!("Rebind account: {reason}"));
            self.dirty = true;
            return;
        }
        let Some(row) = self.selected_row() else { return };
        let (session, generation, provider, current_account, title) = (
            row.session.clone(),
            row.generation,
            row.provider.clone(),
            row.account.clone(),
            row.title(40).trim_end().to_string(),
        );
        self.panel_open(Step::Rebind);
        self.load_accounts();
        if let Some(p) = self.ui.panel.as_mut() {
            p.accounts.retain(|a| a.1 == provider);
            p.provider = provider;
            p.account = current_account;
            p.ask = Some(Ask {
                act: Act::Rename,
                session,
                generation,
                title,
                working: false,
                cwd: String::new(),
                worktree_branch: String::new(),
                worktree_repo: String::new(),
                worktree_exists: false,
                dirty_confirm: false,
                detail: String::new(),
            });
        }
    }

    pub(super) fn rebind_view(&self, p: &Panel) -> (String, Vec<String>) {
        let mut lines = Vec::new();
        let label = p.ask.as_ref().map_or("session", |a| a.title.as_str());
        lines.push(format!("Choose a {} account for '{label}' (starts a fresh provider thread):", p.provider));
        if p.accounts.is_empty() {
            lines.push(format!("No {} account exists yet (the person icon in the toolbar, or Ctrl+A, adds one).", p.provider));
        } else {
            for (i, a) in p.accounts.iter().enumerate().take(9) {
                let def = if a.3 { "  (default)" } else { "" };
                let cur = if a.0 == p.account { "  (current)" } else { "" };
                lines.push(format!("{}  {} / {}{def}{cur}", i + 1, a.1, self.acct_display(a)));
            }
        }
        ("Rebind session to account".into(), lines)
    }

    pub(super) fn rebind_choice(&mut self, key: char) {
        let Some((session, generation, target)) = self.ui.panel.as_ref().and_then(|p| {
            let ask = p.ask.as_ref()?;
            let idx = key.to_digit(10)?.checked_sub(1)? as usize;
            let acc = p.accounts.get(idx)?;
            Some((ask.session.clone(), ask.generation, acc.0.clone()))
        }) else {
            return;
        };
        let reply = self.host_call(json!({"op": "session.rebind", "session": session, "generation": generation, "account": target}));
        if reply["ok"] == json!(1) {
            if let Some(g) = reply["generation"].as_i64() {
                self.generation = g;
            }
            self.panel_close();
            self.send("{\"op\":\"status\"}");
            self.send("{\"op\":\"account.list\"}");
            self.ui.flash = Some("Account changed; session resumed.".into());
        } else {
            let err = reply["error"].as_str().unwrap_or("unknown").to_string();
            if let Some(p) = self.ui.panel.as_mut() {
                p.last_error = err.clone();
                p.notice = match err.as_str() {
                    "busy" | "no_conversation_yet" => "Not rebound: this session has no conversation to move yet, or is still running.".into(),
                    "stale_generation" => "Not rebound: the session changed since this panel opened; reopen it and try again.".into(),
                    other => format!("Not rebound: {}.", lico_gui_primitives::words::clause(other)),
                };
            }
        }
    }

    /// Why the open session's permission mode cannot be switched right now (`None`: it can).
    pub(crate) fn mode_reason(&self) -> Option<&'static str> {
        match self.selected_row() {
            None => Some("no session is open"),
            Some(r) if r.provider.is_empty() => Some("not a provider session"),
            Some(r) if r.provider == "local" => Some("a local session has no permission mode"),
            Some(r) if r.state == "exited" => Some("the session has ended"),
            Some(r) if r.holds_a_turn() => Some("a turn is open"),
            Some(_) => None,
        }
    }

    /// Toggle the open session's permission mode (`"auto"` <-> `"default"`, `Ctrl+Shift+M` / `Session` menu).
    pub(crate) fn toggle_session_mode(&mut self) {
        if let Some(reason) = self.mode_reason() {
            self.ui.flash = Some(format!("Permission mode: {reason}"));
            self.dirty = true;
            return;
        }
        let Some((session, generation, next)) = self.selected_row().map(|r| {
            let next = if r.mode == "default" { "auto" } else { "default" };
            (r.session.clone(), r.generation, next)
        }) else {
            return;
        };
        let reply = self.host_call(json!({"op": "session.mode", "session": session, "generation": generation, "mode": next}));
        if reply["ok"] == json!(1) {
            let out_gen = reply["generation"].as_i64().unwrap_or(generation);
            self.generation = out_gen;
            if let Some(row) = self.ui.rows.iter_mut().find(|r| r.session == session) {
                row.mode = next.to_string();
                row.generation = out_gen;
            }
            self.send("{\"op\":\"status\"}");
            self.ui.flash = Some(if next == "auto" {
                "Permission mode: auto (permissions skipped).".into()
            } else {
                "Permission mode: asks for approval.".into()
            });
        } else {
            let err = reply["error"].as_str().unwrap_or("unknown");
            self.ui.flash = Some(format!("Permission mode not changed: {}.", lico_gui_primitives::words::clause(err)));
        }
        self.dirty = true;
    }
    /// The login address, on the person's request only: onto the clipboard, or to the browser.
    pub(crate) fn login_address(&mut self, copy: bool) {
        let Some(url) = self.ui.panel.as_ref().and_then(|p| p.login["url"].as_str().map(str::to_string)) else { return };
        if copy {
            self.copy_text(url);
        } else {
            #[cfg(windows)]
            let started = lico_os::sys::open_url(&url).is_ok();
            #[cfg(not(windows))]
            let started = match std::process::Command::new("xdg-open").arg(&url).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn() {
                Ok(mut child) => {
                    std::thread::spawn(move || { let _ = child.wait(); });
                    true
                }
                Err(_) => false,
            };
            if let (false, Some(p)) = (started, self.ui.panel.as_mut()) {
                p.notice = if cfg!(windows) {
                    "Could not open the browser: copy the address (Ctrl+C) and open it yourself."
                } else {
                    "xdg-open is not available: copy the address (Ctrl+C) and open it yourself."
                }
                .into();
            }
        }
    }
}

#[cfg(test)]
mod local_tests {
    use super::super::super::scroll_oracle::app;
    use crate::gui::ui::Row;

    #[test]
    fn a_local_session_has_no_account_to_change_and_no_permission_mode_to_switch_and_says_so() {
        let mut a = app(1.0, false);
        a.session = "s".into();
        a.ui.rows = vec![Row { session: "s".into(), provider: "local".into(), state: "disconnected".into(), ..Default::default() }];
        assert_eq!(a.rebind_reason(), Some("a local session has no account"));
        assert_eq!(a.mode_reason(), Some("a local session has no permission mode"));
        a.ui.rows[0].provider = "agy".into();
        assert_eq!(a.rebind_reason(), Some("an agy session keeps the account it started with"), "its account is the home it runs in: no switch");
        assert_eq!(a.mode_reason(), None, "but its permission mode is the person's to switch");
        a.ui.rows[0].provider = "claude".into();
        assert_eq!(a.rebind_reason(), None);
    }
}

//! On-demand provider auto-installer UI (`M34-P09`): offers installation only when the user tries to add/sign in an account or start a session for a provider (`claude`, `codex`, `agy`) that is not
//! installed on this machine. Never auto-installs at startup and never offers to reinstall an already-installed provider. Communicates with hostd via `provider.install`, `provider.install.status`,
//! and `provider.install.cancel` and tracks live availability from `status.providers_installed` so providers become usable immediately without restarting Lico.

use cosmic_text::{Color, SwashCache};
use serde_json::{json, Value};
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

use super::controls;
use super::jobs::AsyncJob;
use super::panel::{Panel, Step};
use super::ui::icons::{self, Icon};
use super::{App, BACKGROUND};

const BTN_FILL: u32 = 0xFF23_2E3E;
const BTN_LIT: u32 = 0xFF2C_4A78;
const BTN_PRIMARY: u32 = 0xFF28_503E;
const BTN_PRIMARY_LIT: u32 = 0xFF34_6A52;
const BTN_DANGER: u32 = 0xFF56_2A2A;
const BTN_DANGER_LIT: u32 = 0xFF72_3838;
const INK: u32 = 0xFFE6_EDF3;

/// Visual stage of the in-window provider installer screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage { Prompt, Installing, Cancelled, Failed, Done }

impl Stage {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Stage::Prompt => "prompt",
            Stage::Installing => "installing",
            Stage::Cancelled => "cancelled",
            Stage::Failed => "failed",
            Stage::Done => "done",
        }
    }
}

/// Where the user came from so Back and post-install Continue return or proceed seamlessly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ReturnTo {
    Accounts,
    AddAccount { from_form: bool, label: String },
    AccountLogin { account: String, method: String },
    NewSession { wizard_home: bool, bot_dir: Option<String>, one_page: bool },
}

/// Active state of `Step::ProviderInstall`.
#[derive(Clone, Debug)]
pub(crate) struct Session {
    pub(crate) provider: String,
    pub(crate) stage: Stage,
    pub(crate) host_state: String,
    pub(crate) url: String,
    pub(crate) target_dir: String,
    pub(crate) stage_label: String,
    pub(crate) detail: String,
    pub(crate) manual_cmd: String,
    pub(crate) installed_path: Option<String>,
    pub(crate) cancelling: bool,
    pub(crate) return_to: ReturnTo,
}

/// Interactive button on `Step::ProviderInstall`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InstallBtn { Install, Cancel, CopyCmd, Retry, Continue, Back }

impl InstallBtn {
    fn meta(self) -> (&'static str, &'static str, Icon) {
        match self {
            InstallBtn::Install => ("[ Install ]", "Install", Icon::Forward),
            InstallBtn::Cancel => ("[ Cancel ]", "Cancel", Icon::Cross),
            InstallBtn::CopyCmd => ("[ Copy command ]", "Copy command", Icon::Copy),
            InstallBtn::Retry => ("[ Try again ]", "Try again", Icon::Reload),
            InstallBtn::Continue => ("[ Continue ]", "Continue", Icon::Check),
            InstallBtn::Back => ("[ Back ]", "Back", Icon::Back),
        }
    }
}

/// Persistent GUI-side provider install tracking on `UiState`.
#[derive(Default)]
pub struct State {
    /// Host-reported local installation status for `[claude, codex, agy]`. `None` until host reports.
    pub(crate) installed: [Option<bool>; 3],
    /// Uninstalled provider currently offered via an inline `[ Install <Provider> ]` button on `Step::Label` / `Step::NewSession`.
    pub(crate) offered: Option<String>,
    /// Active installer screen state while `Step::ProviderInstall` is open.
    pub(crate) active: Option<Session>,
    /// Non-zero while an asynchronous `provider.install.status` poll is in flight.
    pub(crate) poll_req: u64,
}

impl State {
    pub(crate) fn known(&self, provider: &str) -> Option<bool> {
        provider_index(provider).and_then(|i| self.installed[i])
    }

    pub(crate) fn set_installed(&mut self, provider: &str, installed: bool) -> bool {
        let Some(i) = provider_index(provider) else { return false };
        let changed = self.installed[i] != Some(installed);
        self.installed[i] = Some(installed);
        if installed && self.offered.as_deref() == Some(provider) {
            self.offered = None;
        }
        changed
    }
}

pub(crate) fn provider_index(provider: &str) -> Option<usize> {
    match provider { "claude" => Some(0), "codex" => Some(1), "agy" => Some(2), _ => None }
}

pub(crate) fn provider_word(provider: &str) -> &'static str {
    match provider { "claude" => "Claude", "codex" => "Codex", "agy" => "agy", _ => "Provider" }
}

/// Official HTTPS installer URL and manual install command fallback for the current OS.
pub(crate) fn official_spec(provider: &str) -> (&'static str, &'static str, &'static str) {
    #[cfg(windows)]
    match provider {
        "claude" => ("Claude", "https://claude.ai/install.ps1", "irm https://claude.ai/install.ps1 | iex"),
        "codex" => ("Codex", "https://chatgpt.com/codex/install.ps1", "irm https://chatgpt.com/codex/install.ps1 | iex"),
        "agy" => ("agy", "https://antigravity.google/cli/install.ps1", "irm https://antigravity.google/cli/install.ps1 | iex"),
        _ => ("Provider", "", ""),
    }
    #[cfg(not(windows))]
    match provider {
        "claude" => ("Claude", "https://claude.ai/install.sh", "curl -fsSL https://claude.ai/install.sh | bash"),
        "codex" => ("Codex", "https://chatgpt.com/codex/install.sh", "curl -fsSL https://chatgpt.com/codex/install.sh | CODEX_NON_INTERACTIVE=1 sh"),
        "agy" => ("agy", "https://antigravity.google/cli/install.sh", "curl -fsSL https://antigravity.google/cli/install.sh | bash"),
        _ => ("Provider", "", ""),
    }
}

fn stage_display(host_state: &str, stage: &str, cancelling: bool) -> String {
    if cancelling {
        return "Cancelling installation...".into();
    }
    let key = if stage.trim().is_empty() { host_state } else { stage.trim() };
    match key {
        "downloading" => "Downloading official installer...".into(),
        "running" => "Running official installer...".into(),
        "starting" | "idle" | "" => "Starting official installer...".into(),
        other => other.to_string(),
    }
}

impl App {
    /// Reads `providers_installed` from a host `status` reply and updates availability immediately without restarting Lico.
    pub(crate) fn sync_providers_installed(&mut self, value: &Value) {
        let Some(map) = value.get("providers_installed").and_then(Value::as_object) else { return };
        let mut changed = false;
        for provider in ["claude", "codex", "agy"] {
            if let Some(flag) = map.get(provider).and_then(Value::as_bool) {
                changed |= self.ui.provider_install.set_installed(provider, flag);
            }
        }
        if let Some(agy_flag) = map.get("agy").and_then(Value::as_bool) {
            if let Some(p) = self.ui.panel.as_mut().filter(|p| p.agy != agy_flag) {
                p.agy = agy_flag;
                changed = true;
            }
        }
        if changed {
            self.dirty = true;
        }
    }

    /// True if `provider` is installed on this machine (or unknown for `claude`/`codex` before host reports).
    pub(crate) fn provider_is_installed_with_panel(&self, p: &Panel, provider: &str) -> bool {
        match provider {
            "agy" => self.ui.provider_install.known("agy").unwrap_or(p.agy),
            "claude" | "codex" => self.ui.provider_install.known(provider).unwrap_or(true),
            _ => true,
        }
    }

    pub(crate) fn provider_is_installed(&self, provider: &str) -> bool {
        match provider {
            "agy" => self.ui.provider_install.known("agy").unwrap_or_else(|| self.ui.panel.as_ref().is_some_and(|p| p.agy)),
            "claude" | "codex" => self.ui.provider_install.known(provider).unwrap_or(true),
            _ => true,
        }
    }

    /// Whether a provider tile on `Step::Label` can be picked directly (SSH targets do not need local install).
    pub(crate) fn provider_enabled_for_account(&self, p: &Panel, provider: &str) -> bool {
        match provider {
            "agy" => self.provider_is_installed_with_panel(p, "agy"),
            "claude" | "codex" => p.new_ssh_host.is_some() || self.provider_is_installed_with_panel(p, provider),
            _ => true,
        }
    }

    /// Currently offered uninstalled provider for inline install button on `Step::Label` / `Step::NewSession`. Never returns an installed provider.
    pub(crate) fn offered_install_for_panel(&self, p: &Panel) -> Option<&str> {
        let prov = self.ui.provider_install.offered.as_deref()?;
        (provider_index(prov).is_some() && !self.provider_is_installed_with_panel(p, prov)).then_some(prov)
    }

    pub(crate) fn offer_provider_install(&mut self, provider: &str) {
        self.ui.provider_install.offered = (provider_index(provider).is_some() && !self.provider_is_installed(provider)).then(|| provider.to_string());
    }

    pub(crate) fn clear_provider_install_offer(&mut self) {
        self.ui.provider_install.offered = None;
    }

    pub(crate) fn provider_install_offer_lines(&self, p: &Panel) -> Vec<String> {
        self.offered_install_for_panel(p).map_or_else(Vec::new, |prov| vec![String::new(), format!("[ Install {} ]", provider_word(prov))])
    }

    pub(crate) fn provider_install_on_panel_close(&mut self) {
        (self.ui.provider_install.offered, self.ui.provider_install.active, self.ui.provider_install.poll_req) = (None, None, 0);
    }

    /// Opens the on-demand installer screen for an uninstalled provider. Never opens for an already-installed provider.
    pub(crate) fn open_provider_install(&mut self, provider: &str, return_to: ReturnTo) -> bool {
        if provider_index(provider).is_none() || self.provider_is_installed(provider) {
            return false;
        }
        let (_, url, manual_cmd) = official_spec(provider);
        self.panel_open(Step::ProviderInstall);
        self.ui.provider_install.active = Some(Session {
            provider: provider.to_string(), stage: Stage::Prompt, host_state: "idle".into(),
            url: url.into(), target_dir: String::new(), stage_label: String::new(), detail: String::new(),
            manual_cmd: manual_cmd.into(), installed_path: None, cancelling: false, return_to,
        });
        if !self.socket.is_empty() {
            let p_clone = provider.to_string();
            let req_id = self.spawn_host_call(json!({"op": "provider.install.status", "provider": provider}), 5, move |req_id| AsyncJob::ProviderInstallStatus { req_id, provider: p_clone });
            if self.ui.proxy.is_some() {
                self.ui.provider_install.poll_req = req_id;
            }
        }
        self.dirty = true;
        true
    }

    pub(crate) fn provider_install_guard_label(&mut self, provider: &str, ssh_host: Option<&str>, label: &str) -> bool {
        if ssh_host.is_some() || self.provider_is_installed(provider) {
            return false;
        }
        let from_form = self.ui.panel.as_ref().is_some_and(|p| p.form.is_some());
        self.open_provider_install(provider, ReturnTo::AddAccount { from_form, label: label.to_string() })
    }

    pub(crate) fn provider_install_guard_login(&mut self, account: &str, method: &str) -> bool {
        if account.is_empty() || self.ui.ssh_hosts.contains_key(account) {
            return false;
        }
        let provider = self.ui.panel.as_ref().and_then(|p| p.accounts.iter().find(|a| a.0 == account).map(|a| a.1.clone()).or_else(|| (!p.provider.is_empty()).then(|| p.provider.clone()))).unwrap_or_default();
        if provider_index(&provider).is_none() || self.provider_is_installed(&provider) {
            return false;
        }
        self.open_provider_install(&provider, ReturnTo::AccountLogin { account: account.to_string(), method: method.to_string() })
    }

    pub(crate) fn provider_install_guard_session(&mut self, request: &Value) -> bool {
        let kind = request["kind"].as_str().unwrap_or("");
        if request.get("ssh_host").is_some() || provider_index(kind).is_none() || self.provider_is_installed(kind) {
            return false;
        }
        if request["account"].as_str().is_some_and(|a| !a.is_empty() && self.ui.ssh_hosts.contains_key(a)) {
            return false;
        }
        let (wizard_home, bot_dir, one_page) = self.ui.panel.as_ref().and_then(|p| p.form.as_ref()).map_or((false, None, true), |f| (f.wiz.is_some_and(|w| w.home), f.bot_dir.clone(), f.wiz.is_none()));
        self.open_provider_install(kind, ReturnTo::NewSession { wizard_home, bot_dir, one_page })
    }

    /// Starts the official installer via `provider.install`. Never reinstalls an already-installed provider.
    pub(crate) fn provider_install_start(&mut self) {
        let Some(provider) = self.ui.provider_install.active.as_ref().map(|s| s.provider.clone()) else { return };
        if self.provider_is_installed(&provider) {
            self.mark_install_done(&provider, None, Some(format!("{} is already installed.", provider_word(&provider))));
            return;
        }
        if let Some(s) = self.ui.provider_install.active.as_mut() {
            if matches!(s.stage, Stage::Installing | Stage::Done) { return; }
            (s.stage, s.host_state, s.cancelling) = (Stage::Installing, "starting".into(), false);
            s.stage_label.clear();
            s.detail.clear();
        }
        if let Some(p) = self.ui.panel.as_mut() { p.notice.clear(); }
        self.dirty = true;
        if !self.socket.is_empty() {
            let p_clone = provider.clone();
            let _ = self.spawn_host_call(json!({"op": "provider.install", "provider": provider}), 15, move |_| AsyncJob::ProviderInstallStart { provider: p_clone });
        }
    }

    /// Cancels an active installation via `provider.install.cancel`.
    pub(crate) fn provider_install_cancel(&mut self) {
        let Some(provider) = self.ui.provider_install.active.as_ref().filter(|s| s.stage == Stage::Installing && !s.cancelling).map(|s| s.provider.clone()) else { return };
        if let Some(s) = self.ui.provider_install.active.as_mut() { s.cancelling = true; }
        self.dirty = true;
        if !self.socket.is_empty() {
            let p_clone = provider.clone();
            let _ = self.spawn_host_call(json!({"op": "provider.install.cancel", "provider": provider}), 10, move |_| AsyncJob::ProviderInstallCancel { provider: p_clone });
        }
    }

    /// Polls `provider.install.status` once per second while an installation is active.
    pub(crate) fn provider_install_tick(&mut self) {
        if self.ui.provider_install.poll_req != 0 || self.socket.is_empty() { return; }
        let on_screen = self.ui.panel.as_ref().is_some_and(|p| p.step == Step::ProviderInstall);
        let Some(provider) = self.ui.provider_install.active.as_ref().filter(|s| on_screen && s.stage == Stage::Installing).map(|s| s.provider.clone()) else { return };
        let p_clone = provider.clone();
        let req_id = self.spawn_host_call(json!({"op": "provider.install.status", "provider": provider}), 5, move |req_id| AsyncJob::ProviderInstallStatus { req_id, provider: p_clone });
        if self.ui.proxy.is_some() { self.ui.provider_install.poll_req = req_id; }
    }

    pub(crate) fn on_provider_install_async(&mut self, job: AsyncJob, reply: Value) {
        match job {
            AsyncJob::ProviderInstallStart { provider } => self.apply_install_start(&provider, &reply),
            AsyncJob::ProviderInstallStatus { req_id, provider } => {
                if self.ui.provider_install.poll_req == req_id { self.ui.provider_install.poll_req = 0; }
                self.apply_install_status(&provider, &reply);
            }
            AsyncJob::ProviderInstallCancel { provider } => self.apply_install_cancel(&provider, &reply),
            _ => {}
        }
    }

    fn update_session_fields(s: &mut Session, reply: &Value) {
        if let Some(v) = reply["url"].as_str().filter(|v| !v.is_empty()) { s.url = v.into(); }
        if let Some(v) = reply["target_dir"].as_str().filter(|v| !v.is_empty()) { s.target_dir = v.into(); }
        if let Some(v) = reply["manual_cmd"].as_str().filter(|v| !v.is_empty()) { s.manual_cmd = v.into(); }
        if let Some(v) = reply["stage"].as_str() { s.stage_label = v.into(); }
        if let Some(v) = reply["detail"].as_str() { s.detail = v.into(); }
        if let Some(v) = reply["installed_path"].as_str().filter(|v| !v.is_empty()) { s.installed_path = Some(v.into()); }
    }

    fn mark_install_done(&mut self, provider: &str, path: Option<String>, notice: Option<String>) {
        self.ui.provider_install.set_installed(provider, true);
        if let Some(s) = self.ui.provider_install.active.as_mut().filter(|s| s.provider == provider) {
            (s.stage, s.host_state, s.cancelling) = (Stage::Done, "done".into(), false);
            if let Some(p) = path { s.installed_path = Some(p); }
        }
        if let Some(p) = self.ui.panel.as_mut() {
            if provider == "agy" { p.agy = true; }
            if let Some(n) = notice { p.notice = n; }
        }
        self.send("{\"op\":\"status\"}");
        self.send("{\"op\":\"account.list\"}");
        self.dirty = true;
    }

    pub(crate) fn apply_install_start(&mut self, provider: &str, reply: &Value) {
        if let Some(flag) = reply["installed"].as_bool() { self.ui.provider_install.set_installed(provider, flag); }
        if !self.ui.provider_install.active.as_ref().is_some_and(|s| s.provider == provider) { return; }
        if reply["ok"] != json!(1) {
            let reason = lico_gui_primitives::words::clause(reply["error"].as_str().unwrap_or("unknown"));
            if let Some(s) = self.ui.provider_install.active.as_mut() {
                Self::update_session_fields(s, reply);
                (s.stage, s.host_state, s.cancelling) = (Stage::Failed, "failed".into(), false);
                if s.detail.is_empty() { s.detail = reason.clone(); }
            }
            if let Some(p) = self.ui.panel.as_mut() { p.notice = format!("Could not start installation: {reason}."); }
            self.dirty = true;
            return;
        }
        if let Some(s) = self.ui.provider_install.active.as_mut() { Self::update_session_fields(s, reply); }
        if reply["status"] == json!("already_installed") || reply["installed"] == json!(true) {
            let path = reply["installed_path"].as_str().filter(|p| !p.is_empty()).map(str::to_string);
            self.mark_install_done(provider, path, Some(format!("{} is already installed.", provider_word(provider))));
            return;
        }
        if let Some(s) = self.ui.provider_install.active.as_mut() { (s.stage, s.host_state) = (Stage::Installing, "downloading".into()); }
        self.dirty = true;
    }

    pub(crate) fn apply_install_status(&mut self, provider: &str, reply: &Value) {
        if reply["ok"] != json!(1) { return; }
        if let Some(flag) = reply["installed"].as_bool() { self.ui.provider_install.set_installed(provider, flag); }
        if !self.ui.provider_install.active.as_ref().is_some_and(|s| s.provider == provider) { return; }
        let state = reply["state"].as_str().unwrap_or("idle");
        let path = reply["installed_path"].as_str().filter(|p| !p.is_empty()).map(str::to_string);
        if let Some(s) = self.ui.provider_install.active.as_mut() {
            Self::update_session_fields(s, reply);
            s.host_state = state.into();
        }
        if state == "done" || reply["installed"] == json!(true) {
            self.mark_install_done(provider, path, None);
            return;
        }
        if let Some(s) = self.ui.provider_install.active.as_mut() {
            match state {
                "downloading" | "running" => s.stage = Stage::Installing,
                "cancelled" => (s.stage, s.cancelling) = (Stage::Cancelled, false),
                "failed" => (s.stage, s.cancelling) = (Stage::Failed, false),
                _ => {}
            }
        }
        self.dirty = true;
    }

    pub(crate) fn apply_install_cancel(&mut self, provider: &str, reply: &Value) {
        if let Some(flag) = reply["installed"].as_bool() { self.ui.provider_install.set_installed(provider, flag); }
        if !self.ui.provider_install.active.as_ref().is_some_and(|s| s.provider == provider) { return; }
        if reply["ok"] != json!(1) {
            let reason = lico_gui_primitives::words::clause(reply["error"].as_str().unwrap_or("unknown"));
            if let Some(s) = self.ui.provider_install.active.as_mut() { s.cancelling = false; }
            if let Some(p) = self.ui.panel.as_mut() { p.notice = format!("Could not cancel installation: {reason}."); }
            self.dirty = true;
            return;
        }
        let state = reply["state"].as_str().unwrap_or("cancelled");
        let path = reply["installed_path"].as_str().filter(|p| !p.is_empty()).map(str::to_string);
        if let Some(s) = self.ui.provider_install.active.as_mut() {
            Self::update_session_fields(s, reply);
            (s.host_state, s.cancelling) = (state.into(), false);
        }
        match state {
            "done" => self.mark_install_done(provider, path, None),
            "failed" => { if let Some(s) = self.ui.provider_install.active.as_mut() { s.stage = Stage::Failed; } self.dirty = true; }
            _ => { if let Some(s) = self.ui.provider_install.active.as_mut() { s.stage = Stage::Cancelled; } self.dirty = true; }
        }
    }

    fn provider_install_layout(&self) -> (String, Vec<String>, Vec<(usize, InstallBtn)>, Option<usize>) {
        let Some(s) = self.ui.provider_install.active.as_ref() else { return ("Install".into(), Vec::new(), Vec::new(), None); };
        let word = provider_word(&s.provider);
        let (mut lines, mut btns, mut verbatim_cmd_line) = (Vec::new(), Vec::new(), None);
        let mut push_btn = |lines: &mut Vec<String>, btn: InstallBtn| {
            btns.push((lines.len(), btn));
            lines.push(btn.meta().0.into());
        };
        let title = match s.stage {
            Stage::Prompt => {
                lines.push(format!("{word} is not installed on this machine."));
                lines.push(format!("Official installer: {}", s.url));
                if !s.target_dir.is_empty() { lines.push(format!("Target directory: {}", s.target_dir)); }
                lines.push("Runs in user space without administrator privileges.".into());
                lines.push(String::new());
                push_btn(&mut lines, InstallBtn::Install);
                push_btn(&mut lines, InstallBtn::Back);
                format!("Install {word}")
            }
            Stage::Installing => {
                lines.push(format!("Provider: {word}"));
                lines.push(format!("Downloading from: {}", s.url));
                lines.push(format!("Progress: {}", stage_display(&s.host_state, &s.stage_label, s.cancelling)));
                if !s.detail.is_empty() { lines.push(format!("Detail: {}", s.detail)); }
                lines.push(String::new());
                push_btn(&mut lines, InstallBtn::Cancel);
                format!("Installing {word}")
            }
            Stage::Cancelled => {
                lines.push(format!("Installation of {word} was cancelled."));
                lines.push(format!("Official installer: {}", s.url));
                lines.push(String::new());
                push_btn(&mut lines, InstallBtn::Install);
                push_btn(&mut lines, InstallBtn::Back);
                format!("Install {word}")
            }
            Stage::Failed => {
                lines.push(format!("Could not install {word}."));
                lines.push(format!("Reason: {}", if s.detail.is_empty() { "no reason was given" } else { s.detail.as_str() }));
                lines.push(format!("Official installer: {}", s.url));
                lines.push("Manual install command:".into());
                verbatim_cmd_line = Some(lines.len());
                lines.push(s.manual_cmd.clone());
                lines.push(String::new());
                push_btn(&mut lines, InstallBtn::CopyCmd);
                push_btn(&mut lines, InstallBtn::Retry);
                push_btn(&mut lines, InstallBtn::Back);
                format!("Install {word}")
            }
            Stage::Done => {
                lines.push(format!("{word} is installed and ready."));
                if let Some(path) = s.installed_path.as_deref().filter(|p| !p.is_empty()) { lines.push(format!("Installed at: {path}")); }
                lines.push(String::new());
                push_btn(&mut lines, InstallBtn::Continue);
                push_btn(&mut lines, InstallBtn::Back);
                format!("Install {word}")
            }
        };
        (title, lines, btns, verbatim_cmd_line)
    }

    pub(crate) fn provider_install_view(&self) -> (String, Vec<String>) {
        let (title, lines, _, _) = self.provider_install_layout();
        (title, lines)
    }

    /// True when `line` of `Step::ProviderInstall` is the raw manual install command (never translated).
    pub(crate) fn provider_install_verbatim_line(&self, line: usize) -> bool {
        self.ui.panel.as_ref().is_some_and(|p| p.step == Step::ProviderInstall) && self.provider_install_layout().3 == Some(line)
    }

    pub(crate) fn provider_install_copy_cmd(&mut self) {
        let Some(cmd) = self.ui.provider_install.active.as_ref().map(|s| s.manual_cmd.clone()).filter(|c| !c.is_empty()) else { return };
        self.copy_text(cmd);
        if let Some(p) = self.ui.panel.as_mut() { p.notice = "Manual install command copied.".into(); }
        self.dirty = true;
    }

    /// Proceeds directly into account creation, login, or new session after installation succeeds.
    pub(crate) fn provider_install_continue(&mut self) {
        let Some(s) = self.ui.provider_install.active.clone().filter(|s| s.stage == Stage::Done) else { return };
        let provider = s.provider.clone();
        match s.return_to {
            ReturnTo::Accounts => self.panel_open(Step::Accounts),
            ReturnTo::AddAccount { from_form: false, label } => {
                self.panel_open(Step::Accounts);
                self.open_add_account_from_accounts();
                if let Some(p) = self.ui.panel.as_mut() {
                    (p.provider, p.new_ssh_host, p.notice) = (provider.clone(), None, format!("{} is installed and ready.", provider_word(&provider)));
                    if provider == "agy" { p.agy = true; }
                }
                if !label.is_empty() { self.ed.put(&label); }
            }
            ReturnTo::AddAccount { from_form: true, label } => {
                self.form_open();
                if let Some(p) = self.ui.panel.as_mut() {
                    (p.provider, p.new_ssh_host) = (provider.clone(), None);
                    if provider == "agy" { p.agy = true; }
                }
                self.form_new_account();
                if !label.is_empty() { self.ed.put(&label); }
            }
            ReturnTo::AccountLogin { account, method } => {
                self.panel_open(Step::Accounts);
                if let Some(p) = self.ui.panel.as_mut() { (p.account, p.provider, p.step) = (account, provider, Step::Actions); }
                self.start_login(&method);
            }
            ReturnTo::NewSession { wizard_home, bot_dir, one_page } => {
                if one_page { self.form_open(); } else { self.form_open_wizard(wizard_home); }
                if let Some(p) = self.ui.panel.as_mut() {
                    if provider == "agy" { p.agy = true; }
                    if let Some(f) = p.form.as_mut() { f.bot_dir = bot_dir.clone(); }
                }
                if provider == "agy" && bot_dir.is_none() && !one_page {
                    self.agy_session_start();
                    return;
                }
                let has_account = self.ui.panel.as_ref().is_some_and(|p| p.accounts.iter().any(|a| a.1 == provider));
                if provider != "agy" {
                    if let Some(p) = self.ui.panel.as_mut() {
                        p.provider = provider.clone();
                        p.account = p.accounts.iter().filter(|a| a.1 == provider).find(|a| a.3).or_else(|| p.accounts.iter().find(|a| a.1 == provider)).map_or_else(String::new, |a| a.0.clone());
                        if let Some(f) = p.form.as_mut() { f.local = false; }
                    }
                    if has_account {
                        if !one_page { self.wizard_go(1); }
                    } else {
                        self.form_new_account();
                    }
                }
            }
        }
        self.dirty = true;
    }

    pub(crate) fn provider_install_back(&mut self) {
        let Some(s) = self.ui.provider_install.active.clone() else { self.panel_close(); return; };
        if s.stage == Stage::Installing { self.provider_install_cancel(); return; }
        match s.return_to {
            ReturnTo::Accounts | ReturnTo::AccountLogin { .. } => self.panel_open(Step::Accounts),
            ReturnTo::AddAccount { from_form: false, .. } => { self.panel_open(Step::Accounts); self.open_add_account_from_accounts(); }
            ReturnTo::AddAccount { from_form: true, .. } => self.form_open(),
            ReturnTo::NewSession { wizard_home, bot_dir, one_page } => {
                if one_page { self.form_open(); } else { self.form_open_wizard(wizard_home); }
                if let Some(f) = self.ui.panel.as_mut().and_then(|p| p.form.as_mut()) { f.bot_dir = bot_dir; }
            }
        }
        self.dirty = true;
    }

    fn run_install_btn(&mut self, btn: InstallBtn) {
        match btn {
            InstallBtn::Install | InstallBtn::Retry => self.provider_install_start(),
            InstallBtn::Cancel => self.provider_install_cancel(),
            InstallBtn::CopyCmd => self.provider_install_copy_cmd(),
            InstallBtn::Continue => self.provider_install_continue(),
            InstallBtn::Back => self.provider_install_back(),
        }
    }

    fn open_offered_from_current_panel(&mut self) -> bool {
        let Some((step, prov, from_form, wizard_home, bot_dir, one_page)) = self.ui.panel.as_ref().and_then(|p| {
            let prov = self.offered_install_for_panel(p)?.to_string();
            let (wh, bd, op) = p.form.as_ref().map_or((false, None, true), |f| (f.wiz.is_some_and(|w| w.home), f.bot_dir.clone(), f.wiz.is_none()));
            Some((p.step, prov, p.form.is_some(), wh, bd, op))
        }) else { return false };
        let return_to = match step {
            Step::Label => ReturnTo::AddAccount { from_form, label: self.ed.text().trim().to_string() },
            Step::NewSession => ReturnTo::NewSession { wizard_home, bot_dir, one_page },
            _ => ReturnTo::Accounts,
        };
        self.open_provider_install(&prov, return_to)
    }

    pub(crate) fn provider_install_key(&mut self, event: &KeyEvent) -> bool {
        let Some(step) = self.ui.panel.as_ref().map(|p| p.step) else { return false };
        if step == Step::NewSession && !self.text_mode() && !self.ui.mods.control_key() && !self.ui.mods.alt_key() && !event.repeat {
            return super::key_letter(event) == Some('i') && self.open_offered_from_current_panel();
        }
        if step != Step::ProviderInstall { return false; }
        if event.repeat { return true; }
        let Some(stage) = self.ui.provider_install.active.as_ref().map(|s| s.stage) else { return true };
        let (ctrl, ch) = (self.ui.mods.control_key(), super::key_letter(event));
        match (&event.logical_key, ctrl, ch) {
            (Key::Named(NamedKey::Escape), _, _) => self.provider_install_back(),
            (Key::Named(NamedKey::Enter | NamedKey::Space), false, _) => match stage {
                Stage::Prompt | Stage::Cancelled | Stage::Failed => self.provider_install_start(),
                Stage::Done => self.provider_install_continue(),
                Stage::Installing => {}
            },
            (_, true, Some('c')) if stage == Stage::Failed && self.ui.sel.is_none() => self.provider_install_copy_cmd(),
            (_, false, Some('c')) if stage == Stage::Installing => self.provider_install_cancel(),
            (_, false, Some('c')) if stage == Stage::Failed => self.provider_install_copy_cmd(),
            (_, false, Some('i')) if matches!(stage, Stage::Prompt | Stage::Cancelled) => self.provider_install_start(),
            (_, false, Some('r')) if matches!(stage, Stage::Cancelled | Stage::Failed) => self.provider_install_start(),
            (_, false, Some('b')) if stage != Stage::Installing => self.provider_install_back(),
            _ => {}
        }
        self.dirty = true;
        true
    }

    pub(crate) fn provider_install_click(&mut self, line: usize) -> bool {
        let Some(step) = self.ui.panel.as_ref().map(|p| p.step) else { return false };
        if step == Step::ProviderInstall {
            if let Some((_, btn)) = self.provider_install_layout().2.into_iter().find(|(idx, _)| *idx == line) {
                self.run_install_btn(btn);
                return true;
            }
            return false;
        }
        if matches!(step, Step::Label | Step::NewSession) {
            let Some(prov) = self.ui.panel.as_ref().and_then(|p| self.offered_install_for_panel(p)).map(str::to_string) else { return false };
            let target = format!("[ Install {} ]", provider_word(&prov));
            if self.panel_view().and_then(|(_, body)| body.get(line).cloned()).is_some_and(|l| l == target) {
                return self.open_offered_from_current_panel();
            }
        }
        false
    }

    /// Paints styled clickable button cards over the action lines of `Step::ProviderInstall` and over the inline `[ Install <Provider> ]` offer line.
    pub(crate) fn provider_install_paint(&mut self, buf: &mut [u32], width: usize, height: usize, list_w: usize, s: f32) {
        let Some(step) = self.ui.panel.as_ref().map(|p| p.step) else { return };
        let items: Vec<(usize, String, Icon, u32, u32)> = if step == Step::ProviderInstall {
            self.provider_install_layout().2.into_iter().map(|(line, btn)| {
                let (fill, lit) = match btn {
                    InstallBtn::Install | InstallBtn::Continue => (BTN_PRIMARY, BTN_PRIMARY_LIT),
                    InstallBtn::Cancel => (BTN_DANGER, BTN_DANGER_LIT),
                    _ => (BTN_FILL, BTN_LIT),
                };
                let (_, text, icon) = btn.meta();
                (line, text.to_string(), icon, fill, lit)
            }).collect()
        } else if matches!(step, Step::Label | Step::NewSession) {
            let Some(prov) = self.ui.panel.as_ref().and_then(|p| self.offered_install_for_panel(p)).map(str::to_string) else { return };
            let target = format!("[ Install {} ]", provider_word(&prov));
            let Some(line) = self.panel_view().and_then(|(_, body)| body.iter().position(|l| *l == target)) else { return };
            vec![(line, format!("Install {}", provider_word(&prov)), Icon::Forward, BTN_PRIMARY, BTN_PRIMARY_LIT)]
        } else {
            return;
        };
        let ranges: Vec<Option<(f32, f32)>> = items.iter().map(|(line, ..)| self.line_range(*line)).collect();
        let (x_text, char_w, mouse) = (list_w as f32 + 4.0 * s, self.char_w() * s, (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32));
        let Some(fs) = self.font_system.as_mut() else { return };
        let swash = self.ui.list_swash.get_or_insert_with(SwashCache::new);
        let controls = &mut self.ui.controls;
        let (label_h, pad, air) = ((controls.font_px + 4.0) * controls.scale, (8.0 * s).round(), s.round().max(1.0));
        for ((_, label, icon, fill, lit), range) in items.iter().zip(&ranges) {
            let Some(&(y0, y1)) = range.as_ref() else { continue };
            controls::fill(buf, width, height, [list_w as f32 + 1.0, y0, width as f32, y1], BACKGROUND);
            let h = (y1 - y0) - 2.0 * air;
            let right = (x_text + (pad * 3.0 + h + controls.width(fs, label)).max(16.0 * char_w)).min(width as f32 - 4.0 * s);
            let r = [x_text, y0 + air, right, y1 - air];
            let bg = if mouse.0 >= r[0] && mouse.0 < r[2] && mouse.1 >= r[1] && mouse.1 < r[3] { *lit } else { *fill };
            controls::fill(buf, width, height, r, bg);
            icons::draw(buf, width, height, *icon, [r[0] + pad, r[1], r[0] + pad + h, r[3]], INK, bg);
            controls.text(fs, swash, buf, width, height, r[0] + pad * 2.0 + h, r[1] + (h - label_h) * 0.5, (r[2] - pad) as i32, label, Color(INK));
        }
    }

    pub(crate) fn provider_install_json(&self) -> Value {
        let st = &self.ui.provider_install;
        let active = st.active.as_ref().map(|s| json!({
            "provider": s.provider, "stage": s.stage.name(), "host_state": s.host_state, "url": s.url,
            "target_dir": s.target_dir, "stage_label": s.stage_label, "detail": s.detail,
            "manual_cmd": s.manual_cmd, "installed_path": s.installed_path, "cancelling": s.cancelling,
        }));
        json!({"installed": {"claude": st.installed[0], "codex": st.installed[1], "agy": st.installed[2]}, "offered": st.offered, "active": active})
    }
}

#[cfg(test)]
#[path = "provider_install_ui_tests.rs"]
mod tests;

//! On-demand user-space provider CLI auto-installer (`M34-P09`): installs `claude`, `codex`, or
//! `agy` strictly from their official HTTPS installer scripts without elevation or external crates.
//! Plugs into `lico_driver::register_ops` as owner-socket-only operations (`provider.install`,
//! `provider.install.status`, `provider.install.cancel`).

use lico_driver::{Opaque, Ops};
use lico_os::unix::fs::DirBuilderExt;
use lico_os::unix::process::CommandExt;
use lico_os::Bare as _;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::core::Shared;

pub const PROVIDERS: [&str; 3] = ["claude", "codex", "agy"];
pub const NAMES: [&str; 3] = ["provider.install", "provider.install.status", "provider.install.cancel"];

const MAX_SCRIPT_BYTES: u64 = 512 * 1024;
const DOWNLOAD_TIMEOUT_SECS: u64 = 120;
const INSTALL_TIMEOUT_SECS: u64 = 600;
const MAX_CAPTURE_BYTES: u64 = 8 * 1024;
const MAX_TEXT_CHARS: usize = 320;

extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum ShellKind { Bash, Sh, PowerShell }

#[derive(Clone, Copy)]
pub(crate) struct ProviderSpec {
    pub(crate) url: &'static str,
    pub(crate) manual_cmd: &'static str,
    script_name: &'static str,
    shell: ShellKind,
}

pub(crate) fn spec_for(provider: &str) -> Option<ProviderSpec> {
    #[cfg(windows)]
    match provider {
        "claude" => Some(ProviderSpec { url: "https://claude.ai/install.ps1", manual_cmd: "irm https://claude.ai/install.ps1 | iex", script_name: "install.ps1", shell: ShellKind::PowerShell }),
        "codex" => Some(ProviderSpec { url: "https://chatgpt.com/codex/install.ps1", manual_cmd: "$env:CODEX_NON_INTERACTIVE='1'; irm https://chatgpt.com/codex/install.ps1 | iex", script_name: "install.ps1", shell: ShellKind::PowerShell }),
        "agy" => Some(ProviderSpec { url: "https://antigravity.google/cli/install.ps1", manual_cmd: "irm https://antigravity.google/cli/install.ps1 | iex", script_name: "install.ps1", shell: ShellKind::PowerShell }),
        _ => None,
    }
    #[cfg(not(windows))]
    match provider {
        "claude" => Some(ProviderSpec { url: "https://claude.ai/install.sh", manual_cmd: "curl -fsSL https://claude.ai/install.sh | bash", script_name: "install.sh", shell: ShellKind::Bash }),
        "codex" => Some(ProviderSpec { url: "https://chatgpt.com/codex/install.sh", manual_cmd: "curl -fsSL https://chatgpt.com/codex/install.sh | CODEX_NON_INTERACTIVE=1 sh", script_name: "install.sh", shell: ShellKind::Sh }),
        "agy" => Some(ProviderSpec { url: "https://antigravity.google/cli/install.sh", manual_cmd: "curl -fsSL https://antigravity.google/cli/install.sh | bash", script_name: "install.sh", shell: ShellKind::Bash }),
        _ => None,
    }
}

/// Validates that `url` is strictly HTTPS. Loopback `http://127.0.0.1:<port>/...` is accepted ONLY
/// when `allow_test_loopback` is true (gated to unit tests).
pub(crate) fn validate_url(url: &str, allow_test_loopback: bool) -> Result<(), &'static str> {
    if url.is_empty() || url.len() > 2048 || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("invalid_url");
    }
    if let Some(rest) = url.strip_prefix("https://") {
        let host = rest.split('/').next().unwrap_or("");
        if host.is_empty() || host.contains('@') || !host.bytes().all(|b| b.is_ascii_alphanumeric() || b".-:[]:".contains(&b)) {
            return Err("invalid_url");
        }
        return Ok(());
    }
    if allow_test_loopback {
        if let Some(rest) = url.strip_prefix("http://127.0.0.1:") {
            if let Some((port, tail)) = rest.split_once('/') {
                if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) && !tail.contains("..") {
                    return Ok(());
                }
            }
        }
    }
    Err("non_https_url")
}

/// Runtime paths and binary names used to probe and install providers. In production, URLs are
/// always the compiled-in official HTTPS constants; test overrides exist only under `#[cfg(test)]`.
#[derive(Clone)]
pub(crate) struct InstallEnv {
    pub(crate) state_dir: PathBuf,
    pub(crate) path_env: Option<OsString>,
    pub(crate) pathext: Option<OsString>,
    pub(crate) home_dir: Option<PathBuf>,
    pub(crate) local_appdata: Option<PathBuf>,
    pub(crate) appdata: Option<PathBuf>,
    pub(crate) claude_program: PathBuf,
    pub(crate) codex_program: PathBuf,
    pub(crate) agy_program: PathBuf,
    #[cfg(test)]
    pub(crate) url_override: Option<HashMap<String, String>>,
    #[cfg(test)]
    pub(crate) allow_test_loopback: bool,
}

impl InstallEnv {
    pub(crate) fn from_shared(shared: &Shared) -> Self {
        let state_dir = shared.cfg.registry_dir.parent().or_else(|| shared.cfg.handoff_dir.parent()).map(Path::to_path_buf).unwrap_or_else(|| shared.cfg.handoff_dir.clone());
        let home_dir = if cfg!(windows) {
            std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)
        } else {
            std::env::var_os("HOME").map(PathBuf::from)
        };
        let non_empty = |p: &Path, fallback: &str| if p.as_os_str().is_empty() { PathBuf::from(fallback) } else { p.to_path_buf() };
        let agy_cfg = crate::signin::agy_program();
        let agy_is_real = agy_cfg.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.to_ascii_lowercase().starts_with("agy"));
        Self {
            state_dir,
            path_env: std::env::var_os("PATH"),
            pathext: std::env::var_os("PATHEXT"),
            home_dir,
            local_appdata: std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
            appdata: std::env::var_os("APPDATA").map(PathBuf::from),
            claude_program: non_empty(&shared.cfg.claude, "claude"),
            codex_program: non_empty(&shared.cfg.codex, "codex"),
            agy_program: if agy_is_real { agy_cfg } else { PathBuf::from("agy") },
            #[cfg(test)]
            url_override: None,
            #[cfg(test)]
            allow_test_loopback: false,
        }
    }

    pub(crate) fn program_for(&self, provider: &str) -> Option<&Path> {
        match provider {
            "claude" => Some(&self.claude_program),
            "codex" => Some(&self.codex_program),
            "agy" => Some(&self.agy_program),
            _ => None,
        }
    }

    pub(crate) fn find(&self, provider: &str) -> Option<PathBuf> {
        let prog = self.program_for(provider)?;
        let extras = lico_os::default_program_dirs(self.home_dir.as_deref(), self.local_appdata.as_deref(), self.appdata.as_deref());
        lico_os::find_program_with(prog, self.path_env.as_deref(), self.pathext.as_deref(), &extras)
    }

    pub(crate) fn target_dir(&self, provider: &str) -> String {
        #[cfg(windows)]
        {
            let local = self.local_appdata.clone().or_else(|| self.home_dir.as_ref().map(|h| h.join("AppData").join("Local")));
            let path = match provider {
                "claude" => self.home_dir.as_ref().map(|h| h.join(".local").join("bin")).unwrap_or_else(|| PathBuf::from(r"%USERPROFILE%\.local\bin")),
                "codex" => local.map(|d| d.join("Programs").join("OpenAI").join("Codex").join("bin")).unwrap_or_else(|| PathBuf::from(r"%LOCALAPPDATA%\Programs\OpenAI\Codex\bin")),
                "agy" => local.map(|d| d.join("agy").join("bin")).unwrap_or_else(|| PathBuf::from(r"%LOCALAPPDATA%\agy\bin")),
                _ => PathBuf::new(),
            };
            path.to_string_lossy().into_owned()
        }
        #[cfg(not(windows))]
        {
            let _ = provider;
            self.home_dir.as_ref().map(|h| h.join(".local").join("bin").to_string_lossy().into_owned()).unwrap_or_else(|| "~/.local/bin".to_string())
        }
    }

    pub(crate) fn url_for(&self, provider: &str) -> Option<String> {
        #[cfg(test)]
        if let Some(over) = self.url_override.as_ref().and_then(|m| m.get(provider)) {
            return Some(over.clone());
        }
        spec_for(provider).map(|s| s.url.to_string())
    }

    fn allow_loopback(&self) -> bool {
        #[cfg(test)]
        { self.allow_test_loopback }
        #[cfg(not(test))]
        { false }
    }

    pub(crate) fn staging_dir(&self, provider: &str) -> PathBuf {
        self.state_dir.join("install_tmp").join(provider)
    }
}

struct StagingGuard(PathBuf);
impl Drop for StagingGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct JobState {
    state: &'static str, // idle, downloading, running, done, cancelled, failed
    stage: String,
    detail: String,
    url: String,
    target_dir: String,
    manual_cmd: &'static str,
    active_pid: Option<u32>,
    staging_dir: Option<PathBuf>,
    cancel_requested: bool,
    worker_running: bool,
    run_id: u64,
}

impl JobState {
    fn idle(provider: &str, env: &InstallEnv) -> Self {
        let spec = spec_for(provider).expect("valid provider");
        Self {
            state: "idle", stage: String::new(), detail: String::new(),
            url: env.url_for(provider).unwrap_or_else(|| spec.url.to_string()),
            target_dir: env.target_dir(provider), manual_cmd: spec.manual_cmd,
            active_pid: None, staging_dir: None, cancel_requested: false, worker_running: false, run_id: 0,
        }
    }

    fn is_active(&self) -> bool {
        matches!(self.state, "downloading" | "running")
    }
}

struct JobSlot { mu: Mutex<JobState>, cv: Condvar }

pub(crate) struct InstallManager { jobs: HashMap<&'static str, Arc<JobSlot>> }

fn start_reply(provider: &str, status: &str, url: &str, target_dir: &str, manual_cmd: &str, installed_path: Option<PathBuf>) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("provider".into(), json!(provider));
    out.insert("status".into(), json!(status));
    out.insert("url".into(), json!(url));
    out.insert("target_dir".into(), json!(target_dir));
    out.insert("manual_cmd".into(), json!(manual_cmd));
    out.insert("installed".into(), json!(installed_path.is_some()));
    out.insert("installed_path".into(), match installed_path { Some(p) => json!(p.to_string_lossy().into_owned()), None => Value::Null });
    out
}

impl InstallManager {
    pub(crate) fn new(env: &InstallEnv) -> Self {
        let jobs = PROVIDERS.iter().map(|&p| (p, Arc::new(JobSlot { mu: Mutex::new(JobState::idle(p, env)), cv: Condvar::new() }))).collect();
        Self { jobs }
    }

    fn slot(&self, provider: &str) -> Option<Arc<JobSlot>> {
        self.jobs.get(provider).cloned()
    }

    pub(crate) fn status_entry(&self, provider: &str, env: &InstallEnv) -> Result<Map<String, Value>, &'static str> {
        let spec = spec_for(provider).ok_or("bad_request")?;
        let slot = self.slot(provider).ok_or("bad_request")?;
        let found = env.find(provider);
        let j = slot.mu.lock().unwrap_or_else(|e| e.into_inner());
        let url = if j.url.is_empty() { env.url_for(provider).unwrap_or_else(|| spec.url.to_string()) } else { j.url.clone() };
        let target_dir = if j.target_dir.is_empty() { env.target_dir(provider) } else { j.target_dir.clone() };
        let mut m = Map::new();
        m.insert("provider".into(), json!(provider));
        m.insert("state".into(), json!(j.state));
        m.insert("url".into(), json!(url));
        m.insert("target_dir".into(), json!(target_dir));
        m.insert("stage".into(), json!(j.stage));
        m.insert("detail".into(), json!(j.detail));
        m.insert("manual_cmd".into(), json!(spec.manual_cmd));
        m.insert("installed".into(), json!(found.is_some()));
        m.insert("installed_path".into(), match found { Some(p) => json!(p.to_string_lossy().into_owned()), None => Value::Null });
        Ok(m)
    }

    pub(crate) fn status_all(&self, env: &InstallEnv) -> Result<Map<String, Value>, &'static str> {
        let (mut installed, mut installs) = (Map::new(), Map::new());
        for p in PROVIDERS {
            let entry = self.status_entry(p, env)?;
            installed.insert(p.into(), json!(entry.get("installed").and_then(Value::as_bool).unwrap_or(false)));
            installs.insert(p.into(), Value::Object(entry));
        }
        let mut out = Map::new();
        out.insert("installed".into(), Value::Object(installed));
        out.insert("installs".into(), Value::Object(installs));
        Ok(out)
    }

    pub(crate) fn start(&self, provider: &str, env: InstallEnv) -> Result<Map<String, Value>, &'static str> {
        let spec = spec_for(provider).ok_or("bad_request")?;
        let slot = self.slot(provider).ok_or("bad_request")?;
        let url = env.url_for(provider).ok_or("bad_request")?;
        let target_dir = env.target_dir(provider);
        // Never reinstall or upgrade an existing installation.
        if let Some(existing) = env.find(provider) {
            let mut j = slot.mu.lock().unwrap_or_else(|e| e.into_inner());
            if !j.is_active() {
                j.url = url.clone();
                j.target_dir = target_dir.clone();
            }
            return Ok(start_reply(provider, "already_installed", &url, &target_dir, spec.manual_cmd, Some(existing)));
        }
        // Reject non-HTTPS URLs before spawning any worker or helper process.
        if let Err(code) = validate_url(&url, env.allow_loopback()) {
            let mut j = slot.mu.lock().unwrap_or_else(|e| e.into_inner());
            j.state = "failed";
            j.stage = "failed".into();
            j.detail = format!("refused insecure installer URL ({code})");
            j.url = url;
            j.target_dir = target_dir;
            return Err("bad_request");
        }
        let staging = env.staging_dir(provider);
        let run_id = {
            let mut j = slot.mu.lock().unwrap_or_else(|e| e.into_inner());
            if j.is_active() {
                return Ok(start_reply(provider, "installing", &j.url, &j.target_dir, spec.manual_cmd, None));
            }
            j.run_id += 1;
            j.state = "downloading";
            j.stage = "downloading installer".into();
            j.detail.clear();
            j.url = url.clone();
            j.target_dir = target_dir.clone();
            j.manual_cmd = spec.manual_cmd;
            j.active_pid = None;
            j.staging_dir = Some(staging.clone());
            j.cancel_requested = false;
            j.worker_running = true;
            j.run_id
        };
        let (provider_owned, url_clone, slot_bg) = (provider.to_string(), url.clone(), slot.clone());
        std::thread::spawn(move || run_install_worker(&slot_bg, run_id, &provider_owned, spec, &url_clone, &env, staging));
        Ok(start_reply(provider, "installing", &url, &target_dir, spec.manual_cmd, None))
    }

    pub(crate) fn cancel(&self, provider: &str, env: &InstallEnv) -> Result<Map<String, Value>, &'static str> {
        let slot = self.slot(provider).ok_or("bad_request")?;
        let (pid, staging) = {
            let mut j = slot.mu.lock().unwrap_or_else(|e| e.into_inner());
            if j.is_active() || j.state == "idle" {
                j.cancel_requested = true;
                j.state = "cancelled";
                j.stage = "cancelled".into();
                j.detail = "cancelled by user".into();
                (j.active_pid.take(), j.staging_dir.clone())
            } else {
                (None, None)
            }
        };
        if let Some(pid) = pid {
            unsafe { kill(-(pid as i32), 9) };
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut j = slot.mu.lock().unwrap_or_else(|e| e.into_inner());
        while j.worker_running {
            let Some(rem) = deadline.checked_duration_since(Instant::now()) else { break };
            let (guard, timed) = slot.cv.wait_timeout(j, rem).unwrap_or_else(|e| e.into_inner());
            j = guard;
            if timed.timed_out() { break; }
        }
        drop(j);
        if let Some(dir) = staging {
            let _ = std::fs::remove_dir_all(dir);
        }
        self.status_entry(provider, env)
    }

    pub(crate) fn stop_all(&self) {
        for p in PROVIDERS {
            let Some(slot) = self.slot(p) else { continue };
            let (pid, staging) = {
                let mut j = slot.mu.lock().unwrap_or_else(|e| e.into_inner());
                if j.is_active() {
                    j.cancel_requested = true;
                    j.state = "cancelled";
                    j.stage = "cancelled".into();
                    j.detail = "host stopped".into();
                    (j.active_pid.take(), j.staging_dir.clone())
                } else {
                    (None, None)
                }
            };
            if let Some(pid) = pid { unsafe { kill(-(pid as i32), 9) }; }
            if let Some(dir) = staging { let _ = std::fs::remove_dir_all(dir); }
        }
    }
}

fn sanitize_line(raw: &str) -> String {
    raw.chars().filter(|c| !c.is_control() || *c == ' ').collect::<String>().trim().chars().take(MAX_TEXT_CHARS).collect()
}

fn last_meaningful_line(text: &str) -> String {
    text.lines().rev().map(sanitize_line).find(|l| !l.is_empty()).unwrap_or_default()
}

fn prepare_staging(staging: &Path) -> std::io::Result<PathBuf> {
    let _ = std::fs::remove_dir_all(staging);
    for dir in [staging.parent(), Some(staging)] {
        if let Some(d) = dir {
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(d)?;
            lico_os::restrict_private(d);
        }
    }
    let tmp = staging.join("tmp");
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&tmp)?;
    lico_os::restrict_private(&tmp);
    Ok(tmp)
}

fn apply_common_env(cmd: &mut Command, env: &InstallEnv, tmp_dir: &Path) {
    cmd.env_bare();
    if let Some(path) = &env.path_env { cmd.env("PATH", path); }
    if let Some(home) = &env.home_dir {
        cmd.env("HOME", home);
        #[cfg(windows)]
        cmd.env("USERPROFILE", home);
    }
    #[cfg(windows)]
    {
        if let Some(local) = &env.local_appdata { cmd.env("LOCALAPPDATA", local); }
        if let Some(roaming) = &env.appdata { cmd.env("APPDATA", roaming); }
        for key in ["PSModulePath", "PROCESSOR_ARCHITEW6432"] {
            if let Some(val) = std::env::var_os(key) { cmd.env(key, val); }
        }
        cmd.env("TEMP", tmp_dir).env("TMP", tmp_dir);
    }
    #[cfg(not(windows))]
    cmd.env("TMPDIR", tmp_dir);
    for key in ["LANG", "SSL_CERT_FILE", "SSL_CERT_DIR", "HTTP_PROXY", "HTTPS_PROXY", "NO_PROXY", "http_proxy", "https_proxy", "no_proxy"] {
        if let Some(val) = std::env::var_os(key) { cmd.env(key, val); }
    }
    cmd.env_remove("SUDO_USER").env_remove("SUDO_UID").env_remove("SUDO_GID");
}

fn build_download_command(url: &str, out_path: &Path, env: &InstallEnv, tmp_dir: &Path) -> Command {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("powershell.exe");
        let ps = if url.starts_with("https://") {
            "[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; \
             $ProgressPreference = 'SilentlyContinue'; \
             $r = Invoke-WebRequest -UseBasicParsing -Uri $env:LICO_INSTALL_URL -OutFile $env:LICO_INSTALL_OUT -MaximumRedirection 5 -TimeoutSec 120 -PassThru; \
             if ($r.BaseResponse -and $r.BaseResponse.ResponseUri -and $r.BaseResponse.ResponseUri.Scheme -ne 'https') { throw 'non-https redirect' }"
        } else {
            "$ProgressPreference = 'SilentlyContinue'; Invoke-WebRequest -UseBasicParsing -Uri $env:LICO_INSTALL_URL -OutFile $env:LICO_INSTALL_OUT -MaximumRedirection 0 -TimeoutSec 30"
        };
        cmd.args(["-NoProfile", "-Command", ps]);
        apply_common_env(&mut cmd, env, tmp_dir);
        cmd.env("LICO_INSTALL_URL", url).env("LICO_INSTALL_OUT", out_path);
        cmd
    }
    #[cfg(not(windows))]
    {
        let proto = if url.starts_with("https://") { "=https" } else { "=http" };
        let mut cmd = Command::new("curl");
        cmd.arg("-q").args(["--fail", "--silent", "--show-error", "--location", "--proto", proto, "--proto-redir", proto]);
        if url.starts_with("https://") { cmd.arg("--tlsv1.2"); }
        cmd.args(["--max-filesize", &MAX_SCRIPT_BYTES.to_string(), "--max-time", &DOWNLOAD_TIMEOUT_SECS.to_string(), "--connect-timeout", "30"])
            .arg("--output").arg(out_path).arg("--").arg(url);
        apply_common_env(&mut cmd, env, tmp_dir);
        cmd
    }
}

fn build_run_command(provider: &str, spec: ProviderSpec, script_path: &Path, env: &InstallEnv, staging: &Path, tmp_dir: &Path) -> Command {
    let mut cmd = match spec.shell {
        ShellKind::Bash => { let mut c = Command::new("bash"); c.arg(script_path); c }
        ShellKind::Sh => { let mut c = Command::new("sh"); c.arg(script_path); c }
        ShellKind::PowerShell => { let mut c = Command::new("powershell.exe"); c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(script_path); c }
    };
    apply_common_env(&mut cmd, env, tmp_dir);
    if provider == "codex" { cmd.env("CODEX_NON_INTERACTIVE", "1"); }
    cmd.current_dir(staging);
    cmd
}

enum StepOutcome { Ok, Cancelled, Failed(String) }

fn kill_tree(pid: u32, child: &mut Child) {
    unsafe { kill(-(pid as i32), 9) };
    let _ = child.kill();
    let _ = child.wait();
}

fn drain_pipe(pipe: Option<Box<dyn Read + Send>>) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(p) = pipe {
            let mut limited = p.take(MAX_CAPTURE_BYTES);
            let _ = limited.read_to_end(&mut buf);
            let mut inner = limited.into_inner();
            let _ = std::io::copy(&mut inner, &mut std::io::sink());
        }
        String::from_utf8_lossy(&buf).into_owned()
    })
}

fn run_supervised(slot: &Arc<JobSlot>, run_id: u64, mut cmd: Command, timeout: Duration) -> StepOutcome {
    cmd.process_group(0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child: Child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return StepOutcome::Failed(format!("failed to start helper: {e}")),
    };
    let pid = child.id();
    {
        let mut j = slot.mu.lock().unwrap_or_else(|e| e.into_inner());
        if j.run_id != run_id || j.cancel_requested {
            drop(j);
            kill_tree(pid, &mut child);
            return StepOutcome::Cancelled;
        }
        j.active_pid = Some(pid);
    }
    let out_handle = drain_pipe(child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>));
    let err_handle = drain_pipe(child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>));
    let began = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Ok(st),
            Ok(None) => {
                let cancelled = { let j = slot.mu.lock().unwrap_or_else(|e| e.into_inner()); j.run_id != run_id || j.cancel_requested };
                if cancelled { kill_tree(pid, &mut child); break Err("cancelled"); }
                if began.elapsed() > timeout { kill_tree(pid, &mut child); break Err("timed out"); }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => { kill_tree(pid, &mut child); break Err("wait failed"); }
        }
    };
    {
        let mut j = slot.mu.lock().unwrap_or_else(|e| e.into_inner());
        if j.run_id == run_id && j.active_pid == Some(pid) { j.active_pid = None; }
    }
    let (out_text, err_text) = (out_handle.join().unwrap_or_default(), err_handle.join().unwrap_or_default());
    match status {
        Err("cancelled") => StepOutcome::Cancelled,
        Err(why) => StepOutcome::Failed(why.to_string()),
        Ok(st) if st.success() => StepOutcome::Ok,
        Ok(st) => {
            let code = st.code().map(|c| format!("exit code {c}")).unwrap_or_else(|| "terminated by signal".into());
            let msg = last_meaningful_line(&err_text);
            let fallback = if msg.is_empty() { last_meaningful_line(&out_text) } else { msg };
            StepOutcome::Failed(if fallback.is_empty() { code } else { format!("{code}: {fallback}") })
        }
    }
}

fn finish_worker(slot: &Arc<JobSlot>, run_id: u64, state: &'static str, stage: &str, detail: String) {
    let mut j = slot.mu.lock().unwrap_or_else(|e| e.into_inner());
    if j.run_id == run_id {
        if !j.cancel_requested || state == "cancelled" {
            j.state = state;
            j.stage = stage.into();
            j.detail = sanitize_line(&detail);
        }
        j.active_pid = None;
        j.staging_dir = None;
        j.worker_running = false;
    }
    slot.cv.notify_all();
}

fn run_install_worker(slot: &Arc<JobSlot>, run_id: u64, provider: &str, spec: ProviderSpec, url: &str, env: &InstallEnv, staging: PathBuf) {
    let tmp_dir = match prepare_staging(&staging) {
        Ok(t) => t,
        Err(e) => return finish_worker(slot, run_id, "failed", "failed", format!("cannot create staging directory: {e}")),
    };
    let guard = StagingGuard(staging.clone());
    let script_path = staging.join(spec.script_name);
    let dl_cmd = build_download_command(url, &script_path, env, &tmp_dir);
    match run_supervised(slot, run_id, dl_cmd, Duration::from_secs(DOWNLOAD_TIMEOUT_SECS)) {
        StepOutcome::Ok => {}
        StepOutcome::Cancelled => { drop(guard); return finish_worker(slot, run_id, "cancelled", "cancelled", "cancelled by user".into()); }
        StepOutcome::Failed(why) => { drop(guard); return finish_worker(slot, run_id, "failed", "download failed", format!("download failed: {why}")); }
    }
    let size = std::fs::metadata(&script_path).map(|m| m.len()).unwrap_or(0);
    if size == 0 || size > MAX_SCRIPT_BYTES {
        drop(guard);
        return finish_worker(slot, run_id, "failed", "download failed", "downloaded installer script was empty or too large".into());
    }
    {
        let mut j = slot.mu.lock().unwrap_or_else(|e| e.into_inner());
        if j.run_id != run_id || j.cancel_requested {
            drop(j);
            drop(guard);
            return finish_worker(slot, run_id, "cancelled", "cancelled", "cancelled by user".into());
        }
        j.state = "running";
        j.stage = "running official installer".into();
    }
    let run_cmd = build_run_command(provider, spec, &script_path, env, &staging, &tmp_dir);
    match run_supervised(slot, run_id, run_cmd, Duration::from_secs(INSTALL_TIMEOUT_SECS)) {
        StepOutcome::Ok => {}
        StepOutcome::Cancelled => { drop(guard); return finish_worker(slot, run_id, "cancelled", "cancelled", "cancelled by user".into()); }
        StepOutcome::Failed(why) => { drop(guard); return finish_worker(slot, run_id, "failed", "installer failed", format!("installer failed: {why}")); }
    }
    drop(guard);
    if env.find(provider).is_some() {
        finish_worker(slot, run_id, "done", "done", String::new());
    } else {
        finish_worker(slot, run_id, "failed", "verification failed", format!("installer finished, but `{provider}` was not found in PATH or user bin directory"));
    }
}

fn managers() -> &'static Mutex<HashMap<PathBuf, Arc<InstallManager>>> {
    static TABLE: OnceLock<Mutex<HashMap<PathBuf, Arc<InstallManager>>>> = OnceLock::new();
    TABLE.get_or_init(Default::default)
}

fn manager_for(env: &InstallEnv) -> Arc<InstallManager> {
    let mut map = managers().lock().unwrap_or_else(|e| e.into_inner());
    map.entry(env.state_dir.clone()).or_insert_with(|| Arc::new(InstallManager::new(env))).clone()
}

/// Live probe of whether each provider (`claude`, `codex`, `agy`) is currently installed on this
/// machine, used by the `status` IPC reply so the GUI sees newly installed binaries immediately.
pub fn providers_installed(shared: &Shared) -> Value {
    let env = InstallEnv::from_shared(shared);
    let custom_login = shared.cfg.login_bin.is_some();
    json!({
        "claude": custom_login || env.find("claude").is_some(),
        "codex": custom_login || env.find("codex").is_some(),
        "agy": env.find("agy").is_some(),
    })
}

/// Strict request validator for `provider.install`, `provider.install.status`, and `provider.install.cancel`.
pub fn valid(op: &str, request: &Map<String, Value>) -> bool {
    let all_ok = request.iter().all(|(k, v)| match (op, k.as_str()) {
        (_, "op") => v.as_str() == Some(op),
        (_, "v") => v.as_i64() == Some(1),
        (_, "id") => matches!(v, Value::String(s) if s.chars().count() <= 64),
        ("provider.install" | "provider.install.status" | "provider.install.cancel", "provider") => matches!(v.as_str(), Some("claude" | "codex" | "agy")),
        _ => false,
    });
    all_ok && match op {
        "provider.install" | "provider.install.cancel" => request.contains_key("provider"),
        "provider.install.status" => true,
        _ => false,
    }
}

struct ProviderInstallOps;

impl Ops for ProviderInstallOps {
    fn names(&self) -> &'static [&'static str] { &NAMES }
    fn valid(&self, op: &str, request: &Map<String, Value>) -> bool { valid(op, request) }

    fn call(&self, shared: &Opaque, op: &str, request: &Map<String, Value>) -> Result<Map<String, Value>, &'static str> {
        let shared: Arc<Shared> = shared.clone().downcast().map_err(|_| "bad_request")?;
        let env = InstallEnv::from_shared(&shared);
        let mgr = manager_for(&env);
        match op {
            "provider.install" => mgr.start(request.get("provider").and_then(Value::as_str).ok_or("bad_request")?, env),
            "provider.install.status" => match request.get("provider").and_then(Value::as_str) {
                Some(provider) => mgr.status_entry(provider, &env),
                None => mgr.status_all(&env),
            },
            "provider.install.cancel" => mgr.cancel(request.get("provider").and_then(Value::as_str).ok_or("bad_request")?, &env),
            _ => Err("unknown_op"),
        }
    }

    fn stop(&self) {
        let all: Vec<Arc<InstallManager>> = managers().lock().unwrap_or_else(|e| e.into_inner()).values().cloned().collect();
        for mgr in all { mgr.stop_all(); }
    }
}

/// Registers the provider auto-installer operations on `lico_driver`.
pub fn register() {
    lico_driver::register_ops(Arc::new(ProviderInstallOps));
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/provider_install_tests.rs"]
mod tests;

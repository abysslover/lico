//! Official provider reset credit query and direct consumption operations (`M33-P97`).
//!
//! Runs strictly through official unmodified provider binaries and their documented protocols:
//! - Codex: short-lived `codex app-server --stdio` JSON-RPC (`account/rateLimits/read`,
//!   `account/rateLimitResetCredit/consume` followed immediately by `account/rateLimits/read`).
//! - Agy: `agy usage --json` via `crate::limits::ask_agy_sync` (bypassing the 5-minute throttle).
//! - Claude: returns currently observed limits cleanly (direct reset consumption is unsupported).
//!
//! Owner-only over the local Unix socket (`SOCKET_ONLY_OPS` and `AGENT_DENIED_OPS`).

use lico_os::Bare as _;
use lico_text::lines;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::io::Write;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::core::{Reply, Shared};
use crate::session::{obj, State};

const RPC_TIMEOUT: Duration = Duration::from_secs(12);
const MAX_RPC_LINE: usize = 1024 * 1024;
const MAX_CREDIT_ID_BYTES: usize = 256;
const VALID_OUTCOMES: [&str; 4] = ["reset", "alreadyRedeemed", "nothingToReset", "noCredit"];
const BG_INTERVAL_SECS: u64 = 15 * 60;
const BG_STARTUP_DELAY: Duration = Duration::from_secs(2);
const BG_STAGGER: Duration = Duration::from_millis(600);
const BG_SLEEP_STEP: Duration = Duration::from_secs(5);

#[cfg(not(windows))]
extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

struct ChildGuard(Option<Child>);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            #[cfg(not(windows))]
            unsafe {
                kill(-(child.id() as i32), 9);
            }
            #[cfg(windows)]
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn valid_provider(s: &str) -> bool {
    matches!(s, "codex" | "agy" | "claude")
}

fn valid_account_id(s: &str) -> bool {
    !s.is_empty() && s.chars().count() <= 64 && !s.chars().any(char::is_control)
}

fn valid_credit_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= MAX_CREDIT_ID_BYTES && !s.chars().any(char::is_control)
}

/// Strict request schema validation for `quota.refresh` and `quota.reset`.
pub(crate) fn valid(op: &str, request: &Map<String, Value>) -> bool {
    let mut has_provider = false;
    for (key, value) in request {
        let ok = match (op, key.as_str()) {
            (_, "op") => true,
            (_, "v") => value.as_i64() == Some(1),
            (_, "id") => matches!(value, Value::String(s) if s.chars().count() <= 64),
            (_, "provider") => match value.as_str() {
                Some(p) if valid_provider(p) => {
                    has_provider = true;
                    true
                }
                _ => false,
            },
            (_, "account") => value.as_str().is_some_and(valid_account_id),
            ("quota.reset", "credit_id") => value.as_str().is_some_and(valid_credit_id),
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    has_provider
}

fn validate_account(shared: &Shared, provider: &str, account: Option<&str>) -> Result<(), &'static str> {
    let Some(id) = account else { return Ok(()) };
    let accounts = crate::accounts::of(shared).lock().unwrap();
    let Some(acct) = accounts.get(id) else { return Err("unknown_account") };
    if acct.provider != provider {
        return Err("unknown_account");
    }
    Ok(())
}

fn uuid_v4() -> String {
    let mut hex: Vec<char> = lico_util::random::random_hex(16).chars().collect();
    if hex.len() == 32 {
        hex[12] = '4';
        hex[16] = match hex[16] {
            '0' | '4' | '8' | 'c' => '8',
            '1' | '5' | '9' | 'd' => '9',
            '2' | '6' | 'a' | 'e' => 'a',
            _ => 'b',
        };
    }
    let s: String = hex.into_iter().collect();
    format!("{}-{}-{}-{}-{}", &s[0..8], &s[8..12], &s[12..16], &s[16..20], &s[20..32])
}

fn codex_targets(shared: &Shared, provider: &str, account: Option<&str>) -> Vec<Option<String>> {
    if let Some(id) = account {
        return vec![Some(id.to_string())];
    }
    let all_accts = crate::accounts::of(shared).lock().unwrap().list_snapshot();
    let mut targets: Vec<Option<String>> = all_accts.iter().filter(|a| a.provider == provider && a.ssh_host.is_none()).map(|a| Some(a.id.clone())).collect();
    let any_provider_acct = all_accts.iter().any(|a| a.provider == provider);
    let unbound_running = shared.sessions.read().unwrap().iter().any(|s| {
        let g = s.lock().unwrap();
        g.provider == provider && g.state == State::Running && g.account.is_none()
    });
    let unbound_known = !crate::quota::usage_json(&crate::quota::session_key(provider, None)).is_null();
    if !any_provider_acct || unbound_running || unbound_known {
        targets.push(None);
    }
    targets
}

struct CodexRpc {
    stdin: ChildStdin,
    rx: Receiver<Value>,
    deadline: Instant,
    _guard: ChildGuard,
}

impl CodexRpc {
    fn spawn(shared: &Arc<Shared>, account: Option<&str>) -> Result<Self, &'static str> {
        if shared.cfg.codex.as_os_str().is_empty() {
            return Err("option_unavailable");
        }
        let acct_homes = match account {
            Some(id) => {
                let accounts = crate::accounts::of(shared).lock().unwrap();
                let acct = accounts.get(id).ok_or("unknown_account")?;
                if acct.provider != "codex" {
                    return Err("unknown_account");
                }
                if acct.ssh_host.is_some() {
                    return Err("option_unavailable");
                }
                Some(accounts.homes(id).ok_or("unknown_account")?)
            }
            None => None,
        };
        let mut command = Command::new(lico_os::resolve_program(&shared.cfg.codex));
        let (mut saw_app_server, mut saw_transport) = (false, false);
        for arg in &shared.cfg.codex_args {
            if arg == "--lico-mcp" {
                continue;
            }
            saw_app_server |= arg == "app-server";
            saw_transport |= arg == "--stdio" || arg.starts_with("--listen");
            command.arg(arg);
        }
        if saw_app_server && !saw_transport {
            command.arg("--stdio");
        }
        command.env_bare();
        for key in ["PATH", "LANG"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        match acct_homes {
            Some(homes) => {
                command.env_home(&homes.home).env(homes.variable, homes.provider_home).envs(account.map(|id| crate::account_keys::given(shared, id)).unwrap_or_default());
            }
            None => {
                for key in ["HOME", "CODEX_HOME", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS", "SSH_AUTH_SOCK"] {
                    if let Some(value) = std::env::var_os(key) {
                        command.env(key, value);
                    }
                }
            }
        }
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = lico_procs::spawn_provider_process(command).map_err(|_| "busy")?;
        let (Some(stdout), Some(stdin)) = (child.stdout.take(), child.stdin.take()) else {
            drop(ChildGuard(Some(child)));
            return Err("busy");
        };
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for line in lines::plain(stdout, MAX_RPC_LINE) {
                if let Ok(msg) = serde_json::from_str::<Value>(&line) {
                    if tx.send(msg).is_err() {
                        break;
                    }
                }
            }
        });
        Ok(Self { stdin, rx, deadline: Instant::now() + RPC_TIMEOUT, _guard: ChildGuard(Some(child)) })
    }

    fn send(&mut self, msg: &Value) -> Result<(), &'static str> {
        let line = format!("{msg}\n");
        self.stdin.write_all(line.as_bytes()).and_then(|()| self.stdin.flush()).map_err(|_| "busy")
    }

    fn wait_response(&mut self, expected_id: i64) -> Result<Value, &'static str> {
        loop {
            let now = Instant::now();
            if now >= self.deadline {
                return Err("busy");
            }
            let msg = self.rx.recv_timeout(self.deadline - now).map_err(|_| "busy")?;
            if msg.get("id").and_then(Value::as_i64) == Some(expected_id) {
                if msg.get("error").is_some() {
                    return Err("busy");
                }
                return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
            }
        }
    }

    fn initialize(&mut self) -> Result<(), &'static str> {
        let init = json!({
            "id": 1,
            "method": "initialize",
            "params": {
                "clientInfo": {"name": "lico", "title": "Lico", "version": env!("CARGO_PKG_VERSION")},
                "capabilities": {"experimentalApi": true}
            }
        });
        self.send(&init)?;
        let _ = self.wait_response(1)?;
        self.send(&json!({"method": "initialized"}))
    }

    fn read_rate_limits(&mut self, id: i64, key: &str) -> Result<(), &'static str> {
        self.send(&json!({
            "id": id,
            "method": "account/rateLimits/read",
            "params": {"excludeResetCreditDetails": false}
        }))?;
        let res = self.wait_response(id)?;
        crate::quota::observe_codex(key, &res);
        Ok(())
    }
}

fn codex_read_limits(shared: &Arc<Shared>, account: Option<&str>) -> Result<(), &'static str> {
    let key = crate::quota::session_key("codex", account);
    let mut rpc = CodexRpc::spawn(shared, account)?;
    rpc.initialize()?;
    rpc.read_rate_limits(2, &key)
}

fn codex_consume_reset(shared: &Arc<Shared>, account: Option<&str>, credit_id: Option<&str>) -> Result<String, &'static str> {
    let key = crate::quota::session_key("codex", account);
    let mut rpc = CodexRpc::spawn(shared, account)?;
    rpc.initialize()?;
    let mut params = Map::new();
    params.insert("idempotencyKey".into(), json!(uuid_v4()));
    if let Some(cid) = credit_id {
        params.insert("creditId".into(), json!(cid));
    }
    rpc.send(&json!({
        "id": 2,
        "method": "account/rateLimitResetCredit/consume",
        "params": Value::Object(params)
    }))?;
    let res = rpc.wait_response(2)?;
    let outcome = res
        .get("outcome")
        .and_then(Value::as_str)
        .filter(|o| VALID_OUTCOMES.contains(o))
        .ok_or("busy")?
        .to_string();
    // Immediately re-read rate limits and reset credits on the same connection.
    let _ = rpc.read_rate_limits(3, &key);
    Ok(outcome)
}

/// Refreshes official provider quota and reset credit telemetry for `provider` (and optional `account`).
pub fn refresh_op(shared: &Arc<Shared>, request: &Map<String, Value>) -> Reply {
    let provider = request.get("provider").and_then(Value::as_str).filter(|p| valid_provider(p)).ok_or("bad_request")?;
    let account = request.get("account").and_then(Value::as_str);
    validate_account(shared, provider, account)?;
    match provider {
        "codex" => {
            if let Some(id) = account {
                codex_read_limits(shared, Some(id))?;
            } else {
                for target in codex_targets(shared, "codex", None) {
                    let _ = codex_read_limits(shared, target.as_deref());
                }
            }
        }
        "agy" => {
            for target in codex_targets(shared, "agy", account) {
                crate::limits::ask_agy_sync(shared, target.as_deref());
            }
        }
        "claude" => {
            // Claude quota is observed from running sessions via `get_usage` / `rate_limit_event`.
        }
        _ => return Err("bad_request"),
    }
    Ok(obj(json!({"limits": crate::limits::json(shared)})))
}

/// Consumes one official provider reset credit when supported by the provider (`codex` only).
pub fn reset_op(shared: &Arc<Shared>, request: &Map<String, Value>) -> Reply {
    let provider = request.get("provider").and_then(Value::as_str).filter(|p| valid_provider(p)).ok_or("bad_request")?;
    let account = request.get("account").and_then(Value::as_str);
    let credit_id = request.get("credit_id").and_then(Value::as_str);
    if credit_id.is_some_and(|cid| !valid_credit_id(cid)) {
        return Err("bad_request");
    }
    validate_account(shared, provider, account)?;
    if provider != "codex" {
        return Err("provider_reset_unsupported");
    }
    if let Some(id) = account {
        let is_remote = crate::accounts::of(shared).lock().unwrap().ssh_host(id).is_some();
        if is_remote {
            return Err("provider_reset_unsupported");
        }
    }
    let outcome = codex_consume_reset(shared, account, credit_id)?;
    Ok(obj(json!({"outcome": outcome, "limits": crate::limits::json(shared)})))
}

fn bg_attempts() -> &'static Mutex<HashMap<String, u64>> {
    static ATTEMPTS: OnceLock<Mutex<HashMap<String, u64>>> = OnceLock::new();
    ATTEMPTS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Pure gate deciding whether a gentle background quota refresh should run for `(provider, entry)`.
/// Enforces a strict cooldown via `last_attempt` so incomplete entries are never hammered.
pub(crate) fn needs_bg_refresh(
    provider: &str,
    entry: Option<&lico_host_guard::quota::QuotaEntry>,
    now: u64,
    last_attempt: Option<u64>,
    interval_secs: u64,
) -> bool {
    if last_attempt.is_some_and(|at| now.saturating_sub(at) < interval_secs) {
        return false;
    }
    if provider == "claude" {
        return false;
    }
    match entry {
        None => true,
        Some(e) if now.saturating_sub(e.updated_at) >= interval_secs => true,
        Some(e) if provider == "codex" && e.reset_credits_available.is_none() => true,
        Some(e) if provider == "agy" && e.third_party_weekly_remaining_pct.is_none() && e.third_party_short_remaining_pct.is_none() => true,
        Some(_) => false,
    }
}

static CODEX_PING: OnceLock<fn(&Shared, Option<&str>) -> bool> = OnceLock::new();

/// Registers the live-session Codex rate-limits ping callback from the host root (keeps `codex` out of the module graph cycle).
pub fn register_codex_ping(f: fn(&Shared, Option<&str>) -> bool) {
    let _ = CODEX_PING.set(f);
}

fn bg_refresh_one(shared: &Arc<Shared>, provider: &str, account: Option<&str>) -> bool {
    if !matches!(provider, "codex" | "agy") {
        return false;
    }
    if let Some(id) = account {
        if crate::accounts::of(shared).lock().unwrap().ssh_host(id).is_some() {
            return false;
        }
    }
    let key = crate::quota::session_key(provider, account);
    let now = crate::session::now_secs();
    {
        let mut attempts = bg_attempts().lock().unwrap_or_else(|e| e.into_inner());
        let cached = crate::quota::entry(&key);
        let last = attempts.get(&key).copied();
        if !needs_bg_refresh(provider, cached.as_ref(), now, last, BG_INTERVAL_SECS) {
            return false;
        }
        attempts.insert(key, now);
    }
    match provider {
        "codex" => {
            if CODEX_PING.get().is_some_and(|ping| ping(shared, account)) {
                true
            } else {
                codex_read_limits(shared, account).is_ok()
            }
        }
        "agy" => crate::limits::ask_agy_sync(shared, account),
        _ => false,
    }
}

fn bg_targets(shared: &Shared) -> Vec<(&'static str, Option<String>)> {
    let all_accts = crate::accounts::of(shared).lock().unwrap().list_snapshot();
    let sessions = shared.sessions.read().unwrap().clone();
    let mut running: Vec<(&'static str, Option<String>)> = Vec::new();
    for session in sessions {
        let s = session.lock().unwrap();
        if s.state == State::Running && matches!(s.provider, "codex" | "agy") {
            running.push((s.provider, s.account.clone()));
        }
    }
    let mut targets = Vec::new();
    for provider in ["codex", "agy"] {
        for acct in all_accts.iter().filter(|a| a.provider == provider && a.ssh_host.is_none()) {
            let known = crate::signin::known(&acct.id);
            if known == Some(false) {
                continue;
            }
            let eligible = if provider == "codex" {
                known == Some(true)
                    || running.iter().any(|(p, a)| *p == provider && a.as_deref() == Some(acct.id.as_str()))
                    || crate::quota::entry(&acct.id).is_some()
            } else {
                true
            };
            if eligible {
                targets.push((provider, Some(acct.id.clone())));
            }
        }
        let unbound_running = running.iter().any(|(p, a)| *p == provider && a.is_none());
        let unbound_known = crate::quota::entry(&crate::quota::session_key(provider, None)).is_some();
        if unbound_running || unbound_known {
            targets.push((provider, None));
        }
    }
    targets
}

fn bg_refresh_pass(shared: &Arc<Shared>) {
    let targets = bg_targets(shared);
    let last_idx = targets.len().saturating_sub(1);
    for (idx, (provider, account)) in targets.into_iter().enumerate() {
        let Some(_pass) = lico_procs::DOORS.enter() else { lico_procs::rest() };
        if bg_refresh_one(shared, provider, account.as_deref()) && idx < last_idx {
            std::thread::sleep(BG_STAGGER);
        }
    }
}

/// Gently pre-warms cached quota/reset data for one local account on a low-priority thread.
pub fn prewarm_account(shared: &Arc<Shared>, provider: &str, account: Option<String>) {
    if !matches!(provider, "codex" | "agy") {
        return;
    }
    if let Some(ref id) = account {
        if crate::accounts::of(shared).lock().unwrap().ssh_host(id).is_some() {
            return;
        }
    }
    let shared = shared.clone();
    let provider = provider.to_string();
    let _ = std::thread::Builder::new().name("quota-prewarm".into()).spawn(move || {
        lico_search::lower_priority();
        let Some(_pass) = lico_procs::DOORS.enter() else { lico_procs::rest() };
        let _ = bg_refresh_one(&shared, &provider, account.as_deref());
    });
}

/// Starts the single low-priority periodic background quota refresh daemon (`2s` settle, then every `15m`).
pub fn start_background_refresh(shared: &Arc<Shared>) {
    let shared = shared.clone();
    let _ = std::thread::Builder::new().name("quota-bg".into()).spawn(move || {
        lico_search::lower_priority();
        std::thread::sleep(BG_STARTUP_DELAY);
        loop {
            {
                let Some(_pass) = lico_procs::DOORS.enter() else { lico_procs::rest() };
                bg_refresh_pass(&shared);
            }
            let mut waited = Duration::ZERO;
            while waited < Duration::from_secs(BG_INTERVAL_SECS) {
                std::thread::sleep(BG_SLEEP_STEP);
                let Some(_pass) = lico_procs::DOORS.enter() else { lico_procs::rest() };
                waited += BG_SLEEP_STEP;
            }
        }
    });
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/quota_ops_tests.rs"]
mod tests;

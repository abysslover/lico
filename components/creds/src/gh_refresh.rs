//! Host-side auto-refresh helper for `gh:_refreshable:<host>` keyring entries (`M33-P85`).
//!
//! Keeps the sandbox strictly read-only: when the keyring gate observes an expiring plaintext
//! `gh` refreshable token record (and the paired `gh:<host>` service is also allowed), the host
//! serializes refreshes across processes via `flock` on a private lock file, enforces a cooldown,
//! and runs `gh auth status --hostname <host>` cleanly without interrupting rotating token writes.

use std::any::Any;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use lico_os::fd::AsRawFd;
use lico_os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use serde_json::Value;

use crate::dbus::wipe;

/// Matches `gh`'s own `refreshExpiryLeeway = 10 * time.Minute` (`cli/cli` `v2.108.0`).
pub const SKEW_SECS: i64 = 600;
/// Minimum seconds between refresh attempts per host.
pub const COOLDOWN_SECS: u64 = 60;
/// Bounded wait for `gh auth status` without killing a rotating refresh mid-flight.
pub const REFRESH_WAIT_SECS: u64 = 60;

const SERVICE_PREFIX: &str = "gh:_refreshable:";
const GO_KEYRING_B64_PREFIX: &str = "go-keyring-base64:";
const MAX_HOST_LEN: usize = 253;

const FORWARD_ENV: &[&str] = &[
    "PATH",
    "DBUS_SESSION_BUS_ADDRESS",
    "XDG_RUNTIME_DIR",
    "HOME",
    "GH_CONFIG_DIR",
    "XDG_CONFIG_HOME",
    "XDG_STATE_HOME",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "NO_PROXY",
    "https_proxy",
    "http_proxy",
    "no_proxy",
    "ALL_PROXY",
    "all_proxy",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
];

extern "C" {
    fn flock(fd: i32, operation: i32) -> i32;
}

/// Extracts and validates `<host>` from `gh:_refreshable:<host>`.
pub fn refreshable_host(service: &str) -> Option<&str> {
    let host = service.strip_prefix(SERVICE_PREFIX)?;
    if host.is_empty() || host.len() > MAX_HOST_LEN || host == "." || host.starts_with('-') || host.contains("..") {
        return None;
    }
    if !host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-')) {
        return None;
    }
    Some(host)
}

/// Collision-free filename component for a validated host.
fn sanitized_host(host: &str) -> String {
    let mut out = String::with_capacity(host.len());
    for b in host.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'-' => out.push(b as char),
            b'_' => out.push_str("__"),
            b':' => out.push_str("_c"),
            _ => {
                use std::fmt::Write;
                let _ = write!(out, "_{b:02x}");
            }
        }
    }
    out
}

fn b64_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Standard base64 decoder (ignores ASCII `\r`/`\n` like Go's `base64.StdEncoding`).
/// Wipes partial output on any decode error.
fn decode_base64(input: &[u8]) -> Option<Vec<u8>> {
    let mut clean: Vec<u8> = input.iter().copied().filter(|b| !matches!(b, b'\r' | b'\n')).collect();
    if clean.is_empty() || !clean.len().is_multiple_of(4) {
        wipe(&mut clean);
        return None;
    }
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    let chunks = clean.chunks_exact(4);
    let last_idx = chunks.len() - 1;
    for (idx, chunk) in chunks.enumerate() {
        let pad = if chunk[2] == b'=' {
            if idx != last_idx || chunk[3] != b'=' {
                wipe(&mut out);
                wipe(&mut clean);
                return None;
            }
            2
        } else if chunk[3] == b'=' {
            if idx != last_idx {
                wipe(&mut out);
                wipe(&mut clean);
                return None;
            }
            1
        } else {
            0
        };
        let (Some(a), Some(b)) = (b64_val(chunk[0]), b64_val(chunk[1])) else {
            wipe(&mut out);
            wipe(&mut clean);
            return None;
        };
        let c = if pad < 2 {
            let Some(v) = b64_val(chunk[2]) else {
                wipe(&mut out);
                wipe(&mut clean);
                return None;
            };
            v
        } else {
            0
        };
        let d = if pad == 0 {
            let Some(v) = b64_val(chunk[3]) else {
                wipe(&mut out);
                wipe(&mut clean);
                return None;
            };
            v
        } else {
            0
        };
        let triple = (u32::from(a) << 18) | (u32::from(b) << 12) | (u32::from(c) << 6) | u32::from(d);
        out.push((triple >> 16) as u8);
        if pad < 2 {
            out.push((triple >> 8) as u8);
        }
        if pad == 0 {
            out.push(triple as u8);
        }
    }
    wipe(&mut clean);
    Some(out)
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Howard Hinnant's Gregorian calendar conversion to days since 1970-01-01.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400) as u64;
    let m = u64::from(month);
    let d = u64::from(day);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe as i64 - 719468
}

fn parse_digits(bytes: &[u8], start: usize, len: usize) -> Option<u32> {
    let slice = bytes.get(start..start + len)?;
    let mut val = 0u32;
    for &b in slice {
        if !b.is_ascii_digit() {
            return None;
        }
        val = val.checked_mul(10)?.checked_add(u32::from(b - b'0'))?;
    }
    Some(val)
}

/// Parses an RFC3339 / RFC3339Nano timestamp into Unix epoch seconds.
pub fn parse_rfc3339_unix(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    if b.len() < 20 {
        return None;
    }
    if b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b't') || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let year = i64::from(parse_digits(b, 0, 4)?);
    let month = parse_digits(b, 5, 2)?;
    let day = parse_digits(b, 8, 2)?;
    let hour = parse_digits(b, 11, 2)?;
    let minute = parse_digits(b, 14, 2)?;
    let second = parse_digits(b, 17, 2)?;
    if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let mut pos = 19;
    if b.get(pos) == Some(&b'.') {
        pos += 1;
        let frac_start = pos;
        while b.get(pos).is_some_and(u8::is_ascii_digit) {
            pos += 1;
        }
        if pos == frac_start {
            return None;
        }
    }
    let offset_secs = match b.get(pos)? {
        b'Z' | b'z' if pos + 1 == b.len() => 0i64,
        sign @ (b'+' | b'-') if pos + 6 == b.len() && b[pos + 3] == b':' => {
            let oh = parse_digits(b, pos + 1, 2)?;
            let om = parse_digits(b, pos + 4, 2)?;
            if oh > 23 || om > 59 {
                return None;
            }
            let mag = i64::from(oh) * 3600 + i64::from(om) * 60;
            if *sign == b'+' { mag } else { -mag }
        }
        _ => return None,
    };
    let days = days_from_civil(year, month, day);
    let day_secs = i64::from(hour) * 3600 + i64::from(minute) * 60 + i64::from(second);
    days.checked_mul(86_400)?.checked_add(day_secs)?.checked_sub(offset_secs)
}

fn wipe_json_strings(value: &mut Value) {
    match value {
        Value::String(s) => {
            // SAFETY: replacing UTF-8 bytes with 0x00 leaves valid UTF-8.
            let bytes = unsafe { s.as_bytes_mut() };
            wipe(bytes);
        }
        Value::Array(items) => {
            for item in items {
                wipe_json_strings(item);
            }
        }
        Value::Object(map) => {
            for (_, v) in map.iter_mut() {
                wipe_json_strings(v);
            }
        }
        _ => {}
    }
}

/// Returns `true` when `secret` is a valid `gh` refreshable token record that expires within
/// `skew_secs` of `now_unix` (or lacks/nulls `expires_at`). Fail-safe `false` on malformed input.
pub fn needs_refresh(secret: &[u8], now_unix: i64, skew_secs: i64) -> bool {
    let mut decoded = None;
    let json_bytes: &[u8] = if let Some(rest) = secret.strip_prefix(GO_KEYRING_B64_PREFIX.as_bytes()) {
        let Some(buf) = decode_base64(rest) else {
            return false;
        };
        decoded = Some(buf);
        decoded.as_deref().unwrap_or(&[])
    } else {
        secret
    };
    let parsed = serde_json::from_slice::<Value>(json_bytes);
    if let Some(buf) = decoded.as_mut() {
        wipe(buf);
    }
    let Ok(mut value) = parsed else {
        return false;
    };
    let result = match value.as_object() {
        Some(map) => {
            let has_access = map.get("access_token").and_then(Value::as_str).is_some();
            let has_refresh = map.get("refresh_token").and_then(Value::as_str).is_some();
            if !has_access || !has_refresh {
                false
            } else {
                match map.get("expires_at") {
                    None | Some(Value::Null) => true,
                    Some(Value::String(s)) => parse_rfc3339_unix(s).is_some_and(|exp| now_unix.saturating_add(skew_secs) >= exp),
                    Some(Value::Number(n)) => n.as_i64().is_some_and(|exp| now_unix.saturating_add(skew_secs) >= exp),
                    Some(_) => false,
                }
            }
        }
        None => false,
    };
    wipe_json_strings(&mut value);
    result
}

/// Injectable refresh coordinator used by `gate::serve_with_refresh`.
pub trait GhRefresh {
    fn now_unix(&self) -> i64;
    /// Acquires an exclusive per-host lock. Returning `None` skips refresh safely.
    fn lock_host(&mut self, host: &str) -> Option<Box<dyn Any>>;
    /// Runs the host-side refresh while the caller holds the lock returned by `lock_host`.
    fn try_refresh(&mut self, host: &str) -> bool;
}

/// Production host refresher backed by per-host `flock`, cooldown file, and `gh auth status`.
pub struct HostGhRefresher {
    data_dir: PathBuf,
    cooldown_secs: u64,
    program: PathBuf,
    wait_secs: u64,
}

impl HostGhRefresher {
    pub fn new(data_dir: &Path) -> Self {
        Self::with_cooldown(data_dir, COOLDOWN_SECS)
    }

    pub fn with_cooldown(data_dir: &Path, cooldown_secs: u64) -> Self {
        Self {
            data_dir: data_dir.to_path_buf(),
            cooldown_secs,
            program: PathBuf::from("gh"),
            wait_secs: REFRESH_WAIT_SECS,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_program(data_dir: &Path, cooldown_secs: u64, program: PathBuf, wait_secs: u64) -> Self {
        Self {
            data_dir: data_dir.to_path_buf(),
            cooldown_secs,
            program,
            wait_secs,
        }
    }

    fn ensure_dir(&self) -> std::io::Result<()> {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&self.data_dir)?;
        lico_os::restrict_private(&self.data_dir);
        Ok(())
    }

    fn lock_path(&self, host: &str) -> PathBuf {
        self.data_dir.join(format!(".gh-refresh-{}.lock", sanitized_host(host)))
    }

    fn ts_path(&self, host: &str) -> PathBuf {
        self.data_dir.join(format!(".gh-refresh-{}.ts", sanitized_host(host)))
    }

    fn check_and_mark_cooldown(&self, host: &str, now: i64) -> bool {
        let path = self.ts_path(host);
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(last) = raw.trim().parse::<i64>() {
                if now >= last && now.saturating_sub(last) < self.cooldown_secs as i64 {
                    return false;
                }
            }
        }
        write_cooldown_ts(&path, now)
    }
}

fn write_cooldown_ts(path: &Path, ts: i64) -> bool {
    let Ok(mut file) = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path) else {
        return false;
    };
    lico_os::restrict_private(path);
    file.write_all(ts.to_string().as_bytes()).is_ok() && file.sync_all().is_ok()
}

fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

impl GhRefresh for HostGhRefresher {
    fn now_unix(&self) -> i64 {
        unix_now()
    }

    fn lock_host(&mut self, host: &str) -> Option<Box<dyn Any>> {
        refreshable_host(&format!("{SERVICE_PREFIX}{host}"))?;
        self.ensure_dir().ok()?;
        let path = self.lock_path(host);
        let file = std::fs::OpenOptions::new().write(true).create(true).truncate(false).mode(0o600).open(&path).ok()?;
        lico_os::restrict_private(&path);
        if unsafe { flock(file.as_raw_fd(), 2) } != 0 {
            return None;
        }
        Some(Box::new(file))
    }

    fn try_refresh(&mut self, host: &str) -> bool {
        if refreshable_host(&format!("{SERVICE_PREFIX}{host}")).is_none() {
            return false;
        }
        if self.ensure_dir().is_err() {
            return false;
        }
        let now = self.now_unix();
        if !self.check_and_mark_cooldown(host, now) {
            return false;
        }
        use lico_os::Bare;
        let mut cmd = Command::new(&self.program);
        cmd.args(["auth", "status", "--hostname", host])
            .env_bare()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        for key in FORWARD_ENV {
            if let Some(value) = std::env::var_os(key) {
                cmd.env(key, value);
            }
        }
        cmd.env("GH_PROMPT_DISABLED", "1")
            .env("BROWSER", "false")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env_remove("GH_TOKEN")
            .env_remove("GITHUB_TOKEN")
            .env_remove("GH_ENTERPRISE_TOKEN")
            .env_remove("GITHUB_ENTERPRISE_TOKEN");
        let Ok(mut child) = cmd.spawn() else {
            return false;
        };
        let ts_path = self.ts_path(host);
        let deadline = Instant::now() + Duration::from_secs(self.wait_secs);
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    write_cooldown_ts(&ts_path, unix_now());
                    return status.success();
                }
                Ok(None) => {
                    if Instant::now() >= deadline {
                        // Never kill mid-flight: interrupting a rotating refresh can lose the credential.
                        // Extend cooldown past the wait window and reap the child asynchronously so it
                        // cannot become a zombie or race a duplicate refresh.
                        write_cooldown_ts(&ts_path, unix_now());
                        let _ = std::thread::Builder::new().name("gh-refresh-reap".into()).spawn(move || {
                            let _ = child.wait();
                            write_cooldown_ts(&ts_path, unix_now());
                        });
                        return false;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(_) => return false,
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/components/creds/unit/gh_refresh_tests.rs"]
mod tests;

//! Host-side generic sandbox runner (`M29-P03`, `SBX-01..04`):
//! - Reads profiles strictly from owner-only `<state_dir>/sandboxes.json`.
//! - Validates job/profile IDs, network modes, and traversal-free relative paths.
//! - Executes positional CLI subcommands under a sanitized environment, bounded timeouts/output caps,
//!   concurrency limits (`<= 4` concurrent `run` jobs), and process-group teardown.

pub mod config;
pub mod exec;
pub mod parse;

pub use config::{find_profile, load_profiles, Profile, CONFIG_FILE};
pub use exec::{clean, inspect, list, new_job, pull, push, run_job, stop_all, RunOutput, MAX_CONCURRENT_RUNS, MAX_STDERR_BYTES, MAX_STDOUT_BYTES};
pub use parse::{parse_inspect, parse_list, InspectData, JobRow};

use std::path::Path;

/// Errors returned by `lico-sandbox-runner`, mapped 1:1 to protocol v1 error words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    ConfigInsecure,
    ConfigInvalid,
    RunnerInvalid,
    UnknownProfile,
    BadRequest,
    Busy,
    Timeout,
    SpawnFailed,
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Error::ConfigInsecure => "config_insecure",
            Error::ConfigInvalid => "config_invalid",
            Error::RunnerInvalid => "runner_invalid",
            Error::UnknownProfile => "unknown_profile",
            Error::BadRequest => "bad_request",
            Error::Busy => "busy",
            Error::Timeout => "timeout",
            Error::SpawnFailed => "runner_failed",
        }
    }
}

/// Validates a sandbox profile ID or job ID (`^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$`).
pub fn valid_id(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 {
        return false;
    }
    bytes[0].is_ascii_alphanumeric() && bytes[1..].iter().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Validates network mode (`off`, `allowlist`, or `web`).
pub fn valid_net(text: &str) -> bool {
    matches!(text, "off" | "allowlist" | "web")
}

/// Validates interactive TUI mode (`tui` or `shell`).
pub fn valid_tui_mode(text: &str) -> bool {
    matches!(text, "tui" | "shell")
}

/// Validates a relative path with no leading `/`, no NUL/control bytes, and no `.` / `..` components.
pub fn valid_rel_path(text: &str) -> bool {
    if text.is_empty() || text.len() > 256 || text.starts_with('/') || text.starts_with('\\') {
        return false;
    }
    if text.chars().any(|c| c == '\0' || c.is_control()) {
        return false;
    }
    !text.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..") && !text.contains('\\')
}

/// POSIX single-quote wrapper (`'` escaped as `'\''`).
pub fn posix_quote(arg: &str) -> String {
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('\'');
    for ch in arg.chars() {
        if ch == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

/// Builds the POSIX-quoted command string for opening an interactive TUI/shell inside a Terminal tab.
pub fn build_tui_cmd(runner: &Path, job_id: &str, mode: &str, net: Option<&str>) -> Result<String, Error> {
    if !runner.is_absolute() || !valid_id(job_id) || !valid_tui_mode(mode) {
        return Err(Error::BadRequest);
    }
    if let Some(n) = net {
        if !valid_net(n) {
            return Err(Error::BadRequest);
        }
    }
    let runner_str = runner.to_str().ok_or(Error::RunnerInvalid)?;
    let mut cmd = format!("{} {} {}", posix_quote(runner_str), posix_quote(mode), posix_quote(job_id));
    if let Some(n) = net {
        cmd.push_str(" --net ");
        cmd.push_str(&posix_quote(n));
    }
    Ok(cmd)
}

#[cfg(test)]
#[path = "../../../tests/components/sandbox-runner/unit/tests.rs"]
mod tests;

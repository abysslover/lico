//! The discovery on an ssh host (`M12-P02`): the search of `lico_far::llm`, run there by the program `lico-far` with its own time budget (the 4 s default of a remote
//! operation is too short for many ports) and the output capped. Every way it can fail is a word, never a hang: the host cannot be reached, it cannot run the program, it
//! outlasts the budget, it answers with more text than the cap; a process table that cannot be read is an answer with `supported: false`, which is not a failure.

use serde_json::Value;

use lico_core::core::{Reply, Shared};

use crate::far::Way;

/// The time the whole ssh call may take; the program there gets four seconds less. `LICO_LLM_SSH_SECS` shortens it (for the tests only).
fn call_secs() -> u64 {
    static SECS: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *SECS.get_or_init(|| std::env::var("LICO_LLM_SSH_SECS").ok().and_then(|v| v.parse().ok()).filter(|n| (1..=120).contains(n)).unwrap_or(20))
}

const OUTPUT_CAP: usize = 128 * 1024;

/// The reply of the program there as the host gives it: the line `LICO_JSON=` of its output, with the host's name put in.
fn parse(stdout: &str, host: &str) -> Reply {
    for line in stdout.lines() {
        let line = line.trim_end_matches('\r');
        if line.starts_with("LICO_ERR=") {
            return Err("remote_failed");
        }
        if let Some(raw) = line.strip_prefix("LICO_JSON=") {
            return match serde_json::from_str::<Value>(raw) {
                Ok(Value::Object(mut reply)) if reply.get("endpoints").is_some_and(Value::is_array) && reply.get("supported").is_some_and(Value::is_boolean) => {
                    reply.insert("host".into(), Value::String(host.to_string()));
                    Ok(reply)
                }
                _ => Err("remote_failed"),
            };
        }
    }
    Err("remote_failed")
}

/// `llm.discover` for the ssh host `host`.
pub fn discover(shared: &Shared, host: &str, all_users: bool) -> Reply {
    if !crate::ssh::valid_ssh_host(host) {
        return Err("bad_request");
    }
    // the process table of the remote machine: `/proc`, or, for a test, a folder of its own for this host under the folder the host was given
    let root = match super::set_root() {
        Some(base) => base.join(host).to_string_lossy().into_owned(),
        None => "/proc".to_string(),
    };
    let secs = call_secs();
    let inner = secs.saturating_sub(4).max(1).to_string();
    let all = if all_users { "1" } else { "0" };
    let (ok, stdout) = Way::to(shared, host)?.ask(&["llm", &root, all, &inner], None, OUTPUT_CAP, secs)?;
    if stdout.len() >= OUTPUT_CAP {
        return Err("remote_output_too_large");
    }
    if !ok && !stdout.contains("LICO_") {
        return Err("remote_failed");
    }
    parse(&stdout, host)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_output_is_read_by_its_marker_and_the_host_is_put_in() {
        let ok = parse("noise\nLICO_JSON={\"supported\":true,\"endpoints\":[],\"host\":null}\n", "gpu-box").unwrap();
        assert_eq!(ok["host"], "gpu-box");
        assert_eq!(parse("LICO_ERR=other\n", "h").unwrap_err(), "remote_failed");
        assert_eq!(parse("", "h").unwrap_err(), "remote_failed");
        assert_eq!(parse("LICO_JSON={\"supported\":true}\n", "h").unwrap_err(), "remote_failed", "no endpoints: not an answer");
        assert_eq!(parse("LICO_JSON=not json\n", "h").unwrap_err(), "remote_failed");
    }
}

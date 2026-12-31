//! What is left of the person's limits, for the last line of the window (M31-P16): one entry for each account, and one for a program that runs without an account of Lico's. Claude and Codex say
//! their limits in the conversation; agy says them only to its own command (`agy usage`), which is asked here after a turn, seldom, and never waited for.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lico_agy::Agy;
use serde_json::{json, Value};

use crate::core::Shared;
use crate::session::State;

const PROGRAMS: [&str; 3] = ["claude", "codex", "agy"];
/// The answer of agy is good for this long, and is waited for this long.
const AGAIN: Duration = Duration::from_secs(300);
const WAIT: Duration = Duration::from_secs(25);
const REFRESH_WAIT: Duration = Duration::from_secs(12);

static ASKED: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
static REGISTERED_AGY: Mutex<Option<Arc<Agy>>> = Mutex::new(None);

/// Asks agy for the limits of the account (none: the person's own sign-in), in the background, unless it was asked a short while ago.
pub fn ask_agy(agy: &Arc<Agy>, account: Option<&str>, home: Option<PathBuf>) {
    *REGISTERED_AGY.lock().unwrap_or_else(|e| e.into_inner()) = Some(agy.clone());
    let key = crate::quota::session_key("agy", account);
    {
        let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        let asked = asked.get_or_insert_with(HashMap::new);
        if asked.get(&key).is_some_and(|at| at.elapsed() < AGAIN) {
            return;
        }
        asked.insert(key.clone(), Instant::now());
    }
    let agy = agy.clone();
    std::thread::spawn(move || {
        if let Some(said) = agy.usage(home.as_deref(), WAIT) {
            crate::quota::observe_agy(&key, &said);
        }
    });
}

/// Synchronously asks `agy usage --json` for the given account (bypassing the 5-minute background throttle).
pub fn ask_agy_sync(shared: &Shared, account: Option<&str>) -> bool {
    let key = crate::quota::session_key("agy", account);
    let home = match account {
        Some(id) => match crate::accounts::of(shared).lock().unwrap().homes(id) {
            Some(h) => Some(h.home),
            None => return false,
        },
        None => None,
    };
    let agy = REGISTERED_AGY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_else(|| Arc::new(Agy::new(crate::signin::agy_program(), Vec::new())));
    {
        let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        asked.get_or_insert_with(HashMap::new).insert(key.clone(), Instant::now());
    }
    if let Some(said) = agy.usage(home.as_deref(), REFRESH_WAIT) {
        crate::quota::observe_agy(&key, &said);
        true
    } else {
        false
    }
}

/// The entries in the order of the programs: `provider`, `account` and `label` when it is an account, and `usage` (null until the program said its limits).
pub fn json(shared: &Shared) -> Value {
    let accounts = crate::accounts::of(shared).lock().unwrap().entries();
    let runs_alone: Vec<&'static str> = shared.sessions.read().unwrap().iter().map(|s| s.lock().unwrap()).filter(|s| s.state == State::Running && s.account.is_none()).map(|s| s.provider).collect();
    let mut all = Vec::new();
    for provider in PROGRAMS {
        let own: Vec<Value> = accounts.iter().filter(|a| a["provider"] == provider).map(|a| json!({"provider": provider, "account": a["account"], "label": a["label"], "usage": crate::quota::usage_json(a["account"].as_str().unwrap_or(""))})).collect();
        let usage = crate::quota::usage_json(&crate::quota::session_key(provider, None));
        if runs_alone.contains(&provider) || (own.is_empty() && !usage.is_null()) {
            all.push(json!({"provider": provider, "usage": usage}));
        }
        all.extend(own);
    }
    Value::Array(all)
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/limits_tests.rs"]
mod tests;

//! Non-blocking administrator Fleet Controls (`M33-P75`): Pause all sessions, resource-throttled
//! batched Renew all sessions, quota-aware Continue stopped sessions, Fleet status, and Cancel fleet job.
//! Every host RPC runs asynchronously via `spawn_host_call` so the `winit` event loop never blocks.

use serde_json::{json, Value};

use super::jobs::AsyncJob;
use super::App;

const FLEET_TIMEOUT_S: u64 = 15;

impl App {
    /// Interrupts all busy active unarchived sessions (`fleet.pause`).
    pub(crate) fn fleet_pause_all(&mut self) {
        self.ui.flash = Some("Pausing all active sessions...".into());
        self.dirty = true;
        self.spawn_host_call(json!({"op": "fleet.pause"}), FLEET_TIMEOUT_S, |_| AsyncJob::Fleet { op: "fleet.pause" });
    }

    /// Starts a resource-throttled batched renew across active unarchived sessions (`fleet.renew`).
    pub(crate) fn fleet_renew_all(&mut self) {
        self.ui.flash = Some("Starting batched renew for active sessions...".into());
        self.dirty = true;
        self.spawn_host_call(
            json!({"op": "fleet.renew", "batch_size": 1, "gap_ms": 2000}),
            FLEET_TIMEOUT_S,
            |_| AsyncJob::Fleet { op: "fleet.renew" },
        );
    }

    /// Continues quota/limit/error-stopped sessions in the healthiest available provider (`fleet.continue_stopped`).
    pub(crate) fn fleet_continue_stopped(&mut self) {
        self.ui.flash = Some("Checking stopped sessions...".into());
        self.dirty = true;
        self.spawn_host_call(
            json!({"op": "fleet.continue_stopped", "to": "auto", "batch_size": 1, "gap_ms": 2000}),
            FLEET_TIMEOUT_S,
            |_| AsyncJob::Fleet { op: "fleet.continue_stopped" },
        );
    }

    /// Fetches live fleet batch progress (`fleet.status`).
    pub(crate) fn fleet_status(&mut self) {
        self.ui.flash = Some("Checking fleet status...".into());
        self.dirty = true;
        self.spawn_host_call(json!({"op": "fleet.status"}), FLEET_TIMEOUT_S, |_| AsyncJob::Fleet { op: "fleet.status" });
    }

    /// Requests cancellation of any active fleet batch job (`fleet.cancel`).
    pub(crate) fn fleet_cancel(&mut self) {
        self.ui.flash = Some("Cancelling fleet job...".into());
        self.dirty = true;
        self.spawn_host_call(json!({"op": "fleet.cancel"}), FLEET_TIMEOUT_S, |_| AsyncJob::Fleet { op: "fleet.cancel" });
    }

    /// Handles asynchronous replies for all `fleet.*` operations and updates the flash banner.
    pub(crate) fn on_fleet_done(&mut self, op: &'static str, reply: Value) {
        if reply["ok"] != json!(1) {
            let msg = match reply["error"].as_str() {
                Some("busy") => "Fleet: another fleet job is already running.".into(),
                Some("no_target_provider") => "Fleet: no healthy target provider with remaining quota is available.".into(),
                Some("option_unavailable") if op == "fleet.continue_stopped" => "Fleet: no healthy target provider with remaining quota is available.".into(),
                Some(code) => format!("Fleet: {}.", lico_gui_primitives::words::clause(code)),
                None => "Fleet: the host did not answer.".into(),
            };
            self.ui.flash = Some(msg);
            self.dirty = true;
            return;
        }
        self.send("{\"op\":\"status\"}");
        self.ui.flash = Some(format_fleet_reply(op, &reply));
        self.dirty = true;
    }
}

pub(crate) fn format_fleet_reply(op: &str, reply: &Value) -> String {
    let status = reply["status"].as_str().unwrap_or("");
    if status == "pending" {
        let id = reply["approval_id"].as_i64().unwrap_or(0);
        return format!("Fleet: awaiting approval (request {id}).");
    }
    match op {
        "fleet.pause" => {
            let total = reply["total"].as_u64().unwrap_or(0);
            if total == 0 {
                return "Pause all: no active sessions to pause.".into();
            }
            let interrupted = reply["interrupted"].as_u64().unwrap_or(0);
            let idle = reply["already_idle"].as_u64().unwrap_or(0);
            format!("Pause all: {interrupted} interrupted, {idle} already idle ({total} total).")
        }
        "fleet.renew" => {
            let total = reply["total"].as_u64().or_else(|| reply["target_count"].as_u64()).unwrap_or(0);
            if status == "no_targets" || total == 0 {
                "Renew all: no active sessions to renew.".into()
            } else {
                format!("Renew all: started for {total} sessions (batched).")
            }
        }
        "fleet.continue_stopped" => {
            let total = reply["total"].as_u64().or_else(|| reply["target_count"].as_u64()).unwrap_or(0);
            if status == "no_targets" || total == 0 {
                return "No stopped sessions to continue.".into();
            }
            let to = reply["to"].as_str().or_else(|| reply["target_provider"].as_str()).unwrap_or("");
            let headroom = reply["target_headroom"].as_str().or_else(|| reply["headroom"].as_str()).or_else(|| reply["to_headroom"].as_str()).unwrap_or("");
            match (to.is_empty(), headroom.is_empty()) {
                (false, false) => format!("Continue stopped: started {total} -> {to} ({headroom})."),
                (false, true) => format!("Continue stopped: started {total} -> {to}."),
                (true, _) => format!("Continue stopped: started for {total} sessions."),
            }
        }
        "fleet.status" => {
            let job = if reply["job"].is_object() { &reply["job"] } else { reply };
            let active = reply["active"] == json!(true) || matches!(job["phase"].as_str(), Some("running" | "waiting_headroom" | "cancelling"));
            let total = job["total"].as_u64().unwrap_or(0);
            if !active && total == 0 {
                return "No fleet job is running.".into();
            }
            let action = job["action"].as_str().unwrap_or("job");
            let done = job["done"].as_u64().unwrap_or(0);
            let phase = job["phase"].as_str().unwrap_or(if active { "running" } else { "done" });
            if active {
                format!("Fleet {action}: {done}/{total} ({phase}).")
            } else {
                format!("Fleet {action}: finished {done}/{total} ({phase}).")
            }
        }
        "fleet.cancel" => {
            if reply["cancelled"] == json!(true) || matches!(status, "cancelling" | "cancelled") {
                "Fleet job cancellation requested.".into()
            } else {
                "No fleet job is running.".into()
            }
        }
        _ => "Fleet action completed.".into(),
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/fleet_ui_tests.rs"]
mod tests;

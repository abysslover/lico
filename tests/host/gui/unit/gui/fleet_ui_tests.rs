//! Unit tests for Slice B (`fleet_gui`, `M33-P75`):
//! - `Row::of_status` parses `tool == "fleet"` into `row.fleets` & `Asks::Fleet` enforces `no_keep() == true`.
//! - Non-blocking async `spawn_host_call` dispatch & `on_fleet_done` formatting for `fleet.{pause,renew,continue_stopped,status,cancel}`.
//! - Korean i18n coverage for all fleet approval, menu, and flash strings.

use std::time::{Duration, Instant};

use lico_gui_primitives::lang::{self, Lang};
use lico_host::handoff::Scratch;
use serde_json::{json, Value};
use winit::keyboard::ModifiersState;

use super::super::menu::Cmd;
use super::super::panel::cardview::{Asks, DWELL};
use super::super::panel::sendto::tests::fake_host;
use super::super::scroll_oracle::app;
use super::super::ui::Row;
use super::*;

fn answered(outcome: &str) -> Value {
    json!({"ok": 1, "session": "session-s0", "approval_id": 7, "state": "answered", "outcome": outcome})
}

fn answer(what: &str) -> Value {
    json!({"op": "approval.answer", "session": "session-s0", "generation": 1, "approval_id": 7, "answer": what})
}

#[test]
fn fleet_request_parses_enforces_no_keep_and_translates_cleanly() {
    const CARD: &str = "Continue 4 stopped Claude sessions -> agy (5h 92%, Wk 85%) | batch_size=1";
    let entry = json!({
        "session": "session-s0", "provider": "claude", "state": "running", "activity": "idle",
        "approvals": [{"approval_id": 7, "prompt": CARD, "tool": "fleet"}]
    });
    let row = Row::of_status(&entry).unwrap();
    assert_eq!((&row.asks, &row.fleets, row.state_text().as_str(), row.holds_a_turn()), (&vec![7], &vec![7], "waiting for approval", true));

    let mk = |r: &Row| {
        let mut a = app(1.0, false);
        a.ui.rows = vec![r.clone()];
        a.ui.numbered = vec!["session-s0".into()];
        let first = Instant::now();
        a.ui.clock = Some(first);
        a.card_drawn();
        a.ui.clock = Some(first + Duration::from_millis(DWELL.as_millis() as u64));
        a
    };

    let mut a = mk(&row);
    assert_eq!(a.card_asks(7), Asks::Fleet);
    assert!(a.card_asks(7).no_keep());
    assert_eq!(a.approval_hint(), "Y allow  N deny  V read it all");
    a.ui.mods = ModifiersState::SHIFT;
    assert!(!a.answer_key("S") && a.ui.flash.is_none() && a.ui.panel.is_none(), "Shift+S must be ignored for fleet approvals");

    let dir = Scratch::new("fleet-card");
    let (path, host) = fake_host(&dir, vec![json!({"ok": 1, "session": "session-s0", "approval_id": 7, "text": "Targets:\n1. api", "offset": 0, "next": null, "total": 15})]);
    a.socket = path;
    assert!(a.answer_key("v"));
    let lines = a.panel_view().unwrap().1;
    assert!(lines.contains(&"Y allow  N deny   Up Down PgUp PgDn Home End  move".to_string()), "{lines:?}");
    a.card_key('S');
    assert_eq!(host.join().unwrap().len(), 1, "Shift+S in V view sends nothing for fleet");

    let cases = [
        ("y", "allow", answered("done"), "Allowed: fleet action started."),
        ("n", "deny", answered("declined"), "Declined: fleet action cancelled."),
        ("y", "allow", json!({"ok": 1, "session": "session-s0", "approval_id": 7, "state": "answered", "outcome": "not_done"}), "Not done: fleet action failed."),
        ("y", "allow", json!({"ok": 1, "session": "session-s0", "approval_id": 7, "state": "answered", "outcome": "not_done", "reason": "busy"}), "Not done: fleet action failed: the host could not take it just now."),
        ("y", "allow", json!({"ok": 0, "error": "expired"}), "Request 7 ran out of time: nothing was fleet action."),
    ];
    for (key, what, reply, expected) in cases {
        let (path, host) = fake_host(&dir, vec![reply]);
        let mut a = mk(&row);
        a.socket = path;
        assert!(a.answer_key(key));
        assert_eq!(host.join().unwrap(), [answer(what)], "{key}");
        assert!(a.ui.rows[0].approvals.is_empty() && a.ui.rows[0].fleets.is_empty() && a.ui.flash.as_deref() == Some(expected), "{key}: {:?}", a.ui.flash);
    }
    // Even if keep=true is passed directly, answer_card forces keep=false for fleet.
    let (path, host) = fake_host(&dir, vec![answered("done")]);
    let mut a = mk(&row);
    a.socket = path;
    a.answer_card(true, true);
    assert_eq!(host.join().unwrap(), [answer("allow")]);
}

#[test]
fn fleet_menu_commands_dispatch_async_host_calls_and_format_all_outcomes() {
    let dir = Scratch::new("fleet-menu-rpc");
    let replies = vec![
        json!({"ok": 1, "status": "sent", "total": 5, "interrupted": 3, "already_idle": 2}),
        json!({"ok": 1, "status": "started", "total": 8}),
        json!({"ok": 1, "status": "started", "total": 4, "target_provider": "agy", "target_headroom": "5h 92%, Wk 85%"}),
        json!({"ok": 1, "active": true, "job": {"action": "renew", "done": 3, "total": 8, "phase": "waiting_headroom"}}),
        json!({"ok": 1, "cancelled": true}),
        json!({"ok": 0, "error": "busy"}),
        json!({"ok": 0, "error": "option_unavailable"}),
        json!({"ok": 1, "status": "no_targets", "total": 0}),
    ];
    let (path, host) = fake_host(&dir, replies);
    let mut a = app(1.0, false);
    a.socket = path;

    a.run_cmd(Cmd::FleetPauseAll);
    assert_eq!(a.ui.flash.as_deref(), Some("Pause all: 3 interrupted, 2 already idle (5 total)."));

    a.run_cmd(Cmd::FleetRenewAll);
    assert_eq!(a.ui.flash.as_deref(), Some("Renew all: started for 8 sessions (batched)."));

    a.run_cmd(Cmd::FleetContinueStopped);
    assert_eq!(a.ui.flash.as_deref(), Some("Continue stopped: started 4 -> agy (5h 92%, Wk 85%)."));

    a.run_cmd(Cmd::FleetStatus);
    assert_eq!(a.ui.flash.as_deref(), Some("Fleet renew: 3/8 (waiting_headroom)."));

    a.run_cmd(Cmd::FleetCancel);
    assert_eq!(a.ui.flash.as_deref(), Some("Fleet job cancellation requested."));

    a.run_cmd(Cmd::FleetRenewAll);
    assert_eq!(a.ui.flash.as_deref(), Some("Fleet: another fleet job is already running."));

    a.run_cmd(Cmd::FleetContinueStopped);
    assert_eq!(a.ui.flash.as_deref(), Some("Fleet: no healthy target provider with remaining quota is available."));

    a.run_cmd(Cmd::FleetContinueStopped);
    assert_eq!(a.ui.flash.as_deref(), Some("No stopped sessions to continue."));

    let asked = host.join().unwrap();
    assert_eq!(asked[0], json!({"op": "fleet.pause"}));
    assert_eq!(asked[1], json!({"op": "fleet.renew", "batch_size": 1, "gap_ms": 2000}));
    assert_eq!(asked[2], json!({"op": "fleet.continue_stopped", "to": "auto", "batch_size": 1, "gap_ms": 2000}));
    assert_eq!(asked[3], json!({"op": "fleet.status"}));
    assert_eq!(asked[4], json!({"op": "fleet.cancel"}));

    // Additional edge cases on formatter
    assert_eq!(format_fleet_reply("fleet.pause", &json!({"ok": 1, "total": 0})), "Pause all: no active sessions to pause.");
    assert_eq!(format_fleet_reply("fleet.renew", &json!({"ok": 1, "status": "no_targets", "total": 0})), "Renew all: no active sessions to renew.");
    assert_eq!(format_fleet_reply("fleet.status", &json!({"ok": 1, "active": false})), "No fleet job is running.");
    assert_eq!(format_fleet_reply("fleet.cancel", &json!({"ok": 1, "cancelled": false})), "No fleet job is running.");
    assert_eq!(format_fleet_reply("fleet.renew", &json!({"ok": 1, "status": "pending", "approval_id": 12})), "Fleet: awaiting approval (request 12).");
    assert_eq!(format_fleet_reply("fleet.continue_stopped", &json!({"ok": 1, "status": "started", "total": 2, "to": "codex", "headroom": "5h 80%, Wk 70%"})), "Continue stopped: started 2 -> codex (5h 80%, Wk 70%).");
}

#[test]
fn fleet_gui_strings_translate_in_korean() {
    let _ko = lang::scoped(Lang::Korean);
    for msg in [
        "Allowed: fleet action started.",
        "Declined: fleet action cancelled.",
        "Not done: fleet action failed.",
        "Not done: fleet action failed: busy.",
        "Pause all sessions",
        "Renew all sessions",
        "Continue stopped sessions",
        "Fleet status",
        "Cancel fleet job",
        "Pausing all active sessions...",
        "Starting batched renew for active sessions...",
        "Checking stopped sessions...",
        "Checking fleet status...",
        "Cancelling fleet job...",
        "Pause all: no active sessions to pause.",
        "Pause all: 3 interrupted, 2 already idle (5 total).",
        "Renew all: no active sessions to renew.",
        "Renew all: started for 8 sessions (batched).",
        "No stopped sessions to continue.",
        "Continue stopped: started 4 -> agy (5h 92%, Wk 85%).",
        "Continue stopped: started 4 -> agy.",
        "No fleet job is running.",
        "Fleet job cancellation requested.",
        "Fleet: another fleet job is already running.",
        "Fleet: no healthy target provider with remaining quota is available.",
        "Fleet: awaiting approval (request 12).",
        "Fleet renew: 3/8 (waiting_headroom).",
    ] {
        assert!(lang::say(msg).chars().any(|c| ('가'..='힣').contains(&c)), "missing Korean for {msg}");
    }
}

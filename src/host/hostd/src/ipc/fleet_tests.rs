//! Unit tests for `fleet`, `fleet_runner`, `fleet_throttle`, and `fleet_quota` (`M33-P75`).

use super::*;
use crate::core;
use crate::fleet_quota::{choose_best_provider, format_headroom, stopped_reason, ProviderCandidate};
use crate::fleet_throttle::{check_headroom, cpu_delta_pct, parse_proc_stat, wait_for_headroom, Sample, WaitOutcome};
use crate::handoff::Scratch;
use crate::quota::QuotaEntry;
use crate::session::{Session, State};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

struct FakeDriver {
    interrupted: Arc<AtomicUsize>,
}

impl lico_driver::Link for FakeDriver {
    fn send_input(&mut self, _id: &str, _text: &str) -> Result<(), &'static str> {
        Ok(())
    }
    fn interrupt(&mut self) -> Result<(), &'static str> {
        self.interrupted.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
    fn answer(&mut self, _id: i64, _allow: bool) -> Result<(), &'static str> {
        Ok(())
    }
    fn stop(&mut self) {}
    fn purge(&mut self) {}
}

fn add_session(shared: &Shared, id: &str, name: &str, provider: &'static str, cwd: Option<&str>, state: State, busy: bool) -> Arc<AtomicUsize> {
    let interrupted = Arc::new(AtomicUsize::new(0));
    let mut s = Session::new(id.into(), true, &shared.cfg.log_dir, 200, 20);
    s.provider = provider;
    s.state = state;
    s.busy = busy;
    s.settings.name = Some(name.into());
    s.settings.cwd = cwd.map(str::to_string);
    s.codex_thread = Some(format!("conv-{id}"));
    s.driver = Some(Box::new(FakeDriver { interrupted: Arc::clone(&interrupted) }));
    let (tx, _rx) = mpsc::sync_channel(8);
    s.input_tx = Some(tx);
    shared.sessions.write().unwrap().push(Arc::new(Mutex::new(s)));
    interrupted
}

#[test]
fn fleet_throttle_checks_cpu_iowait_mem_load_and_delays_until_headroom_returns() {
    let stat_a = parse_proc_stat("cpu  100 0 100 700 100 0 0 0 0 0\n").unwrap();
    let stat_b = parse_proc_stat("cpu  180 0 100 710 110 0 0 0 0 0\n").unwrap();
    let (busy, iowait) = cpu_delta_pct(stat_a, stat_b);
    assert!((busy - 80.0).abs() < 0.1 && (iowait - 10.0).abs() < 0.1, "{busy} {iowait}");

    let healthy = Sample { cpu_busy_pct: 20.0, iowait_pct: 2.0, mem_avail_kb: 8 * 1024 * 1024, mem_total_kb: 32 * 1024 * 1024, load1: 1.5, cores: 8 };
    assert!(check_headroom(&healthy).is_ok());

    let hot_cpu = Sample { cpu_busy_pct: 85.0, ..healthy.clone() };
    assert!(check_headroom(&hot_cpu).unwrap_err().contains("cpu=85%"));

    let hot_io = Sample { iowait_pct: 30.0, ..healthy.clone() };
    assert!(check_headroom(&hot_io).unwrap_err().contains("iowait=30%"));

    let low_mem = Sample { mem_avail_kb: 1024 * 1024, ..healthy.clone() };
    assert!(check_headroom(&low_mem).unwrap_err().contains("mem="));

    let calls = AtomicUsize::new(0);
    let waited = Mutex::new(Vec::new());
    let cancel = AtomicBool::new(false);
    let outcome = wait_for_headroom(
        Duration::from_secs(2),
        Duration::from_millis(20),
        &cancel,
        |why| waited.lock().unwrap().push(why.to_string()),
        || {
            if calls.fetch_add(1, Ordering::Relaxed) < 2 {
                hot_cpu.clone()
            } else {
                healthy.clone()
            }
        },
    );
    assert_eq!(outcome, WaitOutcome::Ready);
    assert_eq!(waited.lock().unwrap().len(), 2, "waited twice before headroom returned");
}

#[test]
fn fleet_quota_detects_stopped_reasons_and_picks_highest_headroom_provider_on_auto() {
    let scratch = Scratch::new("fleet_quota");
    let shared = crate::test_shared::shared(&scratch.0);
    add_session(&shared, "s1000000000000001", "IssueClaude", "claude", Some("/p"), State::Running, false);
    add_session(&shared, "s2000000000000002", "FailedCodex", "codex", Some("/p"), State::Running, false);
    add_session(&shared, "s3000000000000003", "HealthyIdle", "agy", Some("/p"), State::Running, false);
    add_session(&shared, "s4000000000000004", "BusyClaude", "claude", Some("/p"), State::Running, true);
    add_session(&shared, "s5000000000000005", "QuotaZero", "claude", Some("/p"), State::Disconnected, false);

    core::find(&shared, "s1000000000000001").unwrap().lock().unwrap().account_issue = Some("rate_limit".into());
    core::find(&shared, "s2000000000000002").unwrap().lock().unwrap().append(b"[turn failed]".to_vec());
    core::find(&shared, "s4000000000000004").unwrap().lock().unwrap().account_issue = Some("rate_limit".into());

    // Exhaust quota for s5's dedicated test account key
    let q_acct = "acct-zero-fleet-test";
    core::find(&shared, "s5000000000000005").unwrap().lock().unwrap().account = Some(q_acct.into());
    crate::quota::observe_claude_usage(
        q_acct,
        &json!({"rate_limits_available": true, "rate_limits": {"five_hour": {"utilization": 100.0}}}),
    );

    assert_eq!(stopped_reason(&core::find(&shared, "s1000000000000001").unwrap().lock().unwrap(), None), Some("account_issue"));
    assert_eq!(stopped_reason(&core::find(&shared, "s2000000000000002").unwrap().lock().unwrap(), None), Some("turn_failed"));
    assert_eq!(stopped_reason(&core::find(&shared, "s3000000000000003").unwrap().lock().unwrap(), None), None);
    assert_eq!(stopped_reason(&core::find(&shared, "s4000000000000004").unwrap().lock().unwrap(), None), None, "busy session not stopped");
    assert_eq!(stopped_reason(&core::find(&shared, "s5000000000000005").unwrap().lock().unwrap(), Some("claude")), Some("quota_exhausted"));
    crate::quota::forget(q_acct);

    // Pure --to auto scoring: skips excluded claude, skips 0% codex, picks agy with headroom label
    let q_agy = QuotaEntry { short_remaining_pct: Some(92), weekly_remaining_pct: Some(85), ..Default::default() };
    let q_codex_zero = QuotaEntry { short_remaining_pct: Some(0), weekly_remaining_pct: Some(80), ..Default::default() };
    let cands = vec![
        ProviderCandidate { provider: "agy", signed_in: Some(true), has_issue: false, quota: Some(q_agy.clone()) },
        ProviderCandidate { provider: "codex", signed_in: Some(true), has_issue: false, quota: Some(q_codex_zero) },
        ProviderCandidate { provider: "claude", signed_in: Some(true), has_issue: false, quota: Some(q_agy) },
    ];
    assert_eq!(choose_best_provider(&cands, &["claude"]), Some(("agy", "5h 92%, Wk 85%".to_string())));
    assert_eq!(format_headroom(None), "healthy");
    assert_eq!(choose_best_provider(&cands, &["claude", "agy"]), None, "0% codex is ineligible");
}

#[test]
fn fleet_pause_interrupts_only_busy_unarchived_sessions_and_leaves_idle_untouched() {
    let scratch = Scratch::new("fleet_pause");
    let shared = crate::test_shared::shared(&scratch.0);
    let busy_int = add_session(&shared, "s1000000000000001", "BusyA", "claude", Some("/p"), State::Running, true);
    let idle_int = add_session(&shared, "s2000000000000002", "IdleB", "codex", Some("/p"), State::Running, false);
    let arch_int = add_session(&shared, "s3000000000000003", "ArchC", "agy", Some("/p"), State::Running, true);
    let state_dir = shared.cfg.registry_dir.parent().unwrap();
    crate::chats::archived::open(state_dir);
    crate::chats::archived::set(state_dir, "agy", "conv-s3000000000000003", true).unwrap();

    let rep = execute_pause(&shared, None, Some("/p"), Some("stage-2 migration"));
    assert_eq!(rep["status"], "paused");
    assert_eq!(rep["total"], 2);
    assert_eq!(rep["interrupted"], 1);
    assert_eq!(rep["already_idle"], 1);
    assert_eq!(busy_int.load(Ordering::Relaxed), 1);
    assert_eq!(idle_int.load(Ordering::Relaxed), 0);
    assert_eq!(arch_int.load(Ordering::Relaxed), 0, "archived session never touched");
}

#[test]
fn fleet_runner_skips_missing_folder_and_cancels_remaining_batches_cleanly() {
    let scratch = Scratch::new("fleet_runner");
    let shared = crate::test_shared::shared(&scratch.0);
    let good_dir = scratch.0.join("good_proj");
    std::fs::create_dir_all(&good_dir).unwrap();
    let missing_dir = scratch.0.join("deleted_proj");
    let good_s = good_dir.to_string_lossy().into_owned();
    let miss_s = missing_dir.to_string_lossy().into_owned();

    add_session(&shared, "s1000000000000001", "MissingDir", "claude", Some(&miss_s), State::Running, false);
    add_session(&shared, "s2000000000000002", "Good1", "claude", Some(&good_s), State::Running, false);
    add_session(&shared, "s3000000000000003", "Good2", "claude", Some(&good_s), State::Running, false);

    let healthy = Sample { cpu_busy_pct: 10.0, iowait_pct: 1.0, mem_avail_kb: 8 * 1024 * 1024, mem_total_kb: 16 * 1024 * 1024, load1: 0.5, cores: 8 };
    let executed = Arc::new(Mutex::new(Vec::<String>::new()));
    let exec_bg = Arc::clone(&executed);
    let shared_for_cancel = Arc::clone(&shared);

    let started = fleet_runner::start_job_with(
        &shared,
        JobSpec {
            action: "renew",
            targets: vec![
                JobTarget { id: "s1000000000000001".into(), name: "MissingDir".into(), provider: "claude" },
                JobTarget { id: "s2000000000000002".into(), name: "Good1".into(), provider: "claude" },
                JobTarget { id: "s3000000000000003".into(), name: "Good2".into(), provider: "claude" },
            ],
            target_provider: None,
            target_headroom: None,
            batch_size: 1,
            gap_ms: 500,
            max_wait_ms: 1000,
            notify_caller: None,
        },
        Duration::from_millis(20),
        Arc::new(move || healthy.clone()),
        Arc::new(move |_s, id, _gen, _kind| {
            exec_bg.lock().unwrap().push(id.to_string());
            // Cancel right after Good1 so Good2 is NOT executed!
            let _ = fleet_runner::cancel(&shared_for_cancel);
            Ok(obj(json!({"session": id})))
        }),
    )
    .unwrap();
    assert_eq!(started["status"], "started");

    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let st = fleet_runner::status(&shared);
        if st["active"] == json!(false) {
            assert_eq!(st["job"]["phase"], "cancelled");
            assert_eq!(st["job"]["skipped"], 1, "MissingDir skipped cleanly: {st:?}");
            assert_eq!(st["job"]["succeeded"], 1, "Good1 succeeded before cancel: {st:?}");
            assert_eq!(st["job"]["done"], 2, "Good2 was cancelled before running: {st:?}");
            assert_eq!(st["job"]["results"][0]["reason"], "folder_missing");
            break;
        }
        assert!(Instant::now() < deadline, "timed out waiting for cancelled fleet job");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(*executed.lock().unwrap(), vec!["s2000000000000002".to_string()]);
}

#[test]
fn agent_mcp_and_peercred_ipc_fleet_always_require_approval_and_refuse_keep() {
    let scratch = Scratch::new("fleet_approval");
    let shared = crate::test_shared::shared(&scratch.0);
    crate::host_settings::update_settings(
        &shared.cfg.handoff_dir,
        crate::host_settings::Patch { agent_talk: Some(true), ..Default::default() },
    )
    .unwrap();

    let caller_id = "s1000000000000001";
    let peer_id = "s2000000000000002";
    add_session(&shared, caller_id, "Orchestrator", "agy", Some("/p"), State::Running, false);
    let peer_int = add_session(&shared, peer_id, "Worker", "claude", Some("/p"), State::Running, true);
    core::find(&shared, caller_id).unwrap().lock().unwrap().agent_pid = std::process::id();

    // 1) Unix-socket fleet.pause from agent PID MUST queue approval (never bypass!)
    let (server, mut client) = lico_os::unix::net::UnixStream::pair().unwrap();
    let shared_bg = Arc::clone(&shared);
    let handle = std::thread::spawn(move || crate::ipc::connection(server, shared_bg));
    let mut reader = BufReader::new(client.try_clone().unwrap());
    writeln!(client, "{}", json!({"op": "fleet.pause", "reason": "Stage 2", "id": "fp1"})).unwrap();
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let rep: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(rep["ok"], 1, "{rep}");
    assert_eq!(rep["status"], "pending", "agent SO_PEERCRED fleet.pause must require approval: {rep}");
    let approval_id = rep["approval_id"].as_i64().unwrap();
    assert_eq!(peer_int.load(Ordering::Relaxed), 0, "must not interrupt before human approval");

    // keep: true MUST be refused with bad_request!
    let gen = core::find(&shared, caller_id).unwrap().lock().unwrap().generation as i64;
    assert_eq!(crate::input::approval_answer(&shared, caller_id, gen, approval_id, "allow", true), Err("bad_request"));

    // Allow once -> interrupts Worker cleanly!
    let ok = crate::input::approval_answer(&shared, caller_id, gen, approval_id, "allow", false).unwrap();
    assert_eq!(ok["outcome"], "done");
    assert_eq!(peer_int.load(Ordering::Relaxed), 1);

    // 2) MCP fleet tool status works immediately; mutating renew queues approval
    let st_text = mcp_fleet(&shared, caller_id, json!({"action": "status"}).as_object().unwrap()).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&st_text).unwrap()["active"], false);
    let rn_text = mcp_fleet(&shared, caller_id, json!({"action": "renew", "batch_size": "2"}).as_object().unwrap()).unwrap();
    let rn: Value = serde_json::from_str(&rn_text).unwrap();
    assert_eq!(rn["status"], "pending");

    drop(reader);
    drop(client);
    handle.join().unwrap();
}

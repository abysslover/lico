//! Non-blocking resource-throttled background batch runner for `fleet.renew` and `fleet.continue_stopped` (`M33-P75`).
//!
//! Enforces a single active mutating fleet job per host (`Shared`), runs batches on a dedicated `lico-fleet`
//! thread with Linux `/proc` CPU/iowait/RAM/load backpressure (`fleet_throttle`), supports live progress
//! (`fleet.status`) and cooperative cancellation (`fleet.cancel`), and notifies agent callers upon completion.

use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use crate::core::{self, Reply, Shared};
use crate::fleet_throttle::{self, Sample, WaitOutcome};
use crate::kept::Settings;
use crate::session::{obj, State};

pub const DEFAULT_BATCH_SIZE: usize = 1;
pub const MAX_BATCH_SIZE: usize = 4;
pub const DEFAULT_GAP_MS: u64 = 2000;
pub const MAX_GAP_MS: u64 = 60_000;
pub const DEFAULT_MAX_WAIT_MS: u64 = 30_000;
pub const MAX_WAIT_MS: u64 = 300_000;

/// One target queued into a fleet batch job.
#[derive(Clone, Debug)]
pub struct JobTarget {
    pub id: String,
    pub name: String,
    pub provider: &'static str,
}

/// Configuration for one `fleet.renew` or `fleet.continue_stopped` batch job.
#[derive(Clone)]
pub struct JobSpec {
    pub action: &'static str, // "renew" | "continue_stopped"
    pub targets: Vec<JobTarget>,
    pub target_provider: Option<&'static str>,
    pub target_headroom: Option<String>,
    pub batch_size: usize,
    pub gap_ms: u64,
    pub max_wait_ms: u64,
    pub notify_caller: Option<String>,
}

#[derive(Clone, Debug)]
struct ItemResult {
    id: String,
    name: String,
    provider: &'static str,
    outcome: &'static str, // "succeeded" | "skipped" | "failed"
    new_session: Option<String>,
    reason: Option<String>,
    error: Option<String>,
}

struct JobState {
    job_id: String,
    action: &'static str,
    phase: &'static str, // "running" | "waiting_headroom" | "completed" | "cancelled"
    target_provider: Option<&'static str>,
    target_headroom: Option<String>,
    total: usize,
    done: usize,
    succeeded: usize,
    skipped: usize,
    failed: usize,
    batch_size: usize,
    gap_ms: u64,
    wait_reason: Option<String>,
    results: Vec<ItemResult>,
    cancel: Arc<AtomicBool>,
}

impl JobState {
    fn active(&self) -> bool {
        matches!(self.phase, "running" | "waiting_headroom")
    }

    fn to_json(&self) -> Value {
        let results: Vec<Value> = self
            .results
            .iter()
            .map(|r| {
                let mut m = json!({
                    "id": r.id,
                    "name": r.name,
                    "provider": r.provider,
                    "outcome": r.outcome,
                });
                if let Some(ns) = &r.new_session {
                    m["new_session"] = json!(ns);
                }
                if let Some(reason) = &r.reason {
                    m["reason"] = json!(reason);
                }
                if let Some(err) = &r.error {
                    m["error"] = json!(err);
                }
                m
            })
            .collect();
        let mut out = json!({
            "job_id": self.job_id,
            "action": self.action,
            "phase": self.phase,
            "total": self.total,
            "done": self.done,
            "succeeded": self.succeeded,
            "skipped": self.skipped,
            "failed": self.failed,
            "batch_size": self.batch_size,
            "gap_ms": self.gap_ms,
            "results": results,
        });
        if let Some(tp) = self.target_provider {
            out["target_provider"] = json!(tp);
        }
        if let Some(th) = &self.target_headroom {
            out["target_headroom"] = json!(th);
        }
        if let Some(wr) = &self.wait_reason {
            out["wait_reason"] = json!(wr);
        }
        out
    }
}

fn jobs() -> &'static Mutex<HashMap<usize, Arc<Mutex<JobState>>>> {
    static JOBS: OnceLock<Mutex<HashMap<usize, Arc<Mutex<JobState>>>>> = OnceLock::new();
    JOBS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn host_key(shared: &Shared) -> usize {
    shared as *const Shared as usize
}

/// Returns `true` if a mutating fleet job is currently running on `shared`.
pub fn is_active(shared: &Shared) -> bool {
    let map = jobs().lock().unwrap_or_else(|e| e.into_inner());
    map.get(&host_key(shared))
        .is_some_and(|slot| slot.lock().unwrap_or_else(|e| e.into_inner()).active())
}

/// Returns live `fleet.status` JSON for `shared`.
pub fn status(shared: &Shared) -> Map<String, Value> {
    let slot = jobs().lock().unwrap_or_else(|e| e.into_inner()).get(&host_key(shared)).cloned();
    match slot {
        None => obj(json!({"active": false})),
        Some(slot) => {
            let st = slot.lock().unwrap_or_else(|e| e.into_inner());
            obj(json!({"active": st.active(), "job": st.to_json()}))
        }
    }
}

/// Requests cancellation of any active fleet job on `shared`.
pub fn cancel(shared: &Shared) -> Map<String, Value> {
    let slot = jobs().lock().unwrap_or_else(|e| e.into_inner()).get(&host_key(shared)).cloned();
    match slot {
        None => obj(json!({"cancelled": false})),
        Some(slot) => {
            let st = slot.lock().unwrap_or_else(|e| e.into_inner());
            if !st.active() {
                return obj(json!({
                    "cancelled": false,
                    "job_id": st.job_id,
                    "phase": st.phase,
                    "done": st.done,
                    "total": st.total,
                }));
            }
            st.cancel.store(true, Ordering::Relaxed);
            obj(json!({
                "cancelled": true,
                "job_id": st.job_id,
                "phase": st.phase,
                "done": st.done,
                "total": st.total,
            }))
        }
    }
}

/// Starts a background throttled fleet job on `shared` using host `/proc` headroom sampling.
pub fn start_job(shared: &Arc<Shared>, spec: JobSpec) -> Reply {
    start_job_with(
        shared,
        spec,
        Duration::from_millis(1000),
        Arc::new(fleet_throttle::sample_host),
        Arc::new(|shared, id, gen, kind| super::renewed::run(shared, id, gen, kind, Settings::default())),
    )
}

type Sampler = Arc<dyn Fn() -> Sample + Send + Sync>;
type RenewFn = Arc<dyn Fn(&Arc<Shared>, &str, i64, Option<&str>) -> Reply + Send + Sync>;

/// Testable entry point with injectable headroom sampler, poll interval, and renew executor.
pub(crate) fn start_job_with(
    shared: &Arc<Shared>,
    spec: JobSpec,
    poll_interval: Duration,
    sampler: Sampler,
    renew_fn: RenewFn,
) -> Reply {
    let batch_size = spec.batch_size.clamp(1, MAX_BATCH_SIZE);
    let gap_ms = spec.gap_ms.min(MAX_GAP_MS);
    let max_wait_ms = spec.max_wait_ms.min(MAX_WAIT_MS);
    let job_id = format!("f-{}", lico_util::random::random_hex(6));
    let cancel = Arc::new(AtomicBool::new(false));
    let total = spec.targets.len();

    let state = Arc::new(Mutex::new(JobState {
        job_id: job_id.clone(),
        action: spec.action,
        phase: "running",
        target_provider: spec.target_provider,
        target_headroom: spec.target_headroom.clone(),
        total,
        done: 0,
        succeeded: 0,
        skipped: 0,
        failed: 0,
        batch_size,
        gap_ms,
        wait_reason: None,
        results: Vec::with_capacity(total),
        cancel: Arc::clone(&cancel),
    }));

    {
        let mut map = jobs().lock().unwrap_or_else(|e| e.into_inner());
        let key = host_key(shared);
        if map.get(&key).is_some_and(|cur| cur.lock().unwrap_or_else(|e| e.into_inner()).active()) {
            return Err("busy");
        }
        map.insert(key, Arc::clone(&state));
    }

    let shared_bg = Arc::clone(shared);
    let state_bg = Arc::clone(&state);
    let target_provider = spec.target_provider;
    let notify_caller = spec.notify_caller.clone();
    let targets = spec.targets;

    let spawn_res = std::thread::Builder::new().name("lico-fleet".into()).spawn(move || {
        run_batches(
            &shared_bg,
            &state_bg,
            &cancel,
            &targets,
            target_provider,
            batch_size,
            Duration::from_millis(gap_ms),
            Duration::from_millis(max_wait_ms),
            poll_interval,
            &sampler,
            &renew_fn,
        );
        let summary_json = {
            let mut st = state_bg.lock().unwrap_or_else(|e| e.into_inner());
            st.wait_reason = None;
            st.phase = if cancel.load(Ordering::Relaxed) { "cancelled" } else { "completed" };
            st.to_json().to_string()
        };
        if let Some(caller) = notify_caller.as_deref() {
            crate::input::notice(&shared_bg, caller, "fleet", &summary_json);
        }
    });

    if spawn_res.is_err() {
        let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
        st.phase = "cancelled";
        return Err("busy");
    }

    let mut reply = obj(json!({
        "status": "started",
        "job_id": job_id,
        "action": spec.action,
        "total": total,
        "batch_size": batch_size,
        "gap_ms": gap_ms,
    }));
    if let Some(tp) = spec.target_provider {
        reply.insert("target_provider".into(), json!(tp));
    }
    if let Some(th) = spec.target_headroom {
        reply.insert("target_headroom".into(), json!(th));
    }
    Ok(reply)
}

#[allow(clippy::too_many_arguments)]
fn run_batches(
    shared: &Arc<Shared>,
    state: &Arc<Mutex<JobState>>,
    cancel: &AtomicBool,
    targets: &[JobTarget],
    target_provider: Option<&str>,
    batch_size: usize,
    gap: Duration,
    max_wait: Duration,
    poll_interval: Duration,
    sampler: &Sampler,
    renew_fn: &RenewFn,
) {
    let chunks: Vec<&[JobTarget]> = targets.chunks(batch_size).collect();
    for (idx, chunk) in chunks.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let outcome = fleet_throttle::wait_for_headroom(
            max_wait,
            poll_interval,
            cancel,
            |reason| {
                let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
                st.phase = "waiting_headroom";
                st.wait_reason = Some(reason.to_string());
            },
            || sampler(),
        );
        if outcome == WaitOutcome::Cancelled {
            break;
        }
        {
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            st.phase = "running";
            st.wait_reason = None;
        }

        let batch_results: Vec<ItemResult> = if chunk.len() == 1 {
            vec![execute_one(shared, &chunk[0], target_provider, renew_fn)]
        } else {
            std::thread::scope(|scope| {
                let handles: Vec<_> = chunk
                    .iter()
                    .map(|t| scope.spawn(move || execute_one(shared, t, target_provider, renew_fn)))
                    .collect();
                handles.into_iter().map(|h| h.join().unwrap()).collect()
            })
        };

        {
            let mut st = state.lock().unwrap_or_else(|e| e.into_inner());
            for item in batch_results {
                st.done += 1;
                match item.outcome {
                    "succeeded" => st.succeeded += 1,
                    "skipped" => st.skipped += 1,
                    _ => st.failed += 1,
                }
                st.results.push(item);
            }
        }

        if idx + 1 < chunks.len() && !gap.is_zero() && fleet_throttle::sleep_cancelable(gap, cancel) {
            break;
        }
    }
}

fn execute_one(shared: &Arc<Shared>, target: &JobTarget, target_provider: Option<&str>, renew_fn: &RenewFn) -> ItemResult {
    let Some(found) = core::find(shared, &target.id) else {
        return ItemResult {
            id: target.id.clone(),
            name: target.name.clone(),
            provider: target.provider,
            outcome: "skipped",
            new_session: None,
            reason: Some("unknown_session".into()),
            error: None,
        };
    };
    let (gen, eligible_err) = {
        let s = found.lock().unwrap();
        let err = if s.purged || s.stands() == State::Exited {
            Some("session_exited")
        } else if crate::chats::archived::shown(&s) {
            Some("archived")
        } else if s.codex_thread.is_none() && s.last_seq() < 0 {
            Some("no_conversation_yet")
        } else {
            None
        };
        (s.generation as i64, err)
    };
    if let Some(reason) = eligible_err {
        return ItemResult {
            id: target.id.clone(),
            name: target.name.clone(),
            provider: target.provider,
            outcome: "skipped",
            new_session: None,
            reason: Some(reason.into()),
            error: None,
        };
    }
    if let Err(code) = super::renewed::preflight_cwd(shared, &found) {
        return ItemResult {
            id: target.id.clone(),
            name: target.name.clone(),
            provider: target.provider,
            outcome: "skipped",
            new_session: None,
            reason: Some(code.into()),
            error: None,
        };
    }
    match renew_fn(shared, &target.id, gen, target_provider) {
        Ok(reply) => ItemResult {
            id: target.id.clone(),
            name: target.name.clone(),
            provider: target.provider,
            outcome: "succeeded",
            new_session: reply.get("session").and_then(Value::as_str).map(str::to_string),
            reason: None,
            error: None,
        },
        Err(code) if matches!(code, "folder_missing" | "folder_not_directory" | "no_conversation_yet" | "archived") => ItemResult {
            id: target.id.clone(),
            name: target.name.clone(),
            provider: target.provider,
            outcome: "skipped",
            new_session: None,
            reason: Some(code.into()),
            error: None,
        },
        Err(code) => ItemResult {
            id: target.id.clone(),
            name: target.name.clone(),
            provider: target.provider,
            outcome: "failed",
            new_session: None,
            reason: None,
            error: Some(code.into()),
        },
    }
}

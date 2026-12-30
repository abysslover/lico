//! Resource-aware Linux `/proc` backpressure sampler for throttled fleet batches (`M33-P75`).
//!
//! Zero external crates: reads `/proc/stat` (250 ms CPU + iowait delta), `/proc/loadavg` against
//! `std::thread::available_parallelism()`, and `lico_host_guard::guard::machine_memory()` (`MemAvailable`
//! / `MemTotal`, honoring `LICO_MEMINFO` in tests). On non-Linux hosts, falls back safely to memory +
//! core count with zero CPU/iowait penalty.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Minimum available RAM in KiB required before starting the next fleet batch (2 GiB).
pub const MIN_MEM_AVAIL_KB: u64 = 2 * 1024 * 1024;
/// Minimum available RAM percentage required before starting the next fleet batch.
pub const MIN_MEM_AVAIL_PCT: u64 = 15;
/// Maximum host CPU busy percentage allowed before starting the next batch.
pub const MAX_CPU_BUSY_PCT: f64 = 75.0;
/// Maximum host I/O wait percentage allowed before starting the next batch.
pub const MAX_IOWAIT_PCT: f64 = 25.0;
/// Maximum 1-minute load average fraction of available CPU cores.
pub const MAX_LOAD_FACTOR: f64 = 0.85;

/// Snapshot of host CPU, I/O wait, RAM, and 1-minute load average.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub cpu_busy_pct: f64,
    pub iowait_pct: f64,
    pub mem_avail_kb: u64,
    pub mem_total_kb: u64,
    pub load1: f64,
    pub cores: usize,
}

/// Result of waiting for host resource headroom before launching a fleet batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WaitOutcome {
    Ready,
    Cancelled,
    TimedOut(String),
}

/// Evaluates whether `sample` has safe CPU, I/O wait, RAM, and load headroom for another batch.
pub fn check_headroom(sample: &Sample) -> Result<(), String> {
    let mut issues = Vec::new();
    if sample.cpu_busy_pct >= MAX_CPU_BUSY_PCT {
        issues.push(format!("cpu={:.0}%", sample.cpu_busy_pct));
    }
    if sample.iowait_pct >= MAX_IOWAIT_PCT {
        issues.push(format!("iowait={:.0}%", sample.iowait_pct));
    }
    if sample.mem_total_kb > 0 {
        let pct = sample.mem_avail_kb.saturating_mul(100) / sample.mem_total_kb;
        if sample.mem_avail_kb < MIN_MEM_AVAIL_KB || pct < MIN_MEM_AVAIL_PCT {
            let gib = sample.mem_avail_kb as f64 / (1024.0 * 1024.0);
            issues.push(format!("mem={gib:.1}GiB({pct}%)"));
        }
    }
    let cores = sample.cores.max(1);
    let max_load = cores as f64 * MAX_LOAD_FACTOR;
    if sample.load1 >= max_load {
        issues.push(format!("load={:.2}/{cores}", sample.load1));
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues.join(" "))
    }
}

/// Parses aggregate `cpu ...` counters from Linux `/proc/stat`: `(total, idle, iowait)`.
pub(crate) fn parse_proc_stat(text: &str) -> Option<(u64, u64, u64)> {
    let line = text.lines().find(|l| l.starts_with("cpu "))?;
    let nums: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|t| t.parse::<u64>().ok())
        .collect();
    if nums.len() < 5 {
        return None;
    }
    let idle = nums[3];
    let iowait = nums[4];
    let total: u64 = nums.iter().copied().sum();
    Some((total, idle, iowait))
}

/// Computes `(cpu_busy_pct, iowait_pct)` from two `/proc/stat` snapshots.
pub(crate) fn cpu_delta_pct(a: (u64, u64, u64), b: (u64, u64, u64)) -> (f64, f64) {
    let dt = b.0.saturating_sub(a.0);
    if dt == 0 {
        return (0.0, 0.0);
    }
    let d_idle = b.1.saturating_sub(a.1);
    let d_iowait = b.2.saturating_sub(a.2);
    let busy = dt.saturating_sub(d_idle.saturating_add(d_iowait));
    ((busy as f64 * 100.0) / dt as f64, (d_iowait as f64 * 100.0) / dt as f64)
}

fn read_load1() -> f64 {
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/loadavg")
            .ok()
            .and_then(|s| s.split_whitespace().next()?.parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.0)
    }
    #[cfg(not(target_os = "linux"))]
    {
        0.0
    }
}

fn sample_cpu() -> (f64, f64) {
    #[cfg(target_os = "linux")]
    {
        let first = std::fs::read_to_string("/proc/stat").ok().and_then(|s| parse_proc_stat(&s));
        let Some(a) = first else { return (0.0, 0.0) };
        std::thread::sleep(Duration::from_millis(250));
        let second = std::fs::read_to_string("/proc/stat").ok().and_then(|s| parse_proc_stat(&s));
        match second {
            Some(b) => cpu_delta_pct(a, b),
            None => (0.0, 0.0),
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        (0.0, 0.0)
    }
}

/// Samples current host CPU busy %, I/O wait %, available RAM, and 1-minute load average.
pub fn sample_host() -> Sample {
    let (cpu_busy_pct, iowait_pct) = sample_cpu();
    let (mem_avail_kb, mem_total_kb) = crate::guard::machine_memory().unwrap_or((0, 0));
    let load1 = read_load1();
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    Sample { cpu_busy_pct, iowait_pct, mem_avail_kb, mem_total_kb, load1, cores }
}

/// Sleeps up to `duration` in `100 ms` slices, returning `true` if `cancel` fired early.
pub fn sleep_cancelable(duration: Duration, cancel: &AtomicBool) -> bool {
    let deadline = Instant::now() + duration;
    while Instant::now() < deadline {
        if cancel.load(Ordering::Relaxed) {
            return true;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        std::thread::sleep(left.min(Duration::from_millis(100)));
    }
    cancel.load(Ordering::Relaxed)
}

/// Waits until `sampler()` reports safe headroom, `cancel` fires, or `max_wait` elapses.
pub fn wait_for_headroom(
    max_wait: Duration,
    poll_interval: Duration,
    cancel: &AtomicBool,
    mut on_wait: impl FnMut(&str),
    mut sampler: impl FnMut() -> Sample,
) -> WaitOutcome {
    let deadline = Instant::now() + max_wait;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return WaitOutcome::Cancelled;
        }
        match check_headroom(&sampler()) {
            Ok(()) => return WaitOutcome::Ready,
            Err(reason) => {
                on_wait(&reason);
                if Instant::now() >= deadline {
                    return WaitOutcome::TimedOut(reason);
                }
                let step = deadline.saturating_duration_since(Instant::now()).min(poll_interval);
                if sleep_cancelable(step, cancel) {
                    return WaitOutcome::Cancelled;
                }
            }
        }
    }
}

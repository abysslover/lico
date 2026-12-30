//! The isolated test run of a component: compiled apart (its time is reported, its memory is not part of the budget), then each test binary run alone, with the tree of
//! processes it started (the process and its descendants, orphans included while they live) sampled from /proc for the peak resident memory, against the manifest's budget.

use crate::components::Component;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// The path of a Unix socket ends at 108 bytes (including NUL), and a test puts its own names below its temp folder.
pub(crate) const LONGEST: usize = 57;

static NEXT_JOB_TMP: AtomicU64 = AtomicU64::new(0);

fn non_empty_path(raw: Option<&OsStr>) -> Option<PathBuf> {
    let raw = raw?;
    if raw.is_empty() {
        return None;
    }
    if raw.to_str().is_some_and(|s| s.trim().is_empty()) {
        return None;
    }
    Some(PathBuf::from(raw))
}

fn gate_toml_str(root: &Path, key: &str) -> Option<PathBuf> {
    let text = std::fs::read_to_string(root.join("private").join("gate.toml")).ok()?;
    let value = crate::toml::parse(&text).ok()?;
    let raw = value.get(key)?.as_str()?;
    if raw.trim().is_empty() {
        return None;
    }
    Some(PathBuf::from(raw))
}

fn gate_job_tmp(root: &Path) -> Option<PathBuf> {
    gate_toml_str(root, "job_tmp")
}

/// Resolves the build root directory in precedence order:
/// (1) `LICO_BUILD_ROOT` (if set and non-empty),
/// (2) `build_root` in `<root>/private/gate.toml` (if present and non-empty),
/// (3) `<root>/private/build`.
pub fn resolve_build_root_from(root: &Path, lico_build_root: Option<&OsStr>) -> PathBuf {
    if let Some(dir) = non_empty_path(lico_build_root) {
        return dir;
    }
    if let Some(dir) = gate_toml_str(root, "build_root") {
        return dir;
    }
    root.join("private/build")
}

/// Resolves the build root directory from the process environment and `<root>/private/gate.toml`.
pub fn resolve_build_root(root: &Path) -> PathBuf {
    resolve_build_root_from(root, std::env::var_os("LICO_BUILD_ROOT").as_deref())
}

/// Resolves the base directory for per-run test temporary folders in precedence order:
/// (1) `LICO_JOB_TMP` (if set and non-empty),
/// (2) `job_tmp` in `<root>/private/gate.toml` (if present and non-empty),
/// (3) `inherited_tmpdir` (if set and non-empty), falling back to `std::env::temp_dir()`.
pub fn resolve_job_tmp_from(root: &Path, lico_job_tmp: Option<&OsStr>, inherited_tmpdir: Option<&OsStr>) -> PathBuf {
    if let Some(dir) = non_empty_path(lico_job_tmp) {
        return dir;
    }
    if let Some(dir) = gate_job_tmp(root) {
        return dir;
    }
    if let Some(dir) = non_empty_path(inherited_tmpdir) {
        return dir;
    }
    std::env::temp_dir()
}

/// Resolves the base directory for per-run test temporary folders from the process environment and `<root>/private/gate.toml`.
pub fn resolve_job_tmp(root: &Path) -> PathBuf {
    resolve_job_tmp_from(root, std::env::var_os("LICO_JOB_TMP").as_deref(), std::env::var_os("TMPDIR").as_deref())
}

fn component_root(component: &Component) -> &Path {
    // Components live at `<root>/components/<name>`.
    component.dir.parent().and_then(Path::parent).unwrap_or(Path::new("."))
}

/// A short unique per-run temporary directory that is removed automatically on drop.
pub struct JobTmpDir {
    path: PathBuf,
}

impl JobTmpDir {
    pub fn create(base: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(base).map_err(|e| format!("job tmp base {}: {e}", base.display()))?;
        let pid = std::process::id();
        for _ in 0..1024 {
            let seq = NEXT_JOB_TMP.fetch_add(1, Ordering::Relaxed);
            let candidate = base.join(format!("lx-{pid:x}-{seq:x}"));
            match std::fs::create_dir(&candidate) {
                Ok(()) => return Ok(Self { path: candidate }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("job tmp {}: {e}", candidate.display())),
            }
        }
        Err(format!("job tmp {}: could not allocate a unique subdirectory", base.display()))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for JobTmpDir {
    fn drop(&mut self) {
        remove_job_tmp(&self.path);
    }
}

pub(crate) fn remove_job_tmp(path: &Path) {
    if std::fs::remove_dir_all(path).is_ok() {
        return;
    }
    #[cfg(unix)]
    make_tree_writable(path);
    let _ = std::fs::remove_dir_all(path);
}

#[cfg(unix)]
fn make_tree_writable(path: &Path) {
    use lico_os::unix::fs::PermissionsExt;
    let Ok(meta) = std::fs::symlink_metadata(path) else { return };
    if meta.file_type().is_symlink() {
        return;
    }
    let mut perms = meta.permissions();
    let extra = if meta.is_dir() { 0o700 } else { 0o600 };
    let mode = perms.mode();
    if mode & extra != extra {
        perms.set_mode(mode | extra);
        let _ = std::fs::set_permissions(path, perms);
    }
    if meta.is_dir() {
        if let Ok(rd) = std::fs::read_dir(path) {
            for entry in rd.flatten() {
                make_tree_writable(&entry.path());
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Run {
    pub passed: u64,
    pub failed: u64,
    pub ignored: u64,
    pub wall_s: f64,
    pub peak_mib: f64,
    pub compile_s: f64,
    /// Total compile wall time of the enclosing batch when `batch_size > 1`.
    pub batch_compile_s: Option<f64>,
    /// Number of components compiled together in the enclosing batch when > 1.
    pub batch_size: Option<usize>,
}

/// Result of compiling one or more components in a single `cargo test --no-run` batch.
#[derive(Debug, Clone, Default)]
pub struct CompiledBatch {
    pub binaries: BTreeMap<String, Vec<String>>,
    /// Total wall-clock seconds spent in `cargo test --no-run`.
    pub total_s: f64,
    /// Per-component attributed compile seconds (amortized across non-fresh components; 0.0 for fresh ones when others compiled).
    pub per_component_s: BTreeMap<String, f64>,
}

#[derive(Debug)]
pub struct BatchOutcome {
    pub name: String,
    pub result: Result<Run, String>,
    pub failure_text: String,
}

pub(crate) fn page_size() -> u64 {
    Command::new("getconf").arg("PAGESIZE").output().ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok()).unwrap_or(4096)
}

/// Snapshot of processes: (`pid -> resident bytes`, `ppid -> direct children`).
fn snapshot_procs(page: u64) -> (HashMap<u32, u64>, HashMap<u32, Vec<u32>>) {
    let mut rss = HashMap::new();
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    #[cfg(windows)]
    {
        let _ = page;
        for (pid, ppid, _) in lico_os::sys::processes() {
            if let Some((_, rss_kb)) = lico_os::sys::process_memory_kb(pid) {
                rss.insert(pid, rss_kb * 1024);
            }
            if pid != 0 && pid != ppid {
                children.entry(ppid).or_default().push(pid);
            }
        }
        return (rss, children);
    }
    #[cfg(not(windows))]
    {
        let Ok(rd) = std::fs::read_dir("/proc") else { return (rss, children) };
        for e in rd.flatten() {
            let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
            let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { continue };
            let Some(after) = stat.rfind(')').map(|i| &stat[i + 1..]) else { continue };
            let ppid = after.split_whitespace().nth(1).and_then(|f| f.parse::<u32>().ok()).unwrap_or(0);
            let bytes = std::fs::read_to_string(format!("/proc/{pid}/statm")).ok().and_then(|s| s.split_whitespace().nth(1).and_then(|f| f.parse::<u64>().ok())).unwrap_or(0) * page;
            rss.insert(pid, bytes);
            children.entry(ppid).or_default().push(pid);
        }
        (rss, children)
    }
}

/// Resident bytes summed over `root` and every descendant (including reparented orphans already seen in `known`).
fn tree_rss_from_snapshot(root: u32, known: &mut BTreeSet<u32>, rss: &HashMap<u32, u64>, children: &HashMap<u32, Vec<u32>>) -> u64 {
    known.retain(|p| rss.contains_key(p));
    let mut stack: Vec<u32> = known.iter().copied().collect();
    if known.insert(root) {
        stack.push(root);
    }
    while let Some(pid) = stack.pop() {
        if let Some(kids) = children.get(&pid) {
            for &kid in kids {
                if known.insert(kid) {
                    stack.push(kid);
                }
            }
        }
    }
    known.iter().filter_map(|p| rss.get(p)).sum()
}

struct WatchEntry {
    id: u64,
    root: u32,
    known: BTreeSet<u32>,
    peak: Arc<AtomicU64>,
}

struct SamplerState {
    stop: bool,
    watches: Vec<WatchEntry>,
}

/// Shared `/proc` sampler: one scan every 40 ms tracks the peak process-tree RSS of any number of concurrent test binaries.
struct Sampler {
    shared: Arc<(Mutex<SamplerState>, Condvar)>,
    next_id: AtomicU64,
    thread: Option<std::thread::JoinHandle<()>>,
}

struct WatchGuard<'a> {
    sampler: &'a Sampler,
    id: u64,
    peak: Arc<AtomicU64>,
}

impl Sampler {
    fn start(page: u64) -> Self {
        let shared = Arc::new((Mutex::new(SamplerState { stop: false, watches: Vec::new() }), Condvar::new()));
        let worker = shared.clone();
        let thread = std::thread::spawn(move || {
            let (lock, cv) = &*worker;
            loop {
                let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
                while !state.stop && state.watches.is_empty() {
                    state = cv.wait(state).unwrap_or_else(|e| e.into_inner());
                }
                if state.stop {
                    break;
                }
                drop(state);
                let (rss, children) = snapshot_procs(page);
                let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
                for w in &mut state.watches {
                    let bytes = tree_rss_from_snapshot(w.root, &mut w.known, &rss, &children);
                    w.peak.fetch_max(bytes, Ordering::SeqCst);
                }
                if !state.stop {
                    let _ = cv.wait_timeout(state, Duration::from_millis(40)).unwrap_or_else(|e| e.into_inner());
                }
            }
        });
        Self { shared, next_id: AtomicU64::new(1), thread: Some(thread) }
    }

    fn watch(&self, root: u32) -> WatchGuard<'_> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let peak = Arc::new(AtomicU64::new(0));
        let (lock, cv) = &*self.shared;
        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        state.watches.push(WatchEntry { id, root, known: BTreeSet::new(), peak: peak.clone() });
        cv.notify_all();
        drop(state);
        WatchGuard { sampler: self, id, peak }
    }
}

impl Drop for Sampler {
    fn drop(&mut self) {
        let (lock, cv) = &*self.shared;
        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        state.stop = true;
        cv.notify_all();
        drop(state);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl WatchGuard<'_> {
    fn finish(self) -> f64 {
        let (lock, _) = &*self.sampler.shared;
        let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
        state.watches.retain(|w| w.id != self.id);
        drop(state);
        self.peak.load(Ordering::SeqCst) as f64 / 1_048_576.0
    }
}

fn measured_with(root: &Path, mut command: Command, sampler: &Sampler, job_tmp_base: &Path) -> Result<(String, f64, f64), String> {
    let job_tmp = JobTmpDir::create(job_tmp_base)?;
    let beside = JobTmpDir::create(job_tmp_base)?; // (not in TMPDIR: a test may count what is there)
    crate::stage::home_of_its_own(root, &mut command, &beside.path().join("h"))?;
    command.stdin(Stdio::null()).env("TMPDIR", job_tmp.path());
    let start = Instant::now();
    let child = command.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    let watch = sampler.watch(child.id());
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let wall = start.elapsed().as_secs_f64();
    let peak = watch.finish();
    let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    Ok((text, wall, peak))
}

/// Runs `command` to its end and returns its stdout, the wall time and the peak of its process tree.
pub(crate) fn measured(command: Command) -> Result<(String, f64, f64), String> {
    let base = resolve_job_tmp(Path::new("."));
    let sampler = Sampler::start(page_size());
    measured_with(Path::new("."), command, &sampler, &base)
}

pub(crate) fn has_gate_profile(root: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(root.join("Cargo.toml")) else {
        return false;
    };
    crate::toml::parse(&text).ok().is_some_and(|v| v.get("profile").and_then(|p| p.get("gate")).is_some())
}

fn norm_manifest(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Matches `cargo test --no-run --message-format=json` artifacts to `components` by exact manifest path (never substring matching on package id),
/// and also returns the set of component names that had at least one non-fresh test artifact compiled in this invocation.
pub fn match_test_binaries_with_freshness(stdout: &str, components: &[&Component]) -> (BTreeMap<String, Vec<String>>, BTreeSet<String>) {
    let mut by_manifest: BTreeMap<PathBuf, &str> = BTreeMap::new();
    for c in components {
        by_manifest.insert(norm_manifest(&c.dir.join("Cargo.toml")), c.name.as_str());
    }
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut non_fresh: BTreeSet<String> = BTreeSet::new();
    for line in stdout.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        if v["reason"] != "compiler-artifact" || v["profile"]["test"] != true {
            continue;
        }
        let Some(exe) = v["executable"].as_str() else { continue };
        let Some(manifest) = v["manifest_path"].as_str() else { continue };
        if let Some(&name) = by_manifest.get(&norm_manifest(Path::new(manifest))) {
            out.entry(name.to_string()).or_default().push(exe.to_string());
            if !v["fresh"].as_bool().unwrap_or(false) {
                non_fresh.insert(name.to_string());
            }
        }
    }
    (out, non_fresh)
}

/// Matches `cargo test --no-run --message-format=json` artifacts to `components` by exact manifest path (never substring matching on package id).
pub fn match_test_binaries(stdout: &str, components: &[&Component]) -> BTreeMap<String, Vec<String>> {
    match_test_binaries_with_freshness(stdout, components).0
}

/// Attributes batch compile wall time across `components`:
/// - For a single component, attributes the full `total_s`.
/// - For a multi-component batch where some components compiled (`non_fresh`), divides `total_s` equally across compiled components and attributes `0.0` to fresh ones.
/// - When all components in a batch were fresh (cached), divides Cargo's check overhead equally across `components`.
pub fn attribute_compile_s(components: &[&Component], non_fresh: &BTreeSet<String>, total_s: f64) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    if components.is_empty() {
        return out;
    }
    if components.len() == 1 {
        out.insert(components[0].name.clone(), total_s);
        return out;
    }
    let compiled = components.iter().filter(|c| non_fresh.contains(&c.name)).count();
    if compiled > 0 {
        let share = total_s / compiled as f64;
        for c in components {
            out.insert(c.name.clone(), if non_fresh.contains(&c.name) { share } else { 0.0 });
        }
    } else {
        let share = total_s / components.len() as f64;
        for c in components {
            out.insert(c.name.clone(), share);
        }
    }
    out
}

/// Compute `RUSTFLAGS` enabling rustc's bundled `rust-lld` linker when present and not already configured.
pub fn lld_rustflags(existing: &str, sysroot: &Path, host: &str) -> Option<String> {
    if existing.contains("-fuse-ld=") {
        return None;
    }
    let gcc_ld = sysroot.join("lib").join("rustlib").join(host).join("bin").join("gcc-ld");
    if !gcc_ld.join("ld.lld").is_file() {
        return None;
    }
    let dir_str = gcc_ld.display().to_string();
    if dir_str.contains(char::is_whitespace) {
        return None;
    }
    let flag = format!("-C link-arg=-B{dir_str} -C link-arg=-fuse-ld=lld");
    if existing.trim().is_empty() {
        Some(flag)
    } else {
        Some(format!("{} {flag}", existing.trim()))
    }
}

fn detected_lld_rustflags() -> Option<String> {
    if std::env::var_os("CARGO_ENCODED_RUSTFLAGS").is_some_and(|v| !v.is_empty()) {
        return None;
    }
    let sysroot = Command::new("rustc").args(["--print", "sysroot"]).output().ok().filter(|o| o.status.success())?;
    let sysroot = PathBuf::from(String::from_utf8_lossy(&sysroot.stdout).trim());
    let vv = Command::new("rustc").arg("-vV").output().ok().filter(|o| o.status.success())?;
    let vv_text = String::from_utf8_lossy(&vv.stdout);
    let host = vv_text.lines().find_map(|l| l.strip_prefix("host: ")).map(str::trim)?;
    let existing = std::env::var("RUSTFLAGS").unwrap_or_default();
    lld_rustflags(&existing, &sysroot, host)
}

/// Builds the `cargo test --no-run` argument list for `components`.
pub fn compile_args(root: &Path, components: &[&Component], target: &Path) -> Vec<std::ffi::OsString> {
    let mut args: Vec<std::ffi::OsString> = ["test", "--offline", "--no-run", "--message-format=json"].into_iter().map(Into::into).collect();
    if has_gate_profile(root) {
        for a in ["--profile", "gate", "--config", "profile.gate.package.lico-core.opt-level=0"] {
            args.push(a.into());
        }
    }
    for c in components {
        args.push("-p".into());
        args.push(c.name.as_str().into());
    }
    args.push("--target-dir".into());
    args.push(target.as_os_str().to_os_string());
    args
}

/// Compiles the test binaries of all `components` in a single `cargo test --no-run` invocation, returning binaries, total batch compile time, and per-component attributed compile times.
pub fn compile_many_attributed(root: &Path, components: &[&Component], target: &Path) -> Result<CompiledBatch, String> {
    if components.is_empty() {
        return Ok(CompiledBatch::default());
    }
    let compile_start = Instant::now();
    let mut cmd = Command::new("cargo");
    cmd.args(compile_args(root, components, target));
    if let Some(flags) = detected_lld_rustflags() {
        cmd.env("RUSTFLAGS", flags);
    }
    let built = cmd
        .current_dir(root)
        .env("CARGO_NET_OFFLINE", "true")
        .output()
        .map_err(|e| format!("cargo: {e}"))?;
    if !built.status.success() {
        let err = String::from_utf8_lossy(&built.stderr);
        let label = if components.len() == 1 { components[0].name.clone() } else { format!("{} components", components.len()) };
        return Err(format!("{label}: the tests do not compile:\n{}", err.lines().rev().take(20).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n")));
    }
    let total_s = compile_start.elapsed().as_secs_f64();
    let (binaries, non_fresh) = match_test_binaries_with_freshness(&String::from_utf8_lossy(&built.stdout), components);
    let per_component_s = attribute_compile_s(components, &non_fresh, total_s);
    Ok(CompiledBatch { binaries, total_s, per_component_s })
}

/// Compiles the test binaries of all `components` in a single `cargo test --no-run` invocation.
pub fn compile_many(root: &Path, components: &[&Component], target: &Path) -> Result<(BTreeMap<String, Vec<String>>, f64), String> {
    let batch = compile_many_attributed(root, components, target)?;
    Ok((batch.binaries, batch.total_s))
}

fn run_one_compiled(root: &Path, component: &Component, binaries: &[String], compile_s: f64, batch_meta: Option<(f64, usize)>, sampler: &Sampler) -> (Result<Run, String>, String) {
    let (batch_compile_s, batch_size) = match batch_meta {
        Some((s, n)) if n > 1 => (Some(s), Some(n)),
        _ => (None, None),
    };
    let mut run = Run { compile_s, batch_compile_s, batch_size, ..Run::default() };
    let mut failures = Vec::new();
    let job_tmp_base = resolve_job_tmp(root);
    for exe in binaries {
        let mut command = Command::new(exe);
        command.current_dir(&component.dir).env("CARGO_MANIFEST_DIR", &component.dir).env("CARGO_PKG_NAME", &component.name);
        let (text, wall, peak) = match measured_with(root, command, sampler, &job_tmp_base) {
            Ok(v) => v,
            Err(e) => return (Err(format!("{}: {e}", component.name)), failures.join("\n")),
        };
        run.wall_s += wall;
        run.peak_mib = run.peak_mib.max(peak);
        if text.lines().any(|l| l.starts_with("test result: FAILED")) {
            let f = failures_of(&text); // a flake that cannot be repeated must still say which test it was
            if !f.is_empty() {
                failures.push(f);
            }
        }
        for line in text.lines().filter(|l| l.starts_with("test result:")) {
            let count = |word: &str| line.split(';').find(|p| p.trim_end().ends_with(word)).and_then(|p| p.split_whitespace().rev().nth(1).and_then(|n| n.parse::<u64>().ok())).unwrap_or(0);
            run.passed += count("passed");
            run.failed += count("failed");
            run.ignored += count("ignored");
        }
    }
    (Ok(run), failures.join("\n"))
}

/// Default bounded worker count for parallel component test runs.
pub fn default_jobs(count: usize) -> usize {
    let cores = std::thread::available_parallelism().map(std::num::NonZeroUsize::get).unwrap_or(1);
    count.clamp(1, (cores / 3).clamp(1, 4))
}

/// Runs pre-compiled test binaries for `components` in parallel (bounded by `jobs`) using per-component attributed compile times.
pub fn run_compiled_batch(components: &[&Component], batch: &CompiledBatch, jobs: usize) -> Vec<BatchOutcome> {
    if components.is_empty() {
        return Vec::new();
    }
    let workers = jobs.clamp(1, components.len());
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<BatchOutcome>>> = Mutex::new((0..components.len()).map(|_| None).collect());
    let sampler = Sampler::start(page_size());
    let batch_meta = (components.len() > 1).then_some((batch.total_s, components.len()));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let idx = next.fetch_add(1, Ordering::Relaxed);
                    let Some(component) = components.get(idx) else { break };
                    let exes = batch.binaries.get(&component.name).map(Vec::as_slice).unwrap_or(&[]);
                    let compile_s = batch.per_component_s.get(&component.name).copied().unwrap_or(batch.total_s / components.len() as f64);
                    let (result, failure_text) = run_one_compiled(component_root(component), component, exes, compile_s, batch_meta, &sampler);
                    results.lock().unwrap_or_else(|e| e.into_inner())[idx] = Some(BatchOutcome { name: component.name.clone(), result, failure_text });
                }
            });
        }
    });
    results.into_inner().unwrap_or_else(|e| e.into_inner()).into_iter().flatten().collect()
}

/// Runs pre-compiled test binaries for `components` in parallel (bounded by `jobs`), amortizing `compile_s` across `components`.
pub fn run_compiled_many(components: &[&Component], binaries: &BTreeMap<String, Vec<String>>, compile_s: f64, jobs: usize) -> Vec<BatchOutcome> {
    let share = if components.is_empty() { 0.0 } else { compile_s / components.len() as f64 };
    let per_component_s = components.iter().map(|c| (c.name.clone(), share)).collect();
    let batch = CompiledBatch { binaries: binaries.clone(), total_s: compile_s, per_component_s };
    run_compiled_batch(components, &batch, jobs)
}

/// Compiles the tests of `component` (its own target directory `target`) and runs each test binary alone.
pub fn run(root: &Path, component: &Component, target: &Path) -> Result<Run, String> {
    let (binaries, compile_s) = compile_many(root, &[component], target)?;
    let exes = binaries.get(&component.name).map(Vec::as_slice).unwrap_or(&[]);
    let sampler = Sampler::start(page_size());
    let (result, failure_text) = run_one_compiled(root, component, exes, compile_s, None, &sampler);
    if !failure_text.is_empty() {
        eprintln!("{failure_text}");
    }
    result
}

/// The lines of a test binary's output that say which tests failed and why (the `FAILED` lines, and each panic with the two lines after it), at most 40.
pub fn failures_of(text: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    let mut after_panic = 0;
    for line in text.lines() {
        if line.starts_with("test ") && line.ends_with("FAILED") {
            out.push(line);
        } else if line.starts_with("thread '") || line.contains("panicked at") {
            out.push(line);
            after_panic = 2;
        } else if after_panic > 0 {
            out.push(line);
            after_panic -= 1;
        }
    }
    out.truncate(40);
    out.join("\n")
}

/// What a run exceeded of the manifest's budget, in words; None when it is inside.
pub fn over_budget(run: &Run, component: &Component) -> Option<String> {
    let mut why = Vec::new();
    if run.peak_mib > component.budget_mib as f64 {
        why.push(format!("{}: the peak memory of its tests, {:.1} MiB, is over its budget of {} MiB", component.name, run.peak_mib, component.budget_mib));
    }
    if run.wall_s > component.budget_s as f64 {
        why.push(format!("{}: its tests took {:.1} seconds, over its budget of {} seconds", component.name, run.wall_s, component.budget_s));
    }
    (!why.is_empty()).then(|| why.join("; "))
}

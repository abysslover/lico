//! Components (`components/<name>/`): the manifest check, the graph check and receipts.
//!
//! A component's `Cargo.toml` carries `[package.metadata.lico]`: `purpose` (one sentence), `spec` (the file, default `SPEC.md`), `depends` (the components it may use, which must
//! be exactly its path dependencies on other components), `external` (programs its tests need), `budget = { mib, seconds }` (default 256 MiB and 30 s). A receipt (`RECEIPT.json`
//! next to the component) records a hash of the component's inputs and the result of its last isolated run; `verify` says which input changed when it no longer matches.

use crate::{runner, sha256, solid_surface, toml};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Component {
    pub name: String,
    pub dir: PathBuf,
    pub version: String,
    pub purpose: String,
    pub spec: String,
    pub depends: Vec<String>,
    pub external: Vec<String>,
    pub budget_mib: u64,
    pub budget_s: u64,
    /// The path dependencies of `Cargo.toml` that point at other components.
    pub path_deps: Vec<String>,
    /// The path dependencies of `[dev-dependencies]` on other components: not dependencies, but inputs of the tests, so they are in the hash.
    pub dev_deps: Vec<String>,
    /// The other dependencies (crates from the registry), by name.
    pub crates: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Hashed {
    pub hash: String,
    pub surface_hash: String,
    pub files: Vec<(String, String)>,
    pub deps: Vec<(String, String)>,
    pub lock: String,
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

pub fn discover(root: &Path) -> Result<Vec<Component>, String> {
    let dir = root.join("components");
    let mut names: Vec<PathBuf> = match std::fs::read_dir(&dir) {
        Ok(rd) => rd.flatten().map(|e| e.path()).filter(|p| p.join("Cargo.toml").is_file()).collect(),
        Err(_) => Vec::new(),
    };
    names.sort();
    let mut out = Vec::new();
    for path in names {
        let text = std::fs::read_to_string(path.join("Cargo.toml")).map_err(|e| format!("{}: {e}", path.display()))?;
        let v = toml::parse(&text).map_err(|e| format!("{}: Cargo.toml: {e}", path.display()))?;
        let name = v["package"]["name"].as_str().ok_or_else(|| format!("{}: Cargo.toml has no package name", path.display()))?.to_string();
        let lico = &v["package"]["metadata"]["lico"];
        let mut path_deps = Vec::new();
        let mut dev_deps = Vec::new();
        let mut crates = Vec::new();
        if let Some(deps) = v["dependencies"].as_object() {
            for (dep, spec) in deps {
                match spec.get("path").and_then(Value::as_str) {
                    Some(p) if p.starts_with("../") => path_deps.push(dep.clone()),
                    Some(_) => {}
                    None => crates.push(dep.clone()),
                }
            }
        }
        if let Some(deps) = v["dev-dependencies"].as_object() {
            for (dep, spec) in deps {
                match spec.get("path").and_then(Value::as_str) {
                    Some(p) if p.starts_with("../") => dev_deps.push(dep.clone()),
                    Some(_) => {}
                    None => crates.push(dep.clone()),
                }
            }
        }
        out.push(Component {
            name,
            dir: path.clone(),
            version: v["package"]["version"].as_str().unwrap_or("").to_string(),
            purpose: lico["purpose"].as_str().unwrap_or("").to_string(),
            spec: lico["spec"].as_str().unwrap_or("SPEC.md").to_string(),
            depends: strings(&lico["depends"]),
            external: strings(&lico["external"]),
            budget_mib: lico["budget"]["mib"].as_u64().unwrap_or(BUDGET_MIB),
            budget_s: lico["budget"]["seconds"].as_u64().unwrap_or(BUDGET_S),
            path_deps,
            dev_deps,
            crates,
        });
    }
    Ok(out)
}

/// The budget of a component's tests when its manifest says none, and the most a manifest may say (M28-P09: nine components carried 60 s with no measure behind it).
pub const BUDGET_MIB: u64 = 256;
pub const BUDGET_S: u64 = 30;

/// The problems of the manifests and of the dependency graph of the components; empty when there is none.
pub fn check(root: &Path) -> Vec<String> {
    let all = match discover(root) {
        Ok(a) => a,
        Err(e) => return vec![e],
    };
    let mut problems = Vec::new();
    let names: BTreeSet<&str> = all.iter().map(|c| c.name.as_str()).collect();
    if names.len() != all.len() {
        problems.push("two components have the same name".to_string());
    }
    for c in &all {
        if c.purpose.trim().is_empty() {
            problems.push(format!("{}: the manifest has no purpose", c.name));
        }
        if c.version.is_empty() {
            problems.push(format!("{}: the manifest has no version", c.name));
        }
        if !c.dir.join(&c.spec).is_file() {
            problems.push(format!("{}: {} is missing", c.name, c.spec));
        }
        if c.budget_mib == 0 || c.budget_s == 0 {
            problems.push(format!("{}: the budget must be positive", c.name));
        }
        if c.budget_mib > BUDGET_MIB || c.budget_s > BUDGET_S {
            problems.push(format!("{}: the budget is {} MiB and {} s, over the limit of a component ({BUDGET_MIB} MiB, {BUDGET_S} s): the limit is not raised for one component", c.name, c.budget_mib, c.budget_s));
        }
        for d in &c.path_deps {
            if !c.depends.contains(d) {
                problems.push(format!("{} depends on {} in Cargo.toml but the manifest does not list it", c.name, d));
            }
        }
        for d in &c.depends {
            if !names.contains(d.as_str()) {
                problems.push(format!("{} lists {} which is not a component", c.name, d));
            } else if !c.path_deps.contains(d) {
                problems.push(format!("{} lists {} but does not depend on it", c.name, d));
            }
        }
    }
    // cycles among the components (listed and real dependencies together)
    let edges: BTreeMap<&str, Vec<&str>> = all.iter().map(|c| (c.name.as_str(), c.depends.iter().chain(c.path_deps.iter()).map(String::as_str).filter(|d| names.contains(d)).collect())).collect();
    let mut state: BTreeMap<&str, u8> = BTreeMap::new();
    let mut found: Option<Vec<String>> = None;
    fn visit<'a>(n: &'a str, edges: &BTreeMap<&'a str, Vec<&'a str>>, state: &mut BTreeMap<&'a str, u8>, stack: &mut Vec<&'a str>, found: &mut Option<Vec<String>>) {
        if found.is_some() {
            return;
        }
        state.insert(n, 1);
        stack.push(n);
        for &m in edges.get(n).map(|v| v.as_slice()).unwrap_or(&[]) {
            match state.get(m).copied().unwrap_or(0) {
                0 => visit(m, edges, state, stack, found),
                1 => {
                    let at = stack.iter().position(|&x| x == m).unwrap_or(0);
                    let mut cycle: Vec<String> = stack[at..].iter().map(|s| s.to_string()).collect();
                    cycle.push(m.to_string());
                    *found = Some(cycle);
                    return;
                }
                _ => {}
            }
        }
        stack.pop();
        state.insert(n, 2);
    }
    for n in edges.keys() {
        if state.get(n).copied().unwrap_or(0) == 0 {
            visit(n, &edges, &mut state, &mut Vec::new(), &mut found);
        }
    }
    if let Some(cycle) = found {
        problems.push(format!("cycle among components: {}", cycle.join(" -> ")));
    }
    problems
}

fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if p.is_dir() {
            if name == "target" || name.starts_with('.') {
                continue;
            }
            walk(&p, base, out);
        } else if name != "RECEIPT.json" {
            out.push(p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"));
        }
    }
}

/// Parsed `Cargo.lock` index so hashing many components parses the lock file once instead of once per component.
#[derive(Debug, Default)]
pub struct LockIndex {
    by_name: BTreeMap<String, Vec<(String, String, Vec<String>)>>,
}

impl LockIndex {
    pub fn load(root: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(root.join("Cargo.lock")) else {
            return Self::default();
        };
        let Ok(v) = toml::parse(&text) else {
            return Self::default();
        };
        let mut by_name: BTreeMap<String, Vec<(String, String, Vec<String>)>> = BTreeMap::new();
        if let Some(packages) = v["package"].as_array() {
            for p in packages {
                let name = p["name"].as_str().unwrap_or("").to_string();
                let version = p["version"].as_str().unwrap_or("").to_string();
                let checksum = p["checksum"].as_str().unwrap_or("").to_string();
                let deps = strings(&p["dependencies"]).into_iter().map(|d| d.split(' ').next().unwrap_or("").to_string()).collect();
                by_name.entry(name).or_default().push((version, checksum, deps));
            }
        }
        Self { by_name }
    }

    /// The lock file entries of the registry crates a component uses, with everything they use in turn: `name version checksum` lines, sorted, hashed.
    pub fn digest(&self, crates: &[String]) -> String {
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut todo: Vec<String> = crates.to_vec();
        let mut lines = BTreeSet::new();
        while let Some(n) = todo.pop() {
            if !seen.insert(n.clone()) {
                continue;
            }
            if let Some(entries) = self.by_name.get(&n) {
                for (version, checksum, deps) in entries {
                    lines.insert(format!("{n} {version} {checksum}"));
                    for d in deps {
                        todo.push(d.clone());
                    }
                }
            }
        }
        if lines.is_empty() {
            return String::new();
        }
        sha256::hex(lines.into_iter().collect::<Vec<_>>().join("\n").as_bytes())
    }
}

pub fn hash(root: &Path, name: &str, toolchain: &str) -> Result<Hashed, String> {
    let all = discover(root)?;
    let lock = LockIndex::load(root);
    let solid = solid_surface::SolidIndex::load(root);
    hash_in(&all, &lock, &solid, name, toolchain, &mut Vec::new(), &mut BTreeMap::new())
}

/// Computes (or reuses from `done`) the input hash of `name` using pre-loaded indexes.
pub fn hash_cached(all: &[Component], lock: &LockIndex, solid: &solid_surface::SolidIndex, name: &str, toolchain: &str, done: &mut BTreeMap<String, Hashed>) -> Result<Hashed, String> {
    hash_in(all, lock, solid, name, toolchain, &mut Vec::new(), done)
}

const HASH_THREADS: usize = 4;

struct LocalHash {
    files: Vec<(String, String)>,
    surface_files: Vec<(String, String)>,
    lock: String,
}

fn compute_local(c: &Component, lock: &LockIndex, solid: &solid_surface::SolidIndex) -> Result<LocalHash, String> {
    let comp_dir_name = c.dir.file_name().and_then(|n| n.to_str()).unwrap_or(&c.name);
    let repo_root = c.dir.parent().and_then(Path::parent);
    let mut rel = Vec::new();
    walk(&c.dir, &c.dir, &mut rel);
    rel.sort();

    // Order entries by repo-relative path (`components/<dir>/...` before `tests/components/<dir>/...`)
    // so `test_lines` matches `solid_surface::test_lines_from_paths` identically.
    let mut entries: Vec<(String, PathBuf, String)> = rel
        .into_iter()
        .map(|r| {
            let path = c.dir.join(&r);
            let repo_rel = format!("components/{comp_dir_name}/{r}");
            (r, path, repo_rel)
        })
        .collect();
    if let Some(ext_dir) = repo_root.map(|r| r.join("tests").join("components").join(comp_dir_name)).filter(|p| p.is_dir()) {
        let mut ext_rel = Vec::new();
        walk(&ext_dir, &ext_dir, &mut ext_rel);
        ext_rel.sort();
        for r in ext_rel {
            let key = format!("tests/components/{comp_dir_name}/{r}");
            let path = ext_dir.join(&r);
            entries.push((key.clone(), path, key));
        }
    }

    let check_solid = solid.has_component(comp_dir_name) && repo_root.is_some();

    let mut files = Vec::with_capacity(entries.len());
    let mut test_lines = Vec::new();
    let mut solid_candidates: Vec<(usize, &str, solid_surface::AnalyzedSource)> = Vec::new();

    for (idx, (key, disk_path, repo_rel)) in entries.into_iter().enumerate() {
        let bytes = std::fs::read(&disk_path).map_err(|e| format!("{}: {key}: {e}", c.name))?;
        let raw_h = sha256::hex(&bytes);
        if check_solid {
            let is_rs = key.ends_with(".rs");
            let rec = solid.get(&repo_rel).filter(|rec| rec.changes > 0);
            if is_rs || rec.is_some() {
                let text = solid_surface::decode_text_lossy(&bytes);
                let source_matches = rec.is_some_and(|rec| {
                    let source_h = if matches!(&text, std::borrow::Cow::Borrowed(_)) {
                        raw_h.clone()
                    } else {
                        sha256::hex(text.as_bytes())
                    };
                    source_h == rec.source
                });
                if is_rs {
                    if let Some(analyzed) = solid_surface::push_test_lines(&repo_rel, &text, source_matches, &mut test_lines) {
                        if let Some(rec) = rec {
                            solid_candidates.push((idx, rec.tests.as_str(), analyzed));
                        }
                    }
                } else if source_matches {
                    if let (Some(rec), Ok(analyzed)) = (rec, solid_surface::AnalyzedSource::parse(&text)) {
                        solid_candidates.push((idx, rec.tests.as_str(), analyzed));
                    }
                }
            }
        }
        files.push((key, raw_h));
    }

    let mut surface_files = files.clone();
    if !solid_candidates.is_empty() {
        let tests_digest = solid_surface::digest_lines(&test_lines);
        for (idx, expected_tests, analyzed) in solid_candidates {
            if tests_digest == expected_tests {
                surface_files[idx].1 = analyzed.surface_digest();
            }
        }
    }

    Ok(LocalHash { files, surface_files, lock: lock.digest(&c.crates) })
}

fn hash_locals_parallel(all: &[Component], lock: &LockIndex, solid: &solid_surface::SolidIndex, targets: &[usize]) -> BTreeMap<String, Result<LocalHash, String>> {
    if targets.len() <= 1 {
        return targets
            .iter()
            .map(|&idx| {
                let c = &all[idx];
                (c.name.clone(), compute_local(c, lock, solid))
            })
            .collect();
    }
    let workers = HASH_THREADS.min(targets.len());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut buckets: Vec<Vec<(String, Result<LocalHash, String>)>> = (0..workers).map(|_| Vec::new()).collect();
    std::thread::scope(|s| {
        let next_ref = &next;
        for bucket in &mut buckets {
            s.spawn(move || loop {
                let i = next_ref.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= targets.len() {
                    break;
                }
                let c = &all[targets[i]];
                bucket.push((c.name.clone(), compute_local(c, lock, solid)));
            });
        }
    });
    buckets.into_iter().flatten().collect()
}

fn collect_needed_targets(all: &[Component], roots: &[usize], done: &BTreeMap<String, Hashed>) -> Vec<usize> {
    let by_name: BTreeMap<&str, usize> = all.iter().enumerate().map(|(i, c)| (c.name.as_str(), i)).collect();
    let mut seen = BTreeSet::new();
    let mut stack: Vec<usize> = roots.to_vec();
    while let Some(idx) = stack.pop() {
        let c = &all[idx];
        if done.contains_key(&c.name) || !seen.insert(idx) {
            continue;
        }
        for d in c.depends.iter().chain(c.dev_deps.iter()) {
            if let Some(&dep_idx) = by_name.get(d.as_str()) {
                stack.push(dep_idx);
            }
        }
    }
    seen.into_iter().collect()
}

fn hash_from_locals(
    all: &[Component],
    locals: &BTreeMap<String, Result<LocalHash, String>>,
    lock: &LockIndex,
    solid: &solid_surface::SolidIndex,
    name: &str,
    toolchain: &str,
    stack: &mut Vec<String>,
    done: &mut BTreeMap<String, Hashed>,
) -> Result<Hashed, String> {
    if let Some(h) = done.get(name) {
        return Ok(h.clone());
    }
    if stack.iter().any(|s| s == name) {
        return Err(format!("cycle among components: {} -> {name}", stack.join(" -> ")));
    }
    let c = all.iter().find(|c| c.name == name).ok_or_else(|| format!("no component named {name}"))?;
    stack.push(name.to_string());
    let local = match locals.get(name) {
        Some(Ok(l)) => l,
        Some(Err(e)) => {
            stack.pop();
            return Err(e.clone());
        }
        None => {
            stack.pop();
            return hash_in(all, lock, solid, name, toolchain, stack, done);
        }
    };
    let mut deps = Vec::new();
    let mut listed = c.depends.clone();
    listed.sort();
    for d in &listed {
        deps.push((d.clone(), hash_from_locals(all, locals, lock, solid, d, toolchain, stack, done)?.surface_hash));
    }
    let mut dev: Vec<&String> = c.dev_deps.iter().filter(|d| !c.depends.contains(d) && all.iter().any(|a| &a.name == *d)).collect();
    dev.sort();
    for d in dev {
        deps.push((format!("{d} (dev)"), hash_from_locals(all, locals, lock, solid, d, toolchain, stack, done)?.surface_hash));
    }
    stack.pop();
    let hashed = finish_hash(local, deps, toolchain);
    done.insert(name.to_string(), hashed.clone());
    Ok(hashed)
}

fn finish_hash(local: &LocalHash, deps: Vec<(String, String)>, toolchain: &str) -> Hashed {
    let mut tail = String::from("dependencies\n");
    for (d, h) in &deps {
        tail.push_str(&format!("{d} {h}\n"));
    }
    tail.push_str(&format!("lock\n{}\ntoolchain\n{toolchain}\n", local.lock));
    let mut text = String::from("files\n");
    for (p, h) in &local.files {
        text.push_str(&format!("{p} {h}\n"));
    }
    text.push_str(&tail);
    let mut surface_text = String::from("files\n");
    for (p, h) in &local.surface_files {
        surface_text.push_str(&format!("{p} {h}\n"));
    }
    surface_text.push_str(&tail);
    Hashed {
        hash: sha256::hex(text.as_bytes()),
        surface_hash: sha256::hex(surface_text.as_bytes()),
        files: local.files.clone(),
        deps,
        lock: local.lock.clone(),
    }
}

/// `done` holds the components hashed before: a component is read once, however many others depend on it.
fn hash_in(all: &[Component], lock: &LockIndex, solid: &solid_surface::SolidIndex, name: &str, toolchain: &str, stack: &mut Vec<String>, done: &mut BTreeMap<String, Hashed>) -> Result<Hashed, String> {
    if let Some(h) = done.get(name) {
        return Ok(h.clone());
    }
    if stack.iter().any(|s| s == name) {
        return Err(format!("cycle among components: {} -> {name}", stack.join(" -> ")));
    }
    let c = all.iter().find(|c| c.name == name).ok_or_else(|| format!("no component named {name}"))?;
    stack.push(name.to_string());
    let local = compute_local(c, lock, solid)?;
    let mut deps = Vec::new();
    let mut listed = c.depends.clone();
    listed.sort();
    for d in &listed {
        deps.push((d.clone(), hash_in(all, lock, solid, d, toolchain, stack, done)?.surface_hash));
    }
    let mut dev: Vec<&String> = c.dev_deps.iter().filter(|d| !c.depends.contains(d) && all.iter().any(|a| &a.name == *d)).collect();
    dev.sort();
    for d in dev {
        deps.push((format!("{d} (dev)"), hash_in(all, lock, solid, d, toolchain, stack, done)?.surface_hash));
    }
    stack.pop();
    let hashed = finish_hash(&local, deps, toolchain);
    done.insert(name.to_string(), hashed.clone());
    Ok(hashed)
}

/// Hash every component in parallel (up to 4 threads) before resolving dependency hashes into `done`.
pub fn hash_all(root: &Path, toolchain: &str) -> Result<BTreeMap<String, Hashed>, String> {
    let all = discover(root)?;
    let lock = LockIndex::load(root);
    let solid = solid_surface::SolidIndex::load(root);
    let targets: Vec<usize> = (0..all.len()).collect();
    let locals = hash_locals_parallel(&all, &lock, &solid, &targets);
    let mut done = BTreeMap::new();
    for c in &all {
        hash_from_locals(&all, &locals, &lock, &solid, &c.name, toolchain, &mut Vec::new(), &mut done)?;
    }
    Ok(done)
}

fn today() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let z = secs / 86_400 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", if m <= 2 { y + 1 } else { y }, m, d)
}

/// Writes `RECEIPT.json` next to `c` using an already-computed `Hashed` input digest.
pub fn record_with_hash(c: &Component, h: &Hashed, toolchain: &str, run: &runner::Run) -> Result<(), String> {
    let mut cost = json!({
        "wall_s": (run.wall_s * 100.0).round() / 100.0,
        "peak_mib": (run.peak_mib * 10.0).round() / 10.0,
        "compile_s": (run.compile_s * 10.0).round() / 10.0,
        "budget": {"mib": c.budget_mib, "seconds": c.budget_s},
    });
    if let (Some(batch_s), Some(batch_n)) = (run.batch_compile_s, run.batch_size) {
        if batch_n > 1 {
            cost["batch_compile_s"] = json!((batch_s * 10.0).round() / 10.0);
            cost["batch_size"] = json!(batch_n);
        }
    }
    let receipt = json!({
        "component": c.name,
        "version": c.version,
        "hash": h.hash,
        "surface_hash": h.surface_hash,
        "inputs": {
            "files": h.files.iter().map(|(p, s)| json!([p, s])).collect::<Vec<_>>(),
            "dependencies": h.deps.iter().map(|(d, s)| json!({"name": d, "hash": s})).collect::<Vec<_>>(),
            "externals": c.external,
            "lock": h.lock,
            "toolchain": toolchain,
        },
        "result": {"passed": run.passed, "failed": run.failed, "ignored": run.ignored, "count": run.passed + run.failed + run.ignored},
        "cost": cost,
        "tool": format!("lico-xtask {}", env!("CARGO_PKG_VERSION")),
        "date": today(),
    });
    let text = serde_json::to_string_pretty(&receipt).map_err(|e| e.to_string())? + "\n";
    std::fs::write(c.dir.join("RECEIPT.json"), text).map_err(|e| format!("{}: {e}", c.name))
}

/// Writes `RECEIPT.json` next to the component: the hash of its inputs, what they were, the result and the cost of the run.
pub fn record(root: &Path, name: &str, toolchain: &str, run: &runner::Run) -> Result<(), String> {
    let all = discover(root)?;
    let c = all.iter().find(|c| c.name == name).ok_or_else(|| format!("no component named {name}"))?;
    let lock = LockIndex::load(root);
    let solid = solid_surface::SolidIndex::load(root);
    let h = hash_in(&all, &lock, &solid, name, toolchain, &mut Vec::new(), &mut BTreeMap::new())?;
    record_with_hash(c, &h, toolchain, run)
}

/// Last recorded wall time (`cost.wall_s`) of `c`, used to schedule the slowest stale components first; `0.0` when missing or unreadable.
pub fn last_wall_s(c: &Component) -> f64 {
    let Ok(text) = std::fs::read_to_string(c.dir.join("RECEIPT.json")) else {
        return 0.0;
    };
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        return 0.0;
    };
    v["cost"]["wall_s"].as_f64().filter(|w| w.is_finite() && *w > 0.0).unwrap_or(0.0)
}

/// Checks every component in `all` against its receipt using pre-loaded `lock`, `solid`, and memoized hash cache `done`.
pub fn verify_stale_in(all: &[Component], lock: &LockIndex, solid: &solid_surface::SolidIndex, toolchain: &str, done: &mut BTreeMap<String, Hashed>) -> Vec<(String, Vec<String>)> {
    let mut receipts: Vec<Option<Result<Value, String>>> = Vec::with_capacity(all.len());
    let mut roots = Vec::new();
    for (idx, c) in all.iter().enumerate() {
        let Ok(text) = std::fs::read_to_string(c.dir.join("RECEIPT.json")) else {
            receipts.push(Some(Err(format!("{}: no receipt", c.name))));
            continue;
        };
        let Ok(r) = serde_json::from_str::<Value>(&text) else {
            receipts.push(Some(Err(format!("{}: the receipt cannot be read", c.name))));
            continue;
        };
        roots.push(idx);
        receipts.push(Some(Ok(r)));
    }
    let targets = collect_needed_targets(all, &roots, done);
    let locals = hash_locals_parallel(all, lock, solid, &targets);

    let mut stale = Vec::new();
    for (c, entry) in all.iter().zip(receipts) {
        let r = match entry {
            Some(Ok(v)) => v,
            Some(Err(msg)) => {
                stale.push((c.name.clone(), vec![msg]));
                continue;
            }
            None => continue,
        };
        let mut problems = Vec::new();
        let now = match hash_from_locals(all, &locals, lock, solid, &c.name, toolchain, &mut Vec::new(), done) {
            Ok(h) => h,
            Err(e) => {
                stale.push((c.name.clone(), vec![e]));
                continue;
            }
        };
        if r["hash"].as_str() != Some(now.hash.as_str()) {
            let before: BTreeMap<String, String> = r["inputs"]["files"].as_array().map(|a| a.iter().filter_map(|p| Some((p[0].as_str()?.to_string(), p[1].as_str()?.to_string()))).collect()).unwrap_or_default();
            let after: BTreeMap<&String, &String> = now.files.iter().map(|(p, h)| (p, h)).collect();
            let mut why = 0;
            for (p, h) in &after {
                match before.get(*p) {
                    None => problems.push(format!("{}: {p} was added", c.name)),
                    Some(b) if b != *h => problems.push(format!("{}: {p} changed", c.name)),
                    _ => continue,
                }
                why += 1;
            }
            for p in before.keys() {
                if !after.contains_key(p) {
                    problems.push(format!("{}: {p} was removed", c.name));
                    why += 1;
                }
            }
            let dep_before: BTreeMap<String, String> = r["inputs"]["dependencies"].as_array().map(|a| a.iter().filter_map(|d| Some((d["name"].as_str()?.to_string(), d["hash"].as_str()?.to_string()))).collect()).unwrap_or_default();
            let dep_now: BTreeMap<String, String> = now.deps.iter().cloned().collect();
            if dep_before != dep_now {
                let dev = dep_now.iter().any(|(n, h)| n.ends_with(" (dev)") && dep_before.get(n) != Some(h));
                problems.push(format!("{}: a {}dependency changed", c.name, if dev { "dev-" } else { "" }));
                why += 1;
            }
            if r["inputs"]["lock"].as_str().unwrap_or("") != now.lock {
                problems.push(format!("{}: the locked crates changed", c.name));
                why += 1;
            }
            if r["inputs"]["toolchain"].as_str() != Some(toolchain) {
                problems.push(format!("{}: the toolchain changed", c.name));
                why += 1;
            }
            if why == 0 {
                problems.push(format!("{}: the hash differs", c.name));
            }
        } else if r["surface_hash"].as_str() != Some(now.surface_hash.as_str()) {
            problems.push(format!("{}: the surface hash differs", c.name));
        } else if r["result"]["failed"].as_u64().unwrap_or(0) > 0 {
            problems.push(format!("{}: the recorded run has a failure", c.name));
        }
        if !problems.is_empty() {
            stale.push((c.name.clone(), problems));
        }
    }
    stale
}

/// What no longer matches the receipts: for each stale component, its name and the inputs that changed.
/// Returns `Err` only when component discovery itself fails.
pub fn verify_stale(root: &Path, toolchain: &str) -> Result<Vec<(String, Vec<String>)>, String> {
    let all = discover(root)?;
    let lock = LockIndex::load(root);
    let solid = solid_surface::SolidIndex::load(root);
    Ok(verify_stale_in(&all, &lock, &solid, toolchain, &mut BTreeMap::new()))
}

/// What no longer matches the receipts: for each component without a valid receipt, the input that changed.
pub fn verify(root: &Path, toolchain: &str) -> Vec<String> {
    match verify_stale(root, toolchain) {
        Ok(stale) => stale.into_iter().flat_map(|(_, reasons)| reasons).collect(),
        Err(e) => vec![e],
    }
}

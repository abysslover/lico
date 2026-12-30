//! `cargo xtask stage [--release] [WORD...]`: builds the program and runs the tests with the real program (`tests/stage`) whose names hold one of the words, or all of them. `--release` runs them
//! against the program as it is released, in which a panic ends the process and nothing catches it; it is due before a merge or a release, beside `cargo xtask accept`.
//! A warning of the build is a failure, and so is a process, a folder or a display that is left behind, a test over its time and a run over its memory (`tests/budget.toml`).

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::keep::{self, Ended};
use crate::{runner, toml};

/// One executable stands for every role: the name it is started under says which.
const ROLES: [&str; 3] = ["lico-host", "lico-cred", "lico-candidate-a2"];

/// The arguments that link with the `lld` of the toolchain, as every other build of this folder does, so that no build throws away what another one made.
fn linker(rustc_says: &str, sysroot: &str, given: &str) -> String {
    let host = rustc_says.lines().find_map(|l| l.strip_prefix("host: ")).unwrap_or_default();
    let place = Path::new(sysroot).join("lib/rustlib").join(host).join("bin/gcc-ld");
    if host.is_empty() || given.contains("-fuse-ld=lld") || !place.join("ld.lld").is_file() {
        return given.to_string();
    }
    format!("{given} -C link-arg=-B{} -C link-arg=-fuse-ld=lld", place.display()).trim().to_string()
}

fn said_by(program: &str, args: &[&str]) -> String {
    Command::new(program).args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

/// The warnings of a build, without the lines that only count them.
fn warnings(said: &str) -> Vec<&str> {
    said.lines().filter(|l| l.starts_with("warning:") && !(l.contains("generated") && l.contains("warning"))).collect()
}

fn link_roles(folder: &Path) -> Result<(), String> {
    for role in ROLES {
        let link = folder.join(role);
        if std::fs::read_link(&link).is_ok_and(|to| to == Path::new("lico")) {
            continue;
        }
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink("lico", &link).map_err(|e| format!("{}: {e}", link.display()))?;
    }
    Ok(())
}

/// Where a run of tests builds and what it builds with.
pub struct Bench {
    pub root: PathBuf,
    build: PathBuf,
    target: PathBuf,
    flags: String,
    pub budget: Budget,
    /// `gate`, or `release` for the program as it goes out.
    profile: &'static str,
    /// The load of the machine before the run, for the time of all tests says nothing beside other work.
    load: f64,
    /// One run at a time writes the logs of this tree and the programs of this build folder.
    _alone: [std::fs::File; 2],
}

/// Waits until no other run holds `file`.
fn alone(file: &Path) -> Result<std::fs::File, String> {
    use std::io::{Seek, Write};
    let told = |e: std::io::Error| format!("{}: {e}", file.display());
    let mut held = std::fs::File::options().create(true).truncate(false).read(true).write(true).open(file).map_err(told)?;
    if held.try_lock().is_err() {
        eprintln!("another run holds {} (the process {}); this one waits for it", file.display(), std::fs::read_to_string(file).unwrap_or_default().trim());
        held.lock().map_err(told)?;
    }
    held.set_len(0).and_then(|_| held.rewind()).and_then(|_| writeln!(held, "{}", std::process::id())).map_err(told)?;
    Ok(held)
}

/// The load of the last minute, and how many processors there are for it.
fn load() -> (f64, f64) {
    let said = std::fs::read_to_string("/proc/loadavg").unwrap_or_default();
    (said.split(' ').next().and_then(|l| l.parse().ok()).unwrap_or(0.0), std::thread::available_parallelism().map_or(1.0, |n| n.get() as f64))
}

/// What a job wrote. A byte in it that is no text hides nothing of the rest.
fn read(log: &Path) -> Result<String, String> {
    std::fs::read(log).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).map_err(|e| format!("{}: {e}", log.display()))
}

/// A compiled test executable emitted by `cargo test --no-run`.
#[derive(Clone, Debug)]
pub struct TestBin {
    pub package: String,
    pub target: String,
    pub manifest_dir: PathBuf,
    pub executable: PathBuf,
}

/// Compiled test binaries and any build-time budget violations from `Bench::build_tests`.
#[derive(Clone, Debug, Default)]
pub struct BuiltTests {
    pub bins: BTreeMap<String, Vec<TestBin>>,
    pub broken: Vec<String>,
}

fn norm_manifest(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Maps each workspace member's canonical `Cargo.toml` path to its package name.
fn package_manifests(root: &Path) -> BTreeMap<PathBuf, String> {
    let mut out = BTreeMap::new();
    let Ok(text) = std::fs::read_to_string(root.join("Cargo.toml")) else { return out };
    let Ok(ws) = toml::parse(&text) else { return out };
    let mut member_dirs = Vec::new();
    for entry in ws["workspace"]["members"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        if let Some(prefix) = entry.strip_suffix("/*") {
            if let Ok(rd) = std::fs::read_dir(root.join(prefix)) {
                member_dirs.extend(rd.flatten().map(|e| e.path()).filter(|p| p.join("Cargo.toml").is_file()));
            }
        } else {
            member_dirs.push(root.join(entry));
        }
    }
    for dir in member_dirs {
        let manifest = dir.join("Cargo.toml");
        let Ok(t) = std::fs::read_to_string(&manifest) else { continue };
        let Ok(v) = toml::parse(&t) else { continue };
        if let Some(name) = v["package"]["name"].as_str() {
            out.insert(norm_manifest(&manifest), name.to_string());
        }
    }
    out
}

/// Parses `cargo test --no-run --message-format=json-render-diagnostics` output into per-package `TestBin`s.
fn parse_test_bins(made: &str, by_manifest: &BTreeMap<PathBuf, String>, fallback_package: Option<&str>) -> BTreeMap<String, Vec<TestBin>> {
    let mut out: BTreeMap<String, Vec<TestBin>> = BTreeMap::new();
    for line in made.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        if v["profile"]["test"] != true {
            continue;
        }
        let Some(exe) = v["executable"].as_str() else { continue };
        let manifest = PathBuf::from(v["manifest_path"].as_str().unwrap_or_default());
        let package = by_manifest
            .get(&norm_manifest(&manifest))
            .cloned()
            .or_else(|| fallback_package.map(str::to_string));
        let Some(package) = package else { continue };
        let target = v["target"]["name"].as_str().unwrap_or_default().to_string();
        let manifest_dir = manifest.parent().unwrap_or(Path::new(".")).to_path_buf();
        out.entry(package.clone()).or_default().push(TestBin {
            package,
            target,
            manifest_dir,
            executable: PathBuf::from(exe),
        });
    }
    out
}

/// Queries a Rust libtest binary with `--list [words...]` to count matching tests.
/// Returns `None` if `--list` fails or has an unexpected format (in which case the caller still runs it).
fn matching_test_count(bin: &TestBin, words: &[String]) -> Option<u64> {
    let out = Command::new(&bin.executable).arg("--list").args(words).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let summary = text.lines().rev().find(|l| l.contains(" test"))?;
    summary.split_whitespace().next()?.parse::<u64>().ok()
}

/// Maps known `lico-stage` domain filter words to the split `[[test]]` target(s) in `tests/stage/Cargo.toml`.
/// Returns `None` if the split targets are not declared or any word cannot be narrowed to known domains.
pub fn stage_targets_for_words_in(root: &Path, words: &[String]) -> Option<Vec<String>> {
    if words.is_empty() {
        return None;
    }
    let text = std::fs::read_to_string(root.join("tests/stage/Cargo.toml")).ok()?;
    let manifest = toml::parse(&text).ok()?;
    let declared: BTreeSet<&str> = manifest["test"].as_array()?.iter().filter_map(|t| t["name"].as_str()).collect();
    if !["stage_fast", "stage_talks", "stage_window"].iter().all(|name| declared.contains(name)) {
        return None;
    }
    const FAST_DOMAINS: [&str; 9] = ["accounts", "agy", "cli", "far", "host", "isolation", "teardown", "tools", "tree"];
    let mut chosen = BTreeSet::new();
    for word in words {
        if word == "talks" || word.starts_with("talks::") {
            chosen.insert("stage_talks".to_string());
        } else if word == "window" || word.starts_with("window::") {
            chosen.insert("stage_window".to_string());
        } else if FAST_DOMAINS.iter().any(|d| word == d || word.starts_with(&format!("{d}::"))) {
            chosen.insert("stage_fast".to_string());
        } else {
            return None;
        }
    }
    (!chosen.is_empty()).then(|| chosen.into_iter().collect())
}

impl Bench {
    pub fn new(root: &Path, release: bool) -> Result<Bench, String> {
        let root = root.canonicalize().map_err(|e| format!("{}: {e}", root.display()))?;
        let build = runner::resolve_build_root(&root);
        let flags = linker(&said_by("rustc", &["-vV"]), &said_by("rustc", &["--print", "sysroot"]), &std::env::var("RUSTFLAGS").unwrap_or_default());
        let budget = Budget::read(&root)?;
        std::fs::create_dir_all(root.join("private/gate")).map_err(|e| format!("private/gate: {e}"))?;
        let target = build.join("host_hostd");
        std::fs::create_dir_all(&target).map_err(|e| format!("{}: {e}", target.display()))?;
        if turns(&target) {
            eprintln!("warning: build folder {} lies on a rotational disk (slow); set LICO_BUILD_ROOT or build_root in private/gate.toml to an SSD/NVMe path", build.display());
        }
        let _alone = [alone(&root.join("private/gate/running"))?, alone(&target.join("running"))?];
        let _ = std::fs::remove_file(root.join("private/gate/summary.json")); // of the run before
        Ok(Bench { target, root, build, flags, budget, profile: if release { "release" } else { "gate" }, load: load().0, _alone })
    }

    fn log(&self, name: &str) -> PathBuf {
        self.root.join("private/gate").join(format!("{name}.log"))
    }

    pub fn program(&self) -> PathBuf {
        self.target.join(self.profile).join("lico")
    }

    /// What cargo says it made, and what the build broke although it passed.
    fn cargo(&self, name: &str, profile: &str, args: &[&str]) -> Result<(String, Vec<String>), String> {
        let mut cargo = Command::new("cargo");
        cargo.args(args).args(["--profile", profile, "--locked", "--offline", "--message-format=json-render-diagnostics", "--target-dir"]).arg(&self.target);
        cargo.current_dir(&self.root).env("RUSTFLAGS", &self.flags);
        if std::env::var_os("CARGO_BUILD_JOBS").is_none() {
            cargo.env("CARGO_BUILD_JOBS", self.budget.build_jobs.to_string());
        }
        let (folder, log) = (self.folder()?, self.log(name));
        let ended = keep::run(&own_program(), &cargo, Duration::from_secs(3600), folder.path(), &log)?;
        let said = read(&log)?;
        let (made, words): (Vec<&str>, Vec<&str>) = said.lines().partition(|line| line.starts_with('{'));
        if !ended.passed() {
            return Err(format!("cargo {} failed:\n{}", args.join(" "), words[words.len().saturating_sub(60)..].join("\n")));
        }
        let warned = words.join("\n");
        let warned = warnings(&warned);
        if !warned.is_empty() {
            return Err(format!("cargo {} printed {} warning(s) and none is allowed:\n{}", args.join(" "), warned.len(), warned.join("\n")));
        }
        if ended.peak_mib > self.budget.build_mib {
            return Ok((made.join("\n"), vec![format!("the build held {} MiB, over its bound of {} MiB ({})", ended.peak_mib, self.budget.build_mib, held(&ended))]));
        }
        Ok((made.join("\n"), Vec::new()))
    }

    fn folder(&self) -> Result<runner::JobTmpDir, String> {
        runner::JobTmpDir::create(&runner::resolve_job_tmp(&self.root))
    }

    /// Builds the program that the tests start.
    pub fn build_program(&self) -> Result<Ran, String> {
        let (_, broken) = self.cargo("build", self.profile, &["build", "-p", "lico", "-p", "lico-host", "-p", "lico-fake-engine", "--bins"])?;
        link_roles(&self.target.join(self.profile))?;
        self.is_of_this_commit()?;
        Ok(Ran { broken, ..Ran::default() })
    }

    /// The program the tests start is the one of this tree: it says the commit it was built from.
    fn is_of_this_commit(&self) -> Result<(), String> {
        let Some(head) = git(&self.root, &["rev-parse", "--short=7", "HEAD"]) else { return Ok(()) }; // an exported tree has no commit
        let said = said_by(&self.program().to_string_lossy(), &["--version"]);
        let commit = said.split_once("(commit ").and_then(|(_, rest)| rest.split([',', ')']).next()).unwrap_or_default();
        if commit.strip_suffix("-dirty").unwrap_or(commit) == head.trim() {
            return Ok(());
        }
        Err(format!("{} is not the program of this tree, whose commit is {}: it says {said:?}", self.program().display(), head.trim()))
    }

    pub fn stage_targets_for_words(&self, words: &[String]) -> Option<Vec<String>> {
        stage_targets_for_words_in(&self.root, words)
    }

    /// Builds the test binaries of `packages` in one batched `cargo test --no-run` invocation (or splits out named `lico-stage` targets when `stage_targets` narrows the stage build).
    pub fn build_tests(&self, packages: &[String], stage_targets: Option<&[String]>) -> Result<BuiltTests, String> {
        if packages.is_empty() {
            return Ok(BuiltTests::default());
        }
        let by_manifest = package_manifests(&self.root);
        let mut all_bins: BTreeMap<String, Vec<TestBin>> = BTreeMap::new();
        let mut all_broken = Vec::new();
        let has_stage = packages.iter().any(|p| p == crate::gate::STAGE);
        let narrowed_stage = stage_targets.filter(|t| !t.is_empty() && has_stage);

        if let Some(targets) = narrowed_stage {
            let non_stage: Vec<&String> = packages.iter().filter(|p| p.as_str() != crate::gate::STAGE).collect();
            if !non_stage.is_empty() {
                let mut args: Vec<String> = vec!["test".to_string()];
                for p in &non_stage {
                    args.push("-p".to_string());
                    args.push((*p).clone());
                }
                args.extend(["--tests".to_string(), "--no-run".to_string()]);
                let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                let (made, broken) = self.cargo("build_tests", "gate", &refs)?;
                all_broken.extend(broken);
                for (pkg, bins) in parse_test_bins(&made, &by_manifest, None) {
                    all_bins.entry(pkg).or_default().extend(bins);
                }
            }
            let mut stage_args: Vec<String> = vec!["test".to_string(), "-p".to_string(), crate::gate::STAGE.to_string()];
            for t in targets {
                stage_args.push("--test".to_string());
                stage_args.push(t.clone());
            }
            stage_args.push("--no-run".to_string());
            let refs: Vec<&str> = stage_args.iter().map(String::as_str).collect();
            let (made, broken) = self.cargo("build_lico-stage", "gate", &refs)?;
            all_broken.extend(broken);
            for (pkg, bins) in parse_test_bins(&made, &by_manifest, Some(crate::gate::STAGE)) {
                all_bins.entry(pkg).or_default().extend(bins);
            }
        } else {
            let mut args: Vec<String> = vec!["test".to_string()];
            for p in packages {
                args.push("-p".to_string());
                args.push(p.clone());
            }
            args.extend(["--tests".to_string(), "--no-run".to_string()]);
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            let log_name = if packages.len() == 1 { format!("build_{}", packages[0]) } else { "build_tests".to_string() };
            let fallback = (packages.len() == 1).then_some(packages[0].as_str());
            let (made, broken) = self.cargo(&log_name, "gate", &refs)?;
            all_broken.extend(broken);
            all_bins = parse_test_bins(&made, &by_manifest, fallback);
        }
        Ok(BuiltTests { bins: all_bins, broken: all_broken })
    }

    /// Runs already-compiled test binaries for `package`, skipping zero-test or zero-matching executables and applying per-target thread and job limits.
    pub fn run_package_tests(&self, package: &str, bins: &[TestBin], words: &[String], broken: Vec<String>) -> Result<Ran, String> {
        let mut all = Ran { name: package.to_string(), broken, ..Ran::default() };
        let runnable: Vec<&TestBin> = bins.iter().filter(|bin| matching_test_count(bin, words) != Some(0)).collect();
        let mut target_counts: BTreeMap<&str, usize> = BTreeMap::new();
        for bin in &runnable {
            *target_counts.entry(bin.target.as_str()).or_default() += 1;
        }
        for (n, bin) in runnable.iter().enumerate() {
            let at = &bin.manifest_dir;
            let mut test = Command::new(&bin.executable);
            // the time of each test: the option is held back for the nightly toolchain, and the variable opens it for this one program
            test.args(["-Z", "unstable-options", "--report-time"]).args(words).env("RUSTC_BOOTSTRAP", "1").current_dir(at);
            if let Some(threads) = self.budget.threads_for(package, &bin.target) {
                test.args(["--test-threads", &threads.to_string()]);
            }
            test.env("CARGO_MANIFEST_DIR", at).env("CARGO_PKG_NAME", package).env("LICO_BUILD_ROOT", &self.build).env("LICO_BUILD_PROFILE", self.profile).env("LICO_BIN", self.program());
            let folder = self.folder()?;
            let kept = folder.path().join("s");
            if kept.as_os_str().len() > runner::LONGEST {
                return Err(format!("{} is too long for the path of a socket: name a shorter folder as job_tmp in private/gate.toml", folder.path().display()));
            }
            test.env("LICO_STAGE_FOLDERS", &kept);
            home_of_its_own(&self.root, &mut test, &folder.path().join("h"))?;
            let log_name = if runnable.len() == 1 {
                package.to_string()
            } else if !bin.target.is_empty() && target_counts.get(bin.target.as_str()).copied().unwrap_or(0) == 1 {
                format!("{package}_{}", bin.target)
            } else {
                format!("{package}_{n}")
            };
            let log = self.log(&log_name);
            let limit = self.budget.job_limit_for(package, &bin.target);
            let mut ended = keep::run(&own_program(), &test, Duration::from_secs(limit), folder.path(), &log)?;
            ended.left.extend(left_in(&kept));
            ended.left.extend(still_there(folder));
            all.add(judge(&ended, &read(&log)?, &self.budget, limit));
        }
        if all.passed + all.tests_failed == 0 {
            all.failed.push(format!("{package}: no test ran, and a run without one proves nothing"));
        }
        Ok(all)
    }

    /// Builds the tests of a package and runs each of its non-empty test programs as a job of its own, held to the budget.
    pub fn tests(&self, package: &str, words: &[String]) -> Result<Ran, String> {
        let stage_targets = (package == crate::gate::STAGE).then(|| self.stage_targets_for_words(words)).flatten();
        let built = self.build_tests(&[package.to_string()], stage_targets.as_deref())?;
        let bins = built.bins.get(package).map(Vec::as_slice).unwrap_or(&[]);
        self.run_package_tests(package, bins, words, built.broken)
    }
}

/// Tests are not to read what the person keeps: a list of accounts counted all their conversations, which took 20 seconds. The tests that start cargo still find it.
pub(crate) fn home_of_its_own(root: &Path, test: &mut Command, home: &Path) -> Result<(), String> {
    std::fs::create_dir(home).map_err(|e| format!("{}: {e}", home.display()))?;
    let theirs = std::env::var_os("HOME").map(PathBuf::from);
    let private_cargo = root.join("private").join("cargo-home");
    if private_cargo.exists() {
        test.env("CARGO_HOME", private_cargo);
    } else if let (None, Some(theirs)) = (std::env::var_os("CARGO_HOME"), &theirs) {
        test.env("CARGO_HOME", theirs.join(".cargo"));
    }
    if let (None, Some(theirs)) = (std::env::var_os("RUSTUP_HOME"), &theirs) {
        test.env("RUSTUP_HOME", theirs.join(".rustup"));
    }
    for name in ["XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME", "CLAUDE_CONFIG_DIR", "CODEX_HOME"] {
        test.env_remove(name);
    }
    test.env("HOME", home);
    Ok(())
}

/// This program by its open file: it is found also after it was built anew.
fn own_program() -> PathBuf {
    PathBuf::from("/proc/self/exe")
}

/// What git tells its hooks about itself.
pub const OF_A_HOOK: [&str; 4] = ["GIT_INDEX_FILE", "GIT_DIR", "GIT_WORK_TREE", "GIT_PREFIX"];

/// What git says in this tree; none where there is no repository. In a hook git names its own index in the environment, which is not for us.
pub fn git(root: &Path, args: &[&str]) -> Option<String> {
    let mut git = Command::new("git");
    git.arg("-C").arg(root).args(args);
    for of_a_hook in OF_A_HOOK {
        git.env_remove(of_a_hook);
    }
    git.output().ok().filter(|done| done.status.success()).map(|done| String::from_utf8_lossy(&done.stdout).into_owned())
}

/// The folders of tests that are still there after a run (`short_base` of the stage).
fn left_in(kept: &Path) -> Vec<String> {
    let within = |at: &Path| std::fs::read_dir(at).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    within(kept).iter().flat_map(|kind| within(kind)).map(|at| format!("the folder {}", at.strip_prefix(kept).unwrap_or(&at).display())).collect()
}

/// Takes the folder of a job away, with what is still mounted in it, and says so when it stays.
fn still_there(folder: runner::JobTmpDir) -> Option<String> {
    let at = folder.path().to_path_buf();
    let mounts = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    for mount in mounts.lines().filter_map(|line| line.split(' ').nth(4)).filter(|mount| Path::new(mount).starts_with(&at)) {
        let _ = Command::new("fusermount3").args(["-u", "-z", "--", mount]).status();
    }
    drop(folder);
    at.exists().then(|| format!("the folder of the job, which could not be removed: {}", at.display()))
}

/// Whether the folders of the jobs lie on a disk that turns, on which the same tests take many times as long.
fn turns(folder: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(folder) else { return false };
    let device = std::os::unix::fs::MetadataExt::dev(&meta);
    let (major, minor) = ((device >> 8) & 0xfff, (device & 0xff) | ((device >> 12) & 0xfff00));
    let Ok(at) = std::fs::canonicalize(format!("/sys/dev/block/{major}:{minor}")) else { return false };
    // a part of a disk has no queue of its own
    ["queue/rotational", "../queue/rotational"].iter().any(|of| std::fs::read_to_string(at.join(of)).is_ok_and(|said| said.trim() == "1"))
}

/// `tests/budget.toml`: the time and the memory that tests may take.
#[derive(Clone, Debug)]
pub struct Budget {
    test_s: f64,
    all_s: f64,
    job_s: u64,
    /// The packages whose test program may take another time than `job_s`.
    jobs: BTreeMap<String, u64>,
    mib: f64,
    build_mib: f64,
    build_jobs: u64,
    threads: BTreeMap<String, u64>,
    allowed: Vec<(String, f64)>,
}

impl Budget {
    pub fn read(root: &Path) -> Result<Budget, String> {
        let text = std::fs::read_to_string(root.join("tests/budget.toml")).map_err(|e| format!("tests/budget.toml: {e}"))?;
        Budget::parse(&text).map_err(|e| format!("tests/budget.toml: {e}"))
    }

    pub fn parse(text: &str) -> Result<Budget, String> {
        let v = crate::toml::parse(text)?;
        let number = |name: &str| v[name].as_u64().filter(|n| *n > 0).ok_or_else(|| format!("{name} must be a number over 0"));
        let mut allowed = Vec::new();
        for entry in v["allow"].as_array().into_iter().flatten() {
            let (Some(test), Some(seconds), Some(_)) = (entry["test"].as_str(), entry["seconds"].as_u64(), entry["reason"].as_str().filter(|r| !r.trim().is_empty())) else {
                return Err("an entry of allow needs its test, its seconds and its reason".to_string());
            };
            allowed.push((test.to_string(), seconds as f64));
        }
        let table = |name: &str| v[name].as_object().into_iter().flatten().filter_map(|(name, n)| Some((name.clone(), n.as_u64()?))).collect();
        Ok(Budget {
            test_s: number("default_s")? as f64,
            all_s: number("cold_run_s")? as f64,
            job_s: number("job_s")?,
            jobs: table("jobs"),
            mib: number("peak_rss_mib")? as f64,
            build_mib: number("build_peak_rss_mib")? as f64,
            build_jobs: number("build_jobs")?,
            threads: table("threads"),
            allowed,
        })
    }

    /// Thread cap for a test binary: checks `package::target`, then `target`, then `package`.
    pub fn threads_for(&self, package: &str, target: &str) -> Option<u64> {
        if !target.is_empty() {
            if let Some(&n) = self.threads.get(&format!("{package}::{target}")).or_else(|| self.threads.get(target)) {
                return Some(n);
            }
        }
        self.threads.get(package).copied()
    }

    /// Wall-time job limit for a test binary: checks `package::target`, then `target`, then `package`, else `job_s`.
    pub fn job_limit_for(&self, package: &str, target: &str) -> u64 {
        if !target.is_empty() {
            if let Some(&n) = self.jobs.get(&format!("{package}::{target}")).or_else(|| self.jobs.get(target)) {
                return n;
            }
        }
        self.jobs.get(package).copied().unwrap_or(self.job_s)
    }

    /// What a test may take: the longest entry that its name begins with, else what every test may.
    fn of(&self, test: &str) -> f64 {
        self.allowed.iter().filter(|(name, _)| test.starts_with(name)).max_by_key(|(name, _)| name.len()).map_or(self.test_s, |(_, seconds)| *seconds)
    }
}

/// What came of the tests of a package.
#[derive(Clone, Debug, Default)]
pub struct Ran {
    pub name: String,
    pub passed: u64,
    pub tests_failed: u64,
    /// The tests that say `#[ignore]`.
    pub ignored: u64,
    pub wall_s: f64,
    pub peak_mib: f64,
    pub held: String,
    /// The tests with their seconds.
    pub times: Vec<(String, f64)>,
    /// Why the run is red.
    pub failed: Vec<String>,
    /// What it broke although its tests passed.
    pub broken: Vec<String>,
}

impl Ran {
    fn add(&mut self, mut one: Ran) {
        self.passed += one.passed;
        self.tests_failed += one.tests_failed;
        self.ignored += one.ignored;
        self.wall_s += one.wall_s;
        if one.peak_mib > self.peak_mib {
            (self.peak_mib, self.held) = (one.peak_mib, one.held);
        }
        self.times.append(&mut one.times);
        self.failed.extend(one.failed.into_iter().map(|why| format!("{}: {why}", self.name)));
        self.broken.extend(one.broken.into_iter().map(|why| format!("{}: {why}", self.name)));
    }

    pub fn line(&self) -> String {
        format!("{}: {} passed, {} failed, {} not run (ignored); {:.1} s, peak {:.0} MiB ({})", self.name, self.passed, self.tests_failed, self.ignored, self.wall_s, self.peak_mib, self.held)
    }
}

fn held(ended: &Ended) -> String {
    ended.held.iter().map(|(name, mib)| format!("{name} {mib:.0}")).collect::<Vec<_>>().join(", ")
}

/// `test NAME ... ok <1.234s>` as (`NAME`, 1.234).
fn timed(line: &str) -> Option<(String, f64)> {
    let (name, rest) = line.strip_prefix("test ")?.rsplit_once(" ... ")?;
    let seconds = rest.rsplit_once('<')?.1.strip_suffix("s>")?.parse().ok()?;
    Some((name.trim_end_matches(" - should panic").to_string(), seconds))
}

/// What a run of a test program says, held to the budget.
pub fn judge(ended: &Ended, said: &str, budget: &Budget, limit: u64) -> Ran {
    let sum = |word: &str| said.lines().filter(|l| l.starts_with("test result:")).flat_map(|l| l.split(['.', ';'])).filter_map(|part| part.trim().strip_suffix(word)?.trim().parse::<u64>().ok()).sum::<u64>();
    let mut ran = Ran { passed: sum("passed"), tests_failed: sum("failed"), ignored: sum("ignored"), wall_s: ended.wall_s, peak_mib: ended.peak_mib, held: held(ended), times: said.lines().filter_map(timed).collect(), ..Ran::default() };
    if ended.stopped {
        ran.failed.push(format!("it did not end within {} s and was stopped with all it had started", limit));
    } else if !ended.passed() {
        let plain: Vec<String> = said.lines().map(|l| if timed(l).is_some() { l.rsplit_once(" <").map_or(l, |(line, _)| line).to_string() } else { l.to_string() }).collect();
        let named = runner::failures_of(&plain.join("\n"));
        let last = || plain[plain.len().saturating_sub(20)..].join("\n");
        ran.failed.push(format!("its tests are red (exit {:?}):\n{}", ended.code, if named.is_empty() { last() } else { named }));
    } else {
        // a test program that ends in the middle of its tests, as when one of them calls `exit(0)`, looks green from outside
        let begun: u64 = said.lines().filter_map(|l| l.strip_prefix("running ")?.split_once(" test")?.0.parse::<u64>().ok()).sum();
        let told = ran.passed + ran.tests_failed + ran.ignored;
        if begun != told || !said.lines().any(|l| l.starts_with("test result: ok.")) {
            ran.failed.push(format!("it ended before its tests did: it began {begun} and told of {told}"));
        }
    }
    let over = ran.times.iter().filter(|(test, seconds)| *seconds > budget.of(test));
    ran.broken.extend(over.map(|(test, seconds)| format!("{test} took {seconds:.1} s, over its budget of {} s", budget.of(test))));
    if ended.peak_mib > budget.mib {
        ran.broken.push(format!("the tests held {:.0} MiB, over the bound of {:.0} MiB ({})", ended.peak_mib, budget.mib, ran.held));
    }
    ran.broken.extend(ended.left.iter().map(|what| format!("left behind: {what}")));
    ran
}

fn times_over(all: &[Ran]) -> bool {
    all.iter().flat_map(|ran| &ran.broken).any(|why| why.contains(" over its budget of "))
}

/// Everything a run found, said to the person and kept in `private/gate/summary.json`: how long, how much memory, what was slow, what was wrong. The load of the machine is in it, for the same
/// tests take twice as long beside other work.
pub fn tell(bench: &Bench, all: &[Ran], whole: bool) -> Result<(), Refused> {
    tell_with_wall(bench, all, whole, None)
}

/// Like `tell`, using `elapsed_wall_s` as the test-phase wall time when parallel jobs ran.
pub fn tell_with_wall(bench: &Bench, all: &[Ran], whole: bool, elapsed_wall_s: Option<f64>) -> Result<(), Refused> {
    let mut refused = Refused { failed: all.iter().flat_map(|ran| ran.failed.clone()).collect(), broken: all.iter().flat_map(|ran| ran.broken.clone()).collect() };
    let wall: f64 = elapsed_wall_s.unwrap_or_else(|| all.iter().map(|ran| ran.wall_s).sum());
    let folders = runner::resolve_job_tmp(&bench.root);
    let slow = if turns(&folders) { format!("; the folders of the jobs lie on a disk that turns ({}): name another one as job_tmp in private/gate.toml", folders.display()) } else { String::new() };
    if whole && wall > bench.budget.all_s {
        let why = format!("the tests took {wall:.0} s, over the limit of {} s for all of them{slow}", bench.budget.all_s);
        let (_, processors) = load();
        if bench.load > processors / 2.0 {
            println!("{why}; the machine had other work (load {:.0} on {processors:.0} processors), so this is no fault", bench.load);
        } else {
            refused.broken.push(why);
        }
    } else if !slow.is_empty() && times_over(all) {
        println!("tests were over their time{slow}");
    }
    let mut times: Vec<&(String, f64)> = all.iter().flat_map(|ran| &ran.times).collect();
    times.sort_by(|a, b| b.1.total_cmp(&a.1));
    for ran in all.iter().filter(|ran| !ran.name.is_empty()) {
        println!("{}", ran.line());
        // the hook of a commit reads this line
        println!("test result: {}. {} passed; {} failed; finished in {:.2}s", if ran.failed.is_empty() { "ok" } else { "FAILED" }, ran.passed, ran.tests_failed, ran.wall_s);
    }
    println!("the longest: {}", times.iter().take(3).map(|(name, seconds)| format!("{name} {seconds:.1} s")).collect::<Vec<_>>().join(", "));
    let jobs: Vec<Value> = all.iter().filter(|r| !r.name.is_empty()).map(|r| json!({"name": r.name, "passed": r.passed, "failed": r.tests_failed, "ignored": r.ignored, "wall_s": r.wall_s, "peak_mib": r.peak_mib, "held": r.held})).collect();
    let slowest: Vec<Value> = times.iter().take(10).map(|(name, seconds)| json!([name, seconds])).collect();
    let summary = json!({"wall_s": wall, "load": [bench.load, load().0], "jobs": jobs, "slowest": slowest, "failed": refused.failed, "broken": refused.broken, "exit": if refused.failed.is_empty() && refused.broken.is_empty() { 0 } else { refused.code() }});
    let _ = std::fs::write(bench.root.join("private/gate/summary.json"), serde_json::to_string_pretty(&summary).unwrap_or_default() + "\n");
    if refused.failed.is_empty() && refused.broken.is_empty() { Ok(()) } else { Err(refused) }
}

/// Why a run is refused: red, or green and over a bound.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Refused {
    pub failed: Vec<String>,
    pub broken: Vec<String>,
}

impl Refused {
    /// 1: something failed. 3: everything passed and a bound was broken.
    pub fn code(&self) -> u8 {
        if self.failed.is_empty() { 3 } else { 1 }
    }
}

impl From<String> for Refused {
    fn from(why: String) -> Refused {
        Refused { failed: vec![why], broken: Vec::new() }
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let lines: Vec<String> = self.failed.iter().cloned().chain(self.broken.iter().map(|why| format!("GUARD: {why}"))).collect();
        f.write_str(&lines.join("\n"))
    }
}

pub fn run(root: &Path, words: &[String], release: bool) -> Result<(), Refused> {
    let bench = Bench::new(root, release)?;
    let built = bench.build_program()?;
    let ran = bench.tests("lico-stage", words)?;
    tell(&bench, &[built, ran], words.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budget_resolves_per_target_threads_and_job_limits_with_package_fallback() {
        let budget = Budget::parse(
            "default_s = 15\ncold_run_s = 180\npeak_rss_mib = 4096\nbuild_peak_rss_mib = 3072\njob_s = 300\nbuild_jobs = 4\n[jobs]\nlico-stage = 900\nstage_window = 450\n[threads]\nlico-stage = 16\nstage_fast = 16\nstage_talks = 12\nstage_window = 8\n",
        )
        .unwrap();
        assert_eq!(budget.threads_for("lico-stage", "stage_window"), Some(8));
        assert_eq!(budget.threads_for("lico-stage", "stage_talks"), Some(12));
        assert_eq!(budget.threads_for("lico-stage", "stage_fast"), Some(16));
        assert_eq!(budget.threads_for("lico-stage", "other"), Some(16));
        assert_eq!(budget.threads_for("lico-other", "other"), None);
        assert_eq!(budget.job_limit_for("lico-stage", "stage_window"), 450);
        assert_eq!(budget.job_limit_for("lico-stage", "stage_fast"), 900);
        assert_eq!(budget.job_limit_for("lico-other", "other"), 300);
    }

    #[test]
    fn a_warning_is_seen_and_the_line_that_counts_them_is_not_one() {
        let said = "   Compiling a\nwarning: unused variable: `x`\n  --> a.rs:1\nwarning: `a` (lib) generated 1 warning\n";
        assert_eq!(warnings(said), ["warning: unused variable: `x`"]);
        assert!(warnings("    Finished `gate` profile\n").is_empty());
    }

    #[test]
    fn the_linker_is_named_only_where_it_is_and_only_once() {
        let folder = runner::JobTmpDir::create(&std::env::temp_dir()).unwrap();
        let place = folder.path().join("lib/rustlib/x/bin/gcc-ld");
        std::fs::create_dir_all(&place).unwrap();
        let (says, root) = ("rustc 1\nhost: x\n", folder.path().to_str().unwrap());
        assert_eq!(linker(says, root, "-g"), "-g", "no lld in the toolchain");
        std::fs::write(place.join("ld.lld"), "").unwrap();
        let named = linker(says, root, "");
        assert_eq!(named, format!("-C link-arg=-B{} -C link-arg=-fuse-ld=lld", place.display()));
        assert_eq!(linker(says, root, &named), named);
        assert_eq!(linker("", root, ""), "");
    }

    #[test]
    fn home_of_its_own_prefers_private_cargo_home_over_env_and_home() {
        let folder = runner::JobTmpDir::create(&std::env::temp_dir()).unwrap();
        let home = folder.path().join("h");
        let private_cargo = folder.path().join("private/cargo-home");
        std::fs::create_dir_all(&private_cargo).unwrap();
        let mut cmd = Command::new("true");
        home_of_its_own(folder.path(), &mut cmd, &home).unwrap();
        let envs: BTreeMap<_, _> = cmd.get_envs().filter_map(|(k, v)| Some((k.to_str()?.to_string(), v?.to_str()?.to_string()))).collect();
        assert_eq!(envs.get("CARGO_HOME").map(String::as_str), private_cargo.to_str());
        assert_eq!(envs.get("HOME").map(String::as_str), home.to_str());
    }
}

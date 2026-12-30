//! `cargo xtask gate`: everything that must hold for a commit. The checks that read come first and are all made, so one run names all that is wrong; then the program and all test binaries are
//! built in a batch, the unit/tool test packages run in parallel, and last the stage (`crate::stage`) runs against the program. The components are not run: a receipt says that their tests passed on these very bytes.
//!
//! `--staged` is the commit's own form: what is tested is what lies in the folder, so that must be what the commit takes.
//! `--changed [BASE]` is the fast local loop: maps files changed since `BASE` (default `HEAD`) plus untracked files to affected packages and coarse `lico-stage` domains, falling back to the full suite on shared/unmapped files.

use crate::stage::{self, Bench, Ran, Refused, OF_A_HOOK};
use crate::{components, files, toml};
use serde_json::Value;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

pub const STAGE: &str = "lico-stage";

/// What `cargo xtask gate --changed` decides to build and run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GatePlan {
    /// Packages to test (subset of workspace test packages, preserving order, stage last).
    pub packages: Vec<String>,
    /// Domain filter words passed to `lico-stage` (empty means all stage tests).
    pub stage_words: Vec<String>,
    /// Whether `build_program()` must compile the `lico` binary first.
    pub need_program: bool,
    /// True when a shared/root manifest or unmapped file triggered a full-suite fallback.
    pub full_fallback: bool,
}

/// Maps changed repo-relative paths to the minimal safe set of gate packages and `lico-stage` domain filters.
pub fn plan_changed(all_packages: &[String], changed: &[String]) -> GatePlan {
    let full = || GatePlan {
        packages: all_packages.to_vec(),
        stage_words: Vec::new(),
        need_program: true,
        full_fallback: true,
    };
    if changed.is_empty() {
        return GatePlan { packages: Vec::new(), stage_words: Vec::new(), need_program: false, full_fallback: false };
    }
    let mut need_pkgs: BTreeSet<&str> = BTreeSet::new();
    let mut stage_domains: BTreeSet<&str> = BTreeSet::new();
    let mut all_stage = false;
    let mut need_program = false;

    for raw in changed {
        let path = raw.trim().replace('\\', "/");
        if path.is_empty() {
            continue;
        }
        if matches!(
            path.as_str(),
            "Cargo.toml" | "Cargo.lock" | "rust-toolchain.toml" | "tests/budget.toml" | "tests/files.toml" | "tests/size_allowlist.toml" | "tests/solid.toml"
        ) || path.starts_with(".cargo/")
            || path.starts_with("src/host/lico/")
            || path.starts_with("tools/fake-engine/")
            || path == "tests/stage/Cargo.toml"
            || path.starts_with("tests/stage/src/")
            || path == "tests/stage/tests/all/main.rs"
            || (path.starts_with("tests/stage/tests/stage_") && path.ends_with(".rs"))
        {
            return full();
        }
        if path.starts_with("tools/xtask/") || path.starts_with("tests/tools/xtask/") {
            need_pkgs.insert("lico-xtask");
            need_pkgs.insert(STAGE);
            stage_domains.insert("tree::");
        } else if path.starts_with("src/host/gui/") || path.starts_with("tests/host/gui/") {
            need_pkgs.insert("lico-gui");
            need_pkgs.insert(STAGE);
            need_program = true;
            stage_domains.insert("window::");
            stage_domains.insert("tree::");
        } else if let Some(sub_opt) = path
            .strip_prefix("src/host/hostd/")
            .map(|rest| rest.strip_prefix("src/"))
            .or_else(|| path.strip_prefix("tests/host/hostd/").map(|rest| rest.strip_prefix("unit/")))
        {
            need_pkgs.insert("lico-host");
            need_pkgs.insert(STAGE);
            need_program = true;
            stage_domains.insert("tree::");
            if let Some(sub) = sub_opt {
                map_hostd_src(sub, &mut stage_domains, &mut all_stage);
            } else {
                all_stage = true;
            }
        } else if let Some(rest) = path.strip_prefix("tests/stage/tests/all/") {
            need_pkgs.insert(STAGE);
            stage_domains.insert("tree::");
            if rest == "teardown.rs" {
                need_program = true;
                stage_domains.insert("teardown::");
            } else if let Some((domain, _)) = rest.split_once('/') {
                match domain {
                    "talks" => {
                        need_program = true;
                        stage_domains.insert("talks::");
                    }
                    "window" => {
                        need_program = true;
                        stage_domains.insert("window::");
                    }
                    "host" => {
                        need_program = true;
                        stage_domains.insert("host::");
                    }
                    "tools" => {
                        need_program = true;
                        stage_domains.insert("tools::");
                    }
                    "accounts" => {
                        need_program = true;
                        stage_domains.insert("accounts::");
                    }
                    "agy" => {
                        need_program = true;
                        stage_domains.insert("agy::");
                    }
                    "far" => {
                        need_program = true;
                        stage_domains.insert("far::");
                    }
                    "cli" => {
                        need_program = true;
                        stage_domains.insert("cli::");
                    }
                    "isolation" => {
                        need_program = true;
                        stage_domains.insert("isolation::");
                    }
                    "tree" => {
                        stage_domains.insert("tree::");
                    }
                    _ => return full(),
                }
            } else {
                return full();
            }
        } else if let Some(comp) = path.strip_prefix("components/").or_else(|| path.strip_prefix("tests/components/")) {
            if comp.starts_with("gui-") || comp.starts_with("markdown/") {
                need_pkgs.insert("lico-gui");
                need_pkgs.insert(STAGE);
                need_program = true;
                stage_domains.insert("window::");
                stage_domains.insert("tree::");
            } else if comp.starts_with("cli/") {
                need_pkgs.insert("lico-host");
                need_pkgs.insert(STAGE);
                need_program = true;
                stage_domains.insert("cli::");
                stage_domains.insert("tree::");
            } else if comp.starts_with("far/") || comp.starts_with("ssh/") {
                need_pkgs.insert("lico-host");
                need_pkgs.insert(STAGE);
                need_program = true;
                stage_domains.insert("far::");
                stage_domains.insert("tree::");
            } else if comp.starts_with("agy/") || comp.starts_with("agy-store/") {
                need_pkgs.insert("lico-host");
                need_pkgs.insert(STAGE);
                need_program = true;
                stage_domains.insert("agy::");
                stage_domains.insert("tree::");
            } else if comp.starts_with("screen/") || comp.starts_with("screen-tools/") {
                need_pkgs.insert("lico-host");
                need_pkgs.insert("lico-gui");
                need_pkgs.insert(STAGE);
                need_program = true;
                stage_domains.insert("tools::");
                stage_domains.insert("window::");
                stage_domains.insert("tree::");
            } else {
                return full();
            }
        } else if path.starts_with("doc/") || path.ends_with(".md") {
            need_pkgs.insert(STAGE);
            stage_domains.insert("tree::");
        } else {
            return full();
        }
    }

    let packages: Vec<String> = all_packages.iter().filter(|p| need_pkgs.contains(p.as_str())).cloned().collect();
    let stage_words = if all_stage { Vec::new() } else { stage_domains.into_iter().map(str::to_string).collect() };
    GatePlan { packages, stage_words, need_program, full_fallback: false }
}

fn map_hostd_src(sub: &str, domains: &mut BTreeSet<&'static str>, all_stage: &mut bool) {
    if sub.starts_with("account_chrome") {
        domains.insert("accounts::");
        domains.insert("agy::");
        domains.insert("host::");
    } else if sub.starts_with("account") || sub == "login.rs" {
        domains.insert("accounts::");
        domains.insert("host::");
    } else if sub.starts_with("agy") {
        domains.insert("agy::");
        domains.insert("talks::");
    } else if sub == "broadcast.rs" || sub == "broadcast_tests.rs" {
        domains.insert("host::broadcast");
    } else if sub.starts_with("fleet") || sub.starts_with("ipc/fleet") {
        domains.insert("host::fleet");
        domains.insert("tools::");
    } else if sub.starts_with("claude")
        || sub.starts_with("codex")
        || sub.starts_with("llm")
        || sub.starts_with("create")
        || sub.starts_with("earlier")
        || sub.starts_with("contexts_before")
        || sub.starts_with("renew")
        || sub.starts_with("pane")
        || sub.starts_with("parts")
        || sub.starts_with("local/")
        || matches!(sub, "new_session.rs" | "put_away.rs" | "agent_answers.rs")
    {
        domains.insert("talks::");
        domains.insert("host::");
    } else if matches!(sub, "cli.rs" | "browser_cli.rs") {
        domains.insert("cli::");
        domains.insert("tools::");
    } else if sub.starts_with("mcp") || sub.starts_with("screen_tools") || sub.starts_with("tools") || sub.starts_with("browser") || sub == "calls_host.rs" {
        domains.insert("tools::");
        domains.insert("talks::");
    } else if sub.starts_with("far") || sub.starts_with("ssh") {
        domains.insert("far::");
    } else if sub.starts_with("sandbox") || sub.starts_with("isolation") || sub.starts_with("hostile") {
        domains.insert("isolation::");
        domains.insert("host::");
    } else {
        *all_stage = true;
    }
}

/// The commit that is being made. Git names its index in the environment, for `git commit FILE` and `git commit -a` have one of their own; builds and tests ask git about folders of
/// their own, so the names are taken out of the environment once they are read here.
struct Commit<'a> {
    root: &'a Path,
    of_a_hook: Vec<(&'static str, OsString)>,
}

impl Commit<'_> {
    fn new(root: &Path) -> Commit<'_> {
        Commit { root, of_a_hook: OF_A_HOOK.iter().filter_map(|name| Some((*name, std::env::var_os(name)?))).collect() }
    }

    fn git(&self, args: &[&str]) -> Result<String, String> {
        let done = Command::new("git").arg("-C").arg(self.root).args(args).envs(self.of_a_hook.iter().cloned()).output().map_err(|e| format!("git: {e}"))?;
        if done.status.success() { Ok(String::from_utf8_lossy(&done.stdout).into_owned()) } else { Err(format!("git {}: {}", args.join(" "), String::from_utf8_lossy(&done.stderr).trim())) }
    }

    /// The files that lie here otherwise than the commit takes them: changed and not staged, or not known to git.
    fn unlike(&self) -> Result<Vec<String>, String> {
        let mut unlike = lines(&self.git(&["-c", "core.quotePath=off", "diff", "--name-only", "--no-ext-diff"])?);
        unlike.extend(lines(&self.git(&["-c", "core.quotePath=off", "ls-files", "--others", "--exclude-standard"])?));
        Ok(unlike)
    }

    /// Files changed relative to `base` (staged or unstaged) plus untracked files.
    fn changed_since(&self, base: &str) -> Result<Vec<String>, String> {
        let mut changed = lines(&self.git(&["-c", "core.quotePath=off", "diff", "--name-only", "--no-ext-diff", base])?);
        changed.extend(lines(&self.git(&["-c", "core.quotePath=off", "ls-files", "--others", "--exclude-standard"])?));
        changed.sort();
        changed.dedup();
        Ok(changed)
    }

    /// The state of the tree, to be compared after the run: the commit, what is staged, and the bytes that lie beside it.
    fn state(&self) -> Result<String, String> {
        let mut all = String::new();
        for args in [&["rev-parse", "HEAD"][..], &["ls-files", "-s"], &["diff", "--no-ext-diff"], &["ls-files", "--others", "--exclude-standard"]] {
            all += &self.git(args)?;
        }
        Ok(all)
    }
}

fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_string).collect()
}

/// The packages whose tests the gate runs itself: every member that is no component and has a test, the stage last.
pub fn packages(root: &Path) -> Result<Vec<String>, String> {
    let read = |file: &Path| toml::parse(&std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?).map_err(|e| format!("{}: {e}", file.display()));
    let workspace = read(&root.join("Cargo.toml"))?;
    let mut found = Vec::new();
    for member in workspace["workspace"]["members"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|member| !member.starts_with("components/")) {
        let name = read(&root.join(member).join("Cargo.toml"))?["package"]["name"].as_str().ok_or_else(|| format!("{member}/Cargo.toml has no package name"))?.to_string();
        let moved_tests = root.join("tests").join(member.strip_prefix("src/").unwrap_or(member));
        if name != STAGE && (has_a_test(&root.join(member)) || has_a_test(&moved_tests)) {
            found.push(name);
        }
    }
    found.push(STAGE.to_string());
    Ok(found)
}

fn has_a_test(folder: &Path) -> bool {
    std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).any(|path| {
        if path.is_dir() {
            return has_a_test(&path);
        }
        path.extension().is_some_and(|e| e == "rs") && std::fs::read_to_string(&path).is_ok_and(|text| text.contains("#[test]"))
    })
}

/// What can be seen without building.
fn read_only(commit: &Commit, toolchain: &str, staged: bool) -> Result<Vec<String>, String> {
    let (root, mut wrong) = (commit.root, Vec::new());
    if staged {
        wrong.extend(commit.unlike()?.into_iter().map(|file| format!("{file}: it lies here otherwise than the commit takes it, so the tests would not be of the commit: stage it or take it away")));
    }
    wrong.extend(files::problems(root, &files::of_the_tree(root)?)?);
    wrong.extend(components::check(root));
    wrong.extend(components::verify(root, toolchain).into_iter().map(|why| format!("{why} (cargo xtask test --stale --record runs its tests)")));
    Ok(wrong)
}

pub fn run(root: &Path, toolchain: &str, staged: bool) -> Result<(), Refused> {
    run_with_options(root, toolchain, staged, None)
}

/// Runs the gate, optionally narrowed to changed files relative to `changed_base` (`Some(None)` = `HEAD`, `Some(Some(ref))` = `ref`).
pub fn run_with_options(root: &Path, toolchain: &str, staged: bool, changed_base: Option<Option<&str>>) -> Result<(), Refused> {
    if staged && changed_base.is_some() {
        return Err(Refused::from("--staged and --changed cannot be combined: a commit gate must run the full suite".to_string()));
    }
    let commit = Commit::new(root);
    let before = commit.state()?;
    let wrong = read_only(&commit, toolchain, staged)?;
    if !wrong.is_empty() {
        return Err(Refused { failed: wrong, broken: Vec::new() });
    }
    let changed_head = lines(&commit.git(&["-c", "core.quotePath=off", "diff", "--name-only", "HEAD"])?);
    let release = files::Table::read(root)?;
    let release = release.of_the_release(&changed_head);
    if !release.is_empty() {
        println!("the bytes of the release may change ({}): run `cargo xtask accept` and `cargo xtask stage --release` before it goes out", release.join(", "));
    }
    let all_packages = packages(root)?;
    let (plan, whole) = match changed_base {
        None => (
            GatePlan { packages: all_packages, stage_words: Vec::new(), need_program: true, full_fallback: false },
            true,
        ),
        Some(base_opt) => {
            let base = base_opt.unwrap_or("HEAD");
            let changed_files = commit.changed_since(base)?;
            if changed_files.is_empty() {
                println!("gate --changed ({base}): no changed files; nothing to run");
                return Ok(());
            }
            let plan = plan_changed(&all_packages, &changed_files);
            let filter_label = if plan.stage_words.is_empty() { "all".to_string() } else { plan.stage_words.join(", ") };
            let fallback_note = if plan.full_fallback { " (full fallback)" } else { "" };
            println!(
                "gate --changed ({base}): {} file(s) -> packages=[{}], stage_filter=[{}]{fallback_note}",
                changed_files.len(),
                plan.packages.join(", "),
                filter_label
            );
            let is_whole = plan.full_fallback && plan.packages == all_packages && plan.stage_words.is_empty();
            (plan, is_whole)
        }
    };
    for of_a_hook in OF_A_HOOK {
        std::env::remove_var(of_a_hook); // from here on git is asked by builds and tests, about folders of their own
    }
    let bench = Bench::new(root, false)?;
    let mut all = Vec::new();
    if plan.need_program {
        all.push(bench.build_program()?);
    }
    let non_stage: Vec<&String> = plan.packages.iter().filter(|p| p.as_str() != STAGE).collect();
    let has_stage = plan.packages.iter().any(|p| p.as_str() == STAGE);
    let stage_targets = has_stage.then(|| bench.stage_targets_for_words(&plan.stage_words)).flatten();

    let tests_start;
    match bench.build_tests(&plan.packages, stage_targets.as_deref()) {
        Ok(built) => {
            if !built.broken.is_empty() {
                all.push(Ran { broken: built.broken, ..Ran::default() });
            }
            tests_start = Instant::now();
            // Run non-stage unit/tool test packages in parallel, preserving deterministic package order, then run lico-stage.
            let non_stage_ran: Vec<Ran> = std::thread::scope(|scope| {
                let handles: Vec<_> = non_stage
                    .iter()
                    .map(|pkg| {
                        let bins = built.bins.get(pkg.as_str()).map(Vec::as_slice).unwrap_or(&[]);
                        let bench = &bench;
                        scope.spawn(move || {
                            bench
                                .run_package_tests(pkg, bins, &[], Vec::new())
                                .unwrap_or_else(|why| Ran { name: (*pkg).clone(), failed: vec![format!("{pkg}: {why}")], ..Ran::default() })
                        })
                    })
                    .collect();
                handles.into_iter().map(|h| h.join().unwrap_or_else(|_| Ran { failed: vec!["a test runner thread panicked".to_string()], ..Ran::default() })).collect()
            });
            all.extend(non_stage_ran);
            if has_stage {
                let stage_bins = built.bins.get(STAGE).map(Vec::as_slice).unwrap_or(&[]);
                all.push(
                    bench
                        .run_package_tests(STAGE, stage_bins, &plan.stage_words, Vec::new())
                        .unwrap_or_else(|why| Ran { name: STAGE.to_string(), failed: vec![format!("{STAGE}: {why}")], ..Ran::default() }),
                );
            }
        }
        Err(_) => {
            // Batched build failed: compile and run each package individually so the broken package reports its exact error and the other packages still run.
            tests_start = Instant::now();
            for pkg in non_stage {
                all.push(bench.tests(pkg, &[]).unwrap_or_else(|why| Ran { name: pkg.clone(), failed: vec![format!("{pkg}: {why}")], ..Ran::default() }));
            }
            if has_stage {
                all.push(bench.tests(STAGE, &plan.stage_words).unwrap_or_else(|why| Ran { name: STAGE.to_string(), failed: vec![format!("{STAGE}: {why}")], ..Ran::default() }));
            }
        }
    }
    let elapsed_wall = tests_start.elapsed().as_secs_f64();
    if commit.state()? != before {
        all.push(Ran { failed: vec!["the tree was changed while its tests ran, so they are of no commit: run it again".to_string()], ..Ran::default() });
    }
    stage::tell_with_wall(&bench, &all, whole, Some(elapsed_wall))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn real_pkgs() -> Vec<String> {
        ["lico-host", "lico-gui", "lico-xtask", "lico-stage"].into_iter().map(str::to_string).collect()
    }

    #[test]
    fn plan_changed_narrows_xtask_gui_hostd_stage_and_falls_back_on_shared() {
        let pkgs = real_pkgs();

        let xtask = plan_changed(&pkgs, &["tools/xtask/src/gate.rs".into()]);
        assert_eq!(xtask.packages, ["lico-xtask", "lico-stage"]);
        assert_eq!(xtask.stage_words, ["tree::"]);
        assert!(!xtask.need_program && !xtask.full_fallback);

        let gui = plan_changed(&pkgs, &["src/host/gui/src/gui/words_ui/sorts.rs".into()]);
        assert_eq!(gui.packages, ["lico-gui", "lico-stage"]);
        assert_eq!(gui.stage_words, ["tree::", "window::"]);
        assert!(gui.need_program && !gui.full_fallback);

        let hostd_talks = plan_changed(&pkgs, &["src/host/hostd/src/claude.rs".into()]);
        assert_eq!(hostd_talks.packages, ["lico-host", "lico-stage"]);
        assert_eq!(hostd_talks.stage_words, ["host::", "talks::", "tree::"]);
        assert!(hostd_talks.need_program && !hostd_talks.full_fallback);

        let stage_win = plan_changed(&pkgs, &["tests/stage/tests/all/window/chat.rs".into()]);
        assert_eq!(stage_win.packages, ["lico-stage"]);
        assert_eq!(stage_win.stage_words, ["tree::", "window::"]);
        assert!(stage_win.need_program && !stage_win.full_fallback);

        let manifest = plan_changed(&pkgs, &["Cargo.toml".into()]);
        assert_eq!(manifest.packages, pkgs);
        assert!(manifest.stage_words.is_empty() && manifest.need_program && manifest.full_fallback);

        let unmapped = plan_changed(&pkgs, &["components/core/src/lib.rs".into()]);
        assert_eq!(unmapped.packages, pkgs);
        assert!(unmapped.stage_words.is_empty() && unmapped.full_fallback);

        let chrome = plan_changed(&pkgs, &["src/host/hostd/src/account_chrome.rs".into()]);
        assert_eq!(chrome.packages, ["lico-host", "lico-stage"]);
        assert_eq!(chrome.stage_words, ["accounts::", "agy::", "host::", "tree::"]);
        assert!(chrome.need_program && !chrome.full_fallback);

        let chrome_watch = plan_changed(&pkgs, &["src/host/hostd/src/account_chrome_watch.rs".into()]);
        assert_eq!(chrome_watch.stage_words, ["accounts::", "agy::", "host::", "tree::"]);

        let account = plan_changed(&pkgs, &["src/host/hostd/src/account_rules.rs".into()]);
        assert_eq!(account.stage_words, ["accounts::", "host::", "tree::"]);

        let broadcast = plan_changed(&pkgs, &["src/host/hostd/src/broadcast.rs".into()]);
        assert_eq!(broadcast.packages, ["lico-host", "lico-stage"]);
        assert_eq!(broadcast.stage_words, ["host::broadcast", "tree::"]);
        assert!(broadcast.need_program && !broadcast.full_fallback);

        let fleet_quota = plan_changed(&pkgs, &["src/host/hostd/src/fleet_quota.rs".into()]);
        assert_eq!(fleet_quota.stage_words, ["host::fleet", "tools::", "tree::"]);

        let ipc_fleet = plan_changed(&pkgs, &["src/host/hostd/src/ipc/fleet.rs".into()]);
        assert_eq!(ipc_fleet.stage_words, ["host::fleet", "tools::", "tree::"]);

        let unmapped_hostd = plan_changed(&pkgs, &["src/host/hostd/src/something_new.rs".into()]);
        assert_eq!(unmapped_hostd.packages, ["lico-host", "lico-stage"]);
        assert!(unmapped_hostd.stage_words.is_empty() && unmapped_hostd.need_program && !unmapped_hostd.full_fallback);

        // Phase B target layout paths map identically to their source counterparts.
        let ext_xtask = plan_changed(&pkgs, &["tests/tools/xtask/unit/gate_tests.rs".into()]);
        assert_eq!(ext_xtask, xtask);

        let ext_gui = plan_changed(&pkgs, &["tests/host/gui/unit/words_ui/sorts.rs".into()]);
        assert_eq!(ext_gui, gui);

        let ext_hostd_talks = plan_changed(&pkgs, &["tests/host/hostd/unit/claude_tests.rs".into()]);
        assert_eq!(ext_hostd_talks, hostd_talks);

        let ext_hostd_broadcast = plan_changed(&pkgs, &["tests/host/hostd/unit/broadcast_tests.rs".into()]);
        assert_eq!(ext_hostd_broadcast, broadcast);

        let ext_hostd_fleet = plan_changed(&pkgs, &["tests/host/hostd/unit/ipc/fleet.rs".into()]);
        assert_eq!(ext_hostd_fleet, ipc_fleet);

        let ext_hostd_other = plan_changed(&pkgs, &["tests/host/hostd/integration.rs".into()]);
        assert_eq!(ext_hostd_other, unmapped_hostd);

        for (src, ext) in [
            ("components/gui-chat/src/lib.rs", "tests/components/gui-chat/contract.rs"),
            ("components/markdown/src/lib.rs", "tests/components/markdown/unit/parse_tests.rs"),
            ("components/cli/src/lib.rs", "tests/components/cli/contract.rs"),
            ("components/far/src/lib.rs", "tests/components/far/contract.rs"),
            ("components/ssh/src/lib.rs", "tests/components/ssh/contract.rs"),
            ("components/agy/src/lib.rs", "tests/components/agy/contract.rs"),
            ("components/agy-store/src/lib.rs", "tests/components/agy-store/contract.rs"),
            ("components/screen/src/lib.rs", "tests/components/screen/contract.rs"),
            ("components/screen-tools/src/lib.rs", "tests/components/screen-tools/contract.rs"),
            ("components/core/src/lib.rs", "tests/components/core/contract.rs"),
        ] {
            assert_eq!(plan_changed(&pkgs, &[ext.into()]), plan_changed(&pkgs, &[src.into()]), "{ext} vs {src}");
        }
    }
}

//! `cargo xtask <command>`: the tools of the component rules (M15-P02). Commands:
//!   graph  [--root FILE] [--json OUT] [--cut]   the module graph of the crate (default root: src/host/hostd/src/lib.rs)
//!   check  [--root DIR]                         the manifests and the dependency graph of the components; non-zero when anything is wrong
//!   test   NAME [--root DIR] [--record]         the isolated run of a component against its budget; --record writes its RECEIPT.json when it passes
//!   test   --stale [--root DIR] [--record] [--jobs N]  batch-compile and run all stale components in one pass; --record writes each passing receipt
//!   test   --all [--root DIR] [--record] [--jobs N]    batch-compile and run every component in one pass; --record writes each passing receipt
//!   surface-check [--root DIR]                  verify every `[[solid]]` record and print deterministic surface JSON
//!   verify [--root DIR]                         every receipt against the inputs as they are now, naming what changed
//!   stale  [--root DIR]                         list component package names whose receipt is missing or stale (one per line)
//!   hash   NAME [--root DIR]                    the hash of a component's inputs
//!   solid  measure|survey|verify|again|list     which source files the tests of their own component hold (solid.rs)
//!   cage   [--write DIR]... [--limit S] -- PROGRAM  runs a program that writes and signals nowhere else (cage.rs)
//!   stage  [--release] [WORD...]                build the program and run the tests with the real program (tests/stage)
//!   gate   [--staged | --changed [BASE]]        all that must hold for a commit: the files, the components with their receipts, the tests of the program, the tools and the stage, within their budget
//!   files                                       the files of the tree that no crate declares and nothing names (tests/files.toml)
//!   keep   MILLISECONDS FOLDER -- PROGRAM...    run a job with everything it starts (used by stage and gate)
//!   notices [--root DIR] [--write]              whether the third-party notices are what the crates say; --write writes them again
//!   accept [--repo DIR] [--script PATH] [--artifact NAME] [--scratch DIR]   two clean clones build the same bytes

use lico_xtask::{accept, cage, components, files, gate, graph, keep, notices, runner, solid, solid_surface, stage, system};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
}

fn has_flag(args: &[String], flag: &str) -> bool {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if matches!(a.as_str(), "--root" | "--jobs" | "-j" | "--json" | "--script" | "--artifact" | "--scratch") {
            let _ = it.next();
            continue;
        }
        if a == flag {
            return true;
        }
    }
    false
}

fn parse_changed(args: &[String]) -> Option<Option<String>> {
    let mut it = args.iter().peekable();
    while let Some(a) = it.next() {
        if matches!(a.as_str(), "--root" | "--jobs" | "-j" | "--json" | "--script" | "--artifact" | "--scratch") {
            let _ = it.next();
            continue;
        }
        if a == "--changed" {
            let base = it.peek().filter(|next| !next.starts_with('-')).map(|s| (*s).clone());
            return Some(base);
        }
    }
    None
}

fn parse_jobs(args: &[String]) -> Result<Option<usize>, String> {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--jobs" || a == "-j" {
            let raw = it.next().ok_or_else(|| format!("{a} needs a positive integer"))?;
            let n: usize = raw.parse().map_err(|_| format!("invalid {a} value: {raw}"))?;
            if n == 0 {
                return Err(format!("{a} must be at least 1"));
            }
            return Ok(Some(n));
        }
    }
    Ok(None)
}

/// 0: all is well. 1: something failed. 3: everything passed and a bound of tests/budget.toml was broken.
fn ended(result: Result<(), stage::Refused>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(refused) => {
            eprintln!("{refused}");
            ExitCode::from(refused.code())
        }
    }
}

fn target_dir(root: &Path) -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| runner::resolve_build_root(root).join("components"))
}

fn run_batch(root: &Path, all_mode: bool, record: bool, jobs: Option<usize>) -> ExitCode {
    let tc = toolchain();
    let all = match components::discover(root) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let lock = components::LockIndex::load(root);
    let solid = solid_surface::SolidIndex::load(root);
    let mut done = BTreeMap::new();
    let mut selected: Vec<&components::Component> = Vec::new();
    let mut failed = false;
    if all_mode {
        for c in &all {
            if let Err(e) = components::hash_cached(&all, &lock, &solid, &c.name, &tc, &mut done) {
                eprintln!("{e}");
                failed = true;
                continue;
            }
            selected.push(c);
        }
        if selected.is_empty() {
            return if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS };
        }
    } else {
        let stale = components::verify_stale_in(&all, &lock, &solid, &tc, &mut done);
        if stale.is_empty() {
            println!("no stale receipts");
            return ExitCode::SUCCESS;
        }
        for (name, reasons) in stale {
            let Some(c) = all.iter().find(|c| c.name == name) else {
                eprintln!("{}", reasons.join("\n"));
                failed = true;
                continue;
            };
            if let Err(e) = components::hash_cached(&all, &lock, &solid, &c.name, &tc, &mut done) {
                eprintln!("{e}");
                failed = true;
                continue;
            }
            selected.push(c);
        }
        if selected.is_empty() {
            return ExitCode::FAILURE;
        }
    }
    // Schedule longest-running components first so slow suites do not trail at the end.
    selected.sort_by(|a, b| {
        components::last_wall_s(b)
            .partial_cmp(&components::last_wall_s(a))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.name.cmp(&b.name))
    });
    let target = target_dir(root);
    let batch = match runner::compile_many_attributed(root, &selected, &target) {
        Ok(res) => res,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let workers = jobs.unwrap_or_else(|| runner::default_jobs(selected.len())).clamp(1, selected.len());
    let label = if all_mode { "component" } else { "stale component" };
    println!("compiled {} {label}(s) in {:.1} s (jobs={workers})", selected.len(), batch.total_s);
    let outcomes = runner::run_compiled_batch(&selected, &batch, workers);
    let by_name: BTreeMap<&str, &components::Component> = selected.iter().map(|c| (c.name.as_str(), *c)).collect();
    for out in outcomes {
        let c = by_name[out.name.as_str()];
        match out.result {
            Ok(run) => {
                let batch_note = match (run.batch_compile_s, run.batch_size) {
                    (Some(bs), Some(bn)) if bn > 1 => format!(" (batch {bs:.1} s / {bn})"),
                    _ => String::new(),
                };
                println!("{}: {} passed, {} failed, {} ignored; tests {:.2} s, peak {:.1} MiB (budget {} MiB, {} s); compile {:.1} s{batch_note}", c.name, run.passed, run.failed, run.ignored, run.wall_s, run.peak_mib, c.budget_mib, c.budget_s, run.compile_s);
                if !out.failure_text.is_empty() {
                    eprintln!("{}", out.failure_text);
                }
                if let Some(why) = runner::over_budget(&run, c) {
                    eprintln!("{why}");
                    failed = true;
                    continue;
                }
                if run.failed > 0 {
                    failed = true;
                    continue;
                }
                if record {
                    let Some(h) = done.get(&c.name) else {
                        eprintln!("{}: missing cached hash", c.name);
                        failed = true;
                        continue;
                    };
                    if let Err(e) = components::record_with_hash(c, h, &tc, &run) {
                        eprintln!("{e}");
                        failed = true;
                        continue;
                    }
                    println!("{}: receipt written", c.name);
                }
            }
            Err(e) => {
                eprintln!("{e}");
                failed = true;
            }
        }
    }
    if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

fn toolchain() -> String {
    Command::new("rustc").arg("-vV").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = PathBuf::from(arg(&args, "--root").unwrap_or_else(|| ".".to_string()));
    let Some(command) = args.first().map(String::as_str) else {
        eprintln!("usage: cargo xtask graph|check|test|surface-check|solid|cage|verify|stale|hash|gate|stage|files|notices|accept ...");
        return ExitCode::from(2);
    };
    match command {
        "graph" => {
            let file = arg(&args, "--root").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("src/host/hostd/src/lib.rs"));
            let g = match graph::analyse(&file) {
                Ok(g) => g,
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::FAILURE;
                }
            };
            let big = g.sccs.first().map_or(0, Vec::len);
            let mut layers: std::collections::BTreeMap<usize, usize> = std::collections::BTreeMap::new();
            for l in g.layers.values() {
                *layers.entry(*l).or_default() += 1;
            }
            println!("{} modules, {} nodes, {} production edges, {} test-only edges, {} use sites", g.modules, g.nodes.len(), g.prod.len(), g.test.len(), g.prod.values().sum::<u32>() + g.test.values().sum::<u32>());
            println!("cycles: {} (the biggest has {big} modules), two-way pairs in them: {}", g.sccs.len(), g.mutual_pairs);
            println!("layers (modules per layer): {layers:?}");
            println!("uncertain: {} glob imports, {} files with macro_rules!", g.glob_uses, g.macro_files);
            if args.iter().any(|a| a == "--cut") {
                let cut = g.best_cut();
                println!("best cut found: {} edges (lower bound {}): {}", cut.len(), g.mutual_pairs, cut.iter().map(|(a, b)| format!("{a}->{b}")).collect::<Vec<_>>().join(" "));
            }
            if let Some(out) = arg(&args, "--json") {
                if let Err(e) = std::fs::write(&out, serde_json::to_string_pretty(&g.to_json()).unwrap_or_default() + "\n") {
                    eprintln!("{out}: {e}");
                    return ExitCode::FAILURE;
                }
            }
            ExitCode::SUCCESS
        }
        "check" => {
            let problems = components::check(&root);
            for p in &problems {
                eprintln!("{p}");
            }
            if problems.is_empty() {
                println!("the components are in order");
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        "verify" => {
            let problems = components::verify(&root, &toolchain());
            for p in &problems {
                eprintln!("{p}");
            }
            if problems.is_empty() {
                println!("every receipt matches its inputs");
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        "stale" => match components::verify_stale(&root, &toolchain()) {
            Ok(stale) => {
                for (name, _) in stale {
                    println!("{name}");
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        }
        "hash" => {
            let Some(name) = args.get(1) else { return ExitCode::from(2) };
            match components::hash(&root, name, &toolchain()) {
                Ok(h) => {
                    println!("{}", h.hash);
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            }
        }
        "surface-check" => match solid_surface::surface_check(&root) {
            Ok((val, mismatches)) => {
                println!("{}", serde_json::to_string_pretty(&val).unwrap_or_default());
                if mismatches == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        },
        "test" => {
            let all_mode = has_flag(&args[1..], "--all");
            if all_mode || has_flag(&args[1..], "--stale") {
                let jobs = match parse_jobs(&args[1..]) {
                    Ok(j) => j,
                    Err(e) => {
                        eprintln!("{e}");
                        return ExitCode::from(2);
                    }
                };
                return run_batch(&root, all_mode, has_flag(&args[1..], "--record"), jobs);
            }
            let Some(name) = args.get(1) else { return ExitCode::from(2) };
            let all = match components::discover(&root) {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::FAILURE;
                }
            };
            let Some(c) = all.iter().find(|c| &c.name == name) else {
                eprintln!("no component named {name}");
                return ExitCode::FAILURE;
            };
            let target = target_dir(&root);
            match runner::run(&root, c, &target) {
                Ok(run) => {
                    println!("{name}: {} passed, {} failed, {} ignored; tests {:.2} s, peak {:.1} MiB (budget {} MiB, {} s); compile {:.1} s", run.passed, run.failed, run.ignored, run.wall_s, run.peak_mib, c.budget_mib, c.budget_s, run.compile_s);
                    if let Some(why) = runner::over_budget(&run, c) {
                        eprintln!("{why}");
                        return ExitCode::FAILURE;
                    }
                    if run.failed > 0 {
                        return ExitCode::FAILURE;
                    }
                    if has_flag(&args[1..], "--record") {
                        if let Err(e) = components::record(&root, name, &toolchain(), &run) {
                            eprintln!("{e}");
                            return ExitCode::FAILURE;
                        }
                        println!("{name}: receipt written");
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            }
        }
        "system" => {
            let root = std::env::current_dir().unwrap_or_default();
            let list = root.join("tests/system_tests.toml");
            let mut entries = match std::fs::read_to_string(&list).map_err(|e| e.to_string()).and_then(|t| system::parse(&t)) {
                Ok(e) => e,
                Err(e) => {
                    eprintln!("tests/system_tests.toml: {e}");
                    return ExitCode::FAILURE;
                }
            };
            let listed = system::problems(&entries);
            if !listed.is_empty() {
                eprintln!("{}", listed.join("\n"));
                return ExitCode::FAILURE;
            }
            let only = args.iter().skip(2).find(|a| !a.starts_with("--")).cloned();
            let target = std::env::var_os("CARGO_TARGET_DIR").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| runner::resolve_build_root(&root).join("system"));
            let binary = match std::env::var("LICO_BIN") {
                Ok(b) => PathBuf::from(b),
                Err(_) => {
                    let built = std::process::Command::new("cargo").args(["build", "--release", "--locked", "--offline", "--bin", "lico", "-p", "lico", "--features", "install_seam", "--target-dir"]).arg(&target).status();
                    if !matches!(built, Ok(s) if s.success()) {
                        eprintln!("the release binary did not build");
                        return ExitCode::FAILURE;
                    }
                    target.join("release/lico")
                }
            };
            let compiled = std::process::Command::new("cargo").args(["test", "--offline", "--no-run", "--message-format=json", "--lib", "-p", "lico-host", "--features", "install_seam", "--target-dir"]).arg(&target).output();
            let Some(compiled) = compiled.ok().filter(|o| o.status.success()) else {
                eprintln!("the tests of the program did not compile");
                return ExitCode::FAILURE;
            };
            let exe = String::from_utf8_lossy(&compiled.stdout).lines().filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok()).find(|v| v["reason"] == "compiler-artifact" && v["profile"]["test"] == true && v["target"]["name"] == "lico_host" && v["executable"].is_string()).and_then(|v| v["executable"].as_str().map(PathBuf::from));
            let Some(exe) = exe else {
                eprintln!("the test binary of the program was not found");
                return ExitCode::FAILURE;
            };
            // the test double of the browser engine, built beside the host binary (the system tests of the browser adapter run it in place of the real engine)
            let fake_engine = match std::env::var("LICO_FAKE_ENGINE") {
                Ok(f) => PathBuf::from(f),
                Err(_) => {
                    let built = std::process::Command::new("cargo").args(["build", "--release", "--locked", "--offline", "--bin", "lico-fake-engine", "-p", "lico-fake-engine", "--target-dir"]).arg(&target).status();
                    if !matches!(built, Ok(s) if s.success()) {
                        eprintln!("the fake engine did not build");
                        return ExitCode::FAILURE;
                    }
                    target.join("release/lico-fake-engine")
                }
            };
            let env = vec![("LICO_BIN".to_string(), binary.to_string_lossy().into_owned()), ("LICO_FAKE_ENGINE".to_string(), fake_engine.to_string_lossy().into_owned())];
            let mut outcomes = Vec::new();
            let mut failed = false;
            for entry in entries.iter().filter(|e| only.as_ref().map_or(true, |o| &e.name == o)) {
                let out = system::run_one(&exe, entry, &env, &root.join("src/host/hostd"));
                println!("{}: {} in {:.1} s, peak {:.1} MiB (budget {} MiB, {} s)", entry.name, if out.passed { "passed" } else { "FAILED" }, out.wall_s, out.peak_mib, entry.mib, entry.seconds);
                if let Some(p) = &out.problem {
                    eprintln!("{p}");
                    failed = true;
                }
                outcomes.push(out);
            }
            if args.iter().any(|a| a == "--record") && !failed && only.is_none() {
                system::apply(&mut entries, &outcomes);
                if let Err(e) = std::fs::write(&list, system::render(&entries)) {
                    eprintln!("the list could not be written: {e}");
                    return ExitCode::FAILURE;
                }
            }
            if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
        }
        "solid" => match solid::main(&root, &args[1..]) {
            Ok(code) => ExitCode::from(code),
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        },
        "cage" => ExitCode::from(cage::main(&args[1..]) as u8),
        "keep" => keep::keep(&args[1..]),
        "stage" => {
            let words: Vec<String> = args[1..].iter().filter(|word| *word != "--release").cloned().collect();
            ended(stage::run(&root, &words, has_flag(&args[1..], "--release")))
        }
        "gate" => {
            let changed = parse_changed(&args[1..]);
            let changed_ref = changed.as_ref().map(|b| b.as_deref());
            ended(gate::run_with_options(&root, &toolchain(), has_flag(&args[1..], "--staged"), changed_ref))
        }
        "files" => ended(files::of_the_tree(&root).and_then(|all| files::problems(&root, &all)).map_err(stage::Refused::from).and_then(|wrong| if wrong.is_empty() { Ok(()) } else { Err(stage::Refused { failed: wrong, broken: Vec::new() }) })),
        "notices" => match notices::run(&root, has_flag(&args[1..], "--write")) {
            Ok(count) => {
                println!("the notices of {count} crates are in order");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        },
        "accept" => {
            let repo = PathBuf::from(arg(&args, "--repo").unwrap_or_else(|| ".".to_string()));
            let script = arg(&args, "--script").unwrap_or_else(|| "src/host/hostd/build-release.sh".to_string());
            let artifact = arg(&args, "--artifact").unwrap_or_else(|| "lico".to_string());
            let scratch = PathBuf::from(arg(&args, "--scratch").unwrap_or_else(|| "private/acceptance".to_string()));
            match accept::run_acceptance(&repo, &script, &artifact, &scratch) {
                Ok(digest) => {
                    println!("two clean clones build the same {artifact}: {digest}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            }
        }
        other => {
            eprintln!("unknown command {other}");
            ExitCode::from(2)
        }
    }
}

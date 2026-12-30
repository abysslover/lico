//! Tests for batched stale receipt recording (`cargo xtask test --stale --record`), exact manifest-path binary matching, single-pass `Cargo.lock` indexing, and parallel RSS isolation.

use lico_xtask::{components, runner};
use std::fs;
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("batched_receipts").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn workspace(name: &str) -> PathBuf {
    let root = scratch(name);
    fs::write(root.join("Cargo.toml"), "[workspace]\nresolver = \"2\"\nmembers = [\"components/*\"]\n").unwrap();
    fs::write(root.join("Cargo.lock"), "# a lock\nversion = 4\n").unwrap();
    root
}

fn component(root: &Path, name: &str, cargo_deps: &[&str], listed: &[&str], source: &str) {
    let dir = root.join("components").join(name);
    fs::create_dir_all(dir.join("src")).unwrap();
    let deps: String = cargo_deps.iter().map(|d| format!("{d} = {{ path = \"../{d}\", version = \"0.1.0\" }}\n")).collect();
    let list = listed.iter().map(|d| format!("\"{d}\"")).collect::<Vec<_>>().join(", ");
    fs::write(
        dir.join("Cargo.toml"),
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n{deps}\n[package.metadata.lico]\npurpose = \"a test component\"\nspec = \"SPEC.md\"\ndepends = [{list}]\nexternal = []\nbudget = {{ mib = 256, seconds = 30 }}\n"
        ),
    )
    .unwrap();
    fs::write(dir.join("SPEC.md"), "# spec\n").unwrap();
    fs::write(dir.join("src/lib.rs"), source).unwrap();
}

#[test]
fn match_test_binaries_uses_exact_manifest_path_not_package_id_substring() {
    let root = workspace("match-exact");
    component(&root, "lico-screen", &[], &[], "pub fn s() {}\n");
    component(&root, "lico-screen-tools", &[], &[], "pub fn t() {}\n");
    let all = components::discover(&root).unwrap();
    let screen = all.iter().find(|c| c.name == "lico-screen").unwrap();
    let tools = all.iter().find(|c| c.name == "lico-screen-tools").unwrap();
    let s_manifest = screen.dir.join("Cargo.toml");
    let t_manifest = tools.dir.join("Cargo.toml");
    let other_manifest = root.join("components/other/Cargo.toml");
    let json_lines = [
        serde_json::json!({"reason":"compiler-artifact","package_id":"path+file:///x/lico-screen-tools#0.1.0","manifest_path":t_manifest,"profile":{"test":true},"executable":"/bin/tools-unit"}),
        serde_json::json!({"reason":"compiler-artifact","package_id":"path+file:///x/lico-screen#0.1.0","manifest_path":s_manifest,"profile":{"test":true},"executable":"/bin/screen-unit"}),
        serde_json::json!({"reason":"compiler-artifact","package_id":"path+file:///x/lico-screen#0.1.0","manifest_path":s_manifest,"profile":{"test":false},"executable":"/bin/screen-not-test"}),
        serde_json::json!({"reason":"compiler-artifact","package_id":"path+file:///x/lico-screen#0.1.0","manifest_path":s_manifest,"profile":{"test":true},"executable":null}),
        serde_json::json!({"reason":"compiler-artifact","package_id":"path+file:///x/lico-screen#0.1.0","manifest_path":other_manifest,"profile":{"test":true},"executable":"/bin/other-unit"}),
        serde_json::json!({"reason":"compiler-artifact","package_id":"path+file:///x/lico-screen#0.1.0","profile":{"test":true},"executable":"/bin/missing-manifest"}),
    ]
    .into_iter()
    .map(|v| v.to_string())
    .collect::<Vec<_>>()
    .join("\n");
    let matched = runner::match_test_binaries(&json_lines, &[screen, tools]);
    assert_eq!(matched.get("lico-screen").map(Vec::as_slice), Some(&["/bin/screen-unit".to_string()][..]));
    assert_eq!(matched.get("lico-screen-tools").map(Vec::as_slice), Some(&["/bin/tools-unit".to_string()][..]));
}

#[test]
fn lock_index_matches_transitive_crates_and_multiple_versions_and_handles_missing_lock() {
    let root = workspace("lock-index");
    let lock_v1 = r#"
version = 4

[[package]]
name = "top"
version = "1.0.0"
checksum = "aaa"
dependencies = ["mid 1.0.0", "mid 2.0.0"]

[[package]]
name = "mid"
version = "1.0.0"
checksum = "bbb1"
dependencies = []

[[package]]
name = "mid"
version = "2.0.0"
checksum = "bbb2"
dependencies = []
"#;
    fs::write(root.join("Cargo.lock"), lock_v1).unwrap();
    let idx1 = components::LockIndex::load(&root);
    let d1 = idx1.digest(&["top".to_string()]);
    assert!(!d1.is_empty());
    assert_eq!(idx1.digest(&[]), "");
    // same result as full hash path
    component(&root, "a", &[], &[], "pub fn f() {}\n");
    let m = root.join("components/a/Cargo.toml");
    fs::write(&m, fs::read_to_string(&m).unwrap().replace("[dependencies]\n", "[dependencies]\ntop = \"1\"\n")).unwrap();
    assert_eq!(components::hash(&root, "a", "rustc 1").unwrap().lock, d1);
    // changing a transitive second-version checksum changes the digest
    fs::write(root.join("Cargo.lock"), lock_v1.replace("bbb2", "bbb3")).unwrap();
    let idx2 = components::LockIndex::load(&root);
    let d2 = idx2.digest(&["top".to_string()]);
    assert_ne!(d1, d2);
    assert_eq!(components::hash(&root, "a", "rustc 1").unwrap().lock, d2);
    // missing or malformed lock produces empty digest
    fs::remove_file(root.join("Cargo.lock")).unwrap();
    assert_eq!(components::LockIndex::load(&root).digest(&["top".to_string()]), "");
    fs::write(root.join("Cargo.lock"), "invalid = [ = toml\n").unwrap();
    assert_eq!(components::LockIndex::load(&root).digest(&["top".to_string()]), "");
}

#[test]
fn batched_runner_isolates_per_component_rss_across_parallel_processes() {
    let root = workspace("parallel-rss");
    component(&root, "hog", &[], &[], "");
    component(&root, "tiny", &[], &[], "");
    let all = components::discover(&root).unwrap();
    let hog = all.iter().find(|c| c.name == "hog").unwrap();
    let tiny = all.iter().find(|c| c.name == "tiny").unwrap();
    let dir = scratch("parallel-rss-bins");
    let hog_bin = dir.join("hog_bin");
    let tiny_bin = dir.join("tiny_bin");
    lico_testkit::stand_in(&hog_bin, "#!/bin/sh\n{ head -c 80M /dev/zero; sleep 0.5; } | tail -c 80M > /dev/null\necho 'test result: ok. 1 passed; 0 failed; 0 ignored'\n");
    lico_testkit::stand_in(&tiny_bin, "#!/bin/sh\nsleep 0.5\necho 'test result: ok. 2 passed; 0 failed; 0 ignored'\n");
    let mut bins = std::collections::BTreeMap::new();
    bins.insert("hog".to_string(), vec![hog_bin.to_string_lossy().into_owned()]);
    bins.insert("tiny".to_string(), vec![tiny_bin.to_string_lossy().into_owned()]);
    let outcomes = runner::run_compiled_many(&[hog, tiny], &bins, 0.25, 2);
    assert_eq!(outcomes.len(), 2);
    let r_hog = outcomes.iter().find(|o| o.name == "hog").unwrap().result.as_ref().unwrap();
    let r_tiny = outcomes.iter().find(|o| o.name == "tiny").unwrap().result.as_ref().unwrap();
    assert_eq!((r_hog.passed, r_hog.failed), (1, 0));
    assert_eq!((r_tiny.passed, r_tiny.failed), (2, 0));
    assert!((r_hog.compile_s - 0.125).abs() < 1e-6, "expected amortized 0.25/2, got {}", r_hog.compile_s);
    assert!((r_tiny.compile_s - 0.125).abs() < 1e-6, "expected amortized 0.25/2, got {}", r_tiny.compile_s);
    assert_eq!(r_hog.batch_compile_s, Some(0.25));
    assert_eq!(r_hog.batch_size, Some(2));
    assert!(r_hog.peak_mib >= 70.0, "hog peak_mib={}", r_hog.peak_mib);
    assert!(r_tiny.peak_mib < 30.0, "tiny peak_mib={} must not absorb hog's RSS", r_tiny.peak_mib);
    assert!(runner::default_jobs(0) == 1);
    assert!(runner::default_jobs(2) <= 2 && runner::default_jobs(2) >= 1);
    assert!(runner::default_jobs(100) <= 4);
}

#[test]
fn last_wall_s_reads_positive_wall_time_and_defaults_to_zero() {
    let root = workspace("last-wall");
    component(&root, "a", &[], &[], "pub fn f() {}\n");
    let c = components::discover(&root).unwrap().remove(0);
    assert_eq!(components::last_wall_s(&c), 0.0);
    let run = runner::Run { passed: 1, failed: 0, ignored: 0, wall_s: 4.25, peak_mib: 10.0, compile_s: 0.5, ..Default::default() };
    components::record(&root, "a", "rustc 1", &run).unwrap();
    assert!((components::last_wall_s(&c) - 4.25).abs() < 1e-6);
    fs::write(c.dir.join("RECEIPT.json"), "not json").unwrap();
    assert_eq!(components::last_wall_s(&c), 0.0);
    fs::write(c.dir.join("RECEIPT.json"), r#"{"cost":{"wall_s":-1.0}}"#).unwrap();
    assert_eq!(components::last_wall_s(&c), 0.0);
}

#[test]
fn test_stale_record_batches_only_stale_components_and_never_records_failures_or_over_budget() {
    let root = workspace("stale-record-cli");
    component(&root, "alpha", &[], &[], "pub fn f() -> u32 { 1 }\n#[test]\nfn t_a() { assert_eq!(f(), 1); }\n");
    component(&root, "beta", &["alpha"], &["alpha"], "pub fn g() -> u32 { alpha::f() + 1 }\n#[test]\nfn t_b() { assert_eq!(g(), 2); }\n");
    component(&root, "untouched", &[], &[], "pub fn u() -> u32 { 9 }\n#[test]\nfn t_u() { assert_eq!(u(), 9); }\n");
    let target = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("stale-record-target");
    let bin = env!("CARGO_BIN_EXE_xtask");

    // invalid --jobs rejected with exit code 2
    for bad in ["0", "abc"] {
        let out = std::process::Command::new(bin).args(["test", "--stale", "--jobs", bad, "--root"]).arg(&root).env("CARGO_TARGET_DIR", &target).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "--jobs {bad} must exit 2");
    }

    // first run records all 3 missing receipts
    let out = std::process::Command::new(bin).args(["test", "--stale", "--record", "--jobs", "2", "--root"]).arg(&root).env("CARGO_TARGET_DIR", &target).output().unwrap();
    assert!(out.status.success(), "stdout={}\nstderr={}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("compiled 3 stale component(s)"), "{stdout}");
    for name in ["alpha", "beta", "untouched"] {
        assert!(root.join("components").join(name).join("RECEIPT.json").is_file(), "{name} receipt written");
    }
    let verify = std::process::Command::new(bin).args(["verify", "--root"]).arg(&root).output().unwrap();
    assert!(verify.status.success(), "{}", String::from_utf8_lossy(&verify.stderr));

    // running again with nothing stale skips compilation and exits 0
    let clean = std::process::Command::new(bin).args(["test", "--stale", "--record", "--root"]).arg(&root).env("CARGO_TARGET_DIR", &target).output().unwrap();
    assert!(clean.status.success());
    assert!(String::from_utf8_lossy(&clean.stdout).contains("no stale receipts"));

    // changing alpha makes alpha & beta stale, leaves untouched alone
    let untouched_before = fs::read_to_string(root.join("components/untouched/RECEIPT.json")).unwrap();
    fs::write(root.join("components/alpha/src/lib.rs"), "pub fn f() -> u32 { 1 }\n#[test]\nfn t_a() { assert_eq!(f(), 1); }\n#[test]\nfn t_a2() { assert_eq!(f() + 0, 1); }\n").unwrap();
    let partial = std::process::Command::new(bin).args(["test", "--stale", "--record", "--jobs", "2", "--root"]).arg(&root).env("CARGO_TARGET_DIR", &target).output().unwrap();
    assert!(partial.status.success(), "stderr={}", String::from_utf8_lossy(&partial.stderr));
    let p_out = String::from_utf8_lossy(&partial.stdout);
    assert!(p_out.contains("compiled 2 stale component(s)"), "{p_out}");
    assert!(!p_out.contains("untouched: receipt written"), "{p_out}");
    assert_eq!(fs::read_to_string(root.join("components/untouched/RECEIPT.json")).unwrap(), untouched_before);

    // prefix-overlapping names: `screen` passes while `screen-tools` fails -> screen recorded, screen-tools NOT recorded, non-zero exit + failures_of shown
    component(&root, "screen", &[], &[], "#[test]\nfn screen_ok() { assert_eq!(2 + 2, 4); }\n");
    component(&root, "screen-tools", &[], &[], "#[test]\nfn tools_boom() { assert_eq!(1, 2); }\n");
    let mixed = std::process::Command::new(bin).args(["test", "--stale", "--record", "--jobs", "2", "--root"]).arg(&root).env("CARGO_TARGET_DIR", &target).output().unwrap();
    assert!(!mixed.status.success(), "failing component must exit non-zero");
    let m_out = String::from_utf8_lossy(&mixed.stdout);
    let m_err = String::from_utf8_lossy(&mixed.stderr);
    assert!(m_out.contains("screen: receipt written"), "{m_out}\n{m_err}");
    assert!(!m_out.contains("screen-tools: receipt written"), "{m_out}\n{m_err}");
    assert!(m_err.contains("tools_boom") && m_err.contains("FAILED"), "failures_of must be printed: {m_err}");
    assert!(root.join("components/screen/RECEIPT.json").is_file());
    assert!(!root.join("components/screen-tools/RECEIPT.json").exists());

    // over-budget component is NOT recorded and exits non-zero
    component(&root, "slow-comp", &[], &[], "#[test]\nfn nap() { std::thread::sleep(std::time::Duration::from_millis(1600)); }\n");
    let sm = root.join("components/slow-comp/Cargo.toml");
    fs::write(&sm, fs::read_to_string(&sm).unwrap().replace("seconds = 30", "seconds = 1")).unwrap();
    // fix screen-tools so only slow-comp fails budget
    fs::write(root.join("components/screen-tools/src/lib.rs"), "#[test]\nfn tools_ok() { assert_eq!(1, 1); }\n").unwrap();
    let over = std::process::Command::new(bin).args(["test", "--stale", "--record", "--jobs", "2", "--root"]).arg(&root).env("CARGO_TARGET_DIR", &target).output().unwrap();
    assert!(!over.status.success(), "over-budget component must exit non-zero");
    let o_err = String::from_utf8_lossy(&over.stderr);
    assert!(o_err.contains("slow-comp") && o_err.contains("over its budget"), "{o_err}");
    assert!(root.join("components/screen-tools/RECEIPT.json").is_file());
    assert!(!root.join("components/slow-comp/RECEIPT.json").exists());

    // --root with a directory named --stale must not trigger --stale mode
    let weird = std::process::Command::new(bin).args(["test", "--root", "--stale"]).output().unwrap();
    let w_out = String::from_utf8_lossy(&weird.stdout);
    let w_err = String::from_utf8_lossy(&weird.stderr);
    assert!(!weird.status.success(), "test --root --stale must not run stale mode: stdout={w_out} stderr={w_err}");
    assert!(!w_out.contains("no stale receipts") && !w_out.contains("compiled "), "{w_out}");
}

#[test]
fn compile_s_is_attributed_per_component_in_batches_and_distinguished_in_receipt() {
    let root = workspace("compile-attribution");
    component(&root, "fresh-c", &[], &[], "pub fn a() {}\n");
    component(&root, "built-a", &[], &[], "pub fn b() {}\n");
    component(&root, "built-b", &[], &[], "pub fn c() {}\n");
    let all = components::discover(&root).unwrap();
    let refs: Vec<&components::Component> = all.iter().collect();
    let fresh_m = all.iter().find(|c| c.name == "fresh-c").unwrap().dir.join("Cargo.toml");
    let built_a_m = all.iter().find(|c| c.name == "built-a").unwrap().dir.join("Cargo.toml");
    let built_b_m = all.iter().find(|c| c.name == "built-b").unwrap().dir.join("Cargo.toml");
    let json_lines = [
        serde_json::json!({"reason":"compiler-artifact","manifest_path":fresh_m,"profile":{"test":true},"executable":"/bin/fresh","fresh":true}),
        serde_json::json!({"reason":"compiler-artifact","manifest_path":built_a_m,"profile":{"test":true},"executable":"/bin/built-a","fresh":false}),
        serde_json::json!({"reason":"compiler-artifact","manifest_path":built_b_m,"profile":{"test":true},"executable":"/bin/built-b","fresh":false}),
    ]
    .into_iter()
    .map(|v| v.to_string())
    .collect::<Vec<_>>()
    .join("\n");
    let (bins, non_fresh) = runner::match_test_binaries_with_freshness(&json_lines, &refs);
    assert_eq!(bins.len(), 3);
    assert!(!non_fresh.contains("fresh-c") && non_fresh.contains("built-a") && non_fresh.contains("built-b"));

    let mixed = runner::attribute_compile_s(&refs, &non_fresh, 100.0);
    assert!((mixed["fresh-c"] - 0.0).abs() < 1e-6);
    assert!((mixed["built-a"] - 50.0).abs() < 1e-6);
    assert!((mixed["built-b"] - 50.0).abs() < 1e-6);

    let all_fresh = runner::attribute_compile_s(&refs, &std::collections::BTreeSet::new(), 3.0);
    for c in &refs {
        assert!((all_fresh[&c.name] - 1.0).abs() < 1e-6);
    }

    let single = runner::attribute_compile_s(&[refs[0]], &non_fresh, 12.5);
    assert!((single[&refs[0].name] - 12.5).abs() < 1e-6);

    // Receipt records amortized compile_s + batch metadata for batches, and omits batch metadata for single runs.
    let batch_run = runner::Run { passed: 1, failed: 0, ignored: 0, wall_s: 0.2, peak_mib: 8.0, compile_s: 2.1, batch_compile_s: Some(118.1), batch_size: Some(57) };
    components::record(&root, "built-a", "rustc 1", &batch_run).unwrap();
    let rec_a: serde_json::Value = serde_json::from_str(&fs::read_to_string(root.join("components/built-a/RECEIPT.json")).unwrap()).unwrap();
    assert_eq!(rec_a["cost"]["compile_s"], 2.1);
    assert_eq!(rec_a["cost"]["batch_compile_s"], 118.1);
    assert_eq!(rec_a["cost"]["batch_size"], 57);

    let single_run = runner::Run { passed: 1, failed: 0, ignored: 0, wall_s: 0.2, peak_mib: 8.0, compile_s: 4.5, ..Default::default() };
    components::record(&root, "built-b", "rustc 1", &single_run).unwrap();
    let rec_b: serde_json::Value = serde_json::from_str(&fs::read_to_string(root.join("components/built-b/RECEIPT.json")).unwrap()).unwrap();
    assert_eq!(rec_b["cost"]["compile_s"], 4.5);
    assert!(rec_b["cost"].get("batch_compile_s").is_none());
    assert!(rec_b["cost"].get("batch_size").is_none());
}

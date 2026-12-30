//! Tests for Option B `surface_hash` receipts, `solid_surface` parsing, `rust-lld` flag detection, `surface-check`, and `test --all --record`.

use lico_xtask::{components, runner, sha256, solid_surface};
use std::fs;
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("surface_receipts").join(name);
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

fn write_solid_record(root: &Path, comp_dir: &str, rel: &str, changes: u64) {
    let repo_rel = format!("components/{comp_dir}/{rel}");
    let text = solid_surface::read_text_lossy(&root.join(&repo_rel)).unwrap();
    let source = sha256::hex(text.as_bytes());
    let mut rs_paths = Vec::new();
    for entry in fs::read_dir(root.join("components").join(comp_dir).join("src")).unwrap() {
        let p = entry.unwrap().path();
        if p.extension().is_some_and(|e| e == "rs") {
            rs_paths.push(p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
        }
    }
    let tests = solid_surface::digest_lines(&solid_surface::test_lines_from_paths(root, &rs_paths));
    let toml_dir = root.join("tests");
    fs::create_dir_all(&toml_dir).unwrap();
    fs::write(
        toml_dir.join("solid.toml"),
        format!("[[solid]]\nfile = \"{repo_rel}\"\nsource = \"{source}\"\ntests = \"{tests}\"\nchanges = {changes}\n"),
    )
    .unwrap();
}

fn pass_run() -> runner::Run {
    runner::Run { passed: 2, failed: 0, ignored: 0, wall_s: 0.1, peak_mib: 10.0, compile_s: 0.2, ..Default::default() }
}

fn stale_names(root: &Path) -> Vec<String> {
    components::verify_stale(root, "rustc 1").unwrap().into_iter().map(|(n, _)| n).collect()
}

#[test]
fn held_body_edit_with_matching_solid_record_leaves_dependent_valid_even_twice() {
    let base_src = "\
pub fn pick(x: i32, y: i32) -> i32 {
    if x < y {
        x + 1
    } else {
        y - 1
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn t() {
        assert_eq!(pick(1, 2), 2);
        assert_eq!(pick(3, 2), 1);
    }
}
";
    let held_edit_1 = base_src.replace("if x < y {", "if x <= y && true {");
    let held_edit_2 = base_src.replace("if x < y {", "if y > x {");

    let root = workspace("surface-held");
    component(&root, "alpha", &[], &[], base_src);
    component(&root, "beta", &["alpha"], &["alpha"], "pub fn call() -> i32 { alpha::pick(1, 2) }\n");
    write_solid_record(&root, "alpha", "src/lib.rs", 5);
    components::record(&root, "alpha", "rustc 1", &pass_run()).unwrap();
    components::record(&root, "beta", "rustc 1", &pass_run()).unwrap();
    assert!(stale_names(&root).is_empty());

    let beta_receipt_json: serde_json::Value = serde_json::from_str(&fs::read_to_string(root.join("components/beta/RECEIPT.json")).unwrap()).unwrap();
    let alpha_surface_initial = components::hash(&root, "alpha", "rustc 1").unwrap().surface_hash;
    assert_eq!(beta_receipt_json["inputs"]["dependencies"][0]["hash"].as_str(), Some(alpha_surface_initial.as_str()));
    assert!(beta_receipt_json["surface_hash"].as_str().is_some_and(|s| s.len() == 64));

    // Edit 1 + updated solid.toml -> ONLY alpha stale
    fs::write(root.join("components/alpha/src/lib.rs"), &held_edit_1).unwrap();
    write_solid_record(&root, "alpha", "src/lib.rs", 6);
    assert_eq!(stale_names(&root), ["alpha"]);
    assert_eq!(components::hash(&root, "alpha", "rustc 1").unwrap().surface_hash, alpha_surface_initial);

    // Re-record ONLY alpha; beta stays untouched and valid
    let beta_receipt_before = fs::read_to_string(root.join("components/beta/RECEIPT.json")).unwrap();
    components::record(&root, "alpha", "rustc 1", &pass_run()).unwrap();
    assert!(stale_names(&root).is_empty());
    assert_eq!(fs::read_to_string(root.join("components/beta/RECEIPT.json")).unwrap(), beta_receipt_before);

    // Second consecutive held edit + updated solid.toml -> beta STILL NOT stale
    fs::write(root.join("components/alpha/src/lib.rs"), &held_edit_2).unwrap();
    write_solid_record(&root, "alpha", "src/lib.rs", 5);
    assert_eq!(stale_names(&root), ["alpha"]);
}

#[test]
fn unrecorded_held_edit_invalidates_dependent() {
    let base_src = "pub fn pick(x: i32) -> i32 {\n    x + 1\n}\n#[test]\nfn t() { assert_eq!(pick(1), 2); }\n";
    let root = workspace("surface-unrecorded");
    component(&root, "alpha", &[], &[], base_src);
    component(&root, "beta", &["alpha"], &["alpha"], "pub fn call() -> i32 { alpha::pick(1) }\n");
    write_solid_record(&root, "alpha", "src/lib.rs", 2);
    components::record(&root, "alpha", "rustc 1", &pass_run()).unwrap();
    components::record(&root, "beta", "rustc 1", &pass_run()).unwrap();

    // Edit without updating tests/solid.toml -> dependent IS stale
    fs::write(root.join("components/alpha/src/lib.rs"), base_src.replace("x + 1", "1 + x")).unwrap();
    assert_eq!(stale_names(&root), ["alpha", "beta"]);
}

#[test]
fn promise_or_literal_edit_invalidates_dependent_even_with_updated_solid_record() {
    let base_src = "\
pub fn label(x: i32) -> &'static str {
    if x > 0 {
        \"pos\"
    } else {
        'n';
        \"neg\"
    }
}
#[test]
fn t() { assert_eq!(label(1), \"pos\"); }
";
    let cases = [
        ("promise-sig", base_src.replace("pub fn label(x: i32)", "pub fn label(x: i64)")),
        ("string-lit", base_src.replace("\"pos\"", "\"positive\"")),
        ("number-lit", base_src.replace("if x > 0", "if x > 1")),
        ("char-lit", base_src.replace("'n'", "'z'")),
    ];
    for (tag, mutated) in cases {
        let root = workspace(&format!("surface-{tag}"));
        component(&root, "alpha", &[], &[], base_src);
        component(&root, "beta", &["alpha"], &["alpha"], "pub fn use_it() {}\n");
        write_solid_record(&root, "alpha", "src/lib.rs", 3);
        components::record(&root, "alpha", "rustc 1", &pass_run()).unwrap();
        components::record(&root, "beta", "rustc 1", &pass_run()).unwrap();

        fs::write(root.join("components/alpha/src/lib.rs"), mutated).unwrap();
        write_solid_record(&root, "alpha", "src/lib.rs", 3);
        assert_eq!(stale_names(&root), ["alpha", "beta"], "case {tag} must invalidate beta");
    }
}

#[test]
fn non_solid_file_edit_deleted_test_line_and_zero_changes_invalidate_dependent() {
    let base_src = "pub fn f(x: i32) -> i32 {\n    x + 1\n}\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn a() { assert_eq!(super::f(1), 2); }\n    #[test]\n    fn b() { assert_eq!(super::f(2), 3); }\n}\n";

    // Non-solid file edit
    let root = workspace("surface-nonsolid");
    component(&root, "alpha", &[], &[], base_src);
    fs::write(root.join("components/alpha/src/other.rs"), "pub fn h() -> u8 { 1 }\n").unwrap();
    component(&root, "beta", &["alpha"], &["alpha"], "pub fn g() {}\n");
    write_solid_record(&root, "alpha", "src/lib.rs", 2);
    components::record(&root, "alpha", "rustc 1", &pass_run()).unwrap();
    components::record(&root, "beta", "rustc 1", &pass_run()).unwrap();
    fs::write(root.join("components/alpha/src/other.rs"), "pub fn h() -> u8 { 2 }\n").unwrap();
    assert_eq!(stale_names(&root), ["alpha", "beta"]);

    // Deleted test line (without matching solid.toml tests hash)
    let root = workspace("surface-deltest");
    component(&root, "alpha", &[], &[], base_src);
    component(&root, "beta", &["alpha"], &["alpha"], "pub fn g() {}\n");
    write_solid_record(&root, "alpha", "src/lib.rs", 2);
    components::record(&root, "alpha", "rustc 1", &pass_run()).unwrap();
    components::record(&root, "beta", "rustc 1", &pass_run()).unwrap();
    let trimmed = base_src.replace("    #[test]\n    fn b() { assert_eq!(super::f(2), 3); }\n", "");
    fs::write(root.join("components/alpha/src/lib.rs"), trimmed).unwrap();
    assert_eq!(stale_names(&root), ["alpha", "beta"]);

    // Mismatched solid.toml `tests` digest alone (source & files unchanged) must invalidate surface_hash and dependent
    let root = workspace("surface-stale-tests-digest");
    component(&root, "alpha", &[], &[], base_src);
    component(&root, "beta", &["alpha"], &["alpha"], "pub fn g() {}\n");
    write_solid_record(&root, "alpha", "src/lib.rs", 2);
    components::record(&root, "alpha", "rustc 1", &pass_run()).unwrap();
    components::record(&root, "beta", "rustc 1", &pass_run()).unwrap();
    let solid_path = root.join("tests/solid.toml");
    let solid_text = fs::read_to_string(&solid_path).unwrap();
    let stale_tests = solid_text
        .lines()
        .map(|l| if l.starts_with("tests = ") { format!("tests = \"{}\"", "0".repeat(64)) } else { l.to_string() })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    fs::write(&solid_path, stale_tests).unwrap();
    assert_eq!(stale_names(&root), ["alpha", "beta"]);

    // Record with changes == 0 must NOT grant surface preservation
    let root = workspace("surface-zero-changes");
    component(&root, "alpha", &[], &[], base_src);
    component(&root, "beta", &["alpha"], &["alpha"], "pub fn g() {}\n");
    write_solid_record(&root, "alpha", "src/lib.rs", 0);
    components::record(&root, "alpha", "rustc 1", &pass_run()).unwrap();
    components::record(&root, "beta", "rustc 1", &pass_run()).unwrap();
    fs::write(root.join("components/alpha/src/lib.rs"), base_src.replace("x + 1", "1 + x")).unwrap();
    write_solid_record(&root, "alpha", "src/lib.rs", 0);
    assert_eq!(stale_names(&root), ["alpha", "beta"]);
}

#[test]
fn receipt_missing_or_mismatched_surface_hash_is_stale() {
    let root = workspace("surface-missing-field");
    component(&root, "alpha", &[], &[], "pub fn f() {}\n");
    components::record(&root, "alpha", "rustc 1", &pass_run()).unwrap();
    let path = root.join("components/alpha/RECEIPT.json");
    let mut v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    v.as_object_mut().unwrap().remove("surface_hash");
    fs::write(&path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
    let stale = components::verify_stale(&root, "rustc 1").unwrap();
    assert_eq!(stale.len(), 1);
    assert_eq!(stale[0].0, "alpha");
    assert!(stale[0].1.join("\n").contains("surface hash"), "{stale:?}");
}

#[test]
fn solid_surface_handles_rust_literals_comments_unicode_and_errors() {
    let src = "/* outer /* inner */ end */ pub fn demo(t: (u8, u8)) -> usize {\n    let s = r#\"hi \"한글\"\"#;\n    let c = '가';\n    let e = '\\n';\n    let n = 0x10usize + t.0 as usize + 1.5e-2 as usize;\n    s.len() + c.len_utf8() + e.len_utf8() + n\n}\n#[cfg(all(test, unix))]\nmod t {\n    #[test]\n    fn ok() { let _ = 999; }\n}\n";
    let bare = solid_surface::blanked(src, false);
    assert_eq!(bare.chars().count(), src.chars().count());
    let p = solid_surface::parts(src).unwrap();
    assert_eq!(p.promise, vec!["pub fn demo(t: (u8, u8)) -> usize {"]);
    assert_eq!(p.tests[0], "#[cfg(all(test, unix))]");
    let vals = solid_surface::values(src).unwrap();
    assert_eq!(vals.get("r#\"hi \"한글\"\"#"), Some(&1));
    assert_eq!(vals.get("'가'"), Some(&1));
    assert_eq!(vals.get("'\\n'"), Some(&1));
    assert_eq!(vals.get("0x10usize"), Some(&1));
    assert_eq!(vals.get("1.5e-2"), Some(&1));
    assert!(!vals.contains_key("0"), "tuple field t.0 is not a literal");
    assert!(!vals.contains_key("999"), "test body values are excluded");

    assert!(solid_surface::kinds("#![cfg(test)]\nfn helper() {}\n").unwrap().iter().all(|k| *k == solid_surface::Kind::Tests));
    assert!(solid_surface::kinds("fn broken() {\n").is_err());
    assert!(solid_surface::is_test_file("components/a/src/foo_tests.rs"));
    assert!(solid_surface::is_test_file("components/a/src/tests.rs"));
    assert!(solid_surface::is_test_file("components/a/src/test_support.rs"));
    assert!(solid_surface::is_test_file("components/a/tests/it.rs"));
    assert!(solid_surface::is_test_file("tests/components/a/it.rs"));
    assert!(solid_surface::is_test_file("tests/components/a/unit/foo.rs"));
    assert!(solid_surface::is_test_file("tests/host/hostd/unit/foo.rs"));
    assert!(solid_surface::is_test_file("tests/host/gui/unit/bar.rs"));
    assert!(solid_surface::is_test_file("tests/tools/xtask/unit/baz.rs"));
    assert!(!solid_surface::is_test_file("tests/solid.toml"));
    assert!(!solid_surface::is_test_file("components/a/src/lib.rs"));
}

#[test]
fn lld_rustflags_helper_checks_presence_and_existing_flags() {
    let dir = scratch("lld-helper");
    let host = "x86_64-unknown-linux-gnu";
    assert_eq!(runner::lld_rustflags("", &dir, host), None);

    let gcc_ld = dir.join("lib/rustlib").join(host).join("bin/gcc-ld");
    fs::create_dir_all(&gcc_ld).unwrap();
    fs::write(gcc_ld.join("ld.lld"), "").unwrap();

    let flags = runner::lld_rustflags("", &dir, host).unwrap();
    assert!(flags.contains(&format!("-C link-arg=-B{}", gcc_ld.display())), "{flags}");
    assert!(flags.contains("-C link-arg=-fuse-ld=lld"), "{flags}");

    let combined = runner::lld_rustflags("-C debuginfo=1", &dir, host).unwrap();
    assert!(combined.starts_with("-C debuginfo=1 -C link-arg=-B"), "{combined}");
    assert_eq!(runner::lld_rustflags("-C link-arg=-fuse-ld=mold", &dir, host), None);
}

#[test]
fn cli_test_all_record_and_surface_check() {
    let root = workspace("cli-all-surface");
    component(&root, "alpha", &[], &[], "pub fn f() -> u32 {\n    1\n}\n#[test]\nfn t_a() { assert_eq!(f(), 1); }\n");
    write_solid_record(&root, "alpha", "src/lib.rs", 1);
    let target = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-all-target");
    let bin = env!("CARGO_BIN_EXE_xtask");

    let sc = std::process::Command::new(bin).args(["surface-check", "--root"]).arg(&root).output().unwrap();
    assert!(sc.status.success(), "stdout={}\nstderr={}", String::from_utf8_lossy(&sc.stdout), String::from_utf8_lossy(&sc.stderr));
    let sc_json: serde_json::Value = serde_json::from_slice(&sc.stdout).unwrap();
    assert_eq!(sc_json["total"], 1);
    assert_eq!(sc_json["mismatches"], 0);

    // Record once, then run --all --record when nothing is stale -> must still compile & write receipt
    let first = std::process::Command::new(bin).args(["test", "--all", "--record", "--root"]).arg(&root).env("CARGO_TARGET_DIR", &target).output().unwrap();
    assert!(first.status.success(), "stderr={}", String::from_utf8_lossy(&first.stderr));
    let second = std::process::Command::new(bin).args(["test", "--all", "--record", "--root"]).arg(&root).env("CARGO_TARGET_DIR", &target).output().unwrap();
    assert!(second.status.success(), "stderr={}", String::from_utf8_lossy(&second.stderr));
    let out = String::from_utf8_lossy(&second.stdout);
    assert!(out.contains("compiled 1 component(s)") && out.contains("alpha: receipt written"), "{out}");

    // --root with a directory named --all must not trigger --all mode
    let weird = std::process::Command::new(bin).args(["test", "--root", "--all"]).output().unwrap();
    assert!(!weird.status.success());
}

#[test]
fn hash_all_matches_sequential_hash_for_solid_deps_and_crlf() {
    let root = workspace("hash-all-parity");
    let src_alpha = "pub fn pick(x: i32) -> i32 {\r\n    x + 1\r\n}\r\n#[test]\r\nfn t() { assert_eq!(pick(1), 2); }\r\n";
    let src_beta = "pub fn call() -> i32 { alpha::pick(1) }\n";
    let src_gamma = "pub fn wrap() -> i32 { beta::call() }\n";
    let src_delta = "pub fn solo() -> i32 { 7 }\n";
    component(&root, "alpha", &[], &[], src_alpha);
    component(&root, "beta", &["alpha"], &["alpha"], src_beta);
    component(&root, "gamma", &["beta"], &["beta"], src_gamma);
    component(&root, "delta", &[], &[], src_delta);
    write_solid_record(&root, "alpha", "src/lib.rs", 3);

    let all_hashed = components::hash_all(&root, "rustc 1").unwrap();
    assert_eq!(all_hashed.len(), 4);
    for name in ["alpha", "beta", "gamma", "delta"] {
        let seq = components::hash(&root, name, "rustc 1").unwrap();
        let par = &all_hashed[name];
        assert_eq!(par.hash, seq.hash, "{name} hash");
        assert_eq!(par.surface_hash, seq.surface_hash, "{name} surface_hash");
        assert_eq!(par.files, seq.files, "{name} files");
        assert_eq!(par.deps, seq.deps, "{name} deps");
        assert_eq!(par.lock, seq.lock, "{name} lock");
    }
}

#[test]
fn external_tests_components_dir_is_hashed_and_checked_for_solid_surface() {
    let base_src = "pub fn pick(x: i32) -> i32 {\n    if x > 0 { x + 1 } else { 0 }\n}\n";
    let held_edit = base_src.replace("if x > 0", "if 0 < x");
    let root = workspace("ext-tests-components");
    component(&root, "alpha", &[], &[], base_src);
    component(&root, "beta", &["alpha"], &["alpha"], "pub fn call() -> i32 { alpha::pick(1) }\n");
    // Place tests in BOTH components/alpha/tests/z.rs and tests/components/alpha/a.rs to verify
    // repo-relative ordering matches solid_surface::test_lines_from_paths and keys do not collide.
    fs::create_dir_all(root.join("components/alpha/tests")).unwrap();
    fs::write(root.join("components/alpha/tests/z.rs"), "#[test]\nfn z() { assert_eq!(alpha::pick(1), 2); }\n").unwrap();
    let ext_dir = root.join("tests/components/alpha");
    fs::create_dir_all(ext_dir.join("fixtures")).unwrap();
    fs::write(ext_dir.join("a.rs"), "#[test]\nfn a() { assert_eq!(alpha::pick(0), 0); }\n").unwrap();
    fs::write(ext_dir.join("fixtures/data.txt"), "v1\n").unwrap();

    let write_combined_solid = |root: &Path| {
        let rs_paths = vec![
            "components/alpha/src/lib.rs".to_string(),
            "components/alpha/tests/z.rs".to_string(),
            "tests/components/alpha/a.rs".to_string(),
        ];
        let text = solid_surface::read_text_lossy(&root.join("components/alpha/src/lib.rs")).unwrap();
        let source = sha256::hex(text.as_bytes());
        let tests = solid_surface::digest_lines(&solid_surface::test_lines_from_paths(root, &rs_paths));
        fs::create_dir_all(root.join("tests")).unwrap();
        fs::write(
            root.join("tests/solid.toml"),
            format!("[[solid]]\nfile = \"components/alpha/src/lib.rs\"\nsource = \"{source}\"\ntests = \"{tests}\"\nchanges = 3\n"),
        )
        .unwrap();
    };

    write_combined_solid(&root);
    let (_, mismatches) = solid_surface::surface_check(&root).unwrap();
    assert_eq!(mismatches, 0, "surface_check must include tests/components/alpha");

    components::record(&root, "alpha", "rustc 1", &pass_run()).unwrap();
    components::record(&root, "beta", "rustc 1", &pass_run()).unwrap();
    assert!(stale_names(&root).is_empty());

    let alpha_hash = components::hash(&root, "alpha", "rustc 1").unwrap();
    assert!(alpha_hash.files.iter().any(|(k, _)| k == "tests/z.rs"));
    assert!(alpha_hash.files.iter().any(|(k, _)| k == "tests/components/alpha/a.rs"));
    assert!(alpha_hash.files.iter().any(|(k, _)| k == "tests/components/alpha/fixtures/data.txt"));

    // Held edit + updated solid.toml with combined test digest -> only alpha stale, beta stays valid.
    fs::write(root.join("components/alpha/src/lib.rs"), &held_edit).unwrap();
    write_combined_solid(&root);
    assert_eq!(stale_names(&root), ["alpha"]);
    components::record(&root, "alpha", "rustc 1", &pass_run()).unwrap();
    assert!(stale_names(&root).is_empty());

    // Editing a test under tests/components/alpha/ invalidates alpha receipt AND solid surface digest (so beta stale too).
    fs::write(ext_dir.join("a.rs"), "#[test]\nfn a() { assert_eq!(alpha::pick(2), 3); }\n").unwrap();
    let stale = components::verify_stale(&root, "rustc 1").unwrap();
    let names: Vec<&str> = stale.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["alpha", "beta"]);
    assert!(stale[0].1.iter().any(|m| m.contains("tests/components/alpha/a.rs changed")), "{stale:?}");
    let (_, mismatches) = solid_surface::surface_check(&root).unwrap();
    assert_eq!(mismatches, 1);

    // Re-record with current test digest, then edit fixture -> alpha stale.
    write_combined_solid(&root);
    components::record(&root, "alpha", "rustc 1", &pass_run()).unwrap();
    components::record(&root, "beta", "rustc 1", &pass_run()).unwrap();
    fs::write(ext_dir.join("fixtures/data.txt"), "v2\n").unwrap();
    let stale = components::verify_stale(&root, "rustc 1").unwrap();
    assert_eq!(stale.len(), 2);
    assert!(stale[0].1.iter().any(|m| m.contains("tests/components/alpha/fixtures/data.txt changed")), "{stale:?}");
}

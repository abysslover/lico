//! Tests for runner hygiene: closed child stdin (EOF), per-run temp-dir precedence
//! (`LICO_JOB_TMP` > `private/gate.toml` `job_tmp` > inherited `TMPDIR`), and automatic
//! cleanup of per-run temp subdirectories on success, failure, spawn error, and panic.

use lico_xtask::{components, runner};
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("runner-hygiene").join(name);
    #[cfg(unix)]
    if dir.exists() {
        let _ = Command::new("chmod").args(["-R", "u+rwX"]).arg(&dir).status();
    }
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

fn component(root: &Path, name: &str, source: &str) {
    let dir = root.join("components").join(name);
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(
        dir.join("Cargo.toml"),
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[package.metadata.lico]\npurpose = \"a runner hygiene test component\"\nspec = \"SPEC.md\"\ndepends = []\nexternal = []\nbudget = {{ mib = 256, seconds = 30 }}\n"
        ),
    )
    .unwrap();
    fs::write(dir.join("SPEC.md"), "# spec\n").unwrap();
    fs::write(dir.join("src/lib.rs"), source).unwrap();
}

fn write_gate_toml(root: &Path, body: &str) {
    let private = root.join("private");
    fs::create_dir_all(&private).unwrap();
    fs::write(private.join("gate.toml"), body).unwrap();
}

fn dir_entries(dir: &Path) -> Vec<PathBuf> {
    match fs::read_dir(dir) {
        Ok(rd) => rd.flatten().map(|e| e.path()).collect(),
        Err(_) => Vec::new(),
    }
}

#[test]
fn job_tmp_precedence_prefers_env_then_gate_toml_then_tmpdir() {
    let root = workspace("precedence-unit");
    let env_dir = root.join("from-env");
    let gate_dir = root.join("from-gate");
    let inherited_dir = root.join("from-tmpdir");

    // 1. No env, no gate.toml, no inherited -> std::env::temp_dir()
    assert_eq!(runner::resolve_job_tmp_from(&root, None, None), std::env::temp_dir());

    // 2. Empty inherited falls back to std::env::temp_dir()
    assert_eq!(runner::resolve_job_tmp_from(&root, Some(OsStr::new("")), Some(OsStr::new("   "))), std::env::temp_dir());

    // 3. Inherited TMPDIR used when LICO_JOB_TMP and gate.toml are absent
    assert_eq!(runner::resolve_job_tmp_from(&root, None, Some(inherited_dir.as_os_str())), inherited_dir);

    // 4. Malformed or empty gate.toml falls through to inherited TMPDIR
    write_gate_toml(&root, "not valid = [ toml\n");
    assert_eq!(runner::resolve_job_tmp_from(&root, None, Some(inherited_dir.as_os_str())), inherited_dir);
    write_gate_toml(&root, "job_tmp = \"   \"\n");
    assert_eq!(runner::resolve_job_tmp_from(&root, None, Some(inherited_dir.as_os_str())), inherited_dir);

    // 5. gate.toml job_tmp overrides inherited TMPDIR (both double- and single-quoted, with comments)
    write_gate_toml(&root, &format!("job_tmp = \"{}\" # fast disk\n", gate_dir.display()));
    assert_eq!(runner::resolve_job_tmp_from(&root, None, Some(inherited_dir.as_os_str())), gate_dir);
    assert_eq!(runner::resolve_job_tmp_from(&root, Some(OsStr::new("")), Some(inherited_dir.as_os_str())), gate_dir);
    assert_eq!(runner::resolve_job_tmp_from(&root, Some(OsStr::new("  ")), Some(inherited_dir.as_os_str())), gate_dir);
    write_gate_toml(&root, &format!("job_tmp = '{}'\n", gate_dir.display()));
    assert_eq!(runner::resolve_job_tmp_from(&root, None, Some(inherited_dir.as_os_str())), gate_dir);

    // 6. LICO_JOB_TMP overrides both gate.toml and inherited TMPDIR
    assert_eq!(runner::resolve_job_tmp_from(&root, Some(env_dir.as_os_str()), Some(inherited_dir.as_os_str())), env_dir);
}

#[test]
fn job_tmp_dir_allocates_unique_short_subdirs_and_drops_on_panic() {
    let base = scratch("drop-on-panic");
    let first_path = {
        let a = runner::JobTmpDir::create(&base).unwrap();
        let b = runner::JobTmpDir::create(&base).unwrap();
        assert_ne!(a.path(), b.path());
        assert_eq!(a.path().parent(), Some(base.as_path()));
        let name = a.path().file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with("lx-") && name.len() <= 20, "unexpected subdir name: {name}");
        assert!(a.path().is_dir() && b.path().is_dir());
        a.path().to_path_buf()
    };
    assert!(!first_path.exists(), "subdir must be removed on normal drop");
    assert!(dir_entries(&base).is_empty(), "base must have no leftovers: {:?}", dir_entries(&base));

    let leaked = std::sync::Mutex::new(None::<PathBuf>);
    let caught = std::panic::catch_unwind(|| {
        let d = runner::JobTmpDir::create(&base).unwrap();
        let ro_dir = d.path().join("readonly");
        fs::create_dir(&ro_dir).unwrap();
        let ro_file = ro_dir.join("file");
        fs::write(&ro_file, "x").unwrap();
        #[cfg(unix)]
        {
            use lico_os::unix::fs::PermissionsExt;
            fs::set_permissions(&ro_file, fs::Permissions::from_mode(0o400)).unwrap();
            fs::set_permissions(&ro_dir, fs::Permissions::from_mode(0o500)).unwrap();
        }
        *leaked.lock().unwrap() = Some(d.path().to_path_buf());
        panic!("boom");
    });
    assert!(caught.is_err());
    let panicked_path = leaked.into_inner().unwrap().unwrap();
    assert!(!panicked_path.exists(), "subdir must be removed on panic unwind");
    assert!(dir_entries(&base).is_empty(), "base must have no leftovers after panic: {:?}", dir_entries(&base));
}

#[test]
fn runner_creates_and_removes_per_run_tmpdir_on_success_failure_and_spawn_error() {
    let root = workspace("per-run-lifecycle");
    let gate_base = root.join("job-base");
    write_gate_toml(&root, &format!("job_tmp = \"{}\"\n", gate_base.display()));
    component(&root, "okcomp", "");
    component(&root, "failcomp", "");
    component(&root, "misscomp", "");
    let all = components::discover(&root).unwrap();
    let ok_c = all.iter().find(|c| c.name == "okcomp").unwrap();
    let fail_c = all.iter().find(|c| c.name == "failcomp").unwrap();
    let miss_c = all.iter().find(|c| c.name == "misscomp").unwrap();

    let bins_dir = scratch("per-run-bins");
    let ok_marker = bins_dir.join("ok.marker");
    let fail_marker = bins_dir.join("fail.marker");
    let ok_bin = bins_dir.join("ok_bin");
    let fail_bin = bins_dir.join("fail_bin");

    lico_testkit::stand_in(
        &ok_bin,
        &format!(
            "#!/bin/sh\nset -eu\nprintf '%s' \"$TMPDIR\" > '{}'\necho hi > \"$TMPDIR/artifact\"\ntest -d \"$TMPDIR\"\necho 'test result: ok. 1 passed; 0 failed; 0 ignored'\n",
            ok_marker.display()
        ),
    );
    lico_testkit::stand_in(
        &fail_bin,
        &format!(
            "#!/bin/sh\nset -eu\nprintf '%s' \"$TMPDIR\" > '{}'\nmkdir -p \"$TMPDIR/ro\"\necho bad > \"$TMPDIR/ro/leftover\"\nchmod 0400 \"$TMPDIR/ro/leftover\"\nchmod 0500 \"$TMPDIR/ro\"\necho 'test failed_case ... FAILED'\necho 'test result: FAILED. 0 passed; 1 failed; 0 ignored'\nexit 1\n",
            fail_marker.display()
        ),
    );

    let mut bins = BTreeMap::new();
    bins.insert("okcomp".to_string(), vec![ok_bin.to_string_lossy().into_owned()]);
    bins.insert("failcomp".to_string(), vec![fail_bin.to_string_lossy().into_owned()]);
    bins.insert("misscomp".to_string(), vec![bins_dir.join("does-not-exist").to_string_lossy().into_owned()]);

    let expected_base = if std::env::var_os("LICO_JOB_TMP").is_some_and(|v| !v.is_empty()) {
        PathBuf::from(std::env::var_os("LICO_JOB_TMP").unwrap())
    } else {
        gate_base.clone()
    };

    let outcomes = runner::run_compiled_many(&[ok_c, fail_c, miss_c], &bins, 0.1, 1);
    assert_eq!(outcomes.len(), 3);

    let r_ok = outcomes.iter().find(|o| o.name == "okcomp").unwrap().result.as_ref().unwrap();
    assert_eq!((r_ok.passed, r_ok.failed), (1, 0));
    let ok_tmp = PathBuf::from(fs::read_to_string(&ok_marker).unwrap());
    assert_eq!(ok_tmp.parent(), Some(expected_base.as_path()), "ok TMPDIR={} not under {}", ok_tmp.display(), expected_base.display());
    assert!(!ok_tmp.exists(), "ok per-run TMPDIR must be removed: {}", ok_tmp.display());

    let r_fail = outcomes.iter().find(|o| o.name == "failcomp").unwrap().result.as_ref().unwrap();
    assert_eq!((r_fail.passed, r_fail.failed), (0, 1));
    let fail_tmp = PathBuf::from(fs::read_to_string(&fail_marker).unwrap());
    assert_eq!(fail_tmp.parent(), Some(expected_base.as_path()), "fail TMPDIR={} not under {}", fail_tmp.display(), expected_base.display());
    assert!(!fail_tmp.exists(), "fail per-run TMPDIR must be removed: {}", fail_tmp.display());
    assert_ne!(ok_tmp, fail_tmp, "each test binary run must get a unique TMPDIR");

    let r_miss = &outcomes.iter().find(|o| o.name == "misscomp").unwrap().result;
    assert!(r_miss.is_err(), "missing executable must return Err");

    if expected_base == gate_base {
        assert!(dir_entries(&gate_base).is_empty(), "gate base must have no leftover dirs: {:?}", dir_entries(&gate_base));
    }
}

#[test]
fn xtask_cli_closes_child_stdin_and_respects_job_tmp_precedence() {
    let root = workspace("cli-hygiene");
    let marker = root.join("child.marker");
    component(
        &root,
        "probe",
        &format!(
            r#"#[test]
fn checks_stdin_and_tmpdir() {{
    use std::io::Read;
    let mut buf = Vec::new();
    std::io::stdin().read_to_end(&mut buf).unwrap();
    assert!(buf.is_empty(), "child stdin must be closed (EOF), got {{buf:?}}");
    let tmp = std::env::var("TMPDIR").expect("TMPDIR must be set");
    std::fs::write("{}", &tmp).unwrap();
    std::fs::write(std::path::Path::new(&tmp).join("temp.dat"), "ok").unwrap();
}}
"#,
            marker.display()
        ),
    );
    let target = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("runner-hygiene-target");
    let bin = env!("CARGO_BIN_EXE_xtask");
    let env_base = root.join("env-base");
    let gate_base = root.join("gate-base");
    let inherited_base = root.join("inherited-base");
    write_gate_toml(&root, &format!("job_tmp = \"{}\"\n", gate_base.display()));

    let run_case = |lico_job_tmp: Option<&Path>, inherited_tmpdir: &Path, expected_base: &Path, label: &str| {
        let _ = fs::remove_file(&marker);
        let mut cmd = Command::new(bin);
        cmd.args(["test", "probe", "--root"]).arg(&root).env("CARGO_TARGET_DIR", &target).env("TMPDIR", inherited_tmpdir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        match lico_job_tmp {
            Some(dir) => {
                cmd.env("LICO_JOB_TMP", dir);
            }
            None => {
                cmd.env_remove("LICO_JOB_TMP");
            }
        }
        let mut child = cmd.spawn().unwrap();
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(b"should-not-reach-child\n");
        }
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{label}: stdout={}\nstderr={}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        let used = PathBuf::from(fs::read_to_string(&marker).unwrap());
        assert_eq!(used.parent(), Some(expected_base), "{label}: child TMPDIR={} not under {}", used.display(), expected_base.display());
        assert!(!used.exists(), "{label}: per-run subdir was not removed: {}", used.display());
        assert!(dir_entries(expected_base).is_empty(), "{label}: leftovers in {}: {:?}", expected_base.display(), dir_entries(expected_base));
    };

    // Case 1: LICO_JOB_TMP beats private/gate.toml and TMPDIR
    run_case(Some(&env_base), &inherited_base, &env_base, "env-wins");

    // Case 2: private/gate.toml job_tmp beats TMPDIR when LICO_JOB_TMP is absent
    run_case(None, &inherited_base, &gate_base, "gate-wins");

    // Case 3: inherited TMPDIR is used when LICO_JOB_TMP and private/gate.toml are absent
    fs::remove_file(root.join("private/gate.toml")).unwrap();
    run_case(None, &inherited_base, &inherited_base, "tmpdir-wins");
}

#[test]
fn compile_args_overrides_lico_core_opt_level_only_with_gate_profile() {
    let root = workspace("compile-args-gate");
    component(&root, "alpha", "pub fn ok() {}\n");
    let all = components::discover(&root).unwrap();
    let alpha = all.iter().find(|c| c.name == "alpha").unwrap();
    let target = root.join("target");

    let plain: Vec<String> = runner::compile_args(&root, &[alpha], &target).into_iter().map(|s| s.to_string_lossy().into_owned()).collect();
    assert!(!plain.iter().any(|a| a == "--profile"), "unexpected --profile: {plain:?}");
    assert!(!plain.iter().any(|a| a.contains("lico-core.opt-level=0")), "unexpected override: {plain:?}");

    let cargo_toml = fs::read_to_string(root.join("Cargo.toml")).unwrap();
    fs::write(root.join("Cargo.toml"), format!("{cargo_toml}\n[profile.gate]\ninherits = \"dev\"\nopt-level = 0\n")).unwrap();
    let gated: Vec<String> = runner::compile_args(&root, &[alpha], &target).into_iter().map(|s| s.to_string_lossy().into_owned()).collect();
    let pair: Vec<&str> = gated.iter().map(String::as_str).collect();
    assert!(pair.windows(2).any(|w| w == ["--profile", "gate"]), "missing --profile gate: {gated:?}");
    assert!(pair.windows(2).any(|w| w == ["--config", "profile.gate.package.lico-core.opt-level=0"]), "missing opt-level=0 override: {gated:?}");
}

#[test]
fn a_component_gets_a_home_of_its_own_with_nothing_of_the_person_in_it() {
    let root = workspace("own-home");
    component(&root, "homely", "#[test]\nfn it_is_empty() {\n    let home = std::path::PathBuf::from(std::env::var(\"HOME\").unwrap());\n    assert!(home.starts_with(std::env::var(\"LICO_JOB_TMP\").unwrap()) && std::fs::read_dir(&home).unwrap().count() == 0, \"{}\", home.display());\n    assert!(!home.starts_with(std::env::var(\"TMPDIR\").unwrap()) && std::env::var_os(\"CODEX_HOME\").is_none());\n}\n");
    let jobs = root.join("jobs");
    let done = std::process::Command::new(env!("CARGO_BIN_EXE_xtask")).args(["test", "homely"]).current_dir(&root).env("LICO_JOB_TMP", &jobs).env("CODEX_HOME", "/theirs").output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr));
    assert!(done.status.success() && said.contains("homely: 1 passed, 0 failed"), "{said}");
    assert_eq!(dir_entries(&jobs), Vec::<PathBuf>::new(), "both folders are gone again");
}

//! What is read of what cargo printed, and what cargo is called with.
use super::*;

struct TempGuard(PathBuf);

impl TempGuard {
    fn create(prefix: &str) -> Self {
        let dir = runner::JobTmpDir::create(&std::env::temp_dir()).unwrap();
        let path = dir.path().join(prefix);
        std::mem::forget(dir);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempGuard {
    fn drop(&mut self) {
        if let Some(parent) = self.0.parent() {
            if parent.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("lx-")) {
                runner::remove_job_tmp(parent);
                return;
            }
        }
        runner::remove_job_tmp(&self.0);
    }
}

#[test]
fn only_what_cargo_says_of_a_test_is_a_change_noticed() {
    let died = "error: test failed, to rerun pass `-p lico-tiny --lib`\n\nCaused by:\n  process didn't exit successfully: `tiny-0f` (signal: 6, SIGABRT: process abort signal)\n";
    let noticed = |said: &str| (End::Noticed, said.to_string());
    for (code, out, end) in [
        (0, "test tests::a ... ok\n\ntest result: ok. 1 passed; 0 failed\n".to_string(), (End::Survived, String::new())),
        (101, "test tests::a ... FAILED\ntest tests::b ... ok\n\ntest result: FAILED. 1 passed; 1 failed\n\nerror: test failed, to rerun pass `--lib`\n".into(), noticed("tests::a")),
        (101, "test a ... FAILED\ntest b ... FAILED\ntest c ... FAILED\ntest d ... FAILED\n".into(), noticed("a, b, c")),
        (101, format!("running 2 tests\n\nthread 'tests::a' has overflowed its stack\n{died}"), noticed("a test program died")),
        (101, "error: doctest failed, to rerun pass `-p lico-tiny --doc`\n".into(), noticed("a test program died")),
        (101, format!("running 2 tests\ntest tests::roomy ... memory allocation of 1073741824 bytes failed\ntest tests::strict ... {died}"), noticed("a test program died")),
    ] {
        assert_eq!(end_of(code, &out), end, "{out}");
    }
    assert_eq!(end_of(101, "error[E0308]: mismatched types\nerror: could not compile `lico-tiny` (lib test) due to 1 previous error\n").0, End::NoBuild);
    let no_space = "error: failed to write `target/x`\n\nCaused by:\n  No space left on device (os error 28)\n";
    for out in [no_space, "error: package ID specification `lico-tiny` did not match any packages\n", ""] {
        assert_eq!(end_of(101, out).0, End::Unknown, "a run that ended for a reason that is no test is never a change noticed");
    }
    assert_eq!(end_of(97, "cage: Landlock: Operation not permitted\n").0, End::Unknown, "a cage that could not be made says nothing of the tests");
    assert_eq!(end_of(1, &"é".repeat(700)).1, "é".repeat(600), "the end of what was said");
}

#[test]
fn the_tests_that_ended_are_read_by_the_program_they_are_in() {
    let printed = "     Running unittests src/lib.rs (target/gate/deps/lico_tiny-0f)\n\nrunning 3 tests\ntest tests::one ... ok\ntest tests::two ... FAILED\ntest tests::three ... \n     Running tests/contract.rs (target/gate/deps/contract-4a)\n\nrunning 1 test\n   Doc-tests lico_tiny\ntest src/lib.rs - f (line 3) ... ok\n";
    let set = |names: &[&str]| names.iter().map(|name| name.to_string()).collect::<BTreeSet<_>>();
    let wanted = [("unittests src/lib.rs", set(&["tests::one", "tests::two"])), ("tests/contract.rs", set(&[])), ("lico_tiny", set(&["src/lib.rs - f (line 3)"]))];
    assert_eq!(reported(printed), wanted.map(|(name, tests)| (name.to_string(), tests)).into());
}

#[test]
fn the_time_of_the_tests_is_what_each_program_says_of_its_own() {
    let line = |n: u32, seconds: &str| format!("test result: ok. {n} passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in {seconds}s\n");
    let out = format!("     Running unittests src/lib.rs (target/gate/deps/lico_tiny-0f)\n{}     Running tests/contract.rs (target/gate/deps/contract-4a)\n{}", line(4, "0.25"), line(2, "1.50"));
    assert_eq!(test_seconds(&out, 99.0), 1.75);
    assert_eq!(test_seconds("no summary line here\n", 4.2), 4.2);
}

#[test]
fn the_profile_of_the_gate_is_asked_for_only_in_a_tree_that_has_it() {
    let at = TempGuard::create("solid-args");
    for (name, manifest, gate) in [("plain", "[workspace]\nmembers = []\n", false), ("gated", "[workspace]\n[profile.gate]\nopt-level = 0\n", true)] {
        let tree = at.path().join(name);
        fs::create_dir_all(&tree).unwrap();
        fs::write(tree.join("Cargo.toml"), manifest).unwrap();
        let args = arguments(&Run { tree: &tree, place: Path::new("p"), package: "lico-a", limit: 30.0, only: &["--lib"] }).join(" ");
        let profile = if gate { "--profile gate --config profile.gate.package.lico-core.opt-level=0 " } else { "" };
        assert_eq!(args, format!("test --offline {profile}-p lico-a --lib --target-dir p/target"));
    }
}

#[test]
fn the_cage_is_given_no_place_of_the_person_and_none_is_made_without_its_two_limits() {
    let at = TempGuard::create("solid-env");
    let at = at.path();
    let bin = at.join("bin");
    fs::create_dir_all(&bin).unwrap();
    lico_testkit::stand_in(&bin.join("rustc"), "#!/bin/sh\necho 'host: my-host'\n");
    lico_testkit::stand_in(&bin.join("prlimit"), "");
    lico_testkit::stand_in(&bin.join("setsid"), "");
    let mut own: Env = [("PATH", bin.to_str().unwrap()), ("HOME", "/h"), ("LANG", "C"), ("DISPLAY", ":0"), ("DBUS_SESSION_BUS_ADDRESS", "unix:"), ("A_KEY", "k"), ("RUSTFLAGS", "-g"), ("XDG_RUNTIME_DIR", "/r")].map(|(n, v)| (n.to_string(), v.to_string())).into();
    let env = Caged::new(at, &own, 7, Path::new("cage")).unwrap().env(Path::new("/s"));
    let wanted: Env = [
        ("PATH", bin.to_str().unwrap()), ("LANG", "C"), ("HOME", "/s/home"), ("TMPDIR", "/s/tmp"), ("XDG_RUNTIME_DIR", "/s/run"), ("CARGO_NET_OFFLINE", "true"), ("CARGO_HOME", "/h/.cargo"), ("RUSTUP_HOME", "/h/.rustup"),
        ("CARGO_TARGET_MY_HOST_RUNNER", "setsid -w prlimit --data=7"),
    ].map(|(n, v)| (n.to_string(), v.to_string())).into();
    assert_eq!(env, wanted);
    fs::create_dir_all(at.join("private/cargo-home")).unwrap();
    own.insert("CARGO_HOME".into(), "/mine".into());
    assert_eq!(Caged::new(at, &own, 7, Path::new("cage")).unwrap().env(Path::new("/s"))["CARGO_HOME"], at.join("private/cargo-home").display().to_string());
    for gone in ["prlimit", "setsid", "rustc"] {
        fs::rename(bin.join(gone), at.join(gone)).unwrap();
        assert!(Caged::new(at, &own, 7, Path::new("cage")).unwrap_err().starts_with("the measure needs"), "{gone}");
        fs::rename(at.join(gone), bin.join(gone)).unwrap();
    }
}

#[test]
fn cargo_test_uses_short_job_tmp_for_long_build_root_and_cleans_up() {
    let at = TempGuard::create("solid-long-root");
    let root = at.path().join("tree");
    let bin = at.path().join("bin");
    // When running inside `cargo xtask gate`, TMPDIR is already a per-job `lx-*` folder;
    // step up one level so we don't double-nest `lx-*/lx-*/scratch/tmp` past `LONGEST`.
    let raw_tmp = std::env::temp_dir();
    let job_base = if raw_tmp.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("lx-")) {
        raw_tmp.parent().map(Path::to_path_buf).unwrap_or(raw_tmp)
    } else {
        raw_tmp
    };
    let long_place = at.path().join("long_build_root_".repeat(5)).join("place0");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&long_place).unwrap();
    lico_testkit::stand_in(&bin.join("rustc"), "#!/bin/sh\necho 'host: my-host'\n");
    lico_testkit::stand_in(&bin.join("prlimit"), "");
    lico_testkit::stand_in(&bin.join("setsid"), "");
    let fake_cage = bin.join("fake-cage");
    let seen = at.path().join("seen");
    lico_testkit::stand_in(
        &fake_cage,
        &format!("#!/bin/sh\nprintf '%s\\n%s\\n' \"$TMPDIR\" \"$*\" > '{}'\n", seen.display()),
    );
    let own: Env = [
        ("PATH", bin.to_str().unwrap()),
        ("HOME", "/h"),
        ("LICO_JOB_TMP", job_base.to_str().unwrap()),
    ]
    .map(|(n, v)| (n.to_string(), v.to_string()))
    .into();
    let caged = Caged::new(&root, &own, 7, &fake_cage).unwrap();
    let ran = cargo_test(&caged, &Run { tree: &root, place: &long_place, package: "lico-a", limit: 5.0, only: &[] }).unwrap();
    assert_eq!(ran.end, End::Survived, "{ran:?}");
    let out = fs::read_to_string(&seen).unwrap();
    let mut lines = out.lines();
    let tmpdir = lines.next().unwrap();
    let args = lines.next().unwrap();
    assert!(tmpdir.len() <= runner::LONGEST, "TMPDIR too long for sun_path ({}): {tmpdir}", tmpdir.len());
    assert!(tmpdir.starts_with(job_base.to_str().unwrap()) && tmpdir.ends_with("/scratch/tmp"), "{tmpdir}");
    let scratch_dir = Path::new(tmpdir).parent().unwrap();
    assert!(args.contains(&format!("--write {}", scratch_dir.display())), "{args}");
    assert!(!scratch_dir.parent().unwrap().exists(), "JobTmpDir must be removed on return");

    let too_long_base = at.path().join("x".repeat(runner::LONGEST));
    let own_long: Env = [
        ("PATH", bin.to_str().unwrap()),
        ("HOME", "/h"),
        ("LICO_JOB_TMP", too_long_base.to_str().unwrap()),
    ]
    .map(|(n, v)| (n.to_string(), v.to_string()))
    .into();
    let caged_long = Caged::new(&root, &own_long, 7, &fake_cage).unwrap();
    let err = cargo_test(&caged_long, &Run { tree: &root, place: &long_place, package: "lico-a", limit: 5.0, only: &[] }).unwrap_err();
    assert!(err.contains("too long for the path of a socket"), "{err}");
    assert_eq!(fs::read_dir(&too_long_base).unwrap().count(), 0, "JobTmpDir must be cleaned on length error too");
}

//! The gate of a commit on a small tree of its own: a program, a host without tests, a stand-in engine and a stage whose tests do what each case needs. Everything is built and run as in the real one.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const XTASK: &str = env!("CARGO_BIN_EXE_xtask");
const GREEN: &str = "#[test]\nfn the_program_runs() {\n    let bin = std::env::var(\"LICO_BIN\").unwrap();\n    assert!(std::process::Command::new(bin).output().unwrap().status.success());\n}\n";
/// The program says the commit that the test wrote down, as the real one says its own.
const PROGRAM: &str = "fn main() {\n    let said = std::fs::read_to_string(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/../private/commit\")).unwrap();\n    println!(\"lico 1.0.0 (commit {}, build 1)\", said.trim());\n}\n\n#[test]\nfn of_the_program_itself() {}\n";

struct Small {
    root: PathBuf,
    /// Short, for the paths of sockets.
    jobs: PathBuf,
}

impl Small {
    fn new(name: &str) -> Small {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("gate_{name}"));
        // the folder of the job this test is part of, which its keeper takes away; elsewhere that may be too long for a socket
        let jobs = std::env::temp_dir().join(format!("g-{name}"));
        let jobs = if jobs.as_os_str().len() <= 40 { jobs } else { PathBuf::from(format!("/tmp/lxg-{}-{name}", std::process::id())) };
        let _ = std::fs::remove_dir_all(&root);
        let small = Small { root, jobs };
        let members = [("lico", "lico"), ("host", "lico-host"), ("engine", "lico-fake-engine"), ("stage", "lico-stage")];
        let list: Vec<String> = members.iter().map(|(folder, _)| format!("\"{folder}\"")).collect();
        small.write("Cargo.toml", &format!("[workspace]\nresolver = \"2\"\nmembers = [{}]\n\n[profile.gate]\ninherits = \"dev\"\ndebug = false\n", list.join(", ")));
        for (folder, name) in members {
            small.write(&format!("{folder}/Cargo.toml"), &format!("[package]\nname = \"{name}\"\nversion = \"1.0.0\"\nedition = \"2021\"\n"));
        }
        small.write("lico/src/main.rs", PROGRAM);
        small.write("host/src/lib.rs", "pub const NAME: &str = \"host\";\n");
        small.write("engine/src/main.rs", "fn main() {}\n");
        small.write("stage/tests/all.rs", GREEN);
        small.write(".gitignore", "/private/\n");
        small.write("tests/files.toml", "[release]\nfiles = [\"Cargo.lock\"]\n");
        small.write("tests/budget.toml", "default_s = 5\ncold_run_s = 100\npeak_rss_mib = 500\nbuild_peak_rss_mib = 3000\njob_s = 60\nbuild_jobs = 2\n[threads]\nlico-stage = 2\n");
        assert!(Command::new("cargo").args(["generate-lockfile", "--offline"]).current_dir(&small.root).output().unwrap().status.success());
        small.git(&["init", "-q"]);
        small.git(&["config", "user.name", "x"]);
        small.git(&["config", "user.email", "x@example.invalid"]);
        small.commit();
        small
    }

    fn write(&self, file: &str, text: &str) {
        let file = self.root.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        // the run that this test is part of has a bench of its own
        for name in ["LICO_BUILD_ROOT", "LICO_BUILD_PROFILE", "LICO_BIN", "LICO_STAGE_FOLDERS", "RUSTC_BOOTSTRAP", "CARGO_TARGET_DIR", "RUSTFLAGS", "GIT_DIR", "GIT_INDEX_FILE", "GIT_WORK_TREE", "GIT_PREFIX"] {
            command.env_remove(name);
        }
        command.current_dir(&self.root).env("LICO_JOB_TMP", &self.jobs);
        command
    }

    fn git(&self, args: &[&str]) -> Output {
        self.command("git").args(args).output().unwrap()
    }

    fn commit(&self) {
        self.git(&["add", "-A"]);
        let done = self.git(&["-c", "core.hooksPath=/dev/null", "commit", "-q", "-m", "x"]);
        assert!(done.status.success(), "{done:?}");
        self.names_its_commit();
    }

    /// The program says the commit it was built from.
    fn names_its_commit(&self) {
        self.write("private/commit", &String::from_utf8(self.git(&["rev-parse", "--short=7", "HEAD"]).stdout).unwrap());
    }

    /// The end of `cargo xtask WORDS` and all it said.
    fn xtask(&self, words: &[&str]) -> (i32, String) {
        let done = self.command(XTASK).args(words).output().unwrap();
        (done.status.code().unwrap_or(-1), String::from_utf8_lossy(&done.stdout).into_owned() + &String::from_utf8_lossy(&done.stderr))
    }

    /// The gate with these tests of the stage, committed.
    fn staged(&self, tests: &str) -> (i32, String) {
        self.write("stage/tests/all.rs", tests);
        self.commit();
        self.xtask(&["gate", "--staged"])
    }

    /// What the last run wrote down.
    fn summary(&self) -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(self.root.join("private/gate/summary.json")).unwrap()).unwrap()
    }

    fn built(&self) -> bool {
        self.root.join("private/build").exists()
    }
}

impl Drop for Small {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
        let _ = std::fs::remove_dir_all(&self.jobs);
    }
}

#[track_caller]
fn says(ran: &(i32, String), code: i32, words: &[&str]) {
    for word in words {
        assert!(ran.1.contains(word), "{word:?} is not said:\n{}", ran.1);
    }
    assert_eq!(ran.0, code, "{}", ran.1);
}

#[test]
fn a_good_tree_passes_and_every_package_with_tests_is_run() {
    let small = Small::new("good");
    let ran = small.staged("#[test]\nfn it_lives_a_while() { std::thread::sleep(std::time::Duration::from_millis(400)); }\n");
    says(&ran, 0, &["lico: 1 passed, 0 failed", "lico-stage: 1 passed, 0 failed", "test result: ok. 1 passed; 0 failed"]);
    let summary = small.summary();
    assert_eq!(summary["exit"], 0);
    assert_eq!((&summary["jobs"][0]["name"], &summary["jobs"][1]["name"]), (&"lico".into(), &"lico-stage".into()), "the host has no test here, and the stage is last");
    assert!(summary["jobs"][1]["peak_mib"].as_f64().unwrap() > 0.0 && summary["slowest"][0][1].is_number(), "{summary}");
    assert_eq!(std::fs::read_dir(&small.jobs).unwrap().count(), 0, "the folders of the jobs are gone");
    says(&small.xtask(&["stage", "it_lives"]), 0, &["test result: ok. 1 passed"]);
    says(&small.xtask(&["stage", "no_such_test"]), 1, &["no test ran"]);
}

#[test]
fn what_lies_here_otherwise_than_the_commit_takes_it_is_refused_before_anything_is_built() {
    let small = Small::new("staged");
    small.write("engine/src/main.rs", "fn main() { }\n");
    small.write("notes.txt", "x\n");
    says(&small.xtask(&["gate", "--staged"]), 1, &["engine/src/main.rs: it lies here otherwise", "notes.txt: it lies here otherwise"]);
    small.git(&["add", "-A"]);
    small.write("tests/files.toml", "[[apart]]\nfiles = \"notes.txt\"\nreason = \"a note\"\n");
    let ran = small.xtask(&["gate", "--staged"]);
    says(&ran, 1, &["tests/files.toml: it lies here otherwise"]);
    assert!(!ran.1.contains("engine/src/main.rs") && !small.built(), "{}", ran.1);
}

#[test]
fn the_hook_of_a_commit_is_held_to_the_files_of_that_commit() {
    let small = Small::new("hook");
    let hook = small.root.join(".git/hooks/pre-commit");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(&hook, format!("#!/bin/sh\nexec {XTASK} gate --staged\n")).unwrap();
    assert!(Command::new("chmod").arg("+x").arg(&hook).status().unwrap().success());
    small.write("engine/src/main.rs", "fn main() { }\n");
    small.write("host/src/lib.rs", "pub const NAME: &str = \"other\";\n");
    small.git(&["add", "-A"]);
    // git gives such a commit an index of its own, in which the other file is as before
    let one = small.git(&["commit", "-m", "one", "engine/src/main.rs"]);
    let said = String::from_utf8_lossy(&one.stderr).into_owned() + &String::from_utf8_lossy(&one.stdout);
    assert!(!one.status.success() && said.contains("host/src/lib.rs: it lies here otherwise"), "{said}");
    let both = small.git(&["commit", "-m", "both"]);
    assert!(both.status.success(), "{both:?}");
    // the same two ways when they take all that is changed: what is compared after the tests is that index too
    small.names_its_commit();
    small.write("engine/src/main.rs", "fn main() {}\n");
    let one = small.git(&["commit", "-m", "one", "engine/src/main.rs"]);
    assert!(one.status.success(), "{one:?}");
    small.names_its_commit();
    small.write("engine/src/main.rs", "fn main() { }\n");
    let every = small.git(&["commit", "-a", "-m", "every"]);
    assert!(every.status.success(), "{every:?}");
}

#[test]
fn a_tree_that_changes_while_its_tests_run_is_of_no_commit() {
    let small = Small::new("moving");
    assert!(!small.root.join("private/gate/summary.json").exists());
    let ran = small.staged("#[test]\nfn it_writes() { std::fs::write(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/../host/src/lib.rs\"), \"// other\\n\").unwrap(); }\n");
    says(&ran, 1, &["test result: ok. 1 passed", "the tree was changed while its tests ran"]);
    assert_eq!(small.summary()["exit"], 1);
    assert!(small.summary()["failed"][0].as_str().unwrap().contains("the tree was changed"));
}

#[test]
fn a_program_of_another_commit_and_a_warning_of_the_build_are_refused() {
    let small = Small::new("other");
    small.write("private/commit", "1234567\n");
    says(&small.xtask(&["stage"]), 1, &["is not the program of this tree", "commit 1234567"]);
    small.commit_named_dirty();
    says(&small.xtask(&["stage"]), 0, &["1 passed"]);
    small.write("engine/src/main.rs", "fn main() { let unused = 1; }\n");
    says(&small.xtask(&["stage"]), 1, &["warning(s) and none is allowed", "unused variable"]);
}

impl Small {
    /// The build says `-dirty` when a file differs from its commit, which is so for each run before a commit.
    fn commit_named_dirty(&self) {
        let head = String::from_utf8(self.git(&["rev-parse", "--short=7", "HEAD"]).stdout).unwrap();
        self.write("private/commit", &format!("{}-dirty\n", head.trim()));
    }
}

#[test]
fn a_test_that_fails_is_red_and_one_that_only_breaks_a_bound_is_told_apart() {
    let small = Small::new("red");
    says(&small.staged("#[test]\nfn it_fails() { panic!(\"because of this\"); }\n"), 1, &["it_fails", "because of this", "test result: FAILED. 0 passed; 1 failed"]);
    let leaves = "#[test]\nfn it_leaves() {\n    let at = std::path::Path::new(&std::env::var(\"LICO_STAGE_FOLDERS\").unwrap()).join(\"runs/run-1\");\n    std::fs::create_dir_all(at).unwrap();\n    std::process::Command::new(\"setsid\").args([\"sleep\", \"600\"]).spawn().unwrap();\n}\n";
    says(&small.staged(leaves), 3, &["test result: ok. 1 passed", "GUARD: lico-stage: left behind: the process", "sleep 600", "GUARD: lico-stage: left behind: the folder runs/run-1"]);
}

#[test]
fn a_run_over_its_time_or_its_memory_is_told_with_the_bound() {
    let small = Small::new("bounds");
    small.write("tests/budget.toml", "default_s = 1\ncold_run_s = 1\npeak_rss_mib = 60\nbuild_peak_rss_mib = 3000\njob_s = 3\nbuild_jobs = 2\n");
    let heavy = "#[test]\nfn it_is_slow_and_big() { let all = vec![1u8; 100 << 20]; std::thread::sleep(std::time::Duration::from_millis(1500)); assert_eq!(all[7], 1); }\n";
    says(&small.staged(heavy), 3, &["it_is_slow_and_big took ", " s, over its budget of 1 s", "over the bound of 60 MiB", "over the limit of 1 s for all of them"]);
    says(&small.staged("#[test]\nfn it_hangs() { loop { std::thread::sleep(std::time::Duration::from_secs(9)); } }\n"), 1, &["did not end within 3 s"]);
}

#[test]
fn a_package_whose_tests_do_not_build_is_red_and_the_others_are_run_and_told() {
    let small = Small::new("broken");
    small.write("host/src/lib.rs", "#[test]\nfn of_the_host() { no_such_name(); }\n");
    says(&small.staged(GREEN), 1, &["lico-host: cargo test -p lico-host", "no_such_name", "lico-stage: 1 passed, 0 failed"]);
    assert_eq!(small.summary()["exit"], 1);
}

#[test]
fn a_program_of_tests_that_ends_in_their_middle_and_a_byte_that_is_no_text_hide_nothing() {
    let small = Small::new("middle");
    says(&small.staged("#[test]\nfn it_ends_all() { std::process::exit(0); }\n"), 1, &["it ended before its tests did: it began 1 and told of 0"]);
    let raw = "#[test]\nfn it_writes_a_raw_byte() { std::process::Command::new(\"printf\").arg(\"\\\\377\\n\").status().unwrap(); }\n";
    says(&small.staged(raw), 0, &["lico-stage: 1 passed, 0 failed"]);
}

#[test]
fn two_runs_of_one_tree_go_one_after_the_other() {
    let small = Small::new("two");
    let marks = "#[test]\nfn it_is_alone() {\n    let at = concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/../private/here\");\n    std::fs::File::create_new(at).unwrap();\n    std::thread::sleep(std::time::Duration::from_millis(800));\n    std::fs::remove_file(at).unwrap();\n}\n";
    small.write("stage/tests/all.rs", marks);
    small.commit();
    let ran = std::thread::scope(|threads| [(); 2].map(|_| threads.spawn(|| small.xtask(&["stage"]))).map(|run| run.join().unwrap()));
    ran.iter().for_each(|ran| says(ran, 0, &["lico-stage: 1 passed"]));
    assert_eq!(ran.iter().filter(|ran| ran.1.contains("this one waits for it")).count(), 1, "{ran:?}");
}

#[test]
fn the_tests_run_against_the_program_as_it_is_released_when_that_is_asked() {
    let small = Small::new("release");
    let which = "#[test]\nfn it_is_released() { assert!(std::env::var(\"LICO_BIN\").unwrap().ends_with(\"/release/lico\") && std::env::var(\"LICO_BUILD_PROFILE\").unwrap() == \"release\"); }\n";
    small.write("stage/tests/all.rs", which);
    small.commit();
    says(&small.xtask(&["stage", "--release"]), 0, &["lico-stage: 1 passed"]);
    says(&small.xtask(&["stage"]), 1, &["it_is_released"]);
}

#[test]
fn a_build_over_its_memory_is_refused() {
    let small = Small::new("build");
    small.write("tests/budget.toml", "default_s = 9\ncold_run_s = 99\npeak_rss_mib = 900\nbuild_peak_rss_mib = 1\njob_s = 9\nbuild_jobs = 2\n");
    says(&small.staged(&format!("{GREEN}// built again\n")), 3, &["the build held", "over its bound of 1 MiB", "lico-stage: 1 passed, 0 failed"]);
}

#[test]
fn the_tests_get_a_home_of_their_own_with_nothing_of_the_person_in_it() {
    let small = Small::new("home");
    small.write("stage/tests/all.rs", "#[test]\nfn it_is_empty() {\n    let home = std::path::PathBuf::from(std::env::var(\"HOME\").unwrap());\n    assert!(home.starts_with(std::env::var(\"LICO_JOB_TMP\").unwrap()) && std::fs::read_dir(&home).unwrap().count() == 0, \"{}\", home.display());\n    assert!(std::env::var_os(\"CODEX_HOME\").is_none() && std::env::var_os(\"RUSTUP_HOME\").is_some());\n}\n");
    let done = small.command(XTASK).arg("stage").env("CODEX_HOME", "/theirs").output().unwrap();
    assert!(done.status.success(), "{done:?}");
}

#[test]
fn a_folder_whose_path_is_too_long_for_a_socket_is_refused_with_the_place_to_name_another() {
    let small = Small::new("long");
    let long = small.jobs.join("a_folder_with_a_name_that_is_much_too_long_for_it");
    let done = small.command(XTASK).arg("stage").env("LICO_JOB_TMP", &long).output().unwrap();
    let said = String::from_utf8_lossy(&done.stderr).into_owned();
    assert!(done.status.code() == Some(1) && said.contains("name a shorter folder as job_tmp in private/gate.toml"), "{said}");
}

#[test]
fn a_component_without_a_receipt_a_stray_file_and_a_change_of_the_release_are_told() {
    let small = Small::new("told");
    small.write("components/a/Cargo.toml", "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[package.metadata.lico]\npurpose = \"x\"\nspec = \"SPEC.md\"\ndepends = []\nexternal = []\n");
    small.write("components/a/src/lib.rs", "");
    small.write("stage/src/nobody.rs", "#[test]\nfn never_run() {}\n");
    small.git(&["add", "-A"]);
    says(&small.xtask(&["gate", "--staged"]), 1, &["cargo xtask test --stale --record", "stage/src/nobody.rs: no crate declares it", "components/a/Cargo.toml: the package is no member"]);
    assert!(!small.built());
    small.git(&["reset", "-q", "--hard"]);
    let lock = std::fs::read_to_string(small.root.join("Cargo.lock")).unwrap();
    small.write("Cargo.lock", &lock.replacen('#', "# changed\n#", 1));
    small.git(&["add", "-A"]);
    says(&small.xtask(&["gate", "--staged"]), 0, &["the bytes of the release may change (Cargo.lock): run `cargo xtask accept`"]);
}

#[test]
fn the_packages_of_the_real_tree_are_all_run() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let found = lico_xtask::gate::packages(&root).unwrap();
    for name in ["lico-host", "lico-gui", "lico-xtask"] {
        assert!(found.iter().any(|one| one == name), "{name}: {found:?}");
    }
    assert_eq!(found.last().map(String::as_str), Some("lico-stage"));
}

#[test]
fn gate_packages_finds_member_whose_tests_moved_under_tests_dir() {
    let dir = TempDir::new("gate_moved_tests_pkg");
    let root = &dir.0;
    std::fs::write(root.join("Cargo.toml"), "[workspace]\nresolver = \"2\"\nmembers = [\"src/host/hostd\", \"src/host/gui\", \"tools/xtask\"]\n").unwrap();
    for (dir_rel, name) in [("src/host/hostd", "lico-host"), ("src/host/gui", "lico-gui"), ("tools/xtask", "lico-xtask")] {
        let p = root.join(dir_rel);
        std::fs::create_dir_all(p.join("src")).unwrap();
        std::fs::write(p.join("Cargo.toml"), format!("[package]\nname = \"{name}\"\nversion = \"0.0.1\"\n")).unwrap();
        std::fs::write(p.join("src/lib.rs"), "pub fn f() {}\n").unwrap();
    }
    for test_rel in ["tests/host/hostd/unit/a.rs", "tests/host/gui/unit/b.rs", "tests/tools/xtask/unit/c.rs"] {
        let p = root.join(test_rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "#[test]\nfn ok() {}\n").unwrap();
    }
    assert_eq!(lico_xtask::gate::packages(root).unwrap(), ["lico-host", "lico-gui", "lico-xtask", "lico-stage"]);
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn build_root_prefers_env_then_gate_toml_then_default() {
    let dir = TempDir::new("gate_build_root_pref");
    let root = &dir.0;
    std::fs::create_dir_all(root.join("private")).unwrap();
    assert_eq!(lico_xtask::runner::resolve_build_root_from(root, None), root.join("private/build"));
    std::fs::write(root.join("private/gate.toml"), "build_root = \"/nvme/lico-build\"\n").unwrap();
    assert_eq!(lico_xtask::runner::resolve_build_root_from(root, None), PathBuf::from("/nvme/lico-build"));
    assert_eq!(lico_xtask::runner::resolve_build_root_from(root, Some(std::ffi::OsStr::new(""))), PathBuf::from("/nvme/lico-build"));
    assert_eq!(lico_xtask::runner::resolve_build_root_from(root, Some(std::ffi::OsStr::new("/env/build"))), PathBuf::from("/env/build"));
}

#[test]
fn gate_changed_skips_clean_tree_refuses_staged_and_filters_changed_ref() {
    let small = Small::new("changed");
    // Clean tree relative to HEAD: nothing to run, exits 0 without building.
    says(&small.xtask(&["gate", "--changed"]), 0, &["no changed files; nothing to run"]);
    assert!(!small.built());

    // --staged and --changed cannot be combined.
    says(&small.xtask(&["gate", "--staged", "--changed"]), 1, &["--staged and --changed cannot be combined"]);

    // Modify a doc file (uncommitted): maps to lico-stage tree:: only, skips lico and build_program.
    small.write("stage/tests/all.rs", "mod tree {\n    #[test]\n    fn checks_docs() {}\n}\nmod window {\n    #[test]\n    fn never_runs_for_docs() { panic!(\"should be filtered out\"); }\n}\n");
    small.commit();
    small.write("doc/note.md", "# note\n");
    small.write("tests/files.toml", "[[apart]]\nfiles = \"doc/**\"\nreason = \"docs\"\n[release]\nfiles = [\"Cargo.lock\"]\n");
    small.commit();
    small.write("doc/note.md", "# updated note\n");
    let ran = small.xtask(&["gate", "--changed"]);
    says(&ran, 0, &["stage_filter=[tree::]", "lico-stage: 1 passed, 0 failed"]);
    assert!(!ran.1.contains("lico: 1 passed"), "doc change must skip non-stage packages: {}", ran.1);

    // Passing explicit BASE (HEAD~1) picks up committed change in HEAD.
    small.commit();
    says(&small.xtask(&["gate", "--changed"]), 0, &["no changed files; nothing to run"]);
    let by_ref = small.xtask(&["gate", "--changed", "HEAD~1"]);
    says(&by_ref, 0, &["gate --changed (HEAD~1)", "stage_filter=[tree::]", "lico-stage: 1 passed, 0 failed"]);
}

#[test]
fn empty_bin_test_harnesses_are_skipped_without_running_empty_jobs() {
    let small = Small::new("empty_bin");
    // Add an extra bin target with zero tests to lico-stage; only the real test target should run.
    small.write("stage/Cargo.toml", "[package]\nname = \"lico-stage\"\nversion = \"1.0.0\"\nedition = \"2021\"\n[[bin]]\nname = \"helper-bin\"\npath = \"src/helper.rs\"\n");
    small.write("stage/src/helper.rs", "fn main() {}\n");
    small.write("stage/tests/all.rs", GREEN);
    small.commit();
    let ran = small.xtask(&["stage"]);
    says(&ran, 0, &["lico-stage: 1 passed, 0 failed"]);
    // Because helper-bin has 0 tests, only 1 runnable binary ran, so its log is lico-stage.log (not lico-stage_0 / lico-stage_1).
    assert!(small.root.join("private/gate/lico-stage.log").is_file());
    assert!(!small.root.join("private/gate/lico-stage_0.log").exists());
}

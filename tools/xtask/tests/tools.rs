//! Tests of the tools themselves (M15-P02), written before the tools: a graph with a cycle is refused, a changed file invalidates a receipt, an over-budget run is reported,
//! a clone build that differs is refused. The synthetic workspaces live under the target directory of the test run (CARGO_TARGET_TMPDIR), never in /tmp.

use lico_xtask::{accept, components, graph, runner, sha256, toml};
use std::fs;
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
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

/// A component with `cargo_deps` as path dependencies and `listed` as its manifest's `depends`.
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

fn problems_text(root: &Path) -> String {
    components::check(root).join("\n")
}

#[test]
fn sha256_gives_the_published_digests() {
    assert_eq!(sha256::hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(sha256::hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    let long = vec![b'a'; 1_000_000];
    assert_eq!(sha256::hex(&long), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
}

#[test]
fn the_toml_reader_reads_a_manifest_and_a_lock_file() {
    let v = toml::parse("# c\n[package]\nname = \"x\"\nversion = \"0.1.0\"\n[package.metadata.lico]\ndepends = [\"a\",\n  \"b\"]\nbudget = { mib = 256, seconds = 30 }\nflag = true\n[[pkg]]\nname = \"p\"\n[[pkg]]\nname = \"q\"\n").unwrap();
    assert_eq!(v["package"]["name"], "x");
    assert_eq!(v["package"]["metadata"]["lico"]["depends"][1], "b");
    assert_eq!(v["package"]["metadata"]["lico"]["budget"]["mib"], 256);
    assert_eq!(v["package"]["metadata"]["lico"]["flag"], true);
    assert_eq!(v["pkg"][1]["name"], "q");
}

#[test]
fn a_good_workspace_passes_the_check() {
    let root = workspace("good");
    component(&root, "a", &[], &[], "pub fn f() {}\n");
    component(&root, "b", &["a"], &["a"], "pub fn g() {}\n");
    assert_eq!(components::check(&root), Vec::<String>::new());
}

#[test]
fn a_cycle_between_components_is_refused_and_named() {
    let root = workspace("cycle");
    component(&root, "a", &["b"], &["b"], "");
    component(&root, "b", &["a"], &["a"], "");
    let text = problems_text(&root);
    assert!(text.contains("cycle") && text.contains('a') && text.contains('b'), "{text}");
}

#[test]
fn a_dependency_that_the_manifest_does_not_list_is_refused_and_so_is_a_listed_one_that_is_not_used() {
    let root = workspace("unlisted");
    component(&root, "a", &[], &[], "");
    component(&root, "b", &["a"], &[], "");
    assert!(problems_text(&root).contains("b depends on a in Cargo.toml but the manifest does not list it"), "{}", problems_text(&root));
    let root = workspace("unused");
    component(&root, "a", &[], &[], "");
    component(&root, "b", &[], &["a"], "");
    assert!(problems_text(&root).contains("b lists a but does not depend on it"), "{}", problems_text(&root));
}

#[test]
fn a_manifest_without_its_fields_or_its_spec_is_refused() {
    let root = workspace("fields");
    component(&root, "a", &[], &[], "");
    let manifest = root.join("components/a/Cargo.toml");
    let text = fs::read_to_string(&manifest).unwrap().replace("purpose = \"a test component\"\n", "");
    fs::write(&manifest, text).unwrap();
    assert!(problems_text(&root).contains("a: the manifest has no purpose"), "{}", problems_text(&root));
    let root = workspace("nospec");
    component(&root, "a", &[], &[], "");
    fs::remove_file(root.join("components/a/SPEC.md")).unwrap();
    assert!(problems_text(&root).contains("a: SPEC.md is missing"), "{}", problems_text(&root));
    for (said, refused) in [("seconds = 60", true), ("seconds = 31", true), ("mib = 257, seconds = 30", true), ("mib = 256, seconds = 30", false), ("mib = 64, seconds = 5", false)] {
        let root = workspace("ceiling");
        component(&root, "a", &[], &[], "");
        let manifest = root.join("components/a/Cargo.toml");
        let said = if said.starts_with("mib") { said.to_string() } else { format!("mib = 256, {said}") };
        fs::write(&manifest, fs::read_to_string(&manifest).unwrap().replace("mib = 256, seconds = 30", &said)).unwrap();
        assert_eq!(problems_text(&root).contains("over the limit of a component (256 MiB, 30 s)"), refused, "{said}: {}", problems_text(&root));
    }
}

#[test]
fn a_changed_file_invalidates_the_receipt_and_so_does_a_change_below() {
    let root = workspace("receipt");
    component(&root, "a", &[], &[], "pub fn f() {}\n");
    component(&root, "b", &["a"], &["a"], "pub fn g() {}\n");
    let run = runner::Run { passed: 3, failed: 0, ignored: 0, wall_s: 0.5, peak_mib: 12.0, compile_s: 1.0 };
    components::record(&root, "a", "rustc 1", &run).unwrap();
    components::record(&root, "b", "rustc 1", &run).unwrap();
    assert_eq!(components::verify(&root, "rustc 1"), Vec::<String>::new());
    // a build output and the receipt itself are not inputs
    fs::create_dir_all(root.join("components/a/target")).unwrap();
    fs::write(root.join("components/a/target/junk"), "x").unwrap();
    assert_eq!(components::verify(&root, "rustc 1"), Vec::<String>::new());
    // a changed source file of `a` invalidates `a` (naming the file) and `b` (a dependency changed)
    fs::write(root.join("components/a/src/lib.rs"), "pub fn f() { /* changed */ }\n").unwrap();
    let text = components::verify(&root, "rustc 1").join("\n");
    assert!(text.contains("a: src/lib.rs changed"), "{text}");
    assert!(text.contains("b: a dependency changed"), "{text}");
    fs::write(root.join("components/a/src/lib.rs"), "pub fn f() {}\n").unwrap();
    assert_eq!(components::verify(&root, "rustc 1"), Vec::<String>::new());
    // another toolchain invalidates both
    let text = components::verify(&root, "rustc 2").join("\n");
    assert!(text.contains("a: the toolchain changed") && text.contains("b: the toolchain changed"), "{text}");
    // a failed result is never valid
    let failed = runner::Run { failed: 1, ..run };
    components::record(&root, "a", "rustc 1", &failed).unwrap();
    assert!(components::verify(&root, "rustc 1").join("\n").contains("a: the recorded run has a failure"));
}

#[test]
fn the_failing_tests_of_a_binary_are_named_with_their_panic_and_the_two_lines_after_it() {
    let text = "running 3 tests\ntest a ... ok\ntest b ... FAILED\ntest c ... ok\n\nfailures:\n\n---- b stdout ----\n\nthread 'b' (7) panicked at tests/x.rs:9:5:\nassertion `left == right` failed\n  left: 1\n right: 2\nnote: run with RUST_BACKTRACE=1\n\ntest result: FAILED. 2 passed; 1 failed";
    let said = runner::failures_of(text);
    assert!(said.contains("test b ... FAILED") && said.contains("panicked at tests/x.rs:9:5") && said.contains("left == right") && said.contains("  left: 1"), "{said}");
    assert!(!said.contains("test a ... ok") && !said.contains("RUST_BACKTRACE"), "{said}");
    assert_eq!(runner::failures_of("test result: ok. 3 passed").len(), 0);
}

#[test]
fn an_over_budget_run_is_reported_with_the_figure_that_broke_it() {
    let root = workspace("budget");
    component(
        &root,
        "hog",
        &[],
        &[],
        "#[test]\nfn holds_memory() {\n    let mut v = vec![0u8; 96 << 20];\n    for i in (0..v.len()).step_by(4096) { v[i] = 1; }\n    std::thread::sleep(std::time::Duration::from_millis(800));\n    assert_eq!(v[0], 1);\n}\n",
    );
    component(&root, "slow", &[], &[], "#[test]\nfn takes_time() {\n    std::thread::sleep(std::time::Duration::from_millis(2500));\n}\n");
    component(&root, "fine", &[], &[], "#[test]\nfn is_small() {\n    assert_eq!(1 + 1, 2);\n}\n");
    let all = components::discover(&root).unwrap();
    let find = |n: &str| all.iter().find(|c| c.name == n).unwrap().clone();
    let target = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("budget-target");
    let mut hog = find("hog");
    hog.budget_mib = 32;
    let run = runner::run(&root, &hog, &target).unwrap();
    assert_eq!((run.passed, run.failed), (1, 0));
    assert!(run.peak_mib >= 90.0, "peak {}", run.peak_mib);
    let text = runner::over_budget(&run, &hog).unwrap();
    assert!(text.contains("MiB") && text.contains("32"), "{text}");
    let mut slow = find("slow");
    slow.budget_s = 1;
    let run = runner::run(&root, &slow, &target).unwrap();
    assert!(runner::over_budget(&run, &slow).unwrap().contains("seconds"));
    let fine = find("fine");
    let run = runner::run(&root, &fine, &target).unwrap();
    assert_eq!((run.passed, run.failed), (1, 0));
    assert!(run.compile_s >= 0.0 && runner::over_budget(&run, &fine).is_none(), "{run:?}");
}

#[test]
fn the_graph_tool_reads_modules_edges_test_only_uses_cycles_and_layers_from_the_text() {
    let root = scratch("graph");
    let src = root.join("src");
    fs::create_dir_all(src.join("d")).unwrap();
    fs::write(src.join("unified.rs"), "mod a;\nmod b;\nmod c;\nmod d;\nfn main() { a::f(); }\n").unwrap();
    fs::write(src.join("a.rs"), "// crate::d::x is a comment\nconst S: &str = \"crate::d::y\";\nuse crate::{b::g, c};\npub fn f() { crate::b::g(); let _ = c::h(); }\n").unwrap();
    fs::write(src.join("b.rs"), "pub fn g() { crate::a::f(); }\n").unwrap();
    fs::write(src.join("c.rs"), "pub fn h() -> u8 { 1 }\n#[cfg(test)]\nmod tests {\n    use super::*;\n    #[test]\n    fn t() { crate::a::f(); assert_eq!(h(), 1); }\n}\n").unwrap();
    fs::write(src.join("d/mod.rs"), "pub mod inner;\npub fn x() {}\n").unwrap();
    fs::write(src.join("d/inner.rs"), "pub fn y() { super::x(); }\n").unwrap();
    let g = graph::analyse(&src.join("unified.rs")).unwrap();
    assert_eq!(g.modules, 6, "unified, a, b, c, d, d::inner");
    assert_eq!(g.nodes, ["a", "b", "c", "d", "unified"]);
    let edge = |m: &std::collections::BTreeMap<(String, String), u32>, a: &str, b: &str| m.contains_key(&(a.to_string(), b.to_string()));
    assert!(edge(&g.prod, "a", "b") && edge(&g.prod, "b", "a") && edge(&g.prod, "a", "c"), "{:?}", g.prod);
    assert!(!edge(&g.prod, "a", "d"), "a comment and a string make no edge: {:?}", g.prod);
    assert!(edge(&g.test, "c", "a") && !edge(&g.prod, "c", "a"), "a use inside a #[cfg(test)] module counts apart");
    assert!(edge(&g.prod, "unified", "a"), "the root dispatches by a bare child name");
    assert_eq!(g.sccs, vec![vec!["a".to_string(), "b".to_string()]]);
    assert_eq!(g.mutual_pairs, 1);
    assert_eq!((g.layers["c"], g.layers["d"], g.layers["a"], g.layers["b"], g.layers["unified"]), (0, 0, 1, 1, 2), "c and d depend on nothing; the cycle of a and b uses c; the root uses all");
}

#[test]
fn a_module_the_root_takes_from_another_crate_is_that_crates_and_makes_no_edge_to_the_root() {
    let root = scratch("graph-reexport");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("unified.rs"), "pub use lico_kernel::{core, hooks};\nmod a;\nmod b;\nfn main() { a::f(); }\n").unwrap();
    fs::write(src.join("a.rs"), "use crate::core::Shared;\npub fn f() { crate::hooks::ask(); crate::b::g(); }\n").unwrap();
    fs::write(src.join("b.rs"), "pub fn g() { crate::core::run(); }\n").unwrap();
    let g = graph::analyse(&src.join("unified.rs")).unwrap();
    let edge = |a: &str, b: &str| g.prod.contains_key(&(a.to_string(), b.to_string()));
    assert!(edge("a", "b") && !edge("a", "unified") && !edge("b", "unified"), "the re-exported names are not the root's items: {:?}", g.prod);
    assert!(g.sccs.is_empty(), "no cycle through the root: {:?}", g.sccs);
    assert_eq!(g.ext["a"]["lico_kernel"], 1, "the `use` line of the other crate is counted as its own, not as an item of the root: {:?}", g.ext);
}

fn git(dir: &Path, args: &[&str]) {
    let ok = std::process::Command::new("git").args(args).current_dir(dir).env("GIT_AUTHOR_NAME", "t").env("GIT_AUTHOR_EMAIL", "t@t").env("GIT_COMMITTER_NAME", "t").env("GIT_COMMITTER_EMAIL", "t@t").status().unwrap().success();
    assert!(ok, "git {args:?}");
}

fn repo_with_script(name: &str, script: &str) -> PathBuf {
    let repo = scratch(name);
    git(&repo, &["init", "-q"]);
    fs::write(repo.join("build.sh"), script).unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "x"]);
    repo
}

#[test]
fn the_acceptance_passes_for_a_build_that_is_the_same_in_two_clones_and_refuses_one_that_is_not() {
    let same = repo_with_script("accept-same", "mkdir -p \"$1\" && printf 'the same bytes' > \"$1/lico\"\n");
    let digest = accept::run_acceptance(&same, "build.sh", "lico", &scratch("accept-same-out")).unwrap();
    assert_eq!(digest, sha256::hex(b"the same bytes"));
    let differs = repo_with_script("accept-differs", "mkdir -p \"$1\" && printf 'built in %s' \"$PWD\" > \"$1/lico\"\n");
    let err = accept::run_acceptance(&differs, "build.sh", "lico", &scratch("accept-differs-out")).unwrap_err();
    assert!(err.contains("differ") || err.contains("forbidden") || err.contains("where it was built"), "{err}");
}

#[test]
fn the_acceptance_takes_a_scratch_folder_given_as_a_relative_path() {
    let repo = repo_with_script("accept-relative", "mkdir -p \"$1\" && printf 'bytes' > \"$1/lico\"\n");
    let relative = Path::new("acceptance-relative-scratch");
    let _ = fs::remove_dir_all(relative);
    let result = accept::run_acceptance(&repo, "build.sh", "lico", relative);
    let _ = fs::remove_dir_all(relative);
    assert_eq!(result.unwrap(), sha256::hex(b"bytes"));
}

#[test]
fn the_command_line_refuses_a_workspace_with_a_cycle_and_accepts_a_good_one() {
    let bad = workspace("cli-bad");
    component(&bad, "a", &["b"], &["b"], "");
    component(&bad, "b", &["a"], &["a"], "");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_xtask")).args(["check", "--root"]).arg(&bad).output().unwrap();
    assert!(!out.status.success(), "a cycle must give a non-zero exit");
    assert!(String::from_utf8_lossy(&out.stderr).contains("cycle"));
    let good = workspace("cli-good");
    component(&good, "a", &[], &[], "");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_xtask")).args(["check", "--root"]).arg(&good).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn a_changed_dev_dependency_invalidates_the_receipt_of_the_component_that_tests_with_it_and_needs_no_listing() {
    let root = workspace("devdep");
    component(&root, "a", &[], &[], "pub fn f() {}\n");
    component(&root, "b", &[], &[], "pub fn g() {}\n");
    let manifest = root.join("components/b/Cargo.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    fs::write(&manifest, text.replace("[dependencies]\n", "[dependencies]\n\n[dev-dependencies]\na = { path = \"../a\" }\nserde_json = \"=1.0.154\"\n")).unwrap();
    assert_eq!(problems_text(&root), "", "a dev-dependency is not a dependency of the component: it is not listed and not checked against `depends`");
    let run = runner::Run { passed: 3, failed: 0, ignored: 0, wall_s: 0.5, peak_mib: 12.0, compile_s: 1.0 };
    components::record(&root, "a", "rustc 1", &run).unwrap();
    components::record(&root, "b", "rustc 1", &run).unwrap();
    assert_eq!(components::verify(&root, "rustc 1"), Vec::<String>::new());
    fs::write(root.join("components/a/src/lib.rs"), "pub fn f() { /* changed */ }\n").unwrap();
    let text = components::verify(&root, "rustc 1").join("\n");
    assert!(text.contains("a: src/lib.rs changed"), "{text}");
    assert!(text.contains("b: a dev-dependency changed"), "the tests of b run against a: {text}");
    // a component without dev-dependencies keeps the hash it had (the receipts already recorded stay valid)
    let before = components::hash(&root, "a", "rustc 1").unwrap().hash;
    assert_eq!(components::hash(&root, "a", "rustc 1").unwrap().hash, before);
}

// ---- the short named list of system tests (M16-P06) -----------------------------------------------------------------------------

use lico_xtask::system;

fn list_text(body: &str) -> String {
    format!("[[test]]\nname = \"a\"\npath = \"m::a\"\nwhy = \"needs the real host\"\nmib = 512\nseconds = 60\n{body}")
}

/// `M28-P08`: the runner once compiled the tests of the program crate while every entry of the list lives in the host library, so `cargo xtask system` ran no entry. Each entry must name an
/// ignored test function that is declared in the host library, and the runner must compile that library's tests.
#[test]
fn every_system_test_of_the_list_is_an_ignored_test_of_the_host_library_that_the_runner_compiles() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let entries = system::parse(&fs::read_to_string(root.join("tests/system_tests.toml")).unwrap()).unwrap();
    assert!(entries.len() >= 10, "the list holds the ten system tests of M28");
    for e in &entries {
        let parts: Vec<&str> = e.path.split("::").collect();
        assert!(parts.len() == 3 && parts[1] == "system_tests", "{}: a path of the form module::system_tests::function", e.path);
        let source = fs::read_to_string(root.join(format!("src/host/hostd/src/{}/system_tests.rs", parts[0]))).unwrap_or_else(|_| panic!("{}: no file of system tests in the host library", e.path));
        let at = source.find(&format!("fn {}(", parts[2])).unwrap_or_else(|| panic!("{}: not declared", e.path));
        assert!(source[..at].rsplit("\n\n").next().unwrap_or("").contains("#[ignore"), "{}: not ignored (it needs the real program)", e.path);
    }
    let main = fs::read_to_string(root.join("tools/xtask/src/main.rs")).unwrap();
    assert!(main.contains(r#""--lib", "-p", "lico-host""#), "the runner compiles the tests of the host library");
    assert!(main.contains(r#"v["target"]["name"] == "lico_host""#), "the runner picks the host library's test binary");
}

#[test]
fn the_list_of_system_tests_is_read_and_its_problems_are_named() {
    let entries = system::parse(&format!("{}\n[[test]]\nname = \"b\"\npath = \"m::b\"\nwhy = \"another\"\nmib = 256\nseconds = 30\nmeasured_mib = \"81.3\"\nmeasured_seconds = \"4.2\"\n", list_text(""))).unwrap();
    assert_eq!(entries.iter().map(|e| (e.name.as_str(), e.mib, e.seconds)).collect::<Vec<_>>(), [("a", 512, 60), ("b", 256, 30)]);
    assert_eq!(entries[1].measured_mib.as_deref(), Some("81.3"));
    assert!(system::problems(&entries).is_empty());
    for (text, word) in [
        (list_text("").replace("why = \"needs the real host\"\n", ""), "why"),
        (list_text("").replace("mib = 512", "mib = 600"), "512 MiB"),
        (list_text("").replace("seconds = 60", "seconds = 61"), "60 seconds"),
        (list_text("").replace("mib = 512", "mib = 0"), "budget"),
        (format!("{0}\n{0}", list_text("")), "twice"),
        (String::new(), "no system test"),
    ] {
        let found = system::parse(&text).map(|e| system::problems(&e).join("; ")).unwrap_or_else(|e| e);
        assert!(found.contains(word), "{word}: {found}");
    }
}

#[test]
fn a_system_test_is_run_alone_with_its_time_and_memory_against_its_own_budget() {
    let dir = scratch("system");
    let script = dir.join("fake_test_binary");
    fs::write(&script, "#!/bin/sh\ncase \"$*\" in *--exact*m::a*--ignored*|*--ignored*--exact*m::a*) ;; *) echo \"wrong arguments: $*\"; exit 2;; esac\nif [ \"$LICO_BIN\" != /the/binary ]; then echo no binary; exit 3; fi\nsleep \"$NAP\"\necho 'test result: ok. 1 passed; 0 failed; 1 ignored'\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let entry = |seconds: u64| system::parse(&list_text("").replace("seconds = 60", &format!("seconds = {seconds}"))).unwrap().remove(0);
    let env = |nap: &str| vec![("LICO_BIN".to_string(), "/the/binary".to_string()), ("NAP".to_string(), nap.to_string())];
    let ok = system::run_one(&script, &entry(60), &env("0.3"), &dir);
    assert!(ok.passed && ok.problem.is_none() && ok.wall_s >= 0.3 && ok.peak_mib >= 0.0, "{ok:?}");
    let slow = system::run_one(&script, &entry(1), &env("1.5"), &dir);
    assert!(slow.passed && slow.problem.as_deref().is_some_and(|p| p.contains("over its budget of 1 seconds")), "{slow:?}");
    let wrong = system::run_one(&script, &system::parse(&list_text("").replace("m::a", "m::other")).unwrap().remove(0), &env("0"), &dir);
    assert!(!wrong.passed && wrong.problem.as_deref().is_some_and(|p| p.contains("did not pass")), "{wrong:?}");
    let nothing = system::run_one(&dir.join("no_such_binary"), &entry(60), &env("0"), &dir);
    assert!(!nothing.passed && nothing.problem.is_some(), "{nothing:?}");
}

#[test]
fn recording_writes_what_was_measured_next_to_each_test_and_nothing_else_changes() {
    let mut entries = system::parse(&list_text("")).unwrap();
    let results = vec![system::Outcome { passed: true, wall_s: 4.234, peak_mib: 81.26, problem: None }];
    system::apply(&mut entries, &results);
    let text = system::render(&entries);
    let again = system::parse(&text).unwrap();
    assert_eq!((again[0].measured_mib.as_deref(), again[0].measured_seconds.as_deref()), (Some("81.3"), Some("4.2")));
    assert_eq!((again[0].name.as_str(), again[0].path.as_str(), again[0].why.as_str(), again[0].mib, again[0].seconds), ("a", "m::a", "needs the real host", 512, 60));
    // a failed run records nothing
    let before = again.clone();
    let mut kept = again;
    system::apply(&mut kept, &[system::Outcome { passed: false, wall_s: 9.0, peak_mib: 9.0, problem: Some("x".into()) }]);
    assert_eq!(kept[0].measured_mib, before[0].measured_mib);
}

/// The biggest cycle of the host's modules and the two-way pairs in its cycles, as `cargo xtask graph` says them: pinned, and they only go down.
/// 15 and 7 since M28-P10-S13 (`call_limits` leaf holds `Window`, card helpers, `takes_part`, `mention_hint`, `refusal`, `MAX_HOPS`, `line_count`, and `lines_word`, so `create`, `history`, `llm`, `computer`, `screentools`, and `pane` name `calls` no more and `pane` leaves the cycle: 15-module cycle with 6 mutual pairs inside + `login`/`signin` 1 pair = 7);
/// 16 and 12 since M28-P10-S12 (`parts::Memory` calls `vdisplay::info`, sets `virtual_display`, and passes `vd_figure` into `memory::annotate`, so `memory` names `vdisplay` no more and the `memory`/`vdisplay` pair dissolves);
/// 16 and 13 since M28-P10-S11 (`client` leaf holds `cli`'s socket helpers and `real_screen_cli` takes `computer::real::cli`, so `cli` leaves the cycle and `memory`/`vdisplay` split off into their own 2-module SCC; S10 moved `capture_files` out of `screentools` without changing `19 / 15`);
/// 19 and 15 since M28-P10-S9 (`Session::waits_for_person` and `pending_state::starts_later` moved into `lico-core 0.0.3`, removing `pending::waits` and `screentools::is_tool`, so `transfer -> pending` and `pending -> screentools` are cut);
/// 19 and 17 since M28-P10-S8 (`new_session` dispatches local vs SSH before `folders::prepare` / `ssh_remote::prepare_remote`, so `ssh_remote` names `folders` no more, and `ssh_remote` and `chats` leave the cycle; `fsview` already left in S2; `folders -> chats` cut cleanly in S7);
/// 21 and 17 since M28-P10-S6 (the default home of Codex is `native`'s and the Native entries with the count of their chats are the module `native_entries` above both, so
/// `native` names the chats no more and is in the cycle no more);
/// 22 and 18 since M28-P10-S5 (the codec of a registry record is the leaf `settings_record`, so the registry names the folders no more and is in the cycle no more);
/// 23 and 19 since M28-P10-S4 (the host's settings file is the leaf `host_settings` and `apply_settings`, which named the folders and the panes, is `admin`'s, so the clipboard and `mcp`
/// are in the cycle no more);
/// 25 and 20 since M28-P10-S3 (the safe open of a file and the PNG header are the leaves `safe_open` and `png_head`, so `capture`, `pasted` and `computer` name the clipboard no more);
/// 27 and 21 since S2 (the check of a folder is the leaf `folder_check`, so `worktree`, `chats` and `fsview` name `folders` no more for it); 29 and 23 since S1 (`valid_session_id` left the
/// registry for the kernel's `wire`, so `handoff` and `inbox_read` name the registry no more); 31 and 23 before (M28-P07e).
const BIGGEST_CYCLE: usize = 0;
const TWO_WAY_PAIRS: usize = 0;

#[test]
fn the_adapter_of_the_local_kind_and_the_port_stay_outside_the_cycle_of_the_hubs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/host/hostd/src/lib.rs");
    let g = graph::analyse(&root).expect("the program's source is read");
    let biggest = g.sccs.iter().map(Vec::len).max().unwrap_or(0);
    assert_eq!(biggest, BIGGEST_CYCLE, "(the pinned size, see BIGGEST_CYCLE; 31 since M28-P07e: `core`, `session`, `hooks`, `program` and the plain-data leaves left it, and `input` and `readback` took what the core asked of the modules above it; 45 since M28-P07d: `ipc`, `admin`, `lifecycle`, `continuation`, `records` and `search` left it when the lower modules stopped naming the top of the host; 51 since M28-P07b: `hooks` joined it) the cycle of the hubs is the one measured in M15-P01 (48), the two modules that joined it in M24, pane (P05) and mcp (P05b), and the six that joined it in M25: signin (P13), offered_probe (P14e), agy_store (P26), held (P30), continuation (P19, the record of a session as the file another program reads) and records (P20, the readers of the programs' own past records, named by the host operation that continues a conversation); a new kind of session must not make it larger; it went from 56 to 54 in M28-P01, when the small shared leaves became the component lico-util and the edges through them left the library, from 54 to 53 in M28-P05b, when the text of what the programs say (leads, lines, marks and the cleaning that lived in codex) became the component lico-text, and from 53 to 52 in M28-P05c, when the reader of the store that agy keeps (agy_store, one of the six that had joined in M25) became the component lico-agy-store, and the number goes down when the module split takes modules out of it; and 50 since M28-P07a, when claude and codex left it behind the port program");
    assert_eq!(g.mutual_pairs, TWO_WAY_PAIRS, "the two-way pairs in the cycles (see TWO_WAY_PAIRS)");
    let in_cycle = |m: &str| g.sccs.iter().any(|c| c.len() > 1 && c.iter().any(|x| x == m));
    assert!(!in_cycle("local"), "the adapter is not part of the cycle");
    let importers = |m: &str| g.prod.keys().filter(|(_, to)| to == m).map(|(from, _)| from.as_str()).collect::<Vec<_>>();
    assert!(importers("local").is_empty(), "no module of the library names the adapter");
    let main = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/host/lico/src/main.rs")).unwrap();
    assert!(main.contains("local::register()"), "the executable is what names it (the root of the program moved out of the library with the cut of M26-P03; through `local::register()` since M28-P06c, like the browser)");
    assert!(g.prod.keys().all(|(from, to)| from != "driver" && to != "driver"), "the port is the component `lico-driver` since M28-P06c: no module of the library is called driver, and what the port may depend on (`serde_json` alone) is fenced by its manifest and by `cargo xtask check`");
    for hub in ["core", "session", "folders", "transfer", "handoff", "codex"] {
        assert!(g.prod.keys().all(|(from, to)| !(to == "local" && from == hub)), "{hub} must not name the adapter");
    }
}

#[test]
fn the_browser_adapter_stays_outside_the_cycle_of_the_hubs_and_only_the_root_names_it() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/host/hostd/src/lib.rs");
    let g = graph::analyse(&root).expect("the program's source is read");
    assert_eq!(g.sccs.iter().map(Vec::len).max().unwrap_or(0), BIGGEST_CYCLE, "(the pinned size, see BIGGEST_CYCLE; 31 since M28-P07e: `core`, `session`, `hooks`, `program` and the plain-data leaves left it, and `input` and `readback` took what the core asked of the modules above it; 45 since M28-P07d: `ipc`, `admin`, `lifecycle`, `continuation`, `records` and `search` left it when the lower modules stopped naming the top of the host; 51 since M28-P07b: `hooks`, the registry of the parts, is named by the core and names it; six modules left the core's names) M17-P06 must not make the cycle of the hubs larger (48 before and after; 50 since the pane tool of M24: pane and mcp; 56 since M25: signin, offered_probe, agy_store, held, continuation and records; 54 since M28-P01, when two modules left it with the shared leaves; 53 since M28-P05b, when one more left it with the text of what the programs say; 52 since M28-P05c, when agy_store left it as the component lico-agy-store); and 50 since M28-P07a, when claude and codex left it behind the port program");
    let in_cycle = |m: &str| g.sccs.iter().any(|c| c.len() > 1 && c.iter().any(|x| x == m));
    assert!(!in_cycle("browser"), "the adapter is not part of the cycle");
    let importers = |m: &str| g.prod.keys().filter(|(_, to)| to == m).map(|(from, _)| from.as_str()).collect::<Vec<_>>();
    assert!(importers("browser").is_empty(), "no module of the library names the adapter");
    let main = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/host/lico/src/main.rs")).unwrap();
    assert!(main.contains("browser::register()"), "the executable is what names it (M26-P03)");
    for hub in ["core", "ipc", "http", "cli", "session", "folders", "transfer", "handoff", "codex", "admin"] {
        assert!(g.prod.keys().all(|(from, to)| !(to == "browser" && from == hub)), "{hub} must not name the adapter");
    }
    let hostd = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/host/hostd/src");
    for moved in ["ops.rs", "engine.rs", "installer.rs", "supervisor.rs", "profile.rs", "map.rs", "watch.rs", "window_ops.rs"] {
        assert!(!hostd.join("browser").join(moved).exists(), "{moved} is the component `lico-browser` since M28-P06i: the adapter is not the host's, only its glue is");
    }
}

/// `M28-P08`: seven tests of the host wrote the 25 fields of `Config` and the 11 of `Shared` by hand. Only the start of the host and the builder of the tests (`test_shared.rs`) say what a `Shared`
/// is made of; any other file of the host that does is a new copy to be turned into `test_shared::shared_with`.
#[test]
fn only_the_start_of_the_host_and_the_test_builder_write_a_shared_state_by_hand() {
    fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for e in fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            if path.is_dir() {
                rust_files(&path, out);
            } else if path.extension().is_some_and(|x| x == "rs") {
                out.push(path);
            }
        }
    }
    let hostd = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/host/hostd/src");
    let mut files = Vec::new();
    rust_files(&hostd, &mut files);
    assert!(files.len() > 20, "the host's source is walked");
    let writers: Vec<String> = files
        .iter()
        .filter(|f| fs::read_to_string(f).unwrap().contains("pending_creates:"))
        .map(|f| f.strip_prefix(&hostd).unwrap().to_string_lossy().into_owned())
        .collect();
    let mut writers = writers;
    writers.sort();
    assert_eq!(writers, ["host.rs", "test_shared.rs"], "a `Shared` is written by hand only at the start of the host and in the test builder");
}

#[test]
fn the_agy_glue_stays_outside_the_cycle_of_the_hubs_and_only_the_start_of_the_host_names_it() {
    let hostd = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/host/hostd/src");
    let g = graph::analyse(&hostd.join("lib.rs")).expect("the program's source is read");
    assert_eq!(g.sccs.iter().map(Vec::len).max().unwrap_or(0), BIGGEST_CYCLE, "(the pinned size, see BIGGEST_CYCLE; 31 since M28-P07e: `core`, `session`, `hooks`, `program` and the plain-data leaves left it, and `input` and `readback` took what the core asked of the modules above it; 45 since M28-P07d: `ipc`, `admin`, `lifecycle`, `continuation`, `records` and `search` left it when the lower modules stopped naming the top of the host; 51 since M28-P07b: `hooks`, the registry of the parts, is named by the core and names it; six modules left the core's names) the glue of agy (the surface the component `lico-agy` asks of one session) must not make the cycle of the hubs larger; it is 52 since M28-P05c and the protocol, the mapping and the process of agy left the library with M28-P06g, which took four modules out of the whole graph and none out of the cycle; and 50 since M28-P07a, when claude and codex left it behind the port program");
    let in_cycle = |m: &str| g.sccs.iter().any(|c| c.len() > 1 && c.iter().any(|x| x == m));
    assert!(!in_cycle("agy"), "the glue is not part of the cycle");
    let importers = |m: &str| g.prod.keys().filter(|(_, to)| to == m).map(|(from, _)| from.as_str()).collect::<Vec<_>>();
    assert_eq!(importers("agy"), ["host"], "only the start of the host names the glue");
    let host = fs::read_to_string(hostd.join("host.rs")).unwrap();
    assert!(host.contains("agy::Port::new("), "the start of the host plugs the glue into the driver port");
    for moved in ["conn.rs", "map.rs"] {
        assert!(!hostd.join("agy").join(moved).exists(), "{moved} is the component `lico-agy` since M28-P06g: the protocol and the mapping are not the host's");
    }
}

#[test]
fn the_two_provider_programs_are_outside_the_cycle_of_the_hubs_and_no_module_names_them() {
    let hostd = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/host/hostd/src");
    let g = graph::analyse(&hostd.join("lib.rs")).expect("the program's source is read");
    assert_eq!(g.sccs.iter().map(Vec::len).max().unwrap_or(0), BIGGEST_CYCLE, "(the pinned size, see BIGGEST_CYCLE; 31 since M28-P07e: `core`, `session`, `hooks`, `program` and the plain-data leaves left it, and `input` and `readback` took what the core asked of the modules above it; 45 since M28-P07d: `ipc`, `admin`, `lifecycle`, `continuation`, `records` and `search` left it when the lower modules stopped naming the top of the host; 51 since M28-P07b: `hooks`, the registry of the parts, is named by the core and names it; six modules left the core's names) claude and codex asked the session and the core by name and were asked for by name by nine modules; behind the port `program` (M28-P07a) they are two modules fewer in the cycle");
    let in_cycle = |m: &str| g.sccs.iter().any(|c| c.len() > 1 && c.iter().any(|x| x == m));
    for adapter in ["claude", "codex"] {
        assert!(!in_cycle(adapter), "{adapter} is behind the port: nothing of the hubs is below it by name");
        let importers: Vec<&str> = g.prod.keys().filter(|(_, to)| to == adapter).map(|(from, _)| from.as_str()).collect();
        assert_eq!(importers, ["lib"], "{adapter} is named in production only by the start of the host (lib.rs, `register_programs`), by no module");
    }
    assert!(!g.prod.keys().any(|(from, to)| from == "program" || to == "program"), "the port is a module of the component `lico-core` since M28-P07f, not of the host: the host names it through the re-export only");
    let lib = fs::read_to_string(hostd.join("lib.rs")).unwrap();
    assert!(lib.contains("claude::register();") && lib.contains("codex::register();"), "the start of the host registers both programs");
}

#[test]
fn the_core_names_none_of_the_parts_that_take_a_share_in_the_life_of_a_session() {
    let hostd = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/host/hostd/src");
    let g = graph::analyse(&hostd.join("lib.rs")).expect("the program's source is read");
    let in_cycle = |m: &str| g.sccs.iter().any(|c| c.len() > 1 && c.iter().any(|x| x == m));
    assert!(!g.prod.keys().any(|(from, to)| from == "hooks" || to == "hooks"), "the registry is a module of the component `lico-core` since M28-P07f: no module of the host is called hooks");
    assert!(!in_cycle("parts"), "the parts name the modules and nobody names them but the start of the host");
    let importers: Vec<&str> = g.prod.keys().filter(|(_, to)| to == "parts").map(|(from, _)| from.as_str()).collect();
    assert_eq!(importers, ["lib"], "only the start of the host (`register_parts`) names the parts");
    for part in ["held", "native", "signin", "tools", "worktree", "folders", "parts", "claude", "codex"] {
        assert!(!kernel_text().contains(&format!("crate::{part}::")), "the kernel asks `hooks` and `program`, it does not name {part}");
    }
    let lib = fs::read_to_string(hostd.join("lib.rs")).unwrap();
    assert!(lib.contains("parts::register();"), "the start of the host registers the parts");
}

#[test]
fn the_shared_state_has_no_field_of_a_type_that_another_module_owns() {
    let hostd = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/host/hostd/src");
    let core = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../components/core/src/core.rs")).unwrap();
    let start = core.find("pub struct Shared {").expect("the shared state is declared in the core");
    let body = &core[start..start + core[start..].find("\n}").expect("the struct ends")];
    for owner in ["accounts", "login", "clipwrite", "call_room", "pane", "calls", "chats", "pending", "transfer", "registry"] {
        assert!(!body.contains(&format!("{owner}::")), "the shared state names a type of `{owner}`: it keeps a `slot::Slot` and the module takes it out with its own `of(shared)`");
    }
    for module in ["accounts", "login", "clipwrite", "call_room", "pane"] {
        let path = if module == "clipwrite" {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../components/screen-tools/src/clipwrite/mod.rs")
        } else if module == "call_room" {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../components/calls/src/call_room/mod.rs")
        } else {
            hostd.join(format!("{module}.rs"))
        };
        let text = fs::read_to_string(path).unwrap();
        assert!(text.contains("pub fn of("), "{module} takes its state out of the slot with `of(shared)`");
    }
}

#[test]
fn the_top_of_the_host_is_named_by_nothing_below_it() {
    let hostd = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/host/hostd/src");
    let g = graph::analyse(&hostd.join("lib.rs")).expect("the program's source is read");
    let in_cycle = |m: &str| g.sccs.iter().any(|c| c.len() > 1 && c.iter().any(|x| x == m));
    for top in ["ipc", "http_api", "admin", "lifecycle"] {
        assert!(!in_cycle(top), "{top} is above the cycle of the hubs: the lower modules reach it through `hooks` or `wire`, never by name");
    }
    let mut importers: Vec<&str> = g.prod.keys().filter(|(_, to)| to == "ipc").map(|(from, _)| from.as_str()).collect();
    importers.sort_unstable();
    assert_eq!(importers, ["host", "http_api", "parts"], "only the start of the host, the listener of the control API and the part that gives the kernel the tools and the listeners name `ipc`");
    let importers: Vec<&str> = g.prod.keys().filter(|(_, to)| to == "http_api").map(|(from, _)| from.as_str()).collect();
    assert_eq!(importers, ["host"], "only the start of the host names the listener of the control API; the tools server shares `http`, which names no module of the top");
    let wire_names: Vec<&str> = g.prod.keys().filter(|(from, _)| from == "wire").map(|(_, to)| to.as_str()).collect();
    assert!(wire_names.is_empty(), "`wire` is a leaf: {wire_names:?}");
}

/// The text of every source file of the component `lico-core`, with the line and file names of nothing: what the kernel names is looked for in it.
fn kernel_text() -> String {
    fn walk(dir: &Path, out: &mut String) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push_str(&fs::read_to_string(&path).unwrap());
                out.push('\n');
            }
        }
    }
    let mut out = String::new();
    walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../components/core/src"), &mut out);
    out
}

#[test]
fn the_kernel_of_the_host_is_the_component_lico_core_names_no_module_of_the_host_and_only_the_host_names_it() {
    let component = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../components/core");
    let lib = fs::read_to_string(component.join("src/lib.rs")).unwrap();
    let modules: Vec<&str> = lib.lines().filter_map(|l| l.strip_prefix("pub mod ")).map(|l| l.trim_end_matches(';')).collect();
    for expected in ["core", "session", "hooks", "program", "slot", "wire", "flags", "kept", "peer_turn", "pending_state", "grants", "echo", "stamps", "approvals"] {
        assert!(modules.contains(&expected), "{expected} is a module of the kernel");
    }
    let text = kernel_text();
    let mut rest = text.as_str();
    while let Some(at) = rest.find("crate::") {
        let name: String = rest[at + 7..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        assert!(modules.contains(&name.as_str()), "the kernel names `crate::{name}`, which is not one of its own modules: reach a module of the host through `hooks` (the trait `Part`) or `program`, or move the code above the kernel");
        rest = &rest[at + 7..];
    }
    let manifest = fs::read_to_string(component.join("Cargo.toml")).unwrap();
    assert!(!manifest.contains("lico-host") && !manifest.contains("lico-gui"), "the kernel depends on no part of the program");
    for dir in ["../../components", "../../src/host"] {
        for entry in fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join(dir)).unwrap() {
            let path = entry.unwrap().path().join("Cargo.toml");
            let Ok(toml) = fs::read_to_string(&path) else { continue };
            let names_it = toml.contains("lico-core = {") && !toml.starts_with("[package]\nname = \"lico-core\"");
            let owner = path.parent().unwrap().file_name().unwrap().to_str().unwrap().to_string();
            assert_eq!(
                names_it,
                matches!(
                    owner.as_str(),
                    "hostd"
                        | "host-fs"
                        | "host-guard"
                        | "ssh"
                        | "gui-editor"
                        | "gui-files"
                        | "gui-transcript"
                        | "chats"
                        | "screen-tools"
                        | "cli"
                        | "calls"
                ),
                "only the host and its extracted host-domain components depend on `lico-core` (found in {owner})"
            );
        }
    }
    let leaves = ["flags", "kept", "peer_turn", "grants", "wire", "echo", "slot"];
    for leaf in leaves {
        let file = component.join("src").join(format!("{leaf}.rs"));
        assert!(!fs::read_to_string(&file).unwrap().contains("crate::"), "{leaf} is a leaf of the kernel and names no module");
    }
    let lines = |file: &str| fs::read_to_string(component.join("src").join(file)).unwrap().lines().count();
    assert!(lines("core.rs") <= 800 && lines("session.rs") <= 800, "the files of the kernel are under the limit of 800 lines, with no entry in the size allowlist");
    let host_lib = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/host/hostd/src/lib.rs")).unwrap();
    assert!(host_lib.contains("pub use lico_core::{approvals, core,"), "the host takes the modules of the kernel by name");
}

#[test]
fn stale_lists_only_components_whose_receipts_are_missing_or_stale_and_fails_only_on_discovery_error() {
    let root = workspace("stale");
    component(&root, "a", &[], &[], "pub fn f() {}\n");
    component(&root, "b", &["a"], &["a"], "pub fn g() {}\n");
    component(&root, "c", &[], &[], "pub fn h() {}\n");
    let run = runner::Run { passed: 1, failed: 0, ignored: 0, wall_s: 0.1, peak_mib: 8.0, compile_s: 0.2 };
    let tc = String::from_utf8_lossy(&std::process::Command::new("rustc").arg("-vV").output().unwrap().stdout).trim().to_string();
    for name in ["a", "b", "c"] {
        components::record(&root, name, &tc, &run).unwrap();
    }
    let clean = std::process::Command::new(env!("CARGO_BIN_EXE_xtask")).args(["stale", "--root"]).arg(&root).output().unwrap();
    assert!(clean.status.success(), "{}", String::from_utf8_lossy(&clean.stderr));
    assert_eq!(String::from_utf8_lossy(&clean.stdout).trim(), "");

    fs::write(root.join("components/a/src/lib.rs"), "pub fn f() { /* changed */ }\n").unwrap();
    let dirty = std::process::Command::new(env!("CARGO_BIN_EXE_xtask")).args(["stale", "--root"]).arg(&root).output().unwrap();
    assert!(dirty.status.success(), "stale exits 0 when receipts are stale: {}", String::from_utf8_lossy(&dirty.stderr));
    let lines: Vec<&str> = std::str::from_utf8(&dirty.stdout).unwrap().lines().collect();
    assert_eq!(lines, ["a", "b"]);

    fs::write(root.join("components/c/Cargo.toml"), "not valid toml = = [\n").unwrap();
    let broken = std::process::Command::new(env!("CARGO_BIN_EXE_xtask")).args(["stale", "--root"]).arg(&root).output().unwrap();
    assert!(!broken.status.success(), "stale exits non-zero on discovery error");
}

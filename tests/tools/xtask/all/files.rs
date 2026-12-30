//! The files that belong to nothing are named, and only they (that the real tree has none is seen in `tests/stage/tests/all/tree/files.rs`). The small trees are made here, with no git: the list of files is given.

use lico_xtask::files::{self, fits};
use std::path::PathBuf;

const ROOT: &str = "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"tools/*\"]\n";
const PACKAGE: &str = "[package]\nname = \"a\"\n";

struct Tree(PathBuf, Vec<String>);

impl Tree {
    fn new(name: &str, given: &[(&str, &str)]) -> Tree {
        let mut tree = Tree(PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("files_{name}")), Vec::new());
        let _ = std::fs::remove_dir_all(&tree.0);
        for (file, text) in [("Cargo.toml", ROOT), ("tests/files.toml", ""), ("a/Cargo.toml", PACKAGE), ("a/src/lib.rs", "")].iter().chain(given) {
            tree.add(file, text);
        }
        tree
    }

    fn add(&mut self, file: &str, text: &str) {
        std::fs::create_dir_all(self.0.join(file).parent().unwrap()).unwrap();
        std::fs::write(self.0.join(file), text).unwrap();
        self.1.retain(|known| known != file);
        self.1.push(file.to_string());
    }

    fn wrong(&self) -> Vec<String> {
        let mut wrong: Vec<String> = files::problems(&self.0, &self.1).unwrap();
        wrong.sort();
        wrong
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_source_that_no_crate_declares_is_named_and_every_way_to_declare_one_counts() {
    let mut tree = Tree::new("sources", &[
        ("a/Cargo.toml", "[package]\nname = \"a\"\nbuild = \"make.rs\"\n[[bin]]\nname = \"b\"\npath = \"prog/b.rs\"\n[[test]]\nname = \"t\"\npath = \"checks/t.rs\"\n"),
        ("a/make.rs", ""), ("a/prog/b.rs", ""), ("a/checks/t.rs", ""), ("a/tests/one.rs", ""), ("a/tests/more/main.rs", "mod inner;"), ("a/tests/more/inner.rs", ""), ("a/src/bin/c.rs", ""), ("a/src/main.rs", ""),
        ("a/src/lib.rs", "mod x;\n#[cfg(test)]\n#[path = \"side_tests.rs\"]\nmod tests;\n#[path = \"../../shared/far.rs\"]\nmod far;\n"),
        ("a/src/x.rs", "mod y;"), ("a/src/x/y.rs", ""), ("a/src/side_tests.rs", "mod beside;"), ("a/src/beside.rs", ""), ("shared/far.rs", ""),
    ]);
    assert_eq!(tree.wrong(), Vec::<String>::new());
    tree.add("a/src/lost.rs", "#[test]\nfn never_run() {}\n");
    tree.add("a/tests/more/lost.rs", "");
    tree.add("a/src/y.rs", "// `a/src/x/y.rs` is the one that `x.rs` means");
    let told = |file: &str| format!("{file}: no crate declares it, so it is never compiled and a test in it never runs");
    assert_eq!(tree.wrong(), [told("a/src/lost.rs"), told("a/src/y.rs"), told("a/tests/more/lost.rs")]);
}

#[test]
fn a_file_for_another_system_counts_beside_the_one_it_stands_in_for() {
    let mut tree = Tree::new("systems", &[
        ("a/src/lib.rs", "#[cfg_attr(windows, path = \"pty_windows.rs\")]\nmod pty;\n"),
        ("a/src/pty.rs", "mod inner;"), ("a/src/pty/inner.rs", ""), ("a/src/pty_windows.rs", "mod beside;"), ("a/src/beside.rs", ""),
    ]);
    assert_eq!(tree.wrong(), Vec::<String>::new());
    tree.add("a/src/lib.rs", "#[path = \"pty_windows.rs\"]\nmod pty;\n");
    let told = |file: &str| format!("{file}: no crate declares it, so it is never compiled and a test in it never runs");
    assert_eq!(tree.wrong(), [told("a/src/pty.rs"), told("a/src/pty/inner.rs")], "without a condition the other file is none of the crate");
}

#[test]
fn a_package_outside_the_workspace_and_its_old_resolver_are_named() {
    let mut tree = Tree::new("members", &[("tools/b/Cargo.toml", PACKAGE)]);
    assert_eq!(tree.wrong(), Vec::<String>::new());
    tree.add("other/c/Cargo.toml", PACKAGE);
    tree.add("Cargo.toml", &ROOT.replace("resolver = \"2\"\n", ""));
    let wrong = tree.wrong();
    assert!(wrong.len() == 2 && wrong[0].starts_with("Cargo.toml: the resolver") && wrong[1].starts_with("other/c/Cargo.toml: the package is no member"), "{wrong:?}");
}

#[test]
fn a_file_of_data_is_named_when_nothing_names_it() {
    let mut tree = Tree::new("data", &[("a/fixtures/one.json", ""), ("a/fixtures/two.zst", ""), ("a/src/lib.rs", "// it reads ../fixtures/one.json\nconst NAMES: [&str; 1] = [\"two\"];\n")]);
    assert_eq!(tree.wrong(), Vec::<String>::new());
    tree.add("a/fixtures/zone.json", "zone.json names itself");
    tree.add("a/fixtures/names.zst", "");
    tree.add("a/fixtures/own.sh", "# own.sh: a script whose word counts for others, not for itself");
    let wrong = tree.wrong();
    assert_eq!(wrong.len(), 3, "a part of a longer name and a word of the code are no names, and no file names itself: {wrong:?}");
    for (one, file) in wrong.iter().zip(["names.zst", "own.sh", "zone.json"]) {
        assert!(one.starts_with(&format!("a/fixtures/{file}: no source")), "{wrong:?}");
    }
}

#[test]
fn an_exception_needs_its_reason_and_goes_with_its_files() {
    let mut tree = Tree::new("apart", &[("notes/a/b.md", ""), ("tests/files.toml", "[[apart]]\nfiles = \"**/*.md\"\nreason = \"documents\"\n[release]\nfiles = [\"Cargo.toml\"]\n")]);
    assert_eq!(tree.wrong(), Vec::<String>::new());
    tree.add("tests/files.toml", "[[apart]]\nfiles = \"**/*.md\"\nreason = \"documents\"\n[[apart]]\nfiles = \"old/**\"\nreason = \"gone\"\n[release]\nfiles = [\"Cargo.lock\"]\n");
    assert_eq!(tree.wrong(), ["tests/files.toml: Cargo.lock, a file of the release, is not in the tree", "tests/files.toml: old/** is there for no file any more"]);
    tree.add("tests/files.toml", "[[apart]]\nfiles = \"**/*.md\"\nreason = \" \"\n");
    assert!(files::problems(&tree.0, &tree.1).unwrap_err().contains("reason"));
}

#[test]
fn a_star_stays_within_a_name_and_two_do_not() {
    for (glob, path, fit) in [("a/*.rs", "a/b.rs", true), ("a/*.rs", "a/b/c.rs", false), ("**/*.md", "b.md", true), ("**/*.md", "a/b/c.md", true), ("doc/**", "doc/a/b", true), ("doc/**", "docs/a", false), ("a/*/main.rs", "a/x/main.rs", true), ("a", "ab", false), ("*", "a/b", false)] {
        assert_eq!(fits(glob, path), fit, "{glob} {path}");
    }
}

#[test]
fn phase_b_external_test_paths_and_nested_stubs_are_tracked() {
    let mut tree = Tree::new("phase_b", &[
        ("Cargo.toml", "[workspace]\nresolver = \"2\"\nmembers = [\"a\", \"components/a\", \"src/host/hostd\"]\n"),
        ("components/a/Cargo.toml", "[package]\nname = \"a\"\n[[test]]\nname = \"contract\"\npath = \"../../tests/components/a/contract.rs\"\n"),
        ("components/a/src/lib.rs", "mod sub;\n#[cfg(test)]\n#[path = \"../../../tests/components/a/unit/lib_tests.rs\"]\nmod lib_tests;\n"),
        ("components/a/src/sub/mod.rs", "#[cfg(test)]\n#[path = \"../../../../tests/components/a/unit/sub/mod_tests.rs\"]\nmod mod_tests;\n"),
        ("tests/components/a/contract.rs", "mod common;\n"),
        ("tests/components/a/common.rs", ""),
        ("tests/components/a/unit/lib_tests.rs", ""),
        ("tests/components/a/unit/sub/mod_tests.rs", ""),
        ("src/host/hostd/Cargo.toml", "[package]\nname = \"lico-host\"\n"),
        ("src/host/hostd/src/lib.rs", "mod ipc;\n"),
        ("src/host/hostd/src/ipc/mod.rs", "#[cfg(test)]\n#[path = \"../../../../../tests/host/hostd/unit/ipc_tests.rs\"]\nmod ipc_tests;\n"),
        ("tests/host/hostd/unit/ipc_tests.rs", ""),
    ]);
    assert_eq!(tree.wrong(), Vec::<String>::new());
    tree.add("tests/components/a/orphan.rs", "#[test]\nfn lost() {}\n");
    assert_eq!(tree.wrong(), ["tests/components/a/orphan.rs: no crate declares it, so it is never compiled and a test in it never runs"]);
}

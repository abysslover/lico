//! The copies of the tree the measure of solid files works in (`src/solid_mirror.rs`): by content, only what changed, and mended when a copy drifted.

use lico_xtask::solid_mirror::{digests, listed, mirror, Reader};
use serde_json::Value;
use super::solid_tree::*;
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

/// Copies the listed files; the files of the source that were read for it.
fn copied(root: &Path, tree: &Path, files: &[String]) -> Vec<String> {
    let reader = Reader::new(root);
    mirror(tree, files, &digests(root, files), &reader).unwrap();
    reader.names()
}

#[test]
fn a_copy_of_the_tree_is_made_once_kept_by_content_and_mended() {
    let at = scratch("solid_mirror");
    let root = a_tree(&at, true);
    let (tree, state) = (at.join("work/tree0"), at.join("work/tree0.mirror.json"));
    let mut files = listed(&root).unwrap();
    files.push("tests/solid.toml".to_string());
    files.sort();
    let held = || serde_json::from_str::<Value>(&fs::read_to_string(&state).unwrap()).unwrap();

    assert_eq!(copied(&root, &tree, &files), files, "each file is read once");
    assert!(!tree.join("tree0.mirror.json").exists(), "what is known of a copy lies beside it, never inside");
    assert_eq!(held()["format"], 1);
    assert_eq!(held()["files"].as_object().unwrap().keys().collect::<Vec<_>>(), files.iter().collect::<Vec<_>>());
    assert_eq!(text(&tree, KEEP), KEEP_TEXT);
    assert!(held()["files"][KEEP][0].as_str().unwrap().starts_with("git:"));

    assert!(copied(&root, &tree, &files).is_empty(), "what is as it was is not read again");

    let edited = KEEP_TEXT.replace("CAP: usize = 4", "CAP: usize = 9");
    write(&root, KEEP, &edited);
    assert_eq!(copied(&root, &tree, &files), [KEEP]);
    assert_eq!(text(&tree, KEEP), edited);
    assert_eq!(held()["files"][KEEP][0], lico_xtask::sha256::hex(edited.as_bytes()), "a file that is not as the index holds it is told by its content");

    write(&tree, CONTRACT, "corrupt");
    assert_eq!(copied(&root, &tree, &files), [CONTRACT]);
    assert_eq!(text(&tree, CONTRACT), CONTRACT_TEXT);

    // of the same size, as a measure that was stopped in the middle of a change leaves it
    write(&tree, KEEP_TESTS, &KEEP_TESTS_TEXT.replacen('4', "7", 1));
    fs::File::options().write(true).open(tree.join(KEEP_TESTS)).unwrap().set_modified(SystemTime::now() + Duration::from_secs(5)).unwrap();
    assert_eq!(copied(&root, &tree, &files), [KEEP_TESTS]);
    assert_eq!(text(&tree, KEEP_TESTS), KEEP_TESTS_TEXT);

    write(&root, "elsewhere.txt", "kept");
    fs::remove_file(tree.join(KEEP)).unwrap();
    std::os::unix::fs::symlink(root.join("elsewhere.txt"), tree.join(KEEP)).unwrap();
    copied(&root, &tree, &files);
    assert_eq!((text(&tree, KEEP), text(&root, "elsewhere.txt")), (edited.clone(), "kept".to_string()), "a link in the copy is replaced, not written through");

    write(&tree, "components/a/src/stray.rs", "stale");
    let fewer: Vec<String> = files.iter().filter(|name| *name != CONTRACT).cloned().collect();
    copied(&root, &tree, &fewer);
    assert!(!tree.join(CONTRACT).exists() && !tree.join("components/a/src/stray.rs").exists());
    assert!(held()["files"].get(CONTRACT).is_none());

    fs::write(&state, "{not json").unwrap();
    assert_eq!(copied(&root, &tree, &files), files, "what cannot be read says nothing of the copy");
    assert_eq!((text(&tree, CONTRACT), &held()["format"]), (CONTRACT_TEXT.to_string(), &Value::from(1)));

    // one reader for two copies made at the same time
    let (reader, of_files) = (Reader::new(&root), digests(&root, &files));
    std::thread::scope(|scope| [at.join("work/a"), at.join("work/b")].map(|tree| { let (reader, of_files, files) = (&reader, &of_files, &files); scope.spawn(move || mirror(&tree, files, of_files, reader).unwrap()) }).map(|one| one.join().unwrap()));
    assert_eq!((text(&at, &format!("work/a/{KEEP}")), text(&at, &format!("work/b/{KEEP}"))), (edited.clone(), edited));
}

#[test]
fn a_copy_holds_the_sources_and_what_they_read_and_nothing_else() {
    let root = a_tree(&scratch("solid_listed"), false);
    for name in ["src/host/x.rs", "tools/t.rs", "tests/components/a/contract.rs", "tests/host/hostd/unit/foo.rs", "tests/host/gui/unit/bar.rs", "tests/tools/xtask/unit/baz.rs", "tests/fixtures/f.txt", "tests/stage/s.rs", "spec/s.md", "Cargo.toml", "Cargo.lock", "LICENSE"] {
        write(&root, name, "x");
    }
    for name in ["doc/d.md", "private/key", "tests/other.rs", "README.md", "components/a/skipped.log"] {
        write(&root, name, "x");
    }
    write(&root, ".gitignore", "*.log\n");
    let mut found = listed(&root).unwrap();
    found.sort();
    let mut wanted = ["Cargo.lock", "Cargo.toml", "LICENSE", "components/a/Cargo.toml", "components/a/src/lib.rs", KEEP, KEEP_TESTS, CONTRACT, "components/b/Cargo.toml", "components/b/src/lib.rs", "spec/s.md", "src/host/x.rs", "tests/components/a/contract.rs", "tests/fixtures/f.txt", "tests/host/gui/unit/bar.rs", "tests/host/hostd/unit/foo.rs", "tests/stage/s.rs", "tests/tools/xtask/unit/baz.rs", "tools/t.rs"];
    wanted.sort();
    assert_eq!(found, wanted);
}

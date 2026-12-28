//! No file of the tree is forgotten: every source is compiled by some crate, and every other file is named by something or has its reason in `tests/files.toml`.

use lico_stage::repo;
use lico_xtask::files;

#[test]
fn every_file_of_the_tree_belongs_to_a_crate_a_test_or_a_reason() {
    let all = files::of_the_tree(&repo()).unwrap();
    assert!(all.len() > 500, "{}", all.len());
    assert_eq!(files::problems(&repo(), &all).unwrap(), Vec::<String>::new());
}

/// The owner's word of 2026-12-28 (M33-P42): Lico, its tests and its tools are Rust.
#[test]
fn the_tree_holds_no_python() {
    let all = files::of_the_tree(&repo()).unwrap();
    let python: Vec<&String> = all.iter().filter(|name| [".py", ".pyi", ".pyx", ".ipynb"].iter().any(|end| name.ends_with(end)) || ["pyproject.toml", "setup.cfg", "requirements.txt"].iter().any(|own| name.rsplit('/').next() == Some(own))).collect();
    assert!(python.is_empty(), "written in Rust instead: {python:?}");
}

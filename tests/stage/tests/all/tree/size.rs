//! The size ratchet: no source or test file is over the limit of `tests/size_allowlist.toml`, except those named there, which may only shrink.

use super::sources::{listed, read, write};
use lico_stage::{repo, Folder};
use std::collections::BTreeMap;
use std::path::Path;

/// The number of lines of every source and test file.
fn counted(root: &Path, names: &[String]) -> BTreeMap<String, u64> {
    let looked_at = |name: &&String| name.ends_with(".rs") && ["src/", "tests/", "components/", "tools/"].iter().any(|top| name.starts_with(top));
    let looked_at: Vec<String> = names.iter().filter(looked_at).cloned().collect();
    read(root, &looked_at).into_iter().map(|(name, text)| (name, text.lines().count() as u64)).collect()
}

fn problems(lines: &BTreeMap<String, u64>, allowed: &BTreeMap<String, u64>, limit: u64) -> Vec<String> {
    let mut found = Vec::new();
    for (path, n) in lines {
        match allowed.get(path) {
            None if *n > limit => found.push(format!("{path} has {n} lines, over the limit of {limit}: split it, or ask the owner for an entry in tests/size_allowlist.toml")),
            Some(most) if n > most => found.push(format!("{path} grew to {n} lines; the allowlist holds it at {most} (it may only shrink)")),
            _ => {}
        }
    }
    for path in allowed.keys() {
        match lines.get(path) {
            None => found.push(format!("{path} is on the allowlist but is gone: remove the entry")),
            Some(n) if *n <= limit => found.push(format!("{path} is back to {n} lines, under the limit of {limit}: remove the entry")),
            _ => {}
        }
    }
    found
}

fn sizes(of: &[(&str, u64)]) -> BTreeMap<String, u64> {
    of.iter().map(|(name, n)| (name.to_string(), *n)).collect()
}

#[test]
fn no_source_or_test_file_is_over_the_limit_but_the_listed_ones_and_they_do_not_grow() {
    let said = lico_xtask::toml::parse(&std::fs::read_to_string(repo().join("tests/size_allowlist.toml")).unwrap()).unwrap();
    let allowed = said["files"].as_object().unwrap().iter().map(|(name, n)| (name.clone(), n.as_u64().unwrap())).collect();
    assert_eq!(said["limit"], 800);
    let lines = counted(&repo(), &listed(&repo(), &[]));
    assert!(lines.len() > 800, "the files are read from the repository: {}", lines.len());
    let found = problems(&lines, &allowed, 800);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn a_new_big_file_a_grown_one_and_an_entry_that_is_not_needed_are_named() {
    let lines = sizes(&[("src/a.rs", 801), ("src/b.rs", 800), ("src/c.rs", 1300), ("src/d.rs", 700), ("tests/e.rs", 40)]);
    let allowed = sizes(&[("src/c.rs", 1200), ("src/d.rs", 900), ("src/gone.rs", 1000)]);
    let wanted = [
        "src/a.rs has 801 lines, over the limit of 800: split it, or ask the owner for an entry in tests/size_allowlist.toml",
        "src/c.rs grew to 1300 lines; the allowlist holds it at 1200 (it may only shrink)",
        "src/d.rs is back to 700 lines, under the limit of 800: remove the entry",
        "src/gone.rs is on the allowlist but is gone: remove the entry",
    ];
    assert_eq!(problems(&lines, &allowed, 800), wanted);
    assert!(problems(&sizes(&[("src/c.rs", 1100)]), &sizes(&[("src/c.rs", 1200)]), 800).is_empty(), "it may shrink");
}

#[test]
fn the_files_of_the_components_and_the_tools_are_counted_like_those_of_the_host() {
    let folder = Folder::new();
    let files = [("src/a.rs", 3), ("tests/b.rs", 4), ("components/x/src/lib.rs", 801), ("components/x/tests/t/main.rs", 5), ("tools/xtask/src/graph.rs", 6), ("doc/c.md", 900), ("exp/d.rs", 900)];
    for (name, n) in files {
        write(folder.path(), &[(name, &"x\n".repeat(n))]);
    }
    let lines = counted(folder.path(), &files.map(|(name, _)| name.to_string()));
    assert_eq!(lines, sizes(&[("src/a.rs", 3), ("tests/b.rs", 4), ("components/x/src/lib.rs", 801), ("components/x/tests/t/main.rs", 5), ("tools/xtask/src/graph.rs", 6)]));
    assert_eq!(problems(&lines, &BTreeMap::new(), 800).len(), 1);
}

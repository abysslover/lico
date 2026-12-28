//! The records of the solid files (`tests/solid.toml`) are of the tree as it is. A record is the hash of a source of a component and of the test code of the component when
//! every small change of the file was noticed (`cargo xtask solid`). A commit that changes the file, or the tests of its component, and leaves the record as it was would
//! keep a line in the tree that says something nobody measured. The tests of the tool itself are in `tools/xtask/tests/solid_*.rs`.

use super::sources::{listed, text};
use lico_stage::repo;
use lico_xtask::solid_records::{component_of, stale, RECORDS};
use lico_xtask::solid_surface::is_test_file;

#[test]
fn every_record_of_a_solid_file_is_of_the_file_and_of_the_tests_as_they_are() {
    let old: Vec<String> = stale(&repo()).unwrap().into_iter().map(|(path, why)| format!("{path}: {why}")).collect();
    assert!(old.is_empty(), "measure them again (`cargo xtask solid again`), which takes away those that no longer hold:\n{}", old.join("\n"));
}

#[test]
fn the_records_name_tracked_sources_of_components_once_and_in_order() {
    let said = lico_xtask::toml::parse(&text(&repo(), RECORDS).unwrap()).unwrap();
    let (found, tracked) = (said["solid"].as_array().unwrap(), listed(&repo(), &[]));
    let names: Vec<&str> = found.iter().map(|r| r["file"].as_str().unwrap()).collect();
    assert!(names.windows(2).all(|pair| pair[0] < pair[1]), "one record a file, in order (the measure writes them so)");
    // the number is written here so that a record cannot come or go unseen: a file that was made solid raises it, a file whose record was dropped lowers it, and either is
    // said in the commit that changes this line
    assert_eq!(names.len(), 79);
    let hash = |value: &serde_json::Value| value.as_str().is_some_and(|s| s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')));
    for (r, name) in found.iter().zip(names) {
        assert!(tracked.iter().any(|t| t == name) && component_of(name).is_some() && !is_test_file(name), "{name}");
        assert!(hash(&r["source"]) && hash(&r["tests"]) && r["changes"].as_u64() >= Some(1), "{r}");
    }
}

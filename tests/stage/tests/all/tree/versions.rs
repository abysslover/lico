//! The version rule of `spec/versioning.md`: a new component starts at 0.0.1, an agent only raises the patch, a minor or a major step needs the owner's words
//! (`tests/version_steps_approved.toml`).

use super::sources::{committed, git, names};
use lico_stage::repo;
use lico_xtask::toml::parse;
use serde_json::{json, Value};

/// The three packages of the program: the library, the window, the executable.
const PROGRAM: [&str; 3] = ["src/host/hostd/Cargo.toml", "src/host/gui/Cargo.toml", "src/host/lico/Cargo.toml"];

fn numbers(version: &str) -> [u64; 3] {
    version.split('.').map(|n| n.parse().unwrap()).collect::<Vec<_>>().try_into().unwrap()
}

/// Why the step of a crate from `old` (none: it is new) to `new` is not allowed.
fn refused(name: &str, old: Option<&str>, new: &str, approved: &[Value]) -> Option<String> {
    if approved.iter().any(|step| step["crate"] == name && step["from"].as_str() == old && step["to"] == new) {
        return None;
    }
    let Some(old) = old else {
        return (new != "0.0.1").then(|| format!("{name} is new and starts at {new}: a new component starts at 0.0.1"));
    };
    let ([a, b, c], [x, y, z]) = (numbers(old), numbers(new));
    if old == new || ((x, y) == (a, b) && z > c) || (c == 99 && (x, y, z) == (a, b + 1, 0)) {
        return None;
    }
    Some(if (x, y, z) < (a, b, c) {
        format!("{name} goes down from {old} to {new}: a version is never lowered or reused")
    } else {
        format!("{name} goes from {old} to {new}: an agent raises only the patch (the minor at the carry from 99); a bigger step needs the owner's words in tests/version_steps_approved.toml")
    })
}

fn name_and_version(manifest: &str) -> (String, String) {
    let package = parse(manifest).unwrap()["package"].take();
    (package["name"].as_str().unwrap().to_string(), package["version"].as_str().unwrap().to_string())
}

/// What is wrong with the manifests: each with its text now and its text in the commit before.
fn problems(manifests: &[(String, String, Option<String>)], approved: &[Value]) -> Vec<String> {
    let mut found = Vec::new();
    for (path, now, before) in manifests {
        if before.is_none() && PROGRAM.contains(&path.as_str()) {
            continue; // the program is never new: there is no history to read
        }
        let (name, version) = name_and_version(now);
        let old = before.as_deref().map(|text| name_and_version(text).1);
        found.extend(refused(&name, old.as_deref(), &version, approved).map(|why| format!("{path}: {why}")));
    }
    found
}

fn read(name: &str) -> String {
    std::fs::read_to_string(repo().join(name)).unwrap()
}

#[test]
fn no_crate_takes_a_step_that_the_rule_does_not_allow() {
    let root = repo();
    let known = git(&root, &["ls-tree", "-r", "--name-only", "HEAD"]);
    let mut paths = PROGRAM.map(str::to_string).to_vec();
    paths.extend(names(&root).into_iter().filter(|name| name.starts_with("components/") && name.ends_with("/Cargo.toml") && name.split('/').count() == 3));
    assert!(paths.len() > 50, "the components are read from the repository: {}", paths.len());
    let old: Vec<String> = paths.iter().filter(|path| known.lines().any(|name| name == path.as_str())).cloned().collect();
    assert!(old.len() > 50, "the commit before has them too: {}", old.len());
    let mut before = committed(&root, &old);
    let manifests: Vec<_> = paths.into_iter().map(|path| (path.clone(), read(&path), before.remove(&path))).collect();
    let approved = parse(&read("tests/version_steps_approved.toml")).unwrap()["step"].as_array().cloned().unwrap_or_default();
    let found = problems(&manifests, &approved);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn the_patch_the_carry_and_a_recorded_step_pass_and_every_other_step_is_refused() {
    for (old, new) in [(None, "0.0.1"), (Some("0.0.1"), "0.0.2"), (Some("0.9.39"), "0.9.40"), (Some("0.0.99"), "0.1.0"), (Some("0.0.7"), "0.0.7")] {
        assert_eq!(refused("c", old, new, &[]), None, "{old:?} to {new}");
    }
    let cases = [
        (None, "0.1.0", "starts at 0.1.0"), (None, "1.0.0", "starts at 1.0.0"), (Some("0.0.7"), "0.1.0", "needs the owner"), (Some("0.0.98"), "0.1.0", "needs the owner"),
        (Some("0.9.40"), "1.0.0", "needs the owner"), (Some("0.9.40"), "0.9.39", "never lowered"), (Some("1.0.0"), "0.1.0", "never lowered"),
    ];
    for (old, new, why) in cases {
        assert!(refused("c", old, new, &[]).is_some_and(|said| said.contains(why)), "{old:?} to {new}");
    }
    let approved = [json!({"crate": "c", "from": "0.0.7", "to": "0.1.0", "approved": "words"})];
    assert_eq!(refused("c", Some("0.0.7"), "0.1.0", &approved), None);
    assert!(refused("c", Some("0.0.7"), "0.2.0", &approved).is_some(), "a recorded step is that step and no other");
    assert!(refused("d", Some("0.0.7"), "0.1.0", &approved).is_some(), "and of that crate only");
}

#[test]
fn the_manifest_that_broke_the_rule_is_named_and_the_commit_before_is_what_it_is_held_to() {
    let manifest = |name: &str, version: &str| format!("[package]\nname = \"{name}\"\nversion = \"{version}\"\n");
    let new = ("components/a/Cargo.toml".to_string(), manifest("a", "0.1.0"), None);
    let raised = ("components/b/Cargo.toml".to_string(), manifest("b", "0.0.2"), Some(manifest("b", "0.0.1")));
    let program = (PROGRAM[0].to_string(), manifest("lico-host", "0.10.1"), None);
    assert_eq!(problems(&[new, raised, program], &[]), ["components/a/Cargo.toml: a is new and starts at 0.1.0: a new component starts at 0.0.1"]);
}

#[test]
fn the_rule_is_written_where_the_agents_are_pointed() {
    let spec = read("spec/versioning.md");
    for named in ["tests/stage/tests/all/tree/versions.rs", "tests/version_steps_approved.toml", "starts at `0.0.1`"] {
        assert!(spec.contains(named), "spec/versioning.md no longer names {named}");
    }
    assert!(read("CONTRIBUTING.md").contains("spec/versioning.md"));
}

/// `lico --version` is read from the library, the window and the executable are built from the same checkout: another number in one of them would name a program that nobody built.
#[test]
fn the_three_packages_of_the_program_carry_one_version() {
    let versions = PROGRAM.map(|path| name_and_version(&read(path)).1);
    assert!(versions.iter().all(|version| *version == versions[0]), "{versions:?}");
}

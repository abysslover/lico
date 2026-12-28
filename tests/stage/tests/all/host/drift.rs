//! `cargo drift`: what an agy or a Codex that updated itself does otherwise than its record says is told and stops nothing; `accept` moves the record to it. Stand-ins are asked here, never the
//! installed programs, and only copies of the records are changed.

use lico_stage::drift::{generate_schema, line, version_of, Drift, Generated, PROGRAMS};
use lico_stage::provider_record::{json_of, problems, recorded_schema, Offered};
use lico_stage::{repo, stand_in, Folder};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

const CODEX_RECORD: &str = "src/host/adapters/codex/capabilities.json";
const SCHEMA: &str = "tests/fixtures/codex_app_server/schema";

/// Puts a program NAME into `folder`; `$n` is the number of this start.
fn put(folder: &Path, name: &str, body: &str) -> PathBuf {
    std::fs::create_dir_all(folder).unwrap();
    let program = folder.join(name);
    lico_testkit::stand_in(&program, &format!("#!/bin/sh\necho x >> '{0}.starts'\nn=$(wc -l < '{0}.starts')\n{body}\n", program.display()));
    program
}

fn starts(program: &Path) -> usize {
    std::fs::read_to_string(format!("{}.starts", program.display())).unwrap().lines().count()
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let (from, to) = (entry.path(), to.join(entry.file_name()));
        if entry.file_type().unwrap().is_dir() {
            copy(&from, &to);
        } else {
            std::fs::write(&to, std::fs::read(&from).unwrap()).unwrap();
        }
    }
}

/// A copy of what names the versions, and a folder for the programs.
fn tree(folder: &Folder) -> Drift {
    for part in ["src/host/adapters", "tests/fixtures", "tests/stage"] {
        copy(&repo().join(part), &folder.join("tree").join(part));
    }
    Drift { root: folder.join("tree"), path: folder.folder("bin").into(), listens: Duration::ZERO }
}

/// Every file below `at` with what it holds.
fn all_files(at: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut open = vec![at.to_path_buf()];
    while let Some(folder) = open.pop() {
        for path in std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
            if path.is_dir() { open.push(path) } else { drop(found.insert(path.strip_prefix(at).unwrap().to_str().unwrap().into(), std::fs::read(&path).unwrap())) }
        }
    }
    found
}

/// A Codex of version 9.9.9 that generates the schema in `schema`.
fn newer_codex(folder: &Folder, schema: &Path) -> PathBuf {
    put(&folder.join("bin"), "codex", &format!("if [ \"$1\" = --version ]; then echo 'codex-cli 9.9.9'; else mkdir -p \"$4\" && cp '{}'/*.json \"$4\"/; fi", schema.display()))
}

/// The recorded schema with one more request of the server.
fn schema_with_a_new_request(folder: &Folder) -> PathBuf {
    let other = folder.join("generated");
    copy(&recorded_schema(), &other);
    let mut requests = json_of(&other.join("ServerRequest.json"));
    let mut more = requests["oneOf"][0].clone();
    more["properties"]["method"] = json!({"enum": ["invented/request"], "type": "string"});
    requests["oneOf"].as_array_mut().unwrap().push(more);
    std::fs::write(other.join("ServerRequest.json"), requests.to_string()).unwrap();
    other
}

#[test]
fn the_version_is_what_the_installed_program_says_and_none_when_it_is_not_there() {
    let folder = Folder::new();
    put(&folder.join("bin"), "agy", "echo 'agy 9.8.7'");
    let at = |place: &str| Drift { root: folder.path().into(), path: folder.join(place).into(), listens: Duration::ZERO };
    assert_eq!(at("bin").live("agy").as_deref(), Some("9.8.7"));
    assert_eq!(at("empty").live("agy"), None);
    put(&folder.join("mute"), "agy", "echo hello");
    assert_eq!(at("mute").live("agy"), None);
}

#[test]
fn a_program_is_ok_only_when_the_versions_agree_and_nothing_differs() {
    let none: [String; 0] = [];
    assert_eq!(line("agy", Some("1.2.3"), Some("1.2.3"), &none), "agy 1.2.3 ok");
    assert_eq!(line("agy", Some("1.2.3"), Some("1.2.4"), &none), "agy 1.2.4 differs: the record describes 1.2.3");
    assert_eq!(line("agy", Some("1.2.3"), Some("1.2.3"), &["the mode".into(), "more".into()]), "agy 1.2.3 differs: the mode");
    assert!(line("agy", Some("1.2.3"), None, &none).contains("not installed"));
}

#[test]
fn accept_moves_the_version_in_every_file_that_names_it_and_leaves_every_other_letter() {
    let folder = Folder::new();
    let drift = tree(&folder);
    let old = drift.pinned("agy").unwrap();
    std::fs::write(drift.root.join("tests/stage/near.txt"), format!("1{old} \"{old}0\" \"{old}.1\" as {old} said \"{old}\" `{old}`")).unwrap();
    let before = all_files(&drift.root);
    let changed = drift.accept("agy", "9.9.9").unwrap();
    for known in ["src/host/adapters/README.md", "src/host/adapters/agy/capabilities.json", "tests/stage/src/stand_in/agy.rs", "tests/fixtures/agy_acp/turn_with_permission.json"] {
        assert!(changed.iter().any(|file| file == known), "{known}: {changed:?}");
    }
    assert_eq!(drift.pinned("agy").as_deref(), Some("9.9.9"));
    let after = all_files(&drift.root);
    assert_eq!(after["tests/stage/near.txt"], format!("1{old} \"{old}0\" \"{old}.1\" as {old} said \"9.9.9\" `9.9.9`").into_bytes());
    for (file, was) in &before {
        let named = changed.contains(file);
        assert_eq!(after[file] != *was, named, "{file}");
        let Ok(was) = std::str::from_utf8(was) else { continue }; // such as what an interpreter keeps beside a file
        let moved = was.replace(&format!("\"{old}\""), "\"9.9.9\"").replace(&format!("`{old}`"), "`9.9.9`");
        assert_eq!(moved, String::from_utf8_lossy(&after[file]), "{file}");
    }
    assert_eq!(drift.accept("agy", "9.9.9").unwrap(), [""; 0]);
}

#[test]
fn accept_of_codex_takes_the_schema_too_and_asks_nothing_when_it_is_that_version_already() {
    let folder = Folder::new();
    let drift = tree(&folder);
    let old = drift.pinned("codex").unwrap();
    let codex = newer_codex(&folder, &schema_with_a_new_request(&folder));
    let changed = drift.accept("codex", "9.9.9").unwrap();
    assert!(changed.iter().any(|file| file == CODEX_RECORD) && changed.iter().any(|file| file == SCHEMA), "{changed:?}");
    assert_eq!(drift.pinned("codex").as_deref(), Some("9.9.9"));
    let asked = starts(&codex);
    assert_eq!(asked, 2, "the version and the schema");
    assert_eq!(drift.accept("codex", "9.9.9").unwrap(), [""; 0]);
    assert_eq!(starts(&codex), asked);
    assert!(!all_files(&drift.root).values().any(|text| String::from_utf8_lossy(text).contains(&format!("\"{old}\""))));
    // a tree without a record: nothing is touched
    let nothing = Drift { root: folder.folder("nothing"), path: folder.join("bin").into(), listens: Duration::ZERO };
    for name in PROGRAMS {
        assert_eq!((nothing.pinned(name), nothing.accept(name, "9.9.9").unwrap()), (None, vec![]), "{name}");
    }
    assert_eq!(starts(&codex), asked);
}

#[test]
fn a_codex_that_cannot_give_its_schema_leaves_the_record_as_it_was() {
    let folder = Folder::new();
    let drift = tree(&folder);
    put(&folder.join("bin"), "codex", "if [ \"$1\" = --version ]; then echo 'codex-cli 9.9.9'; else echo 'no space' >&2; exit 1; fi");
    let before = all_files(&drift.root);
    let (end, said) = drift.run(&["accept", "codex"]);
    assert!(end == 1 && said[0].contains("no space"), "{end} {said:?}");
    assert!(before == all_files(&drift.root));
    // nor does one whose schema is not whole
    for (name, text) in [("ServerRequest.json", "{}"), ("ClientNotification.json", "{\"oneOf\": [")] {
        let half = folder.join("half");
        copy(&recorded_schema(), &half);
        std::fs::write(half.join(name), text).unwrap();
        newer_codex(&folder, &half);
        let (end, said) = drift.run(&["accept", "codex"]);
        assert!(end == 1 && said[0].contains(name), "{end} {said:?}");
        assert!(before == all_files(&drift.root), "{name}");
    }
}

#[test]
fn following_a_newer_codex_moves_the_version_the_day_the_hashes_and_the_copy_and_no_decision() {
    let folder = Folder::new();
    let other = schema_with_a_new_request(&folder);
    let codex = newer_codex(&folder, &other);
    let (record, recorded) = (folder.join("capabilities.json"), folder.join("schema"));
    std::fs::write(&record, std::fs::read(repo().join(CODEX_RECORD)).unwrap()).unwrap();
    copy(&recorded_schema(), &recorded);
    let (before, old) = (json_of(&record), std::fs::read_to_string(&record).unwrap());
    Generated::by(&codex).unwrap().follow(&record, &recorded, "2027-01-02").unwrap();
    let after = json_of(&record);
    let version = &after["version"];
    assert_eq!((&version["cli"], &version["checked"], &version["pinned"]), (&json!("9.9.9"), &json!("2027-01-02"), &json!(true)));
    let with = version["fixtures_recorded_with"].as_str().unwrap();
    assert!(with.contains("9.9.9") && !with.contains(before["version"]["cli"].as_str().unwrap()), "{with}");
    let (generated, now) = (Offered::of(&other), &after["protocol_schema"]);
    assert_eq!(now["sha256"], generated.hashes);
    assert_eq!(Offered::of(&recorded).hashes, generated.hashes);
    assert_ne!(now["sha256"]["ServerRequest.json"], before["protocol_schema"]["sha256"]["ServerRequest.json"]);
    assert_eq!(now["server_requests"], json!(generated.server_requests));
    assert!(generated.server_requests.iter().any(|method| method == "invented/request"));
    assert_eq!((&now["client_requests"], &now["server_notifications"]), (&json!(generated.client_requests.len()), &json!(generated.notifications.len())));
    // no other letter moved
    let new = std::fs::read_to_string(&record).unwrap();
    let rest = |text: &str| text[text.find("\"handshake\"").unwrap()..].to_string();
    assert_eq!(rest(&new), rest(&old));
    let kept = new.lines().filter(|text| old.lines().any(|known| known == *text)).count();
    assert_eq!(new.lines().count() - kept, 5, "the version, the day, with what the turns were recorded, one hash and the new request");
    // what the decisions no longer cover is told
    assert_eq!(problems(&after, "9.9.9", &generated), ["server request invented/request has no handling decision"]);
}

#[test]
fn a_codex_that_generates_another_schema_differs_and_the_one_of_the_record_does_not() {
    let folder = Folder::new();
    let drift = tree(&folder);
    let pinned = drift.pinned("codex").unwrap();
    let says = |schema: &Path, version: &str| {
        put(&folder.join("bin"), "codex", &format!("if [ \"$1\" = --version ]; then echo 'codex-cli {version}'; else mkdir -p \"$4\" && cp '{}'/*.json \"$4\"/; fi", schema.display()));
        drift.differences("codex")
    };
    assert_eq!(says(&recorded_schema(), &pinned), [""; 0]);
    let other = says(&schema_with_a_new_request(&folder), "9.9.9");
    for word in ["9.9.9 is not the pinned", "protocol schema differs", "invented/request has no handling decision", "not the recorded one"] {
        assert!(other.iter().any(|one| one.contains(word)), "{word}: {other:?}");
    }
    // the recorded turn is asked of the new schema too
    let narrow = folder.join("narrow");
    copy(&recorded_schema(), &narrow);
    let file = narrow.join("ServerNotification.json");
    std::fs::write(&file, std::fs::read_to_string(&file).unwrap().replace("\"turn/started\"", "\"turn/begun\"")).unwrap();
    let gone = says(&narrow, &pinned);
    assert!(gone.iter().any(|one| one.contains("turn/started: not in ServerNotification.json")), "{gone:?}");
    // a schema that is not whole ends the comparison, not the check
    assert!(says(&folder.folder("none"), &pinned)[0].contains("the comparison broke off"));
}

#[test]
fn an_agy_that_answers_otherwise_than_its_record_differs_and_the_recorded_one_does_not() {
    let folder = Folder::new();
    let drift = tree(&folder);
    let says = |more: &str| {
        put(&folder.join("bin"), "agy", &format!("'{}' agy \"$@\"{more}", stand_in().display()));
        drift.differences("agy")
    };
    assert_eq!(says(""), [""; 0]);
    let pinned = drift.pinned("agy").unwrap();
    let changes = [
        (format!("s/{pinned}/9.9.9/g"), vec!["the version", "agentInfo"]),
        ("s/\"protocolVersion\":1/\"protocolVersion\":2/".into(), vec!["protocolVersion"]),
        ("s/\"loadSession\":true/\"loadSession\":false/".into(), vec!["loadSession"]),
        ("s/\"audio\":true/\"audio\":false/".into(), vec!["promptCapabilities"]),
        ("s/\"fork\":{}/\"forked\":{}/".into(), vec!["sessionCapabilities"]),
        ("s/gemini-api-key/gemini-key/".into(), vec!["authMethods"]),
        ("s/{\"sessions\":\\[\\]}/{\"sessions\":[],\"next\":1}/".into(), vec!["session/list in an empty home"]),
        ("s/\"_meta\":{},//".into(), vec!["the answer of session/new"]),
        ("s/\"availableModels\"/\"known\":1,\"availableModels\"/".into(), vec!["its models"]),
        ("s/\"modelId\"/\"id\"/g".into(), vec!["one of its models"]),
        ("s/\"currentModelId\":\"[^\"]*\"/\"currentModelId\":\"\"/".into(), vec!["a current model"]),
        ("s/\"currentModeId\":\"default\"/\"currentModeId\":\"plan\"/".into(), vec!["the mode"]),
        ("s/\"id\":\"accept-edits\"/\"id\":\"accept\"/".into(), vec!["the modes"]),
        ("s/\"usage_update\"/\"usage\"/".into(), vec!["what follows session/new"]),
        ("s/-32603/-32001/".into(), vec!["session/resume of an unknown session"]),
        ("s/-32002/-32001/".into(), vec!["session/load of an unknown session", "session/prompt to an unknown session"]),
        ("s/-32601/-32001/".into(), vec!["an unknown method"]),
    ];
    for (change, told) in changes {
        let found = says(&format!(" | sed -u '{change}'"));
        let what: Vec<&str> = found.iter().map(|one| one.split(" is ").next().unwrap()).collect();
        assert_eq!(what, told, "{change}: {found:?}");
    }
    assert!(says(" > /dev/null")[0].contains("the comparison broke off"));
}

#[test]
fn a_check_says_and_keeps_what_it_finds_and_never_fails() {
    let folder = Folder::new();
    let drift = tree(&folder);
    let old = drift.pinned("agy").unwrap();
    put(&folder.join("bin"), "agy", &format!("'{}' agy \"$@\" | sed -u 's/{old}/9.9.9/g'", stand_in().display()));
    let (end, said) = drift.run(&["check"]);
    assert_eq!(end, 0);
    assert!(said.len() == 2 && said[0].starts_with("agy 9.9.9 differs: the version is \"9.9.9\"") && said[1].starts_with("codex not installed"), "{said:?}");
    let kept: Value = json_of(&drift.root.join("private/drift/last.json"));
    assert_eq!((&kept["agy"]["live"], &kept["agy"]["pinned"], &kept["agy"]["line"], &kept["codex"]["live"]), (&json!("9.9.9"), &json!(old), &json!(said[0]), &Value::Null));
    assert_eq!(kept["agy"]["differences"].as_array().unwrap().len(), 2);

    let (end, said) = drift.run(&["accept", "agy"]);
    assert!(end == 0 && said[0].starts_with("agy: the pin is 9.9.9 in ") && said.last().unwrap() == "agy 9.9.9 ok", "{said:?}");
    let (end, said) = drift.run(&["accept", "agy"]);
    assert!(end == 0 && said[0].ends_with("in 0 files (it already was)"), "{said:?}");
    assert_eq!(drift.run(&["check"]).1[0], "agy 9.9.9 ok");
    assert_eq!(drift.run(&["accept", "codex"]).0, 2, "it is not installed");
    for wrong in [&["nonsense"][..], &[], &["accept"], &["accept", "claude"]] {
        let (end, said) = drift.run(wrong);
        assert!(end == 2 && said[0].starts_with("cargo drift check"), "{wrong:?}: {said:?}");
    }
}

#[test]
fn a_start_that_a_signal_ended_is_made_once_more_and_any_other_failure_is_told_at_once() {
    let folder = Folder::new();
    let out = folder.join("out");
    let schema = |program: &Path| generate_schema(program, &out);
    let version = |program: &Path| version_of(program).map(drop);
    let asks: [(&str, &dyn Fn(&Path) -> Result<(), String>); 2] = [("schema", &schema), ("version", &version)];
    for (name, ask) in asks {
        let program = |kind: &str, body: &str| put(&folder.join(name).join(kind), "codex", body);
        let stopped = program("stopped_once", "if [ \"$n\" = 1 ]; then kill -KILL $$; fi\nif [ \"$1\" = --version ]; then echo 'codex-cli 9.9.9'; else mkdir -p \"$4\"; fi");
        assert_eq!((ask(&stopped), starts(&stopped)), (Ok(()), 2), "{name}");
        let failed = program("failed", "echo 'no space left on device' >&2; exit 1");
        let why = ask(&failed).unwrap_err();
        assert!(starts(&failed) == 1 && why.contains("1 start(s), code 1") && why.contains("no space left on device"), "{name}: {why}");
        let twice = program("stopped_twice", "kill -KILL $$");
        let why = ask(&twice).unwrap_err();
        assert!(starts(&twice) == 2 && why.contains("2 start(s), code -9"), "{name}: {why}");
    }
    assert!(out.is_dir());
    let long = put(&folder.join("long"), "codex", &format!("echo 'FIRST{}LAST' >&2; exit 3", "x".repeat(600)));
    let why = version_of(&long).unwrap_err();
    assert!(why.contains("code 3") && why.ends_with(&format!(": {}LAST", "x".repeat(296))), "the last 300 letters: {why}");
}

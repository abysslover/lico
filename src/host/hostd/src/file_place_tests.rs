//! Where dropped files end up for a session that works here, for one that works elsewhere, and what is never copied.

use super::*;
use crate::test_shared::{config, shared_with, Scratch, World};
use std::os::unix::fs::symlink;
use std::sync::Arc;

const AWAY: &str = "away";
const HERE: &str = "here";
const PANE: &str = "pane";

/// A host with a session on `gpu-box`, one here, and a local model whose endpoint is there and whose tools are here; `ssh` runs the command on this machine.
fn world() -> World {
    let dir = Scratch::new("file_place");
    let tmp = dir.0.join("tmp");
    std::fs::create_dir(&tmp).unwrap();
    std::fs::create_dir(dir.0.join("far_home")).unwrap();
    let ssh = dir.0.join("ssh.sh");
    lico_testkit::stand_in(&ssh, &format!("#!/bin/sh\nfor last; do :; done\nexport TMPDIR={} HOME={}\nunset XDG_STATE_HOME\nexec sh -c \"$last\"\n", tmp.display(), dir.0.join("far_home").display()));
    let mut cfg = config(&dir.0.join("state"));
    cfg.ssh_bin = ssh;
    let w = World::attach(Arc::new(shared_with(cfg)), dir, &[AWAY, HERE, PANE]);
    let target = |pane_host| lico_driver::Target { ssh_host: Some("gpu-box".into()), pane_host, ..lico_driver::Target::simple("127.0.0.1:8000".parse().unwrap(), lico_driver::Api::OpenAi, "m") };
    w.with(AWAY, |s| s.settings.target = Some(target(lico_driver::PaneHost::Auto)));
    w.with(PANE, |s| s.settings.target = Some(target(lico_driver::PaneHost::Local)));
    w
}

#[test]
fn the_paths_are_those_the_tools_of_the_session_can_open() {
    let w = world();
    let file = w.dir.0.join("my notes.txt");
    std::fs::write(&file, "words").unwrap();
    let link = w.dir.0.join("link.txt");
    symlink(&file, &link).unwrap();
    let asked = json!([file, link]);
    for session in [HERE, PANE] {
        assert_eq!(Value::Object(place(&w.shared, session, &asked).unwrap()), json!({"paths": asked}), "{session}: the tools are here, so is the file");
    }
    let there = place(&w.shared, AWAY, &asked).unwrap();
    assert_eq!(there["ssh_host"], "gpu-box");
    let paths: Vec<&str> = there["paths"].as_array().unwrap().iter().map(|p| p.as_str().unwrap()).collect();
    assert!(paths.iter().all(|p| p.starts_with(w.dir.0.join("tmp/lico-files-").to_str().unwrap()) && std::fs::read_to_string(p).unwrap() == "words"), "{paths:?}");
    assert!(paths[0].ends_with("/my notes.txt") && paths[1].ends_with("/link.txt"), "a link is followed and keeps its name: {paths:?}");
    // an account on another computer decides for the other programs
    let account = crate::accounts::of(&w.shared).lock().unwrap().create_with("claude", "far", Some("gpu-box")).unwrap().id;
    w.with(HERE, |s| s.account = Some(account.clone()));
    assert_eq!(works_on(&w.shared, HERE).as_deref(), Some("gpu-box"));
}

#[test]
fn a_folder_a_missing_file_and_the_hosts_own_state_are_not_copied() {
    let w = world();
    let own = w.shared.cfg.accounts_dir.join("accounts.json");
    std::fs::write(&own, "{}").unwrap();
    let sly = w.dir.0.join("sly");
    symlink(&own, &sly).unwrap();
    let ok = w.dir.0.join("ok");
    std::fs::write(&ok, "x").unwrap();
    for (path, code) in [(w.dir.0.clone(), "file_not_regular"), (w.dir.0.join("nothing"), "file_missing"), (own, "folder_protected"), (sly, "folder_protected")] {
        assert_eq!(place(&w.shared, AWAY, &json!([ok, path])), Err(code), "{}", path.display());
    }
    assert_eq!(std::fs::read_dir(w.dir.0.join("tmp")).unwrap().count(), 0, "one that cannot be copied stops them all");
    assert_eq!(place(&w.shared, "nobody", &json!([ok])), Err("unknown_session"));
}

#[test]
fn a_request_names_one_to_32_absolute_paths() {
    for (paths, fine) in [(json!(["/a"]), true), (json!(vec!["/a"; 32]), true), (json!(vec!["/a"; 33]), false), (json!([]), false), (json!(["a"]), false), (json!(["/a", 3]), false), (json!(["/a\nb"]), false), (json!("/a"), false)] {
        assert_eq!(valid_paths(&paths), fine, "{paths}");
    }
}

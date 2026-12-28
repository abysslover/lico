//! Folders and files of another computer: listed, read and looked at for git as those of this one, with what must not be read refused.

use super::{all, bench, holds, printed, quoted, text, with_http, BOX};
use lico_stage::{centre, wait_until, Desk, Folder, Start};
use serde_json::{json, Value};
use std::os::unix::fs::symlink;
use std::time::{Duration, Instant};

#[test]
fn a_folder_and_a_file_of_another_computer_are_read_the_same_way_through_the_socket_the_command_line_and_http() {
    let folder = Folder::new();
    let bench = bench(&folder);
    let (host, api) = with_http(&folder, Start::default().args(bench.computers.args()));
    let mut conn = host.conn();
    let home = conn.ok(json!({"op": "folder.list", "cwd": "~", "ssh_host": BOX}));
    assert_eq!((home["cwd"].as_str(), home["ssh_host"].as_str(), all(&home["entries"], "name")), (Some(text(&bench.home)), Some(BOX), vec!["projects"]), "`~` is the home there");
    let whole = conn.ok(json!({"op": "folder.list", "cwd": "~", "show_hidden": true, "ssh_host": BOX}));
    assert!(all(&whole["entries"], "name").contains(&".local"), "{whole}");

    const PROJECT: &str = "~/projects/experiment";
    let listed = printed(&host, &["files", PROJECT, "--ssh-host", BOX]);
    assert_eq!((listed["cwd"].as_str(), listed["ssh_host"].as_str()), (Some(text(&bench.project)), Some(BOX)));
    assert_eq!(all(&listed["entries"], "name"), ["sub", "escape_link", "README.md", "report.html"]);
    assert_eq!(listed["entries"][1]["kind"], "file", "a link is what it leads to");
    let hidden = printed(&host, &["files", PROJECT, "--hidden", "--ssh-host", BOX]);
    assert!(all(&hidden["entries"], "name").contains(&".env.local"), "{hidden}");
    assert_eq!(api("GET", &format!("/v1/files?cwd={}&ssh_host={BOX}&hidden=1", quoted(PROJECT)), None), (200, hidden));

    let readme = bench.project.join("README.md");
    let read = conn.ok(json!({"op": "folder.read", "path": readme, "ssh_host": BOX}));
    assert!(read["ssh_host"] == BOX && read["binary"] == false && read["text"].as_str().unwrap().contains("Remote GPU Experiment"), "{read}");
    assert_eq!(printed(&host, &["files", "--read", "~/projects/experiment/README.md", "--ssh-host", BOX]), read);
    assert_eq!(api("GET", &format!("/v1/files/read?path={}&ssh_host={BOX}", quoted(text(&readme))), None), (200, read));

    // a link is followed, but not to a device and not into what Lico keeps there
    let own = bench.home.join(".local/state/lico");
    for (name, to) in [("sub_link", bench.project.join("sub")), ("devnull_link", "/dev/null".into()), ("secret_link", own.join("secret.txt"))] {
        symlink(to, bench.project.join(name)).unwrap();
    }
    conn.ok(json!({"op": "folder.read", "path": bench.project.join("escape_link"), "ssh_host": BOX}));
    assert_eq!(all(&conn.ok(json!({"op": "folder.list", "cwd": bench.project.join("sub_link"), "ssh_host": BOX}))["entries"], "name"), ["notes.txt"]);
    let mut refused = |request: Value| conn.refused(request);
    for (path, why) in [(bench.project.join("devnull_link"), "file_not_regular"), (bench.project.join("secret_link"), "folder_protected"), (own.join("secret.txt"), "folder_protected")] {
        assert_eq!(refused(json!({"op": "folder.read", "path": path, "ssh_host": BOX})), why, "{}", path.display());
    }
    assert_eq!(refused(json!({"op": "folder.list", "cwd": own, "ssh_host": BOX})), "folder_protected");
    assert_eq!(refused(json!({"op": "folder.list", "cwd": "~", "ssh_host": "-oProxyCommand=id"})), "bad_request");
    assert_eq!(refused(json!({"op": "folder.list", "cwd": "~", "ssh_host": "offline-box"})), "ssh_unreachable");
    assert_eq!(refused(json!({"op": "folder.read", "path": "/etc/hostname", "ssh_host": "offline-box"})), "ssh_unreachable");
    let (code, away) = api("GET", "/v1/files?cwd=~&ssh_host=offline-box", None);
    assert_eq!((code, away["ok"].as_i64(), away["error"].as_str()), (503, Some(0), Some("ssh_unreachable")));

    let git = conn.ok(json!({"op": "folder.git", "cwd": bench.project.join("sub"), "ssh_host": BOX}));
    assert!(git["is_git"] == true && git["repo"] == text(&bench.project) && git["ssh_host"] == BOX, "{git}");
    let none = conn.ok(json!({"op": "folder.git", "cwd": bench.home, "ssh_host": BOX}));
    assert!(none["is_git"] == false && none["ssh_host"] == BOX, "{none}");
}

/// The window stays usable while a computer does not answer, a folder of another computer opens no program of this one, and a session that is started in it runs there.
#[test]
fn the_files_window_goes_to_another_computer_and_back_and_starts_a_session_in_its_folder() {
    let desk = Desk::new();
    let bench = bench(&desk.folder);
    let (home, project) = (text(&bench.home), text(&bench.project));
    let near = desk.folder.folder("near");
    std::fs::write(near.join("near.txt"), "a file of this computer\n").unwrap();
    let (opener, opened) = (desk.folder.join("opener"), desk.folder.join("opened.txt"));
    lico_testkit::stand_in(&opener, &format!("#!/bin/sh\necho \"$@\" > '{}'\n", opened.display()));
    desk.set("LICO_OPEN_CMD", &opener).set("LICO_NO_AUTO_OPEN", "1").host(0, &bench.computers.args());
    let mut conn = desk.conn();
    conn.ok(json!({"op": "account.create", "provider": "claude", "label": "Near"}));
    let account = super::account_there(&mut conn, "claude", "GPUBox", BOX);
    desk.last_in(&near, json!({}));
    let window = desk.open();
    let files = |mode: &'static str, computer: Option<&'static str>| {
        window.until(move |u| u["panel"]["files"]["mode"] == mode && u["panel"]["files"]["ssh_host"].as_str() == computer && u["toolbar"]["buttons"].as_array().unwrap().iter().all(|b| b["rect"].is_array()))
    };
    let press = |u: &Value, button: &str| window.click(centre(&super::button(u, button)["rect"]));
    let choose = |computer: &str| {
        let item = window.when(|u| super::drawn(&u["toolbar"]["host_popup"]["items"], |i| i["host"] == computer).filter(|_| u["toolbar"]["host_popup"]["open"] == true));
        window.click(centre(&item["rect"]));
    };

    window.key("ctrl+e");
    let u = files("dir", None);
    assert_eq!(u["panel"]["files"]["cwd"], text(&near.canonicalize().unwrap()));
    let button = super::button(&u, "files_host");
    assert!(button["label"] == "Host: local v" && button["enabled"] == true && u["toolbar"]["host_popup"]["open"] == false, "{button}");
    press(&u, "files_host");
    let u = window.until(|u| u["toolbar"]["host_popup"]["open"] == true && u["toolbar"]["host_popup"]["items"].as_array().unwrap().iter().all(|i| i["rect"].is_array()));
    assert_eq!(all(&u["toolbar"]["host_popup"]["items"], "label"), ["* local (this machine)", "  ssh: gpu-box", "  ssh: build-srv", "  ssh: offline-box", "  ssh: hang-box"]);
    window.key("Escape");
    let u = window.until(|u| u["toolbar"]["host_popup"]["open"] == false);
    assert!(u["panel"]["files"]["ssh_host"].is_null() && bench.computers.calls().is_empty(), "the list is only looked at: no computer is asked");

    // one that does not answer: the window says so at once and can be told to stop waiting
    window.key("h");
    choose("hang-box");
    wait_until(|| desk.folder.join("hang_started.txt").exists());
    let since = Instant::now();
    let u = window.until(|u| u["panel"]["files"]["mode"] == "loading");
    assert!(since.elapsed() < Duration::from_millis(600), "{:?}", since.elapsed());
    assert!(u["panel"]["files"]["ssh_host"] == "hang-box" && u["panel"]["files"]["loading"].as_str().unwrap().contains("Connecting to ssh:hang-box..."), "{}", u["panel"]["files"]);
    assert_eq!(super::button(&u, "new_here")["reason"], "connecting to SSH host");
    window.key("Escape");
    let u = files("dir", None);
    assert_eq!(u["panel"]["files"]["cwd"], text(&near.canonicalize().unwrap()));
    // one that is not found, and from there on to one that is
    press(&u, "files_host");
    choose("offline-box");
    let u = files("unreachable", Some("offline-box"));
    assert!(u["panel"]["files"]["unreachable"] == true && u["panel"]["title"] == "Files [ssh:offline-box]: unreachable", "{}", u["panel"]);
    assert_eq!(super::button(&u, "new_here")["reason"], "SSH host is unreachable");
    press(&u, "files_host");
    choose(BOX);
    let u = files("dir", Some(BOX));
    let button = super::button(&u, "files_host");
    assert!(u["panel"]["files"]["cwd"] == home && u["panel"]["title"].as_str().unwrap().starts_with(&format!("Files [ssh:gpu-box]: {home}")), "{}", u["panel"]);
    assert!(button["label"] == "Host: gpu-box v" && button["active"] == true, "{button}");

    for (first, then) in [("projects", format!("{home}/projects")), ("experiment", project.to_string())] {
        window.until(|u| u["panel"]["files"]["entries"][0]["name"] == first);
        window.key("Return");
        window.until(|u| u["panel"]["files"]["cwd"] == then.as_str());
    }
    let u = window.until(|u| u["panel"]["files"]["entries"].as_array().is_some_and(|all| all.len() == 4));
    assert_eq!(all(&u["panel"]["files"]["entries"], "name"), ["sub", "escape_link", "README.md", "report.html"]);
    window.keys(&["Down", "Down", "Return"]);
    let u = files("preview", Some(BOX));
    assert!(u["panel"]["title"].as_str().unwrap().starts_with(&format!("File [ssh:gpu-box]: {project}/README.md")) && holds(&u["panel"]["body"], "Remote GPU Experiment"), "{}", u["panel"]);
    window.key("BackSpace");
    files("dir", Some(BOX));
    window.keys(&["Down", "Return"]);
    let u = window.until(|u| holds(&u["panel"]["body"], "cannot be opened: it is on another computer"));
    assert!(holds(&u["panel"]["body"], "report.html") && !opened.exists(), "{}", u["panel"]);

    // a session in this folder: the account of that computer, the folder there, no worktree
    press(&u, "new_here");
    let form = window.when(|u| Some(u["panel"]["form"].clone()).filter(Value::is_object));
    assert!(form["account"] == account.as_str() && form["folder"] == project && !form["rows"].as_array().unwrap().contains(&json!("Worktree")), "{form}");
    window.key("Return");
    let u = window.until(|u| u["panel"].is_null() && u["selected"].as_str().is_some_and(|s| !s.is_empty()) && !u["header"].as_str().unwrap().contains("not listed"));
    assert!(u["header"].as_str().unwrap().contains(&format!("ssh:gpu-box:{project}")), "{}", u["header"]);
    window.type_text("ping remote gui");
    window.key("Return");
    window.until(|u| holds(&u["shown_lines"], "echo: ping remote gui"));
    assert_eq!(bench.computers.runs(BOX, "claude")[0]["cwd"], project);
    assert_eq!(conn.ok(json!({"op": "status"}))["settings"]["last_cwd"], text(&near.canonicalize().unwrap()), "a folder of another computer is no last folder of this one");
}

#[test]
fn a_terminal_opened_from_the_left_side_runs_in_the_folder_of_the_other_computer() {
    let desk = Desk::new();
    let bench = bench(&desk.folder);
    desk.host(0, &bench.computers.args());
    let window = desk.open();
    let side = super::picks(&window, BOX);
    assert_eq!(side["cwd"], text(&bench.home));
    let says_where = |tab: usize, at: &std::path::Path| {
        let u = window.until(|u| u["terminal"]["shown"] == true && u["terminal"]["tabs"].as_array().is_some_and(|all| all.len() == tab + 1));
        let made = &u["terminal"]["tabs"][tab];
        assert!(made["ssh_host"] == BOX && made["cwd"] == text(at), "{made}");
        window.until(|u| u["path_bar"]["text"] == format!("ssh:gpu-box:{}", at.display()));
        window.type_text("echo at:$PWD:");
        window.key("Return");
        // a long line is broken at the edge of the terminal
        window.until(|_| window.terminal_text().replace('\n', "").contains(&format!("at:{}:", at.display())));
    };
    super::presses(&window, "new_terminal");
    says_where(0, &bench.home);
    // the menu of a folder there: a terminal can be opened, and what changes a file cannot
    let entry = window.when(|u| super::drawn(&u["sidebar"]["entries"], |e| e["name"] == "projects"));
    window.clicks(centre(&entry["rect"]), 3, 1);
    let menu = window.when(|u| Some(u["sidebar"]["dirmenu"].clone()).filter(|m| m["open"] == true && m["items"].as_array().unwrap().iter().all(|i| i["rect"].is_array())));
    let items = menu["items"].as_array().unwrap();
    assert!(items[0]["label"] == "Open terminal" && items[0]["enabled"] == true, "{menu}");
    assert!(items.len() > 1 && items[1..].iter().all(|i| i["enabled"] == false && i["reason"] == "this machine only"), "{menu}");
    window.click(centre(&items[0]["rect"]));
    says_where(1, &bench.home.join("projects"));
}

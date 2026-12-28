//! Which computers the settings of ssh name, whether one answers, and the hidden files of a folder: the same answer through the socket, the command line and HTTP.

use super::{all, printed, quoted, text, with_http};
use lico_stage::{centre, Computers, Desk, Folder, Start};
use serde_json::json;

#[test]
fn hidden_files_are_left_out_unless_they_are_asked_for_and_the_choice_is_kept() {
    let folder = Folder::new();
    let work = folder.folder("workspace");
    ["src", ".git"].iter().for_each(|name| std::fs::create_dir(work.join(name)).unwrap());
    [".env.example", "README.md"].iter().for_each(|name| std::fs::write(work.join(name), "x\n").unwrap());
    let (host, api) = with_http(&folder, Start::default());
    let (mut conn, path) = (host.conn(), format!("/v1/files?cwd={}", quoted(text(&work))));

    let plain = conn.ok(json!({"op": "folder.list", "cwd": work}));
    assert_eq!((plain["show_hidden"].as_bool(), all(&plain["entries"], "name")), (Some(false), vec!["src", "README.md"]));
    let whole = conn.ok(json!({"op": "folder.list", "cwd": work, "show_hidden": true}));
    assert_eq!((whole["show_hidden"].as_bool(), all(&whole["entries"], "name")), (Some(true), vec![".git", "src", ".env.example", "README.md"]), "without `.` and `..`");
    assert_eq!((api("GET", &path, None), printed(&host, &["files", text(&work)])), ((200, plain.clone()), plain));
    assert_eq!(api("GET", &format!("{path}&hidden=1"), None), (200, whole.clone()));
    assert_eq!((printed(&host, &["files", text(&work), "--hidden"]), printed(&host, &["files", "-a", text(&work)])), (whole.clone(), whole));
    assert_eq!(api("GET", &format!("{path}&hidden=maybe"), None).0, 400);

    assert!(host.cli(&["settings", "--show-hidden", "on"]).status.success());
    assert_eq!(conn.ok(json!({"op": "status"}))["settings"]["show_hidden"], true);
    let (code, said) = api("POST", "/v1/settings", Some(json!({"show_hidden": false})));
    assert!(code == 200 && said["settings"].get("show_hidden").is_none(), "{said}");
}

#[test]
fn the_files_window_shows_hidden_files_after_a_press_on_its_button_or_the_point_key() {
    let desk = Desk::new();
    let work = desk.folder.folder("repo");
    ["src", ".git"].iter().for_each(|name| std::fs::create_dir(work.join(name)).unwrap());
    std::fs::write(work.join(".hidden_note.md"), "# Hidden Guide\nDotfile preview works.\n").unwrap();
    std::fs::write(work.join("main.rs"), "fn main() {}\n").unwrap();
    desk.set("LICO_NO_AUTO_OPEN", "1").host(0, &[]);
    desk.last_in(&work, json!({"last_view": "files"}));
    let window = desk.open();
    let mut conn = desk.conn();
    let mut kept = || conn.ok(json!({"op": "status"}))["settings"]["show_hidden"].as_bool();
    let mut shows = |on: bool| {
        let u = window.until(|u| u["panel"]["files"]["show_hidden"] == on && super::button(u, "toggle_hidden")["rect"].is_array());
        let button = super::button(&u, "toggle_hidden");
        assert_eq!((button["label"].as_str(), button["active"].as_bool()), (Some(if on { "Hidden: on" } else { "Hidden: off" }), Some(on)));
        let names = if on { vec![".git", "src", ".hidden_note.md", "main.rs"] } else { vec!["src", "main.rs"] };
        assert_eq!((all(&u["panel"]["files"]["entries"], "name"), kept()), (names, on.then_some(true)));
        button
    };
    let button = shows(false);
    window.click(centre(&button["rect"]));
    shows(true);
    window.key("period");
    shows(false);
    window.key("period");
    shows(true);
    window.open_entry(".hidden_note.md");
    let u = window.until(|u| u["panel"]["files"]["mode"] == "preview");
    assert!(u["panel"]["files"]["preview"]["name"] == ".hidden_note.md" && super::holds(&u["panel"]["body"], "Dotfile preview works."), "{}", u["panel"]);
}

#[test]
fn the_computers_of_the_ssh_settings_are_listed_and_one_is_asked_what_it_has() {
    let folder = Folder::new();
    let computers = Computers::new(&folder, &[], &["gpu-box", "build-srv"]);
    let more = computers.config.with_file_name("conf.d");
    std::fs::create_dir(&more).unwrap();
    std::fs::write(more.join("01_lab.conf"), "Host gpu-box\n  HostName 10.10.0.12\n  User trainer\n  Port 2222\n").unwrap();
    std::fs::write(folder.join("outside.conf"), "Host leaked-symlink\n  HostName 10.99.0.1\n").unwrap();
    std::os::unix::fs::symlink(folder.join("outside.conf"), more.join("02_symlink.conf")).unwrap();
    let settings = "Include conf.d/*.conf\n\nHost *.wildcard !negated -flaglike\n  User nobody\n\nHost build-srv offline-box\n  HostName build.internal\n\nHost *\n  User devops\n";
    std::fs::write(&computers.config, settings).unwrap();
    computers.says("gpu-box", "printf 'LICO_HOME=/remote/trainer\\nLICO_PROV=claude\\nLICO_PROV=codex\\n'");
    computers.says("build-srv", "printf 'LICO_HOME=/remote/devops\\nLICO_PROV=codex\\n'");
    let (host, api) = with_http(&folder, Start::default().args(computers.args()));
    let mut conn = host.conn();
    let can = conn.ok(json!({"op": "capabilities"}));
    for (list, names) in [("ops", ["ssh.hosts", "ssh.check"]), ("http_routes", ["GET /v1/ssh/hosts", "POST /v1/ssh/check"])] {
        assert!(names.iter().all(|name| can[list].as_array().unwrap().contains(&json!(name))), "{list}: {can}");
    }

    let listed = conn.ok(json!({"op": "ssh.hosts"}));
    let wanted = json!([
        {"host": "gpu-box", "hostname": "10.10.0.12", "user": "trainer", "port": 2222},
        {"host": "build-srv", "hostname": "build.internal", "user": "devops", "port": null},
        {"host": "offline-box", "hostname": "build.internal", "user": "devops", "port": null},
    ]);
    assert_eq!(listed["hosts"], wanted, "no pattern, no option, and no file a link leads out to");
    assert_eq!((api("GET", "/v1/ssh/hosts", None), printed(&host, &["ssh", "hosts"])), ((200, listed.clone()), listed));

    let there = conn.ok(json!({"op": "ssh.check", "host": "gpu-box"}));
    assert_eq!((&there["reachable"], &there["providers"], &there["home"], &there["error"]), (&json!(true), &json!(["claude", "codex"]), &json!("/remote/trainer"), &json!(null)));
    let (code, there) = api("POST", "/v1/ssh/check", Some(json!({"host": "build-srv"})));
    assert!(code == 200 && there["reachable"] == true && there["providers"] == json!(["codex"]), "{there}");
    let away = printed(&host, &["ssh", "check", "offline-box"]);
    assert!(away["ok"] == 1 && away["reachable"] == false && away["error"].as_str().unwrap().contains("Could not resolve hostname"), "{away}");
    // a name that ssh would read as an option never reaches it
    let asked = computers.calls().len();
    assert_eq!(conn.refused(json!({"op": "ssh.check", "host": "-oProxyCommand=id"})), "bad_request");
    assert_eq!(api("POST", "/v1/ssh/check", Some(json!({"host": "-oProxyCommand=id"}))).0, 400);
    assert_eq!((asked, computers.calls().len()), (3, 3));
}

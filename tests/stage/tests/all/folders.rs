//! A long input of several lines, and sessions that run in a folder the person picked: what is refused, what a restart keeps, the folder a tab belongs to (`workspace`), and a folder whose other
//! side does not answer.

use lico_stage::protocol::{self, MAX_INPUT_TEXT, MAX_REQUEST};
use lico_stage::{argv, build, calls, claude_args, folders_of, host, new_session, registered, said_by_the_person, wait_for, wait_until, Conn, Folder, Host, Programs, SilentMount, Start};
use serde_json::{json, Value};
use std::io::Write;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// Lines with tabs, accents and a character of four bytes (12 in JSON), cut to `size` bytes at most.
pub fn long_text(size: usize) -> String {
    let mut text: String = (0..).map(|n| format!("line {n}\tcafé 한글 \u{1f600}\n")).scan(0, |sum, line| (*sum < size).then(|| { *sum += line.len(); line })).collect();
    text.truncate((0..=size).rev().find(|at| text.is_char_boundary(*at)).unwrap());
    text
}

fn claude_host(folder: &Folder) -> Host {
    host(folder, Start::default().args(claude_args(folder)))
}

fn codex_host(folder: &Folder) -> Host {
    host(folder, Start::default().args(Programs::new().with(folder, "codex", &[]).args(folder)))
}

fn input(session: &str, generation: i64, id: &str, text: &str) -> Value {
    json!({"op": "input", "session": session, "generation": generation, "request_id": id, "text": text})
}

/// The value after an option of a command line.
fn after<'a>(argv: &'a [String], option: &str) -> Option<&'a str> {
    argv.iter().position(|a| a == option).map(|at| argv[at + 1].as_str())
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

#[test]
fn a_long_input_reaches_the_programs_byte_for_byte_and_one_byte_over_the_limit_is_refused() {
    let long = long_text(20 * 1024);
    let folder = Folder::new();
    let run = claude_host(&folder);
    let mut conn = run.conn();
    assert_eq!(conn.ok(json!({"op": "hello"}))["max_request"], MAX_REQUEST);
    let (sid, generation) = new_session(&mut conn, "claude", json!({"mode": "default"}));
    conn.ok(input(&sid, generation, "long-1", &long));
    wait_until(|| !said_by_the_person(&folder).is_empty());
    assert_eq!(said_by_the_person(&folder), [long.as_str()]);
    // the largest text is taken whole; one byte more is refused, and the connection can still be used
    let largest = long_text(MAX_INPUT_TEXT);
    conn.ok(input(&sid, generation, "long-2", &largest));
    for (id, text) in [("long-3", format!("{largest}x")), ("long-4", "a\u{1}b".into()), ("long-5", "a\rb".into())] {
        assert_eq!(conn.refused(input(&sid, generation, id, &text)), "bad_request", "{id}");
    }
    conn.ok(json!({"op": "status"}));

    let folder = Folder::new();
    let run = codex_host(&folder);
    let mut conn = run.conn();
    let (sid, generation) = new_session(&mut conn, "codex", json!({}));
    conn.ok(input(&sid, generation, "long-1", &long));
    let turns = wait_for(|| Some(calls(&folder, "codex", "turn/start")).filter(|all| !all.is_empty()));
    assert_eq!(turns.iter().map(|t| t["input"][0]["text"].as_str().unwrap()).collect::<Vec<_>>(), [long]);
}

/// What `status` says of a session the person gave a folder, a name, a model and a level.
#[track_caller]
fn has(entry: &Value, folder: &Path, name: &str) {
    let of = |field: &str| entry[field].as_str().unwrap_or_default().to_string();
    assert_eq!([of("cwd"), of("name"), of("chosen_model"), of("chosen_effort")], [text(folder), name, "opus", "high"], "{entry}");
    assert_eq!(entry["scratch"], false);
}

#[test]
fn a_session_runs_in_the_folder_the_person_picked_keeps_it_across_a_restart_and_a_delete_never_touches_it() {
    let folder = Folder::new();
    let project = folder.join("project");
    std::fs::create_dir(&project).unwrap();
    std::fs::write(project.join("notes.txt"), "mine").unwrap();
    let mut run = claude_host(&folder);
    let mut conn = run.conn();
    // what the screen of a new session offers: the names of the help of the program, then the others it lists itself (Haiku)
    let options = conn.ok(json!({"op": "session.options"}));
    assert_eq!(json!([options["models"], options["issue"], options["recent"], options["last"]]), json!([["fable", "opus", "sonnet", "haiku"], null, [], {}]));
    assert_eq!(options["efforts"], json!(["low", "medium", "high", "xhigh", "max"]));
    let (sid, generation) = new_session(&mut conn, "claude", json!({"cwd": project, "name": " api 서버 ", "model": "opus", "effort": "high"}));
    has(&conn.session(&sid), &project, "api 서버");
    wait_until(|| folders_of(&folder, "claude").contains(&text(&project).to_string()));
    let given = argv(&folder, "claude").pop().unwrap();
    assert_eq!((after(&given, "--model"), after(&given, "--effort")), (Some("opus"), Some("high")));
    let again = conn.ok(json!({"op": "session.options"}));
    assert_eq!(again["recent"], json!([project]));
    assert_eq!(again["last"], json!({"kind": "claude", "mode": "auto", "cwd": project, "model": "opus", "effort": "high"}));

    // a session without a folder runs in a place of its own and says so
    let (bare, bare_generation) = new_session(&mut conn, "claude", json!({}));
    let scratch = folder.join("workspaces").join(&bare);
    let entry = conn.session(&bare);
    assert!(entry["scratch"] == true && entry.get("cwd").is_none() && scratch.is_dir(), "{entry}");
    wait_until(|| folders_of(&folder, "claude").contains(&text(&scratch).to_string()));
    assert_eq!(after(&argv(&folder, "claude").pop().unwrap(), "--model"), None);
    // the last session chose no folder, model or level: the screen offers none, and the list keeps the folder
    let later = conn.ok(json!({"op": "session.options"}));
    assert_eq!(json!([later["last"], later["recent"]]), json!([{"kind": "claude", "mode": "auto"}, [project]]));

    // a name can be given, changed and taken away
    assert_eq!(conn.ok(json!({"op": "session.rename", "session": sid, "name": "renamed"}))["name"], "renamed");
    assert_eq!(conn.session(&sid)["name"], "renamed");
    assert_eq!(conn.ok(json!({"op": "session.rename", "session": sid, "name": "  "}))["name"], Value::Null);
    assert_eq!(conn.session(&sid).get("name"), None);
    conn.ok(json!({"op": "session.rename", "session": sid, "name": "back"}));
    assert_eq!(conn.refused(json!({"op": "session.rename", "session": "s0000000000000000", "name": "x"})), "unknown_session");

    // the place of its own goes with its session
    conn.ok(json!({"op": "session.purge", "session": bare, "generation": bare_generation}));
    assert!(!scratch.exists());
    conn.ok(input(&sid, generation, "first", "hello"));
    let stored = wait_for(|| registered(&folder, &sid).filter(|s| s["provider_session"].is_string())); // the program names its session once it has heard from the host
    has(&stored, &project, "back");

    // back after a crash with what the person chose, not running
    run.stop();
    let run = claude_host(&folder);
    let mut conn = run.conn();
    let entry = conn.session(&sid);
    has(&entry, &project, "back");
    assert_eq!(entry["state"], "disconnected");
    // the folder is gone: the resume is refused with the reason, and the session stays as it was
    let moved = folder.join("moved");
    std::fs::rename(&project, &moved).unwrap();
    let resume = json!({"op": "session.resume", "session": sid, "generation": generation});
    assert_eq!(conn.refused(resume.clone()), "folder_missing");
    let entry = conn.session(&sid);
    assert!(entry["state"] == "disconnected" && entry["generation"] == generation, "{entry}");
    std::fs::rename(&moved, &project).unwrap();
    let started = argv(&folder, "claude").len(); // the log is the one of before the crash
    let resumed = conn.ok(resume);
    wait_until(|| argv(&folder, "claude").len() > started);
    let given = argv(&folder, "claude").pop().unwrap();
    assert!(after(&given, "--resume").is_some_and(|id| !id.is_empty()) && after(&given, "--model") == Some("opus"), "{given:?}");
    wait_until(|| folders_of(&folder, "claude").iter().filter(|at| *at == text(&project)).count() == 2);
    // Claude's own settings in a chosen folder (hooks, env, its .mcp.json) are not read, on the first start and on the resume (mail 048)
    let all = argv(&folder, "claude");
    assert!(all.len() >= 2 && all.iter().all(|a| after(a, "--setting-sources") == Some("user")), "{all:?}");
    conn.ok(json!({"op": "session.purge", "session": sid, "generation": resumed["generation"]}));
    assert_eq!(std::fs::read_to_string(project.join("notes.txt")).unwrap(), "mine");
}

/// Codex gets the folder in `thread/start`; the screen of a new session offers its models and levels too, and the first turn carries what was chosen there (M31-P07y).
#[test]
fn codex_gets_the_folder_the_model_and_the_level_that_were_chosen() {
    let folder = Folder::new();
    let project = folder.join("project");
    std::fs::create_dir(&project).unwrap();
    let run = codex_host(&folder);
    let mut conn = run.conn();
    new_session(&mut conn, "codex", json!({"cwd": project}));
    let starts = wait_for(|| Some(calls(&folder, "codex", "thread/start")).filter(|all| !all.is_empty()));
    assert_eq!(starts.iter().map(|s| s["cwd"].as_str().unwrap()).collect::<Vec<_>>(), [text(&project)]);
    let offers = conn.ok(json!({"op": "session.options"}));
    assert_eq!(protocol::reply("session.options", &offers), [""; 0]);
    assert_eq!(offers["codex"], json!({"models": ["sim-large", "sim-mini"], "efforts": ["low", "medium", "high", "xhigh", "max", "ultra"]}));
    let (sid, generation) = new_session(&mut conn, "codex", json!({"cwd": project, "model": "sim-large", "effort": "ultra"}));
    conn.ok(input(&sid, generation, "first", "hello"));
    let turn = wait_for(|| calls(&folder, "codex", "turn/start").pop());
    assert_eq!((&turn["model"], &turn["effort"]), (&json!("sim-large"), &json!("ultra")));
}

#[test]
fn a_folder_that_is_not_safe_or_not_there_gives_a_reason_and_no_session_and_a_delete_never_reaches_outside() {
    let folder = Folder::new();
    let run = host(&folder, Start::default().args(Programs::new().with(&folder, "claude", &[]).with(&folder, "codex", &[]).args(&folder)));
    let mut conn = run.conn();
    let base = |name: &str| text(&folder.join(name)).to_string();
    std::fs::write(folder.join("a_file"), "x").unwrap();
    symlink(folder.join("workspaces"), folder.join("link_into_workspaces")).unwrap();
    std::fs::create_dir(folder.join("workspaces/s0123456789abcdef")).unwrap();
    for (cwd, reason) in [
        ("relative/folder".to_string(), "folder_not_absolute"),
        (base("missing"), "folder_missing"),
        (base("a_file"), "folder_not_directory"),
        (base("workspaces"), "folder_protected"),
        (base("link_into_workspaces"), "folder_protected"),
        (base("workspaces/s0123456789abcdef"), "folder_protected"),
        (base("registry"), "folder_protected"),
        (base("log"), "folder_protected"),
    ] {
        assert_eq!(conn.refused(json!({"op": "session.create", "kind": "claude", "cwd": cwd})), reason, "{cwd}");
    }
    let long = "x".repeat(61);
    for (field, value) in [("cwd", ""), ("cwd", "/tmp/a\nb"), ("name", "two\nlines"), ("name", &long), ("model", "o pus"), ("model", "-x"), ("effort", "High")] {
        assert_eq!(conn.refused(json!({"op": "session.create", "kind": "claude", field: value})), "bad_request", "{field} {value:?}");
    }
    // not one the program lists; no folder for this kind; not a model of this program
    for more in [json!({"kind": "claude", "effort": "turbo"}), json!({"kind": "synthetic", "cwd": folder.path()}), json!({"kind": "codex", "model": "opus"})] {
        let mut request = more.clone();
        request["op"] = "session.create".into();
        assert_eq!(conn.refused(request), "option_unavailable", "{more}");
    }
    assert_eq!(conn.ok(json!({"op": "status"}))["sessions"], json!([]));
    let left: Vec<_> = std::fs::read_dir(folder.join("workspaces")).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left, ["s0123456789abcdef"]);
    // a folder that CONTAINS the host's own is a fair choice, and the end of its session removes nothing in it
    let (sid, generation) = new_session(&mut conn, "claude", json!({"cwd": folder.path()}));
    conn.ok(json!({"op": "session.purge", "session": sid, "generation": generation}));
    assert!(folder.join("a_file").exists() && folder.join("workspaces/s0123456789abcdef").is_dir() && folder.join("registry").is_dir());
}

#[test]
fn the_command_line_makes_a_session_in_a_folder_renames_places_and_sends_a_long_text_from_its_input() {
    let folder = Folder::new();
    let project = folder.join("project");
    std::fs::create_dir(&project).unwrap();
    let run = claude_host(&folder);
    let lico = |args: &[&str], given: &str| -> Output {
        let mut child = Command::new(build().join("lico")).arg("--socket").arg(&run.socket).args(args).current_dir(folder.path()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let _ = child.stdin.take().unwrap().write_all(given.as_bytes()); // it may refuse before it has read all
        lico_stage::proc::finished(child, lico_stage::COMMAND)
    };
    let said = |args: &[&str]| -> Value {
        let out = lico(args, "");
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let mut conn = run.conn();
    let mut order = || conn.ok(json!({"op": "status"}))["sessions"].as_array().unwrap().iter().map(|s| s["session"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    // a relative folder is relative to where the command runs
    let made = |name: &str| said(&["session", "create", "--kind", "claude", "--cwd", "project", "--name", name])["session"].as_str().unwrap().to_string();
    let sid = made("cli");
    assert_eq!(run.conn().session(&sid)["cwd"], text(&project));
    assert_eq!(said(&["session", "rename", &sid, "second"])["name"], "second");
    assert_eq!(said(&["session", "rename", &sid])["name"], Value::Null);
    assert_eq!(said(&["session", "options"])["recent"], json!([project]));
    let other = made("other");
    // the tab of a session is put before another's; with no other it goes to the last place
    assert_eq!(said(&["session", "place", &other, &sid])["place"], 0);
    assert_eq!(order(), [other.clone(), sid.clone()]);
    assert_eq!(said(&["session", "place", &other])["place"], 1);
    assert_eq!(order(), [sid.clone(), other.clone()]);
    assert_eq!(lico(&["session", "place", &other, "s0000000000000000"], "").status.code(), Some(2));
    assert_eq!(lico(&["session", "place"], "").status.code(), Some(1));
    // 64 KiB through the input arrive whole; 200 KiB are refused with the reason and nothing is sent
    let largest = long_text(MAX_INPUT_TEXT);
    assert!(lico(&["session", "send", &sid, "-"], &largest).status.success());
    wait_until(|| !said_by_the_person(&folder).is_empty());
    let refused = lico(&["session", "send", &sid, "-"], &long_text(200 * 1024));
    assert!(refused.status.code() == Some(1) && String::from_utf8_lossy(&refused.stderr).contains("longer than 64 KiB"), "{refused:?}");
    assert_eq!(said_by_the_person(&folder), [largest.as_str()]);
    // the line ends of Windows and of the old Mac become LF, and the limit is that of the text with LF
    assert!(lico(&["session", "send", &sid, "-"], "one\r\ntwo\rthree\r\n").status.success());
    let of_windows = largest.replace('\n', "\r\n");
    assert!(of_windows.len() > MAX_INPUT_TEXT && lico(&["session", "send", &sid, "-"], &of_windows).status.success());
    wait_until(|| said_by_the_person(&folder).len() == 3);
    assert_eq!(said_by_the_person(&folder)[1..], ["one\ntwo\nthree\n".to_string(), largest]);
}

/// The root of the project for a folder under a repository, the folder itself otherwise, nothing for no folder (M29-P19): in the line of a session, in the answer of `folder.list` and in the line
/// of a terminal.
#[test]
fn the_host_says_the_folder_of_a_session_of_a_listed_folder_and_of_a_terminal_in_one_word() {
    let folder = Folder::new();
    let run = claude_host(&folder);
    let mut conn = run.conn();
    let (project, plain) = (folder.join("work/one"), folder.join("plain"));
    let (deep, sub) = (project.join("src/deep"), plain.join("sub"));
    for made in [&deep, &project.join(".git"), &sub] {
        std::fs::create_dir_all(made).unwrap();
    }
    let (in_project, _) = new_session(&mut conn, "claude", json!({"name": "in the project", "cwd": deep}));
    let (in_plain, _) = new_session(&mut conn, "claude", json!({"name": "in a plain folder", "cwd": sub}));
    let (nowhere, _) = new_session(&mut conn, "claude", json!({"name": "in no folder"}));
    assert_eq!(protocol::reply("status", &conn.ok(json!({"op": "status"}))), [""; 0]);
    for (sid, workspace) in [(&in_project, text(&project)), (&in_plain, text(&sub)), (&nowhere, "")] {
        assert_eq!(conn.session(sid)["workspace"], workspace);
    }
    let listed = conn.ok(json!({"op": "folder.list", "cwd": deep}));
    assert_eq!(protocol::reply("folder.list", &listed), [""; 0]);
    assert_eq!(listed["workspace"], text(&project));
    assert_eq!(conn.ok(json!({"op": "folder.list", "cwd": sub}))["workspace"], text(&sub));
    std::fs::create_dir(plain.join(".git")).unwrap(); // it becomes a repository while the host runs
    assert_eq!(conn.session(&in_plain)["workspace"], text(&sub), "the line of a session reads no disk: it says what the host found");
    assert_eq!(conn.ok(json!({"op": "folder.list", "cwd": sub}))["workspace"], text(&plain), "a folder is looked at again each time the person lists it");
    assert_eq!(conn.session(&in_plain)["workspace"], text(&plain), "and the session of that folder follows");

    // a terminal has no folder of its own to tell it by (its shell goes where the person takes it): the one that opens it says where it stood, and the host keeps that
    let here = conn.ok(json!({"op": "terminal.open", "cwd": deep, "shell": "/bin/sh", "workspace": project}));
    let other = conn.ok(json!({"op": "terminal.open", "cwd": deep, "shell": "/bin/sh"}));
    assert_eq!((&here["workspace"], &other["workspace"]), (&json!(project), &json!("")));
    let of_all = |conn: &mut Conn| {
        let mut all: Vec<(String, String)> = conn.ok(json!({"op": "terminal.list"}))["terminals"].as_array().unwrap().iter().map(|t| (t["tab"].to_string(), t["workspace"].as_str().unwrap().to_string())).collect();
        all.sort();
        all
    };
    let expected = |tab: &Value, workspace: &str| (tab["tab"].to_string(), workspace.to_string());
    let mut both = vec![expected(&here, text(&project)), expected(&other, "")];
    both.sort();
    assert_eq!(of_all(&mut conn), both);
    for bad in [json!(7), json!("a\nb"), json!("x".repeat(5000))] {
        assert_eq!(conn.refused(json!({"op": "terminal.open", "cwd": deep, "shell": "/bin/sh", "workspace": bad})), "bad_request");
    }
    conn.refused(json!({"op": "terminal.list", "workspace": project})); // only an open takes the word
    conn.ok(json!({"op": "terminal.close", "tab": here["tab"]}));
    assert_eq!(of_all(&mut conn), [expected(&other, "")]);
    conn.ok(json!({"op": "terminal.close", "tab": other["tab"]}));
}

/// 2026-12-26: one session had its folder on an `sshfs` mount that had stopped; the host looked at it with a lock in its hand after a restart and answered nobody any more.
#[test]
fn a_network_folder_that_stops_answering_is_refused_alone_and_the_host_goes_on_also_when_it_starts_again() {
    if !SilentMount::possible() {
        return eprintln!("not checked: this machine lets no person make a mount of their own (fusermount3 and /dev/fuse)");
    }
    let folder = Folder::new();
    let (far, near) = (folder.join("far"), folder.join("near"));
    std::fs::create_dir(&far).unwrap();
    std::fs::create_dir(&near).unwrap();
    symlink(far.join("work"), near.join("link")).unwrap();
    let mount = SilentMount::new(&far, &["work", "work/deep"]);
    let mut run = claude_host(&folder);
    let _first = mount.answers_at_the_end();
    let mut conn = run.conn();
    let (there, _) = new_session(&mut conn, "claude", json!({"name": "there", "cwd": far.join("work/deep")}));
    let (here, _) = new_session(&mut conn, "claude", json!({"name": "here", "cwd": near}));
    wait_until(|| registered(&folder, &there).is_some() && registered(&folder, &here).is_some());

    std::thread::sleep(Duration::from_millis(300)); // the last answer of the mount is no longer fresh
    mount.stop();
    nobody_waits(&run, &far, &near);
    mount.go();
    run.stop();
    mount.stop();
    let run = claude_host(&folder); // a new host knows nothing of the folder yet
    let _second = mount.answers_at_the_end();
    let mut conn = run.conn();
    conn.patience(Duration::from_secs(5));
    assert_eq!(conn.session(&there)["workspace"], text(&far.join("work/deep")), "until the folder answers it is its own workspace");
    nobody_waits(&run, &far, &near);
    mount.go(); // and the folder is a folder again, with no restart
    wait_until(|| conn.call(json!({"op": "folder.list", "cwd": far.join("work")}))["ok"] == 1);
}

fn nobody_waits(run: &Host, far: &Path, near: &Path) {
    let timed = |request: &Value, upto: f64| {
        let begun = Instant::now();
        let mut conn = run.conn();
        conn.patience(Duration::from_secs(8));
        let reply = conn.call(request.clone());
        assert!(begun.elapsed().as_secs_f64() < upto, "{request} took {:?}", begun.elapsed());
        reply
    };
    let mut last = Value::Null;
    for request in [
        json!({"op": "status"}),
        json!({"op": "resources"}),
        json!({"op": "session.chats", "all": true}),
        json!({"op": "folder.list", "cwd": near}),
        json!({"op": "terminal.open", "cwd": near, "shell": "/bin/sh"}),
        json!({"op": "session.create", "kind": "claude", "cwd": near}),
        json!({"op": "session.options"}),
    ] {
        last = timed(&request, 6.0);
        assert_eq!(last["ok"], 1, "{request} -> {last}");
    }
    let work = far.join("work");
    assert!(!last["recent"].as_array().unwrap().contains(&json!(work)), "a folder that cannot be used now is not offered");
    assert!(protocol::errors().contains(&"folder_not_answering"));
    for request in [
        json!({"op": "folder.list", "cwd": work}),
        json!({"op": "folder.list", "cwd": near.join("link")}),
        json!({"op": "terminal.open", "cwd": work, "shell": "/bin/sh"}),
        json!({"op": "session.create", "kind": "claude", "cwd": work}),
        json!({"op": "session.chats", "cwd": work}),
        json!({"op": "project.show", "dir": work}),
    ] {
        let reply = timed(&request, 2.0); // known to be silent: nobody waits again
        assert_eq!(reply["error"], "folder_not_answering", "{request} -> {reply}");
    }
}

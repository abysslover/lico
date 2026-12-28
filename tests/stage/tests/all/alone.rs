//! The program is one file: copied into an empty folder it is every role, and needs the C library and nothing else on the disk.

use lico_stage::{build, on_a_terminal, proc, repo, wait_until, Desk, OnTerminal, Window};
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const LIBRARIES: [&str; 5] = ["linux-vdso.so.1", "libgcc_s.so.1", "libm.so.6", "libc.so.6", "/lib64/ld-linux-x86-64.so.2"];

/// The program copied into an otherwise empty folder.
fn alone(desk: &Desk) -> PathBuf {
    let program = desk.folder.folder("only-this").join("lico");
    lico_testkit::copied(&build().join("lico"), &program);
    program
}

fn run(desk: &Desk, program: &Path, args: &[&str]) -> Output {
    lico_stage::proc::run(&mut desk.command_of(program, args), lico_stage::COMMAND)
}

fn said(desk: &Desk, program: &Path, args: &[&str]) -> String {
    let out = run(desk, program, args);
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn answer(desk: &Desk, program: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&said(desk, program, args)).unwrap()
}

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn it_needs_the_c_library_and_nothing_else_and_says_its_version_its_commands_and_its_licenses() {
    let desk = Desk::new();
    let program = alone(&desk);
    // the display libraries are loaded by name when the window starts
    let listed = String::from_utf8(Command::new("ldd").arg(&program).output().unwrap().stdout).unwrap();
    let needed: Vec<&str> = listed.lines().filter_map(|line| line.split_whitespace().next()).collect();
    assert!(needed.contains(&"libc.so.6") && needed.iter().all(|name| LIBRARIES.contains(name)), "{needed:?}");

    // the version of the package as it is, the commit it was built from, and the build
    let manifest = std::fs::read_to_string(repo().join("src/host/lico/Cargo.toml")).unwrap();
    let version = lico_xtask::toml::parse(&manifest).unwrap()["package"]["version"].as_str().unwrap().to_string();
    for form in ["version", "--version"] {
        let line = said(&desk, &program, &[form]);
        let rest = line.trim().strip_prefix(&format!("lico {version} (commit ")).and_then(|rest| rest.strip_suffix(')')).unwrap_or_else(|| panic!("{line}"));
        let (commit, build) = rest.split_once(", build ").unwrap_or_else(|| panic!("{line}"));
        let hex = |text: &str| text.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'));
        let commit = commit.strip_suffix("-dirty").unwrap_or(commit);
        assert!(commit == "unknown" || commit.len() >= 7 && hex(commit), "{line}");
        assert!(build.len() == 16 && hex(build), "{line}");
    }

    // nothing after its name and no terminal (an agent, a script): the common commands, also with a display, and no window; `help` has every command
    let brief = said(&desk, &program, &[]);
    assert!(brief.starts_with("usage: lico") && brief.contains("lico help"), "{brief}");
    for form in ["-h", "--help"] {
        assert_eq!(said(&desk, &program, &[form]), brief);
    }
    assert!(desk.display.windows(|title| title.contains("Lico")).is_empty());
    let every = said(&desk, &program, &["help"]);
    assert!(every.len() > 5 * brief.len() && every.contains("approval answer"));

    // its own license and the notices of every crate, inside the file and as they are committed
    let licenses = said(&desk, &program, &["licenses"]);
    assert!(licenses.contains(&std::fs::read_to_string(repo().join("LICENSE")).unwrap()));
    assert!(licenses.ends_with(&std::fs::read_to_string(repo().join(lico_xtask::notices::FILE)).unwrap()));

    // another role of the same file, and it fails closed: there is no keyring here
    let creds = run(&desk, &program, &["cred", "--data-dir", desk.folder.join("creds").to_str().unwrap(), "status"]);
    assert_eq!(creds.status.code(), Some(3), "{creds:?}");
    assert_eq!(serde_json::from_slice::<Value>(&creds.stdout).unwrap()["keyring"], "unavailable");
}

/// The processes that have a window of Lico on the display.
fn with_a_window(desk: &Desk) -> Vec<i32> {
    let shown = desk.display.windows(|title| title.starts_with("Lico")).into_iter().filter(|id| desk.display.is_shown(*id));
    let mut pids: Vec<i32> = shown.filter_map(|id| desk.display.pid_of(id)).collect();
    pids.sort();
    pids.dedup();
    pids
}

/// Runs `lico` with `args` on a terminal and returns the one line it wrote, after the window it opened was seen, and closed.
fn opens_apart(window: &Window, program: &Path, args: &[&str]) -> String {
    let (ended, text) = on_a_terminal(window.desk.command_of(program, args));
    assert!(ended.success(), "{args:?}: {text}");
    let second = lico_stage::wait_for(|| with_a_window(&window.desk).into_iter().find(|pid| *pid != window.pid()));
    // SAFETY: the call only reads.
    assert_eq!(unsafe { libc::getsid(second) }, second, "a window apart from the terminal that asked for it");
    proc::signal(second, libc::SIGTERM);
    wait_until(|| with_a_window(&window.desk) == [window.pid()]);
    text
}

#[test]
fn it_opens_the_window_starts_its_host_and_manages_accounts_and_the_host_outlives_the_window() {
    let desk = Desk::new();
    let program = alone(&desk);
    assert_eq!(std::fs::read_dir(program.parent().unwrap()).unwrap().count(), 1, "nothing lies beside it");
    let window = desk.open_with(&program);
    let first = window.ui();
    assert_eq!((&first["rows"], &first["header"]), (&json!([]), &json!("select a session")));

    // the name alone at a terminal: a window for a person, whose terminal is free again at once; the guide for an agent there. `lico gui` is the same as the name alone
    let mut agent = desk.command_of(&program, &[]);
    agent.env("LICO_SESSION", "s1");
    let (ended, text) = on_a_terminal(agent);
    assert!(ended.success() && text.starts_with("usage: lico"), "{text}");
    assert_eq!(with_a_window(&desk), [window.pid()]);
    for args in [&[][..], &["gui"]] {
        let text = opens_apart(&window, &program, args);
        assert!(text.starts_with("Opening the Lico window. ") && text.lines().count() == 1, "{args:?}: {text}");
    }
    // with `--verbose` it stays in the terminal and its lines are seen
    let mut loud = OnTerminal::start(desk.command_of(&program, &["gui", "--verbose"]));
    assert!(loud.reads().contains("\"ev\":\"ready\"") && loud.proc.runs());
    drop(loud);

    // the host the window started: its socket and its folder are the person's alone, and the same file is its command line
    assert!(desk.socket.exists());
    assert_eq!((mode(desk.socket.parent().unwrap()), mode(&desk.state())), (0o700, 0o700));
    let host = answer(&desk, &program, &["--socket", desk.socket.to_str().unwrap(), "status"])["pid"].as_i64().unwrap() as i32;
    assert_eq!(std::fs::read_link(format!("/proc/{host}/exe")).unwrap(), program, "the host is the same file");
    let account = answer(&desk, &program, &["account", "create", "--provider", "codex", "--label", "Work"])["account"].as_str().unwrap().to_string();
    let accounts = || answer(&desk, &program, &["account", "list"])["accounts"].as_array().unwrap().iter().map(|a| (a["account"].clone(), a["label"].clone())).collect::<Vec<_>>();
    assert_eq!(accounts(), [(json!(account), json!("Work"))]);
    assert_eq!(answer(&desk, &program, &["account", "affected", &account])["sessions"], json!([]));
    said(&desk, &program, &["account", "remove", &account, "detach"]);
    assert_eq!(accounts(), []);

    // it was started in a session of its own: it goes on when the window is closed
    window.send("quit");
    assert!(window.ends_within(std::time::Duration::from_secs(10)).is_some());
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(!proc::ended(host));
    assert_eq!(answer(&desk, &program, &["--socket", desk.socket.to_str().unwrap(), "status"])["pid"], host);
}

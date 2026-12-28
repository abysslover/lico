//! `lico terminal …` with a real host and a real shell: the command builds what the socket takes, the HTTP door takes none of it (a terminal is a shell that runs as the person), a host that stops
//! takes its shells with it, and a shell is started with the usual signals and without the host's secrets.

use super::{ok, only_over_the_socket, ran, refused, with_a_door};
use crate::tools::World;
use lico_stage::proc::{ended, signal};
use lico_stage::terminals::script;
use lico_stage::{host, wait_for, wait_until, wait_upto, Computers, Folder, Host, Start};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

/// `lico terminal …` in the folder `at`: what it printed.
#[track_caller]
fn term(host: &Host, at: &Path, args: &[&str]) -> Value {
    ok(host, at, &[&["terminal"], args].concat())
}

/// The text on the screen of a terminal, once `fits` says that all of it is there.
#[track_caller]
fn screen(host: &Host, at: &Path, tab: &str, fits: impl Fn(&str) -> bool) -> String {
    wait_for(|| Some(ran(host, at, &["terminal", "show", tab, "--text"]).1).filter(|text| fits(text)))
}

/// A terminal in which `program` runs.
#[track_caller]
fn opened(host: &Host, at: &Path, program: &Path) -> String {
    term(host, at, &["open", "--shell", program.to_str().unwrap()])["tab"].as_str().unwrap().into()
}

#[test]
fn the_command_opens_types_shows_resizes_and_closes_a_terminal() {
    let folder = Folder::new();
    let (host, _) = with_a_door(&folder);
    let shell = script(&folder, "shell.sh", "printf 'hello\\n'; read line; printf 'got:%s\\n' \"$line\"; stty size; read more; exit 5");
    let work = folder.folder("work");
    let run = |args: &[&str]| term(&host, &work, args);
    let new = run(&["open", "--shell", shell.to_str().unwrap(), "--size", "100x30"]);
    assert!(new["ok"] == 1 && new["tab"] == "t1" && new["cols"] == 100 && new["rows"] == 30, "{new}");
    assert_eq!(new["cwd"], json!(work.canonicalize().unwrap()), "without --cwd it is the folder the command runs in");
    screen(&host, &work, "t1", |text| text.contains("hello"));
    assert_eq!(run(&["send", "t1", "abc", "--enter"])["written"], 4);
    // the size is what the shell itself says of its terminal
    let shown = screen(&host, &work, "t1", |text| text.contains("got:abc") && text.contains("30 100\n"));
    assert!(shown.contains("hello\nabc\ngot:abc\n30 100\n"), "{shown}");
    let listed = run(&["list"]);
    let row = &listed["terminals"][0];
    assert!(listed["max_terminals"] == 8 && row["tab"] == "t1" && row["running"] == true && row["pid"].as_i64() > Some(1), "{listed}");
    assert_eq!(run(&["resize", "t1", "90x20"])["cols"], 90);
    let screen = run(&["show", "t1"]);
    assert!(screen["cols"] == 90 && screen["rows"] == 20 && screen["lines"].as_array().unwrap().len() == 20 && screen["modes"]["alt_screen"] == false, "{screen}");
    run(&["send", "t1", "", "--enter"]);
    wait_until(|| run(&["list"])["terminals"][0]["running"] == false);
    assert_eq!(run(&["list"])["terminals"][0]["exit"], 5);
    assert_eq!(refused(&host, &work, &["terminal", "send", "t1", "late"]), "terminal_ended");
    assert_eq!(run(&["close", "t1"])["closed"], true);
    assert_eq!(run(&["list"])["terminals"], json!([]));
    assert_eq!(refused(&host, &work, &["terminal", "show", "t1"]), "unknown_tab");
}

#[test]
fn a_wrong_command_ends_with_1_and_the_usage_and_a_refusal_of_the_host_with_2_and_its_reason() {
    let folder = Folder::new();
    let (host, _) = with_a_door(&folder);
    let at = folder.path();
    for args in [&["open", "--size", "80"][..], &["open", "--bogus"], &["close"], &["send", "t1"], &["show", "t1", "--scroll"], &["nothing"], &[]] {
        let (end, printed, said) = ran(&host, at, &[&["terminal"], args].concat());
        assert!(end == 1 && printed.is_empty() && said.contains("terminal open"), "{args:?}: {end} {printed}{said}");
    }
    let nowhere = folder.join("nothing-here");
    for (option, value, reason) in [("--cwd", nowhere.to_str().unwrap(), "folder_missing"), ("--shell", nowhere.to_str().unwrap(), "shell_missing"), ("--size", "501x24", "bad_request")] {
        assert_eq!(refused(&host, at, &["terminal", "open", option, value]), reason);
    }
    assert_eq!(term(&host, at, &["list"])["terminals"], json!([]), "nothing was started");
}

#[test]
fn the_http_door_takes_nothing_of_a_terminal_and_the_socket_does() {
    let folder = Folder::new();
    let (host, token) = with_a_door(&folder);
    let shell = script(&folder, "shell.sh", "exec sleep 30");
    let open = json!({"op": "terminal.open", "cwd": folder.path(), "shell": shell});
    let requests = [
        open.clone(),
        json!({"op": "terminal.list"}),
        json!({"op": "terminal.close", "tab": "t1"}),
        json!({"op": "terminal.input", "tab": "t1", "text": "x"}),
        json!({"op": "terminal.resize", "tab": "t1", "cols": 80, "rows": 24}),
        json!({"op": "terminal.watch", "tab": "t1"}),
        json!({"op": "terminal.text", "tab": "t1", "from": [0, 0], "to": [0, 1]}),
    ];
    only_over_the_socket(&host, &token, requests);
    assert_eq!(term(&host, folder.path(), &["list"])["terminals"], json!([]), "the refused door started nothing");
    let mut conn = host.conn();
    assert_eq!(conn.ok(open)["tab"], "t1");
    assert_eq!(conn.ok(json!({"op": "terminal.input", "tab": "t1", "data": "aGk="}))["written"], 2);
}

/// A shell that started a child, a host that is killed, and both processes: the shell and its child.
fn killed_with_a_shell(first: &str) -> (i32, i32, Folder) {
    let folder = Folder::new();
    let (mut host, _) = with_a_door(&folder);
    let marker = folder.join("child.pid");
    let shell = script(&folder, "shell.sh", &format!("{first}sleep 300 &\necho $! > {}\nwait", marker.display()));
    opened(&host, folder.path(), &shell);
    let child: i32 = wait_for(|| std::fs::read_to_string(&marker).ok()?.trim().parse().ok());
    let shell = term(&host, folder.path(), &["list"])["terminals"][0]["pid"].as_i64().unwrap() as i32;
    assert!(!ended(child) && !ended(shell));
    host.stop();
    (shell, child, folder)
}

#[test]
fn a_host_that_is_killed_takes_its_shells_and_what_they_started_with_it() {
    let (shell, child, _folder) = killed_with_a_shell("");
    wait_upto(Duration::from_secs(5), || (ended(shell) && ended(child)).then_some(()));
}

/// The terminal hangs up when the host goes; this shell ignores that. What it started ignores it too and is not the host's to find.
#[test]
fn a_shell_that_ignores_the_hang_up_does_not_outlive_its_host() {
    let (shell, child, _folder) = killed_with_a_shell("trap '' HUP\n");
    let upto = std::time::Instant::now() + Duration::from_secs(5);
    while !ended(shell) && std::time::Instant::now() < upto {
        std::thread::sleep(Duration::from_millis(20));
    }
    let gone = ended(shell);
    signal(child, libc::SIGKILL);
    assert!(gone, "the shell outlived its host");
}

/// A host under `nohup` ignores the hang-up, and what is ignored stays ignored in the programs it starts: without a reset the shell could not trap it.
#[test]
fn a_shell_starts_with_the_usual_action_for_the_signals_its_host_ignores() {
    let folder = Folder::new();
    let ignored = [libc::SIGHUP, libc::SIGINT, libc::SIGQUIT];
    let host = host(&folder, Start { ignores: ignored.to_vec(), ..Start::default() });
    // bit n-1 of the mask is signal n
    let mask = "sed -n 's/^SigIgn:[[:space:]]*//p'";
    let shell = script(&folder, "shell.sh", &format!("printf 'own=%s parent=%s\\n' \"$({mask} /proc/$$/status)\" \"$({mask} /proc/$PPID/status)\"; exit 0"));
    let tab = opened(&host, folder.path(), &shell);
    let shown = screen(&host, folder.path(), &tab, |text| text.contains("parent=") && text.contains('\n'));
    let of = |name: &str| u64::from_str_radix(shown.split(&format!("{name}=")).nth(1).unwrap().split_whitespace().next().unwrap(), 16).unwrap();
    let bits = |signals: &[i32]| signals.iter().map(|n| 1u64 << (n - 1)).sum::<u64>();
    assert_ne!(of("parent") & bits(&ignored[..1]), 0, "the host was started ignoring the hang-up: {shown}");
    assert_eq!(of("own") & bits(&ignored), 0, "{shown}");
}

#[test]
fn a_shell_is_given_what_a_person_needs_and_none_of_the_secrets_of_the_host() {
    let canary = "P09-CANARY-NOT-A-SECRET";
    let secrets = ["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "HF_TOKEN", "AWS_SECRET_ACCESS_KEY", "ORCA_AGENT_HOOK_TOKEN", "LICO_TOKEN", "P09_PROBE", "https_proxy"];
    let folder = Folder::new();
    let host = host(&folder, secrets.iter().fold(Start::default(), |start, name| start.env(name, canary)).env("LANG", "C.UTF-8"));
    // it says only the names it asks for, never its environment
    let each = format!("for n in {}; do eval \"v=\\${{$n-unset}}\"; printf '%s=%s\\n' \"$n\" \"$v\"; done", secrets.join(" "));
    let body = each + "\nprintf 'home=%s path=%s lang=%s\\nend\\n' \"${HOME:+set}\" \"${PATH:+set}\" \"${LANG:+set}\"\nread hold";
    let tab = opened(&host, folder.path(), &script(&folder, "shell.sh", &body));
    let shown = screen(&host, folder.path(), &tab, |text| text.contains("\nend"));
    assert!(!shown.contains(canary), "{shown}");
    for name in secrets {
        assert!(shown.contains(&format!("{name}=unset")), "{name}: {shown}");
    }
    assert!(shown.contains("home=set path=set lang=set"), "{shown}");
    // a shell without a PATH gives itself one, so what it was given is looked at too
    let pid = term(&host, folder.path(), &["list"])["terminals"][0]["pid"].as_i64().unwrap();
    let given = std::fs::read(format!("/proc/{pid}/environ")).unwrap();
    assert!(given.split(|b| *b == 0).any(|one| one.starts_with(b"PATH=/")) && !String::from_utf8_lossy(&given).contains(canary));
}

#[test]
fn a_terminal_on_another_computer_starts_in_the_folder_there_and_no_other_shell_is_taken() {
    let folder = Folder::new();
    let computers = Computers::new(&folder, &["gpu-box"], &["gpu-box"]);
    let there = computers.home("gpu-box").join("remote_sub");
    std::fs::create_dir(&there).unwrap();
    let there = there.canonicalize().unwrap();
    let w = World::of(folder, Start::default().args(computers.args()));
    let at = w.folder.path();
    let new = term(&w.host, at, &["open", "--ssh-host", "gpu-box", "--cwd", there.to_str().unwrap()]);
    assert!(new["ssh_host"] == "gpu-box" && new["cwd"] == json!(there), "{new}");
    let tab = new["tab"].as_str().unwrap();
    assert_eq!(term(&w.host, at, &["list"])["terminals"][0]["ssh_host"], "gpu-box");
    term(&w.host, at, &["send", tab, "echo at:$PWD:", "--enter"]);
    screen(&w.host, at, tab, |text| text.replace('\n', "").contains(&format!("at:{}:", there.display())));
    assert_ne!(ran(&w.host, at, &["terminal", "open", "--ssh-host", "gpu-box", "--shell", "/bin/sh"]).0, 0);
}

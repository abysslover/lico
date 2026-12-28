//! `ssh ROOT ...`: a stand-in for `ssh` whose computers are folders: `ROOT/remote_hosts/NAME/user_home` is the home of the computer NAME, and what is asked of it runs there with `/bin/sh`. No
//! connection leaves this machine. A tunnel (`-N -L`) leads to the port of this machine it names. What was asked is kept: `ROOT/ssh_calls.log` (a computer a line) and `ROOT/tunnel_pids.log`.
//!
//! `remote-program HOME KIND ...`: what stands as `claude` or `codex` on such a computer: notes how it was started in `HOME/KIND_runs.jsonl` and goes on as the stand-in of KIND.

use serde_json::json;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

fn note(file: PathBuf, line: &str) {
    let mut file = std::fs::File::options().create(true).append(true).open(file).unwrap();
    file.write_all(format!("{line}\n").as_bytes()).unwrap();
}

fn refuses(why: &str) -> ! {
    eprintln!("ssh: {why}");
    std::process::exit(255);
}

pub fn run(args: &[String]) {
    let (root, args) = args.split_first().expect("the folder of the computers");
    let root = Path::new(root);
    let at = args.iter().position(|a| a == "--").expect("the computer stands after `--`");
    let host = &args[at + 1];
    note(root.join("ssh_calls.log"), host);
    if let Some(tunnel) = args[..at].iter().position(|a| a == "-L").filter(|_| args[..at].iter().any(|a| a == "-N")) {
        return tunnels(root, &args[tunnel + 1]);
    }
    let asks_nothing = args[..at].windows(2).any(|two| two[0] == "-o" && two[1] == "BatchMode=yes");
    let command = match args.get(at + 2) {
        Some(command) => {
            assert!(asks_nothing || args[..at].iter().any(|a| a == "-t" || a == "-tt"), "ssh would ask a person who does not see it: {args:?}");
            command.as_str()
        }
        None => "/bin/sh -i",
    };
    if host == "hang-box" {
        std::fs::write(root.join("hang_started.txt"), "started\n").unwrap();
        std::thread::sleep(Duration::from_millis(1800));
        refuses("connect to host 10.20.0.99 port 22: Operation timed out");
    }
    let home = root.join("remote_hosts").join(host).join("user_home");
    if !home.is_dir() {
        refuses(&format!("Could not resolve hostname {host}"));
    }
    // a computer that answers in its own way: `Computers::says` and `Computers::path`
    let own = std::fs::read_to_string(home.with_file_name("says")).ok();
    let path = std::fs::read_to_string(home.with_file_name("path")).unwrap_or_else(|_| "/usr/bin:/bin".into());
    let temporary = home.with_file_name("tmp");
    let _ = std::fs::create_dir(&temporary);
    let mut there = Command::new("/bin/sh");
    there.args(["-c", own.as_deref().unwrap_or(command)]).current_dir(&home).env_clear();
    there.env("HOME", &home).env("PATH", path).env("LANG", "C.UTF-8").env("SHELL", "/bin/sh").env("TMPDIR", temporary);
    panic!("{}", there.exec());
}

/// `spec` is `127.0.0.1:PORT:HOST:PORT`. It ends with the host that started it (884 of these stood there after a day of killed hosts, 2026-12-26).
fn tunnels(root: &Path, spec: &str) {
    let part: Vec<&str> = spec.split(':').collect();
    let (port, to) = (part[1].parse::<u16>().unwrap(), format!("{}:{}", part[2], part[3]));
    note(root.join("tunnel_pids.log"), &std::process::id().to_string());
    let host = std::os::unix::process::parent_id();
    std::thread::spawn(move || {
        while std::os::unix::process::parent_id() == host {
            std::thread::sleep(Duration::from_millis(500));
        }
        std::process::exit(0);
    });
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
    for near in listener.incoming().flatten() {
        let Ok(far) = TcpStream::connect(&to) else { continue };
        for (from, into) in [(near.try_clone().unwrap(), far.try_clone().unwrap()), (far, near)] {
            std::thread::spawn(move || passes(from, into));
        }
    }
}

fn passes(mut from: TcpStream, mut into: TcpStream) {
    let mut chunk = [0u8; 65536];
    while let Ok(n) = from.read(&mut chunk) {
        if n == 0 || into.write_all(&chunk[..n]).is_err() {
            break;
        }
    }
    let _ = (from.shutdown(Shutdown::Both), into.shutdown(Shutdown::Both));
}

pub fn program(args: &[String]) {
    let [home, kind, fixture, given @ ..] = args else { panic!("HOME KIND FIXTURE ...") };
    let mut names: Vec<_> = std::env::vars_os().map(|(name, _)| name.to_string_lossy().into_owned()).collect();
    names.sort();
    let var = |name: &str| std::env::var(name).unwrap_or_default();
    let config = var(if kind == "codex" { "CODEX_HOME" } else { "CLAUDE_CONFIG_DIR" });
    let run = json!({"argv": given, "cwd": std::env::current_dir().unwrap(), "home": var("HOME"), "cfg": config, "env_keys": names});
    note(Path::new(home).join(format!("{kind}_runs.jsonl")), &run.to_string());
    let mut own = Command::new(std::env::current_exe().unwrap());
    own.args([kind, "--received", &format!("{home}/{kind}_received.txt"), "--fixture", fixture]);
    if kind == "codex" {
        assert_eq!(given, ["app-server"]);
    } else {
        own.args(given);
    }
    panic!("{}", own.exec());
}

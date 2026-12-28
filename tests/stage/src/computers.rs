//! Other computers of the person, as folders of this one: what `ssh` would reach. See `stand_in/ssh.rs`.

use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::{programs, repo, Folder};

/// The computers of a test: their folders, the settings of ssh that name them, and the `ssh` that leads to them.
pub struct Computers {
    root: PathBuf,
    /// The settings file of ssh.
    pub config: PathBuf,
    /// What stands as `ssh`.
    pub ssh: PathBuf,
}

fn quoted(path: &Path) -> String {
    format!("'{}'", path.display())
}

/// Writes a program of one line.
fn script(at: &Path, line: &str) {
    lico_testkit::stand_in(at, &format!("#!/bin/sh\nexec {line} \"$@\"\n"));
}

impl Computers {
    /// The settings name every one of `named`; the ones of `there` answer, `hang-box` hangs, and no other is found.
    #[track_caller]
    pub fn new(folder: &Folder, named: &[&str], there: &[&str]) -> Computers {
        let root = folder.path().to_path_buf();
        let settings = root.join("ssh_cfg");
        crate::seeds::private_folder(&settings);
        let config = settings.join("config");
        let text: String = named.iter().enumerate().map(|(n, name)| format!("Host {name}\n  HostName 10.20.0.{}\n  User u{}\n\n", 11 + n, 11 + n)).collect();
        std::fs::write(&config, text).unwrap();
        std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o600)).unwrap();
        let ssh = root.join("ssh");
        script(&ssh, &format!("{} ssh {}", quoted(&programs::stand_in()), quoted(&root)));
        let computers = Computers { root, config, ssh };
        there.iter().for_each(|name| crate::seeds::private_folder(&computers.home(name)));
        computers
    }

    /// The arguments of a host that reaches them.
    pub fn args(&self) -> Vec<std::ffi::OsString> {
        vec!["--ssh".into(), self.ssh.clone().into(), "--ssh-config".into(), self.config.clone().into()]
    }

    /// The home of the person on a computer.
    pub fn home(&self, name: &str) -> PathBuf {
        self.root.join("remote_hosts").join(name).join("user_home")
    }

    /// Whatever a computer is asked, it runs this line of the shell instead.
    #[track_caller]
    pub fn says(&self, name: &str, line: &str) {
        std::fs::write(self.home(name).with_file_name("says"), line).unwrap();
    }

    /// The programs a computer has: the ones in this folder and no other.
    #[track_caller]
    pub fn path(&self, name: &str, folder: &Path) {
        std::fs::write(self.home(name).with_file_name("path"), folder.to_str().unwrap()).unwrap();
    }

    /// Puts the stand-in of `claude` or `codex` into `~/.local/bin` of a computer.
    #[track_caller]
    pub fn install(&self, name: &str, kind: &str) {
        let home = self.home(name);
        let place = home.join(".local/bin");
        crate::seeds::private_folder(&place);
        let fixture = repo().join("tests/fixtures").join(if kind == "codex" { "codex_app_server/turn_with_approval.json" } else { "claude_stream/turn_with_permission.json" });
        script(&place.join(kind), &format!("{} remote-program {} {kind} {}", quoted(&programs::stand_in()), quoted(&home), quoted(&fixture)));
    }

    /// Puts a program into `~/.local/bin` of a computer that only signs in: `stand_in/login.rs`, with a code.
    #[track_caller]
    pub fn install_sign_in(&self, name: &str, kind: &str) {
        let place = self.home(name).join(".local/bin");
        crate::seeds::private_folder(&place);
        script(&place.join(kind), &format!("{} login code", quoted(&programs::stand_in())));
    }

    /// How a program was started on a computer, each time: `argv`, `cwd`, `home`, `cfg` (the folder of its account), `env_keys`.
    pub fn runs(&self, name: &str, kind: &str) -> Vec<Value> {
        let text = std::fs::read_to_string(self.home(name).join(format!("{kind}_runs.jsonl"))).unwrap_or_default();
        text.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
    }

    /// The file in which the program of a computer writes what it was given.
    pub fn received(&self, name: &str, kind: &str) -> PathBuf {
        self.home(name).join(format!("{kind}_received.txt"))
    }

    /// The computer of every call of `ssh`, in their order.
    pub fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.root.join("ssh_calls.log")).unwrap_or_default().lines().map(str::to_string).collect()
    }

    /// The processes that are or were tunnels.
    pub fn tunnels(&self) -> Vec<i32> {
        std::fs::read_to_string(self.root.join("tunnel_pids.log")).unwrap_or_default().lines().map(|pid| pid.parse().unwrap()).collect()
    }
}

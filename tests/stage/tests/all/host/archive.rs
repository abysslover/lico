//! `lico archive` and `lico wait` as commands, in a private home and without a host. The rules of a pass have their own tests in the component; here it is where the folder is set and who may read
//! it, the ends, what is printed (counts and sizes, never a name or a word of a conversation), that a source is never written to, and that what a program removed stays.

use crate::cli::{alone, ended};
use lico_stage::{Folder, Proc};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const SECRET: &str = "SECRET-WORDS-OF-A-CONVERSATION";

/// A home with one conversation of Claude and one of Codex, and the folder of the archive (not made).
struct Home {
    home: PathBuf,
    conversation: PathBuf,
    archive: PathBuf,
    folder: Folder,
}

impl Home {
    fn new() -> Home {
        let folder = Folder::new();
        let home = folder.folder("home");
        let conversation = home.join(".claude/projects/-proj/abc.jsonl");
        let other = home.join(".codex/sessions/2026/11/28/rollout-1.jsonl");
        for (path, text) in [(&conversation, format!("{{\"text\":\"{SECRET}\"}}\n")), (&other, "{\"c\":1}\n".into())] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Home { home, conversation, archive: folder.join("archive"), folder }
    }

    /// Runs the command under the umask 0: what others cannot read then is closed by the program itself.
    #[track_caller]
    fn runs(&self, args: &[&str]) -> (i32, String, String) {
        let mut command = alone(&[&["archive"], args].concat());
        command.env("HOME", &self.home).env("XDG_CONFIG_HOME", self.home.join("config")).current_dir(self.folder.path());
        // SAFETY: the call is allowed between fork and exec.
        unsafe {
            command.pre_exec(|| {
                libc::umask(0);
                Ok(())
            });
        }
        ended(&mut command)
    }

    #[track_caller]
    fn taken(&self, args: &[&str]) -> String {
        let (end, printed, said) = self.runs(args);
        assert_eq!((end, said.as_str()), (0, ""), "{args:?}: {printed}");
        printed
    }

    #[track_caller]
    fn set(&self) {
        self.taken(&["--set-dir", self.archive.to_str().unwrap()]);
    }

    #[track_caller]
    fn pass(&self, more: &[&str]) -> String {
        self.taken(&[&["--once"], more, &["--quiet", "0", "--min-free", "0"]].concat())
    }

    fn copy(&self) -> PathBuf {
        self.archive.join("claude/main/projects/-proj/abc.jsonl")
    }

    fn is_untouched(&self) -> bool {
        !self.home.join("config").exists()
    }
}

fn mode(path: &Path) -> u32 {
    std::fs::symlink_metadata(path).unwrap().permissions().mode() & 0o7777
}

/// `at` and everything below it.
fn everything(at: &Path) -> Vec<PathBuf> {
    let mut all = vec![at.to_path_buf()];
    let mut next = 0;
    while next < all.len() {
        all.extend(std::fs::read_dir(&all[next]).into_iter().flatten().map(|entry| entry.unwrap().path()));
        next += 1;
    }
    all
}

#[test]
fn a_command_that_is_refused_says_why_and_leaves_nothing_behind() {
    let home = Home::new();
    let (end, printed, said) = home.runs(&["--once"]);
    assert!((end, printed.as_str()) == (2, "") && said.contains("--set-dir"), "{end} {printed}{said}");
    assert!(home.is_untouched());
    for args in [&["--bogus"][..], &["--every"], &["--every", "soon"], &["--rate", "fast"], &["once"], &["--set-dir"]] {
        let (end, printed, said) = home.runs(args);
        assert!((end, printed.as_str()) == (1, "") && said.starts_with("usage: lico archive"), "{args:?}: {end} {printed}{said}");
        assert!(home.is_untouched(), "{args:?}");
    }
    let (end, _, said) = home.runs(&["--set-dir", "relative/folder"]);
    assert!(end == 1 && said.contains("absolute"), "{end} {said}");
    assert!(home.is_untouched() && !home.folder.join("relative").exists() && !home.home.join("relative").exists());
}

#[test]
fn a_pass_copies_what_the_programs_keep_for_the_owner_alone_and_tells_only_counts() {
    let home = Home::new();
    let source = || (std::fs::read(&home.conversation).unwrap(), std::fs::metadata(&home.conversation).unwrap().modified().unwrap());
    let before = source();
    home.set();
    let setting = home.home.join("config/lico/archive.json");
    assert_eq!((mode(&home.archive), mode(&setting)), (0o700, 0o600));
    let silent = |said: &str| assert!(!said.contains(SECRET) && !said.contains("abc.jsonl"), "{said}");
    let said = home.pass(&[]);
    assert!(said.contains("claude: 1 files") && said.contains("codex: 1 files") && said.trim_end().ends_with("pass done"), "{said}");
    silent(&said);
    assert_eq!((std::fs::read(home.copy()).unwrap(), mode(&home.copy())), (before.0.clone(), 0o600));
    assert_eq!(source(), before, "a source is never written to");
    assert_eq!((mode(&home.archive.join("manifest.jsonl")), mode(&home.archive.join("last_pass.txt"))), (0o600, 0o600));
    let open: Vec<_> = [everything(&home.archive), everything(&home.home.join("config"))].concat().into_iter().filter(|path| mode(path) & 0o077 != 0).collect();
    assert!(open.is_empty(), "others may use {open:?}");
    let status = home.taken(&["--status"]);
    assert!(status.contains("last pass") && status.contains("claude: 1 files, ") && status.contains("claude: 1 files ("), "{status}");
    silent(&status);
}

#[test]
fn a_second_pass_changes_nothing_and_what_a_program_removed_stays_in_the_archive() {
    let home = Home::new();
    home.set();
    home.pass(&[]);
    let manifest = || std::fs::read(home.archive.join("manifest.jsonl")).unwrap();
    let (written, kept) = (manifest(), std::fs::read(home.copy()).unwrap());
    let said = home.pass(&[]);
    assert!(said.contains("unchanged 1") && said.contains("copied 0"), "{said}");
    assert!(manifest() == written, "a pass that found nothing new writes nothing down");
    std::fs::remove_file(&home.conversation).unwrap();
    let said = home.pass(&[]);
    assert!(said.contains("gone 1"), "{said}");
    assert_eq!(std::fs::read(home.copy()).unwrap(), kept);
}

#[test]
fn a_dry_run_says_what_it_would_do_and_writes_nothing() {
    let home = Home::new();
    home.set();
    let said = home.pass(&["--dry-run"]);
    assert!(said.contains("would copy 1") && said.trim_end().ends_with("dry run done"), "{said}");
    assert_eq!(everything(&home.archive), [home.archive.as_path()], "not even a lock");
}

/// The time on the processor a process has used, in hundredths of a second.
fn worked(pid: i32) -> u64 {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    stat.rsplit(')').next().unwrap().split_whitespace().skip(11).take(2).map(|n| n.parse::<u64>().unwrap()).sum()
}

/// What an agent runs in the background in place of `sleep`.
#[test]
fn a_wait_ends_when_the_thing_happens_and_uses_no_processor_until_then() {
    let folder = Folder::new();
    let wait = |args: &[&str]| {
        let mut command = alone(&[&["wait"], args].concat());
        command.env_remove("LANG").env("HOME", folder.path()).current_dir(folder.path());
        command
    };
    let begin = |args: &[&str]| {
        let mut command = wait(args);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        Proc::start(command)
    };
    let mut sleeps = Command::new("sleep");
    sleeps.arg("60");
    let mut other = Proc::start(sleeps);
    let (mut file, mut process) = (begin(&["file", "sub/result.txt"]), begin(&["process", &other.pid().to_string()]));
    std::thread::sleep(Duration::from_secs(1));
    for (name, wait) in [("file", &mut file), ("process", &mut process)] {
        assert!(wait.runs(), "{name}: nothing has happened");
        assert!(worked(wait.pid()) <= 2, "{name}: it sleeps");
    }
    let end = |wait: &mut Proc| {
        let end = wait.ends_within(Duration::from_secs(10)).expect("the wait ends").code();
        let read = |from: Option<&mut dyn std::io::Read>| std::io::read_to_string(from.unwrap()).unwrap();
        (end, read(wait.0.stdout.as_mut().map(|s| s as _)).trim().to_string(), read(wait.0.stderr.as_mut().map(|s| s as _)))
    };
    let result = folder.folder("sub").join("result.txt");
    std::thread::sleep(Duration::from_millis(300));
    assert!(file.runs(), "only its folder is there");
    std::fs::write(&result, "done").unwrap();
    assert_eq!(end(&mut file), (Some(0), format!("there: {}", result.display()), String::new()));
    assert!(process.runs());
    other.kill();
    assert_eq!(end(&mut process), (Some(0), format!("ended: {}", other.pid()), String::new()));
    let began = Instant::now();
    assert_eq!(ended(&mut wait(&["change", "sub", "--limit", "1"])).0, 124);
    assert!((1.0..6.0).contains(&began.elapsed().as_secs_f32()), "{:?}", began.elapsed());
    assert_eq!(ended(&mut wait(&["for", "it"])).0, 1);
}

//! The contract of `lico-archive`: the command `run` and the hash, through the public names only. A command reads the home folder and the settings folder from the environment, which is the
//! process's, so every test that runs the command takes `ENV` first and sets both to a private folder of invented files; no file of a person is read, and the one pass that has nothing to
//! copy is a dry run.

use lico_archive::sha256::{hex_of, Sha256};
use std::fs;
use lico_os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

static ENV: Mutex<()> = Mutex::new(());

extern "C" {
    fn umask(mask: u32) -> u32;
}

/// A home of invented files and an archive folder beside it; the environment points at it for as long as the value lives.
struct World {
    root: PathBuf,
    home: PathBuf,
    arch: PathBuf,
    _env: MutexGuard<'static, ()>,
}

impl World {
    fn new(tag: &str) -> World {
        static N: AtomicU32 = AtomicU32::new(0);
        let env = ENV.lock().unwrap_or_else(|e| e.into_inner());
        let root = std::env::temp_dir().join(format!("lico-archive-contract-{}-{}-{tag}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let (home, arch) = (root.join("home"), root.join("arch"));
        fs::create_dir_all(&home).unwrap();
        std::env::set_var("HOME", &home);
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
        World { root, home, arch, _env: env }
    }

    fn put(&self, rel: &str, bytes: &[u8]) -> PathBuf {
        let path = self.home.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }

    /// The command with the flags that make a pass take every file now, at any speed and on any disk.
    fn run(&self, more: &[&str]) -> i32 {
        let mut args: Vec<String> = ["--once", "--dir", self.arch.to_str().unwrap(), "--rate", "0", "--min-free", "0", "--quiet", "0"].iter().map(|s| s.to_string()).collect();
        args.extend(more.iter().map(|s| s.to_string()));
        lico_archive::run(&args)
    }

    fn last_pass(&self) -> String {
        fs::read_to_string(self.arch.join("last_pass.txt")).unwrap_or_default()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

const CLAUDE: &str = ".claude/projects/-proj/abc.jsonl";
const CODEX: &str = ".codex/sessions/2026/11/28/rollout-1.jsonl";
const AGY: &str = ".gemini/antigravity-cli/conversations/c1.db";

fn three_programs(w: &World) {
    w.put(CLAUDE, b"{\"a\":1}\n{\"a\":2}\n");
    w.put(CODEX, b"{\"c\":1}\n");
    w.put(AGY, &[7u8; 5000]);
}

fn mtime(path: &Path) -> std::time::SystemTime {
    fs::metadata(path).unwrap().modified().unwrap()
}

#[test]
fn the_command_copies_what_the_three_programs_keep_byte_exact_and_a_second_run_takes_only_what_grew() {
    let w = World::new("copy");
    three_programs(&w);
    assert_eq!(w.run(&[]), 0);
    for (agent, rel, want) in [("claude", "projects/-proj/abc.jsonl", fs::read(w.home.join(CLAUDE)).unwrap()), ("codex", "sessions/2026/11/28/rollout-1.jsonl", fs::read(w.home.join(CODEX)).unwrap()), ("agy", "conversations/c1.db", fs::read(w.home.join(AGY)).unwrap())] {
        let kept = w.arch.join(agent).join("main").join(rel);
        assert_eq!(fs::read(&kept).unwrap(), want, "{agent}: a copy is byte-exact");
    }
    let first = w.last_pass();
    assert!(first.contains("claude: 1 files") && first.contains("copied 1, append 0"), "{first}");

    let mut longer = fs::read(w.home.join(CLAUDE)).unwrap();
    longer.extend_from_slice(b"{\"a\":3}\n");
    fs::write(w.home.join(CLAUDE), &longer).unwrap();
    assert_eq!(w.run(&[]), 0);
    assert_eq!(fs::read(w.arch.join("claude/main/projects/-proj/abc.jsonl")).unwrap(), longer, "what grew at its end is appended");
    let second = w.last_pass();
    assert!(second.contains("claude: 1 files") && second.contains("copied 0, append 1"), "{second}");
    assert!(second.contains("codex: 1 files") && second.contains("unchanged 1"), "a file that did not change is not copied again: {second}");
}

#[test]
fn a_source_is_never_written_and_what_was_kept_stays_when_the_source_is_gone() {
    let w = World::new("keep");
    three_programs(&w);
    let before: Vec<(Vec<u8>, std::time::SystemTime)> = [CLAUDE, CODEX, AGY].iter().map(|r| (fs::read(w.home.join(r)).unwrap(), mtime(&w.home.join(r)))).collect();
    assert_eq!(w.run(&[]), 0);
    let after: Vec<(Vec<u8>, std::time::SystemTime)> = [CLAUDE, CODEX, AGY].iter().map(|r| (fs::read(w.home.join(r)).unwrap(), mtime(&w.home.join(r)))).collect();
    assert_eq!(before, after, "a pass changes neither the bytes nor the time of a source");

    let kept = w.arch.join("codex/main/sessions/2026/11/28/rollout-1.jsonl");
    let bytes = fs::read(&kept).unwrap();
    fs::remove_file(w.home.join(CODEX)).unwrap();
    assert_eq!(w.run(&[]), 0);
    assert_eq!(fs::read(&kept).unwrap(), bytes, "nothing kept is deleted when the program removes its own file");
    assert!(w.last_pass().contains("gone 1"), "{}", w.last_pass());
}

#[test]
fn a_link_is_left_out_and_said_and_what_it_points_to_is_not_copied() {
    let w = World::new("link");
    three_programs(&w);
    let outside = w.root.join("outside.jsonl");
    fs::write(&outside, b"not a conversation of a program\n").unwrap();
    let link = w.home.join(".claude/projects/-proj/link.jsonl");
    symlink(&outside, &link).unwrap();
    assert_eq!(w.run(&[]), 0);
    assert!(!w.arch.join("claude/main/projects/-proj/link.jsonl").exists(), "a link is not taken");
    assert!(w.last_pass().contains("left out: links 1"), "{}", w.last_pass());
    assert_eq!(fs::read(&outside).unwrap(), b"not a conversation of a program\n", "and what it points to is not written");
}

#[test]
fn what_a_pass_says_is_counts_and_sizes_and_no_word_of_a_conversation() {
    let w = World::new("words");
    w.put(".claude/projects/-proj/secret-name-1234.jsonl", b"{\"text\":\"needle-word of a conversation\"}\n");
    assert_eq!(w.run(&[]), 0);
    let said = w.last_pass();
    assert!(said.contains("claude: 1 files") && said.ends_with("pass done\n"), "{said}");
    assert!(!said.contains("needle-word") && !said.contains("secret-name-1234"), "{said}");
}

#[test]
fn a_pass_that_would_leave_the_disk_too_full_stops_and_copies_nothing_and_still_exits_0() {
    let w = World::new("space");
    three_programs(&w);
    assert_eq!(w.run(&["--min-free", "100000000"]), 0, "the last flag wins: a floor no disk has");
    let said = w.last_pass();
    assert!(said.contains("stopped: the free space on the archive's disk would fall under the floor"), "{said}");
    assert!(!w.arch.join("claude").exists(), "nothing was copied");
}

#[test]
fn the_command_says_how_to_set_a_folder_when_none_is_set_and_refuses_a_bad_flag_and_a_relative_folder() {
    let w = World::new("setting");
    three_programs(&w);
    // the mode a folder or file ends up with is what the command asked for only when the mask lets everything through: a person's own mask may hide a mode that is too open
    unsafe { umask(0o022) };
    assert_eq!(lico_archive::run(&["--once".to_string()]), 2, "no folder is set");
    assert_eq!(lico_archive::run(&["--nonsense".to_string()]), 1, "a flag nobody knows is a usage error");
    assert_eq!(lico_archive::run(&["--every".to_string()]), 1, "a flag without its value is a usage error");
    assert_eq!(lico_archive::run(&["--set-dir".to_string(), "relative/folder".to_string()]), 1, "the folder must be absolute");

    assert_eq!(lico_archive::run(&["--set-dir".to_string(), w.arch.to_str().unwrap().to_string()]), 0);
    assert_eq!(fs::metadata(&w.arch).unwrap().permissions().mode() & 0o777, 0o700, "the archive folder is the person's alone");
    let settings = w.root.join("config/lico/archive.json");
    assert_eq!(fs::metadata(&settings).unwrap().permissions().mode() & 0o777, 0o600, "and so is the setting");

    assert_eq!(lico_archive::run(&["--status".to_string()]), 0, "the status of a folder with no pass in it");
    let args: Vec<String> = ["--once", "--dry-run", "--rate", "0", "--min-free", "0", "--quiet", "0"].iter().map(|s| s.to_string()).collect();
    assert_eq!(lico_archive::run(&args), 0, "the folder that was set is used");
    assert!(!w.arch.join("claude").exists() && !w.arch.join("last_pass.txt").exists(), "a dry run writes nothing into the archive");
}

#[test]
fn the_sha256_is_the_published_vectors_and_the_same_in_any_pieces() {
    assert_eq!(hex_of(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(hex_of(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    let whole = vec![b'a'; 1_000_000];
    assert_eq!(hex_of(&whole), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
    for cut in [1, 63, 64, 65, 4096, 999_999] {
        let mut hash = Sha256::new();
        for piece in whole.chunks(cut) {
            hash.update(piece);
        }
        assert_eq!(hash.finish_hex(), hex_of(&whole), "pieces of {cut}");
    }
}

#[test]
fn a_reader_is_told_where_the_copies_of_each_program_are_the_persons_own_first() {
    let w = World::new("copies");
    assert_eq!(lico_archive::copies(), [], "no archive is set");
    three_programs(&w);
    assert_eq!(w.run(&[]), 0);
    let account = w.arch.join("claude/acct-1f2e/projects");
    fs::create_dir_all(&account).unwrap();
    assert_eq!(lico_archive::run(&["--set-dir".to_string(), w.arch.to_str().unwrap().to_string()]), 0);
    let copies: Vec<(&str, Option<String>, PathBuf)> = lico_archive::copies().into_iter().map(|copy| (copy.program, copy.account, copy.at)).collect();
    let of = |program, account: Option<&str>, at: &str| (program, account.map(str::to_string), w.arch.join(at));
    assert_eq!(copies, [of("claude", None, "claude/main"), of("codex", None, "codex/main"), of("agy", None, "agy/main"), of("claude", Some("1f2e"), "claude/acct-1f2e")]);
    assert!(copies[0].2.join("projects/-proj/abc.jsonl").is_file(), "arranged as the folder of the program is");
}

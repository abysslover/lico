use super::making;
use super::manifest::{self, Entry};
use super::sources::{self, Limits};
use super::*;
use std::fs;
use std::path::PathBuf;
use lico_os::unix::fs::{symlink, PermissionsExt};
use std::sync::atomic::{AtomicU32, Ordering};

#[path = "kept_tests.rs"]
mod kept;
#[path = "pair_tests.rs"]
mod pairs;

struct Scratch(PathBuf);

impl Scratch {
    /// In memory where there is a folder for it: the passes of these tests sync thousands of small files, which takes half a minute on a disk that is busy.
    fn new(tag: &str) -> Scratch {
        let memory = Path::new("/dev/shm");
        Scratch::below(if memory.is_dir() { memory.into() } else { std::env::temp_dir() }, tag)
    }

    fn below(folder: PathBuf, tag: &str) -> Scratch {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = folder.join(format!("lico-conv-archive-{}-{}-{tag}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A home of a person who uses the three programs, and an empty archive folder beside it.
struct Tree {
    home: Scratch,
    arch: Scratch,
}

const CLAUDE: &str = "main/projects/-proj/abc.jsonl";
const CODEX: &str = "main/sessions/2026/11/28/rollout-1.jsonl";
const AGY_DB: &str = "main/conversations/c1.db";
const AGY_WAL: &str = "main/conversations/c1.db-wal";
/// The time of every pass: far after any file of a test was written.
const NOW: i64 = 4_000_000_000;

fn put(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn set_mtime(path: &Path, secs: u64) {
    let file = fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs)).unwrap();
}

/// Gives every file below `dir` this modification time.
fn age_all(dir: &Path, secs: u64) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        if entry.file_type().unwrap().is_dir() {
            age_all(&entry.path(), secs);
        } else {
            set_mtime(&entry.path(), secs);
        }
    }
}

fn tree() -> Tree {
    let t = Tree { home: Scratch::new("home"), arch: Scratch::new("arch") };
    let h = &t.home.0;
    put(&h.join(".claude/projects/-proj/abc.jsonl"), b"{\"a\":1}\n{\"a\":2}\n");
    put(&h.join(".claude/projects/-proj/abc/subagents/agent-1.jsonl"), b"{\"s\":1}\n");
    put(&h.join(".claude/history.jsonl"), b"{\"h\":1}\n");
    put(&h.join(".codex/sessions/2026/11/28/rollout-1.jsonl"), b"{\"c\":1}\n");
    put(&h.join(".codex/history.jsonl"), b"{\"ch\":1}\n");
    put(&h.join(".gemini/antigravity-cli/conversations/c1.db"), &[7u8; 5000]);
    put(&h.join(".gemini/antigravity-cli/conversations/c1.db-wal"), &[9u8; 700]);
    put(&h.join(".gemini/antigravity-cli/conversations/c1.db-shm"), &[1u8; 100]);
    put(&h.join(".gemini/antigravity-cli/conversations/notes.txt"), b"not a store");
    put(&h.join(".gemini/antigravity-cli/history.jsonl"), b"{\"g\":1}\n");
    t
}

fn config(t: &Tree) -> Config {
    Config { dir: t.arch.0.clone(), quiet_secs: 0, rate: 0, min_free: 0, now: NOW, dry_run: false, free: |_| None, limits: Limits::default() }
}

/// One pass of the program. The lock of a pass is an `flock`, which belongs to the open file and not to the thread: a program that another test starts (the tests of this binary run side by side
/// and start `git` and others) has a copy of every file this test has open until it has been started, and so holds the lock a moment longer than the pass that took it, and the next pass of the
/// same test finds it held. A pass is therefore asked again for up to two seconds before it is taken to be locked; a lock that is really held stays `locked` (see `one_pass_at_a_time`).
fn pass_when_free(cfg: &Config, roots: &[sources::Root]) -> Report {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        let report = pass(cfg, roots).unwrap();
        if !report.locked || std::time::Instant::now() >= end {
            return report;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn run_with(t: &Tree, change: impl FnOnce(&mut Config)) -> Report {
    let mut cfg = config(t);
    change(&mut cfg);
    pass_when_free(&cfg, &sources::roots(&t.home.0))
}

fn run_pass(t: &Tree) -> Report {
    run_with(t, |_| {})
}

fn archived(t: &Tree, agent: &str, path: &str) -> PathBuf {
    t.arch.0.join(agent).join(path)
}

fn source(t: &Tree, rel: &str) -> PathBuf {
    t.home.0.join(rel)
}

fn lines_of_manifest(t: &Tree) -> Vec<serde_json::Value> {
    fs::read_to_string(t.arch.0.join(manifest::NAME)).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

fn events(t: &Tree, agent: &str, path: &str) -> Vec<String> {
    lines_of_manifest(t).iter().filter(|v| v["agent"] == agent && v["path"] == path).map(|v| v["event"].as_str().unwrap().to_string()).collect()
}

#[test]
fn sha256_matches_the_published_vectors_and_is_the_same_in_any_pieces() {
    assert_eq!(sha256::hex_of(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(sha256::hex_of(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(sha256::hex_of(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
    for (n, want) in [
        (55, "9f4390f8d30c2dd92ec9f095b65e2b9ae9b0a925a5258e241c9f1e910f734318"),
        (56, "b35439a4ac6f0948b6d6f9e3c6af0f5f590ce20f1bde7090ef7970686ec6738a"),
        (57, "f13b2d724659eb3bf47f2dd6af1accc87b81f09f59f2b75e5c0bed6589dfe8c6"),
        (63, "7d3e74a05d7db15bce4ad9ec0658ea98e3f06eeecf16b4c6fff2da457ddc2f34"),
        (64, "ffe054fe7ae0cb6dc65c3af9b61d5209f439851db43d0ba5997337df154668eb"),
        (65, "635361c48bb9eab14198e76ea8ab7f1a41685d6ad62aa9146d301d4f17eb0ae0"),
        (119, "31eba51c313a5c08226adf18d4a359cfdfd8d2e816b13f4af952f7ea6584dcfb"),
        (120, "2f3d335432c70b580af0e8e1b3674a7c020d683aa5f73aaaedfdc55af904c21c"),
        (128, "6836cf13bac400e9105071cd6af47084dfacad4e5e302c94bfed24e013afb73e"),
    ] {
        assert_eq!(sha256::hex_of(&vec![b'a'; n]), want, "{n} bytes: the lengths around the padding boundaries");
    }
    let million = vec![b'a'; 1_000_000];
    assert_eq!(sha256::hex_of(&million), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
    for cut in [1usize, 55, 56, 63, 64, 65, 999] {
        let mut hash = sha256::Sha256::new();
        for piece in million[..2000].chunks(cut) {
            hash.update(piece);
        }
        assert_eq!(hash.finish_hex(), sha256::hex_of(&million[..2000]), "pieces of {cut}");
    }
}

#[test]
fn a_manifest_gives_the_last_line_of_a_path_skips_a_torn_one_and_the_next_line_does_not_join_it() {
    let dir = Scratch::new("manifest");
    let entry = |size: u64, event: &str| Entry { agent: "claude".into(), path: "main/p.jsonl".into(), size, mtime_ns: 5, head: "h".into(), tail: "t".into(), sha256: "s".into(), from: 0, event: event.into(), at: 9, parted: false, dev: 1, ino: 2 };
    manifest::append(&dir.0, &[entry(10, "copied"), entry(20, "appended")]).unwrap();
    assert_eq!(manifest::load(&dir.0)[&("claude".to_string(), "main/p.jsonl".to_string())].size, 20, "the last line of a path is its state");
    let path = dir.0.join(manifest::NAME);
    let mut text = fs::read_to_string(&path).unwrap();
    text.push_str("{\"agent\":\"claude\",\"path\":\"main/p.jsonl\",\"size\":99"); // a line cut by a crash
    fs::write(&path, text).unwrap();
    assert_eq!(manifest::load(&dir.0)[&("claude".to_string(), "main/p.jsonl".to_string())].size, 20, "a torn line is no line");
    manifest::append(&dir.0, &[entry(30, "appended")]).unwrap();
    assert_eq!(manifest::load(&dir.0)[&("claude".to_string(), "main/p.jsonl".to_string())].size, 30, "the next line stands on its own");
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
}

#[test]
fn the_walk_takes_only_regular_files_of_the_programs_and_counts_what_it_leaves_out() {
    let t = tree();
    let h = &t.home.0;
    symlink(h.join(".claude/history.jsonl"), h.join(".claude/projects/-proj/link.jsonl")).unwrap();
    symlink(h.join(".claude/projects/-proj"), h.join(".claude/projects/dirlink")).unwrap();
    fs::hard_link(h.join(".claude/history.jsonl"), h.join(".claude/projects/-proj/again.jsonl")).unwrap();
    put(&h.join(".claude/projects/-proj/odd\nname.jsonl"), b"x");
    let (found, skipped, missing) = sources::walk(&sources::roots(h), Limits::default(), None);
    let paths: Vec<&str> = found.iter().map(|f| f.path.as_str()).collect();
    for want in [CLAUDE, "main/projects/-proj/abc/subagents/agent-1.jsonl", "main/history.jsonl", CODEX, AGY_DB, AGY_WAL] {
        assert!(paths.contains(&want), "{want} is taken: {paths:?}");
    }
    assert!(!paths.iter().any(|p| p.contains("c1.db-shm") || p.contains("notes.txt")), "of the folder of agy only the stores and their logs: {paths:?}");
    assert!(!paths.iter().any(|p| p.contains("link") || p.contains("odd")), "{paths:?}");
    assert_eq!((skipped.links, skipped.odd_names, skipped.duplicates), (2, 1, 1), "a link to a file, a link to a folder, a name with a newline, a second name of the same file: {skipped:?}");
    assert!(missing.iter().any(|(agent, label)| *agent == "lico" && label == "main"), "a folder that is not there is said to be missing: {missing:?}");
}

#[test]
fn the_walk_stops_at_its_limits_and_says_so_and_never_walks_the_archive_itself() {
    let t = tree();
    let h = &t.home.0;
    let (found, skipped, _) = sources::walk(&sources::roots(h), Limits { max_entries: 3, ..Limits::default() }, None);
    assert!(skipped.over_limit && found.len() < 8, "{} files, {skipped:?}", found.len());
    put(&h.join(".claude/projects/a/b/c/deep.jsonl"), b"x");
    let (found, skipped, _) = sources::walk(&sources::roots(h), Limits { max_depth: 2, ..Limits::default() }, None);
    assert!(skipped.too_deep >= 1 && !found.iter().any(|f| f.path.ends_with("deep.jsonl")), "{skipped:?}");
    let inside = h.join(".claude/projects/archive-here");
    fs::create_dir_all(&inside).unwrap();
    put(&inside.join("copy.jsonl"), b"x");
    let meta = fs::metadata(&inside).unwrap();
    let (found, _, _) = sources::walk(&sources::roots(h), Limits::default(), Some((lico_os::unix::fs::MetadataExt::dev(&meta), lico_os::unix::fs::MetadataExt::ino(&meta))));
    assert!(!found.iter().any(|f| f.path.contains("archive-here")), "the archive's own folder is never walked");
}

#[test]
fn a_first_pass_copies_every_kind_byte_for_byte_and_a_second_changes_nothing() {
    let t = tree();
    let first = run_pass(&t);
    for (agent, path, rel) in [
        ("claude", CLAUDE, ".claude/projects/-proj/abc.jsonl"),
        ("claude", "main/projects/-proj/abc/subagents/agent-1.jsonl", ".claude/projects/-proj/abc/subagents/agent-1.jsonl"),
        ("claude", "main/history.jsonl", ".claude/history.jsonl"),
        ("codex", CODEX, ".codex/sessions/2026/11/28/rollout-1.jsonl"),
        ("agy", AGY_DB, ".gemini/antigravity-cli/conversations/c1.db"),
        ("agy", AGY_WAL, ".gemini/antigravity-cli/conversations/c1.db-wal"),
        ("agy", "main/history.jsonl", ".gemini/antigravity-cli/history.jsonl"),
    ] {
        assert_eq!(fs::read(archived(&t, agent, path)).unwrap(), fs::read(source(&t, rel)).unwrap(), "{path}");
        assert_eq!(events(&t, agent, path), ["copied"], "{path}");
    }
    assert!(!archived(&t, "agy", "main/conversations/notes.txt").exists() && !archived(&t, "agy", "main/conversations/c1.db-shm").exists());
    assert_eq!((first.per_agent["claude"].copied, first.per_agent["codex"].copied, first.per_agent["agy"].copied), (3, 2, 3));
    let lines = lines_of_manifest(&t).len();
    let second = run_pass(&t);
    assert_eq!(second.per_agent.values().map(|t| t.copied + t.appended + t.replaced).sum::<usize>(), 0);
    assert_eq!((second.per_agent["claude"].unchanged, lines_of_manifest(&t).len()), (3, lines), "nothing is written when nothing changed");
}

#[test]
fn a_transcript_that_grew_is_appended_by_the_bytes_it_grew_by() {
    let t = tree();
    run_pass(&t);
    let src = source(&t, ".claude/projects/-proj/abc.jsonl");
    let mut text = fs::read(&src).unwrap();
    text.extend_from_slice(b"{\"a\":3}\n");
    fs::write(&src, &text).unwrap();
    set_mtime(&src, 1_790_000_000);
    let second = run_pass(&t);
    assert_eq!((second.per_agent["claude"].appended, second.per_agent["claude"].bytes), (1, 8), "only the new bytes are copied");
    assert_eq!(fs::read(archived(&t, "claude", CLAUDE)).unwrap(), text);
    assert_eq!(events(&t, "claude", CLAUDE), ["copied", "appended"]);
    let last = lines_of_manifest(&t).into_iter().rev().find(|v| v["path"] == CLAUDE).unwrap();
    assert_eq!((last["from"].as_u64(), last["size"].as_u64()), (Some(16), Some(24)));
    assert_eq!(last["sha256"], sha256::hex_of(b"{\"a\":3}\n"), "the hash is of what this event wrote");
}

#[test]
fn a_file_whose_start_changed_is_copied_whole_and_replaces_the_copy_without_keeping_the_old() {
    let t = tree();
    run_pass(&t);
    let src = source(&t, ".claude/projects/-proj/abc.jsonl");
    fs::write(&src, b"{\"x\":9}\n{\"a\":2}\n{\"a\":3}\n").unwrap(); // longer, but not the same start
    set_mtime(&src, 1_790_000_000);
    let second = run_pass(&t);
    assert_eq!((second.per_agent["claude"].replaced, second.per_agent["claude"].appended, second.per_agent["claude"].kept_prev), (1, 0, 0));
    assert_eq!(fs::read(archived(&t, "claude", CLAUDE)).unwrap(), fs::read(&src).unwrap());
    assert_eq!(events(&t, "claude", CLAUDE), ["copied", "replaced"]);
    let beside: Vec<_> = fs::read_dir(archived(&t, "claude", "main/projects/-proj")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.contains(".prev-")).collect();
    assert!(beside.is_empty(), "a file that did not shrink keeps no old copy: {beside:?}");
}

#[test]
fn a_file_that_got_smaller_keeps_the_old_copy_beside_the_new_one() {
    let t = tree();
    run_pass(&t);
    let src = source(&t, ".claude/projects/-proj/abc.jsonl");
    let old = fs::read(&src).unwrap();
    fs::write(&src, b"{\"b\":1}\n").unwrap();
    set_mtime(&src, 1_790_000_000);
    let second = run_pass(&t);
    assert_eq!((second.per_agent["claude"].replaced, second.per_agent["claude"].kept_prev), (1, 1));
    assert_eq!(fs::read(archived(&t, "claude", CLAUDE)).unwrap(), b"{\"b\":1}\n");
    assert_eq!(fs::read(archived(&t, "claude", &format!("{CLAUDE}.prev-{NOW}"))).unwrap(), old, "no byte that was archived is lost");
    assert!(events(&t, "claude", &format!("{CLAUDE}.prev-{NOW}")) == ["kept_prev"], "{:?}", lines_of_manifest(&t));
    // a second rewrite in the same second does not overwrite the old copy that was kept
    fs::write(&src, b"{}\n").unwrap();
    set_mtime(&src, 1_790_000_100);
    run_pass(&t);
    assert_eq!(fs::read(archived(&t, "claude", &format!("{CLAUDE}.prev-{NOW}"))).unwrap(), old);
    assert_eq!(fs::read(archived(&t, "claude", &format!("{CLAUDE}.prev-{NOW}-1"))).unwrap(), b"{\"b\":1}\n");
}

#[test]
fn a_source_that_disappeared_stays_in_the_archive_is_marked_gone_once_and_seen_when_it_returns() {
    let t = tree();
    run_pass(&t);
    let src = source(&t, ".codex/sessions/2026/11/28/rollout-1.jsonl");
    let bytes = fs::read(&src).unwrap();
    let mtime = fs::metadata(&src).unwrap().modified().unwrap();
    fs::remove_file(&src).unwrap();
    let second = run_pass(&t);
    assert_eq!(second.per_agent["codex"].gone, 1);
    assert_eq!(fs::read(archived(&t, "codex", CODEX)).unwrap(), bytes, "what the program removed is still here");
    assert_eq!(events(&t, "codex", CODEX), ["copied", "gone"]);
    run_pass(&t);
    assert_eq!(events(&t, "codex", CODEX), ["copied", "gone"], "said once");
    fs::write(&src, &bytes).unwrap();
    fs::OpenOptions::new().write(true).open(&src).unwrap().set_modified(mtime).unwrap();
    run_pass(&t);
    assert_eq!(events(&t, "codex", CODEX), ["copied", "gone", "seen"]);
}

#[test]
fn a_folder_that_is_not_there_does_not_make_its_files_gone() {
    let t = tree();
    run_pass(&t);
    fs::rename(source(&t, ".codex"), source(&t, ".codex-away")).unwrap(); // a disk that is not mounted
    let second = run_pass(&t);
    assert_eq!(second.per_agent.get("codex").map_or(0, |t| t.gone), 0);
    assert_eq!(events(&t, "codex", CODEX), ["copied"]);
}

#[test]
fn a_file_written_a_moment_ago_is_left_for_the_next_pass() {
    let t = tree();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let recent = run_with(&t, |c| {
        c.now = now;
        c.quiet_secs = 3600;
    });
    assert_eq!(recent.per_agent.values().map(|t| t.recent).sum::<usize>(), 8, "every file was written a moment ago");
    assert!(!t.arch.0.join("claude").exists(), "nothing was copied");
    let later = run_with(&t, |c| c.now = now + 7200);
    assert_eq!(later.per_agent["claude"].copied, 3);
}

#[test]
fn a_database_and_its_log_are_taken_together_and_dropped_together_when_a_source_changes_meanwhile() {
    use std::io::Write;
    thread_local!(static TARGET: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) });
    thread_local!(static DONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    let t = tree();
    TARGET.with(|x| *x.borrow_mut() = Some(source(&t, ".gemini/antigravity-cli/conversations/c1.db-wal")));
    let report = run_with(&t, |c| {
        c.free = |_| {
            // the program writes to its log after the walk and before the copy ends
            if !DONE.with(|d| d.replace(true)) {
                TARGET.with(|x| fs::OpenOptions::new().append(true).open(x.borrow().as_ref().unwrap()).unwrap().write_all(b"the program wrote more").unwrap());
            }
            Some(u64::MAX / 2)
        }
    });
    assert_eq!(report.per_agent["agy"].changed_during, 2, "the database and its log are dropped together: {:?}", report.per_agent["agy"]);
    let dropped = &report.per_agent["agy"];
    assert_eq!((dropped.copied, dropped.bytes), (1, 8), "only the 8 bytes of the history file were copied, the pair that was dropped is not reported as copied: {dropped:?}");
    assert!(!archived(&t, "agy", AGY_DB).exists() && !archived(&t, "agy", AGY_WAL).exists());
    assert!(events(&t, "agy", AGY_DB).is_empty() && events(&t, "agy", AGY_WAL).is_empty(), "no line promises a file that is not there");
    let leftovers: Vec<_> = fs::read_dir(archived(&t, "agy", "main/conversations")).map(|r| r.flatten().map(|e| e.file_name()).collect()).unwrap_or_default();
    assert!(leftovers.is_empty(), "no part file is left: {leftovers:?}");
    let next = run_pass(&t);
    assert_eq!(next.per_agent["agy"].copied, 2, "the next pass takes the pair, now that it does not change");
    assert_eq!(fs::read(archived(&t, "agy", AGY_WAL)).unwrap(), fs::read(source(&t, ".gemini/antigravity-cli/conversations/c1.db-wal")).unwrap());
}

#[test]
fn a_pass_stops_before_the_free_space_would_fall_under_the_floor() {
    let t = tree();
    age_all(&t.home.0, 1_700_000_000);
    for rel in [".gemini/antigravity-cli/conversations/c1.db", ".gemini/antigravity-cli/conversations/c1.db-wal"] {
        set_mtime(&source(&t, rel), 1_790_000_000); // the database and its log come last: the oldest files come first
    }
    let report = run_with(&t, |c| {
        c.free = |_| Some(5_000);
        c.min_free = 4_000;
    });
    assert!(report.stopped_for_space);
    assert_eq!(report.per_agent.values().map(|t| t.copied).sum::<usize>(), 6, "what was not copied is not said to be");
    assert!(!archived(&t, "agy", AGY_DB).exists(), "the 5,000 byte database does not fit above a floor of 4,000 in 5,000 free");
    assert!(report_lines(&report, false).iter().any(|l| l.starts_with("stopped:")));
}

#[test]
fn the_speed_limit_holds_the_average_speed() {
    let t = tree();
    put(&source(&t, ".claude/projects/-proj/big.jsonl"), &vec![b'z'; 2 << 20]);
    let start = std::time::Instant::now();
    run_with(&t, |c| c.rate = 4 << 20);
    assert!(start.elapsed() >= std::time::Duration::from_millis(400), "2 MiB at 4 MiB a second takes half a second: {:?}", start.elapsed());
}

#[test]
fn one_pass_at_a_time() {
    let t = tree();
    fs::create_dir_all(&t.arch.0).unwrap();
    let holder = fs::OpenOptions::new().create(true).write(true).truncate(false).open(t.arch.0.join(".lock")).unwrap();
    assert!(copy::try_lock(&holder));
    let report = pass(&config(&t), &sources::roots(&t.home.0)).unwrap();
    assert!(report.locked && report.per_agent.is_empty());
    assert!(!archived(&t, "claude", CLAUDE).exists());
    drop(holder);
    assert!(!run_pass(&t).locked, "the lock is given back with the file");
}

#[test]
fn a_dry_run_writes_nothing_and_says_what_it_would_do() {
    let t = tree();
    fs::remove_dir_all(&t.arch.0).unwrap();
    let report = run_with(&t, |c| c.dry_run = true);
    assert!(!t.arch.0.exists(), "not even the folder is made");
    assert_eq!(report.per_agent["claude"].copied, 3);
    assert!(report.per_agent["agy"].bytes >= 5_700);
    assert!(report_lines(&report, true).iter().any(|l| l.contains("would copy 3")), "{:?}", report_lines(&report, true));
}

#[test]
fn the_archive_inside_a_source_is_never_walked_into_itself() {
    let t = tree();
    let inside = source(&t, ".claude/projects/_archive");
    fs::create_dir_all(&inside).unwrap();
    let mut cfg = config(&t);
    cfg.dir = inside.clone();
    assert!(!pass_when_free(&cfg, &sources::roots(&t.home.0)).locked);
    assert!(!pass_when_free(&cfg, &sources::roots(&t.home.0)).locked);
    assert!(!inside.join("claude/main/projects/_archive").exists(), "a second pass did not copy the first one's copy");
}

#[test]
fn a_leftover_part_file_is_removed_at_the_start_of_a_pass_and_nothing_else_is() {
    let t = tree();
    run_pass(&t);
    let part = archived(&t, "claude", "main/projects/-proj/abc.jsonl.part");
    put(&part, b"half");
    let prev = archived(&t, "claude", "main/projects/-proj/old.jsonl.prev-1");
    put(&prev, b"kept");
    fs::remove_file(t.arch.0.join(making::MAKING)).unwrap(); // as an earlier version left the archive
    run_pass(&t);
    assert!(!part.exists());
    assert!(prev.exists(), "nothing the archive keeps is removed");
}

#[test]
fn the_archive_is_owner_only() {
    let t = tree();
    fs::remove_dir_all(&t.arch.0).unwrap(); // the pass makes the folder itself
    run_pass(&t);
    for path in [t.arch.0.clone(), archived(&t, "claude", "main/projects/-proj"), archived(&t, "agy", AGY_DB), t.arch.0.join(manifest::NAME)] {
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o077;
        assert_eq!(mode, 0, "{} has no group or other permission", path.display());
    }
}

#[test]
fn a_copy_that_is_missing_or_longer_than_the_manifest_says_is_made_again() {
    let t = tree();
    run_pass(&t);
    fs::remove_file(archived(&t, "codex", CODEX)).unwrap(); // someone removed the copy
    let longer = archived(&t, "claude", CLAUDE);
    fs::write(&longer, b"{\"a\":1}\n{\"a\":2}\n{\"torn append").unwrap(); // a crash in the middle of an append
    let second = run_pass(&t);
    assert_eq!((second.per_agent["codex"].copied + second.per_agent["codex"].replaced, second.per_agent["claude"].replaced), (1, 1));
    assert_eq!(fs::read(archived(&t, "codex", CODEX)).unwrap(), fs::read(source(&t, ".codex/sessions/2026/11/28/rollout-1.jsonl")).unwrap());
    assert_eq!(fs::read(&longer).unwrap(), fs::read(source(&t, ".claude/projects/-proj/abc.jsonl")).unwrap(), "made again from the source, not trusted");
}

#[test]
fn the_oldest_files_come_first() {
    let t = tree();
    for (rel, at) in [(".claude/projects/-proj/abc.jsonl", 1_700_000_300u64), (".codex/sessions/2026/11/28/rollout-1.jsonl", 1_700_000_100), (".claude/history.jsonl", 1_700_000_200)] {
        set_mtime(&source(&t, rel), at);
    }
    run_pass(&t);
    let order: Vec<(String, String)> = lines_of_manifest(&t).iter().map(|v| (v["agent"].as_str().unwrap().to_string(), v["path"].as_str().unwrap().to_string())).collect();
    let at = |agent: &str, path: &str| order.iter().position(|(a, p)| a == agent && p == path).unwrap();
    assert!(at("codex", CODEX) < at("claude", "main/history.jsonl") && at("claude", "main/history.jsonl") < at("claude", CLAUDE), "{order:?}");
}

#[test]
fn the_settings_are_kept_owner_only_and_read_back_and_a_relative_folder_is_not_a_folder() {
    let dir = Scratch::new("settings");
    let file = dir.0.join("lico/archive.json");
    write_settings(&file, &Settings { dir: Some(PathBuf::from("/somewhere/archive")), rate_mib: Some(10), min_free_gib: None }).unwrap();
    assert_eq!(read_settings(&file), Settings { dir: Some(PathBuf::from("/somewhere/archive")), rate_mib: Some(10), min_free_gib: None });
    assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(fs::metadata(file.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
    fs::write(&file, br#"{"dir":"relative/path"}"#).unwrap();
    assert_eq!(read_settings(&file).dir, None);
    assert_eq!(read_settings(&dir.0.join("none.json")), Settings::default());
}

#[test]
fn the_arguments_are_checked_before_anything_is_done() {
    let args = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
    assert!(parse(&args("--once")).is_ok() && parse(&args("--every 600 --rate 10 --min-free 5 --quiet 30 --dry-run")).is_ok() && parse(&args("--status")).is_ok());
    for bad in ["--every", "--every x", "--rate", "--bogus", "once", "--set-dir"] {
        assert!(parse(&args(bad)).is_err(), "{bad}");
    }
}

#[test]
fn what_the_manifest_says_is_told_as_counts_and_sizes_only() {
    let t = tree();
    assert_eq!(status_lines(&t.arch.0), ["the archive holds nothing yet"]);
    run_pass(&t);
    fs::remove_file(source(&t, ".codex/history.jsonl")).unwrap();
    run_pass(&t);
    let lines = status_lines(&t.arch.0);
    let agy = lines.iter().find(|l| l.starts_with("agy:")).unwrap();
    assert!(agy.contains("3 files") && agy.contains("5.6 KiB"), "{agy}");
    assert!(lines.iter().find(|l| l.starts_with("codex:")).unwrap().contains("1 gone from the source"), "{lines:?}");
    assert!(lines.iter().all(|l| !l.contains("abc.jsonl")), "no file name is told");
    assert_eq!(bytes_text(3 << 30), "3.0 GiB");
    assert_eq!(bytes_text(1536), "1.5 KiB");
}

#[test]
fn the_status_counts_the_chat_records_that_left_this_computer_and_says_what_is_never_copied() {
    let t = tree();
    let state = ".local/state/lico";
    for name in ["skiwi7", "squince8"] {
        put(&source(&t, &format!("{state}/registry/local/{name}.jsonl")), b"{\"v\":1,\"t\":\"user\",\"text\":\"plum\"}\n");
    }
    put(&source(&t, &format!("{state}/registry/sessions.json")), b"{\"sessions\":[]}\n");
    put(&source(&t, &format!("{state}/lico-log/skiwi7.jsonl")), b"a shown line\n");
    put(&source(&t, &format!("{state}/registry/local/skiwi7.about")), b"a note\n");
    put(&source(&t, ".claude/projects/registry/local/skiwi7.jsonl"), b"{\"a\":3}\n");
    run_pass(&t);
    let said = |lines: &[String]| lines.iter().filter(|l| l.contains("no longer on this computer")).cloned().collect::<Vec<_>>();
    let lines = status_lines(&t.arch.0);
    assert!(said(&lines).is_empty(), "every record is still here: {lines:?}");
    assert!(lines.iter().any(|l| l == "not copied: a Local LLM chat over ssh (it is kept on its own computer)"), "{lines:?}");

    // The chat moves to its computer (or is deleted): its record and its log of shown lines leave this computer. Files that are no record of a chat leave too: a note beside the record, the
    // list of sessions, and a file of Claude whose path only looks like the place of a record.
    for gone in ["registry/local/skiwi7.jsonl", "registry/local/skiwi7.about", "lico-log/skiwi7.jsonl", "registry/sessions.json"] {
        fs::remove_file(source(&t, &format!("{state}/{gone}"))).unwrap();
    }
    fs::remove_file(source(&t, ".claude/projects/registry/local/skiwi7.jsonl")).unwrap();
    run_pass(&t);
    let lines = status_lines(&t.arch.0);
    assert_eq!(said(&lines), ["lico: Local LLM chats no longer on this computer: 1 (deleted, or kept on their own computer); the copies made before stay here"], "only the record counts: {lines:?}");
    assert!(lines.iter().find(|l| l.starts_with("lico:")).unwrap().contains("4 gone from the source"), "{lines:?}");
    assert_eq!(fs::read(archived(&t, "lico", "main/registry/local/skiwi7.jsonl")).unwrap(), b"{\"v\":1,\"t\":\"user\",\"text\":\"plum\"}\n", "the copy stays");
    assert!(lines.iter().all(|l| !l.contains("skiwi7") && !l.contains("plum")), "no name and no word is told: {lines:?}");
}

#[test]
fn a_pass_the_host_starts_is_this_program_once_and_in_a_capped_scope_only_when_there_can_be_one() {
    let exe = Path::new("/the/lico");
    let words = |c: &std::process::Command| std::iter::once(c.get_program()).chain(c.get_args()).map(|a| a.to_string_lossy().to_string()).collect::<Vec<_>>();
    assert_eq!(words(&schedule::pass_command(exe, false)), ["/the/lico", "archive", "--once"]);
    let scoped = words(&schedule::pass_command(exe, true));
    assert_eq!(scoped[0], "systemd-run");
    assert!(scoped.contains(&"--user".to_string()) && scoped.contains(&"--scope".to_string()) && scoped.iter().any(|a| a.starts_with("MemoryHigh=")) && scoped.iter().any(|a| a.starts_with("MemoryMax=")), "{scoped:?}");
    assert_eq!(scoped[scoped.len() - 3..], ["/the/lico", "archive", "--once"], "the program and its arguments come after `--`: {scoped:?}");
    assert!(scoped.iter().any(|a| a == "--"));
}

#[test]
fn a_program_that_was_replaced_while_the_host_ran_is_the_one_in_its_place() {
    let t = tree();
    let at = t.home.0.join("lico");
    fs::write(&at, b"new").unwrap();
    let gone = PathBuf::from(format!("{} (deleted)", at.display()));
    assert_eq!(schedule::in_its_place(gone.clone()), at, "what the system says after an install");
    assert_eq!(schedule::in_its_place(at.clone()), at);
    fs::write(&gone, b"a file with that name").unwrap();
    assert_eq!(schedule::in_its_place(gone.clone()), gone, "a program that is really named so");
}

#[test]
fn what_the_last_pass_said_is_kept_owner_only_and_shown_by_the_status() {
    let t = tree();
    run_pass(&t);
    write_last_pass(&t.arch.0, NOW, &["claude: 3 files".to_string(), "pass done".to_string()]);
    assert_eq!(fs::metadata(t.arch.0.join("last_pass.txt")).unwrap().permissions().mode() & 0o777, 0o600);
    let lines = status_lines(&t.arch.0);
    assert!(lines.iter().any(|l| l.starts_with("last pass: at 2096-")) && lines.iter().any(|l| l == "last pass: claude: 3 files"), "{lines:?}");
    assert_eq!(lines.last().map(String::as_str), Some(format!("folder: {}", t.arch.0.display()).as_str()));
}

#[test]
fn a_program_without_a_history_file_is_not_an_unreadable_file() {
    let t = tree();
    fs::remove_file(source(&t, ".claude/history.jsonl")).unwrap();
    fs::remove_file(source(&t, ".codex/history.jsonl")).unwrap();
    let (found, skipped, _) = sources::walk(&sources::roots(&t.home.0), Limits::default(), None);
    assert_eq!(skipped, sources::Skipped::default(), "a file that is not there is nothing left out");
    assert_eq!(found.len(), 6);
}

thread_local!(static LEFT: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) });

/// Called by a pass between two steps that change the archive. It ends the pass there when a test asked for it, and nothing of the pass is undone, as after a kill.
pub(super) fn step() {
    match LEFT.get() {
        Some(0) => std::panic::resume_unwind(Box::new("killed")),
        left => LEFT.set(left.map(|n| n - 1)),
    }
}

/// Asked by a pass before each rename in the archive. Any folder of it can be a mount of its own, and here each one is: a rename that leaves its folder ends as it does between two mounts.
pub(super) fn on_one_mount(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.parent() == to.parent() { Ok(()) } else { Err(std::io::Error::from_raw_os_error(18)) }
}

/// A pass that is ended after `steps` steps. False: it had no more of them, and came to its end.
fn killed_after(t: &Tree, steps: usize, now: i64) -> bool {
    LEFT.set(Some(steps));
    let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_with(t, |c| c.now = now))).is_err();
    LEFT.set(None);
    ended
}

thread_local! {
    /// How many of the next removals in the archive fail.
    static STUCK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Asked by a pass before it removes what is half made: it fails as on a disk with an error when a test asked for it.
pub(super) fn can_be_removed() -> std::io::Result<()> {
    match STUCK.get() {
        0 => Ok(()),
        left => {
            STUCK.set(left - 1);
            Err(std::io::Error::from_raw_os_error(5))
        }
    }
}

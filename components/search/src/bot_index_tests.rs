//! Tests of the index of the files of a pinned Bot (`bot_index.rs`): what a build puts in, that a search with the index answers as the plain search does (on trees of random text, with the secrets, the keys,
//! the binary files and the other alphabets that the search has rules for), what a file written after the build does, when a build is wanted, and the one thread that makes it.
//!
//! The folders are made under the temporary directory. The plain search (`bot_find::files_within`) is the model: for every query the two answers must be the same.

use super::*;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Once;

static N: AtomicUsize = AtomicUsize::new(0);

extern "C" {
    fn umask(mask: u32) -> u32;
}

/// The test binary runs with the umask most people have, whatever the shell it was started from.
fn usual_umask() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        unsafe { umask(0o022) };
    });
}

/// A folder to search and a state folder for its index, both under the temporary directory and removed with the value.
struct Tree {
    root: PathBuf,
    state: PathBuf,
    /// The Bot of this folder: one of its own for each tree, because a build of any Bot (and a search of the files of any folder by another test) shares the statics of the module with every other.
    id: String,
}

fn unique_id() -> String {
    format!("{:012x}", 0xabc_0000_0000u64 + N.fetch_add(1, Ordering::Relaxed) as u64)
}

impl Tree {
    fn new() -> Tree {
        usual_umask();
        let base = std::env::temp_dir().join(format!("lico-index-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&base);
        let (root, state) = (base.join("tree"), base.join("state"));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&state).unwrap();
        Tree { root, state, id: unique_id() }
    }

    fn write(&self, rel: &str, bytes: impl AsRef<[u8]>) -> &Tree {
        let at = self.root.join(rel);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, bytes).unwrap();
        self
    }

    fn place(&self) -> Place<'_> {
        self.place_of(&self.id)
    }

    fn place_of<'a>(&'a self, id: &'a str) -> Place<'a> {
        Place { state: &self.state, id, root: &self.root }
    }

    /// The file `rel` given the time `seconds` from now (the past when negative), so that it is a file that was written since the build.
    fn touch(&self, rel: &str, seconds: i64) {
        let file = std::fs::OpenOptions::new().write(true).open(self.root.join(rel)).unwrap();
        let now = SystemTime::now();
        let at = if seconds >= 0 { now + Duration::from_secs(seconds as u64) } else { now - Duration::from_secs(seconds.unsigned_abs()) };
        file.set_modified(at).unwrap();
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        if let Some(base) = self.root.parent() {
            let _ = std::fs::remove_dir_all(base);
        }
    }
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn far() -> Instant {
    Instant::now() + Duration::from_secs(60)
}

fn terms(query: &str) -> Terms {
    Terms::parse(query).unwrap()
}

/// The times of the tests: files are never young (a build is judged an hour after the files were written).
fn tune() -> Tuning {
    Tuning { young_ns: 0, ..Tuning::default() }
}

fn real_now_ns() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos() as i64
}

fn build(tree: &Tree, tune: &Tuning) -> Manifest {
    build_now(tree.place(), tune, real_now_ns() + 3_600_000_000_000, &|| false).unwrap()
}

/// The plain search and the search with the index of the same folder, which must have said the same.
fn same_as_plain(tree: &Tree, query: &str, tune: &Tuning) -> (Files, Note, bool) {
    let terms = terms(query);
    let plain = bot_find::files_within(&tree.root, &terms, 30, far(), Caps::default());
    let (indexed, note, wanted) = search(tree.place(), &terms, 30, far(), Caps::default(), tune, now_ms());
    assert_eq!(indexed.hits, plain.hits, "{query}");
    assert_eq!((indexed.matched, indexed.cut), (plain.matched, plain.cut), "{query}");
    assert!(indexed.searched <= plain.searched, "{query}: the index never makes a search read more");
    (indexed, note, wanted)
}

/// A private key block, put together here (a whole header in a source file is refused by the guard of the commits, and this one is not a key).
fn key_block(kind: &str) -> String {
    format!("{}BEGIN {kind} PRIVATE KEY{}\nMIIEowIBAAKCAQEA0123\n{}END {kind} PRIVATE KEY{}\n", "-----", "-----", "-----", "-----")
}

const STOCK: [&str; 24] = [
    "alpha", "Beta", "GAMMA", "delta", "epsilon", "한글", "검색", "색인", "hidden", "private", "key", "fn", "let", "İstanbul", "straße", "token", "secret", "readme", "main", "ALPHABET", "ta", "x", "Ünï", "<hidden>",
];

/// A text of lines of the stock words in any case, with here and there a value after a word that names a secret, a long line, a line ended by a CR LF.
fn random_text(rng: &mut Rng) -> String {
    let mut text = String::new();
    for _ in 0..rng.below(9) {
        let words: Vec<&str> = (0..1 + rng.below(8)).map(|_| STOCK[rng.below(STOCK.len())]).collect();
        let line = match rng.below(10) {
            0 => format!("password = {}", words[0]),
            1 => format!("{}: {}", ["token", "api_key", "Secret"][rng.below(3)], words.join(" ")),
            2 => words.join(" ").repeat(1 + rng.below(30)),
            _ => words.join(" "),
        };
        text.push_str(&line);
        text.push_str(if rng.below(7) == 0 { "\r\n" } else { "\n" });
    }
    text
}

/// A tree of `n` files: text of every sort, an empty file, a binary file, a file with a NUL after the first 4 KiB, files that hold a private key, and names of secrets that are never read.
fn grow(tree: &Tree, rng: &mut Rng, n: usize) {
    for k in 0..n {
        let dir = ["", "src/", "docs/", "alpha/", "한글/", "a b/"][rng.below(6)];
        let name = format!("{dir}f{k}{}", [".txt", ".md", ".rs", ""][rng.below(4)]);
        let body: Vec<u8> = match rng.below(14) {
            0 => Vec::new(),
            1 => [b"alpha ".as_slice(), &[0, 1, 2], b" beta hidden"].concat(),
            2 => {
                let mut late = random_text(rng).repeat(2).into_bytes();
                late.extend(vec![b' '; 5000]);
                late.extend(b"\nalpha after the first four kibibytes\0 and beta\n");
                late
            }
            3 => format!("alpha beta\n{}token again\n", key_block(["RSA", "EC", "OPENSSH"][rng.below(3)])).into_bytes(),
            _ => random_text(rng).into_bytes(),
        };
        tree.write(&name, body);
    }
    tree.write("config/credentials.txt", "alpha beta hidden\n").write("keys/api_token.md", "alpha beta\n");
}

fn random_query(rng: &mut Rng) -> String {
    let more = ["src", "docs", "f1", "txt", "alp", "ta", "ß", "ünï", "<hid", "zzz", "한", "ALPHA"];
    (0..1 + rng.below(3))
        .map(|_| if rng.below(4) == 0 { more[rng.below(more.len())] } else { STOCK[rng.below(STOCK.len())] })
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn a_search_with_the_index_answers_as_the_plain_search_does_on_trees_of_random_text() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let (mut asked, mut narrowed, mut found) = (0usize, 0usize, 0usize);
    for _ in 0..3 {
        let tree = Tree::new();
        grow(&tree, &mut rng, 45);
        let manifest = build(&tree, &tune());
        assert!(manifest.docs() >= 40 && manifest.left == 0, "{} files in, {} left out", manifest.docs(), manifest.left);
        for _ in 0..150 {
            let query = random_query(&mut rng);
            let (indexed, note, wanted) = same_as_plain(&tree, &query, &tune());
            assert_eq!((note.state, note.uncovered, note.unusable, wanted), ("fresh", 0, 0, false), "{query}");
            assert_eq!(note.covered, manifest.docs());
            asked += 1;
            narrowed += usize::from(note.unread > 0);
            found += usize::from(!indexed.hits.is_empty());
        }
    }
    assert!(found * 3 > asked, "only {found} of {asked} queries found a file: the test says little");
    assert!(narrowed * 2 > asked, "the index spared the reading of files in only {narrowed} of {asked} queries");
}

#[test]
fn what_the_search_hides_the_index_does_not_hold_and_what_it_passes_over_is_not_read_again() {
    let tree = Tree::new();
    tree.write("a.txt", "alpha\npassword = hunter2zz alpha\n")
        .write("b.txt", "beta\n")
        .write("binary.bin", [b'a', b'l', b'p', b'h', b'a', 0, 1, 2])
        .write("key.txt", format!("alpha\n{}", key_block("RSA")))
        .write("secrets.txt", "alpha\n")
        .write("empty.txt", "");
    let manifest = build(&tree, &tune());
    let mut paths: Vec<&str> = manifest.segments.iter().flat_map(|s| s.docs.iter().map(|d| d.rel.as_str())).collect();
    paths.sort_unstable();
    assert_eq!(paths, ["a.txt", "b.txt", "binary.bin", "empty.txt", "key.txt"], "a secret name is never listed, so it is never read for the index");
    let text_of = |name: &str| {
        let seg = manifest.segments.iter().find(|s| s.docs.iter().any(|d| d.rel == name)).unwrap();
        let fm = Fm::from_bytes(&std::fs::read(bot_corpus::dir(&tree.state, &tree.id).unwrap().join(&seg.name)).unwrap()).unwrap();
        (fm.count(b"hunter2zz"), fm.count(b"<hidden>"), fm.count(b"alpha"))
    };
    assert_eq!(text_of("a.txt"), (0, 1, 1), "what follows `password =` is not in the index (the whole value, to the end of the line), its place is; `alpha` is in the first line only");
    for query in ["hunter2zz", "hidden", "alpha", "beta", "alpha beta", "<hidden>"] {
        let (indexed, note, _) = same_as_plain(&tree, query, &tune());
        assert_eq!(note.state, "fresh");
        if query == "alpha" {
            let plain = bot_find::files_within(&tree.root, &terms(query), 30, far(), Caps::default());
            assert_eq!((plain.searched, plain.skipped), (3, 3), "the plain search reads `a.txt`, `b.txt` and `empty.txt`, passes over the binary file and the file with a key, and the listing passed over `secrets.txt` (a secret name)");
            assert_eq!((indexed.searched, indexed.skipped), (1, 1), "with the index only `a.txt` is read: the binary file and the file with a key hold no text in it, and the listing still passes over `secrets.txt`");
        }
    }
}

#[test]
fn a_file_written_after_the_build_a_new_one_and_a_deleted_one_are_found_as_they_are() {
    let tree = Tree::new();
    for k in 0..6 {
        tree.write(&format!("old{k}.txt"), format!("alpha number {k}\n"));
    }
    tree.write("same.txt", "alpha same size\n");
    build(&tree, &tune());
    let (_, note, _) = same_as_plain(&tree, "alpha", &tune());
    assert_eq!((note.state, note.covered, note.uncovered), ("fresh", 7, 0));

    tree.write("old1.txt", "alpha changed and longer now\n"); // a new size
    tree.write("old2.txt", "gamma only\n");
    tree.write("new.txt", "alpha brand new\n");
    tree.write("same.txt", "gamma same size\n"); // the same size, written again: its time of change is later
    tree.touch("same.txt", 5);
    std::fs::remove_file(tree.root.join("old3.txt")).unwrap();
    let (indexed, note, _) = same_as_plain(&tree, "alpha", &tune());
    let mut paths: Vec<&str> = indexed.hits.iter().map(|h| h.path.as_str()).collect();
    paths.sort_unstable();
    assert_eq!(paths, ["new.txt", "old0.txt", "old1.txt", "old4.txt", "old5.txt"]);
    assert_eq!((note.state, note.covered, note.uncovered), ("partial", 3, 4), "old0, old4 and old5 are covered; old1, old2, same and new are not");
    let (gamma, _, _) = same_as_plain(&tree, "gamma", &tune());
    assert_eq!(gamma.matched, 2);
}

#[test]
fn a_file_written_a_moment_ago_is_left_for_the_next_build_and_one_that_changes_while_it_is_read_is_left_out() {
    let tree = Tree::new();
    tree.write("a.txt", "alpha\n").write("b.txt", "alpha\n");
    let young = Tuning { young_ns: 10_000_000_000, ..Tuning::default() };
    let manifest = build_now(tree.place(), &young, real_now_ns(), &|| false).unwrap();
    assert_eq!((manifest.docs(), manifest.left, manifest.segments.len()), (0, 2, 0), "both were written less than ten seconds before");
    let (_, note, wanted) = same_as_plain(&tree, "alpha", &young);
    assert_eq!((note.state, note.covered, note.uncovered, wanted), ("partial", 0, 2, false), "what was left out is not new: no build is asked for again and again");
    let manifest = build_now(tree.place(), &young, real_now_ns() + 60_000_000_000, &|| false).unwrap();
    assert_eq!((manifest.docs(), manifest.left), (2, 0), "a minute later they are old enough");

    tree.write("c.txt", "alpha\n").touch("c.txt", -100);
    tree.touch("a.txt", -50);
    tree.touch("b.txt", -60); // the newest is read first: `a.txt`
    let calls = std::cell::Cell::new(0);
    let changed = || {
        calls.set(calls.get() + 1);
        if calls.get() == 1 {
            std::fs::write(tree.root.join("b.txt"), "alpha, and a good deal more than before\n").unwrap(); // written after it was listed, before it is read
        }
        false
    };
    let manifest = build_now(tree.place(), &tune(), real_now_ns() + 3_600_000_000_000, &changed).unwrap();
    let mut docs: Vec<&str> = manifest.segments.iter().flat_map(|s| s.docs.iter().map(|d| d.rel.as_str())).collect();
    docs.sort_unstable();
    assert_eq!((docs, manifest.left), (vec!["a.txt", "c.txt"], 1), "`b.txt` is not in, and it is counted as left out");
    let (indexed, _, _) = same_as_plain(&tree, "alpha good deal", &tune());
    assert_eq!(indexed.matched, 1, "and the search reads it as it is now");
}

/// The real `git` in the folder of the tree, with no configuration of the person (the tests of the search do the same).
fn run_git(tree: &Tree, args: &[&str]) {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(&tree.root)
        .args(["-c", "user.name=T", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"])
        .args(args)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("git is needed to test the index");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn a_file_behind_a_link_on_the_way_is_never_read_for_the_index_whatever_the_repository_lists() {
    let outside = Tree::new();
    outside.write("inner/x.txt", "alpha beta\n");
    let tree = Tree::new();
    tree.write("real/x.txt", "alpha beta\n").write("keep.txt", "nothing here\n");
    run_git(&tree, &["init", "-q", "-b", "main"]);
    run_git(&tree, &["add", "-f", "--", "real/x.txt", "keep.txt"]);
    run_git(&tree, &["commit", "-q", "-m", "files"]);
    // after the commit the folder `real` is swapped for a link to a folder outside that has a file of the same name: the repository still lists `real/x.txt`, and a plain look at the path finds a file
    std::fs::remove_dir_all(tree.root.join("real")).unwrap();
    std::os::unix::fs::symlink(outside.root.join("inner"), tree.root.join("real")).unwrap();
    let manifest = build(&tree, &tune());
    let docs: Vec<&str> = manifest.segments.iter().flat_map(|s| s.docs.iter().map(|d| d.rel.as_str())).collect();
    assert_eq!((docs, manifest.left), (vec!["keep.txt"], 1), "what is behind the link is not read, so it is not in the index, and it is counted as left out");
    let (indexed, _, _) = same_as_plain(&tree, "alpha beta", &tune());
    assert_eq!(indexed.matched, 0, "and the search does not read it either");
}

#[test]
fn a_name_that_cannot_be_a_line_of_the_manifest_is_read_by_the_search_and_never_indexed() {
    let tree = Tree::new();
    tree.write("two\nlines.txt", "alpha\n").write("plain.txt", "alpha\n");
    let manifest = build(&tree, &tune());
    assert_eq!((manifest.docs(), manifest.left), (1, 1));
    let (indexed, note, _) = same_as_plain(&tree, "alpha", &tune());
    assert_eq!((indexed.matched, note.state, note.uncovered), (2, "partial", 1));
}

#[test]
fn the_corpus_and_the_segments_are_cut_at_their_bounds_and_what_is_left_out_is_read() {
    let tree = Tree::new();
    for k in 0..12 {
        tree.write(&format!("f{k:02}.txt"), format!("alpha {k} {}\n", "filler words ".repeat(5)));
    }
    let segments = Tuning { segment_bytes: 200, ..tune() };
    let manifest = build(&tree, &segments);
    assert!(manifest.segments.len() >= 3, "{} segments", manifest.segments.len());
    assert!(manifest.segments.iter().all(|s| !s.docs.is_empty()));
    let mut names: Vec<&str> = manifest.segments.iter().map(|s| s.name.as_str()).collect();
    names.dedup();
    assert_eq!((names.len(), manifest.docs(), manifest.left), (manifest.segments.len(), 12, 0));
    let (_, note, _) = same_as_plain(&tree, "alpha 7", &segments);
    assert_eq!((note.state, note.covered), ("fresh", 12));

    let bound = Tuning { corpus_bytes: 150, ..tune() };
    let manifest = build(&tree, &bound);
    assert!(manifest.docs() >= 2 && manifest.docs() < 12 && manifest.left == 12 - manifest.docs(), "{} in, {} left", manifest.docs(), manifest.left);
    let (indexed, note, wanted) = same_as_plain(&tree, "alpha", &bound);
    assert_eq!((indexed.matched, note.state, note.uncovered, wanted), (12, "partial", manifest.left, false), "the files over the bound are read, and a build is not asked for them again");

    // the bound is reached by the text of the files already in, each counted with its newline (7 for `alpha` and its newline): the next file is left out, and one byte more of room puts it in
    let two = Tree::new();
    two.write("a.txt", "alpha\n").write("b.txt", "alpha\n");
    two.touch("a.txt", -100);
    two.touch("b.txt", -200); // the newer is read first
    let exact = build(&two, &Tuning { corpus_bytes: 7, ..tune() });
    assert_eq!((exact.docs(), exact.left), (1, 1), "the text of `a.txt` has reached the bound: `b.txt` is left out");
    let room = build(&two, &Tuning { corpus_bytes: 8, ..tune() });
    assert_eq!((room.docs(), room.left), (2, 0), "one byte more and it is in");
}

#[test]
fn a_file_that_cannot_be_opened_is_counted_as_left_out_and_the_others_are_indexed() {
    let tree = Tree::new();
    tree.write("a.txt", "alpha\n").write("closed.txt", "alpha\n");
    std::fs::set_permissions(tree.root.join("closed.txt"), std::fs::Permissions::from_mode(0o000)).unwrap();
    assert!(std::fs::File::open(tree.root.join("closed.txt")).is_err(), "this test needs a user for whom a file of mode 000 is closed");
    let manifest = build(&tree, &tune());
    assert_eq!((manifest.docs(), manifest.left), (1, 1), "the file that could not be opened is left out and counted, as every file that is not put in");
    let (indexed, note, wanted) = same_as_plain(&tree, "alpha", &tune());
    assert_eq!((indexed.matched, note.state, note.uncovered, wanted), (1, "partial", 1, false), "it is not asked for again by every search");
}

#[test]
fn a_file_that_changed_in_its_size_or_in_its_time_alone_after_it_was_listed_is_left_out() {
    let tree = Tree::new();
    for rel in ["same.txt", "bigger.txt", "later.txt"] {
        tree.write(rel, "alpha\n");
        tree.touch(rel, -100);
    }
    let stamp_of = |rel: &str| std::fs::metadata(tree.root.join(rel)).unwrap().modified().unwrap();
    let (kept, moved) = (stamp_of("bigger.txt"), stamp_of("later.txt"));
    let calls = std::cell::Cell::new(0);
    let changed = || {
        calls.set(calls.get() + 1);
        if calls.get() == 1 {
            // after the listing and before any file is read: one file grows and has its time put back, one is written again with the same size and gets another time
            std::fs::write(tree.root.join("bigger.txt"), "alpha, and more\n").unwrap();
            std::fs::OpenOptions::new().write(true).open(tree.root.join("bigger.txt")).unwrap().set_modified(kept).unwrap();
            std::fs::write(tree.root.join("later.txt"), "omega\n").unwrap();
            std::fs::OpenOptions::new().write(true).open(tree.root.join("later.txt")).unwrap().set_modified(moved + Duration::from_secs(5)).unwrap();
        }
        false
    };
    let manifest = build_now(tree.place(), &tune(), real_now_ns() + 3_600_000_000_000, &changed).unwrap();
    let docs: Vec<&str> = manifest.segments.iter().flat_map(|s| s.docs.iter().map(|d| d.rel.as_str())).collect();
    assert_eq!((docs, manifest.left), (vec!["same.txt"], 2), "a change of the size alone and a change of the time alone are each enough to leave a file out");
}

#[test]
fn a_new_build_replaces_the_manifest_at_once_and_sweeps_the_segments_before_it_at_the_next_start() {
    let tree = Tree::new();
    tree.write("a.txt", "alpha\n");
    let dir = bot_corpus::dir(&tree.state, &tree.id).unwrap();
    let listing = || {
        let mut names: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort_unstable();
        names
    };
    let hour = 3_600_000_000_000i64;
    let first = build_now(tree.place(), &tune(), real_now_ns() + hour, &|| false).unwrap();
    tree.write("b.txt", "alpha\n");
    let second = build_now(tree.place(), &tune(), real_now_ns() + 2 * hour, &|| false).unwrap();
    assert_ne!(first.segments[0].name, second.segments[0].name);
    assert_eq!(bot_corpus::load(&tree.state, &tree.id, &tree.root.to_string_lossy()), Some(second.clone()), "the manifest is the new one");
    let mut both = vec!["manifest".to_string(), first.segments[0].name.clone(), second.segments[0].name.clone()];
    both.sort_unstable();
    assert_eq!(listing(), both, "the segment of the manifest before is still there, for a search that is using it");
    let third = build_now(tree.place(), &tune(), real_now_ns() + 3 * hour, &|| false).unwrap();
    let mut now = vec!["manifest".to_string(), second.segments[0].name.clone(), third.segments[0].name.clone()];
    now.sort_unstable();
    assert_eq!(listing(), now, "at the start of a build the segments that the manifest then named are kept and the ones before them go");
    assert!(!dir.join(&first.segments[0].name).exists());
}

#[test]
fn a_build_that_is_cancelled_writes_no_manifest_and_leaves_the_one_before_as_it_was() {
    let tree = Tree::new();
    for k in 0..5 {
        tree.write(&format!("f{k}.txt"), "alpha\n");
    }
    let before = build(&tree, &tune());
    tree.write("g.txt", "alpha\n");
    let calls = std::cell::Cell::new(0);
    let stop_at = |n: usize| {
        let calls = &calls;
        move || {
            calls.set(calls.get() + 1);
            calls.get() >= n
        }
    };
    assert_eq!(build_now(tree.place(), &tune(), real_now_ns() + 3_600_000_000_000, &stop_at(3)).unwrap_err(), "cancelled");
    calls.set(0);
    assert_eq!(build_now(tree.place(), &tune(), real_now_ns() + 3_600_000_000_000, &stop_at(7)).unwrap_err(), "cancelled", "asked once more before the manifest is written");
    assert_eq!(bot_corpus::load(&tree.state, &tree.id, &tree.root.to_string_lossy()), Some(before), "what a search sees did not change");
    let (indexed, note, _) = same_as_plain(&tree, "alpha", &tune());
    assert_eq!((indexed.matched, note.state, note.uncovered), (6, "partial", 1));
}

#[test]
fn a_segment_that_cannot_be_used_is_read_around_and_a_new_build_is_asked_for() {
    let tree = Tree::new();
    for k in 0..4 {
        tree.write(&format!("f{k}.txt"), format!("alpha {k}\n"));
    }
    let manifest = build(&tree, &tune());
    let dir = bot_corpus::dir(&tree.state, &tree.id).unwrap();
    let path = dir.join(&manifest.segments[0].name);
    let mut bytes = std::fs::read(&path).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0xff;
    std::fs::write(&path, bytes).unwrap();
    let (indexed, note, wanted) = same_as_plain(&tree, "alpha", &tune());
    assert_eq!((indexed.matched, note.unusable, note.unread, wanted), (4, 1, 0, true));
    std::fs::remove_file(&path).unwrap();
    let (indexed, note, wanted) = same_as_plain(&tree, "zzz", &tune());
    assert_eq!((indexed.matched, note.unusable, wanted), (0, 1, true), "a missing segment is the same");
}

#[test]
fn an_index_made_for_another_folder_or_no_index_at_all_is_not_used_and_a_build_is_asked_for() {
    let tree = Tree::new();
    tree.write("a.txt", "alpha\n");
    let (indexed, note, wanted) = same_as_plain(&tree, "alpha", &tune());
    assert_eq!((indexed.matched, note.state, note.covered, note.uncovered, wanted), (1, "none", 0, 1, true));
    build(&tree, &tune());
    let elsewhere = Tree::new();
    elsewhere.write("a.txt", "alpha\n");
    let place = Place { state: &tree.state, id: &tree.id, root: &elsewhere.root };
    let (found, note, wanted) = search(place, &terms("alpha"), 30, far(), Caps::default(), &tune(), now_ms());
    assert_eq!((found.matched, note.state, wanted), (1, "none", true), "the index of a Bot is for its own folder");
    let empty = Tree::new();
    let (found, note, wanted) = search(empty.place(), &terms("alpha"), 30, far(), Caps::default(), &tune(), now_ms());
    assert_eq!((found.matched, note.state, wanted), (0, "none", false), "a folder with no file has nothing to index");
}

#[test]
fn the_files_of_the_index_are_private_to_the_owner() {
    let tree = Tree::new();
    tree.write("a.txt", "alpha\n");
    let manifest = build(&tree, &tune());
    let dir = bot_corpus::dir(&tree.state, &tree.id).unwrap();
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&dir), mode(&dir.join("manifest")), mode(&dir.join(&manifest.segments[0].name))), (0o700, 0o600, 0o600));
}

#[test]
fn a_build_is_wanted_when_there_is_none_when_enough_is_new_when_it_is_old_or_when_a_segment_is_lost() {
    let tune = Tuning { min_new: 32, age_secs: 3_600, ..Tuning::default() };
    let manifest = |docs: usize, left: usize, built: u64| Manifest {
        root: "/r".to_string(),
        built,
        left,
        segments: vec![Segment { name: "s1k0.fm".to_string(), bytes: 8, sum: 1, docs: (0..docs).map(|k| Doc { rel: format!("f{k}"), size: 1, mtime_ns: 1 }).collect() }],
    };
    let ask = |m: &Manifest, total: usize, uncovered: usize, unusable: usize, now: u64| wants_build(Some(m), total, uncovered, unusable, now, &tune);
    assert!(!wants_build(None, 0, 0, 0, 1_000, &tune), "nothing to index");
    assert!(wants_build(None, 1, 1, 0, 1_000, &tune), "no index");
    let m = manifest(100, 5, 1_000);
    assert!(!ask(&m, 105, 5, 0, 1_000), "only what was left out is uncovered");
    assert!(!ask(&m, 105, 3, 0, 1_000), "a file that was left out and is gone is no new file");
    assert!(!ask(&m, 136, 36, 0, 1_000), "31 new files");
    assert!(ask(&m, 137, 37, 0, 1_000), "32 new files");
    let big = manifest(1_000, 0, 1_000);
    assert!(!ask(&big, 1_049, 49, 0, 1_000), "a twentieth of 1,000 is 50");
    assert!(ask(&big, 1_050, 50, 0, 1_000));
    assert!(!ask(&m, 101, 1, 0, 1_000 + 3_599), "one new file, the index is young");
    assert!(!ask(&m, 100, 0, 0, 1_000 + 7_200), "an old index with nothing new is as good as it was");
    assert!(ask(&manifest(100, 0, 1_000), 101, 1, 0, 1_000 + 3_600), "one new file and an hour");
    assert!(!ask(&manifest(100, 0, 5_000), 101, 1, 0, 1_000), "a clock that went back makes no index old");
    assert!(ask(&m, 100, 0, 1, 1_000), "a segment that cannot be used");
}

#[test]
fn the_environment_can_make_the_times_shorter_and_never_longer() {
    let env = |pairs: &'static [(&'static str, &'static str)]| Tuning::from_env(|name| pairs.iter().find(|(k, _)| *k == name).map(|(_, v)| v.to_string()));
    let base = Tuning::default();
    assert_eq!(env(&[]), base);
    assert_eq!((base.spacing_ms, base.min_new, base.age_secs, base.young_ns), (300_000, 32, 3_600, 2_000_000_000));
    let short = env(&[("LICO_BOT_INDEX_SPACING_MS", "0"), ("LICO_BOT_INDEX_MIN_NEW", "1"), ("LICO_BOT_INDEX_AGE_SECS", "10"), ("LICO_BOT_INDEX_YOUNG_MS", "500")]);
    assert_eq!((short.spacing_ms, short.min_new, short.age_secs, short.young_ns), (0, 1, 10, 500_000_000));
    assert_eq!(env(&[("LICO_BOT_INDEX_SPACING_MS", "300000"), ("LICO_BOT_INDEX_YOUNG_MS", "2000")]), base, "the default itself is allowed");
    let longer = env(&[("LICO_BOT_INDEX_SPACING_MS", "300001"), ("LICO_BOT_INDEX_MIN_NEW", "33"), ("LICO_BOT_INDEX_AGE_SECS", "3601"), ("LICO_BOT_INDEX_YOUNG_MS", "2001")]);
    assert_eq!(longer, base, "longer than the default is not used");
    assert_eq!(env(&[("LICO_BOT_INDEX_MIN_NEW", "0"), ("LICO_BOT_INDEX_SPACING_MS", "-1"), ("LICO_BOT_INDEX_AGE_SECS", "soon")]), base, "no file at all to start one, and what is no number");
}

#[test]
fn the_state_of_the_index_in_words() {
    assert_eq!(state_of(false, 5, false), "none");
    assert_eq!(state_of(true, 0, false), "fresh");
    assert_eq!(state_of(true, 3, false), "partial");
    assert_eq!(state_of(true, 0, true), "building");
    assert_eq!(state_of(false, 5, true), "building");
}

/// The tests that start the real thread take this lock: one build at a time in the whole host is a rule of the module, and two of the tests would otherwise refuse each other.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// `start`, tried again while a build of another test runs (one build at a time is a rule of the whole process, and the tests of other modules search folders too).
fn start_when_free(at: Place, tune: &Tuning, now_ms: u64) -> bool {
    let end = Instant::now() + Duration::from_secs(30);
    while !start(at, tune, now_ms) {
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    true
}

fn finished(id: &str) {
    let end = Instant::now() + Duration::from_secs(30);
    while building(id) {
        assert!(Instant::now() < end, "the build did not end");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The nice value of the calling thread, as the kernel says it in the table of the thread (the 19th field, counted after the name in brackets, which may hold spaces).
fn nice_of_this_thread() -> i32 {
    let stat = std::fs::read_to_string("/proc/thread-self/stat").unwrap();
    let after = &stat[stat.rfind(')').unwrap() + 2..];
    after.split(' ').nth(16).unwrap().parse().unwrap()
}

#[test]
fn the_build_asks_for_the_least_share_of_the_processor() {
    // a thread of its own: a nice value can be raised and not lowered again, and the thread that runs a test may be reused
    let (before, after) = std::thread::spawn(|| {
        let before = nice_of_this_thread();
        lower_priority();
        (before, nice_of_this_thread())
    })
    .join()
    .unwrap();
    assert!(before <= 19, "{before}");
    assert_eq!(after, 19, "the least share a thread can ask for");
}

#[test]
fn a_build_runs_on_a_thread_of_its_own_one_at_a_time_and_not_twice_within_the_spacing() {
    let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let tree = Tree::new();
    for k in 0..4 {
        tree.write(&format!("f{k}.txt"), "alpha\n");
    }
    let (id, other) = (unique_id(), unique_id());
    let tune = Tuning { young_ns: 0, spacing_ms: 60_000, ..Tuning::default() };
    assert!(start_when_free(tree.place_of(&id), &tune, 10_000), "the first start");
    assert!(!start(tree.place_of(&id), &tune, 10_000 + 59_999), "not again within the spacing, whether or not it still runs");
    finished(&id);
    assert!(!start(tree.place_of(&id), &tune, 10_000 + 59_999), "the build has ended and the spacing still holds: the time of the start is kept");
    let manifest = bot_corpus::load(&tree.state, &id, &tree.root.to_string_lossy()).expect("the build ended with a manifest");
    assert_eq!(manifest.docs(), 4);
    assert_eq!(locked(&LAST_FAILED).get(id.as_str()), None);
    locked(&RUNNING).insert("someone-else".to_string()); // a build of another Bot is running
    assert!(!start(tree.place_of(&other), &tune, 10_000), "one build at a time in the whole host");
    locked(&RUNNING).remove("someone-else");
    assert!(start_when_free(tree.place_of(&id), &tune, 10_000 + 60_000), "after the spacing");
    finished(&id);
    assert!(start_when_free(tree.place_of(&other), &tune, 10_000 + 60_000), "another Bot has its own spacing");
    finished(&other);
}

#[test]
fn a_build_that_fails_says_why_and_a_bot_that_is_let_go_loses_its_index_and_stops_a_build_that_runs() {
    let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let tree = Tree::new();
    tree.write("a.txt", "alpha\n");
    let id = unique_id();
    let blocked = tree.state.join("bot_index");
    std::fs::write(&blocked, "in the way").unwrap(); // the folder of the indexes cannot be made
    let tune = Tuning { young_ns: 0, ..Tuning::default() };
    assert!(start_when_free(tree.place_of(&id), &tune, 1));
    finished(&id);
    assert_eq!(locked(&LAST_FAILED).get(id.as_str()).copied(), Some("settings_failed"));
    let (_, note, _) = search(tree.place_of(&id), &terms("alpha"), 30, far(), Caps::default(), &tune, 2);
    assert_eq!((note.state, note.failed), ("none", Some("settings_failed")));
    std::fs::remove_file(&blocked).unwrap();
    assert!(start_when_free(tree.place_of(&id), &tune, 1 + 300_000), "the folder is free again and the spacing is over");
    finished(&id);
    assert_eq!(locked(&LAST_FAILED).get(id.as_str()), None, "a build that ends well takes back the reason of the one before");
    let (_, note, _) = search(tree.place_of(&id), &terms("alpha"), 30, far(), Caps::default(), &tune, 3);
    assert_eq!((note.state, note.failed), ("fresh", None));

    let id = unique_id();
    for k in 0..300 {
        tree.write(&format!("many/f{k}.txt"), format!("alpha {k}\n"));
    }
    assert!(start_when_free(tree.place_of(&id), &tune, 1));
    forget(&tree.state, &id); // at once: before, during or after the build
    finished(&id);
    assert!(!bot_corpus::dir(&tree.state, &id).unwrap().exists(), "nothing of it is left");
    assert_eq!(locked(&LAST_FAILED).get(id.as_str()), None);
    assert_eq!(locked(&LAST_START).get(id.as_str()), None);
    forget(&tree.state, &id); // twice is no error

    // the reason of a failure and the time of a start are the Bot's own: letting it go takes them
    let gone = unique_id();
    locked(&LAST_FAILED).insert(gone.clone(), "settings_failed");
    locked(&LAST_START).insert(gone.clone(), 5);
    forget(&tree.state, &gone);
    assert_eq!((locked(&LAST_FAILED).get(gone.as_str()).copied(), locked(&LAST_START).get(gone.as_str()).copied()), (None, None));
}

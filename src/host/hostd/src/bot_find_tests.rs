//! Tests of the search of a pinned Bot (`bot_find.rs`): the words, the reading rules, the files of a repository and of a plain folder, the commits, and the bounds of the process that is run.
//!
//! The folders are made under the temporary directory and the repositories are made by the real `git` (the search runs the real one). Nothing here names a folder of the owner.

use super::*;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;

static N: AtomicUsize = AtomicUsize::new(0);

/// A folder of its own under the temporary directory, removed with the value.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Dir {
        let dir = std::env::temp_dir().join(format!("lico-find-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }

    /// A folder with no repository around it (the tests of the plain walk need that).
    fn plain() -> Dir {
        let dir = Dir::new();
        let around = Command::new("git").arg("-C").arg(&dir.0).args(["rev-parse", "--git-dir"]).env_clear().env("PATH", path_var()).output().unwrap();
        assert!(!around.status.success(), "the temporary directory is inside a repository: the tests of a folder with no repository cannot run here");
        dir
    }

    fn repo() -> Dir {
        let dir = Dir::new();
        dir.git(&["init", "-q", "-b", "main"]);
        dir
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn write(&self, rel: &str, text: &str) -> &Dir {
        let at = self.0.join(rel);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
        self
    }

    fn git(&self, args: &[&str]) -> String {
        self.git_at(args, None)
    }

    /// The real `git` in this folder, with no configuration of the person and a date for what it makes; the standard output, which has to be a success.
    fn git_at(&self, args: &[&str], date: Option<i64>) -> String {
        let mut cmd = Command::new("git");
        cmd.arg("-C").arg(&self.0).args(["-c", "user.name=T", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"]).args(args);
        cmd.env_clear().env("PATH", path_var()).env("GIT_CONFIG_NOSYSTEM", "1");
        if let Some(seconds) = date {
            let stamp = format!("@{seconds} +0000");
            cmd.env("GIT_AUTHOR_DATE", &stamp).env("GIT_COMMITTER_DATE", &stamp);
        }
        let out = cmd.output().expect("git is needed to test the search");
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// Track `paths` (hidden folders too) and commit them.
    fn commit(&self, paths: &[&str], message: &str, date: i64) {
        let mut add = vec!["add", "-f", "--"];
        add.extend(paths);
        self.git(&add);
        self.git_at(&["commit", "-q", "-m", message], Some(date));
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn path_var() -> std::ffi::OsString {
    std::env::var_os("PATH").unwrap_or_default()
}

fn terms(query: &str) -> Terms {
    Terms::parse(query).unwrap()
}

fn later() -> Instant {
    Instant::now() + Duration::from_secs(60)
}

fn sorted_paths(found: &Files) -> Vec<&str> {
    let mut paths: Vec<&str> = found.hits.iter().map(|h| h.path.as_str()).collect();
    paths.sort_unstable();
    paths
}

/// The file `rel` of `dir` made `seconds` old.
fn age(dir: &Dir, rel: &str, seconds: u64) {
    let file = std::fs::OpenOptions::new().write(true).open(dir.path().join(rel)).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(seconds)).unwrap();
}

/// A call that must end soon: a call that waits for ever is a failure of the test, not a hang of the suite.
fn within<T: Send + 'static>(seconds: u64, work: impl FnOnce() -> T + Send + 'static) -> T {
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(work());
    });
    receive.recv_timeout(Duration::from_secs(seconds)).expect("the call did not end in time")
}

#[test]
fn a_query_is_one_to_eight_distinct_words_in_lower_case_and_nothing_else() {
    assert_eq!(Terms::parse("  Alpha\tbeta\nALPHA  ").unwrap().words(), ["alpha", "beta"]);
    assert_eq!(Terms::parse("한글 Éa").unwrap().words(), ["한글", "éa"]);
    assert_eq!(Terms::parse("a a a a a a a a a").unwrap().words(), ["a"], "nine words that are one word are one word");
    assert_eq!(Terms::parse("a b c d e f g h").unwrap().words().len(), 8);
    assert!(Terms::parse(&"x".repeat(64)).is_ok());
    let too_long_in_all = ["a", "b", "c", "d"].map(|c| c.repeat(60)).join(" "); // four words of 60, 243 characters
    let bad = ["".to_string(), "   \n".to_string(), "a b c d e f g h i".to_string(), "x".repeat(65), too_long_in_all, "bell\u{7}".to_string(), "esc\u{1b}[0m".to_string()];
    for query in bad {
        assert_eq!(Terms::parse(&query), Err("bad_request"), "{query:?}");
    }
}

#[test]
fn folding_keeps_one_character_for_one_so_the_place_of_a_word_is_the_place_in_the_real_text() {
    assert!(matches!(fold("abc 123"), Cow::Borrowed(_)), "text that has no capital is not copied");
    assert_eq!(fold("AbC"), "abc");
    let real = "İstanbul ẞ ÉCOLE 한글"; // the first capital has a lower case of two characters
    let folded = fold(real);
    assert_eq!(folded.chars().count(), real.chars().count());
    assert!(folded.starts_with('i') && folded.contains("école") && folded.contains("한글"), "{folded}");
}

#[test]
fn a_text_holds_the_words_by_a_mask_and_all_means_every_word() {
    let t = terms("alpha beta gamma");
    assert_eq!(t.all(), 0b111);
    assert_eq!(t.mask("beta and alpha"), 0b011);
    assert_eq!(t.mask("nothing"), 0);
    assert!(t.in_all("GAMMA Beta alpha") && !t.in_all("alpha beta"));
    assert_eq!(terms("a b c d e f g h").all(), 0xff);
    assert_eq!(terms("a").all(), 1);
}

#[test]
fn a_line_is_shown_on_one_line_with_no_control_character_and_a_cut_is_marked() {
    assert_eq!(clean("a\n\tb \u{1b}[31m  c", 100), "a b [31m c");
    assert_eq!(clean("abcdef", 3), "abc...");
    assert_eq!(clean("abc", 3), "abc");
    assert_eq!(clean("가나다라마", 3), "가나다...");
    assert_eq!(clean("", 5), "");
}

#[test]
fn a_snippet_is_cut_around_the_first_word_in_the_real_case_and_keeps_its_place_after_a_longer_character() {
    let one = terms("needle");
    let text = format!("{} NEEDLE here {}", "x".repeat(50), "y".repeat(300));
    let found = snippet(&text, &one, 60);
    assert!(found.starts_with("...") && found.contains("NEEDLE here") && found.chars().count() <= 60 + 6, "{found}");
    assert!(snippet("needle at the start", &one, 60).starts_with("needle"));
    let wide = format!("{} needle", "İ".repeat(40)); // each of these is two bytes and folds to one byte
    assert!(snippet(&wide, &one, 20).contains("needle"), "{}", snippet(&wide, &one, 20));
    assert_eq!(snippet("no word here", &terms("zzz"), 60), "no word here");
}

#[test]
fn a_name_is_a_secret_by_its_words_and_an_ordinary_name_is_not() {
    let secrets = [
        ".env", ".env.local", ".netrc", "credentials.json", "api_token.txt", "my-secret-notes.md", "id_rsa", "id_ed25519.pub", "server.PEM", "cert.p12", "state.sqlite", "data.db-wal", "Passwords.txt",
        "apikey.txt", "authorized_keys", "known_hosts", "login.kdbx", "store.jks", "token.rs",
    ];
    for name in secrets {
        assert!(secret_name(name), "{name}");
    }
    for name in ["tokenizer.rs", "secretary.md", "keyboard.rs", "environment.md", "README.md", "Cargo.toml", "id_card.txt", "monkey.txt", "notes.dbx", "passage.txt", "keystore.rs", "main.rs"] {
        assert!(!secret_name(name), "{name}");
    }
}

#[test]
fn the_value_after_a_word_that_names_a_secret_is_hidden_and_cannot_be_asked_for() {
    assert_eq!(redact("API_TOKEN=abc123"), "API_TOKEN= <hidden>");
    assert_eq!(redact("  \"password\": \"hunter2\","), "  \"password\": <hidden>");
    assert_eq!(redact("db_passwd = 'x y z'"), "db_passwd = <hidden>");
    assert_eq!(redact("secret_key: value # comment"), "secret_key: <hidden>");
    assert_eq!(redact("let token = parse(x);"), "let token = <hidden>");
    assert_eq!(redact("a\npassword=1\nb\n"), "a\npassword= <hidden>\nb\n", "only the line that has a place for a value is changed");
    for plain in ["fn token(&self) -> u32 {", "tokens.len() > 0", "the secret of the Bot", "nothing here", ""] {
        assert!(matches!(redact(plain), Cow::Borrowed(_)), "{plain}");
    }
    // a word of the value finds nothing; the name of the key finds the line, without the value
    assert!(matches!(look("conf.toml", "password = hunter2\n", &terms("hunter2")), Looked::Miss));
    let Looked::Hit(hit) = look("conf.toml", "password = hunter2\n", &terms("password")) else { panic!("the key is found") };
    assert_eq!(hit.lines[0].text, "password = <hidden>");
    assert_eq!(snippet("the password = hunter2 is here", &terms("hunter2"), 60), "the password = <hidden>", "a snippet of a saying hides it too");
}

#[test]
fn a_private_key_is_told_by_its_first_line() {
    // the headers are put together here, so that no file of the repository holds a whole one
    let begin = |kind: &str| format!("{}BEGIN {kind}{}", "-----", "-----");
    for line in [begin("RSA PRIVATE KEY"), begin("OPENSSH PRIVATE KEY"), begin("PRIVATE KEY"), begin("ENCRYPTED PRIVATE KEY"), begin("PGP PRIVATE KEY BLOCK"), format!("  {}  ", begin("EC PRIVATE KEY"))] {
        assert!(key_line(&line), "{line}");
    }
    for line in ["-----BEGIN CERTIFICATE-----", "-----BEGIN PUBLIC KEY-----", "-----BEGIN PGP PUBLIC KEY BLOCK-----", "a private key is a secret", "BEGIN"] {
        assert!(!key_line(line), "{line}");
    }
}

#[test]
fn a_private_key_block_inside_a_text_is_one_line_and_the_lines_around_it_stay() {
    let (begin, end) = (|kind: &str| format!("{}BEGIN {kind}{}", "-----", "-----"), |kind: &str| format!("{}END {kind}{}", "-----", "-----"));
    let text = format!("before\n{}\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASC\nabcdef\n{}\nafter\n", begin("RSA PRIVATE KEY"), end("RSA PRIVATE KEY"));
    assert_eq!(redact(&text), "before\n<private key hidden>\nafter\n", "the block is one line and the lines around it stay");
    assert!(!snippet(&text, &terms("miie"), 80).contains("MIIE"), "a word of the key cannot be shown, so it cannot be asked for");
    // a block that never ends is hidden for at most KEY_LINES lines, then the text goes on
    let open = format!("a\n{}\n{}b\n", begin("OPENSSH PRIVATE KEY"), "x\n".repeat(KEY_LINES + 5));
    assert_eq!(redact(&open), format!("a\n<private key hidden>\n{}b\n", "x\n".repeat(5)));
    // words about a key are not a key
    assert!(matches!(redact("a private key is kept in a safe place"), Cow::Borrowed(_)));
}

#[test]
fn only_a_plain_text_file_is_read_whole_and_never_a_link_a_pipe_a_long_file_or_a_binary_one() {
    let outside = Dir::new();
    outside.write("words.txt", "alpha beta\n");
    let dir = Dir::new();
    dir.write("ok.txt", "hello\n").write("exact.txt", &"a".repeat(1 << 20)).write("long.txt", &"a".repeat((1 << 20) + 1)).write("binary.txt", "ab\0cd").write("late.txt", &format!("{}\0tail", "a".repeat(4096)));
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    symlink(outside.path().join("words.txt"), dir.path().join("link.txt")).unwrap();
    // a file far over the bound is refused before anything is made for it: a sparse file of a terabyte (a core dump or a disk image may be one) must not ask the host for a terabyte of memory
    std::fs::File::create(dir.path().join("huge.bin")).unwrap().set_len(1 << 40).unwrap();
    assert!(Command::new("mkfifo").arg(dir.path().join("pipe")).status().unwrap().success());
    let root = dir.path().to_path_buf();
    let read = |rel: &'static str| {
        let root = root.clone();
        within(5, move || read_text(&root, rel)) // a pipe that is waited for would end this test here
    };
    assert_eq!(read("ok.txt").as_deref(), Some(&b"hello\n"[..]));
    assert_eq!(read("exact.txt").map(|b| b.len()), Some(1 << 20), "the longest file that is read");
    assert_eq!(read("late.txt").map(|b| b.len()), Some(4096 + 5), "only the first 4 KiB tell whether it is text");
    for refused in ["long.txt", "huge.bin", "binary.txt", "link.txt", "sub", "pipe", "missing.txt"] {
        assert_eq!(read(refused), None, "{refused}");
    }
}

#[test]
fn a_file_is_read_with_the_size_and_the_time_it_had_when_it_was_opened_in_nanoseconds_as_the_listing_says_them() {
    let dir = Dir::plain();
    dir.write("ok.txt", "hello\n").write("binary.bin", "ab\0cd").write("late.txt", &format!("{}\0tail", "a".repeat(4096))).write("other.txt", "x\n");
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    let stamped = SystemTime::UNIX_EPOCH + Duration::new(1_700_000_000, 123_456_789);
    for rel in ["ok.txt", "binary.bin", "late.txt"] {
        std::fs::OpenOptions::new().write(true).open(dir.path().join(rel)).unwrap().set_modified(stamped).unwrap();
    }
    let at = |size: u64| Stamp { size, mtime_ns: 1_700_000_000_123_456_789 };
    assert!(matches!(read_file(dir.path(), "ok.txt"), Fetched::Text(bytes, stamp) if bytes == b"hello\n" && stamp == at(6)));
    assert!(matches!(read_file(dir.path(), "binary.bin"), Fetched::Binary(stamp) if stamp == at(5)), "a NUL in the first 4 KiB: no text, and the stamp says what it was");
    assert!(matches!(read_file(dir.path(), "late.txt"), Fetched::Text(bytes, stamp) if bytes.len() == 4096 + 5 && stamp == at(4096 + 5)), "a NUL after the first 4 KiB: text");
    for refused in ["sub", "missing.txt", "sub/none.txt"] {
        assert!(matches!(read_file(dir.path(), refused), Fetched::Failed), "{refused}");
    }
    // a file that gives more bytes than its size said (a file of the process table says 0 and gives text) is one that was written to while it was read: it is not taken
    assert!(matches!(read_file(std::path::Path::new("/proc/self"), "status"), Fetched::Failed), "what was read is not what the open file said it had");
    // what the listing says of a file is what the open file says of it: a build that finds them different knows the file was written in between
    let listing = candidates(dir.path(), later(), Caps::default());
    for rel in ["ok.txt", "binary.bin", "late.txt", "other.txt"] {
        let listed = listing.candidates.iter().find(|c| c.rel == rel).unwrap_or_else(|| panic!("{rel} is listed"));
        let (Fetched::Text(_, stamp) | Fetched::Binary(stamp)) = read_file(dir.path(), rel) else { panic!("{rel} is read") };
        assert_eq!((listed.size, listed.mtime_ns), (stamp.size, stamp.mtime_ns), "{rel}");
    }
    let order: Vec<&str> = listing.candidates.iter().map(|c| c.rel.as_str()).collect();
    assert_eq!(order, ["other.txt", "binary.bin", "late.txt", "ok.txt"], "newest first, the three that were stamped in 2023 after it, by name");
}

#[test]
fn the_text_of_the_corpus_is_each_line_as_the_search_sees_it_and_none_for_a_file_with_a_key() {
    assert_eq!(corpus_text("Alpha BETA\nline two\r\nlast").as_deref(), Some("alpha beta\nline two\nlast\n"), "folded, a line each, the CR LF ended and the last line ended too");
    assert_eq!(corpus_text("").as_deref(), Some(""));
    assert_eq!(corpus_text("\n\n").as_deref(), Some("\n\n"));
    assert_eq!(corpus_text("password = hunter2zz\nTOKEN: abc\nplain\n").as_deref(), Some("password = <hidden>\ntoken: <hidden>\nplain\n"), "a word of a value is not there to be found, its place is");
    assert_eq!(corpus_text("ab\0cd\nef").as_deref(), Some("ab\ncd\nef\n"), "a NUL cuts a match as it cuts it in the search");
    let real = "Ünï straße İstanbul 한글 ÉCOLE";
    assert_eq!(corpus_text(real), Some(format!("{}\n", fold(real))));
    let begin = format!("{}BEGIN RSA PRIVATE KEY{}", "-----", "-----");
    assert_eq!(corpus_text(&format!("alpha\n{begin}\nMIIE\n")), None, "the search passes a file with a key over, whatever is asked: no text of it is kept");
    assert_eq!(corpus_text(&format!("a key is named here: {begin} and more")), None, "the rule of the search: a header anywhere in a line makes it the first line of a key");
    assert!(corpus_text("a private key is kept in a safe place\n-----BEGIN CERTIFICATE-----\n").is_some(), "words about a key, and a certificate, are not a key");
}

#[test]
fn a_word_is_in_the_text_of_the_corpus_exactly_when_the_search_finds_it_in_a_line_of_the_file() {
    let sample = "Alpha beta\r\nlet Token = abc def;\npassword: hunter2zz Alpha\n  \"api_key\": \"x y\",\n한글 검색 ÉCOLE İstanbul straße\nab\0cd tab\there\r\nlast line without an end";
    let corpus = corpus_text(sample).expect("no key in it");
    let chars: Vec<char> = fold(sample).chars().collect();
    let mut asked = std::collections::BTreeSet::new();
    for start in 0..chars.len() {
        for len in 1..=5.min(chars.len() - start) {
            let word: String = chars[start..start + len].iter().collect();
            if word.chars().all(|c| !c.is_whitespace() && !c.is_control()) {
                asked.insert(word);
            }
        }
    }
    asked.extend(["zzz", "nothing", "<hidden>", "hidden", "hunter2zz", "api_key", "ab", "cd", "abcd"].map(String::from));
    let (mut found, mut missed) = (0usize, 0usize);
    for word in &asked {
        let terms = Terms::parse(word).unwrap();
        let by_search = matches!(look("", sample, &terms), Looked::Hit(_));
        assert_eq!(corpus.contains(word.as_str()), by_search, "{word:?}");
        if by_search {
            found += 1;
        } else {
            missed += 1;
        }
    }
    assert!(found > 100 && missed >= 8, "{found} found and {missed} not found: the test says little");
}

#[test]
fn a_repository_gives_its_tracked_files_and_the_untracked_ones_that_it_does_not_ignore() {
    let repo = Dir::repo();
    repo.write("src/a.rs", "alpha beta\n").write(".hidden/t.txt", "alpha beta\n").write(".gitignore", "ignored.log\n").write(".env", "alpha beta\n");
    repo.commit(&["src/a.rs", ".hidden/t.txt", ".gitignore", ".env"], "first", 900_000_100);
    repo.write("notes.txt", "alpha beta\n").write("ignored.log", "alpha beta\n").write(".hidden/x.txt", "alpha beta\n").write("deep/dir/new.md", "alpha beta\n");
    let found = files(repo.path(), &terms("alpha beta"), 30, later());
    assert_eq!(sorted_paths(&found), [".hidden/t.txt", "deep/dir/new.md", "notes.txt", "src/a.rs"], "tracked, and untracked but not ignored, and not an untracked hidden one, and not a secret");
    assert_eq!((found.matched, found.cut), (4, None));
}

#[test]
fn a_folder_that_is_part_of_a_repository_gets_its_own_files_and_the_commits_that_touched_it() {
    let repo = Dir::repo();
    repo.write("inside/a.txt", "1\n").write("outside/b.txt", "1\n");
    repo.commit(&["inside/a.txt"], "pin inside", 900_000_100);
    repo.commit(&["outside/b.txt"], "pin outside", 900_000_200);
    assert_eq!(commits(repo.path(), &terms("pin"), 10).unwrap().len(), 2, "the top of the repository has every commit");
    let part = repo.path().join("inside");
    let subjects: Vec<String> = commits(&part, &terms("pin"), 10).unwrap().into_iter().map(|c| c.subject).collect();
    assert_eq!(subjects, ["pin inside"], "a part of the repository has the commits that touched it");
    assert_eq!(sorted_paths(&files(&part, &terms("1"), 10, later())), ["a.txt"], "and its own files, from its own place");
}

#[test]
fn a_folder_that_is_no_repository_is_walked_and_the_walk_skips_hidden_built_and_linked_things() {
    let outside = Dir::new();
    outside.write("elsewhere/words.txt", "alpha beta\n");
    let dir = Dir::plain();
    let twelve = (1..=12).map(|n| format!("d{n}")).collect::<Vec<_>>().join("/");
    let thirteen = format!("{twelve}/d13");
    dir.write("a/b/c.txt", "alpha beta\n").write(&format!("{twelve}/deep12.txt"), "alpha beta\n").write(&format!("{thirteen}/deep13.txt"), "alpha beta\n");
    for skipped in ["target/x.txt", "node_modules/y.txt", ".cache/z.txt", ".dot.txt", "venv/v.txt", "__pycache__/p.txt", "site-packages/s.txt"] {
        dir.write(skipped, "alpha beta\n");
    }
    symlink(outside.path().join("elsewhere"), dir.path().join("linkdir")).unwrap();
    symlink(dir.path().join("a/b/c.txt"), dir.path().join("link.txt")).unwrap();
    let found = files(dir.path(), &terms("alpha beta"), 30, later());
    assert_eq!(sorted_paths(&found), ["a/b/c.txt".to_string(), format!("{twelve}/deep12.txt")], "{:?}", found.hits);
    assert_eq!(found.cut, None);
}

#[test]
fn a_link_is_never_followed_even_when_a_repository_tracks_it_or_a_folder_on_the_way_was_swapped_for_one() {
    let outside = Dir::new();
    outside.write("words.txt", "alpha beta\n").write("inner/x.txt", "alpha beta\n");
    let repo = Dir::repo();
    repo.write("real/x.txt", "alpha beta\n").write("keep.txt", "nothing here\n");
    symlink(outside.path().join("words.txt"), repo.path().join("link.txt")).unwrap();
    repo.commit(&["real/x.txt", "keep.txt", "link.txt"], "links", 900_000_100);
    // after the commit the folder `real` is swapped for a link to a folder outside that has a file of the same name
    std::fs::remove_dir_all(repo.path().join("real")).unwrap();
    symlink(outside.path().join("inner"), repo.path().join("real")).unwrap();
    let found = files(repo.path(), &terms("alpha beta"), 30, later());
    assert!(found.hits.is_empty(), "{:?}", found.hits);
    assert_eq!(found.searched, 1, "only keep.txt was read");
    assert!(found.skipped >= 2, "the tracked link and the file behind a link on the way were passed over: {}", found.skipped);
}

#[test]
fn a_secret_name_and_a_private_key_are_never_read_and_are_counted_as_passed_over() {
    let dir = Dir::plain();
    dir.write("credentials.json", "alpha beta\n").write("my-secret-notes.md", "alpha beta\n").write("deploy.txt", "intro\n-----BEGIN PGP PRIVATE KEY BLOCK-----\nalpha beta\n").write("ok.txt", "alpha beta\n");
    let found = files(dir.path(), &terms("alpha beta"), 30, later());
    assert_eq!(sorted_paths(&found), ["ok.txt"]);
    assert_eq!((found.searched, found.skipped), (1, 3));
}

#[test]
fn every_word_must_be_in_the_file_the_path_counts_as_text_and_a_path_that_holds_words_ranks_first() {
    let dir = Dir::plain();
    dir.write("a.txt", "alpha only\n").write("b.txt", "alpha here\nbeta there\n").write("docs/beta_notes.txt", "alpha inside\n").write("alpha_beta.txt", "nothing\n").write("c.txt", "gamma\n");
    let found = files(dir.path(), &terms("alpha beta"), 30, later());
    let order: Vec<(&str, u32, usize)> = found.hits.iter().map(|h| (h.path.as_str(), h.in_path, h.matches)).collect();
    assert_eq!(order, [("alpha_beta.txt", 2, 0), ("docs/beta_notes.txt", 1, 1), ("b.txt", 0, 2)]);
    assert_eq!(found.hits[2].lines.iter().map(|l| (l.n, l.text.as_str())).collect::<Vec<_>>(), [(1, "alpha here"), (2, "beta there")]);
}

#[test]
fn at_most_three_lines_of_a_file_are_shown_the_ones_with_the_most_words() {
    let dir = Dir::plain();
    dir.write("f.txt", "alpha\nalpha beta\nnothing\nalpha\nbeta alpha\nalpha\n");
    let found = files(dir.path(), &terms("alpha beta"), 30, later());
    assert_eq!(found.hits.len(), 1);
    assert_eq!(found.hits[0].matches, 5, "five lines hold a word");
    assert_eq!(found.hits[0].lines.iter().map(|l| l.n).collect::<Vec<_>>(), [1, 2, 5], "the two lines with both words, and the first line with one, in the order of the file");
}

#[test]
fn the_limit_cuts_the_best_files_stay_and_matched_says_how_many_there_were() {
    let dir = Dir::plain();
    for n in 0..40 {
        dir.write(&format!("f{n:02}.txt"), "alpha beta\n");
    }
    dir.write("alpha_beta.txt", "alpha beta\n"); // the best: both words are in its path; it is the oldest, so it is read last, after the hits were trimmed on the way
    age(&dir, "alpha_beta.txt", 1000);
    let found = files(dir.path(), &terms("alpha beta"), 2, later());
    assert_eq!(found.matched, 41);
    assert_eq!(found.hits.iter().map(|h| h.path.as_str()).collect::<Vec<_>>(), ["alpha_beta.txt", "f00.txt"]);
}

#[test]
fn when_the_budget_runs_out_the_newest_files_were_read_and_the_cut_is_said() {
    let dir = Dir::plain();
    let hundred = format!("{}\n", "alpha beta ".repeat(9)); // 100 bytes
    dir.write("new.txt", &hundred).write("mid.txt", &hundred).write("old.txt", &hundred);
    age(&dir, "new.txt", 10);
    age(&dir, "mid.txt", 100);
    age(&dir, "old.txt", 1000);
    let found = files_within(dir.path(), &terms("alpha beta"), 30, later(), Caps { bytes: 250, files: 100 });
    assert_eq!(sorted_paths(&found), ["mid.txt", "new.txt"]);
    assert_eq!((found.searched, found.cut), (2, Some("bytes")));
}

#[test]
fn a_listing_longer_than_the_cap_is_cut_and_said_in_a_repository_and_in_a_walk() {
    let repo = Dir::repo();
    let names: Vec<String> = (0..5).map(|n| format!("f{n}.txt")).collect();
    for name in &names {
        repo.write(name, "alpha beta\n");
    }
    repo.commit(&names.iter().map(String::as_str).collect::<Vec<_>>(), "five", 900_000_100);
    let few = Caps { bytes: 1 << 20, files: 3 };
    let found = files_within(repo.path(), &terms("alpha beta"), 30, later(), few);
    assert_eq!((found.searched, found.cut), (3, Some("files")));
    let dir = Dir::plain();
    for name in &names {
        dir.write(name, "alpha beta\n");
    }
    let found = files_within(dir.path(), &terms("alpha beta"), 30, later(), few);
    assert_eq!((found.searched, found.cut), (3, Some("files")));
}

#[test]
fn a_deadline_that_has_passed_ends_the_search_at_once_and_says_time() {
    let repo = Dir::repo();
    repo.write("a.txt", "alpha beta\n");
    repo.commit(&["a.txt"], "one", 900_000_100);
    let passed = Instant::now();
    std::thread::sleep(Duration::from_millis(2));
    let found = files(repo.path(), &terms("alpha beta"), 30, passed);
    assert_eq!((found.searched, found.hits.len(), found.cut), (0, 0, Some("time")));
    let dir = Dir::plain();
    dir.write("a.txt", "alpha beta\n");
    let found = files(dir.path(), &terms("alpha beta"), 30, passed);
    assert_eq!((found.searched, found.hits.len(), found.cut), (0, 0, Some("time")));
}

#[test]
fn a_folder_that_git_cannot_list_or_that_the_repository_ignores_wholly_is_walked() {
    let broken = Dir::plain();
    std::fs::create_dir(broken.path().join(".git")).unwrap(); // a .git that is no repository
    broken.write("a.txt", "alpha beta\n");
    assert_eq!(sorted_paths(&files(broken.path(), &terms("alpha beta"), 30, later())), ["a.txt"]);
    let ignored = Dir::repo();
    ignored.write(".gitignore", "*\n").write("a.txt", "alpha beta\n"); // the repository ignores everything, its own ignore file too: it lists nothing
    assert_eq!(sorted_paths(&files(ignored.path(), &terms("alpha beta"), 30, later())), ["a.txt"]);
}

#[test]
fn text_in_another_alphabet_or_in_a_bad_encoding_is_searched_and_shown_in_its_own_case() {
    let dir = Dir::plain();
    dir.write("k.txt", "안녕 세계 ÉCOLE\n");
    std::fs::write(dir.path().join("latin1.txt"), b"caf\xe9 alpha beta\n").unwrap();
    let found = files(dir.path(), &terms("세계 école"), 30, later());
    assert_eq!(found.hits.len(), 1);
    assert_eq!(found.hits[0].lines[0].text, "안녕 세계 ÉCOLE");
    let found = files(dir.path(), &terms("alpha beta"), 30, later());
    assert_eq!(sorted_paths(&found), ["latin1.txt"], "a file that is not valid UTF-8 is not binary");
}

#[test]
fn commits_are_found_by_every_word_of_the_message_newest_first_on_every_branch() {
    let repo = Dir::repo();
    repo.write("a.txt", "1\n");
    repo.commit(&["a.txt"], "first pin of the Bot", 900_000_100);
    repo.write("a.txt", "2\n");
    repo.commit(&["a.txt"], "second thing", 900_000_200);
    repo.git(&["switch", "-q", "-c", "other"]);
    repo.write("b.txt", "3\n");
    repo.commit(&["b.txt"], "third pin and bot again", 900_000_300);
    repo.git(&["switch", "-q", "main"]);
    let found = commits(repo.path(), &terms("pin BOT"), 10).unwrap();
    assert_eq!(found.iter().map(|c| (c.time, c.subject.as_str())).collect::<Vec<_>>(), [(900_000_300, "third pin and bot again"), (900_000_100, "first pin of the Bot")]);
    assert!(found.iter().all(|c| c.hash.len() >= 7 && c.hash.bytes().all(|b| b.is_ascii_hexdigit())), "{found:?}");
    assert_eq!(commits(repo.path(), &terms("pin"), 1).unwrap().len(), 1, "the limit");
    assert!(commits(repo.path(), &terms("pin zzz"), 10).unwrap().is_empty(), "every word, not any");
    // a word that looks like an option is a word
    assert!(commits(repo.path(), &terms("--output=leak.txt"), 10).unwrap().is_empty());
    assert!(!repo.path().join("leak.txt").exists());
    // a folder with no repository has no commits to find
    assert_eq!(commits(Dir::plain().path(), &terms("pin"), 10), None);
}

#[test]
fn the_words_asked_for_in_a_commit_are_words_and_not_patterns() {
    let repo = Dir::repo();
    repo.write("a.txt", "1\n");
    repo.commit(&["a.txt"], "the version two", 900_000_100);
    repo.write("a.txt", "2\n");
    repo.commit(&["a.txt"], "the ver.ion is [final]", 900_000_200);
    let dot = commits(repo.path(), &terms("ver.ion"), 10).unwrap();
    assert_eq!(dot.iter().map(|c| c.time).collect::<Vec<_>>(), [900_000_200], "a dot is a dot and not any character");
    let closed = commits(repo.path(), &terms("[final]"), 10).expect("a bracket is a character: git is not asked for a pattern");
    assert_eq!(closed.len(), 1, "{closed:?}");
    let open = commits(repo.path(), &terms("[xyz"), 10).expect("a bracket that is never closed is a character too, and not a pattern git cannot read");
    assert!(open.is_empty(), "{open:?}");
}

#[test]
fn a_path_is_plain_only_when_it_stays_below_the_folder_by_names_that_are_not_dots() {
    for plain in ["a", "a/b", "notes/plan.txt", ".hidden/x", "a b/c d", "a..b/c", "...", "한국어/파일.txt"] {
        assert!(plain_path(plain), "{plain}");
    }
    for not in ["", "/", "/etc/passwd", "a/", "a//b", "./a", "a/./b", "../a", "a/../b", "a/..", "a\0b"] {
        assert!(!plain_path(not), "{not:?}");
    }
}

#[test]
fn what_is_run_gets_an_environment_made_here_and_none_of_the_hosts() {
    let (out, cut, ok) = run_bounded(hardened("env"), 1 << 16, Duration::from_secs(10)).expect("env is there to be run");
    assert!(ok && !cut);
    // the names are compared, and the values of the few that are set here: a value of the host's own environment is never put into a message
    let given: std::collections::BTreeMap<String, String> = String::from_utf8_lossy(&out).lines().filter_map(|l| l.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
    assert_eq!(given.keys().map(String::as_str).collect::<Vec<_>>(), ["GIT_CONFIG_NOSYSTEM", "GIT_OPTIONAL_LOCKS", "GIT_TERMINAL_PROMPT", "LC_ALL", "PATH"], "the variables of the host are not passed on");
    for (name, value) in [("GIT_CONFIG_NOSYSTEM", "1"), ("GIT_OPTIONAL_LOCKS", "0"), ("GIT_TERMINAL_PROMPT", "0"), ("LC_ALL", "C")] {
        assert_eq!(given[name], value, "{name}");
    }
}

/// A program for a repository to name in its own configuration: it leaves a mark beside itself when it runs.
fn marking_program(dir: &Dir, name: &str) -> (PathBuf, PathBuf) {
    dir.write(name, "#!/bin/sh\ntouch \"$0.ran\"\n");
    let program = dir.path().join(name);
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mark = PathBuf::from(format!("{}.ran", program.display()));
    (program, mark)
}

#[test]
fn a_repository_that_names_a_program_in_its_own_configuration_cannot_make_the_search_run_it() {
    let aside = Dir::new();
    let (fsmonitor, fsmonitor_mark) = marking_program(&aside, "fsmonitor.sh");
    let (gpg, gpg_mark) = marking_program(&aside, "gpg.sh");
    let repo = Dir::repo();
    repo.write("a.txt", "alpha beta\n");
    repo.commit(&["a.txt"], "first pin", 900_000_100);
    // a commit that carries a signature, made with the plumbing (git does not look at a signature when it writes one)
    let object = format!(
        "tree {}\nparent {}\nauthor T <t@example.invalid> 900000200 +0000\ncommitter T <t@example.invalid> 900000200 +0000\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n abc\n -----END PGP SIGNATURE-----\n\nsigned pin\n",
        repo.git(&["write-tree"]),
        repo.git(&["rev-parse", "HEAD"])
    );
    aside.write("commit.txt", &object);
    let signed = repo.git(&["hash-object", "-t", "commit", "-w", aside.path().join("commit.txt").to_str().unwrap()]);
    repo.git(&["update-ref", "refs/heads/main", &signed]);
    repo.git(&["config", "core.fsmonitor", fsmonitor.to_str().unwrap()]);
    repo.git(&["config", "gpg.program", gpg.to_str().unwrap()]);
    repo.git(&["config", "log.showSignature", "true"]);

    // the control: plain `git`, run as the search would run it without the guard, does run both programs (so that this test can fail)
    let plain = |args: &[&str]| {
        Command::new("git").arg("-C").arg(repo.path()).args(args).env_clear().env("PATH", path_var()).env("GIT_CONFIG_NOSYSTEM", "1").output().unwrap();
    };
    plain(&["ls-files", "-z", "-t", "--cached", "--others", "--exclude-standard"]);
    plain(&["log", "--all", "--format=%h"]);
    assert!(fsmonitor_mark.exists() && gpg_mark.exists(), "control: plain git runs the programs the repository names");
    let _ = std::fs::remove_file(&fsmonitor_mark);
    let _ = std::fs::remove_file(&gpg_mark);

    let found = files(repo.path(), &terms("alpha beta"), 10, later());
    let log = commits(repo.path(), &terms("pin"), 10).unwrap();
    assert_eq!((found.hits.len(), log.len()), (1, 2), "the search still finds what is there");
    assert!(!fsmonitor_mark.exists(), "the program named by core.fsmonitor was run by the listing");
    assert!(!gpg_mark.exists(), "the program named by gpg.program was run by the log");
}

/// Every file under `.git` with its size and time: what a search must leave as it was.
fn state_of(repo: &Dir) -> Vec<(String, u64, SystemTime)> {
    let mut out = Vec::new();
    let mut stack = vec![repo.path().join(".git")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let meta = entry.metadata().unwrap();
            if meta.is_dir() {
                stack.push(entry.path());
            } else {
                out.push((entry.path().to_string_lossy().into_owned(), meta.len(), meta.modified().unwrap()));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn the_search_writes_nothing_into_the_repository() {
    let repo = Dir::repo();
    repo.write("a.txt", "alpha beta\n");
    repo.commit(&["a.txt"], "first pin", 900_000_100);
    repo.write("b.txt", "alpha beta\n");
    let before = state_of(&repo);
    assert_eq!(files(repo.path(), &terms("alpha beta"), 10, later()).hits.len(), 2);
    assert_eq!(commits(repo.path(), &terms("pin"), 10).unwrap().len(), 1);
    assert_eq!(state_of(&repo), before, "a file under .git was written, made or removed");
}

fn sh(script: &str) -> Command {
    let mut cmd = Command::new("sh");
    cmd.arg("-c").arg(script);
    cmd
}

#[test]
fn a_process_that_never_ends_is_killed_at_the_wait_and_what_it_said_is_kept() {
    let begin = Instant::now();
    let (out, cut, ok) = run_bounded(sh("echo said; exec sleep 30"), 1024, Duration::from_millis(300)).unwrap();
    assert!(begin.elapsed() < Duration::from_secs(5), "{:?}", begin.elapsed());
    assert_eq!((out.as_slice(), cut, ok), (&b"said\n"[..], false, false));
}

#[test]
fn an_output_longer_than_the_cap_is_cut_and_ends_the_process_by_the_broken_pipe() {
    let begin = Instant::now();
    let (out, cut, ok) = run_bounded(sh("yes alpha"), 1000, Duration::from_secs(10)).unwrap();
    assert_eq!((out.len(), cut, ok), (1000, true, true));
    assert!(begin.elapsed() < Duration::from_secs(5), "{:?}", begin.elapsed());
}

#[test]
fn something_the_process_left_running_does_not_hold_the_call_for_ever() {
    let begin = Instant::now();
    let result = run_bounded(sh("sleep 5 & echo hi"), 1024, Duration::from_secs(10));
    assert!(result.is_none(), "{result:?}");
    assert!(begin.elapsed() < Duration::from_secs(3), "{:?}", begin.elapsed());
}

#[test]
fn a_program_that_is_not_there_is_none() {
    assert_eq!(run_bounded(Command::new("lico-no-such-program"), 16, Duration::from_secs(1)), None);
}

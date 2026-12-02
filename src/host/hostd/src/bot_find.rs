//! The search of a pinned Bot (`M25-P28c`, step 1): what the Bot of a folder finds there, with the place of each hit.
//!
//! The owner's words of 2026-12-01: a pinned Bot only READS the folder and the sessions of the folder it is pinned in. This file is the reading of the folder: its files (the ones the project holds,
//! which `git` lists, or else a walk that never enters a hidden or a built folder), its commits (by their messages) and the words that a query is made of. The conversations of the folder are found
//! by the glue (`ipc/bots_read.rs`), which has the host's records; this file gives it the words and the snippet. It holds no session, no lock and no state of the host.
//!
//! A query is one to eight words. A file, a commit or a saying is a hit only when it holds ALL the words (anywhere in the file, the message, the saying), so that a longer query narrows. Letters are
//! compared by `fold` (each character to its lower case, one for one: the Hangul and the digits are what they are), so a text and a query are folded the same way and the place of a hit in the folded
//! text is the place in the real one. There is no Unicode normalisation: a word typed in another form than the text has it is not found.
//!
//! Reading rules, all of them said again in the manual and pinned by tests: a file is read only under the folder (every directory on its path a real directory, the file opened without following a
//! link, a regular file), at most 1 MiB, only text (no NUL in its first 4 KiB), never when its name says it is a secret (`secret_name`) or when it holds a private key; the hits come with the line.
//! One call reads at most 64 MiB, looks at at most 20,000 files and ends at its deadline; what was cut is said (`cut`), so that no short answer passes for the whole.

use std::borrow::Cow;
use std::collections::HashSet;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const MAX_QUERY: usize = 200;
pub const MAX_TERMS: usize = 8;
pub const MAX_TERM: usize = 64;
pub const DEFAULT_LIMIT: usize = 10;
pub const MAX_LIMIT: usize = 30;
/// How long one call may take, all of it.
pub const TIME: Duration = Duration::from_secs(3);
/// A file longer than this is not read.
pub(crate) const FILE_BYTES: u64 = 1 << 20;
/// The most bytes of files one call reads.
pub(crate) const READ_BUDGET: u64 = 64 << 20;
/// The most files one call looks at (listed or walked), and how deep a walk goes.
pub(crate) const MAX_FILES: usize = 20_000;
pub(crate) const WALK_DEPTH: usize = 12;
/// The most the listing of `git` is read as, and the most of its log.
pub(crate) const LIST_BYTES: usize = 8 << 20;
pub(crate) const LOG_BYTES: usize = 64 << 10;
/// What a line or a snippet keeps, in characters, and how many lines of a file are shown.
pub const LINE_CHARS: usize = 200;
pub(crate) const LINES_PER_FILE: usize = 3;
/// What `git` is given to run.
pub(crate) const GIT_WAIT: Duration = Duration::from_millis(1500);

// `open` flags of Linux (the value of O_NOFOLLOW differs between the two architectures this program is built for). They are written here and not taken from `provider_record`, so that this file names
// no other module of the program and stays outside the cycle of the hubs (tools/xtask/tests/tools.rs pins the size of that cycle).
#[cfg(target_arch = "x86_64")]
pub(crate) const O_NOFOLLOW: i32 = 0o400000;
#[cfg(target_arch = "aarch64")]
pub(crate) const O_NOFOLLOW: i32 = 0o100000;
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
compile_error!("the value of O_NOFOLLOW is not known for this architecture");
const O_NONBLOCK: i32 = 0o4000; // a pipe that was put in place of the file is not waited for

/// The words of a query: lower case, distinct, one to `MAX_TERMS`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Terms {
    words: Vec<String>,
}

/// A character in lower case, one for one (a character whose lower case is longer keeps its first character), so that the place of a word in a folded text is the place in the real one.
fn fold_char(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// The text with each character folded; ASCII text takes the quick way.
pub fn fold(text: &str) -> Cow<'_, str> {
    if text.is_ascii() {
        if text.bytes().any(|b| b.is_ascii_uppercase()) { Cow::Owned(text.to_ascii_lowercase()) } else { Cow::Borrowed(text) }
    } else {
        Cow::Owned(text.chars().map(fold_char).collect())
    }
}

impl Terms {
    /// The words of `query`; `bad_request` for none, for more than `MAX_TERMS`, for a word over `MAX_TERM` characters, for a query over `MAX_QUERY` or one with a control character other than white space.
    pub fn parse(query: &str) -> Result<Terms, &'static str> {
        if query.chars().count() > MAX_QUERY || query.chars().any(|c| c.is_control() && !c.is_whitespace()) {
            return Err("bad_request");
        }
        let mut words: Vec<String> = Vec::new();
        for word in query.split_whitespace() {
            if word.chars().count() > MAX_TERM {
                return Err("bad_request");
            }
            let folded = fold(word).into_owned();
            if !words.contains(&folded) {
                words.push(folded);
            }
        }
        if words.is_empty() || words.len() > MAX_TERMS {
            return Err("bad_request");
        }
        Ok(Terms { words })
    }

    pub fn words(&self) -> &[String] {
        &self.words
    }

    /// The mask of the words that `folded` (a text already folded) holds: bit `n` is word `n`.
    pub fn mask(&self, folded: &str) -> u8 {
        self.words.iter().enumerate().fold(0u8, |m, (n, w)| if folded.contains(w.as_str()) { m | (1 << n) } else { m })
    }

    /// The mask with every word in it.
    pub fn all(&self) -> u8 {
        if self.words.len() >= 8 { u8::MAX } else { (1u8 << self.words.len()) - 1 }
    }

    /// Whether `text` holds every word.
    pub fn in_all(&self, text: &str) -> bool {
        self.mask(&fold(text)) == self.all()
    }
}

/// A line as it is shown: on one line, no control character, at most `chars` characters (the cut is marked).
pub fn clean(text: &str, chars: usize) -> String {
    let one: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).collect();
    match one.char_indices().nth(chars) {
        Some((end, _)) => format!("{}...", &one[..end]),
        None => one,
    }
}

/// The part of `text` around the first word of the query that is in it (about a third before, the rest after), on one line, at most `chars` characters. The text is cut where a word is, not at its beginning.
pub fn snippet(text: &str, terms: &Terms, chars: usize) -> String {
    let text = redact(text);
    let text = text.as_ref();
    let folded = fold(text);
    let at = terms.words.iter().filter_map(|w| folded.find(w.as_str())).min().unwrap_or(0);
    let first = folded[..at].chars().count(); // folded and real text have the same characters one for one
    let begin = first.saturating_sub(chars / 3);
    let part: String = text.chars().skip(begin).take(chars.saturating_mul(2)).collect();
    let line = clean(&part, chars);
    format!("{}{line}", if begin > 0 { "..." } else { "" })
}

/// Whether the name of a file says it is a secret: the file is then never opened. The words of a name (cut at `.`, `_` and `-`) are looked at, so that `credentials.json`, `api_token.txt` and
/// `my-secret-notes.md` are secrets and `tokenizer.rs` is not. A false hit only hides a file from the Bot; a miss would hand a secret to it.
pub fn secret_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with(".env") || lower == ".netrc" || lower == ".npmrc" || lower == ".pypirc" || lower == ".htpasswd" || lower == "authorized_keys" || lower == "known_hosts" {
        return true;
    }
    const ENDS: [&str; 11] = [".pem", ".key", ".p12", ".pfx", ".jks", ".keystore", ".kdbx", ".sqlite", ".sqlite3", ".db", ".asc"];
    if ENDS.iter().any(|e| lower.ends_with(e)) || lower.contains(".sqlite-") || lower.contains(".db-") {
        return true;
    }
    if let Some(rest) = lower.strip_prefix("id_") {
        if matches!(rest.split('.').next(), Some("rsa" | "dsa" | "ecdsa" | "ed25519")) {
            return true;
        }
    }
    const WORDS: [&str; 10] = ["secret", "secrets", "credential", "credentials", "token", "tokens", "password", "passwords", "passwd", "apikey"];
    lower.split(['.', '_', '-']).any(|w| WORDS.contains(&w))
}

/// The most lines of a private key block that `redact` hides when the line that ends it is not there (a key is under a hundred lines).
const KEY_LINES: usize = 200;

/// The words that name a secret. A value that follows one of them is not shown and is not searched (see `redact`).
const SECRET_WORDS: [&str; 11] = ["secret", "token", "password", "passwd", "passphrase", "apikey", "api_key", "api-key", "credential", "private_key", "access_key"];

/// The text with the value of a secret taken out: where a word that names a secret is followed (after the rest of the name, quotes and blanks) by `=` or `:`, the rest of that line is shown as
/// `<hidden>`. A private key block (a line for which `key_line` is true, up to the line that ends the block, or at most `KEY_LINES` lines) is one line, `<private key hidden>`: a key pasted into a
/// conversation or a file is not handed to a program of another maker. What cannot be shown is not matched either, so that a query cannot be used to ask whether a file holds a given password.
/// A text with no such place is returned as it is.
pub fn redact(text: &str) -> Cow<'_, str> {
    let folded = fold(text);
    if SECRET_WORDS.iter().all(|w| !folded.contains(w)) && !text.contains("PRIVATE KEY") {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut changed = false;
    let mut in_key = 0usize; // lines of a private key block seen so far (0: not inside one)
    for line in text.split_inclusive('\n') {
        let (body, end) = match line.strip_suffix('\n') {
            Some(body) => (body, "\n"),
            None => (line, ""),
        };
        if in_key > 0 {
            changed = true;
            in_key = if body.contains("-----END") || in_key >= KEY_LINES { 0 } else { in_key + 1 };
            continue;
        }
        if key_line(body) {
            (changed, in_key) = (true, 1);
            out.push_str("<private key hidden>");
            out.push_str(end);
            continue;
        }
        match hide_value(body) {
            Some(shown) => {
                changed = true;
                out.push_str(&shown);
            }
            None => out.push_str(body),
        }
        out.push_str(end);
    }
    if changed { Cow::Owned(out) } else { Cow::Borrowed(text) }
}

/// One line with its secret value taken out, or none when it has no such place.
fn hide_value(line: &str) -> Option<String> {
    let real: Vec<char> = line.chars().collect();
    let low: Vec<char> = fold(line).chars().collect(); // one character for one: the same places as in `real`
    for at in 0..low.len() {
        let Some(word) = SECRET_WORDS.iter().find(|w| w.chars().enumerate().all(|(k, c)| low.get(at + k) == Some(&c))) else { continue };
        let mut next = at + word.chars().count();
        while next < low.len() && (low[next].is_alphanumeric() || matches!(low[next], '_' | '-' | '.' | '\'' | '"' | '`') || low[next].is_whitespace()) {
            next += 1;
        }
        if matches!(low.get(next), Some('=' | ':')) {
            let kept: String = real[..=next].iter().collect();
            return Some(format!("{kept} <hidden>"));
        }
    }
    None
}

/// Whether a line is the first line of a private key block: the five dashes and `BEGIN` of the header of a PEM or PGP block, with `PRIVATE KEY` in it (the RSA, EC, OPENSSH and PGP kinds and the plain one all have both).
pub fn key_line(line: &str) -> bool {
    line.contains("-----BEGIN") && line.contains("PRIVATE KEY")
}

/// A folder the plain walk does not enter: hidden or built or somebody else's code.
fn skipped_dir(name: &str) -> bool {
    name.starts_with('.') || matches!(name, "target" | "node_modules" | "__pycache__" | "venv" | "site-packages")
}

/// One line of a file that holds words of the query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineHit {
    pub n: usize,
    pub text: String,
}

/// A file that holds every word, with up to three of its lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileHit {
    pub path: String,
    /// How many lines hold a word of the query.
    pub matches: usize,
    /// How many words of the query are in the path itself.
    pub in_path: u32,
    pub lines: Vec<LineHit>,
}

/// What the search of the files found and how far it looked.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Files {
    /// The best files, at most the limit, the ones whose path holds words first, then by lines that match.
    pub hits: Vec<FileHit>,
    /// How many files held every word (more than `hits` holds when the limit cut).
    pub matched: usize,
    /// How many files were read, and how many were passed over (a secret name, too long, binary, a link, a private key, not readable).
    pub searched: usize,
    pub skipped: usize,
    /// Why the search ended before every file: `time`, `bytes` (the read budget) or `files` (the listing was longer than it looks at).
    pub cut: Option<&'static str>,
}

/// Run `git` in `root` with a clean environment, its output read at once (so that a long listing cannot fill the pipe and wait) up to `cap` bytes, and stopped at `wait`.
/// `Some((output, cut, success))`; none when git could not be started.
///
/// The folder is the owner's, but a repository in it may not be the owner's own work (a copy, an unpacked archive), and its `.git/config` is read by `git`: `core.fsmonitor` makes `ls-files` run a
/// program, and `log.showSignature` with `gpg.program` makes `log` run one on a signed commit (both measured with plain `git`, 2026-12-02). The two are switched off on the command line, which wins
/// over every file of configuration, the system and the person's own configuration are not read, and no pager and no prompt is started.
fn git(root: &Path, args: &[&str], cap: usize, wait: Duration) -> Option<(Vec<u8>, bool, bool)> {
    let mut cmd = hardened("git");
    cmd.arg("--no-pager").arg("-C").arg(root).args(["-c", "core.fsmonitor=false", "-c", "log.showSignature=false"]).args(args);
    run_bounded(cmd, cap, wait)
}

/// A command whose environment is made here and not inherited: a variable of the host can name a directory of the repository, a file of configuration, a program to run or a pager (`GIT_DIR`,
/// `GIT_CONFIG_*`, `GIT_EXTERNAL_DIFF`, `PAGER`, `HOME` with the person's own configuration), so none is passed on but the `PATH` that finds the program. No prompt, no system configuration, no
/// optional lock, one locale.
fn hardened(program: &str) -> Command {
    let mut cmd = Command::new(program);
    cmd.env_clear().env("GIT_TERMINAL_PROMPT", "0").env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_OPTIONAL_LOCKS", "0").env("LC_ALL", "C");
    if let Some(path) = std::env::var_os("PATH") {
        cmd.env("PATH", path);
    }
    cmd
}

/// Run a prepared command with no input and no error output, its output read as it comes up to `cap` bytes, and the process killed at `wait`. `Some((output, cut, success))`: `cut` when the output
/// was longer than `cap`; none when the command could not be started or when something it started keeps its output open past the end of the process (that is not waited for).
fn run_bounded(mut cmd: Command, cap: usize, wait: Duration) -> Option<(Vec<u8>, bool, bool)> {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = cmd.spawn().ok()?;
    let mut out = child.stdout.take()?;
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut buf, mut chunk, mut cut) = (Vec::new(), [0u8; 16 << 10], false);
        loop {
            match out.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) if buf.len() + n > cap => {
                    buf.extend_from_slice(&chunk[..cap - buf.len()]);
                    cut = true;
                    break; // the pipe is dropped: git ends on its own
                }
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
            }
        }
        let _ = send.send((buf, cut));
    });
    let end = Instant::now() + wait;
    let mut success = false;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                success = status.success();
                break;
            }
            Ok(None) if Instant::now() >= end => {
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(3)),
            Err(_) => break,
        }
    }
    // the reader ends when git and everything git started has closed the pipe: it is waited for a moment, not for ever
    let (buf, cut) = receive.recv_timeout(Duration::from_millis(300)).ok()?;
    Some((buf, cut, success || cut)) // a listing that was cut ends git by the broken pipe: what was read is what there is
}

/// A file of the folder as the search sees it: its path from the folder, its size and when it changed (nanoseconds since the epoch, so that the index of `bot_corpus` can tell a file that was written again).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub rel: String,
    pub size: u64,
    pub mtime_ns: i64,
}

/// The nanoseconds since the epoch at which a file changed.
pub(crate) fn changed_at(meta: &std::fs::Metadata) -> i64 {
    use std::os::unix::fs::MetadataExt;
    meta.mtime().saturating_mul(1_000_000_000).saturating_add(meta.mtime_nsec())
}

/// The paths under `root` that a repository lists: the files it tracks, and the ones it does not track but does not ignore. A path with a hidden folder in it is kept only when it is tracked.
fn listed(root: &Path) -> Option<(Vec<String>, bool)> {
    let (raw, cut, ok) = git(root, &["ls-files", "-z", "-t", "--cached", "--others", "--exclude-standard"], LIST_BYTES, GIT_WAIT)?;
    if !ok {
        return None;
    }
    let mut paths = Vec::new();
    for entry in raw.split(|b| *b == 0).filter(|e| e.len() > 2) {
        let (tag, path) = (entry[0], &entry[2..]);
        let Ok(path) = std::str::from_utf8(path) else { continue };
        let hidden = path.split('/').any(|part| part.starts_with('.'));
        if tag == b'?' && hidden {
            continue;
        }
        paths.push(path.to_string());
    }
    Some((paths, cut))
}

/// The files of a folder that is no repository: a walk that never enters a hidden or built folder and follows no link.
fn walked(root: &Path, deadline: Instant, max: usize) -> (Vec<String>, Option<&'static str>) {
    let (mut paths, mut stack) = (Vec::new(), vec![(root.to_path_buf(), 0usize)]);
    while let Some((dir, depth)) = stack.pop() {
        if Instant::now() >= deadline {
            return (paths, Some("time"));
        }
        let Ok(read) = std::fs::read_dir(&dir) else { continue };
        let mut entries: Vec<_> = read.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else { continue }; // the type of the entry itself: a link is a link
            if kind.is_dir() {
                if depth < WALK_DEPTH && !skipped_dir(&name) {
                    stack.push((entry.path(), depth + 1));
                }
            } else if kind.is_file() && !name.starts_with('.') {
                if paths.len() >= max {
                    return (paths, Some("files"));
                }
                if let Ok(rel) = entry.path().strip_prefix(root) {
                    paths.push(rel.to_string_lossy().into_owned());
                }
            }
        }
    }
    (paths, None)
}

/// A path that stays under the folder: relative, with no `..`, no empty part and no NUL.
pub(crate) fn plain_path(rel: &str) -> bool {
    !rel.is_empty() && !rel.contains('\0') && !rel.starts_with('/') && rel.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

/// Every directory on the way to `rel` is a real directory (not a link): checked once for each directory.
pub(crate) fn way_is_plain(root: &Path, rel: &str, checked: &mut HashSet<PathBuf>) -> bool {
    let mut at = root.to_path_buf();
    let parts: Vec<&str> = rel.split('/').collect();
    for part in &parts[..parts.len() - 1] {
        at.push(part);
        if checked.contains(&at) {
            continue;
        }
        match std::fs::symlink_metadata(&at) {
            Ok(meta) if meta.file_type().is_dir() => {
                checked.insert(at.clone());
            }
            _ => return false,
        }
    }
    true
}

/// What looking at one file came to.
enum Looked {
    Hit(FileHit),
    Miss,
    Passed,
}

/// The lines of `text` that hold words of the query, and whether the file holds all of them (with the path counted as text). A file that holds a private key is passed over.
fn look(rel: &str, text: &str, terms: &Terms) -> Looked {
    let (mut seen, mut matches) = (0u8, 0usize);
    let mut best: Vec<(u32, LineHit)> = Vec::new(); // (words in the line, line): the three with the most words, earlier first
    for (k, line) in text.lines().enumerate() {
        if key_line(line) {
            return Looked::Passed;
        }
        let shown = redact(line);
        let mask = terms.mask(&fold(&shown));
        if mask == 0 {
            continue;
        }
        seen |= mask;
        matches += 1;
        let words = mask.count_ones();
        if best.len() < LINES_PER_FILE || best.iter().any(|(w, _)| *w < words) {
            best.push((words, LineHit { n: k + 1, text: clean(&shown, LINE_CHARS) }));
            best.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.n.cmp(&b.1.n)));
            best.truncate(LINES_PER_FILE);
        }
    }
    let in_path_mask = terms.mask(&fold(rel));
    if seen | in_path_mask != terms.all() {
        return Looked::Miss;
    }
    best.sort_by_key(|(_, l)| l.n);
    Looked::Hit(FileHit { path: rel.to_string(), matches, in_path: in_path_mask.count_ones(), lines: best.into_iter().map(|(_, l)| l).collect() })
}

/// The text of a file as `look` matches it, for the index of `bot_corpus`: every line redacted and folded exactly as `look` does it, each line ended by a newline, so that a word (which holds no newline) is
/// in the result when it is in a line of the file. A NUL (a file is text when its first 4 KiB have none; a later one is possible) is made a newline too: no word holds one, so it cuts a match as it
/// cuts it in `look`. None when the file holds a private key (`look` passes such a file over, whatever the query).
pub(crate) fn corpus_text(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len() + 1);
    for line in text.lines() {
        if key_line(line) {
            return None;
        }
        out.push_str(&fold(&redact(line)));
        out.push('\n');
    }
    Some(if out.contains('\0') { out.replace('\0', "\n") } else { out })
}

/// What a file was when it was opened: its size and when it changed, as the open file says (not as a listing said, a moment before).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stamp {
    pub size: u64,
    pub mtime_ns: i64,
}

/// What reading one file of the folder came to.
pub(crate) enum Fetched {
    /// The whole of a regular file of at most `FILE_BYTES` with no NUL in its first 4 KiB.
    Text(Vec<u8>, Stamp),
    /// A regular file with a NUL in its first 4 KiB: no text, and it will be none when it is read again.
    Binary(Stamp),
    /// Not read: a link, a pipe, a file that is not there, one that is too long, one that cannot be opened, or one that changed while it was read.
    Failed,
}

/// The file at `rel` under `root`: opened without following a link, a regular file of at most `FILE_BYTES`, read whole, and refused when what was read is not what the open file said it had (it was written to
/// while it was read).
pub(crate) fn read_file(root: &Path, rel: &str) -> Fetched {
    let Ok(file) = std::fs::OpenOptions::new().read(true).custom_flags(O_NOFOLLOW | O_NONBLOCK).open(root.join(rel)) else { return Fetched::Failed };
    let Ok(meta) = file.metadata() else { return Fetched::Failed };
    if !meta.file_type().is_file() || meta.len() > FILE_BYTES {
        return Fetched::Failed;
    }
    let stamp = Stamp { size: meta.len(), mtime_ns: changed_at(&meta) };
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    if file.take(FILE_BYTES).read_to_end(&mut bytes).is_err() || bytes.len() as u64 != stamp.size {
        return Fetched::Failed;
    }
    if bytes[..bytes.len().min(4096)].contains(&0) { Fetched::Binary(stamp) } else { Fetched::Text(bytes, stamp) }
}

/// The file at `rel` under `root` as text, or none (see `read_file`).
fn read_text(root: &Path, rel: &str) -> Option<Vec<u8>> {
    match read_file(root, rel) {
        Fetched::Text(bytes, _) => Some(bytes),
        Fetched::Binary(_) | Fetched::Failed => None,
    }
}

/// The bounds of one search of the files: the bytes it reads and the files it looks at.
#[derive(Clone, Copy)]
pub struct Caps {
    pub bytes: u64,
    pub files: usize,
}

impl Default for Caps {
    fn default() -> Caps {
        Caps { bytes: READ_BUDGET, files: MAX_FILES }
    }
}

/// Search the files of `root` for the words of the query. The newest files are looked at first, so that when the time or the budget runs out it is the oldest that were not read.
pub fn files(root: &Path, terms: &Terms, limit: usize, deadline: Instant) -> Files {
    files_within(root, terms, limit, deadline, Caps::default())
}

pub(crate) fn files_within(root: &Path, terms: &Terms, limit: usize, deadline: Instant, caps: Caps) -> Files {
    scan(root, candidates(root, deadline, caps), terms, limit, deadline, caps)
}

/// The files a search looks at, newest first, and what the listing said of the rest.
pub(crate) struct Listing {
    pub candidates: Vec<Candidate>,
    /// Files passed over before any is read: a path that is not plain, a secret name, not a regular file, too long.
    pub skipped: usize,
    /// Why the listing is not the whole folder: `files` (more files than a search looks at) or `time` (a walk that ran out of time).
    pub cut: Option<&'static str>,
}

/// The files of `root` that a search may read: listed by the repository or walked, each looked at (not read), newest first.
pub(crate) fn candidates(root: &Path, deadline: Instant, caps: Caps) -> Listing {
    let (paths, cut) = match listed(root) {
        Some((paths, cut)) if !paths.is_empty() => (paths, cut.then_some("files")), // a folder that the repository ignores lists nothing: it is walked
        _ => walked(root, deadline, caps.files),
    };
    let mut found = Listing { candidates: Vec::new(), skipped: 0, cut };
    for rel in paths {
        let name = rel.rsplit('/').next().unwrap_or(&rel);
        if !plain_path(&rel) || secret_name(name) {
            found.skipped += 1;
            continue;
        }
        if found.candidates.len() >= caps.files {
            found.cut.get_or_insert("files");
            break;
        }
        match std::fs::symlink_metadata(root.join(&rel)) {
            Ok(meta) if meta.file_type().is_file() && meta.len() <= FILE_BYTES => found.candidates.push(Candidate { rel, size: meta.len(), mtime_ns: changed_at(&meta) }),
            _ => found.skipped += 1,
        }
    }
    found.candidates.sort_by(|a, b| b.mtime_ns.cmp(&a.mtime_ns).then_with(|| a.rel.cmp(&b.rel)));
    found
}

/// Read the candidates in their order and keep the files that hold every word. A caller that knows some of them hold no word (the index) gives the listing without them.
pub(crate) fn scan(root: &Path, listing: Listing, terms: &Terms, limit: usize, deadline: Instant, caps: Caps) -> Files {
    let mut found = Files { skipped: listing.skipped, cut: listing.cut, ..Files::default() };
    let mut checked = HashSet::new();
    let mut budget = caps.bytes;
    for candidate in listing.candidates {
        if Instant::now() >= deadline {
            found.cut.get_or_insert("time");
            break;
        }
        if candidate.size > budget {
            found.cut.get_or_insert("bytes");
            break;
        }
        if !way_is_plain(root, &candidate.rel, &mut checked) {
            found.skipped += 1;
            continue;
        }
        let Some(bytes) = read_text(root, &candidate.rel) else {
            found.skipped += 1;
            continue;
        };
        budget = budget.saturating_sub(bytes.len() as u64);
        found.searched += 1;
        match look(&candidate.rel, &String::from_utf8_lossy(&bytes), terms) {
            Looked::Hit(hit) => {
                found.matched += 1;
                found.hits.push(hit);
                if found.hits.len() > limit * 4 + 16 {
                    rank(&mut found.hits, limit);
                }
            }
            Looked::Miss => {}
            Looked::Passed => {
                found.searched -= 1;
                found.skipped += 1;
            }
        }
    }
    rank(&mut found.hits, limit);
    found
}

fn rank(hits: &mut Vec<FileHit>, limit: usize) {
    hits.sort_by(|a, b| b.in_path.cmp(&a.in_path).then(b.matches.cmp(&a.matches)).then_with(|| a.path.cmp(&b.path)));
    hits.truncate(limit);
}

/// A commit whose message holds the words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub hash: String,
    pub time: i64,
    pub subject: String,
}

/// The commits (of every branch) whose message holds every word, newest first, at most `limit`. A folder that is only a part of its repository gets the commits that touched it, not the whole history of
/// the repository (the Bot reads its folder only). None when the folder is no repository or `git` could not be run.
pub fn commits(root: &Path, terms: &Terms, limit: usize) -> Option<Vec<Commit>> {
    let (prefix, _, ok) = git(root, &["rev-parse", "--show-prefix"], 4096, GIT_WAIT)?;
    if !ok {
        return None;
    }
    let part_of_it = !String::from_utf8_lossy(&prefix).trim().is_empty(); // the path of the folder from the top of the repository: empty at the top
    let count = format!("--max-count={limit}");
    let greps: Vec<String> = terms.words.iter().map(|w| format!("--grep={w}")).collect();
    let mut args: Vec<&str> = vec!["log", "--all", "--regexp-ignore-case", "--fixed-strings", "--all-match", &count, "--format=%h%x1f%ct%x1f%s%x1e"];
    args.extend(greps.iter().map(String::as_str));
    if part_of_it {
        args.extend(["--", "."]);
    }
    let (raw, _cut, ok) = git(root, &args, LOG_BYTES, GIT_WAIT)?;
    if !ok {
        return None;
    }
    let text = String::from_utf8_lossy(&raw);
    Some(
        text.split('\x1e')
            .filter_map(|record| {
                let mut part = record.trim_matches('\n').splitn(3, '\x1f');
                let (hash, time, subject) = (part.next()?, part.next()?, part.next()?);
                let time: i64 = time.parse().ok()?;
                (!hash.is_empty() && hash.bytes().all(|b| b.is_ascii_hexdigit())).then(|| Commit { hash: hash.to_string(), time, subject: clean(subject, LINE_CHARS) })
            })
            .collect(),
    )
}

#[cfg(test)]
#[path = "bot_find_tests.rs"]
mod tests;

//! The word search in the conversations kept there: the records of Lico and those Claude Code and Codex wrote under the accounts that are named, as one list, the newest first.
//!
//! On standard input comes one JSON object: `words` (folded), `limit`, `after` (the key of the record the page starts after, or none), `from` (the byte the page goes on
//! from inside that record, or none) and `accounts` (pairs of the name of an account and its program, `claude` or `codex`). A record has a key:
//! - `KIND:NAME`: a record Lico keeps there, a regular file of this user closed to everybody else, in a folder that is;
//! - `claude:ID@ACCOUNT`: a conversation of Claude Code (`accounts/ACCOUNT/claude/projects/*/ID.jsonl`);
//! - `codex:ID@ACCOUNT`: one of Codex (`accounts/ACCOUNT/codex/sessions/**/*.jsonl`, the id as the name of the file gives it).
//!
//! A record of a program is a regular file of this user with the mode that program gave it; no link is followed, for a folder or for a file, and a helper's record
//! (`agent-...`) is no conversation. A text of a `user` or `assistant` line is a saying; of what the person's side holds that a program wrote for itself the caller is the
//! judge (it gets the beginning of such a text with the part that holds the words).
//!
//! The answer is a line `LICO_KEPT {...}` for each record that holds the words, then `end LOOKED MATCHED CUT LAST MORE CAPPED`, or `err CODE`. `LAST` is where the page that
//! follows starts: a key, or `KEY+BYTE` when the time ended inside a record in whose part read so far nothing held the words.

use std::cell::Cell;
use std::collections::HashSet;
use std::fs::{File, Metadata};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::os::unix::fs::{FileExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::{json, Map, Value};

use super::kept::{note, title};
use super::paths::{clip, closed, ident, kept_folder, me, named, names, open_regular, own_folder, state_root};
use super::say;

const ASK_BYTES: u64 = 64 * 1024;
const HEAD_BYTES: usize = 64 * 1024;
const HEAD_LINES: usize = 50;
const DEPTH: usize = 5;
/// The clock is read once for this many lines of a record.
const TICK: usize = 64;
/// What Codex writes for itself on the side of the person.
const OWN: [&str; 5] = ["<environment_context>", "<permissions instructions>", "<user_instructions>", "<INSTRUCTIONS>", "# AGENTS.md instructions"];

/// The bounds of one call.
pub struct Bounds {
    note: usize,
    first: usize,
    said: usize,
    keep: usize,
    secs: u64,
    budget: u64,
    line: usize,
    names: usize,
    start: usize,
}

impl Bounds {
    pub fn of(numbers: &[usize]) -> Option<Bounds> {
        let [note, first, said, keep, secs, budget, line, names, start] = *numbers else { return None };
        Some(Bounds { note, first, said, keep, secs: secs as u64, budget: budget as u64, line, names, start })
    }
}

/// The time of a call. With `LICO_FAR_STEPS` set each look at the clock is one second later than the one before, whatever the load of the machine is: the tests end a call
/// inside a record with it.
struct Clock {
    began: Instant,
    steps: Option<Cell<u64>>,
    secs: u64,
}

impl Clock {
    fn new(secs: u64) -> Clock {
        Clock { began: Instant::now(), steps: std::env::var_os("LICO_FAR_STEPS").map(|_| Cell::new(0)), secs }
    }

    fn over(&self) -> bool {
        match &self.steps {
            Some(steps) => {
                steps.set(steps.get() + 1);
                steps.get() >= self.secs
            }
            None => self.began.elapsed().as_secs_f64() >= self.secs as f64,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Program {
    Claude,
    Codex,
}

impl Program {
    fn word(self) -> &'static str {
        match self {
            Program::Claude => "claude",
            Program::Codex => "codex",
        }
    }
}

struct Ask {
    words: Vec<String>,
    limit: usize,
    after: Option<String>,
    from: u64,
    accounts: Vec<(String, Program)>,
}

fn asked() -> Option<Ask> {
    let mut text = Vec::new();
    std::io::stdin().lock().take(ASK_BYTES).read_to_end(&mut text).ok()?;
    let v: Value = serde_json::from_slice(&text).ok()?;
    let words: Vec<String> = v.get("words")?.as_array()?.iter().map(|w| w.as_str().filter(|w| !w.is_empty()).map(str::to_string)).collect::<Option<_>>()?;
    let given = |name: &str| v.get(name).filter(|x| !x.is_null());
    let after = match given("after") {
        Some(x) => Some(x.as_str()?.to_string()),
        None => None,
    };
    let from = given("from").map_or(Some(0), Value::as_u64)?;
    let none = Vec::new();
    let accounts = given("accounts").map_or(Some(&none), Value::as_array)?.iter().map(|pair| {
        let [name, program] = pair.as_array()?.as_slice() else { return None };
        let name = name.as_str().filter(|n| named(n))?;
        let program = [Program::Claude, Program::Codex].into_iter().find(|p| program == p.word())?;
        Some((name.to_string(), program))
    });
    let accounts = accounts.collect::<Option<Vec<_>>>()?;
    (!words.is_empty() && (from == 0 || after.is_some())).then_some(Ask { words, limit: v.get("limit")?.as_u64()? as usize, after, from, accounts })
}

/// The text with each letter in lower case, one character for one: the place of a word in it is its place in the text (as `lico-search` folds a query).
fn fold(text: &str) -> String {
    if text.is_ascii() { text.to_ascii_lowercase() } else { text.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect() }
}

struct Record {
    at: i64,
    key: String,
    bytes: u64,
    path: PathBuf,
    /// The program and the account of a conversation Lico did not write.
    theirs: Option<(Program, String)>,
    /// The name of a record of Lico, the id of another one.
    id: String,
}

/// The names under the accounts that one call may list.
struct Names {
    left: usize,
    capped: bool,
}

impl Names {
    fn of(&mut self, folder: &Path) -> Vec<String> {
        let mut all = names(folder).unwrap_or_default();
        if all.len() > self.left {
            all.truncate(self.left);
            self.capped = true;
        }
        self.left -= all.len();
        all
    }
}

fn own_file(path: &Path) -> Option<Metadata> {
    std::fs::symlink_metadata(path).ok().filter(|m| m.is_file() && m.uid() == me())
}

fn kept_records(kind: &str, found: &mut Vec<Record>) -> Result<(), &'static str> {
    let folder = kept_folder(kind);
    let Ok(seen) = std::fs::symlink_metadata(&folder) else { return Ok(()) };
    if !seen.is_dir() || !closed(&seen) {
        return Err("record_refused");
    }
    for file in names(&folder).map_err(|_| "remote_failed")? {
        let Some(id) = file.strip_suffix(".jsonl").filter(|id| ident(id) && !id.bytes().any(|b| b.is_ascii_uppercase())) else { continue };
        let path = folder.join(&file);
        if let Some(meta) = own_file(&path).filter(closed) {
            found.push(Record { at: meta.mtime(), key: format!("{kind}:{id}"), bytes: meta.len(), path, theirs: None, id: id.to_string() });
        }
    }
    Ok(())
}

fn their_records(accounts: &[(String, Program)], left: &mut Names, found: &mut Vec<Record>) {
    let root = state_root().join("accounts");
    for (account, program) in accounts {
        let top = root.join(account).join(program.word());
        if !own_folder(&root.join(account)) || !own_folder(&top) {
            continue;
        }
        let mut one = |path: PathBuf, id: &str| {
            if let Some(meta) = own_file(&path).filter(|_| ident(id)) {
                let key = format!("{}:{id}@{account}", program.word());
                found.push(Record { at: meta.mtime(), key, bytes: meta.len(), path, theirs: Some((*program, account.clone())), id: id.to_string() });
            }
        };
        if *program == Program::Claude {
            let projects = top.join("projects");
            if !own_folder(&projects) {
                continue;
            }
            for project in left.of(&projects) {
                let project = projects.join(project);
                if !own_folder(&project) {
                    continue;
                }
                for file in left.of(&project) {
                    if let Some(id) = file.strip_suffix(".jsonl").filter(|id| !id.starts_with("agent-")) {
                        one(project.join(&file), id);
                    }
                }
            }
            continue;
        }
        let mut stack = vec![(top.join("sessions"), 0)];
        while let Some((folder, depth)) = stack.pop() {
            if depth > DEPTH || !own_folder(&folder) {
                continue;
            }
            for file in left.of(&folder) {
                match file.strip_suffix(".jsonl") {
                    Some(stem) => one(folder.join(&file), codex_id(stem)),
                    None => stack.push((folder.join(&file), depth + 1)),
                }
            }
        }
    }
}

/// The id in the name of a record of Codex: the last 36 characters of `rollout-TIME-ID`, or the whole name.
pub(super) fn codex_id(stem: &str) -> &str {
    if !stem.starts_with("rollout-") {
        return stem;
    }
    let count = stem.chars().count();
    if count > 36 { &stem[clip(stem, count - 36).len()..] } else { stem }
}

/// The texts of a line, when the person or the model says something in it, and whether it is the person.
fn sayings(program: Option<Program>, v: &Map<String, Value>) -> Option<(bool, Vec<String>)> {
    let word = |from: &Map<String, Value>, name: &str| from.get(name).and_then(Value::as_str).map(str::to_string);
    let side = |who: Option<String>| who.filter(|w| w == "user" || w == "assistant").map(|w| w == "user");
    let texts = |content: Option<&Value>, kinds: &[&str]| match content {
        Some(Value::String(text)) => vec![text.clone()],
        Some(Value::Array(blocks)) => blocks
            .iter()
            .filter(|b| b.get("type").and_then(Value::as_str).is_some_and(|t| kinds.contains(&t)))
            .filter_map(|b| b.get("text")?.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    };
    match program {
        None => Some((side(word(v, "t"))?, vec![word(v, "text")?])),
        Some(Program::Claude) => {
            let user = side(word(v, "type"))?;
            if v.get("isSidechain") == Some(&Value::Bool(true)) || v.get("isMeta") == Some(&Value::Bool(true)) {
                return None;
            }
            Some((user, texts(v.get("message")?.as_object()?.get("content"), &["text"])))
        }
        Some(Program::Codex) => {
            let p = v.get("payload").filter(|_| word(v, "type").as_deref() == Some("response_item"))?.as_object()?;
            if word(p, "type").as_deref() != Some("message") {
                return None;
            }
            Some((side(word(p, "role"))?, texts(p.get("content"), &["input_text", "output_text", "text"])))
        }
    }
}

fn first_words(program: Option<Program>, said: &[String], most: usize) -> String {
    let own = |t: &str| program == Some(Program::Codex) && OWN.iter().any(|o| t.trim_start().starts_with(o));
    let said: Vec<&str> = said.iter().map(String::as_str).filter(|t| !t.trim().is_empty() && !own(t)).collect();
    clip(said.join("\n").trim(), most).to_string()
}

fn object(line: &[u8]) -> Option<Map<String, Value>> {
    serde_json::from_slice(line).ok()
}

/// What the beginning of a record tells: the folder, the id it gives itself, the first words of the person.
#[derive(Default)]
struct Head {
    folder: Option<String>,
    id: Option<String>,
    first: String,
}

fn head_of(file: &File, program: Option<Program>, most: usize) -> Head {
    let mut head = Head::default();
    let mut raw = vec![0u8; HEAD_BYTES];
    let mut filled = 0;
    while let Ok(n @ 1..) = file.read_at(&mut raw[filled..], filled as u64) {
        filled += n;
    }
    for v in raw[..filled].split(|b| *b == b'\n').take(HEAD_LINES).filter_map(object) {
        let text = |from: Option<&Value>| from.and_then(Value::as_str).map(str::to_string);
        match program {
            Some(Program::Claude) if head.folder.is_none() => head.folder = text(v.get("cwd")),
            Some(Program::Codex) if v.get("type").and_then(Value::as_str) == Some("session_meta") => {
                let said = |name: &str| text(v.get("payload").and_then(|p| p.get(name)));
                head.id = said("id").filter(|id| ident(id)).or(head.id.take());
                head.folder = said("cwd").or(head.folder.take());
            }
            _ => {}
        }
        if head.first.is_empty() {
            if let Some((true, said)) = sayings(program, &v) {
                head.first = first_words(program, &said, most);
            }
        }
    }
    head
}

/// What was read of a record: its sayings that hold the words, whether the time ended inside it, and the byte it was read to.
struct Part {
    said: Vec<(bool, String)>,
    late: bool,
    to: u64,
}

struct Search<'a> {
    bounds: &'a Bounds,
    words: Vec<String>,
    clock: Clock,
    /// The bytes read of all records.
    spent: u64,
}

impl Search<'_> {
    fn holds(&self, text: &str) -> bool {
        let low = fold(text);
        self.words.iter().all(|w| low.contains(w.as_str()))
    }

    /// The part of a saying around the first of the words, whether it begins later than the saying, whether it is all of it, and the beginning of the saying when it is not in it.
    fn part(&self, user: bool, text: &str) -> Value {
        let low = fold(text);
        let at = self.words.iter().filter_map(|w| low.find(w.as_str())).min().map_or(0, |at| low[..at].chars().count());
        let first = at.saturating_sub(self.bounds.said / 3);
        let from = clip(text, first).len();
        let part = clip(&text[from..], self.bounds.said);
        let whole = clip(text, self.bounds.said).len() == text.len();
        json!([user, part, first > 0, whole, if first > 0 { clip(text, self.bounds.start) } else { "" }])
    }

    /// Reads a record from the byte `from` on; `first` is filled when its beginning did not give it.
    fn read(&mut self, file: File, program: Option<Program>, from: u64, first: &mut String) -> Part {
        let mut got = Part { said: Vec::new(), late: false, to: from };
        let mut file = BufReader::with_capacity(1 << 16, file);
        if from > 0 && file.seek(SeekFrom::Start(from)).is_err() {
            return got;
        }
        let most = self.bounds.line as u64;
        let mut line = Vec::new();
        for tick in 1.. {
            if tick % TICK == 0 && self.clock.over() {
                got.late = true;
                break;
            }
            line.clear();
            let n = (&mut file).take(most + 1).read_until(b'\n', &mut line).unwrap_or(0) as u64;
            self.spent += n;
            got.to += n;
            if line.last() != Some(&b'\n') {
                if n <= most {
                    break; // the end, or half a line that is being written
                }
                // a line that is too long is passed over
                loop {
                    line.clear();
                    let n = (&mut file).take(most).read_until(b'\n', &mut line).unwrap_or(0) as u64;
                    self.spent += n;
                    got.to += n;
                    if n == 0 || line.last() == Some(&b'\n') {
                        break;
                    }
                }
                continue;
            }
            let Some((user, texts)) = object(&line).and_then(|v| sayings(program, &v)) else { continue };
            if from == 0 && first.is_empty() && user {
                *first = first_words(program, &texts, self.bounds.first);
            }
            for text in texts {
                if self.holds(&text) {
                    got.said.push((user, text));
                    if got.said.len() > self.bounds.keep {
                        got.said.remove(0);
                    }
                }
            }
        }
        got
    }
}

pub fn run(kind: &str, bounds: &Bounds) {
    match search(kind, bounds) {
        Ok(end) => say(&format!("LICO_KEPT end {end}")),
        Err(code) => say(&format!("LICO_KEPT err {code}")),
    }
}

fn search(kind: &str, bounds: &Bounds) -> Result<String, &'static str> {
    let clock = Clock::new(bounds.secs);
    let ask = asked().ok_or("bad_request")?;
    let mut found = Vec::new();
    kept_records(kind, &mut found)?;
    let mut left = Names { left: bounds.names, capped: false };
    their_records(&ask.accounts, &mut left, &mut found);
    found.sort_by(|a, b| (b.at, &b.key, b.bytes, &b.path).cmp(&(a.at, &a.key, a.bytes, &a.path)));
    let mut seen = HashSet::new();
    found.retain(|r| seen.insert(r.key.clone()));
    let start = match &ask.after {
        Some(after) => found.iter().position(|r| r.key == *after).ok_or("record_not_found")? + usize::from(ask.from == 0),
        None => 0,
    };
    let mut last = match &ask.after {
        Some(after) if ask.from > 0 => format!("{after}+{}", ask.from),
        Some(after) => after.clone(),
        None => "-".to_string(),
    };
    let mut search = Search { bounds, words: ask.words, clock, spent: 0 };
    let (mut looked, mut matched, mut cut, mut more) = (0, 0, "-", false);
    for (i, r) in found.iter().enumerate().skip(start) {
        let from = if i == start { ask.from } else { 0 };
        if search.clock.over() {
            (cut, more) = ("time", true);
            break;
        }
        if i > start && search.spent + r.bytes.saturating_sub(from) > bounds.budget {
            (cut, more) = ("budget", true);
            break;
        }
        let Some((file, meta)) = open_regular(&r.path).ok().flatten().filter(|(_, m)| m.uid() == me() && (r.theirs.is_some() || closed(m))) else {
            (looked, last) = (looked + 1, r.key.clone());
            continue;
        };
        let program = r.theirs.as_ref().map(|t| t.0);
        let about = if program.is_none() { note(&r.path, bounds.note) } else { None };
        let mut head = head_of(&file, program, bounds.first);
        let got = search.read(file, program, from, &mut head.first);
        let words = match program {
            None => format!("{}\n{}", title(about.as_ref()).unwrap_or(&head.first), about.as_ref().and_then(|a| a.get("cwd")).and_then(Value::as_str).unwrap_or("")),
            Some(_) => format!("{}\n{}", head.first, head.folder.as_deref().unwrap_or("")),
        };
        let by_head = from == 0 && search.holds(&words);
        let holds = by_head || !got.said.is_empty();
        if got.late && !holds {
            (cut, last, more) = ("time", format!("{}+{}", r.key, got.to), true);
            break;
        }
        (looked, last) = (looked + 1, r.key.clone());
        if holds {
            matched += 1;
            if matched <= ask.limit {
                let said: Vec<Value> = got.said.iter().rev().map(|(user, text)| search.part(*user, text)).collect();
                let mut hit = json!({"key": r.key, "bytes": meta.len(), "at": meta.mtime(), "first": head.first, "head": by_head, "said": said});
                match &r.theirs {
                    None => {
                        hit["name"] = json!(r.id);
                        hit["about"] = json!(about);
                    }
                    Some((program, account)) => {
                        hit["prov"] = json!(program.word());
                        hit["account"] = json!(account);
                        hit["session"] = json!(head.id.as_deref().unwrap_or(&r.id));
                        hit["cwd"] = json!(head.folder);
                    }
                }
                say(&format!("LICO_KEPT {hit}"));
            }
        }
        if got.late {
            (cut, more) = ("time", i + 1 < found.len());
            break;
        }
    }
    Ok(format!("{looked} {matched} {cut} {last} {} {}", u8::from(more), u8::from(left.capped)))
}

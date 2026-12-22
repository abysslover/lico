//! The words of a search in the records kept in the home of another computer (M30-P03): the search runs there, and only what holds the words comes back.
//!
//! The far end is the script `FAR`, sent each time as the list of `ssh_kept` is. It reads the folder `<state>/lico/kept/<kind>` of that user, the newest record
//! first, and names a record when its title and folder (the note beside it, or else the first words the person said) hold every word, or one saying of the person
//! or of the model does. A line of a tool is not a saying. Letters are folded one character for one, as `lico-search` folds them, so that the caller can judge what
//! comes back with the same words. Of a record that is named come back its note and its newest sayings that hold the words (`SAID_KEPT` of them, each a part of
//! `SAID_MAX` characters around the first word); of any other record nothing leaves that computer.
//!
//! The words are written to the standard input of the script. Its command line holds the script, the kind and numbers: on a computer that others use, the command
//! line of a process is theirs to read.
//!
//! Bounded: the script stops reading after `READ_SECS`, or before a record that would take the call over `READ_BUDGET` bytes, and says where the page that follows
//! starts (the first record of a page is read whatever its size, for the time there is, so that no record stops the search for good). Only regular files of that
//! user that are closed to everybody else are read, never through a link.

use std::io::Write;

use serde_json::{json, Value};

use lico_core::core::Shared;

use crate::ssh_kept::{kept_of, Kept, FIRST_MAX};
use crate::ssh_record::{valid_record_name, NOTE_MAX};
use crate::ssh_remote::{made, run_made, shell_quote, Feed};

/// The most records one call names in full.
pub const HITS_MAX: usize = 30;
/// The most characters of a saying that come back, and how many sayings of one record do.
pub const SAID_MAX: usize = 2000;
pub const SAID_KEPT: usize = 2;
/// How long the far end reads, and the most bytes of records one call reads.
pub const READ_SECS: u64 = 3;
pub const READ_BUDGET: u64 = 64 << 20;
/// A line of a record longer than this is passed over.
pub const LINE_MAX: usize = 4 << 20;
const CALL_SECS: u64 = 7;
const ANSWER_BYTES: usize = 4 << 20;

const FAR: &str = r#"
import json, os, re, stat, sys, time
kind, note_top, first_top, said_top, keep, secs, budget, line_top = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4]), int(sys.argv[5]), float(sys.argv[6]), int(sys.argv[7]), int(sys.argv[8])
end_at = time.monotonic() + secs
def say(text):
    print('LICO_KEPT ' + text)
try:
    ask = json.loads(sys.stdin.buffer.read(16384).decode('utf-8'))
    words, after, limit = ask['words'], ask.get('after'), int(ask['limit'])
    if not (isinstance(words, list) and words and all(isinstance(w, str) and w for w in words)) or not (after is None or isinstance(after, str)):
        raise ValueError
except Exception:
    say('err bad_request')
    sys.exit(0)
def fold(text):
    low = text.lower()
    if len(low) == len(text) and '\u03a3' not in text:
        return low
    return ''.join((c.lower()[:1] or c) for c in text)
def holds(text):
    low = fold(text)
    for w in words:
        if w not in low:
            return False
    return True
def part(text):
    low = fold(text)
    at = min([p for p in [low.find(w) for w in words] if p >= 0] or [0])
    begin = max(0, at - said_top // 3)
    return [text[begin:begin + said_top], begin > 0, len(text) <= said_top]
home = os.path.expanduser('~')
base = os.environ.get('XDG_STATE_HOME') or os.path.join(home, '.local', 'state')
folder = os.path.join(base, 'lico', 'kept', kind)
try:
    seen = os.lstat(folder)
except OSError:
    say('end 0 0 - - 0')
    sys.exit(0)
if not stat.S_ISDIR(seen.st_mode) or seen.st_uid != os.geteuid() or seen.st_mode & 0o077:
    say('err record_refused')
    sys.exit(0)
def opened(path):
    try:
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK | os.O_CLOEXEC)
    except OSError:
        return None
    try:
        st = os.fstat(fd)
        if stat.S_ISREG(st.st_mode) and st.st_uid == os.geteuid() and not st.st_mode & 0o077:
            return fd, st
    except OSError:
        pass
    os.close(fd)
    return None
plain = re.compile(r'[a-z0-9_][a-z0-9_-]{0,63}\Z')
found = []
try:
    names = os.listdir(folder)
except OSError:
    say('err remote_failed')
    sys.exit(0)
for fn in names:
    if not fn.endswith('.jsonl') or not plain.match(fn[:-6]):
        continue
    try:
        st = os.lstat(os.path.join(folder, fn))
    except OSError:
        continue
    if stat.S_ISREG(st.st_mode) and st.st_uid == os.geteuid() and not st.st_mode & 0o077:
        found.append((int(st.st_mtime), fn[:-6], st.st_size))
found.sort(reverse=True)
start = 0
if after is not None:
    at = [i for i, f in enumerate(found) if f[1] == after]
    if not at:
        say('err record_not_found')
        sys.exit(0)
    start = at[0] + 1
looked, matched, spent, cut, last = 0, 0, 0, '-', '-'
for _, name, size in found[start:]:
    if time.monotonic() >= end_at:
        cut = 'time'
        break
    if looked and spent + size > budget:
        cut = 'budget'
        break
    got = opened(os.path.join(folder, name + '.jsonl'))
    before, looked, last = last, looked + 1, name
    if got is None:
        continue
    about = None
    side = opened(os.path.join(folder, name + '.about'))
    if side is not None:
        try:
            raw = os.read(side[0], note_top + 1)
            about = json.loads(raw.decode('utf-8')) if len(raw) <= note_top else None
        except Exception:
            about = None
        os.close(side[0])
        if not isinstance(about, dict):
            about = None
    first, said, late, count = '', [], False, 0
    with os.fdopen(got[0], 'rb') as f:
        while True:
            ln = f.readline(line_top + 1)
            spent += len(ln)
            if not ln.endswith(b'\n'):
                if len(ln) <= line_top:
                    break
                while True:
                    more = f.readline(line_top)
                    spent += len(more)
                    if not more or more.endswith(b'\n'):
                        break
                continue
            count += 1
            if count % 64 == 0 and time.monotonic() >= end_at:
                late = True
                break
            try:
                v = json.loads(ln.decode('utf-8'))
            except Exception:
                continue
            if not isinstance(v, dict) or v.get('t') not in ('user', 'assistant') or not isinstance(v.get('text'), str):
                continue
            text = v['text']
            if not first and v['t'] == 'user' and text.strip():
                first = text.strip()[:first_top]
            if holds(text):
                said.append((v['t'] == 'user', text))
                del said[:-keep]
    if late:
        cut = 'time'
        if looked > 1:
            looked, last = looked - 1, before
            break
    title = about.get('title') if about else None
    where = about.get('cwd') if about else None
    head = (title if isinstance(title, str) and title.strip() else first) + '\n' + (where if isinstance(where, str) else '')
    by_head = holds(head)
    if by_head or said:
        matched += 1
        if matched <= limit:
            say(json.dumps({'name': name, 'bytes': got[1].st_size, 'at': int(got[1].st_mtime), 'about': about, 'first': first, 'head': by_head, 'said': [[u] + part(t) for u, t in reversed(said)]}))
    if late:
        break
say('end %d %d %s %s %d' % (looked, matched, cut, last, start + looked < len(found)))
"#;

/// One saying that holds every word.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    /// Whether the person said it (else the model).
    pub user: bool,
    /// The saying, or the part of it around the first word (at most `SAID_MAX` characters).
    pub text: String,
    /// The part does not begin where the saying does.
    pub cut_before: bool,
    /// The part is the whole saying.
    pub whole: bool,
}

/// One record that holds the words.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub kept: Kept,
    /// Its title and folder hold every word, as the far end judged them.
    pub by_head: bool,
    /// Its sayings that hold every word, the newest first (at most `SAID_KEPT`).
    pub said: Vec<Said>,
}

/// What a search found and how far it looked.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Search {
    /// The first records of the page that hold the words, the newest first (at most the limit asked).
    pub found: Vec<Found>,
    /// How many records were looked at, and how many of them hold the words.
    pub looked: usize,
    pub matched: usize,
    /// What ended the page before the end of the list: `time` or `budget`.
    pub cut: Option<&'static str>,
    /// The last record looked at: the page that follows starts after it.
    pub last: Option<String>,
    /// Records are left after the last one looked at.
    pub more: bool,
}

/// The bounds of one call, which the tests make small.
#[derive(Clone, Copy)]
pub(crate) struct Bounds {
    pub(crate) secs: u64,
    pub(crate) budget: u64,
}

fn said_of(v: &Value) -> Option<Said> {
    let part = v.as_array()?;
    Some(Said { user: part.first()?.as_bool()?, text: part.get(1)?.as_str()?.chars().take(SAID_MAX).collect(), cut_before: part.get(2)?.as_bool()?, whole: part.get(3)?.as_bool()? })
}

fn found_of(line: &str) -> Option<Found> {
    let v: Value = serde_json::from_str(line).ok()?;
    Some(Found { kept: kept_of(&v)?, by_head: v.get("head")?.as_bool()?, said: v.get("said")?.as_array()?.iter().filter_map(said_of).take(SAID_KEPT).collect() })
}

/// The last line of the far end: how many were looked at, how many matched, what cut the page, the last one looked at, whether more are left.
fn ended(mut search: Search, tail: &str) -> Option<Search> {
    let mut parts = tail.split(' ');
    search.looked = parts.next()?.parse().ok()?;
    search.matched = parts.next()?.parse().ok()?;
    search.cut = match parts.next()? {
        "-" => None,
        "time" => Some("time"),
        "budget" => Some("budget"),
        _ => return None,
    };
    search.last = parts.next().filter(|name| valid_record_name(name)).map(str::to_string);
    search.more = parts.next()?.trim() == "1";
    Some(search)
}

/// The records of the kind `kind` kept in the home of `host` that hold every one of `words` (folded already, as `lico-search` folds a query), the newest first:
/// `limit` of them in full, from the record after `after` on. A computer that keeps none answers with none; `record_not_found` when `after` is not there any more.
pub fn find(shared: &Shared, host: &str, kind: &str, words: &[String], limit: usize, after: Option<&str>) -> Result<Search, &'static str> {
    find_within(shared, host, kind, words, limit, after, Bounds { secs: READ_SECS, budget: READ_BUDGET })
}

pub(crate) fn find_within(shared: &Shared, host: &str, kind: &str, words: &[String], limit: usize, after: Option<&str>, bounds: Bounds) -> Result<Search, &'static str> {
    if !valid_record_name(kind) || words.is_empty() || words.iter().any(String::is_empty) || limit == 0 || limit > HITS_MAX || after.is_some_and(|name| !valid_record_name(name)) {
        return Err("bad_request");
    }
    let args = format!("{kind} {NOTE_MAX} {FIRST_MAX} {SAID_MAX} {SAID_KEPT} {} {} {LINE_MAX}", bounds.secs, bounds.budget);
    let line = format!("command -v python3 >/dev/null 2>&1 || {{ echo 'LICO_KEPT err remote_python_missing'; exit 0; }}; exec python3 -I -c {} {args}", shell_quote(FAR));
    let asked = json!({"words": words, "after": after, "limit": limit}).to_string();
    let feed: Feed = Box::new(move |mut pipe| {
        let _ = pipe.write_all(asked.as_bytes()); // a far end that has no python3 ends without reading it
    });
    let (_, said) = run_made(made(shared, host, &line, true, CALL_SECS)?, Some(feed), ANSWER_BYTES, CALL_SECS).map_err(|code| if code == "remote_timeout" { "ssh_unreachable" } else { code })?;
    let mut search = Search::default();
    for line in said.lines() {
        let Some(rest) = line.strip_prefix("LICO_KEPT ") else { continue };
        match rest.split_once(' ') {
            Some(("end", tail)) => return ended(search, tail).ok_or("remote_failed"),
            Some(("err", "remote_python_missing")) => return Err("remote_python_missing"),
            Some(("err", "record_refused")) => return Err("record_refused"),
            Some(("err", "record_not_found")) => return Err("record_not_found"),
            Some(("err", "bad_request")) => return Err("bad_request"),
            Some(("err", _)) => return Err("remote_failed"),
            _ => search.found.extend(found_of(rest)),
        }
    }
    Err("remote_failed") // it ended before its last line: what was named is not known to be all
}

#[cfg(test)]
#[path = "ssh_kept_find_tests.rs"]
mod tests;

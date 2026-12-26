//! The records kept in the home of another computer, named (M30-P02): what `ssh_record` holds one at a time is listed here for a folder, in one bounded call that
//! takes no lock and changes nothing there.
//!
//! The far end is the script `FAR`. It reads the folder `<state>/lico/kept/<kind>` of that user: for each record its size and the time of its last change, the
//! note beside it (`<name>.about`, which the holder of the record writes), and, for a record whose note has no title, the first words the person said, from the
//! first 64 KiB of the record. Only regular files of that user that are closed to everybody else are read, never through a link. A record belongs to the folder
//! its note names (`~` is the home there), or to the home there when it names none.

use serde_json::{Map, Value};

use lico_core::core::Shared;

use crate::ssh_record::{valid_record_name, NOTE_MAX};
use crate::ssh_remote::{made, run_made, shell_quote};

/// The most records one list names; the newest are the ones named.
pub const LIST_MAX: usize = 500;
/// The most characters of the first words of a record.
pub const FIRST_MAX: usize = 200;
const LIST_SECS: u64 = 20;
const LIST_BYTES: usize = 2 * 1024 * 1024;

const FAR: &str = r#"
import json, os, stat, sys
kind, raw, top, note_top, first_top, only = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4]), int(sys.argv[5]), sys.argv[6]
def say(text):
    print('LICO_KEPT ' + text)
home = os.path.expanduser('~')
base = os.environ.get('XDG_STATE_HOME') or os.path.join(home, '.local', 'state')
folder = os.path.join(base, 'lico', 'kept', kind)
def end(more):
    # a home that is not there (not mounted, gone meanwhile) keeps nothing that can be named: that is no "none"
    say('end %d' % more if os.path.isdir(home) else 'err folder_missing')
    sys.exit(0)
def real(path):
    return os.path.realpath(os.path.expanduser(path) if (path == '~' or path.startswith('~/')) else path)
want = None
if raw != '-':
    want = real(raw)
try:
    seen = os.lstat(folder)
except OSError:
    end(0)
if not stat.S_ISDIR(seen.st_mode) or seen.st_uid != os.geteuid() or seen.st_mode & 0o077:
    say('err record_refused')
    sys.exit(0)
def small(path, most):
    try:
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK | os.O_CLOEXEC)
    except OSError:
        return None
    try:
        st = os.fstat(fd)
        if not stat.S_ISREG(st.st_mode) or st.st_uid != os.geteuid() or st.st_mode & 0o077:
            return None
        return st, os.read(fd, most)
    except OSError:
        return None
    finally:
        os.close(fd)
found = []
try:
    names = os.listdir(folder) if only == '-' else [only + '.jsonl']
except OSError:
    say('err remote_failed' if os.path.isdir(home) else 'err folder_missing')
    sys.exit(0)
for fn in names:
    if not fn.endswith('.jsonl'):
        continue
    name = fn[:-6]
    got = small(os.path.join(folder, fn), 65536)
    if got is None:
        continue
    about = None
    side = small(os.path.join(folder, name + '.about'), note_top + 1)
    if side is not None and len(side[1]) <= note_top:
        try:
            about = json.loads(side[1].decode('utf-8'))
        except Exception:
            about = None
        if not isinstance(about, dict):
            about = None
    where = about.get('cwd') if about else None
    place = real(where if isinstance(where, str) and (where.startswith('/') or where == '~' or where.startswith('~/')) else home)
    if want is not None and place != want:
        continue
    found.append((int(got[0].st_mtime), name, got[0].st_size, about, got[1]))
found.sort(key=lambda f: (f[0], f[1]), reverse=True)
for at, name, size, about, head in found[:top]:
    first = ''
    title = about.get('title') if about else None
    if not (isinstance(title, str) and title.strip()):
        for ln in head.split(b'\n')[:-1][:50]:
            try:
                v = json.loads(ln)
            except Exception:
                continue
            if isinstance(v, dict) and v.get('t') == 'user' and isinstance(v.get('text'), str) and v['text'].strip():
                first = v['text'].strip()[:first_top]
                break
    say(json.dumps({'name': name, 'bytes': size, 'at': at, 'about': about, 'first': first}))
end(len(found) > top)
"#;

/// One record kept there.
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    /// The name of the record: the number of the session that made it.
    pub name: String,
    pub bytes: u64,
    /// The time of its last change there, in seconds.
    pub changed_at: u64,
    /// The note its holder wrote beside it, as it is: nothing of it is checked here.
    pub about: Option<Map<String, Value>>,
    /// The first words the person said, when the note has no title (at most `FIRST_MAX` characters).
    pub first: String,
}

/// What a list found: the newest records, and whether more than `LIST_MAX` were there.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Listed {
    pub kept: Vec<Kept>,
    pub left_out: bool,
}

fn one(line: &str) -> Option<Kept> {
    kept_of(&serde_json::from_str(line).ok()?)
}

/// A record as the far end names it (the search of `ssh_kept_find` names its hits the same way): none when its name is no name of a record.
pub(crate) fn kept_of(v: &Value) -> Option<Kept> {
    let name = v.get("name")?.as_str().filter(|n| valid_record_name(n))?.to_string();
    let first: String = v.get("first").and_then(Value::as_str).unwrap_or("").chars().take(FIRST_MAX).collect();
    Some(Kept { name, bytes: v.get("bytes")?.as_u64()?, changed_at: v.get("at")?.as_u64()?, about: v.get("about").and_then(Value::as_object).cloned(), first })
}

/// The records of the kind `kind` kept in the home of `host`: those of the folder `cwd` there (`~` is the home), or all of them with no folder. A computer
/// that keeps none answers with none. Bounded in time, in the number of records and in what is read of each.
pub fn list(shared: &Shared, host: &str, kind: &str, cwd: Option<&str>) -> Result<Listed, &'static str> {
    if cwd.is_some_and(|c| !lico_util::shape::valid_path_shape(c) || !(c == "~" || c.starts_with("~/") || c.starts_with('/'))) {
        return Err("bad_request");
    }
    asked(shared, host, kind, cwd.unwrap_or("-"), "-")
}

/// The one record `name` of the kind `kind` there, whatever its folder: none when it is not there (or is not a file this reads).
pub fn one_of(shared: &Shared, host: &str, kind: &str, name: &str) -> Result<Option<Kept>, &'static str> {
    if !valid_record_name(name) {
        return Err("bad_request");
    }
    Ok(asked(shared, host, kind, "-", name)?.kept.pop())
}

fn asked(shared: &Shared, host: &str, kind: &str, cwd: &str, only: &str) -> Result<Listed, &'static str> {
    if !valid_record_name(kind) {
        return Err("bad_request");
    }
    let args = format!("{kind} {} {LIST_MAX} {NOTE_MAX} {FIRST_MAX} {only}", shell_quote(cwd));
    let line = format!("command -v python3 >/dev/null 2>&1 || {{ echo 'LICO_KEPT err remote_python_missing'; exit 0; }}; exec python3 -I -c {} {args}", shell_quote(FAR));
    let (_, said) = run_made(made(shared, host, &line, false, LIST_SECS)?, None, LIST_BYTES, LIST_SECS).map_err(|code| if code == "remote_timeout" { "ssh_unreachable" } else { code })?;
    let mut listed = Listed::default();
    for line in said.lines() {
        let Some(rest) = line.strip_prefix("LICO_KEPT ") else { continue };
        match rest.split_once(' ') {
            Some(("end", more)) => {
                listed.left_out = more.trim() == "1";
                return Ok(listed);
            }
            Some(("err", "remote_python_missing")) => return Err("remote_python_missing"),
            Some(("err", "record_refused")) => return Err("record_refused"),
            Some(("err", "folder_missing")) => return Err("folder_missing"),
            Some(("err", _)) => return Err("remote_failed"),
            _ => listed.kept.extend(one(rest)),
        }
    }
    Err("remote_failed") // it ended before its last line: what was named is not known to be all
}

#[cfg(test)]
#[path = "ssh_kept_tests.rs"]
mod tests;

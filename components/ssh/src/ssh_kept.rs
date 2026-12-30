//! The records kept in the home of another computer, named (M30-P02): what `ssh_record` holds one at a time is listed here for a folder, in one bounded call that
//! takes no lock and changes nothing there.
//!
//! The far end is `lico-far kept`. It reads the folder `<state>/lico/kept/<kind>` of that user: for each record its size and the time of its last change, the
//! note beside it (`<name>.about`, which the holder of the record writes), and, for a record whose note has no title, the first words the person said, from the
//! first 64 KiB of the record. Only regular files of that user that are closed to everybody else are read, never through a link. A record belongs to the folder
//! its note names (`~` is the home there), or to the home there when it names none.

use serde_json::{Map, Value};

use lico_core::core::Shared;

use crate::ssh_record::{valid_record_name, NOTE_MAX};
use crate::far;

/// The most records one list names; the newest are the ones named.
pub const LIST_MAX: usize = 500;
/// The most characters of the first words of a record.
pub const FIRST_MAX: usize = 200;
const LIST_SECS: u64 = 20;
const LIST_BYTES: usize = 2 * 1024 * 1024;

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
    let (top, note, first) = (LIST_MAX.to_string(), NOTE_MAX.to_string(), FIRST_MAX.to_string());
    let (_, said) = far::ask(shared, host, &["kept", kind, cwd, &top, &note, &first, only], None, LIST_BYTES, LIST_SECS)?;
    let mut listed = Listed::default();
    for line in said.lines() {
        let Some(rest) = line.strip_prefix("LICO_KEPT ") else { continue };
        match rest.split_once(' ') {
            Some(("end", more)) => {
                listed.left_out = more.trim() == "1";
                return Ok(listed);
            }
            Some(("err", "record_refused")) => return Err("record_refused"),
            Some(("err", "folder_missing")) => return Err("folder_missing"),
            Some(("err", _)) => return Err("remote_failed"),
            _ => listed.kept.extend(one(rest)),
        }
    }
    Err("remote_failed") // it ended before its last line: what was named is not known to be all
}

#[cfg(test)]
#[path = "../../../tests/components/ssh/unit/ssh_kept_tests.rs"]
mod tests;

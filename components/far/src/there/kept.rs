//! The list of the conversation records kept there. It takes no lock and changes nothing. Only regular files of this user that are closed to everybody else are read, never
//! through a link. A record belongs to the folder its note names, or to the home when it names none.

use std::fs::Metadata;
use std::io::Read;
use lico_os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use super::paths::{clip, closed, expanded, home, kept_folder, names, open_regular, real};
use super::say;

/// How much of a record is read for the first words of the person, and how many of its lines.
const HEAD_BYTES: usize = 64 * 1024;
const HEAD_LINES: usize = 50;

fn kept(line: &str) {
    say(&format!("LICO_KEPT {line}"));
}

/// The last line. A home that is not there (not mounted, gone meanwhile) keeps nothing that can be named: that is no "none".
fn end(more: bool) {
    if home().is_dir() { kept(&format!("end {}", u8::from(more))) } else { kept("err folder_missing") }
}

/// The beginning of a file this may read.
pub(super) fn small(path: &Path, most: usize) -> Option<(Metadata, Vec<u8>)> {
    let (file, meta) = open_regular(path).ok()?.filter(|(_, meta)| closed(meta))?;
    let mut data = Vec::new();
    file.take(most as u64).read_to_end(&mut data).ok()?;
    Some((meta, data))
}

/// The note beside a record, when it is one: a JSON object of at most `most` bytes.
pub(super) fn note(record: &Path, most: usize) -> Option<Map<String, Value>> {
    let (_, data) = small(&record.with_extension("about"), most + 1)?;
    if data.len() > most {
        return None;
    }
    serde_json::from_slice(&data).ok()
}

/// The title of a note, when it has one.
pub(super) fn title(about: Option<&Map<String, Value>>) -> Option<&str> {
    about?.get("title")?.as_str().filter(|t| !t.trim().is_empty())
}

fn place(folder: Option<&str>) -> PathBuf {
    let named = folder.filter(|f| f.starts_with('/') || *f == "~" || f.starts_with("~/"));
    real(&named.map_or_else(home, expanded))
}

fn first_words(head: &[u8], most: usize) -> String {
    let whole = head.iter().rposition(|b| *b == b'\n').map_or(&[][..], |end| &head[..end]);
    let said = whole.split(|b| *b == b'\n').take(HEAD_LINES).find_map(|line| {
        let v: Value = serde_json::from_slice(line).ok()?;
        let text = v.get("text")?.as_str()?.trim();
        (v.get("t")?.as_str()? == "user" && !text.is_empty()).then(|| clip(text, most).to_string())
    });
    said.unwrap_or_default()
}

struct Record {
    at: i64,
    name: String,
    bytes: u64,
    about: Option<Map<String, Value>>,
    head: Vec<u8>,
}

/// Names the newest `top` records of the folder `wanted` (`-`: of every folder), or the one record `only` (`-`: all of them).
pub fn list(kind: &str, wanted: &str, top: usize, note_most: usize, first_most: usize, only: &str) {
    let folder = kept_folder(kind);
    let wanted = (wanted != "-").then(|| real(&expanded(wanted)));
    let Ok(seen) = std::fs::symlink_metadata(&folder) else { return end(false) };
    if !seen.is_dir() || !closed(&seen) {
        return kept("err record_refused");
    }
    let files = if only == "-" { names(&folder) } else { Ok(vec![format!("{only}.jsonl")]) };
    let Ok(files) = files else {
        return kept(if home().is_dir() { "err remote_failed" } else { "err folder_missing" });
    };
    let mut found = Vec::new();
    for file in files {
        let Some(name) = file.strip_suffix(".jsonl") else { continue };
        let path = folder.join(&file);
        let Some((meta, head)) = small(&path, HEAD_BYTES) else { continue };
        let about = note(&path, note_most);
        let its = about.as_ref().and_then(|a| a.get("cwd")).and_then(Value::as_str);
        if wanted.as_ref().is_some_and(|w| *w != place(its)) {
            continue;
        }
        found.push(Record { at: meta.mtime(), name: name.to_string(), bytes: meta.len(), about, head });
    }
    found.sort_by(|a, b| (b.at, &b.name).cmp(&(a.at, &a.name)));
    for r in found.iter().take(top) {
        let first = if title(r.about.as_ref()).is_some() { String::new() } else { first_words(&r.head, first_most) };
        kept(&json!({"name": r.name, "bytes": r.bytes, "at": r.at, "about": r.about, "first": first}).to_string());
    }
    end(found.len() > top);
}

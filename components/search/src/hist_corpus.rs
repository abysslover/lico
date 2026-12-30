//! The conversations of this machine, kept as FM-indexes in units of a fixed size of text, and what they tell without a conversation being read (`M25-P28c-4b`).
//!
//! The owner's idea of 2026-12-02: cut the history into units of one size and index each unit, so that a Bot learns quickly whether a thing was ever said, and only then reads the few conversations that may
//! hold it. The unit is a size of said text, not of archive bytes (333 MiB of said text lie in 92 GiB of records, a share that differs twentyfold between the programs); the study of the sizes is in the plan,
//! and 32 MiB is the default. A conversation is one document: its sayings (what the Chats list's own reader gives, each redacted and folded as the judge of `bot.find` matches it), one to a line. A unit is one
//! `Fm` in a file of the state folder; a manifest says which conversation is in which unit, with the size and the time of change of its record as they were when it was read. As for the files of a folder
//! (`bot_corpus`) the index NEVER answers: it only tells which conversations cannot hold every word, so that they are not read; every other conversation is read and judged as before, so that the answer of a
//! search with the index equals the answer without it, whatever the index holds (a unit that is cut, changed or missing covers nothing). A conversation that is not in the manifest, or whose record is no
//! longer the one in it, is not covered and is read as before.
//!
//! Units are filled oldest first. A unit that reaches its size is **sealed** and never changed; the rest go in the one **open** unit, which a build makes again (its texts are kept in a side file, so that only
//! the conversations that are new or changed are read again). A conversation that changed after its unit was sealed is put in the open unit whole; the old entry stays where it is and never matches again,
//! because its record's size and time are not the conversation's now. A conversation whose text is longer than `DOC_BYTES`, or that could not be read, is in the table with no text (`Big`): it is never ruled out.
//! One whose record is longer than a search opens and could not be cut into pieces (`Long`: the program refused it as too long) is in the table with no text as well, and a search does not try it again while its
//! record is the one the table holds (the read that would be made is the one that failed).
//! A record longer than a search opens, up to `BIG_FILE`, is cut by its own bytes into pieces of 32 MiB (`M25-P28e`, `hist_pieces`): the build reads it once as a stream, each piece is a document of its own with the
//! text said in it (`Piece`), so that every saying of the record can be told from the index; the index can rule out a piece, and a search the index names pieces for reads those pieces and no others, inside a budget
//! of bytes (a search never reads a conversation, however long its record, that the index says cannot hold every word).
//!
//! The words of a query are counted in a unit, and the conversations that hold the two or three rarest are the ones left in (the sets are cut across); a word with more than `MAX_ROWS` places in the unit is
//! too common to tell its conversations apart and is passed over; a unit where no word can be told is left in whole. A unit is opened once for the life of the process (the file is mapped and checked whole,
//! its checksum and every field), and let go of by this process after each use (`Mapped::release`), so that the host's own share of memory stays small while the pages stay in the page cache.
//!
//! The state folder holds `hist_index/manifest` (plain text, replaced whole by a rename), the units `u<stamp>k<n>.fm` (never changed after they are written) and `open.txt` (the texts of the open unit).
//! A manifest that is not whole, a unit that is not the one the manifest says (length, checksum, number of documents, runs of pieces) and a side file that is not the open unit's are refused. This file is a leaf: it
//! names `bot_find`, `bot_corpus` (its way of writing a file), `fmindex` and `hist_pieces`, four leaves, and no session and no lock of the host.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use lico_os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use crate::bot_find::{self, Terms};
use lico_fmindex::{Fm, Mapped};
use crate::hist_pieces::{self, Pieces};

/// The places of a word that are walked back to their conversations; a word with more places than this is too common to narrow a unit.
pub const MAX_ROWS: usize = 16_384;

/// A file written whole and owner-only (0600): to a temporary file that is synced, then renamed over the name, so that a reader sees the old file or the new one and a crash leaves one of them.
fn write_private(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), &'static str> {
    let temporary = dir.join(format!("{name}.tmp"));
    let mut out = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&temporary).map_err(|_| "settings_failed")?;
    out.write_all(bytes).and_then(|()| out.sync_all()).map_err(|_| "settings_failed")?;
    drop(out);
    std::fs::rename(&temporary, dir.join(name)).map_err(|_| "settings_failed")
}

/// The text of a unit that is full, at most (a unit may pass it by one conversation), and the longest text of one conversation that is indexed.
pub const UNIT_BYTES: usize = 32 << 20;
pub const DOC_BYTES: usize = 8 << 20;
/// The most said text of one conversation that a build takes into a unit, and that a search reads of it when the index says it may hold every word: the newest of it. It leaves room under `DOC_BYTES` for the
/// newline that ends each saying and for the characters that grow when they are folded.
pub const READ_BYTES: usize = DOC_BYTES - DOC_BYTES / 8;
/// How many of the rarest words of a query tell the conversations apart in a unit.
pub const NARROW_WORDS: usize = 3;
const DIR: &str = "hist_index";
const MANIFEST: &str = "manifest";
const OPEN_TEXT: &str = "open.txt";
/// Of every thousand pages of a unit, how many must be in the page cache for a search to touch it (`in_memory`).
const WARM_PERMILLE: u32 = 900;
/// What a manifest may be: its bytes, the units and the conversations in it.
pub const MANIFEST_BYTES: u64 = 64 << 20;
pub const MAX_UNITS: usize = 1024;
pub const MAX_DOCS: usize = 2_000_000;
/// The side file of the open unit holds its texts, so at most this.
pub const OPEN_TEXT_BYTES: u64 = 2 * UNIT_BYTES as u64;
const MAGIC: &str = "lico-hist-index 4";
const PREV_MAGIC: &str = "lico-hist-index 3";
const TEXT_MAGIC: &str = "lico-hist-text 1";
/// The end of the side file: `sum `, sixteen hexadecimal digits and a newline.
const TRAILER: usize = 21;

/// What a conversation's record was when its text was read: the handle the host names it by, and the size and the time of change (nanoseconds) of the record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub handle: String,
    pub size: u64,
    pub mtime_ns: i64,
}

/// Whether the index holds the text of a conversation or only its place in the table: `Big` has none and is read as before, `Long` has none because its record is longer than a search opens and could not be cut,
/// which is not tried again. A `Piece` is one document of a record longer than a search opens, cut by its own bytes (`M25-P28e`, `hist_pieces`): piece `k` of `of`, with the text said in it (`text`), or with none
/// when it said more than the index takes of it (it is then never ruled out and is read when it is wanted).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Big,
    Long,
    Piece { k: u8, of: u8, text: bool },
}

impl Kind {
    /// The word of a manifest line for this kind.
    fn token(self) -> String {
        match self {
            Kind::Text => "t".into(),
            Kind::Big => "b".into(),
            Kind::Long => "l".into(),
            Kind::Piece { k, of, text } => hist_pieces::token(k, of, text),
        }
    }

    /// Whether the index holds the text of a conversation of this kind (and so can rule it out).
    pub fn has_text(self) -> bool {
        matches!(self, Kind::Text | Kind::Piece { text: true, .. })
    }
}

/// A conversation of a unit, in the order the `Fm` has the documents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Doc {
    pub stamp: Stamp,
    pub kind: Kind,
}

/// A file of the state folder that holds an `Fm` of some conversations: its name, its length and checksum (the last eight bytes of it), whether it is sealed, and the conversations in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    pub name: String,
    pub bytes: u64,
    pub sum: u64,
    pub sealed: bool,
    pub docs: Vec<Doc>,
}

/// What the index of the conversations is: the units (the sealed ones in the order they were made, the open one last), when it was made (seconds), and how many conversations the last build left out for a
/// reason it cannot mend now (one that changed while it was read), so that a search does not take them for new.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub built: u64,
    pub left: usize,
    pub units: Vec<Unit>,
}

/// A handle as a line of a manifest names it: no blank and no control character.
pub fn handle_ok(handle: &str) -> bool {
    !handle.is_empty() && handle.len() <= 200 && !handle.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// A unit name this file makes: `u`, lower case letters and digits, `.fm`.
fn name_ok(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".fm") else { return false };
    name.len() <= 40 && stem.starts_with('u') && stem.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

impl Manifest {
    /// How many conversations the units hold (one that was entered again counts at each place).
    pub fn docs(&self) -> usize {
        self.units.iter().map(|u| u.docs.len()).sum()
    }

    /// The manifest as the text that is written: none when a handle holds a blank or a control character (a line could not tell it).
    pub fn render(&self) -> Option<String> {
        let mut out = format!("{MAGIC}\nbuilt {}\nleft {}\n", self.built, self.left);
        for unit in &self.units {
            out.push_str(&format!("unit {} {} {:016x} {} {}\n", unit.name, unit.bytes, unit.sum, if unit.sealed { "sealed" } else { "open" }, unit.docs.len()));
            for doc in &unit.docs {
                if !handle_ok(&doc.stamp.handle) {
                    return None;
                }
                out.push_str(&format!("d {} {} {} {}\n", doc.kind.token(), doc.stamp.size, doc.stamp.mtime_ns, doc.stamp.handle));
            }
        }
        out.push_str(&format!("end {} {}\n", self.units.len(), self.docs()));
        Some(out)
    }

    /// The manifest a text is, or none when it is not whole and exactly as `render` makes it: the lines in their order, every count as it says, a name of the shape this file makes told once, at most one open
    /// unit and that the last, the pieces of a record in whole runs. What a person edited by hand is refused the same.
    pub fn parse(text: &str) -> Option<Manifest> {
        Self::parse_magic(text, MAGIC)
    }

    /// Parse a manifest of the previous format (`lico-hist-index 3`) so an upgrade can reuse valid sealed text/piece units while invalidating and re-reading old `b`/`l` entries (`M33-P32`).
    pub fn parse_legacy(text: &str) -> Option<Manifest> {
        Self::parse_magic(text, PREV_MAGIC)
    }

    fn parse_magic(text: &str, magic: &str) -> Option<Manifest> {
        let mut lines = text.strip_suffix('\n')?.split('\n');
        if lines.next()? != magic {
            return None;
        }
        let built = lines.next()?.strip_prefix("built ")?.parse().ok()?;
        let left = lines.next()?.strip_prefix("left ")?.parse().ok()?;
        let mut units: Vec<Unit> = Vec::new();
        let (mut want, mut total) = (0usize, 0usize);
        loop {
            let line = lines.next()?;
            if let Some(rest) = line.strip_prefix("end ") {
                let (count, docs) = rest.split_once(' ')?;
                let whole = want == 0 && lines.next().is_none() && count.parse::<usize>().ok()? == units.len() && docs.parse::<usize>().ok()? == total && units.iter().all(|u| hist_pieces::runs_whole(&u.docs));
                return whole.then_some(Manifest { built, left, units });
            }
            if let Some(rest) = line.strip_prefix("unit ") {
                let mut part = rest.split(' ');
                let (name, bytes, sum) = (part.next()?, part.next()?.parse().ok()?, u64::from_str_radix(part.next()?, 16).ok()?);
                let sealed = match part.next()? {
                    "sealed" => true,
                    "open" => false,
                    _ => return None,
                };
                let count: usize = part.next()?.parse().ok()?;
                let new = want == 0 && part.next().is_none() && name_ok(name) && units.len() < MAX_UNITS && units.last().is_none_or(|u| u.sealed) && !units.iter().any(|u| u.name == name);
                // the count is looked at before it is added and before a place is made for it: a count can neither overflow the sum nor ask for more than a manifest may hold
                if !new || count > MAX_DOCS - total {
                    return None;
                }
                total += count;
                want = count;
                units.push(Unit { name: name.to_string(), bytes, sum, sealed, docs: Vec::with_capacity(count) });
                continue;
            }
            let mut part = line.strip_prefix("d ")?.splitn(4, ' ');
            let kind = match part.next()? {
                "t" => Kind::Text,
                "b" => Kind::Big,
                "l" => Kind::Long,
                other => hist_pieces::parse_token(other)?,
            };
            let (size, mtime_ns, handle) = (part.next()?.parse().ok()?, part.next()?.parse().ok()?, part.next()?);
            if want == 0 || !handle_ok(handle) {
                return None;
            }
            units.last_mut()?.docs.push(Doc { stamp: Stamp { handle: handle.to_string(), size, mtime_ns }, kind });
            want -= 1;
        }
    }
}

/// The folder of the index inside the state folder.
pub fn dir(state: &Path) -> PathBuf {
    state.join(DIR)
}

/// The folder of the index, made owner-only (0700) when it is not there.
pub fn make_dir(state: &Path) -> Result<PathBuf, &'static str> {
    let dir = dir(state);
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).map_err(|_| "settings_failed")?;
    Ok(dir)
}

/// The manifest of the index: none when there is none, when it is not a plain file, when it is over `MANIFEST_BYTES` or not whole.
pub fn load(state: &Path) -> Option<Manifest> {
    load_within(state, MANIFEST_BYTES)
}

/// The manifest of the index, accepting both the current format (`legacy = false`) and the previous format (`legacy = true`) for zero-downtime migration of old `b`/`l` entries (`M33-P32`).
pub fn load_any(state: &Path) -> Option<(Manifest, bool)> {
    load_any_within(state, MANIFEST_BYTES)
}

/// `load` with the bound of the size as an argument (the tests put it where a small manifest is over it).
fn load_within(state: &Path, bound: u64) -> Option<Manifest> {
    let path = dir(state).join(MANIFEST);
    std::fs::symlink_metadata(&path).ok().filter(|m| m.file_type().is_file() && m.len() <= bound)?;
    Manifest::parse(&std::fs::read_to_string(&path).ok()?)
}

fn load_any_within(state: &Path, bound: u64) -> Option<(Manifest, bool)> {
    let path = dir(state).join(MANIFEST);
    std::fs::symlink_metadata(&path).ok().filter(|m| m.file_type().is_file() && m.len() <= bound)?;
    let text = std::fs::read_to_string(&path).ok()?;
    if let Some(m) = Manifest::parse(&text) {
        return Some((m, false));
    }
    Manifest::parse_legacy(&text).map(|m| (m, true))
}

/// The manifest, written (it is what makes the units of a build count: they are written before it).
pub fn store(dir: &Path, manifest: &Manifest) -> Result<(), &'static str> {
    write_private(dir, MANIFEST, manifest.render().ok_or("handle_not_plain")?.as_bytes())
}

/// Take the index out of the state folder: none is left, and an index that was not there is no error. The host does it when its store of what was said has every conversation (`lico-said`, M33-P52).
pub fn forget(state: &Path) {
    let dir = dir(state);
    locked().retain(|(key, _)| key.0 != dir);
    let _ = std::fs::remove_dir_all(dir);
}

/// How many units of the folder `dir` this process has open (the tests ask how far a build or a warm-up went).
#[cfg(any(test, feature = "testing"))]
pub fn opened_in(dir: &Path) -> usize {
    locked().iter().filter(|(key, _)| key.0 == dir).count()
}

/// Remove the files of the folder that the manifest does not name: units of a build that did not end, a temporary file, the units an older manifest named, and the side file when no unit is open. Names
/// that are no unit's are left alone.
pub fn sweep(dir: &Path, manifest: Option<&Manifest>) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    for entry in read.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let listed = manifest.is_some_and(|m| m.units.iter().any(|u| u.name == name));
        let open_there = manifest.is_some_and(|m| m.units.iter().any(|u| !u.sealed));
        if (name_ok(&name) && !listed) || name.ends_with(".tmp") || (name == OPEN_TEXT && !open_there) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// For each conversation of the list now, the (unit, document) that holds its text as it is now: the same handle with the same size and the same time of change (the first piece, for a record that is cut). None
/// for one that is new, or whose record was written since (an entry of an older record stays in its unit and is never found).
pub fn cover(manifest: &Manifest, wanted: &[Stamp]) -> Vec<Option<(usize, usize)>> {
    cover_usable(manifest, wanted, false)
}

/// `cover`, optionally excluding legacy `Big`/`Long` entries (`skip_unindexed = true`) so an upgrade from a previous manifest format re-reads them automatically under the new reader rules (`M33-P32`).
pub fn cover_usable(manifest: &Manifest, wanted: &[Stamp], skip_unindexed: bool) -> Vec<Option<(usize, usize)>> {
    let mut place: HashMap<(&str, u64, i64), (usize, usize)> = HashMap::new();
    for (u, unit) in manifest.units.iter().enumerate() {
        for (d, doc) in unit.docs.iter().enumerate().filter(|(_, doc)| !hist_pieces::is_later(doc)) {
            if skip_unindexed && matches!(doc.kind, Kind::Big | Kind::Long) {
                continue;
            }
            place.insert((&doc.stamp.handle, doc.stamp.size, doc.stamp.mtime_ns), (u, d));
        }
    }
    wanted.iter().map(|s| place.get(&(s.handle.as_str(), s.size, s.mtime_ns)).copied()).collect()
}

/// The text of a conversation as the index holds it: each saying redacted and folded exactly as the judge matches it (`bot_find::redact`, then `bot_find::fold`), one to a line (a word holds no
/// newline, so a word that is in the text is in a saying), a NUL made a newline too (no word holds one, so it cuts a match as it does in the judge). None when the text is longer than `DOC_BYTES`.
pub fn doc_text<'a>(sayings: impl IntoIterator<Item = &'a str>) -> Option<Vec<u8>> {
    let mut out: Vec<u8> = Vec::new();
    for said in sayings {
        out.extend_from_slice(bot_find::fold(&bot_find::redact(said)).as_bytes());
        out.push(b'\n');
        if out.len() > DOC_BYTES {
            return None;
        }
    }
    out.iter_mut().filter(|b| **b == 0).for_each(|b| *b = b'\n');
    Some(out)
}

/// The conversations that go into one unit, with their texts, until the unit is full.
pub struct Packer {
    cap: usize,
    docs: Vec<Doc>,
    texts: Vec<Vec<u8>>,
    bytes: usize,
}

impl Packer {
    /// A unit that is full at `cap` bytes of text (one more conversation than that may be in it).
    pub fn new(cap: usize) -> Packer {
        Packer { cap, docs: Vec::new(), texts: Vec::new(), bytes: 0 }
    }

    /// Put a conversation in: with its text, or with none (`Big`: it is in the table and never ruled out).
    pub fn push(&mut self, stamp: Stamp, text: Option<Vec<u8>>) {
        let (kind, text) = match text {
            Some(text) if text.len() <= DOC_BYTES => (Kind::Text, text),
            _ => (Kind::Big, Vec::new()),
        };
        self.bytes += text.len() + 1;
        self.docs.push(Doc { stamp, kind });
        self.texts.push(text);
    }

    /// Put in a conversation whose record is longer than a search opens: no text (it is not counted), and a search does not read it again.
    pub fn push_long(&mut self, stamp: Stamp) {
        self.bytes += 1;
        self.docs.push(Doc { stamp, kind: Kind::Long });
        self.texts.push(Vec::new());
    }

    /// Put in a conversation whose record is longer than a search opens and was cut into pieces (`M25-P28e`): a document for each piece, in the order of the pieces, with the text of the piece or with none
    /// (`hist_pieces::bound` says which pieces keep theirs). None, or more pieces than a record has, is `Long`.
    pub fn push_pieces(&mut self, stamp: Stamp, texts: Vec<Option<Vec<u8>>>) {
        if texts.is_empty() || texts.len() > hist_pieces::MAX_PIECES {
            return self.push_long(stamp);
        }
        let of = texts.len() as u8;
        for (k, text) in hist_pieces::bound(texts).into_iter().enumerate() {
            let kind = Kind::Piece { k: k as u8, of, text: text.is_some() };
            let text = text.unwrap_or_default();
            self.bytes += text.len() + 1;
            self.docs.push(Doc { stamp: stamp.clone(), kind });
            self.texts.push(text);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    pub fn full(&self) -> bool {
        self.bytes >= self.cap
    }

    /// The conversations in it, in the order they were put in.
    #[cfg(any(test, feature = "testing"))]
    pub fn docs(&self) -> &[Doc] {
        &self.docs
    }

    /// Write what is in it as a unit and empty it: the file `u<stamp>k<n>.fm`, and for an open unit the side file of its texts. `sealed` says which kind it is.
    pub fn flush(&mut self, dir: &Path, stamp: u64, n: usize, sealed: bool) -> Result<Unit, &'static str> {
        let fm = Fm::build(&self.texts)?;
        let image = fm.as_bytes();
        let sum = u64::from_le_bytes(image[image.len() - 8..].try_into().map_err(|_| "settings_failed")?);
        let name = format!("u{stamp:x}k{n:x}.fm");
        write_private(dir, &name, image)?;
        let unit = Unit { name, bytes: image.len() as u64, sum, sealed, docs: std::mem::take(&mut self.docs) };
        if !sealed {
            write_open_text(dir, &unit, &self.texts)?;
        }
        self.texts.clear();
        self.bytes = 0;
        Ok(unit)
    }
}

/// The texts of the open unit, in a file of their own: its name, the number of them, then each as its length, a newline and its bytes, then the checksum of all that. A build that makes the unit again reads
/// the texts of the conversations that did not change from here and not from their records.
fn write_open_text(dir: &Path, unit: &Unit, texts: &[Vec<u8>]) -> Result<(), &'static str> {
    let mut out: Vec<u8> = Vec::new();
    out.try_reserve_exact(texts.iter().map(|t| t.len() + 12).sum::<usize>() + 128).map_err(|_| "alloc_failed")?;
    out.extend_from_slice(format!("{TEXT_MAGIC}\nunit {} {}\n", unit.name, texts.len()).as_bytes());
    for text in texts {
        out.extend_from_slice(format!("{}\n", text.len()).as_bytes());
        out.extend_from_slice(text);
    }
    let sum = lico_fmindex::checksum(&out);
    out.extend_from_slice(format!("sum {sum:016x}\n").as_bytes());
    write_private(dir, OPEN_TEXT, &out)
}

/// The line of `body` that begins at `at` (without its newline), and `at` moved past it: none when no newline ends it.
fn take_line<'a>(body: &'a [u8], at: &mut usize) -> Option<&'a [u8]> {
    let end = *at + body.get(*at..)?.iter().position(|&b| b == b'\n')?;
    let line = &body[*at..end];
    *at = end + 1;
    Some(line)
}

/// The texts of the open unit `unit`, one for each of its conversations: none when the side file is missing, is not whole, is not the unit's or does not have as many texts as the unit has conversations.
pub fn read_open_text(dir: &Path, unit: &Unit) -> Option<Vec<Vec<u8>>> {
    read_open_text_within(dir, unit, OPEN_TEXT_BYTES)
}

/// `read_open_text` with the bound of the size as an argument (the tests put it where a small side file is over it).
fn read_open_text_within(dir: &Path, unit: &Unit, bound: u64) -> Option<Vec<Vec<u8>>> {
    let path = dir.join(OPEN_TEXT);
    let file = std::fs::OpenOptions::new().read(true).custom_flags(bot_find::O_NOFOLLOW).open(&path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.file_type().is_file() || meta.len() > bound || meta.len() < TRAILER as u64 {
        return None;
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(bound + 1).read_to_end(&mut bytes).ok()?;
    let (body, trailer) = bytes.split_at(bytes.len().checked_sub(TRAILER)?);
    let sum = u64::from_str_radix(std::str::from_utf8(trailer.strip_prefix(b"sum ")?.strip_suffix(b"\n")?).ok()?, 16).ok()?;
    if sum != lico_fmindex::checksum(body) {
        return None;
    }
    let mut at = 0usize;
    if take_line(body, &mut at)? != TEXT_MAGIC.as_bytes() || take_line(body, &mut at)? != format!("unit {} {}", unit.name, unit.docs.len()).as_bytes() {
        return None;
    }
    let mut texts = Vec::with_capacity(unit.docs.len());
    for doc in &unit.docs {
        let len: usize = std::str::from_utf8(take_line(body, &mut at)?).ok()?.parse().ok()?;
        let end = at.checked_add(len)?;
        let text = body.get(at..end)?;
        if !doc.kind.has_text() && !text.is_empty() {
            return None;
        }
        texts.push(text.to_vec());
        at = end;
    }
    (at == body.len()).then_some(texts)
}

/// The folder, the name, the length, the checksum and the number of conversations the manifest says: a manifest that says another number of conversations for the same file is another key, and is checked.
type Key = (PathBuf, String, u64, u64, usize);

/// The units that were opened in this process: a unit is checked whole when it is opened, and not again (a unit of the manifest never changes; its name is made of the time of its build).
static OPENED: Mutex<Vec<(Key, Arc<Fm<Mapped>>)>> = Mutex::new(Vec::new());

fn locked() -> MutexGuard<'static, Vec<(Key, Arc<Fm<Mapped>>)>> {
    OPENED.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The unit of a manifest as an index, or none when the file is not the one the manifest says: a plain file (a link is not followed) of the length it says, whole by the checks of `Fm::open`, with the
/// checksum it says and as many documents as the manifest lists. The pages the check touched are let go of at once.
fn open_unit(dir: &Path, unit: &Unit) -> Option<Fm<Mapped>> {
    let file = std::fs::OpenOptions::new().read(true).custom_flags(bot_find::O_NOFOLLOW).open(dir.join(&unit.name)).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.file_type().is_file() || meta.len() != unit.bytes || unit.bytes < 8 {
        return None;
    }
    let fm = Fm::open(Mapped::open(&file).ok()?).ok()?;
    let image = fm.as_bytes();
    let right = u64::from_le_bytes(image[image.len() - 8..].try_into().ok()?) == unit.sum && fm.docs() == unit.docs.len();
    fm.image().release();
    right.then_some(fm)
}

/// The unit, opened now or in an earlier search of this process.
fn opened(dir: &Path, unit: &Unit) -> Option<Arc<Fm<Mapped>>> {
    let key: Key = (dir.to_path_buf(), unit.name.clone(), unit.bytes, unit.sum, unit.docs.len());
    if let Some((_, fm)) = locked().iter().find(|(k, _)| *k == key) {
        return Some(fm.clone());
    }
    let fm = Arc::new(open_unit(dir, unit)?);
    let mut all = locked();
    if !all.iter().any(|(k, _)| *k == key) {
        all.push((key, fm.clone()));
    }
    Some(fm)
}

/// Let go of the units of this folder that the manifest no longer names (an index that was made again replaced them).
fn forget_unlisted(dir: &Path, manifest: &Manifest) {
    locked().retain(|(key, _)| key.0 != dir || manifest.units.iter().any(|u| u.name == key.1 && u.bytes == key.2 && u.sum == key.3 && u.docs.len() == key.4));
}

/// The documents of `group` (documents of the unit) that may hold every word, among the ones the unit knows: the documents that hold the rarest words (up to `NARROW_WORDS`, those with at most `MAX_ROWS`
/// places, the sets cut across), and every one that has no text (`Big`, `Long` and a piece with none). None when no word can be told apart in this unit: then no document of the group may be left out.
fn wanted<B: AsRef<[u8]>>(fm: &Fm<B>, unit: &Unit, group: &[usize], terms: &Terms) -> Option<HashSet<usize>> {
    let mut counted: Vec<(usize, &str)> = terms.words().iter().map(|w| (fm.count(w.as_bytes()), w.as_str())).collect();
    counted.sort_unstable();
    let big = || group.iter().copied().filter(|&d| !unit.docs[d].kind.has_text());
    let mut sets: Option<HashSet<usize>> = None;
    let mut used = 0usize;
    for (places, word) in counted {
        if places > MAX_ROWS || used == NARROW_WORDS {
            break;
        }
        if places == 0 {
            sets = Some(HashSet::new());
            break;
        }
        let found = fm.documents(word.as_bytes(), MAX_ROWS);
        if !found.complete {
            continue;
        }
        let set: HashSet<usize> = found.docs.into_iter().collect();
        sets = Some(match sets {
            None => set,
            Some(before) => before.intersection(&set).copied().collect(),
        });
        used += 1;
        if sets.as_ref().is_some_and(HashSet::is_empty) {
            break;
        }
    }
    let mut wanted = sets?;
    wanted.extend(big());
    Some(wanted)
}

/// Which conversations a search must still read, and how it went.
#[derive(Debug, PartialEq, Eq)]
pub struct Narrowed {
    /// For each conversation of the list: whether it is still to be read (one that is not covered always is).
    pub keep: Vec<bool>,
    /// For each conversation of the list: whether a unit that told words apart holds its text among the ones that hold them (a conversation of that kind is worth reading in full; one that is `keep` but not `likely`
    /// is read only as far as a search without an index would read it).
    pub likely: Vec<bool>,
    /// For each conversation of the list: whether a unit that was opened holds it as `Long`, a record longer than a search opens (it is read by no search while its record is the one the table holds).
    pub long: Vec<bool>,
    /// For each conversation of the list: whether it is one whose record is cut into pieces, in a unit that was opened, and which of the pieces may hold every word (`Pieces::Named`; a conversation none of whose
    /// pieces may is left out, and `keep` says so). A conversation whose unit could not tell the words apart is `Unknown`: its pieces are not read, as a record that is too long is not.
    pub pieces: Vec<Pieces>,
    /// How many covered conversations are left out.
    pub ruled_out: usize,
    /// How many units narrowed the conversations they cover; how many could not (every word too common); how many could not be opened (missing, cut, changed) and how many were not used, because the deadline
    /// had come or their pages are not in memory (the warm-up brings them): the conversations of those two are kept.
    pub narrowed: usize,
    pub common: usize,
    pub unusable: usize,
    pub late: usize,
}

/// Leave out of the search the covered conversations that cannot hold every word of the query, one unit at a time (a unit is opened once in the life of the process). Units that were not reached before the
/// deadline, and units whose pages are not in memory (`in_memory`), leave their conversations in, as does a unit that cannot be used.
pub fn narrow(state: &Path, manifest: &Manifest, cover: &[Option<(usize, usize)>], terms: &Terms, deadline: Instant) -> Narrowed {
    narrow_with(state, manifest, cover, terms, deadline, &in_memory)
}

/// `narrow`, with the judgement of whether a unit is in memory given (the tests give their own).
fn narrow_with(state: &Path, manifest: &Manifest, cover: &[Option<(usize, usize)>], terms: &Terms, deadline: Instant, resident: &dyn Fn(&Path, &Unit) -> bool) -> Narrowed {
    let mut out = Narrowed { keep: vec![true; cover.len()], likely: vec![false; cover.len()], long: vec![false; cover.len()], pieces: vec![Pieces::No; cover.len()], ruled_out: 0, narrowed: 0, common: 0, unusable: 0, late: 0 };
    let dir = dir(state);
    forget_unlisted(&dir, manifest);
    let mut groups: Vec<Vec<(usize, usize)>> = vec![Vec::new(); manifest.units.len()];
    for (c, at) in cover.iter().enumerate() {
        if let Some((u, d)) = at {
            groups[*u].push((c, *d));
        }
    }
    for (unit, group) in manifest.units.iter().zip(&groups) {
        if group.is_empty() {
            continue;
        }
        if Instant::now() >= deadline || !resident(&dir, unit) {
            out.late += 1;
            continue;
        }
        let Some(fm) = opened(&dir, unit) else {
            out.unusable += 1;
            continue;
        };
        for &(c, d) in group {
            out.long[c] = unit.docs[d].kind == Kind::Long;
            if matches!(unit.docs[d].kind, Kind::Piece { .. }) {
                out.pieces[c] = Pieces::Unknown;
            }
        }
        let docs: Vec<usize> = group.iter().flat_map(|&(_, d)| d..(d + hist_pieces::group_len(&unit.docs[d])).min(unit.docs.len())).collect();
        let found = wanted(&*fm, unit, &docs, terms);
        fm.image().release();
        let Some(wanted) = found else {
            out.common += 1;
            continue;
        };
        out.narrowed += 1;
        for (c, d) in group {
            let doc = &unit.docs[*d];
            let named = match doc.kind {
                Kind::Piece { of, .. } => match hist_pieces::named(*d, usize::from(of), &wanted) {
                    0 => None,
                    mask => Some(Pieces::Named(mask)),
                },
                _ => wanted.contains(d).then_some(Pieces::No),
            };
            let Some(named) = named else {
                out.keep[*c] = false;
                out.ruled_out += 1;
                continue;
            };
            if named == Pieces::No {
                out.likely[*c] = doc.kind.has_text();
            } else {
                out.pieces[*c] = named;
            }
        }
    }
    out
}

/// Whether the unit can be used now: opened (or opened already in this process) and whole by the checks of `open_unit`, which lets go of the pages it touched at once, so that a build that asks this of every
/// unit leaves them in the page cache for the next search and in no process.
pub fn usable(state: &Path, unit: &Unit) -> bool {
    opened(&dir(state), unit).is_some()
}

/// Whether the pages of the file of a unit are in the page cache, at least `WARM_PERMILLE` of every thousand: the file is mapped for a moment and the system is asked. A search touches the pages of an index
/// at random, and a page that is not in memory costs a read of the disk (6 to 8 ms on the rotating disk of this machine, and a search touches hundreds of pages), so a unit that is not in memory is left to the
/// warm-up, which reads it in order. True when this cannot be told, and for a file that is not the one the manifest says: `opened` judges that.
fn in_memory(dir: &Path, unit: &Unit) -> bool {
    let Ok(file) = std::fs::OpenOptions::new().read(true).custom_flags(bot_find::O_NOFOLLOW).open(dir.join(&unit.name)) else { return true };
    let Ok(meta) = file.metadata() else { return true };
    if !meta.file_type().is_file() || meta.len() != unit.bytes {
        return true;
    }
    Mapped::open(&file).ok().and_then(|map| map.resident_permille()).is_none_or(warm_enough)
}

/// Whether a unit with `permille` of every thousand of its pages in the page cache is in memory for a search: nine tenths of them.
fn warm_enough(permille: u32) -> bool {
    permille >= WARM_PERMILLE
}

/// Read the file of a unit from its start to its end in blocks of 1 MiB and let the bytes go: the pages stay in the page cache for the searches that follow. A disk gives some 200 MiB/s to a read in order and some
/// 4 MiB/s to the pages of a search one by one. The bytes read, none for a file that is not the one the manifest says (not a plain file, or not its length).
fn read_in(dir: &Path, unit: &Unit) -> Option<u64> {
    let mut file = std::fs::OpenOptions::new().read(true).custom_flags(bot_find::O_NOFOLLOW).open(dir.join(&unit.name)).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.file_type().is_file() || meta.len() != unit.bytes {
        return None;
    }
    let (mut block, mut total) = (vec![0u8; 1 << 20], 0u64);
    loop {
        match file.read(&mut block) {
            Ok(0) => return Some(total),
            Ok(n) => total += n as u64,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
}

/// Bring a unit into memory and open it: when its pages are not in the page cache its file is read in order first (`read_in`), then the unit is opened and checked (once in the life of the process), from memory.
/// True when the unit can be used.
pub fn warm(state: &Path, unit: &Unit) -> bool {
    let dir = dir(state);
    if !in_memory(&dir, unit) {
        read_in(&dir, unit);
    }
    opened(&dir, unit).is_some()
}

#[cfg(test)]
#[path = "../../../tests/components/search/unit/hist_corpus_tests.rs"]
mod tests;

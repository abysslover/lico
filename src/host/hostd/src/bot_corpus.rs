//! The corpus of a pinned Bot's folder, kept as FM-indexes, and what it tells without a file being read (`M25-P28c-4`).
//!
//! The owner's words of 2026-12-01 (OD-186): the FM-index of the owner's other project is brought over to make the search of a Bot fast. This file is how it is used. The text of every file the search may read
//! (`bot_find::corpus_text`: each line redacted and folded exactly as the search matches it) is kept in segments, each an `fmindex::Fm` in a file of the state folder of Lico, and a manifest says which file is in
//! which segment, with its size and its time of change. The index NEVER answers: it only tells which files cannot hold a word, so that the search does not read them; every file it leaves in is read and judged
//! by `bot_find::look`, as before. A file that is not in the manifest, or whose size or time of change is not the one in it, is not covered and is always read. So the answer of a search with the index equals
//! the answer without it, whatever the index holds (a segment that is cut, changed or missing covers nothing), and the index only saves the reading.
//!
//! What a file may hold for a query to be sure of it: a word is found in the text of a document as a part of a longer word too (the test of `str::contains`, which the search makes), a word holds no newline, and
//! the text of a document is its lines joined by newlines, so a word found in the text is in a line. The words of a query are looked up one by one: the rarest word of the segment (the fewest places in the text plus
//! the fewest paths that hold it) is taken, the files that hold it in their text or in their path are the ones left in, and the files of the segment that hold it nowhere are left out. A word with more than
//! `MAX_ROWS` places leaves every file of the segment in (it is too common to tell files apart cheaply).
//!
//! The state folder holds, per Bot, `bot_index/<id>/manifest` (plain text, replaced whole by a rename) and the segments `s<stamp>k<n>.fm` (never changed after they are written). A name in a manifest that is not
//! of that shape, a manifest that is not whole, a segment that is not the one the manifest says (length and checksum) and a segment whose documents are not as many as the manifest says are all refused: the
//! files they cover are read. This file is a leaf: it names `bot_find` and `fmindex`, two leaves, and no session and no lock of the host.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::bot_find::{self, Candidate, Terms};
use crate::fmindex::Fm;

/// The text of one segment, at most (a file may take it over by its own length, at most 1 MiB), and the text of the whole corpus of a Bot: a folder with more text than that is covered in part.
pub const SEGMENT_BYTES: usize = 4 << 20;
pub const CORPUS_BYTES: usize = 128 << 20;
/// The places of a word that are walked back to their files; a word with more places than this is too common to narrow a segment.
pub const MAX_ROWS: usize = 16_384;
/// The folder of the indexes inside the state folder, and the name of a manifest.
const DIR: &str = "bot_index";
const MANIFEST: &str = "manifest";
/// What a manifest may be: its bytes, the files in it and the segments in it (a search looks at 20,000 files and the corpus holds at most `CORPUS_BYTES`).
pub(crate) const MANIFEST_BYTES: u64 = 32 << 20;
pub(crate) const MAX_DOCS: usize = 100_000;
pub(crate) const MAX_SEGMENTS: usize = 64;
const MAGIC: &str = "lico-bot-index 1";

/// A file of the corpus: its path from the folder, its size and when it changed, as they were when it was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Doc {
    pub rel: String,
    pub size: u64,
    pub mtime_ns: i64,
}

/// A file of the state folder that holds an `Fm` of some documents: its name, its length and checksum (the last eight bytes of it), and the documents in the order the `Fm` has them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub name: String,
    pub bytes: u64,
    pub sum: u64,
    pub docs: Vec<Doc>,
}

/// What the corpus of a folder is: the segments, when it was made (seconds), and how many files of the folder it does not cover for a reason it cannot mend (`left`: a path that is not plain, a file that was
/// written a moment before, one that could not be read, text over the bound), so that a search does not take them for new files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub root: String,
    pub built: u64,
    pub left: usize,
    pub segments: Vec<Segment>,
}

/// The id of a Bot: twelve lowercase hexadecimal digits (the same rule as the record of the Bots, which this file does not name), so that no path can be made from a request.
pub fn id_ok(id: &str) -> bool {
    id.len() == 12 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The folder of the corpus of a Bot, or none for an id that is none.
pub fn dir(state: &Path, id: &str) -> Option<PathBuf> {
    id_ok(id).then(|| state.join(DIR).join(id))
}

/// A segment name this file makes: `s`, lower case letters and digits, `.fm`.
fn name_ok(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".fm") else { return false };
    name.len() <= 40 && stem.starts_with('s') && stem.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// A text that can be a line of a manifest: no control character.
fn one_line(text: &str) -> bool {
    !text.chars().any(char::is_control)
}

impl Manifest {
    /// How many files the segments hold.
    pub fn docs(&self) -> usize {
        self.segments.iter().map(|s| s.docs.len()).sum()
    }

    /// The manifest as the text that is written: none when a path or the folder holds a control character (a line could not tell it).
    pub fn render(&self) -> Option<String> {
        if !one_line(&self.root) {
            return None;
        }
        let mut out = format!("{MAGIC}\nroot {}\nbuilt {}\nleft {}\n", self.root, self.built, self.left);
        for seg in &self.segments {
            out.push_str(&format!("segment {} {} {:016x} {}\n", seg.name, seg.bytes, seg.sum, seg.docs.len()));
            for doc in &seg.docs {
                if !one_line(&doc.rel) {
                    return None;
                }
                out.push_str(&format!("d {} {} {}\n", doc.size, doc.mtime_ns, doc.rel));
            }
        }
        out.push_str(&format!("end {} {}\n", self.segments.len(), self.docs()));
        Some(out)
    }

    /// The manifest a text is, or none when it is not whole and exactly as `render` makes it: the lines in their order, every count as it says, a path that stays below the folder and is told once, a name
    /// of the shape this file makes. What a person edited by hand is refused the same.
    pub fn parse(text: &str) -> Option<Manifest> {
        let mut lines = text.strip_suffix('\n')?.split('\n');
        if lines.next()? != MAGIC {
            return None;
        }
        let root = lines.next()?.strip_prefix("root ")?.to_string();
        let built = lines.next()?.strip_prefix("built ")?.parse().ok()?;
        let left = lines.next()?.strip_prefix("left ")?.parse().ok()?;
        let mut segments: Vec<Segment> = Vec::new();
        let (mut want, mut total) = (0usize, 0usize);
        let mut seen: HashSet<&str> = HashSet::new();
        loop {
            let line = lines.next()?;
            if let Some(rest) = line.strip_prefix("end ") {
                let (count, docs) = rest.split_once(' ')?;
                let whole = want == 0 && lines.next().is_none() && count.parse::<usize>().ok()? == segments.len() && docs.parse::<usize>().ok()? == total;
                return whole.then_some(Manifest { root, built, left, segments });
            }
            if let Some(rest) = line.strip_prefix("segment ") {
                let mut part = rest.split(' ');
                let (name, bytes, sum, count) = (part.next()?, part.next()?.parse().ok()?, u64::from_str_radix(part.next()?, 16).ok()?, part.next()?.parse::<usize>().ok()?);
                let new = want == 0 && part.next().is_none() && count > 0 && name_ok(name) && segments.len() < MAX_SEGMENTS && !segments.iter().any(|s| s.name == name);
                total += count;
                if !new || total > MAX_DOCS {
                    return None;
                }
                want = count;
                segments.push(Segment { name: name.to_string(), bytes, sum, docs: Vec::with_capacity(count) });
                continue;
            }
            let mut part = line.strip_prefix("d ")?.splitn(3, ' ');
            let (size, mtime_ns, rel) = (part.next()?.parse().ok()?, part.next()?.parse().ok()?, part.next()?);
            if want == 0 || !bot_find::plain_path(rel) || !one_line(rel) || !seen.insert(rel) {
                return None;
            }
            segments.last_mut()?.docs.push(Doc { rel: rel.to_string(), size, mtime_ns });
            want -= 1;
        }
    }
}

/// The manifest of the corpus of a Bot whose folder is `root`: none when there is none, when it is not a plain file, when it is not whole, or when it was made for another folder.
pub fn load(state: &Path, id: &str, root: &str) -> Option<Manifest> {
    let path = dir(state, id)?.join(MANIFEST);
    std::fs::symlink_metadata(&path).ok().filter(|m| m.file_type().is_file() && m.len() <= MANIFEST_BYTES)?;
    let manifest = Manifest::parse(&std::fs::read_to_string(&path).ok()?)?;
    (manifest.root == root).then_some(manifest)
}

/// For each candidate, the (segment, document) that holds its text now: the same path with the same size and the same time of change. None for a file that is new or was written since.
pub fn cover(manifest: &Manifest, candidates: &[Candidate]) -> Vec<Option<(usize, usize)>> {
    let mut place: HashMap<&str, (usize, usize)> = HashMap::new();
    for (s, seg) in manifest.segments.iter().enumerate() {
        for (d, doc) in seg.docs.iter().enumerate() {
            place.insert(&doc.rel, (s, d));
        }
    }
    let same = |at: &(usize, usize), c: &Candidate| manifest.segments[at.0].docs[at.1].size == c.size && manifest.segments[at.0].docs[at.1].mtime_ns == c.mtime_ns;
    candidates.iter().map(|c| place.get(c.rel.as_str()).copied().filter(|at| same(at, c))).collect()
}

/// The segment of a manifest as an index, or none when the file is not the one the manifest says: a plain file (a link is not followed) of the length it says, with the checksum it says, whole by the checks
/// of `Fm::open`, with as many documents as the manifest lists.
fn load_segment(dir: &Path, seg: &Segment) -> Option<Fm> {
    let file = std::fs::OpenOptions::new().read(true).custom_flags(bot_find::O_NOFOLLOW).open(dir.join(&seg.name)).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.file_type().is_file() || meta.len() != seg.bytes || seg.bytes < 8 {
        return None;
    }
    let mut bytes = Vec::with_capacity(seg.bytes as usize);
    file.take(seg.bytes + 1).read_to_end(&mut bytes).ok()?;
    let tail = bytes.get(bytes.len().checked_sub(8)?..)?;
    if bytes.len() as u64 != seg.bytes || u64::from_le_bytes(tail.try_into().ok()?) != seg.sum {
        return None;
    }
    let fm = Fm::open(bytes).ok()?;
    (fm.docs() == seg.docs.len()).then_some(fm)
}

/// The documents of a segment that may hold every word, among the ones in `group` (the documents of the segment that cover a file of this search): those that hold the rarest word in their text or in their path.
/// None when no file can be left out (the rarest word has more than `MAX_ROWS` places, or the walk back from its places was not whole).
fn wanted(fm: &Fm, seg: &Segment, group: &[(usize, usize)], terms: &Terms) -> Option<HashSet<usize>> {
    let paths: Vec<(usize, String)> = group.iter().map(|&(_, d)| (d, bot_find::fold(&seg.docs[d].rel).into_owned())).collect();
    let mut pivot: Option<(usize, &str, usize)> = None; // (places + paths, the word, its places)
    for word in terms.words() {
        let places = fm.count(word.as_bytes());
        let cost = places + in_path(&paths, word).count();
        if pivot.is_none_or(|(best, _, _)| cost < best) {
            pivot = Some((cost, word, places));
        }
    }
    let (_, word, places) = pivot?;
    if places > MAX_ROWS {
        return None;
    }
    let found = fm.documents(word.as_bytes(), MAX_ROWS);
    if !found.complete {
        return None;
    }
    let mut wanted: HashSet<usize> = found.docs.into_iter().collect();
    wanted.extend(in_path(&paths, word));
    Some(wanted)
}

/// The documents whose path (folded) holds `word`.
fn in_path<'a>(paths: &'a [(usize, String)], word: &'a str) -> impl Iterator<Item = usize> + 'a {
    paths.iter().filter(move |(_, p)| p.contains(word)).map(|(d, _)| *d)
}

/// Which candidates a search must still read, and how it went.
#[derive(Debug, PartialEq, Eq)]
pub struct Narrowed {
    /// For each candidate: whether it is still to be read (a file that is not covered always is).
    pub keep: Vec<bool>,
    /// How many covered files are left out.
    pub dropped: usize,
    /// How many segments could not be used (missing, changed, cut): the files they cover are kept.
    pub unusable: usize,
}

/// Leave out of the search the covered files that cannot hold every word of the query, one segment at a time (a segment is read, checked and let go before the next). Segments that were not reached before
/// the deadline leave their files in, as does a segment that cannot be used.
pub fn narrow(state: &Path, id: &str, manifest: &Manifest, covered: &[Option<(usize, usize)>], terms: &Terms, deadline: Instant) -> Narrowed {
    let mut out = Narrowed { keep: vec![true; covered.len()], dropped: 0, unusable: 0 };
    let Some(dir) = dir(state, id) else { return out };
    let mut groups: Vec<Vec<(usize, usize)>> = vec![Vec::new(); manifest.segments.len()];
    for (c, at) in covered.iter().enumerate() {
        if let Some((s, d)) = at {
            groups[*s].push((c, *d));
        }
    }
    for (seg, group) in manifest.segments.iter().zip(&groups) {
        if group.is_empty() {
            continue;
        }
        if Instant::now() >= deadline {
            break;
        }
        let Some(fm) = load_segment(&dir, seg) else {
            out.unusable += 1;
            continue;
        };
        let Some(wanted) = wanted(&fm, seg, group, terms) else { continue };
        for (c, d) in group {
            if !wanted.contains(d) {
                out.keep[*c] = false;
                out.dropped += 1;
            }
        }
    }
    out
}

/// The folder of the corpus of a Bot, made owner-only (0700) when it is not there.
pub fn make_dir(state: &Path, id: &str) -> Result<PathBuf, &'static str> {
    let dir = dir(state, id).ok_or("bad_request")?;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).map_err(|_| "settings_failed")?;
    Ok(dir)
}

/// A file written whole and owner-only (0600): to a temporary file that is synced, then renamed over the name, so that a reader sees the old file or the new one and a crash leaves one of them.
pub fn write_private(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), &'static str> {
    let temporary = dir.join(format!("{name}.tmp"));
    let mut out = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&temporary).map_err(|_| "settings_failed")?;
    out.write_all(bytes).and_then(|()| out.sync_all()).map_err(|_| "settings_failed")?;
    drop(out);
    std::fs::rename(&temporary, dir.join(name)).map_err(|_| "settings_failed")
}

/// The manifest, written (it is what makes the segments of a build count: they are written before it).
pub fn store(dir: &Path, manifest: &Manifest) -> Result<(), &'static str> {
    write_private(dir, MANIFEST, manifest.render().ok_or("root_not_plain")?.as_bytes())
}

/// Take the files of the corpus of a Bot out of the state folder (the Bot was let go): none is left, and a corpus that was not there is no error.
pub fn forget(state: &Path, id: &str) {
    if let Some(dir) = dir(state, id) {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Remove the files of the folder of a Bot that the manifest does not name: segments of a build that did not end, a temporary file, and the segments an older manifest named. Names that are no segment's
/// are left alone.
pub fn sweep(dir: &Path, manifest: Option<&Manifest>) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    for entry in read.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let listed = manifest.is_some_and(|m| m.segments.iter().any(|s| s.name == name));
        if (name_ok(&name) && !listed) || name.ends_with(".tmp") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
#[path = "bot_corpus_tests.rs"]
mod tests;

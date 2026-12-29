//! The units of the index: each is an FM-index over a run of lines, a file that is never changed. New lines become a small unit; small units are merged into larger ones of 20 to 40 MiB.

use crate::{locked, Error, Result, Store};
use lico_fmindex::{Fm, Mapped};
use lico_os::unix::fs::OpenOptionsExt;
use lico_search::bot_find::fold;
use rusqlite::{params, Connection, TransactionBehavior};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

/// The lines in no unit become one when they hold this many bytes: what a search has to read as it is stays below about this.
pub const TAIL: u64 = 256 << 10;
/// The first filling makes units of this many bytes of text (the size measured for the index of the conversations, M25-P28c-4b: 2.4 s and 196 MiB for one build).
pub const SEALED: u64 = 32 << 20;
/// A unit of this many bytes is never merged again, and no merge makes one of more than `MOST`: twice `FULL`, so that any two that are not full fit into one.
const FULL: u64 = SEALED / 8 * 5;
const MOST: u64 = 2 * FULL;
/// How many units of one level are merged into one of the next.
const FAN: usize = 8;
/// A unit is made again when one part in so many of its text is gone: often enough that no more is written for it than about twice its size, whatever is taken out of it piece by piece.
const GONE: u64 = 3;
/// The version of `fold`: after a change of it every unit is made again.
const FOLDED: i64 = 1;
/// So many lines are read by one statement.
const PIECE: i64 = 4096;

pub struct Unit {
    pub id: i64,
    pub first: i64,
    pub last: i64,
    bytes: u64,
    spans: Spans,
    /// None: the file cannot be used; a search reads the lines themselves until it is made again.
    pub fm: Option<Fm<Mapped>>,
    /// A conversation in it was forgotten: it names lines that are not there any more, which harms no answer, and it is made again at once so that the words leave the disk.
    stale: AtomicBool,
    /// The bytes of the lines that `settle` took out of it. They stand in the conversation again, so nothing has to leave the disk: the unit is made again when a good part of it is gone.
    gone: AtomicU64,
}

/// The numbers of the lines of a unit, in order: runs without a gap (first number, how many lines before it).
#[derive(Debug, Default, PartialEq, Eq)]
struct Spans(Vec<(i64, usize)>);

impl Spans {
    fn of(ids: &[i64]) -> Spans {
        let mut spans: Vec<(i64, usize)> = Vec::new();
        for (n, id) in ids.iter().enumerate() {
            if n == 0 || ids[n - 1] + 1 != *id {
                spans.push((*id, n));
            }
        }
        Spans(spans)
    }

    fn render(&self) -> String {
        self.0.iter().map(|(first, before)| format!("{first}:{before}")).collect::<Vec<_>>().join(" ")
    }

    fn parse(text: &str) -> Option<Spans> {
        text.split_whitespace().map(|span| span.split_once(':').and_then(|(first, before)| Some((first.parse().ok()?, before.parse().ok()?)))).collect::<Option<Vec<_>>>().map(Spans)
    }

    fn id(&self, doc: usize) -> Option<i64> {
        let (first, before) = *self.0[..self.0.partition_point(|span| span.1 <= doc)].last()?;
        Some(first + (doc - before) as i64)
    }
}

impl Unit {
    pub fn line(&self, doc: usize) -> Option<i64> {
        self.spans.id(doc)
    }

    /// The bytes of the lines that are still there.
    fn live(&self) -> u64 {
        self.bytes.saturating_sub(self.gone.load(Ordering::Relaxed))
    }

    fn is_worn(&self) -> bool {
        let gone = self.gone.load(Ordering::Relaxed);
        gone > 0 && gone >= self.bytes / GONE
    }

    fn level(&self) -> u32 {
        match self.bytes {
            b if b >= FULL => 3,
            b if b >= SEALED / 4 => 2,
            b if b >= SEALED / 32 => 1,
            _ => 0,
        }
    }
}

/// The text of a line as the index holds it: folded as the judge folds it, without the two bytes the index keeps for itself (0xFF is in no UTF-8 text).
pub fn indexed(text: &str) -> Vec<u8> {
    let mut bytes = fold(text).into_owned().into_bytes();
    bytes.iter_mut().filter(|b| **b == 0).for_each(|b| *b = b' ');
    bytes
}

/// How much of a unit the text of a line is, as `Unit::gone` counts it: never nothing, so that a unit of which every line is gone is always worn.
pub fn weight(text: &str) -> u64 {
    indexed(text).len().max(1) as u64
}

/// Opens a unit. A file that is not in the memory of the system is read once from its beginning to its end first: the check of its words goes through it page by page, which is slow on a disk.
fn mapped(dir: &Path, name: &str) -> Option<Fm<Mapped>> {
    let mut file = File::open(dir.join(name)).ok()?;
    let image = Mapped::open(&file).ok()?;
    if image.resident_permille().is_none_or(|there| there < 900) {
        let mut block = vec![0u8; 1 << 20];
        while file.read(&mut block).ok()? > 0 {}
    }
    let fm = Fm::open(image).ok()?;
    fm.image().release();
    Some(fm)
}

/// The units the database names, oldest lines first. One that cannot be used, or whose words are folded in an earlier way, has no index until it is made again.
pub fn load(dir: &Path, conn: &Connection) -> Result<Vec<Arc<Unit>>> {
    let mut ask = conn.prepare("SELECT id, first, last, bytes, file, spans, folded, stale > 0, gone FROM unit ORDER BY first")?;
    let mut units = Vec::new();
    let mut rows = ask.query([])?;
    while let Some(r) = rows.next()? {
        let spans = Spans::parse(&r.get::<_, String>(5)?).filter(|_| r.get::<_, i64>(6).is_ok_and(|folded| folded == FOLDED));
        let fm = match &spans { Some(_) => mapped(dir, &r.get::<_, String>(4)?), None => None };
        units.push(Arc::new(Unit { id: r.get(0)?, first: r.get(1)?, last: r.get(2)?, bytes: r.get::<_, i64>(3)? as u64, spans: spans.unwrap_or_default(), fm, stale: AtomicBool::new(r.get(7)?), gone: AtomicU64::new(r.get::<_, i64>(8)? as u64) }));
    }
    Ok(units)
}

/// Removes the files of units that the database does not name. False: one is left.
pub fn sweep(dir: &Path, conn: &Connection) -> Result<bool> {
    let named = conn.prepare("SELECT file FROM unit")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
    let mut clean = true;
    for entry in std::fs::read_dir(dir)?.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("u.") && !named.contains(&name) {
            clean &= std::fs::remove_file(entry.path()).is_ok();
        }
    }
    Ok(clean)
}

/// What the database says of some units: how many deletions took lines out of them, and how many bytes `settle` did.
fn taken_out(conn: &Connection, units: &[i64]) -> Result<(i64, i64)> {
    let mut ask = conn.prepare_cached("SELECT stale, gone FROM unit WHERE id = ?1")?;
    units.iter().try_fold((0, 0), |(stale, gone), id| Ok(ask.query_row([id], |r| Ok((stale + r.get::<_, i64>(0)?, gone + r.get::<_, i64>(1)?)))?))
}

/// What `tend` does next: the lines `first..=last` become one unit in the place of those `old`.
struct Work {
    first: i64,
    last: i64,
    old: Vec<i64>,
    /// About how many bytes there are to read.
    bytes: u64,
}

/// Units side by side as one.
fn over(of: &[Arc<Unit>]) -> Work {
    Work { first: of[0].first, last: of[of.len() - 1].last, old: of.iter().map(|u| u.id).collect(), bytes: of.iter().map(|u| u.bytes).sum() }
}

/// First what a search cannot use and what was forgotten, then the tail, which every search reads as it is. A unit that is only worn comes after it: while a store is filled again after a recovery, every
/// conversation takes something out of the large units, and they would be made again all the time.
fn next_work(units: &[Arc<Unit>], tail: u64) -> Option<Work> {
    if let Some(spoiled) = units.iter().find(|u| u.fm.is_none() || u.stale.load(Ordering::Relaxed)) {
        return Some(over(std::slice::from_ref(spoiled)));
    }
    if tail >= TAIL {
        return Some(Work { first: units.last().map_or(0, |u| u.last) + 1, last: i64::MAX, old: Vec::new(), bytes: tail.min(SEALED) });
    }
    next_renewal(units)
}

/// What is to be done for units that are whole and a tail that is short.
fn next_renewal(units: &[Arc<Unit>]) -> Option<Work> {
    units.iter().find(|u| u.is_worn()).map(|worn| over(std::slice::from_ref(worn))).or_else(|| next_merge(units))
}

/// The text that is gone counts for the level, so that a large unit is not merged again as soon as a line of it goes, and not for the sum, or two that lost much would be merged into one that is not full,
/// and that one with the next small unit, again and again.
fn next_merge(units: &[Arc<Unit>]) -> Option<Work> {
    (0..3).find_map(|level| units.split(|u| u.level() > level).find_map(|run| {
        let ready = if level < 2 { run.len() >= FAN } else { run.len() >= 2 && run.iter().map(|u| u.live()).sum::<u64>() >= FULL }; // the largest are merged once, into a sealed one
        ready.then(|| {
            let mut sum = 0;
            over(&run[..run.iter().take_while(|u| { sum += u.live(); sum <= MOST }).count()])
        })
    }))
}

impl Store {
    /// Does one piece of the work that keeps the index small and quick: makes a spoiled unit again, makes one of the tail, or merges. False: there is nothing to do. It is long (up to seconds); lines are
    /// written and found meanwhile. It may be killed at any point.
    pub fn tend(&self) -> Result<bool> {
        let _one = locked(&self.tending);
        self.seen(self.tend_once())
    }

    fn tend_once(&self) -> Result<bool> {
        if self.litter.swap(false, Ordering::Relaxed) {
            let clean = self.with_reader(|conn| sweep(&self.dir, conn));
            self.litter.store(!matches!(clean, Ok(true)), Ordering::Relaxed);
        }
        let emptied = self.empty_the_log()?;
        let Some(work) = next_work(&self.units(), self.tail()) else { return Ok(!emptied) };
        let mut blob = Vec::with_capacity(work.bytes as usize + (work.bytes / 8) as usize);
        let (mut ids, mut at) = (Vec::new(), Vec::new());
        let before = self.with_reader(|conn| {
            let before = taken_out(conn, &work.old)?; // (before the first line is read: what is taken out meanwhile is counted, and at most counted for nothing)
            let mut from = work.first;
            loop {
                let mut ask = conn.prepare_cached("SELECT id, text FROM line WHERE id BETWEEN ?1 AND ?2 ORDER BY id LIMIT ?3")?; // in pieces: a long reading would hold the write-ahead log
                let mut rows = ask.query([from, work.last, PIECE])?;
                let mut read = 0;
                while let Some(r) = rows.next()? {
                    if work.old.is_empty() && blob.len() as u64 >= SEALED {
                        return Ok(before); // the first filling: one sealed unit at a time
                    }
                    let (id, begin) = (r.get::<_, i64>(0)?, blob.len());
                    blob.extend(indexed(r.get_ref(1)?.as_str().map_err(|_| Error::Damaged)?));
                    at.push((begin, blob.len()));
                    ids.push(id);
                    (from, read) = (id + 1, read + 1);
                }
                if read < PIECE {
                    return Ok(before);
                }
            }
        })?;
        let last = if work.old.is_empty() { ids.last().copied().unwrap_or(0) } else { work.last };
        if ids.is_empty() {
            return self.put(&work, before, None).map(|()| true);
        }
        let docs: Vec<&[u8]> = at.iter().map(|&(begin, end)| &blob[begin..end]).collect();
        let image = Fm::build(&docs).map_err(|why| Error::Failed(why.to_string()))?;
        let bytes = blob.len() as u64;
        drop(docs);
        drop(blob);
        let name = format!("u.{}-{}-{:x}.fm", work.first, last, lico_fmindex::checksum(image.as_bytes()));
        let done = self.write_unit(&name, image.as_bytes()).and_then(|()| {
            let fm = mapped(&self.dir, &name).ok_or_else(|| Error::Failed("unit".into()))?;
            let unit = Unit { id: 0, first: work.first, last, bytes, spans: Spans::of(&ids), fm: Some(fm), stale: AtomicBool::new(false), gone: AtomicU64::new(0) };
            self.put(&work, before, Some((unit, &name, ids.len())))
        });
        if done.is_err() { // a full disk needs its space back at once; the sweep asks the database which file is in use
            self.litter.store(!matches!(self.with_reader(|conn| sweep(&self.dir, conn)), Ok(true)), Ordering::Relaxed);
        }
        done.map(|()| true)
    }

    fn write_unit(&self, name: &str, image: &[u8]) -> Result<()> {
        let half = self.dir.join(format!("{name}.part"));
        let mut file = std::fs::OpenOptions::new().create(true).write(true).truncate(true).mode(0o600).open(&half)?;
        file.write_all(image)?;
        file.sync_all()?;
        drop(file);
        Ok(std::fs::rename(&half, self.dir.join(name))?)
    }

    /// Puts the new unit in the place of the old ones, in the database and for the searches, and removes the old files. `before` is what `taken_out` said of the old ones when the first line was read.
    fn put(&self, work: &Work, before: (i64, i64), new: Option<(Unit, &str, usize)>) -> Result<()> {
        let mut write = locked(&self.write);
        let tx = write.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let after = taken_out(&tx, &work.old)?;
        let mut gone = Vec::new();
        for id in &work.old {
            gone.push(tx.query_row("SELECT file FROM unit WHERE id = ?1", [id], |r| r.get::<_, String>(0))?);
            tx.execute("DELETE FROM unit WHERE id = ?1", [id])?;
        }
        let mut made = None;
        if let Some((mut unit, name, lines)) = new {
            let now: i64 = tx.query_row("SELECT count(*) FROM line WHERE id BETWEEN ?1 AND ?2", [unit.first, unit.last], |r| r.get(0))?;
            // Lines were taken out while the unit was made. The old units say by whom; the tail does not, and then it may have been a deletion.
            let taken = now != lines as i64;
            let stale = taken && (work.old.is_empty() || after.0 != before.0);
            let worn = if taken { after.1 - before.1 } else { 0 };
            tx.execute(
                "INSERT INTO unit (first, last, bytes, file, spans, folded, stale, gone) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![unit.first, unit.last, unit.bytes as i64, name, unit.spans.render(), FOLDED, stale, worn],
            )?;
            unit.id = tx.last_insert_rowid();
            (unit.stale, unit.gone) = (AtomicBool::new(stale), AtomicU64::new(worn as u64));
            gone.retain(|file| file != name);
            made = Some(Arc::new(unit));
        }
        tx.commit()?;
        {
            let mut units = self.units.write().unwrap_or_else(|poisoned| poisoned.into_inner());
            units.retain(|u| !work.old.contains(&u.id));
            units.extend(made);
            units.sort_by_key(|u| u.first);
        }
        for file in gone {
            if std::fs::remove_file(self.dir.join(file)).is_err() { // (a search that has it mapped goes on with it)
                self.litter.store(true, Ordering::Relaxed);
            }
        }
        self.measure_tail(&write)
    }

    /// Tells the units in use what the database says was taken out of them.
    pub(crate) fn mark_stale(&self, conn: &Connection) -> Result<()> {
        let units = self.units();
        let mut ask = conn.prepare_cached("SELECT id, stale > 0, gone FROM unit WHERE stale > 0 OR gone > 0")?;
        let mut rows = ask.query([])?;
        while let Some(r) = rows.next()? {
            let (id, stale, gone) = (r.get::<_, i64>(0)?, r.get(1)?, r.get::<_, i64>(2)?);
            if let Some(unit) = units.iter().find(|u| u.id == id) {
                unit.stale.store(stale, Ordering::Relaxed);
                unit.gone.store(gone as u64, Ordering::Relaxed);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
pub fn next_ids(units: &[Arc<Unit>]) -> Option<Vec<i64>> {
    // the bytes alone decide here, and these units have no file
    next_merge(units).map(|work| work.old)
}

#[cfg(test)]
impl Unit {
    pub fn of_size(id: i64, bytes: u64) -> Unit {
        Unit { id, first: id, last: id, bytes, spans: Spans::default(), fm: None, stale: AtomicBool::new(false), gone: AtomicU64::new(0) }
    }
}

/// How many bytes of text are read for units while a store with units of `sizes` is filled again after a recovery: `step` bytes are taken out of a unit, wherever `roll` says, and come back in the tail, until
/// nothing of the old text is left. The same choices as in `tend`, without a file, so that it can be tried for stores of any size.
#[cfg(test)]
pub fn read_in_a_refill(sizes: &[u64], step: u64, mut roll: impl FnMut(u64) -> u64) -> u64 {
    let unit = |id: i64, bytes: u64| Arc::new(Unit::of_size(id, bytes));
    let mut units: Vec<Arc<Unit>> = sizes.iter().enumerate().map(|(n, bytes)| unit(n as i64, *bytes)).collect();
    let mut old: std::collections::HashMap<i64, u64> = units.iter().map(|u| (u.id, u.bytes)).collect();
    let (mut tail, mut read, mut next) = (0, 0, units.len() as i64);
    while old.values().sum::<u64>() > 0 {
        let mut at = roll(old.values().sum());
        for unit in &units {
            let there = old.get_mut(&unit.id).unwrap();
            if at < *there {
                let gone = step.min(*there);
                *there -= gone;
                unit.gone.fetch_add(gone, Ordering::Relaxed);
                tail += gone;
                break;
            }
            at -= *there;
        }
        if tail >= TAIL {
            units.push(unit(next, tail));
            old.insert(next, 0);
            (read, tail, next) = (read + tail, 0, next + 1);
        }
        while let Some(work) = next_renewal(&units) {
            let at = units.iter().position(|u| u.id == work.old[0]).unwrap();
            let bytes = units[at..at + work.old.len()].iter().map(|u| u.live()).sum();
            let left = work.old.iter().map(|id| old.remove(id).unwrap()).sum();
            units.splice(at..at + work.old.len(), (bytes > 0).then(|| unit(next, bytes)));
            old.extend((bytes > 0).then_some((next, left)));
            (read, next) = (read + bytes, next + 1);
        }
    }
    read
}

//! The damaged stores: they are put aside, and what can still be read of them is taken into the new one, for a conversation whose record is gone is in no other place.

use crate::aside::{current, each_saying, mark, BREATH, PIECE};
use crate::find::whole;
use crate::torn::{Place, Torn};
use crate::{locked, put_lines, About, Error, Line, Result, Store};
use lico_os::unix::fs::OpenOptionsExt;
use rusqlite::{params, TransactionBehavior};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

/// In a folder that was put aside: all that can be read of it is in the store that is used now.
const RECOVERED: &str = "recovered";
/// How many damaged stores are kept: that were recovered, that were not, and of which no line can be read.
const KEPT: usize = 2;
const KEPT_UNREAD: usize = 4;
const KEPT_BLANK: usize = 2;
/// About so many bytes of text are written by one transaction.
const BYTES: usize = 1 << 20;

/// The stores that were put aside beside `dir`, the oldest first, with the seconds in their names.
fn beside(dir: &Path) -> std::io::Result<Vec<(u64, PathBuf)>> {
    let begin = format!("{}.damaged-", dir.file_name().unwrap_or_default().to_string_lossy());
    let mut there: Vec<(u64, PathBuf)> = std::fs::read_dir(dir.parent().unwrap_or(dir))?.flatten().filter_map(|e| Some((e.file_name().to_str()?.strip_prefix(&begin)?.parse().ok()?, e.path()))).collect();
    there.sort_unstable();
    Ok(there)
}

/// Removes what is too much of the stores that were put aside. One that cannot be removed now is tried again the next time.
///
/// Those that were recovered are kept until all are: then the newest two stay, and the store that is used now has what was in the others. So when it is put aside in its turn it is the third at most, and is never
/// the one that goes below: it may be the only one that has it. Of those that were not recovered, the oldest three may be the only full copies of conversations whose records are gone, and the newest has what was
/// said last: when there are more than four, the one before the newest goes. One of which no line can be read (that of a store that was just made is such a one) counts for nothing here, so that it never pushes another out.
fn thin_out(dir: &Path) -> std::io::Result<()> {
    let (mut recovered, mut unread, mut blank, mut newer) = (Vec::new(), Vec::new(), Vec::new(), 0);
    for (_, old) in beside(dir)?.into_iter().rev() {
        without_units(&old);
        let too_old = newer >= KEPT && old.join(RECOVERED).exists();
        if matches!(Torn::open(&old).map(|torn| torn.is_some_and(|torn| torn.holds_a_line())), Ok(false)) {
            if too_old { drop(std::fs::remove_dir_all(old)) } else { blank.push(old) }
            continue;
        }
        newer += 1;
        if too_old {
            recovered.push(old);
        } else if !old.join(RECOVERED).exists() {
            unread.push(old);
        }
    }
    if unread.is_empty() {
        recovered.iter().for_each(|old| drop(std::fs::remove_dir_all(old)));
    }
    for (there, most) in [(unread, KEPT_UNREAD), (blank, KEPT_BLANK)] {
        for old in there.iter().skip(1).take(there.len().saturating_sub(most)) {
            let _ = std::fs::remove_dir_all(old);
        }
    }
    Ok(())
}

/// The units are a large part of a store, and are never read again: they are made from the lines.
fn without_units(from: &Path) {
    let units = std::fs::read_dir(from).into_iter().flatten().flatten().filter(|entry| entry.file_name().to_string_lossy().starts_with("u."));
    units.for_each(|unit| drop(std::fs::remove_file(unit.path())));
}



/// The stores put aside beside `dir` (the folder of the store) of which `Store::recover` did not take everything yet, the oldest first: also after a host that was killed at it.
pub fn to_recover(dir: &Path) -> Vec<PathBuf> {
    beside(dir).unwrap_or_default().into_iter().map(|(_, from)| from).filter(|from| !from.join(RECOVERED).exists()).collect()
}

/// Where a saying stands that a conversation has already.
enum Stands {
    /// In this store: the row of the conversation, and the number of the saying.
    Here(i64, i64),
    /// The same, in what is aside there.
    Aside(i64, i64),
    /// In the damaged one, in a newer row.
    There(Range<usize>),
}

/// The place in the record, the side and the whole text of a saying of the damaged store, joined as `whole` joins it.
fn read(torn: &Torn, places: &[Place]) -> Option<(i64, bool, String)> {
    let mut lines = places.iter().filter_map(|place| torn.line(place));
    let Line { seq, person, mut text, .. } = lines.next()?;
    lines.for_each(|line| {
        text.push('\n');
        text.push_str(&line.text);
    });
    Some((seq, person, text))
}

impl Store {
    /// Puts a damaged store out of the way: its folder gets the name `said.damaged-SECONDS` beside it, at once, so that no half of it is ever opened. It is not deleted, for it may hold the only copy of
    /// what was said in a conversation whose record is gone; only its units go, which can be made again. The next `open` makes an empty store, and `recover` takes into that one what can still be read (`to_recover` names the folders). At most
    /// four that have lines are kept, the oldest three and the newest, and the newest two when all of them were recovered.
    pub fn put_aside(dir: &Path) -> std::io::Result<()> {
        let there = beside(dir)?;
        if dir.exists() {
            // What was taken from the others is in the store that is damaged now, also when no line can be read of it: it has to be taken from them again.
            there.iter().for_each(|(_, old)| drop(std::fs::remove_file(old.join(RECOVERED))));
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
        let free = there.last().map_or(now, |(last, _)| now.max(last + 1)); // newer than all that are there, also when the clock was set back
        let mut name = dir.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".damaged-{free}"));
        match std::fs::rename(dir, dir.with_file_name(name)) {
            Err(why) if why.kind() != std::io::ErrorKind::NotFound => return Err(why),
            _ => {}
        }
        thin_out(dir)
    }

    /// Takes what can still be read of the damaged store in the folder `from` (one of `to_recover`), which is only read. Every conversation of it is known afterwards, with what it was and with nothing read
    /// of its record yet (`reached` is the start); one that is known already keeps its rows, its place and what it is. The sayings it does not have go aside: they are found, and are older than all that is
    /// read from its record before or after. So `settle` has to follow for each conversation that is read from its start. The answer is of how many conversations something was taken; `tend` has to follow.
    ///
    /// When a part of the disk could not be read, what was taken is kept and the folder is not done: `to_recover` names it again, and the next call takes what can be read by then.
    ///
    /// It may be killed at any point and called again: a saying that is there already is not taken again. `pass` is as for `settle`, and no lock is held while it is called: whoever fills the store may let it wait
    /// there until the tail is short.
    pub fn recover<G>(&self, from: &Path, mut pass: impl FnMut() -> G) -> Result<usize> {
        self.seen(self.take_all(from, &mut pass))
    }

    fn take_all<G>(&self, from: &Path, pass: &mut impl FnMut() -> G) -> Result<usize> {
        let (mut taken, torn) = (0, Torn::open(from)?);
        if let Some(torn) = &torn {
            let (talks, lines) = torn.all();
            let mut by_name: BTreeMap<&str, Vec<_>> = BTreeMap::new();
            talks.values().for_each(|talk| by_name.entry(&talk.handle).or_default().push(talk));
            for (handle, mut rows) in by_name {
                rows.sort_unstable_by_key(|talk| (talk.aside != 0, std::cmp::Reverse((talk.aside, talk.id)))); // the newest first
                let of = |talk: i64| lines.partition_point(|line| line.talk < talk)..lines.partition_point(|line| line.talk <= talk);
                let runs: Vec<Range<usize>> = rows.iter().map(|talk| of(talk.id)).filter(|run| !run.is_empty()).collect();
                let new = self.with_reader(|conn| {
                    let (mut there, mut places_aside) = (HashMap::new(), HashSet::new());
                    let now = conn.prepare_cached("SELECT id, aside > 0 FROM talk WHERE handle = ?1 ORDER BY aside > 0")?.query_map([handle], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<(i64, bool)>>>()?;
                    for (row, aside) in now {
                        each_saying(conn, row, |saying| {
                            let mark = saying.mark();
                            if aside {
                                places_aside.insert((mark, saying.seq));
                            }
                            there.entry(mark).or_insert(if aside { Stands::Aside(row, saying.number) } else { Stands::Here(row, saying.number) });
                            Ok(())
                        })?;
                    }
                    let mut new = Vec::new();
                    for run in &runs {
                        let (mut left, mut at) = (Vec::new(), run.start);
                        for saying in lines[run.clone()].chunk_by(|a, b| a.saying == b.saying) {
                            let places = at..at + saying.len();
                            at = places.end;
                            let Some((seq, person, text)) = read(torn, saying) else { continue };
                            let mark = mark(person, &text);
                            let again = match there.get(&mark) { // the mark only names it, as in `settle`
                                Some(Stands::Here(row, number) | Stands::Aside(row, number)) => whole(conn, *row, *number)?.map(|whole| (whole.person, whole.text)),
                                Some(Stands::There(places)) => read(torn, &lines[places.clone()]).map(|(_, person, text)| (person, text)),
                                None => None,
                            };
                            let is_there = again == Some((person, text));
                            if !is_there || matches!(there.get(&mark), Some(Stands::Aside(..))) {
                                left.push((mark, seq, places, is_there));
                            }
                        }
                        // What was said twice in one record is kept twice, also when a recovery that was killed took only the first of the two: when what is aside comes from this record, one of them stands
                        // there at its place, and those that do not are missing.
                        let of_this: HashSet<u64> = left.iter().filter(|(mark, seq, _, is_there)| *is_there && places_aside.contains(&(*mark, *seq))).map(|(mark, ..)| *mark).collect();
                        for (mark, _, places, _) in &left {
                            there.entry(*mark).and_modify(|stands| if matches!(stands, Stands::Aside(..)) { *stands = Stands::There(places.clone()) }).or_insert(Stands::There(places.clone()));
                        }
                        left.retain(|(mark, seq, _, is_there)| !is_there || (of_this.contains(mark) && !places_aside.contains(&(*mark, *seq))));
                        new.push(left.into_iter().map(|(_, _, places, _)| places).collect::<Vec<_>>());
                    }
                    Ok(new)
                })?;

                let about = rows.iter().find_map(|talk| talk.about.clone());
                for sayings in new.iter().rev().filter(|sayings| !sayings.is_empty()) {
                    self.put_back(handle, about.as_ref(), torn, &lines, sayings, pass)?;
                }
                taken += usize::from(new.iter().any(|sayings| !sayings.is_empty()));
                self.remove_the_doubled(handle, &mut *pass)?; // its record may have been read meanwhile
            }
        }
        // The lines are on the disk before the mark is: after a power cut the last ones may be missing here, and then they have to be taken again. (The log has none of the locks of sqlite.)
        match std::fs::OpenOptions::new().write(true).open(self.dir.join(format!("{}-wal", crate::db::FILE))) {
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => {}
            log => log?.sync_all()?,
        }
        let _pass = pass();
        if self.is_damaged() {
            return Err(Error::Damaged); // what was taken is lost with this store, and has to be taken again
        }
        if torn.is_some_and(|torn| torn.is_unread()) {
            return Ok(taken);
        }
        std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(from.join(RECOVERED))?;
        thin_out(&self.dir)?;
        Ok(taken)
    }

    /// Writes sayings of one row of the damaged store into a new row that is aside. No saying is in two transactions, for `settle` compares whole ones.
    fn put_back<G>(&self, handle: &str, about: Option<&About>, torn: &Torn, lines: &[Place], sayings: &[Range<usize>], pass: &mut impl FnMut() -> G) -> Result<()> {
        let (mut left, mut row) = (sayings.iter(), None::<i64>);
        loop {
            let (mut piece, mut bytes) = (Vec::new(), 0);
            while piece.len() < PIECE && bytes < BYTES {
                let Some(places) = left.next() else { break };
                piece.extend(lines[places.clone()].iter().filter_map(|place| torn.line(place)).inspect(|line| bytes += line.text.len()));
            }
            let Some(newest) = piece.iter().map(|line| line.at).max() else { return Ok(()) };
            if row.is_some() {
                std::thread::sleep(BREATH);
            }
            let _pass = pass();
            let mut write = locked(&self.write);
            let tx = write.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if current(&tx, handle)?.is_none() {
                let about = about.cloned().unwrap_or_else(|| About { at: newest, ..About::default() });
                tx.prepare_cached("INSERT INTO talk (handle, next, note, sub, parent, title, folder, at, gone, begun) VALUES (?1, 0, '', ?2, ?3, ?4, ?5, ?6, ?7, ?8)")?
                    .execute(params![handle, about.sub, about.parent, about.title, about.folder, about.at, about.gone, about.begun])?;
            }
            let id = match row {
                Some(row) if tx.prepare_cached("SELECT 1 FROM talk WHERE id = ?1")?.exists([row])? => row,
                _ => { // (also when `settle` removed all of the last piece, and the row with it)
                    tx.prepare_cached("INSERT INTO talk (handle, aside, next, note, sub, parent, title, folder, at, gone, begun) SELECT handle, (SELECT max(aside) + 1 FROM talk WHERE handle = ?1), 0, '', sub, parent, title, folder, at, gone, begun FROM talk WHERE handle = ?1 AND aside = 0")?
                        .execute([handle])?;
                    tx.last_insert_rowid()
                }
            };
            let bytes = put_lines(&tx, id, handle, &piece)?;
            tx.commit()?;
            self.tail.fetch_add(bytes, Ordering::Relaxed);
            row = Some(id);
        }
    }
}

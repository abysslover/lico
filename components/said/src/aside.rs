//! A record that was written anew, or is another one than it was: what was said before is kept beside it, until the same words stand in the new record.

use crate::find::whole;
use crate::units::weight;
use crate::{locked, Error, Result, Store};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::Ordering;
use std::time::Duration;

/// So many lines are read by one statement, and about so many are removed by one transaction.
pub(crate) const PIECE: usize = 4096;
/// Between two transactions the lock is left alone for so long: a thread that waits for it would not get it from one that takes it again at once.
pub(crate) const BREATH: Duration = Duration::from_millis(2);
/// The rows aside of a conversation of which nothing is left.
const EMPTY: &str = "FROM talk WHERE handle = ?1 AND aside > 0 AND NOT EXISTS (SELECT 1 FROM line WHERE line.talk = talk.id)";

/// One saying, and the numbers of its lines.
#[derive(Default)]
pub(crate) struct Saying {
    pub number: i64,
    pub seq: i64,
    person: bool,
    text: String,
    lines: Vec<i64>,
}

impl Saying {
    pub fn mark(&self) -> u64 {
        mark(self.person, &self.text)
    }
}

/// A short name of a saying: equal ones have the same, and different ones nearly never.
pub(crate) fn mark(person: bool, text: &str) -> u64 {
    let mut mark = DefaultHasher::new();
    (person, text).hash(&mut mark);
    mark.finish()
}

/// Tells every saying of one row of `talk` in order. The text is joined as `whole` joins it.
pub(crate) fn each_saying(conn: &Connection, talk: i64, mut tell: impl FnMut(&Saying) -> Result<()>) -> Result<()> {
    let (mut saying, mut last) = (Saying::default(), (i64::MIN, 0));
    loop {
        // in pieces: a long reading would hold the write-ahead log
        let mut read = 0;
        {
            let mut ask = conn.prepare_cached("SELECT saying, id, person, text, seq FROM line WHERE talk = ?1 AND (saying, id) > (?2, ?3) ORDER BY saying, id LIMIT ?4")?;
            let mut rows = ask.query(params![talk, last.0, last.1, PIECE as i64])?;
            while let Some(r) = rows.next()? {
                (last, read) = ((r.get(0)?, r.get(1)?), read + 1);
                let text = r.get_ref(3)?.as_str().map_err(|_| Error::Damaged)?;
                if saying.lines.is_empty() || saying.number != last.0 {
                    if !saying.lines.is_empty() {
                        tell(&saying)?;
                    }
                    saying = Saying { number: last.0, seq: r.get(4)?, person: r.get(2)?, text: text.to_string(), lines: vec![last.1] };
                } else {
                    saying.text.push('\n');
                    saying.text.push_str(text);
                    saying.lines.push(last.1);
                }
            }
        }
        if read < PIECE {
            return if saying.lines.is_empty() { Ok(()) } else { tell(&saying) };
        }
    }
}

impl Store {
    /// The record of `talk` is another one than it was, or was written anew, and will be read from its start: `reached` is the start from now on. What was said so far stays and is found under the same name,
    /// older than all that is written from now on, and what `tell` said of the conversation stays too. Nothing happens for a conversation that is not known.
    pub fn set_aside(&self, talk: &str) -> Result<()> {
        self.seen(self.begin_anew(talk))
    }

    fn begin_anew(&self, talk: &str) -> Result<()> {
        let mut write = locked(&self.write);
        let tx = write.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let Some(id) = current(&tx, talk)? else { return Ok(()) };
        if tx.prepare_cached("SELECT 1 FROM line WHERE talk = ?1 LIMIT 1")?.exists([id])? {
            tx.execute("UPDATE talk SET aside = (SELECT max(aside) + 1 FROM talk WHERE handle = ?2) WHERE id = ?1", params![id, talk])?;
            tx.execute("INSERT INTO talk (handle, next, note, sub, parent, title, folder, at, gone, begun) SELECT handle, 0, '', sub, parent, title, folder, at, gone, begun FROM talk WHERE id = ?1", [id])?;
        } else {
            tx.execute("UPDATE talk SET next = 0, note = '' WHERE id = ?1", [id])?;
        }
        Ok(tx.commit()?)
    }

    /// The record of `talk` was read to its end again: every saying aside that the conversation has again, of the same side and with the same whole text, is removed from what is aside. What it has not again
    /// stays. True: something was removed, and `tend` has to follow. It costs next to nothing when nothing is aside, and one comparison of all that was said when something is; it may be called at any time and
    /// again. One that was killed or cut short is finished by the next call, and by nothing else: whoever calls it remembers that it has to be done.
    ///
    /// `pass` gives leave to write. It is called before each of the short transactions, and what it gives is let go after it: there are never two at once, none is held while the texts are compared, and no lock
    /// is held while `pass` is waited for.
    pub fn settle<G>(&self, talk: &str, pass: impl FnMut() -> G) -> Result<bool> {
        self.seen(self.remove_the_doubled(talk, pass))
    }

    pub(crate) fn remove_the_doubled<G>(&self, talk: &str, mut pass: impl FnMut() -> G) -> Result<bool> {
        let Some((now, doubled)) = self.with_reader(|conn| doubled(conn, talk))? else { return Ok(false) };
        if !doubled.is_empty() {
            self.settled.fetch_add(1, Ordering::SeqCst); // before the first is removed: every search that begins later sees the new lines
        }
        let mut removed = false;
        for mut piece in doubled {
            if removed {
                std::thread::sleep(BREATH);
            }
            piece.sort_unstable();
            let _pass = pass();
            let mut write = locked(&self.write);
            let tx = write.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if current(&tx, talk)? != Some(now) {
                break; // it was forgotten or set aside meanwhile: what was compared is not what the conversation has now
            }
            {
                let mut units = tx.prepare_cached("SELECT id, first, last FROM unit ORDER BY first")?;
                let units = units.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<Vec<(i64, i64, i64)>>>()?;
                let mut gone = vec![0u64; units.len()];
                let mut remove = tx.prepare_cached("DELETE FROM line WHERE id = ?1 RETURNING text")?;
                for line in piece {
                    let mut rows = remove.query([line])?;
                    let Some(r) = rows.next()? else { continue };
                    if let Some(unit) = units.partition_point(|unit| unit.1 <= line).checked_sub(1).filter(|unit| line <= units[*unit].2) {
                        gone[unit] += weight(r.get_ref(0)?.as_str().map_err(|_| Error::Damaged)?);
                    }
                }
                let mut wear = tx.prepare_cached("UPDATE unit SET gone = gone + ?2 WHERE id = ?1")?;
                for ((unit, ..), gone) in units.iter().zip(gone).filter(|(_, gone)| *gone > 0) {
                    wear.execute([*unit, gone as i64])?;
                }
            }
            tx.commit()?;
            removed = true;
        }
        if removed || self.with_reader(|conn| Ok(conn.prepare_cached(&format!("SELECT 1 {EMPTY}"))?.exists([talk])?))? { // (an empty row is what one that was cut short left)
            let _pass = pass();
            let write = locked(&self.write);
            removed |= write.execute(&format!("DELETE {EMPTY}"), [talk])? > 0;
            self.log_full.store(true, Ordering::Relaxed);
            self.mark_stale(&write).and_then(|()| self.measure_tail(&write))?;
        }
        Ok(removed)
    }
}

/// The row of what a conversation has now.
pub(crate) fn current(conn: &Connection, talk: &str) -> Result<Option<i64>> {
    Ok(conn.prepare_cached("SELECT id FROM talk WHERE handle = ?1 AND aside = 0")?.query_row([talk], |r| r.get(0)).optional()?)
}

/// The row of what the conversation has now, and the lines aside that stand there again, in pieces for one transaction each: no saying is in two of them, for half of one would
/// never be found doubled. None: nothing is aside. No lock is held, and nothing that is compared can change: a line is never written anew.
fn doubled(conn: &Connection, talk: &str) -> Result<Option<(i64, Vec<Vec<i64>>)>> {
    let aside = conn.prepare_cached("SELECT id FROM talk WHERE handle = ?1 AND aside > 0")?.query_map([talk], |r| r.get(0))?.collect::<rusqlite::Result<Vec<i64>>>()?;
    let Some(now) = current(conn, talk)?.filter(|_| !aside.is_empty()) else { return Ok(None) };
    let mut there = HashMap::new();
    each_saying(conn, now, |saying| {
        there.entry(saying.mark()).or_insert(saying.number);
        Ok(())
    })?;
    let mut doubled: Vec<Vec<i64>> = Vec::new();
    for aside in aside {
        each_saying(conn, aside, |saying| {
            if let Some(number) = there.get(&saying.mark()) {
                // the mark only names it: two texts may have the same one, and then the saying stays
                if whole(conn, now, *number)?.is_some_and(|again| again.person == saying.person && again.text == saying.text) {
                    match doubled.last_mut().filter(|piece| piece.len() < PIECE) {
                        Some(piece) => piece.extend(&saying.lines),
                        None => doubled.push(saying.lines.clone()),
                    }
                }
            }
            Ok(())
        })?;
    }
    Ok(Some((now, doubled)))
}

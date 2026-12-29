//! The search: the index and the tail name the lines that may hold the words, and the rule of the words judges the saying each of them is in.

use crate::{units, Result, Sort, Sorts, Store};
use lico_fmindex::{Fm, Mapped};
use lico_search::bot_find::{fold, Terms};
use rusqlite::{Connection, OptionalExtension};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Instant;

/// In a unit that has a word in more lines than this, the lines are read in their order: that is quicker than to go to each of them.
const PLACES: usize = 8192;
/// So many lines are read by one statement: no search holds the write-ahead log for long, and the time is looked at in between.
const BLOCK: i64 = 4096;
/// After so many places in a unit, or lines by their number, the time is looked at: each may be a page that has to come from the disk.
const STEP: usize = 64;

/// Whether the time is up. A part of it is for the choice of the word, so that something is left to read lines with it.
#[derive(Clone, Copy)]
pub(crate) struct Time<'a> {
    pub choice: &'a dyn Fn() -> bool,
    pub all: &'a dyn Fn() -> bool,
}

/// The newest saying of a conversation that holds every word, of the sorts that were asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// The first line of the saying, and when it was said.
    pub seq: i64,
    pub at: i64,
    pub person: bool,
    pub sort: Sort,
    /// The whole saying, line by line.
    pub text: String,
}

/// What a search found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// By the conversation.
    pub hits: HashMap<String, Hit>,
    /// Everything was looked at. Else the time was up: a conversation that is not among the hits may hold the words all the same.
    pub whole: bool,
}

/// The name of a conversation, whether it is that of a sub-agent, and how new the row is: what the conversation has now is the newest, then what was set aside last.
type Of = (Rc<str>, bool, i64);

/// Where a line belongs.
struct At {
    talk: i64,
    saying: i64,
    between: bool,
}

/// The sayings that were judged so far.
struct Judge<'a> {
    conn: &'a Connection,
    terms: &'a Terms,
    sorts: Sorts,
    time: Time<'a>,
    done: HashSet<(i64, i64)>,
    /// The conversations that were met, by the number of their row. None: it was forgotten.
    talks: HashMap<i64, Option<Of>>,
    /// By the name, which the rows a conversation has now share with those that are aside. With each, how new its row is.
    hits: HashMap<Rc<str>, (i64, Hit)>,
}

impl Judge<'_> {
    fn of(&mut self, talk: i64) -> Result<Option<Of>> {
        if let Some(of) = self.talks.get(&talk) {
            return Ok(of.clone());
        }
        let of = self.conn.prepare_cached("SELECT handle, sub, CASE aside WHEN 0 THEN 9223372036854775807 ELSE aside END FROM talk WHERE id = ?1")?.query_row([talk], |r| Ok((r.get::<_, String>(0)?.into(), r.get(1)?, r.get(2)?))).optional()?;
        self.talks.insert(talk, of.clone());
        Ok(of)
    }

    /// Whether the saying of a line has to be judged: it is of a sort that was asked for, its conversation has no hit in this row or a newer one, and it was not judged yet.
    fn wants(&mut self, line: &At) -> Result<Option<(Rc<str>, i64, Sort)>> {
        let Some((name, sub, new)) = self.of(line.talk)? else { return Ok(None) };
        let sort = if sub { Sort::Sub } else if line.between { Sort::Between } else { Sort::Main };
        Ok((self.sorts.has(sort) && self.hits.get(&name).is_none_or(|(hit, _)| *hit < new) && !self.done.contains(&(line.talk, line.saying))).then_some((name, new, sort)))
    }

    /// Judges the saying of a line, for which `wants` gave the rest. The lines of one row have to come from the newest to the oldest. The rows need not: what was taken from a damaged store was written last and is
    /// older than what the conversation has now.
    fn judge(&mut self, line: &At, (name, new, sort): (Rc<str>, i64, Sort)) -> Result<()> {
        self.done.insert((line.talk, line.saying));
        if let Some(Whole { seq, at, person, text }) = whole(self.conn, line.talk, line.saying)?.filter(|whole| self.terms.in_all(&whole.text)) {
            self.hits.insert(name, (new, Hit { seq, at, person, sort, text }));
        }
        Ok(())
    }

    /// Reads the lines `first..=last` as they are, from the end. First where they belong, then the text of those that count: of a common word most conversations have a hit soon. False: the time was up.
    fn read(&mut self, first: i64, last: i64, word: &str) -> Result<bool> {
        let mut below = last.saturating_add(1);
        loop {
            if (self.time.all)() {
                return Ok(false);
            }
            let lines = self.conn.prepare_cached("SELECT id, talk, saying, agents FROM line WHERE id >= ?1 AND id < ?2 ORDER BY id DESC LIMIT ?3")?
                .query_map([first, below, BLOCK], |r| Ok((r.get(0)?, At { talk: r.get(1)?, saying: r.get(2)?, between: r.get(3)? })))?.collect::<rusqlite::Result<Vec<(i64, At)>>>()?;
            let mut text = self.conn.prepare_cached("SELECT text FROM line WHERE id = ?1")?;
            for (id, line) in &lines {
                let Some(wanted) = self.wants(line)? else { continue };
                let mut rows = text.query([id])?;
                let Some(r) = rows.next()? else { continue }; // it was forgotten meanwhile
                if fold(r.get_ref(0)?.as_str().map_err(|_| crate::Error::Damaged)?).contains(word) {
                    self.judge(line, wanted)?;
                }
            }
            match lines.last() {
                Some((id, _)) if lines.len() as i64 == BLOCK => below = *id,
                _ => return Ok(true),
            }
        }
    }
}

impl Store {
    /// The conversations in which one saying of the sorts asked for holds every word of `terms`, each with its newest such saying.
    pub fn find(&self, terms: &Terms, sorts: Sorts, deadline: Instant) -> Result<Found> {
        let now = Instant::now();
        let half = now + deadline.saturating_duration_since(now) / 2;
        self.find_in(terms, sorts, Time { choice: &|| Instant::now() >= half, all: &|| Instant::now() >= deadline })
    }

    pub(crate) fn find_in(&self, terms: &Terms, sorts: Sorts, time: Time) -> Result<Found> {
        let mut before: HashMap<String, Hit> = HashMap::new();
        self.seen(self.with_reader(|conn| loop {
            let settled = self.settled.load(Ordering::SeqCst);
            let mut found = self.find_with(conn, terms, sorts, time)?;
            if !found.whole {
                // what was found the time before is true all the same, and a hit of this time is the newer one
                for (name, hit) in std::mem::take(&mut before) {
                    if !found.hits.contains_key(&name) && is_known(conn, &name)? {
                        found.hits.insert(name, hit);
                    }
                }
                return Ok(found);
            }
            // A saying that was aside may have been removed before the search came to it, and stand among lines that were written after the search began: then it is looked for once more.
            if self.settled.load(Ordering::SeqCst) == settled {
                return Ok(found);
            }
            before.extend(found.hits);
        }))
    }

    fn find_with(&self, conn: &Connection, terms: &Terms, sorts: Sorts, time: Time) -> Result<Found> {
        let units = self.units(); // the lines up to the last of these are in them, and the newer ones are read, also when a unit is made of them meanwhile
        // One word for all units: a saying may begin in one unit and end in the next, and the line with this word is in one of them. It is the rarest of those that could be counted in the time for that.
        let places = |word: &str| units.iter().filter_map(|u| u.fm.as_ref()).try_fold(0, |sum, fm| (!(time.choice)()).then(|| sum + fm.count(&units::indexed(word))));
        let counted = terms.words().iter().map_while(|word| Some((places(word)?, word))).min_by_key(|(places, _)| *places);
        let Some(word) = counted.map(|(_, word)| word).or(terms.words().iter().max_by_key(|word| word.len())) else { return Ok(Found { whole: true, ..Found::default() }) };
        let mut judge = Judge { conn, terms, sorts, time, done: HashSet::new(), talks: HashMap::new(), hits: HashMap::new() };
        let mut whole = judge.read(units.last().map_or(0, |u| u.last + 1), i64::MAX - 1, word)?;
        for unit in units.iter().rev() {
            if !whole {
                break;
            }
            whole = match unit.fm.as_ref().map_or(Named::Not, |fm| named(fm, word, time)) {
                Named::Late => false,
                Named::Docs(docs) => {
                    let mut lines: Vec<i64> = docs.iter().filter_map(|doc| unit.line(*doc)).collect();
                    lines.sort_unstable();
                    let mut in_time = true;
                    for (n, line) in lines.iter().rev().enumerate() {
                        if n % STEP == 0 && (time.all)() {
                            in_time = false;
                            break;
                        }
                        let of = conn.prepare_cached("SELECT talk, saying, agents FROM line WHERE id = ?1")?.query_row([line], |r| Ok(At { talk: r.get(0)?, saying: r.get(1)?, between: r.get(2)? })).optional()?;
                        let Some(of) = of else { continue }; // it was forgotten
                        if let Some(wanted) = judge.wants(&of)? {
                            judge.judge(&of, wanted)?;
                        }
                    }
                    in_time
                }
                Named::Not => judge.read(unit.first, unit.last, word)?, // too common, or the unit cannot be used
            };
        }
        units.iter().filter_map(|u| u.fm.as_ref()).for_each(|fm| fm.image().release());
        let mut hits = HashMap::new();
        for (name, (_, hit)) in judge.hits {
            if is_known(conn, &name)? { // (one that was forgotten meanwhile is left out)
                hits.insert(name.to_string(), hit);
            }
        }
        Ok(Found { hits, whole })
    }
}

/// What a unit says of a word.
enum Named {
    /// The lines that hold it, by their number in the unit.
    Docs(Vec<usize>),
    /// Nothing: there are too many, or the index is not whole.
    Not,
    Late,
}

/// The lines of a unit that hold the word. The walk goes from place to place of the file, and each may have to come from the disk: so the time is looked at in between.
fn named(fm: &Fm<Mapped>, word: &str, time: Time) -> Named {
    if (time.all)() {
        return Named::Late;
    }
    let (first, end) = fm.range(&units::indexed(word));
    if end - first > PLACES {
        return Named::Not;
    }
    let mut docs = Vec::new();
    for row in first..end {
        if (row - first) % STEP == STEP - 1 && (time.all)() {
            return Named::Late;
        }
        match fm.position(row).and_then(|at| fm.doc_of(at)) {
            Some((doc, _)) => docs.push(doc),
            None => return Named::Not,
        }
    }
    docs.sort_unstable();
    docs.dedup();
    Named::Docs(docs)
}

fn is_known(conn: &Connection, name: &str) -> Result<bool> {
    Ok(conn.prepare_cached("SELECT 1 FROM talk WHERE handle = ?1")?.exists([name])?)
}

/// A saying with all its lines.
pub(crate) struct Whole {
    pub seq: i64,
    pub at: i64,
    pub person: bool,
    pub text: String,
}

pub(crate) fn whole(conn: &Connection, talk: i64, saying: i64) -> Result<Option<Whole>> {
    let mut ask = conn.prepare_cached("SELECT seq, at, person, text FROM line WHERE talk = ?1 AND saying = ?2 ORDER BY id")?;
    let mut rows = ask.query([talk, saying])?;
    let mut whole: Option<Whole> = None;
    while let Some(r) = rows.next()? {
        let text = r.get_ref(3)?.as_str().map_err(|_| crate::Error::Damaged)?;
        match &mut whole {
            Some(whole) => {
                whole.text.push('\n');
                whole.text.push_str(text);
            }
            None => whole = Some(Whole { seq: r.get(0)?, at: r.get(1)?, person: r.get(2)?, text: text.to_string() }),
        }
    }
    Ok(whole)
}

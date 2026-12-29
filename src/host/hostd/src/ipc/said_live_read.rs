//! How a record is read on into the store of what was said (`said_live.rs`): from the place the store has it to, a page at a time, with what the conversation is said before its lines.

use super::*;

impl Live {
    /// The record of a conversation at the place the store has it to: one that was kept open, or opened now. None: the record has no such place.
    pub(super) fn at_its_place(&self, source: &Source, next: u64, mark: u64) -> Result<Option<After>, Refusal> {
        let kept = locked(&self.open).remove(&source.handle);
        if let Some((_, _, mut record)) = kept.filter(|(at, place, _)| *at == source.path && *place == next) {
            if record.holds() {
                return Ok(Some(record));
            }
        }
        After::open(&source.program, &source.path, next, mark)
    }

    /// Reads a conversation on from where the store has it: one page, or all there is. `stamp` is how the record was before.
    pub(super) fn read_on(&self, source: &Source, stamp: Stamp, one: bool) -> Result<End, Trouble> {
        let handle = &source.handle;
        let mut reached = self.store.reached(handle)?.unwrap_or_default();
        let mut note = Note::parse(&reached.note);
        // (a saying of agy that was taken unfinished may have been finished since, at a place that was passed)
        let was_running = note.running && note.read != Some(stamp);
        let kept = if was_running { None } else { self.at_its_place(source, reached.next.max(0) as u64, note.mark)? };
        let mut record = match kept {
            Some(record) => record,
            None => {
                let record = After::open(&source.program, &source.path, 0, 0)?.ok_or(Trouble::Record("the record has no start".into()))?;
                let _pass = pass();
                self.store.set_aside(handle)?; // the record is another one than it was: all of it is read again, and what it has no more is kept
                (reached, note) = (Reached::default(), Note::default());
                record
            }
        };
        let old = |than: Duration| age(stamp).is_some_and(|age| age >= than);
        let (mut newest, mut untold) = (0, reached.next == 0);
        note.unsettled |= untold; // (also when it was not set aside now: a damaged store may have given back what it had)
        loop {
            let page = record.page(PAGE, !old(WAIT))?;
            let Some(lines) = lines_of(&page, &mut note, old(SETTLED)) else { return Ok(End::Later) }; // only events so far: the messages may follow, and the place stays
            note.running |= page.running;
            note.mark = page.mark;
            if page.cut {
                eprintln!("lico-host: a saying in a conversation of {} is longer than any that is kept: its end is not in the store of what was said", source.program);
            }
            let read = (!page.more && !page.unfinished && !is_young(&source.program, stamp)).then_some(stamp);
            note.read = read.filter(|_| !note.unsettled);
            let first = lines.iter().find(|line| line.person).filter(|_| !note.person);
            if untold || first.is_some() {
                let head = Some(source).filter(|source| untold && source.unnamed).and_then(|source| lico_records::head(&source.program, &source.path, &derive_auto_title));
                let begun = first.map(|first| (first.between, lines.iter().filter(|line| line.person).find_map(|line| derive_auto_title(&line.text)).unwrap_or_default()));
                let anew = std::mem::take(&mut untold);
                if anew {
                    let _pass = pass(); // (never two at once: the second would rest for ever while the hand-over waits for the first)
                    self.store.add(handle, &Reached::default(), &[])?;
                }
                // before the lines: a host that is killed after them would never say it
                self.tell(handle, |known| {
                    let mut about = about_of(source, known);
                    if anew && about.gone {
                        about.at = known.map_or(0, |known| known.at);
                    }
                    if let Some(head) = &head {
                        about.title = bot_find::redact(head.title.as_deref().unwrap_or_default()).into_owned();
                        about.folder = head.folder.clone().unwrap_or_default();
                        about.sub |= head.sub;
                        if let Some(parent) = head.parent.as_deref().filter(|_| about.parent.is_empty()) {
                            about.parent = source.beside(parent);
                        }
                    }
                    if let Some((between, title)) = &begun {
                        about.begun = *between;
                        if about.title.is_empty() {
                            about.title = title.clone();
                        }
                    }
                    about
                })?;
                note.person |= first.is_some();
            }
            newest = lines.iter().map(|line| line.at).fold(newest, i64::max);
            self.tell_the_time(source, newest)?; // before the lines too
            reached = Reached { next: page.next as i64, note: note.text() };
            {
                let _pass = pass(); // (for the writing alone: the reading may take seconds)
                self.store.add(handle, &reached, &lines)?;
            }
            if one || !page.more {
                if one && source.program == "agy" {
                    let mut open = locked(&self.open);
                    if open.len() >= KEPT_OPEN {
                        open.clear();
                    }
                    open.insert(handle.clone(), (source.path.clone(), page.next, record));
                }
                if page.more || page.unfinished {
                    return Ok(if page.more { End::More } else { End::Later });
                }
                if std::mem::take(&mut note.unsettled) {
                    if self.store.settle(handle, pass)? {
                        self.tidy_up();
                    }
                    note.read = read;
                    let _pass = pass();
                    self.store.add(handle, &Reached { next: reached.next, note: note.text() }, &[])?; // only now is nothing left to do with this record
                }
                return Ok(End::Read);
            }
            self.brake()?;
        }
    }

    /// Of a conversation whose record is gone, the time of its newest saying is the time of it: a copy says only when it was made.
    fn tell_the_time(&self, source: &Source, newest: i64) -> Result<(), Trouble> {
        if !source.about.gone || newest == 0 {
            return Ok(());
        }
        self.tell(&source.handle, |known| {
            let known = known.cloned().unwrap_or_default();
            About { at: newest.max(known.at), ..known }
        })
    }
}

/// The lines of a page as the store keeps them: every saying with a number of its own, without the value of a secret. None: a Codex record that may still say in messages what it told as events.
pub(super) fn lines_of(page: &Page, note: &mut Note, settled: bool) -> Option<Vec<Line>> {
    note.own |= !page.said.is_empty();
    let said = if note.own || page.told.is_empty() { &page.said } else if settled { &page.told } else { return None };
    let mut lines = Vec::new();
    for (place, one) in said {
        note.sayings += 1;
        let between = is_between(one.user, &one.text, &mut note.between);
        let text = bot_find::redact(&one.text);
        let at = one.at.map_or(0, |at| at as i64);
        lines.extend(text.lines().filter(|l| !l.trim().is_empty()).map(|l| Line { seq: *place as i64, saying: note.sayings, at, person: one.user, between, text: l.to_string() }));
    }
    Some(lines)
}

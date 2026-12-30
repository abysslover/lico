//! What the store of what was said (`said_live.rs`) tells a search: the conversations it answers for, the sayings it found, and those whose records have to be read.

use super::*;

/// A conversation that only the store has, as an item of the list of the conversations: one without a record, which only the store answers for. None: the name is of no program.
pub(super) fn item_of(handle: &str, about: &About) -> Option<ChatItem> {
    let (program, rest) = handle.split_once(':')?;
    let (id, account) = rest.split_once('@').map_or((rest, None), |(id, account)| (id, Some(account)));
    let account = account.or_else(|| crate::native::id_of(program)).map(str::to_string); // (the home of the person has a name too, and without it the window would open the conversation in the default account)
    let title = if about.title.is_empty() { program.to_string() } else { about.title.clone() };
    Some(ChatItem {
        provider: program.into(), provider_session: id.into(), account, account_label: None, ssh_host: None, cwd: Some(about.folder.clone()).filter(|folder| !folder.is_empty()), global: about.folder.is_empty(), title,
        updated_at: about.at.max(0) as u64, open_session: None, open_state: None, file: None, turns: None, recorded: false, live: None, subagents: 0, deleted: false,
    })
}

/// What the store tells a search.
pub(in crate::ipc) struct Kept {
    pub(super) found: Found,
    /// How the record of each conversation was that the store has to its end, and whether it was looked at a moment ago.
    pub(super) known: HashMap<String, (Stamp, bool)>,
    /// Old records are still read into the store.
    pub(super) filling: bool,
}

/// Asks the store for the words in sayings of the sorts that are wanted. None when this host has none, or it cannot be read.
pub(in crate::ipc) fn ask(terms: &Terms, sorts: Sorts, deadline: Instant) -> Option<Kept> {
    opened(deadline)?.ask(terms, sorts, deadline)
}

/// Runs a read-only conversation report over the live `lico-said` store (or opens `<state>/said/said.sqlite` read-only if the live threads have not started yet).
pub(in crate::ipc) fn report(state: &Path, query: &lico_said::ReportQuery<'_>) -> Option<lico_said::TalkReport> {
    if let Some(live) = live() {
        if !live.store.is_damaged() {
            return live.store.report(query).ok();
        }
        return None;
    }
    let dir = lico_said::folder(state);
    if !dir.join("said.sqlite").exists() {
        return None;
    }
    Store::open(&dir).ok()?.report(query).ok()
}

impl Kept {
    /// Whether the store answers for a conversation whose record is `now` as it is: it found the words in it, or it has all of it and was looked through to the end (what was said in the last second may be on
    /// its way), or nothing else has it. The record of any other is read.
    pub(in crate::ipc) fn knows(&self, item: &ChatItem, now: impl FnOnce() -> Option<Stamp>) -> bool {
        let handle = handle_of(item);
        !item.recorded || self.found.hits.contains_key(&handle) || (self.found.whole && self.known.get(&handle).is_some_and(|(read, lately)| *lately || now() == Some(*read)))
    }

    /// The newest saying of a conversation that holds every word, as the reading of its record would give it. `Empty`: none does.
    pub(in crate::ipc) fn read(&self, item: &ChatItem) -> Result<lico_records::Found, Refusal> {
        let program = lico_records::PROGRAMS.into_iter().find(|p| *p == item.provider).unwrap_or("claude");
        match self.found.hits.get(&handle_of(item)) {
            Some(hit) => {
                let said = Said { user: hit.person, text: hit.text.clone(), at: u64::try_from(hit.at).ok().filter(|at| *at > 0) };
                Ok(lico_records::Found { program, id: item.provider_session.clone(), versions: Vec::new(), folder: None, title: None, said: vec![said], left_out: 0, skipped: 0 })
            }
            None => Err(Refusal::Empty),
        }
    }

    /// Whether the time was up before all was looked through: what is not found then may be there.
    pub(in crate::ipc) fn is_cut(&self) -> bool {
        !self.found.whole
    }

    /// Of which sort the saying is that was found in a conversation.
    pub(in crate::ipc) fn sort(&self, item: &ChatItem) -> Option<Sort> {
        self.found.hits.get(&handle_of(item)).map(|hit| hit.sort)
    }

    /// Puts the conversations the store has into the plan of a search that was made for the others: `known` says of each of `items` whether it is one of them.
    pub(in crate::ipc) fn join(&self, plan: &mut Plan, items: &[ChatItem], known: &[bool]) {
        let (mut ways, mut masks) = (std::mem::take(&mut plan.ways).into_iter(), std::mem::take(&mut plan.piece_masks).into_iter());
        for known in known {
            plan.ways.push(if *known { Way::Kept } else { ways.next().unwrap_or(Way::Plain) });
            plan.piece_masks.push(if *known { 0 } else { masks.next().unwrap_or(0) });
        }
        let count = known.iter().filter(|known| **known).count();
        let note = &mut plan.note;
        if !self.is_cut() {
            note.unread += items.iter().zip(known).filter(|(item, known)| **known && !self.found.hits.contains_key(&handle_of(item))).count();
        }
        note.covered += count;
        note.late += usize::from(!self.found.whole);
        (note.ready, note.failed) = (true, None);
        note.state = match (self.filling, note.uncovered) {
            (true, _) => "building",
            (false, 0) => "fresh",
            (false, _) => "partial",
        };
    }
}

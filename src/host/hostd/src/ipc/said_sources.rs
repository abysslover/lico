//! Every record of a conversation of this machine, for the store of what was said (M33-P52): those of the Chats list, those no list has (the sub-agents, and the conversations of agy that nobody typed at its own
//! prompt), and those that their program deleted and only the archive of `lico archive` still has.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use lico_agy_store::Summary;
use lico_core::wire::derive_auto_title;
use lico_said::About;

use super::bots_chats::{handle_of, listed, stamp_at};
use crate::chats::ChatItem;
use crate::core::Shared;

/// The size of a record and the time of its last change.
pub(super) type Stamp = (u64, i64);

/// How often the archive is walked: a pass that adds to it is made every half hour.
const COPIES: Duration = Duration::from_secs(1800);

/// A record the store is filled from.
#[derive(Debug, Clone)]
pub(super) struct Source {
    /// The name of the conversation, as a search gives it.
    pub(super) handle: String,
    pub(super) program: String,
    /// The id its program gives it.
    pub(super) id: String,
    pub(super) path: PathBuf,
    /// How the record was when it was listed.
    pub(super) stamp: Stamp,
    pub(super) about: About,
    /// Its title and what it is are not known from the list: its beginning says them.
    pub(super) unnamed: bool,
}

impl Source {
    /// How the record is now. None: it is gone.
    pub(super) fn now(&self) -> Option<Stamp> {
        stamp_at(&self.program, &self.path)
    }

    /// The name of another conversation of the same program and account.
    pub(super) fn beside(&self, id: &str) -> String {
        handle(&self.program, id, self.handle.split_once('@').map(|(_, account)| account))
    }
}

/// The folder a program keeps its records in, of the person or of an account, or the copy of one in the archive.
struct Folder {
    program: &'static str,
    account: Option<String>,
    at: PathBuf,
}

/// What is remembered from one walk to the next.
#[derive(Default)]
pub(super) struct Walk {
    copies: Option<(Instant, Vec<Source>)>,
    /// What agy says of its conversations, by the file it says it in, with how that file was.
    names: HashMap<PathBuf, (Option<Stamp>, HashMap<String, Summary>)>,
}

impl Walk {
    /// Every record, those written last first and those that only the archive has at the end.
    pub(super) fn every(&mut self, shared: &Shared) -> Result<Vec<Source>, &'static str> {
        let listed = listed(shared)?.iter().filter_map(|item| of_item(shared, item)).collect();
        Ok(self.gather(listed, &folders(shared)))
    }

    /// `listed`, and beside it what is in `folders` and in the archive. Of two records of one conversation the first is taken.
    fn gather(&mut self, listed: Vec<Source>, folders: &[Folder]) -> Vec<Source> {
        let mut all: HashMap<String, Source> = HashMap::new();
        for source in listed {
            all.entry(source.handle.clone()).or_insert(source);
        }
        for folder in folders {
            self.walk(folder, false, &mut all);
        }
        if self.copies.as_ref().is_none_or(|(at, _)| at.elapsed() >= COPIES) {
            let mut copies = HashMap::new();
            for copy in lico_archive::copies() {
                self.walk(&Folder { program: copy.program, account: copy.account, at: copy.at }, true, &mut copies);
            }
            self.copies = Some((Instant::now(), copies.into_values().collect()));
        }
        for copy in self.copies.iter().flat_map(|(_, copies)| copies) {
            if !all.contains_key(&copy.handle) {
                all.insert(copy.handle.clone(), copy.clone());
            }
        }
        let mut all: Vec<Source> = all.into_values().collect();
        all.sort_by(|a, b| (a.about.gone, b.stamp.1, &a.handle).cmp(&(b.about.gone, a.stamp.1, &b.handle)));
        all
    }

    fn walk(&mut self, folder: &Folder, gone: bool, all: &mut HashMap<String, Source>) {
        if folder.program == "agy" {
            self.read_names(folder);
        }
        for place in lico_records::every(folder.program, &folder.at) {
            let handle = handle(folder.program, &place.id, folder.account.as_deref());
            if all.contains_key(&handle) {
                continue;
            }
            let Some(stamp) = stamp_at(folder.program, &place.path) else { continue };
            // (a copy has no such file beside it: the names of agy's conversations stay in the file of agy when the conversation is deleted)
            let name = self.names.values().find_map(|(_, names)| names.get(&place.id)).filter(|_| folder.program == "agy");
            let mut about = About { sub: place.sub, parent: place.parent.map(|id| self::handle(folder.program, &id, folder.account.as_deref())).unwrap_or_default(), at: stamp.1 / 1_000_000_000, gone, ..About::default() };
            if let Some(name) = name {
                (about.sub, about.title, about.folder) = (name.sub, derive_auto_title(&name.title).unwrap_or_default(), name.folder.clone().unwrap_or_default());
                about.parent = name.parent.as_deref().map(|id| self::handle(folder.program, id, folder.account.as_deref())).unwrap_or_default();
            }
            let source = Source { handle: handle.clone(), program: folder.program.into(), id: place.id, path: place.path, stamp, about, unnamed: name.is_none() };
            all.insert(handle, source);
        }
    }

    fn read_names(&mut self, folder: &Folder) {
        let file = folder.at.join("conversation_summaries.db");
        let now = stamp_at("agy", &file);
        if now.is_none() || self.names.get(&file).is_some_and(|(then, _)| *then == now) {
            return;
        }
        match lico_agy_store::summaries(&folder.at) {
            Ok(names) => drop(self.names.insert(file, (now, names))),
            Err(_) => self.names.entry(file).or_default().0 = now, // the names it had stay, and it is read again when it has changed
        }
    }
}

/// The record of a conversation of the Chats list. None: it has none on this machine.
pub(super) fn of_item(shared: &Shared, item: &ChatItem) -> Option<Source> {
    let path = match item.provider.as_str() {
        "agy" => lico_agy_store::store_path(&super::continued::home_for(shared, "agy", item.account.as_deref())?, &item.provider_session)?,
        _ => item.file.clone()?,
    };
    let stamp = stamp_at(&item.provider, &path)?;
    let sub = item.provider == "claude" && item.provider_session.starts_with("agent-"); // (the record of a sub-agent of an older Claude: its beginning says whose it is)
    let about = About { sub, title: item.title.clone(), folder: item.cwd.clone().unwrap_or_default(), at: item.updated_at as i64, ..About::default() };
    Some(Source { handle: handle_of(item), program: item.provider.clone(), id: item.provider_session.clone(), path, stamp, about, unnamed: sub })
}

/// The name of a conversation, as `bots_chats::handle_of` gives it. `account` is none for the home of the person.
fn handle(program: &str, id: &str, account: Option<&str>) -> String {
    account.map_or_else(|| format!("{program}:{id}"), |account| format!("{program}:{id}@{account}"))
}

/// The folders of the three programs: those of the person, and those of each account that is on this machine.
fn folders(shared: &Shared) -> Vec<Folder> {
    let inside = |program: &str, home: PathBuf| if program == "agy" { home.join(".gemini").join("antigravity-cli") } else { home };
    let mut folders: Vec<Folder> = lico_records::PROGRAMS.into_iter().filter_map(|program| Some(Folder { program, account: None, at: inside(program, super::continued::home_for(shared, program, None)?) })).collect();
    let accounts = crate::accounts::of(shared).lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for account in accounts.list_snapshot().into_iter().filter(|account| account.ssh_host.is_none()) {
        let Some(program) = lico_records::PROGRAMS.into_iter().find(|program| *program == account.provider) else { continue };
        if let Some(homes) = accounts.homes(&account.id).filter(|homes| homes.provider_home.is_absolute()) {
            folders.push(Folder { program, account: Some(account.id), at: inside(program, homes.provider_home) });
        }
    }
    folders
}

/// The records under folders that are named `program=folder` with colons between them (the measurement of `said_live`).
#[cfg(test)]
pub(super) fn in_folders(named: &str) -> Vec<Source> {
    let folders: Vec<Folder> = named
        .split(':')
        .map(|one| {
            let (program, at) = one.split_once('=').unwrap();
            Folder { program: lico_records::PROGRAMS.into_iter().find(|known| *known == program).unwrap(), account: None, at: at.into() }
        })
        .collect();
    Walk { copies: Some((Instant::now(), Vec::new())), ..Walk::default() }.gather(Vec::new(), &folders)
}

#[cfg(test)]
#[path = "../../../../../tests/host/hostd/unit/ipc/said_sources_tests.rs"]
mod tests;

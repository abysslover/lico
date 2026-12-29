//! The seat of a project (M33-P20, the owner's words of 2026-12-27: what their `start_agent.sh` did). A project folder may say how the session that works on it is called: in `.lico/project.json`
//! (`name`), the place for what Lico knows of a project, or in the older `agent_project.json` (`title`). An agent that asks for a session in that folder gets the one that sits there, or a new one of
//! exactly that name; a folder without either is as any other. Such a file may come with a repository of somebody else: it gives a name and nothing more, never a permission nor a command.

use crate::core::{Reply, Shared};
use crate::kept::Settings;
use crate::session::State;
use serde_json::{Map, Value};
use std::path::Path;

/// The folder of a project that is Lico's (its skills are there too), and the file in it that is about the project itself.
pub(crate) const OWN: &str = ".lico";
pub(crate) const ABOUT: &str = "project.json";
/// The older file, which other tools of a project write too: read, never written.
pub(crate) const FILE: &str = "agent_project.json";
/// The most characters of a name that an agent or a folder gives a session.
pub(crate) const NAME_CHARS: usize = 36;
const MOST: u64 = 16 * 1024;

/// The name the folder gives its session: Lico's own file says it, else the older one.
pub(crate) fn title(folder: &str) -> Option<String> {
    let folder = Path::new(folder);
    let own = folder.join(OWN);
    let said = own.symlink_metadata().is_ok_and(|m| m.is_dir()).then(|| about(&own.join(ABOUT))).flatten();
    said.and_then(|m| name_of(&m, "name")).or_else(|| name_of(&about(&folder.join(FILE))?, "title"))
}

/// What a file about a project holds: a plain small file of this place (no link) with one JSON object.
fn about(path: &Path) -> Option<Map<String, Value>> {
    std::fs::symlink_metadata(path).ok().filter(|m| m.is_file() && m.len() <= MOST)?;
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// The name under `key`; one that a session may not be called is none.
fn name_of(said: &Map<String, Value>, key: &str) -> Option<String> {
    let name = said.get(key)?.as_str()?.trim();
    let fits = !name.is_empty() && name.chars().count() <= NAME_CHARS && crate::wire::valid_name(name) && lico_text::leads::agent_text(name).removed == 0;
    fits.then(|| crate::transfer::label("", Some(name), None))
}

/// Keeps `name` as the project's in `.lico/project.json`, made now when it is not there. Whatever else the file says stays, and a file that is not understood is left as it is.
pub(crate) fn keep(folder: &str, name: &str) -> bool {
    let own = Path::new(folder).join(OWN);
    if std::fs::create_dir(&own).is_err() && !own.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return false;
    }
    let path = own.join(ABOUT);
    let old = if path.symlink_metadata().is_ok() { about(&path) } else { Some(Map::new()) };
    let Some(mut said) = old else { return false };
    said.insert("name".into(), name.into());
    if name_of(&said, "name").as_deref() != Some(name) {
        return false;
    }
    let next = own.join(format!(".{ABOUT}.{}", lico_util::random::random_hex(6)));
    let done = std::fs::write(&next, format!("{:#}\n", Value::Object(said))).and_then(|()| std::fs::rename(&next, &path));
    if done.is_err() {
        let _ = std::fs::remove_file(&next);
    }
    done.is_ok()
}

/// The answer to a `session.create` that asked for its name to be the project's too (`keep_name`), with whether it is kept now (`name_kept`). Only a session that works in the folder
/// itself, on this computer, says anything about the project.
pub(crate) fn kept(shared: &Shared, asked: bool, mut made: Map<String, Value>) -> Map<String, Value> {
    if asked {
        let id = made.get("session").and_then(Value::as_str).unwrap_or_default();
        let place = crate::core::find(shared, id).and_then(|s| {
            let s = s.lock().unwrap();
            let far = s.settings.target.as_ref().is_some_and(|t| t.ssh_host.is_some());
            let (folder, name) = (s.settings.cwd.clone()?, s.settings.name.clone()?);
            (!far && s.settings.worktree_repo.is_none()).then_some((folder, name))
        });
        made.insert("name_kept".into(), place.is_some_and(|(folder, name)| keep(&folder, &name)).into());
    }
    made
}

/// A session that has the name an agent asks for.
pub(crate) struct Holder {
    pub id: String,
    pub kind: &'static str,
    pub running: bool,
    /// It works in the folder that was asked for (or neither has one).
    pub here: bool,
}

/// What stood behind the name of a session that an agent made, until 2026-12-29.
const MADE_BY: &str = " - made by ";

/// The session that `name` stands for: one of that folder, a running one before one that is off, the one last used of these; else a running one of another folder. Names are told apart as `@Name` does it:
/// in any case of the letters, and without who made the session, which older names still say. A conversation the person put away has no name to give.
pub(crate) fn holder(shared: &Shared, folder: Option<&str>, name: &str) -> Option<Holder> {
    let low = name.to_lowercase();
    let all: Vec<_> = shared.sessions.read().unwrap().clone();
    let named = all.into_iter().filter_map(|found| {
        let s = found.lock().unwrap();
        let its = s.settings.name.as_deref()?.to_lowercase();
        let exact = its == low;
        let (running, here) = (s.state == State::Running, s.settings.cwd.as_deref() == folder && s.settings.worktree_repo.is_none());
        let stands = exact || its.split_once(MADE_BY).is_some_and(|(base, _)| base == low);
        let counts = !low.is_empty() && !s.purged && !crate::chats::archived::shown(&s) && stands && (running || (here && s.state == State::Disconnected));
        counts.then(|| ((here, running, exact, s.last_active_at), Holder { id: s.id.clone(), kind: s.provider, running, here }))
    });
    named.max_by_key(|(rank, _)| *rank).map(|(_, holder)| holder)
}

/// The running session of that name in that folder.
pub(crate) fn taken(shared: &Shared, folder: &str, title: &str) -> Option<String> {
    let all: Vec<_> = shared.sessions.read().unwrap().clone();
    all.into_iter().find_map(|found| {
        let s = found.lock().unwrap();
        let sits = !s.purged && s.state == State::Running && s.settings.name.as_deref() == Some(title) && s.settings.cwd.as_deref() == Some(folder);
        sits.then(|| s.id.clone())
    })
}

/// The name for a session a person opens in `folder` without giving one: the project's, when no session of that name sits there now.
fn free(shared: &Shared, folder: &str) -> Option<String> {
    title(folder).filter(|t| taken(shared, folder, t).is_none())
}

/// Names a new session of a project folder of this computer that was given no name. A conversation that is gone on with keeps its own, and a worktree is not the seat.
pub(crate) fn name_it(shared: &Shared, chosen: &mut Settings) {
    if chosen.name.is_none() && chosen.resume_id.is_none() && !chosen.resume_latest && chosen.worktree_repo.is_none() && chosen.worktree_branch.is_none() {
        chosen.name = chosen.cwd.as_deref().and_then(|folder| free(shared, folder));
    }
}

/// Socket op `folder.git` for a folder of this computer, with the name (`project`) that a session opened there without one gets.
pub(crate) fn folder_about(shared: &Shared, cwd: &str) -> Reply {
    let mut said = crate::worktree::folder_git_op(shared, cwd)?;
    let folder = (!said.contains_key("reason")).then(|| crate::folder_check::check_folder(shared, cwd.trim()).ok()).flatten();
    if let Some(name) = folder.and_then(|folder| free(shared, &folder)) {
        said.insert("project".into(), name.into());
    }
    Ok(said)
}

/// The first words of a new session of the seat to which its maker gave none.
pub(crate) fn first_words(title: &str) -> String {
    format!("You are {title}, the session that works on the project of this folder. Read its AGENTS.md (or CLAUDE.md) and its PLAN.md, where they are there. Begin no work and change nothing yet: say in two or three sentences, in the language of those files, where the project stands, and wait for the next message.")
}

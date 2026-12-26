//! The conversations the person put away (`M31-P07o`, the owner's words of 2026-12-25): an archived one is read and not gone on with, so a click on its card by mistake starts no program and does
//! not make it the newest. The provider's own record is not touched. What is archived is a sidecar file of the state folder, `archived.json` (owner-only, replaced atomically), read once when the
//! host starts and kept in memory: the parts of the host ask at every status line and every input (`lico_core::hooks`), where no file is read.
//!
//! With each is the time it was last spoken in, taken once (`M31-P07w`): a program writes its accounts into the record when it starts and when it ends, which made an archived conversation look
//! new again and again. The list settles it the first time it shows the conversation (`settled`).
//!
//! A file that cannot be read is said on standard error; nothing is then known to be archived and no change writes over it.

use std::collections::BTreeMap;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use lico_core::session::Session;
use lico_util::shape::valid_provider_session;
use serde_json::{json, Value};

const FILE: &str = "archived.json";
/// The most conversations kept (a bound, so that a record cannot grow without end).
const MOST: usize = 10_000;

type Key = (String, String);
/// When a conversation was last spoken in (unix seconds); 0: not settled yet.
type Kept = BTreeMap<Key, u64>;
/// What is archived, by provider and conversation; `None`: the file could not be read.
static KEPT: Mutex<Option<Kept>> = Mutex::new(Some(BTreeMap::new()));
/// The state folder the file is in, for a time that is settled when a list is made.
static PLACE: Mutex<Option<PathBuf>> = Mutex::new(None);

fn parse(text: &str) -> Option<Kept> {
    let value: Value = serde_json::from_str(text).ok()?;
    value["archived"].as_array()?.iter().map(|it| Some(((it["provider"].as_str()?.to_string(), it["conversation"].as_str().filter(|id| valid_provider_session(id))?.to_string()), it["at"].as_u64().unwrap_or(0)))).collect()
}

fn read(state: &Path) -> Option<Kept> {
    match std::fs::read_to_string(state.join(FILE)) {
        Ok(text) => parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(BTreeMap::new()),
        Err(_) => None,
    }
}

/// Reads the file of the state folder; the host calls it when it starts.
pub fn open(state: &Path) {
    let found = read(state);
    if found.is_none() {
        eprintln!("lico host: {FILE} cannot be read: no conversation is shown as archived and the file is left as it is");
    }
    *PLACE.lock().unwrap() = Some(state.to_path_buf());
    *KEPT.lock().unwrap() = found;
}

fn write(state: &Path, kept: &Kept) -> std::io::Result<()> {
    let list: Vec<Value> = kept.iter().map(|((provider, conversation), at)| json!({"provider": provider, "conversation": conversation, "at": at})).collect();
    let next = state.join(format!("{FILE}.tmp"));
    let mut file = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&next)?;
    file.write_all(json!({"version": 1, "archived": list}).to_string().as_bytes())?;
    file.sync_all()?;
    std::fs::rename(&next, state.join(FILE))
}

/// Whether the conversation is archived.
pub fn is(provider: &str, conversation: &str) -> bool {
    KEPT.lock().unwrap().as_ref().is_some_and(|kept| !kept.is_empty() && kept.contains_key(&(provider.to_string(), conversation.to_string())))
}

/// The time an archived conversation is shown with, which nothing written later moves: what was settled before, else `spoken()` (when it was last spoken in), kept from now on. `None`: it is not
/// archived. A time that cannot be written is still kept while the host runs.
pub fn settled(provider: &str, conversation: &str, spoken: &dyn Fn() -> u64) -> Option<u64> {
    let mut kept = KEPT.lock().unwrap();
    let all = kept.as_mut().filter(|all| !all.is_empty())?;
    let at = all.get_mut(&(provider.to_string(), conversation.to_string()))?;
    if *at == 0 {
        *at = spoken();
        let written = PLACE.lock().unwrap().as_deref().map(|state| write(state, all));
        if let Some(Err(e)) = written {
            eprintln!("lico host: {FILE}: the time of an archived conversation is not kept: {e}");
        }
    }
    all.get(&(provider.to_string(), conversation.to_string())).copied()
}

/// The name under which a session's conversation is listed (`collect`): the program's own, else the session's.
pub fn conversation(s: &Session) -> &str {
    s.codex_thread.as_deref().filter(|id| valid_provider_session(id)).unwrap_or(&s.id)
}

/// Whether the session shows an archived conversation.
pub fn shown(s: &Session) -> bool {
    is(s.provider, conversation(s))
}

/// Puts a conversation away or takes it out again; what the file says is what is known afterwards.
pub fn set(state: &Path, provider: &str, conversation: &str, on: bool) -> Result<(), &'static str> {
    if !valid_provider_session(conversation) {
        return Err("bad_request");
    }
    let mut kept = KEPT.lock().unwrap();
    let mut next = kept.clone().ok_or("archive_unreadable")?;
    let key = (provider.to_string(), conversation.to_string());
    if on && next.len() >= MOST && !next.contains_key(&key) {
        return Err("busy");
    }
    let changed = if on { next.insert(key, 0).is_none() } else { next.remove(&key).is_some() };
    if changed {
        write(state, &next).map_err(|_| "archive_unwritable")?;
        *kept = Some(next);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_archived_is_written_read_back_and_taken_out_and_a_damaged_file_is_left_alone() {
        let state = std::env::temp_dir().join(format!("lico_archived_{}", lico_util::random::random_hex(6)));
        std::fs::create_dir_all(&state).unwrap();
        let file = state.join(FILE);
        open(&state);
        assert!(!is("claude", "c-put-away") && !file.exists());
        set(&state, "claude", "c-put-away", true).unwrap();
        assert!(is("claude", "c-put-away") && !is("codex", "c-put-away"), "the name of a conversation counts with its provider");
        open(&state);
        assert!(is("claude", "c-put-away"), "read back at the next start");
        assert_eq!(settled("claude", "c-another", &|| 5), None, "a conversation that is not archived has the time of its record");
        assert_eq!(settled("claude", "c-put-away", &|| 70), Some(70), "settled when it is first listed");
        assert_eq!(settled("claude", "c-put-away", &|| 90), Some(70), "and what is written into its record later does not move it");
        open(&state);
        assert_eq!(settled("claude", "c-put-away", &|| 90), Some(70), "nor does a restart of the host");
        set(&state, "claude", "c-put-away", true).unwrap();
        assert_eq!(settled("claude", "c-put-away", &|| 90), Some(70), "nor archiving it once more");
        set(&state, "claude", "c-put-away", false).unwrap();
        assert!(!is("claude", "c-put-away"));
        set(&state, "claude", "c-put-away", true).unwrap();
        assert_eq!(settled("claude", "c-put-away", &|| 90), Some(90), "taken out and put away again, it is settled anew");
        set(&state, "claude", "c-put-away", false).unwrap();
        std::fs::write(&file, r#"{"version":1,"archived":[{"provider":"claude","conversation":"c-of-before"}]}"#).unwrap();
        open(&state);
        assert_eq!(settled("claude", "c-of-before", &|| 40), Some(40), "a file of an earlier version names no time");
        assert_eq!(set(&state, "claude", "../x", true), Err("bad_request"));
        std::fs::write(&file, "{ this is not json").unwrap();
        open(&state);
        assert_eq!(set(&state, "claude", "c-put-away", true), Err("archive_unreadable"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ this is not json");
        std::fs::remove_dir_all(&state).unwrap();
        open(&state);
    }
}

//! The entries of the person's keyring that the sessions of an account may read (`M33-P28`). A session of an account has no bus of the person, so a tool it runs finds no keyring. The person
//! names the services it may read (`account.keys.set`); the session is then given the address of a door (`key_door`) behind which only those entries are, for reading. Lico keeps the names, in
//! the record of the account, and no value.
//!
//! - `account.keys` says which services the keyring has entries of and which of them the account may read; `account.keys.entries` whose entries one service has and when each was changed
//!   (`M33-P29`). All of them are of the socket alone. A value is not among them: the window gives one to the credential command itself.
//! - A session is given the address when it starts, and only if its account may read something. From then on a change of the names acts at once, without a new start.

use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex, OnceLock};

use lico_driver::{Opaque, Ops};

use crate::core::Shared;
use crate::key_door::{Credential, Door};

const NAMES: [&str; 3] = ["account.keys", "account.keys.set", "account.keys.entries"];

/// The doors that are open, by the folder of their account.
fn doors() -> &'static Mutex<HashMap<PathBuf, Door>> {
    static DOORS: OnceLock<Mutex<HashMap<PathBuf, Door>>> = OnceLock::new();
    DOORS.get_or_init(Default::default)
}

fn credential(shared: &Shared) -> Credential {
    Credential { program: shared.cfg.cred_bin.clone(), args: shared.cfg.cred_args.clone(), dir: shared.cfg.cred_dir.clone() }
}

/// The services an account may read (none for one that is not there) and its folder.
fn allowed(shared: &Shared, account: &str) -> (Vec<String>, PathBuf) {
    let accounts = crate::accounts::of(shared).lock().unwrap_or_else(|p| p.into_inner());
    (accounts.get(account).map(|a| a.services.clone()).unwrap_or_default(), accounts.folder(account))
}

/// What a session of `account` is given when it starts: the address of the account's door in place of the bus of the person, or nothing when it may read nothing.
pub(crate) fn given(shared: &Arc<Shared>, account: &str) -> Option<(&'static str, String)> {
    let (names, folder) = allowed(shared, account);
    if names.is_empty() {
        return None;
    }
    let mut doors = doors().lock().unwrap_or_else(|p| p.into_inner());
    if !doors.contains_key(&folder) {
        let (of, id) = (Arc::downgrade(shared), account.to_string());
        let names = move || of.upgrade().map(|shared| allowed(&shared, &id).0).unwrap_or_default();
        match Door::open(&folder.join("keys.sock"), credential(shared), names) {
            Ok(door) => drop(doors.insert(folder.clone(), door)),
            Err(error) => {
                eprintln!("lico-host: no door to the keyring for account={account}: {error}");
                return None; // the session starts, as one without keys
            }
        }
    }
    doors.get(&folder).map(|door| ("DBUS_SESSION_BUS_ADDRESS", door.address()))
}

/// After a change of what an account may read, or the end of the account: the connections that began before end.
pub(crate) fn changed(shared: &Shared, account: &str) {
    let gone = crate::accounts::of(shared).lock().unwrap_or_else(|p| p.into_inner()).get(account).is_none();
    let folder = allowed(shared, account).1;
    let mut doors = doors().lock().unwrap_or_else(|p| p.into_inner());
    if gone {
        doors.remove(&folder);
    } else if let Some(door) = doors.get(&folder) {
        door.cut();
    }
}

/// What the credential command answers to `words`, each thing as a name and a number, and in what state the keyring is: `ready`, `closed` (locked, or none there), or `unknown`.
fn in_the_keyring(shared: &Shared, words: &[&str], name: &str, number: &str) -> (Vec<(String, u64)>, &'static str) {
    let Ok(output) = credential(shared).command(words).stdout(Stdio::piped()).output() else { return (Vec::new(), "unknown") };
    match (output.status.code(), serde_json::from_slice::<Value>(&output.stdout)) {
        (Some(0), Ok(Value::Array(list))) => (list.iter().filter_map(|e| Some((e[name].as_str()?.to_string(), e[number].as_u64()?))).collect(), "ready"),
        (Some(3), _) => (Vec::new(), "closed"),
        _ => (Vec::new(), "unknown"),
    }
}

/// The two lists as one: what is allowed comes first, also a name the keyring has no entry of.
fn together(found: Vec<(String, u64)>, allowed: &[String]) -> Vec<Value> {
    let entries = |name: &String| found.iter().find(|(n, _)| n == name).map_or(0, |(_, entries)| *entries);
    let on = allowed.iter().map(|name| json!({"name": name, "entries": entries(name), "on": true}));
    on.chain(found.iter().filter(|(name, _)| !allowed.contains(name)).map(|(name, entries)| json!({"name": name, "entries": entries, "on": false}))).collect()
}

struct Keys;

impl Ops for Keys {
    fn names(&self) -> &'static [&'static str] {
        &NAMES
    }

    fn valid(&self, op: &str, request: &Map<String, Value>) -> bool {
        let own: &[&str] = match op {
            "account.keys" => &["account"],
            "account.keys.entries" => &["account", "name"],
            _ => &["account", "name", "on"],
        };
        let text = |key: &str| request.get(key).and_then(Value::as_str);
        request.keys().all(|key| ["op", "v", "id"].contains(&key.as_str()) || own.contains(&key.as_str()))
            && text("account").is_some_and(|id| !id.is_empty() && id.len() <= 64)
            && (own.len() < 2 || text("name").is_some_and(lico_creds::gate::valid_name))
            && (own.len() < 3 || request.get("on").is_some_and(Value::is_boolean))
    }

    fn call(&self, shared: &Opaque, op: &str, request: &Map<String, Value>) -> Result<Map<String, Value>, &'static str> {
        let shared = shared.clone().downcast::<Shared>().map_err(|_| "bad_request")?;
        let text = |key: &str| request.get(key).and_then(Value::as_str).ok_or("bad_request");
        let account = text("account")?;
        let far = crate::accounts::of(&shared).lock().unwrap_or_else(|p| p.into_inner()).get(account).ok_or("unknown_account")?.ssh_host.is_some();
        if far {
            return Err("option_unavailable"); // its sessions run on another computer, where this keyring is not
        }
        if op == "account.keys.set" {
            let (name, on) = (text("name")?, request.get("on").and_then(Value::as_bool).ok_or("bad_request")?);
            crate::accounts::of(&shared).lock().unwrap_or_else(|p| p.into_inner()).set_service(account, name, on)?;
            changed(&shared, account);
            eprintln!("lico-host: audit account.keys.set account={account} {}", if on { "allowed" } else { "refused" });
            return Ok(json!({"account": account, "name": name, "on": on}).as_object().cloned().unwrap_or_default());
        }
        if op == "account.keys.entries" {
            let name = text("name")?;
            let (found, state) = in_the_keyring(&shared, &["entries", "--service", name], "user", "changed");
            let entries: Vec<Value> = found.iter().map(|(user, changed)| json!({"user": user, "changed": changed})).collect();
            return Ok(json!({"account": account, "name": name, "keyring": state, "entries": entries}).as_object().cloned().unwrap_or_default());
        }
        let (found, state) = in_the_keyring(&shared, &["services"], "name", "entries");
        let names = together(found, &allowed(&shared, account).0);
        Ok(json!({"account": account, "keyring": state, "names": names}).as_object().cloned().unwrap_or_default())
    }

    fn stop(&self) {
        doors().lock().unwrap_or_else(|p| p.into_inner()).clear();
    }
}

pub fn register() {
    lico_driver::register_ops(Arc::new(Keys));
}

#[cfg(test)]
#[path = "account_keys_tests.rs"]
mod tests;

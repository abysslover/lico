//! The gate to the keyring for a session that is bound to an account (`M33-P28`): the session is given the address of a bus that is this gate and not the bus of the person. Behind it
//! stands one service, the Secret Service, and of it only the entries whose attribute `service` is one of the names the person allowed for the account. A program that reads the keyring
//! by the standard way (`secret-tool`, the `keyring` of Python, a library of any language) works unchanged.
//!
//! - **Reading only.** Nothing is stored, changed, deleted, locked or unlocked through the gate, and no window of the keyring is brought up; `Unlock` is answered with what is open already.
//! - **What is not allowed is not there.** It is in no list, and a call that names it is answered as one that names nothing.
//! - **A call is passed on only when this file names it.** Everything else of the bus is refused, so the user services behind it are not reached.
//! - Which entries are allowed is asked of the service again for each call: a name of an entry that was deleted and given again is not trusted.
//! - The secrets are passed as they come and overwritten after; one that a client asks for in the enciphered way is not readable here.

use std::io::Write;
use lico_os::unix::net::UnixStream;

use crate::dbus::{self, wipe, written, Conn, Error, RawMessage, Value};
#[cfg(not(windows))]
use crate::gh_refresh::{self, GhRefresh};

const BUS: &str = "org.freedesktop.DBus";
const SECRETS: &str = "org.freedesktop.secrets";
const ROOT: &str = "/org/freedesktop/secrets";
const SERVICE: &str = "org.freedesktop.Secret.Service";
const COLLECTION: &str = "org.freedesktop.Secret.Collection";
const ITEM: &str = "org.freedesktop.Secret.Item";
const SESSION: &str = "org.freedesktop.Secret.Session";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// The name every client of the gate has: each has a gate of its own.
const CLIENT: &str = ":1.1";

const DENIED: &str = "org.freedesktop.DBus.Error.AccessDenied";
const NOTHING: &str = "org.freedesktop.Secret.Error.NoSuchObject";
const NO_NAME: &str = "org.freedesktop.DBus.Error.NameHasNoOwner";
const BROKEN: &str = "org.freedesktop.DBus.Error.Failed";

/// The most names one account may be allowed, and the longest of them in bytes.
pub const MAX_NAMES: usize = 32;
pub const MAX_NAME: usize = 128;

/// The most entries one `Unlock` is answered for.
const MAX_ASKED: usize = 64;

/// Whether `name` can be the name of a service: it has something in it, no control character, and is not too long.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_NAME && !name.chars().any(char::is_control) && name.trim() == name
}

/// What a call is answered with: the signature and the bytes of its values, or the name of an error.
type Answer = Result<(String, Vec<u8>), String>;

struct Gate<'a> {
    keyring: Conn,
    names: &'a [String],
    /// The name the bus gave to the service: a client may use it in place of the service's own.
    owner: String,
    #[cfg(not(windows))]
    refresher: Option<&'a mut dyn GhRefresh>,
}

fn said(values: &[Value]) -> Answer {
    Ok(written(values))
}

fn refused<T>(name: &str) -> Result<T, String> {
    Err(name.to_string())
}

fn remote(error: Error) -> String {
    match error {
        Error::Remote(name) => name,
        _ => BROKEN.to_string(),
    }
}

fn text(values: &[Value], at: usize) -> &str {
    values.get(at).and_then(Value::string).unwrap_or("")
}

/// A path of a collection: by its name or by an alias.
fn is_collection(path: &str) -> bool {
    ["/collection/", "/aliases/"].iter().any(|kind| path.strip_prefix(ROOT).and_then(|p| p.strip_prefix(kind)).is_some_and(|name| !name.is_empty() && !name.contains('/')))
}

/// A list of paths with only the allowed ones left.
fn only(list: &Value, allowed: &[String]) -> Value {
    let kept = list.items().unwrap_or_default().iter().filter(|p| p.string().is_some_and(|p| allowed.iter().any(|a| a == p))).cloned().collect();
    Value::Array("o".into(), kept)
}

#[cfg(not(windows))]
fn wipe_value(value: &mut Value) {
    match value {
        Value::Byte(b) => unsafe { std::ptr::write_volatile(b, 0) },
        Value::Variant(inner) => wipe_value(inner),
        Value::Array(_, items) | Value::Struct(items) => {
            for item in items {
                wipe_value(item);
            }
        }
        Value::DictEntry(k, v) => {
            wipe_value(k);
            wipe_value(v);
        }
        _ => {}
    }
}

#[cfg(not(windows))]
fn plaintext_secret_bytes(fields: &[Value]) -> Option<Vec<u8>> {
    let params_empty = matches!(fields.get(1), Some(Value::Array(_, p)) if p.is_empty());
    let plain_type = fields.get(3).and_then(Value::string).is_some_and(|ct| ct.is_empty() || ct.starts_with("text/plain"));
    if fields.len() == 4 && params_empty && plain_type {
        fields.get(2).and_then(Value::bytes)
    } else {
        None
    }
}

#[cfg(not(windows))]
fn secret_needs_refresh(fields: &[Value], now_unix: i64) -> bool {
    let Some(mut bytes) = plaintext_secret_bytes(fields) else {
        return false;
    };
    let stale = gh_refresh::needs_refresh(&bytes, now_unix, gh_refresh::SKEW_SECS);
    wipe(&mut bytes);
    stale
}

#[cfg(not(windows))]
fn item_attributes(keyring: &mut Conn, item_path: &str) -> Option<Vec<(String, String)>> {
    let got = keyring.call(SECRETS, item_path, PROPERTIES, "Get", &[Value::Str(ITEM.into()), Value::Str("Attributes".into())]).ok()?;
    let Value::Variant(inner) = got.first()? else { return None };
    let pairs = inner.items()?;
    let mut out = Vec::with_capacity(pairs.len());
    for pair in pairs {
        if let Value::DictEntry(k, v) = pair {
            if let (Some(ks), Some(vs)) = (k.string(), v.string()) {
                out.push((ks.to_string(), vs.to_string()));
            }
        }
    }
    Some(out)
}

#[cfg(not(windows))]
fn refresh_target(keyring: &mut Conn, names: &[String], item_path: &str) -> Option<(String, String, Option<String>)> {
    let attrs = item_attributes(keyring, item_path)?;
    let service = attrs.iter().find(|(k, _)| k == "service").map(|(_, v)| v.as_str())?;
    if !names.iter().any(|n| n == service) {
        return None;
    }
    let host = gh_refresh::refreshable_host(service)?;
    let paired = format!("gh:{host}");
    if !names.iter().any(|n| n == &paired) {
        return None;
    }
    let username = attrs.iter().find(|(k, _)| k == "username").map(|(_, v)| v.clone());
    Some((service.to_string(), host.to_string(), username))
}

#[cfg(not(windows))]
fn find_item_path(keyring: &mut Conn, service: &str, username: Option<&str>, fallback: &str) -> String {
    let wanted = Value::Array(
        "{ss}".into(),
        vec![Value::DictEntry(Box::new(Value::Str("service".into())), Box::new(Value::Str(service.into())))],
    );
    let Ok(found) = keyring.call(SECRETS, ROOT, SERVICE, "SearchItems", &[wanted]) else {
        return fallback.to_string();
    };
    let paths: Vec<String> = found
        .first()
        .and_then(Value::items)
        .unwrap_or_default()
        .iter()
        .filter_map(Value::string)
        .map(str::to_string)
        .collect();
    if paths.is_empty() {
        return fallback.to_string();
    }
    if let Some(user) = username {
        for path in &paths {
            if let Some(attrs) = item_attributes(keyring, path) {
                if attrs.iter().any(|(k, v)| k == "username" && v == user) {
                    return path.clone();
                }
            }
        }
        return fallback.to_string();
    }
    if let [only] = paths.as_slice() {
        return only.clone();
    }
    fallback.to_string()
}

#[cfg(not(windows))]
fn read_secret_struct(keyring: &mut Conn, item_path: &str, session_path: &str) -> Option<Value> {
    let mut values = keyring.call(SECRETS, item_path, ITEM, "GetSecret", &[Value::Path(session_path.to_string())]).ok()?;
    if matches!(values.as_slice(), [Value::Struct(_)]) {
        Some(values.remove(0))
    } else {
        for v in &mut values {
            wipe_value(v);
        }
        None
    }
}

#[cfg(not(windows))]
fn refresh_secret_value(
    keyring: &mut Conn,
    names: &[String],
    refresher: &mut dyn GhRefresh,
    item_path: &str,
    session_path: &str,
    fields: &[Value],
) -> Option<Value> {
    let now = refresher.now_unix();
    if !secret_needs_refresh(fields, now) {
        return None;
    }
    let (service, host, username) = refresh_target(keyring, names, item_path)?;
    let _guard = refresher.lock_host(&host)?;
    let now_locked = refresher.now_unix();
    let current_path = find_item_path(keyring, &service, username.as_deref(), item_path);
    if let Some(mut reread) = read_secret_struct(keyring, &current_path, session_path) {
        let still_stale = reread.items().is_some_and(|items| secret_needs_refresh(items, now_locked));
        if !still_stale {
            return Some(reread);
        }
        wipe_value(&mut reread);
    }
    if !refresher.try_refresh(&host) {
        return None;
    }
    let refreshed_path = find_item_path(keyring, &service, username.as_deref(), item_path);
    read_secret_struct(keyring, &refreshed_path, session_path)
}

impl Gate<'_> {
    /// The paths of the entries the names allow, as the service says them now.
    fn allowed(&mut self) -> Result<Vec<String>, String> {
        let mut paths = Vec::new();
        for name in self.names {
            let wanted = Value::Array("{ss}".into(), vec![Value::DictEntry(Box::new(Value::Str("service".into())), Box::new(Value::Str(name.clone())))]);
            let found = self.keyring.call(SECRETS, ROOT, SERVICE, "SearchItems", &[wanted]).map_err(remote)?;
            paths.extend(found.iter().flat_map(|list| list.items().unwrap_or_default()).filter_map(Value::string).map(str::to_string));
        }
        Ok(paths)
    }

    /// The call as it came, passed on to the service.
    fn pass(&mut self, call: &mut RawMessage) -> Answer {
        let sig = call.signature.clone().unwrap_or_default();
        let [_, path, interface, member] = &call.to;
        self.keyring.exchange([SECRETS, path, interface, member], &sig, &mut call.body).map_err(remote)
    }

    /// The same, with only the allowed entries left in every list of the answer.
    fn pass_lists(&mut self, call: &mut RawMessage) -> Answer {
        let allowed = self.allowed()?;
        let (sig, body) = self.pass(call)?;
        let lists = dbus::values(&sig, &body).map_err(remote)?;
        if sig != "ao" && sig != "aoao" {
            return refused(BROKEN);
        }
        said(&lists.iter().map(|list| only(list, &allowed)).collect::<Vec<_>>())
    }

    #[cfg(not(windows))]
    fn maybe_refresh_secret(&mut self, item_path: &str, session_path: Option<&str>, mut answer: (String, Vec<u8>)) -> (String, Vec<u8>) {
        let Some(session_path) = session_path else { return answer };
        if self.refresher.is_none() {
            return answer;
        }
        let Ok(mut values) = dbus::values(&answer.0, &answer.1) else {
            return answer;
        };
        let fresh = match (values.first().and_then(Value::items), self.refresher.as_deref_mut()) {
            (Some(fields), Some(refresher)) => refresh_secret_value(&mut self.keyring, self.names, refresher, item_path, session_path, fields),
            _ => None,
        };
        for v in &mut values {
            wipe_value(v);
        }
        if let Some(mut fresh_val) = fresh {
            let replaced = written(std::slice::from_ref(&fresh_val));
            wipe_value(&mut fresh_val);
            wipe(&mut answer.1);
            replaced
        } else {
            answer
        }
    }

    #[cfg(not(windows))]
    fn maybe_refresh_secrets(&mut self, session_path: Option<&str>, mut answer: (String, Vec<u8>)) -> (String, Vec<u8>) {
        let Some(session_path) = session_path else { return answer };
        if self.refresher.is_none() {
            return answer;
        }
        let Ok(mut values) = dbus::values(&answer.0, &answer.1) else {
            return answer;
        };
        if let (Some(Value::Array(_, entries)), Some(refresher)) = (values.first_mut(), self.refresher.as_deref_mut()) {
            for entry in entries.iter_mut() {
                if let Value::DictEntry(key, val) = entry {
                    let req_path = key.string().map(str::to_string);
                    let fresh = match (req_path.as_deref(), val.items()) {
                        (Some(path), Some(fields)) => refresh_secret_value(&mut self.keyring, self.names, refresher, path, session_path, fields),
                        _ => None,
                    };
                    if let Some(fresh_val) = fresh {
                        wipe_value(val);
                        **val = fresh_val;
                    }
                }
            }
            let out = written(&values);
            wipe(&mut answer.1);
            for v in &mut values {
                wipe_value(v);
            }
            return out;
        }
        for v in &mut values {
            wipe_value(v);
        }
        answer
    }

    fn answer(&mut self, call: &mut RawMessage) -> Answer {
        let sig = call.signature.clone().unwrap_or_default();
        let given = dbus::values(&sig, &call.body).map_err(remote)?;
        let to = call.to.clone();
        let [destination, path, interface, member] = [&to[0], &to[1], &to[2], &to[3]].map(String::as_str);
        if destination == BUS {
            return self.bus(interface, member, &given);
        }
        if destination.is_empty() || (destination != SECRETS && destination != self.owner) {
            return refused(NO_NAME);
        }
        match (interface, member) {
            (SERVICE, "OpenSession" | "ReadAlias") if path == ROOT => self.pass(call),
            (SERVICE, "SearchItems") if path == ROOT => self.pass_lists(call),
            (SERVICE, "GetSecrets") if path == ROOT => {
                let allowed = self.allowed()?;
                let wanted = given.first().and_then(Value::items).unwrap_or_default();
                if sig != "aoo" || wanted.iter().any(|p| !p.string().is_some_and(|p| allowed.iter().any(|a| a == p))) {
                    return refused(NOTHING);
                }
                let answer = self.pass(call)?;
                #[cfg(not(windows))]
                {
                    let session_path = given.get(1).and_then(Value::string);
                    Ok(self.maybe_refresh_secrets(session_path, answer))
                }
                #[cfg(windows)]
                Ok(answer)
            }
            (SERVICE, "Unlock") if path == ROOT && sig == "ao" => self.open_already(&given),
            (COLLECTION, "SearchItems") if is_collection(path) => self.pass_lists(call),
            (SESSION, "Close") if path.starts_with("/org/freedesktop/secrets/session/") => self.pass(call),
            (ITEM, "GetSecret") => {
                if !self.allowed()?.iter().any(|a| a == path) {
                    return refused(NOTHING);
                }
                let answer = self.pass(call)?;
                #[cfg(not(windows))]
                {
                    let session_path = given.first().and_then(Value::string);
                    Ok(self.maybe_refresh_secret(path, session_path, answer))
                }
                #[cfg(windows)]
                Ok(answer)
            }
            (PROPERTIES, "Get" | "GetAll") => self.properties(call, path, member, &given),
            _ => refused(DENIED),
        }
    }

    /// `Unlock`, which libraries ask before each reading, open or not (`secretstorage` of Python): the ones that are open already are said, with no window to answer. Nothing is unlocked;
    /// one that is locked is left out, and the library then says so.
    fn open_already(&mut self, given: &[Value]) -> Answer {
        let allowed = self.allowed()?;
        let mut open = Vec::new();
        for path in given.first().and_then(Value::items).unwrap_or_default().iter().take(MAX_ASKED).filter_map(Value::string) {
            let of = if allowed.iter().any(|a| a == path) { ITEM } else if is_collection(path) { COLLECTION } else { continue };
            let locked = self.keyring.call(SECRETS, path, PROPERTIES, "Get", &[Value::Str(of.into()), Value::Str("Locked".into())]).map_err(remote)?;
            if locked.first() == Some(&Value::Variant(Box::new(Value::Bool(false)))) {
                open.push(Value::Path(path.to_string()));
            }
        }
        said(&[Value::Array("o".into(), open), Value::Path("/".into())])
    }

    /// What the service, a collection or an entry says of itself. A collection says which entries it has: only the allowed ones.
    fn properties(&mut self, call: &mut RawMessage, path: &str, member: &str, given: &[Value]) -> Answer {
        let (of, name) = (text(given, 0), text(given, 1));
        if of == ITEM {
            return if self.allowed()?.iter().any(|a| a == path) { self.pass(call) } else { refused(NOTHING) };
        }
        if of == SERVICE && path == ROOT {
            return self.pass(call);
        }
        if of != COLLECTION || !is_collection(path) {
            return refused(DENIED);
        }
        if member == "Get" && name != "Items" {
            return if matches!(name, "Label" | "Locked" | "Created" | "Modified") { self.pass(call) } else { refused(DENIED) };
        }
        let allowed = self.allowed()?;
        let (sig, body) = self.pass(call)?;
        let got = dbus::values(&sig, &body).map_err(remote)?;
        match got.first() {
            Some(Value::Variant(list)) if member == "Get" => said(&[Value::Variant(Box::new(only(list, &allowed)))]),
            Some(Value::Array(kind, all)) if kind == "{sv}" => {
                let kept = all.iter().map(|entry| match entry {
                    Value::DictEntry(key, value) if key.string() == Some("Items") => {
                        let list = if let Value::Variant(list) = &**value { only(list, &allowed) } else { only(value, &allowed) };
                        Value::DictEntry(key.clone(), Box::new(Value::Variant(Box::new(list))))
                    }
                    other => other.clone(),
                });
                said(&[Value::Array(kind.clone(), kept.collect())])
            }
            _ => refused(BROKEN),
        }
    }

    /// The bus itself, as far as a client of the keyring needs one: there is one service on it. It is answered here; nothing of it reaches the bus of the person.
    fn bus(&self, interface: &str, member: &str, given: &[Value]) -> Answer {
        let name = text(given, 0);
        let secrets = !self.owner.is_empty() && (name == SECRETS || name == self.owner);
        match (interface, member) {
            (BUS, "Hello") => said(&[Value::Str(CLIENT.into())]),
            (BUS, "GetNameOwner") if secrets => said(&[Value::Str(self.owner.clone())]),
            (BUS, "GetNameOwner" | "StartServiceByName") if !secrets => refused(NO_NAME),
            (BUS, "StartServiceByName") => said(&[Value::U32(2)]), // it runs already
            (BUS, "NameHasOwner") => said(&[Value::Bool(secrets)]),
            (BUS, "AddMatch" | "RemoveMatch") => said(&[]), // no signal ever comes through
            ("org.freedesktop.DBus.Peer", "Ping") => said(&[]),
            _ => refused(DENIED),
        }
    }
}

/// The authentication of a client. Who it is was asked of the system by the one that took the connection, so nothing is decided here.
fn greet(client: &mut UnixStream) -> Result<(), Error> {
    let mut first = true;
    for _ in 0..16 {
        let line = dbus::answer_line(client)?;
        let line = String::from_utf8_lossy(if first { line.strip_prefix(b"\0").ok_or(Error::Protocol("no greeting"))? } else { &line[..] }).trim_end().to_string();
        first = false;
        let reply: &[u8] = match line.split(' ').collect::<Vec<_>>()[..] {
            ["BEGIN"] => return Ok(()),
            ["AUTH", "EXTERNAL"] => b"DATA\r\n",
            ["AUTH", "EXTERNAL", _] | ["DATA", ..] => b"OK 6c69636f6c69636f6c69636f6c69636f\r\n",
            ["AUTH", ..] | ["CANCEL"] => b"REJECTED EXTERNAL\r\n",
            _ => b"ERROR\r\n", // no descriptors are passed
        };
        client.write_all(reply).map_err(|_| Error::NoBus)?;
    }
    Err(Error::Protocol("no end of the greeting"))
}

/// The fields of an answer to the call `serial` that comes from `from`; one without a body names no signature.
fn head(serial: u32, from: &str, sig: String) -> Vec<Value> {
    let mut fields = vec![dbus::field(5, Value::U32(serial)), dbus::field(6, Value::Str(CLIENT.into())), dbus::field(7, Value::Str(from.into()))];
    if !sig.is_empty() {
        fields.push(dbus::field(8, Value::Sig(sig)));
    }
    fields
}

/// Serves one client until it goes: `keyring` is a connection to the bus of the person, `names` what the account may read.
#[cfg(test)]
pub(crate) fn serve(client: UnixStream, keyring: Conn, names: &[String]) -> Result<(), Error> {
    #[cfg(not(windows))]
    {
        serve_with_refresh(client, keyring, names, None)
    }
    #[cfg(windows)]
    {
        let (owner, keyring) = service_owner(keyring);
        run_gate(client, Gate { keyring, names, owner })
    }
}

/// Serves one client until it goes, optionally refreshing expiring `gh:_refreshable:<host>` entries host-side.
#[cfg(not(windows))]
pub fn serve_with_refresh<'a>(
    client: UnixStream,
    keyring: Conn,
    names: &'a [String],
    refresher: Option<&'a mut dyn GhRefresh>,
) -> Result<(), Error> {
    let (owner, keyring) = service_owner(keyring);
    run_gate(client, Gate { keyring, names, owner, refresher })
}

fn service_owner(mut keyring: Conn) -> (String, Conn) {
    let _ = keyring.call(BUS, "/org/freedesktop/DBus", BUS, "StartServiceByName", &[Value::Str(SECRETS.into()), Value::U32(0)]); // one that is not there is said by the next line
    let owner = keyring.call(BUS, "/org/freedesktop/DBus", BUS, "GetNameOwner", &[Value::Str(SECRETS.into())]).ok().and_then(|v| v.first().and_then(Value::string).map(str::to_string)).unwrap_or_default();
    (owner, keyring)
}

fn run_gate(mut client: UnixStream, mut gate: Gate<'_>) -> Result<(), Error> {
    greet(&mut client)?;
    let mut serial = 0;
    loop {
        let mut call = dbus::read_message(&mut client)?;
        if call.kind != 1 {
            continue; // an answer or a signal of a client: nobody waits for it
        }
        let answer = gate.answer(&mut call);
        wipe(&mut call.body);
        if call.silent {
            continue;
        }
        serial += 1;
        let from = if call.to[0] == SECRETS { &gate.owner } else { &call.to[0] };
        let (kind, fields, mut body) = match answer {
            Ok((sig, body)) => (2, head(call.serial, from, sig), body),
            Err(name) => {
                let (sig, body) = written(&[Value::Str("Lico lets this session read only the entries you allowed for its account.".into())]);
                let mut fields = head(call.serial, from, sig);
                fields.push(dbus::field(4, Value::Str(name)));
                (3, fields, body)
            }
        };
        let mut message = dbus::message(kind, serial, fields, &body);
        let sent = client.write_all(&message);
        wipe(&mut body);
        wipe(&mut message);
        sent.map_err(|_| Error::NoBus)?;
    }
}

#[cfg(test)]
#[path = "../../../tests/components/creds/unit/gate_tests.rs"]
mod tests;

#[cfg(all(test, not(windows)))]
#[path = "../../../tests/components/creds/unit/gate_refresh_tests.rs"]
mod refresh_tests;

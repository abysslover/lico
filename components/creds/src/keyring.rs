//! A Secret Service client (the `org.freedesktop.secrets` interface) for credentials Lico owns.
//! It fails closed: if the bus, the service or the default keyring is missing or locked, nothing
//! is stored anywhere else. Secrets travel to the local service with the `plain` transfer
//! algorithm over the owner-only session bus; they are never put in an argument, a file or a log.

use crate::dbus::wipe;
#[cfg(not(windows))]
use crate::dbus::{byte_array, Conn, Error as BusError, Value};

#[cfg(not(windows))]
const SERVICE: &str = "org.freedesktop.secrets";
#[cfg(not(windows))]
const ROOT: &str = "/org/freedesktop/secrets";
#[cfg(not(windows))]
const SERVICE_IFACE: &str = "org.freedesktop.Secret.Service";
#[cfg(not(windows))]
const COLLECTION_IFACE: &str = "org.freedesktop.Secret.Collection";
#[cfg(not(windows))]
const ITEM_IFACE: &str = "org.freedesktop.Secret.Item";

#[derive(Debug, PartialEq)]
pub enum Error {
    NoBus,
    NoService,
    NoDefault,
    Locked,
    NotFound,
    Failed(String),
}

impl Error {
    /// What the person can do about it.
    pub fn action(&self) -> String {
        #[cfg(windows)]
        {
            return match self {
                Error::NoBus | Error::NoService | Error::NoDefault => "Windows Credential Manager is unavailable in this logon session: sign in to an interactive Windows session and retry.".into(),
                Error::Locked => "Windows Credential Manager denied access: unlock your Windows session and retry.".into(),
                Error::NotFound => "No such credential.".into(),
                Error::Failed(why) => format!("Windows Credential Manager failed: {why}."),
            };
        }
        #[cfg(not(windows))]
        match self {
            Error::NoBus => "No session bus was found: start a desktop session or a session bus (DBUS_SESSION_BUS_ADDRESS) with a Secret Service, then retry.".into(),
            Error::NoService => "No Secret Service answers on the session bus: start one (for example gnome-keyring or KeePassXC) and retry.".into(),
            Error::NoDefault => "The Secret Service has no default keyring: create one in your keyring manager (the usual name is Login) and unlock it, then retry.".into(),
            Error::Locked => "The default keyring is locked: unlock it in your keyring manager, then retry.".into(),
            Error::NotFound => "No such credential.".into(),
            Error::Failed(why) => format!("The Secret Service failed: {why}."),
        }
    }

    pub fn exit_code(&self) -> i32 {
        match self {
            Error::NoBus | Error::NoService | Error::NoDefault | Error::Locked => 3,
            Error::NotFound => 4,
            Error::Failed(_) => 5,
        }
    }
}

#[cfg(not(windows))]
fn remote(error: BusError) -> Error {
    match error {
        BusError::NoBus => Error::NoBus,
        BusError::Remote(name) if name.ends_with("ServiceUnknown") || name.ends_with("NameHasNoOwner") => Error::NoService,
        BusError::Remote(name) if name.ends_with("IsLocked") => Error::Locked,
        BusError::Remote(name) => Error::Failed(name.chars().filter(|c| c.is_ascii_graphic()).take(80).collect()), // a peer's text is shown plain and short
        BusError::Protocol(why) => Error::Failed(why.into()),
    }
}

#[cfg(windows)]
pub use crate::keyring_win::Store;

#[cfg(not(windows))]
pub struct Store {
    conn: Conn,
    session: String,
    collection: String,
}

#[cfg(not(windows))]
fn attributes(pairs: &[(&str, &str)]) -> Value {
    Value::Array(
        "{ss}".into(),
        pairs.iter().map(|(k, v)| Value::DictEntry(Box::new(Value::Str((*k).into())), Box::new(Value::Str((*v).into())))).collect(),
    )
}

/// What the entries that Python's `keyring` makes carry besides the service and the user name: an entry made here is found by the same tools.
#[cfg(not(windows))]
const MADE_AS: (&str, &str) = ("application", "Python keyring library");

/// The value of an attribute among the pairs of an entry.
#[cfg(not(windows))]
fn attribute(pairs: &Value, wanted: &str) -> Option<String> {
    let Value::Array(_, pairs) = pairs else { return None };
    pairs.iter().find_map(|pair| match pair {
        Value::DictEntry(key, value) if key.string() == Some(wanted) => value.string().map(str::to_string),
        _ => None,
    })
}

/// An entry of a service as it is told: whose it is, and when it was changed last (seconds, 0 when the keyring does not say).
#[derive(Debug, PartialEq)]
pub struct Entry {
    pub user: String,
    pub changed: u64,
}

#[cfg(not(windows))]
impl Store {
    /// Open a session with the default keyring; every way of not being able to is a distinct error.
    pub fn open() -> Result<Store, Error> {
        Store::over(Conn::session().map_err(remote)?)
    }

    /// The store over a connection to a bus: a session of the service, and its default keyring, which must be there and open.
    fn over(mut conn: Conn) -> Result<Store, Error> {
        let opened = conn
            .call(SERVICE, ROOT, SERVICE_IFACE, "OpenSession", &[Value::Str("plain".into()), Value::Variant(Box::new(Value::Str(String::new())))])
            .map_err(remote)?;
        let session = opened.get(1).and_then(Value::string).ok_or_else(|| Error::Failed("no session".into()))?.to_string();
        let alias = conn.call(SERVICE, ROOT, SERVICE_IFACE, "ReadAlias", &[Value::Str("default".into())]).map_err(remote)?;
        let collection = alias.first().and_then(Value::string).unwrap_or("/").to_string();
        if collection == "/" {
            return Err(Error::NoDefault);
        }
        let locked = conn
            .call(SERVICE, &collection, "org.freedesktop.DBus.Properties", "Get", &[Value::Str(COLLECTION_IFACE.into()), Value::Str("Locked".into())])
            .map_err(remote)?;
        if matches!(locked.first(), Some(Value::Variant(inner)) if **inner == Value::Bool(true)) {
            return Err(Error::Locked);
        }
        Ok(Store { conn, session, collection })
    }

    fn find(&mut self, pairs: &[(&str, &str)]) -> Result<Option<String>, Error> {
        Ok(self.found(pairs)?.into_iter().next())
    }

    /// Store a secret under the attributes (replacing one with the same attributes). The label is
    /// shown in keyring managers, so it must never hold the secret.
    pub fn set(&mut self, pairs: &[(&str, &str)], label: &str, secret: &[u8]) -> Result<(), Error> {
        let properties = Value::Array(
            "{sv}".into(),
            vec![
                Value::DictEntry(Box::new(Value::Str(format!("{ITEM_IFACE}.Label"))), Box::new(Value::Variant(Box::new(Value::Str(label.into()))))),
                Value::DictEntry(Box::new(Value::Str(format!("{ITEM_IFACE}.Attributes"))), Box::new(Value::Variant(Box::new(attributes(pairs))))),
            ],
        );
        let value = Value::Struct(vec![Value::Path(self.session.clone()), byte_array(&[]), byte_array(secret), Value::Str("text/plain".into())]);
        let created = self
            .conn
            .call(SERVICE, &self.collection, COLLECTION_IFACE, "CreateItem", &[properties, value, Value::Bool(true)])
            .map_err(remote)?;
        match created.get(1).and_then(Value::string) {
            Some("/") => Ok(()),
            Some(_) => Err(Error::Locked), // the service wants a prompt: the keyring is not ready
            None => Err(Error::Failed("no reply".into())),
        }
    }

    /// The secret stored under the attributes.
    pub fn get(&mut self, pairs: &[(&str, &str)]) -> Result<Vec<u8>, Error> {
        let item = self.find(pairs)?.ok_or(Error::NotFound)?;
        let reply = self.conn.call(SERVICE, &item, ITEM_IFACE, "GetSecret", &[Value::Path(self.session.clone())]).map_err(remote)?;
        reply.first().and_then(Value::items).and_then(|s| s.get(2)).and_then(Value::bytes).ok_or_else(|| Error::Failed("no secret".into()))
    }

    /// The names of the services that entries of the default keyring carry (the attribute `service`), each with the number of its entries, by the name. No secret is read.
    pub fn services(&mut self) -> Result<std::collections::BTreeMap<String, usize>, Error> {
        let items = self.property(&self.collection.clone(), COLLECTION_IFACE, "Items")?;
        let mut found = std::collections::BTreeMap::new();
        for path in items.items().unwrap_or_default().iter().filter_map(Value::string) {
            let Ok(pairs) = self.property(path, ITEM_IFACE, "Attributes") else { continue }; // one that went meanwhile
            if let Some(name) = attribute(&pairs, "service").filter(|n| crate::gate::valid_name(n)) {
                *found.entry(name).or_insert(0) += 1;
            }
        }
        Ok(found)
    }

    fn property(&mut self, path: &str, interface: &str, name: &str) -> Result<Value, Error> {
        let got = self.conn.call(SERVICE, path, "org.freedesktop.DBus.Properties", "Get", &[Value::Str(interface.into()), Value::Str(name.into())]).map_err(remote)?;
        match got.into_iter().next() {
            Some(Value::Variant(inner)) => Ok(*inner),
            _ => Err(Error::Failed("no reply".into())),
        }
    }

    fn found(&mut self, pairs: &[(&str, &str)]) -> Result<Vec<String>, Error> {
        let found = self.conn.call(SERVICE, &self.collection, COLLECTION_IFACE, "SearchItems", &[attributes(pairs)]).map_err(remote)?;
        Ok(found.first().and_then(Value::items).unwrap_or_default().iter().filter_map(Value::string).map(str::to_string).collect())
    }

    /// The entries of a service that have a user name, by that name. No secret is read.
    pub fn entries(&mut self, service: &str) -> Result<Vec<Entry>, Error> {
        let mut entries = Vec::new();
        for path in self.found(&[("service", service)])? {
            let Some(user) = self.property(&path, ITEM_IFACE, "Attributes").ok().and_then(|pairs| attribute(&pairs, "username")) else { continue };
            let changed = match self.property(&path, ITEM_IFACE, "Modified") {
                Ok(Value::U64(at)) => at,
                _ => 0,
            };
            entries.push(Entry { user, changed });
        }
        entries.sort_by(|a, b| a.user.cmp(&b.user));
        Ok(entries)
    }

    /// Keeps `secret` as the entry of `user` at `service`: the entry that is there gets it and stays what it was otherwise, or a new one is made. True when it is new. Of two entries with the
    /// same names it is not known which one a tool reads, so neither is touched.
    pub fn put(&mut self, service: &str, user: &str, secret: &[u8]) -> Result<bool, Error> {
        let names = [("service", service), ("username", user)];
        match self.found(&names)?.as_slice() {
            [] => self.set(&[MADE_AS, names[0], names[1]], &format!("Password for '{user}' on '{service}'"), secret).map(|()| true),
            [item] => {
                let value = Value::Struct(vec![Value::Path(self.session.clone()), byte_array(&[]), byte_array(secret), Value::Str("text/plain".into())]);
                self.conn.call(SERVICE, item, ITEM_IFACE, "SetSecret", &[value]).map_err(remote)?;
                Ok(false)
            }
            _ => Err(Error::Failed("two entries have these names".into())),
        }
    }

    pub fn delete(&mut self, pairs: &[(&str, &str)]) -> Result<(), Error> {
        let item = self.find(pairs)?.ok_or(Error::NotFound)?;
        let reply = self.conn.call(SERVICE, &item, ITEM_IFACE, "Delete", &[]).map_err(remote)?;
        match reply.first().and_then(Value::string) {
            Some("/") => Ok(()),
            _ => Err(Error::Locked),
        }
    }
}

pub fn wipe_secret(secret: &mut Vec<u8>) {
    wipe(secret);
    secret.clear();
}

#[cfg(all(test, not(windows)))]
#[path = "../../../tests/components/creds/unit/keyring_tests.rs"]
mod tests;

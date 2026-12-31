//! The tests of the gate: a client at one end, a stand-in keyring with two entries at the other (`test_support.rs`), one of them allowed. No test reaches a bus or a keyring of the machine, and every
//! secret here is made up.

use super::*;
use crate::test_support::{bus, failed, returned, service, Bytes, Call, Seen, COLLECTION as LOGIN, ITEM as MINE, SESSION as OPENED};
use std::io::Read;

const OTHER: &str = "/org/freedesktop/secrets/collection/login/i4";
const OWNER: &str = ":1.9";
const BUS_PATH: &str = "/org/freedesktop/DBus";

fn paths(list: &[&str]) -> Bytes {
    let inner = list.iter().fold(Bytes::new(), |bytes, path| bytes.to(4).text(path));
    Bytes::new().u32(inner.0.len() as u32).raw(&inner.0)
}

fn holds(call: &Call, text: &str) -> bool {
    call.body.windows(text.len()).any(|part| part == text.as_bytes())
}

/// A keyring with the entry `MINE` of the service `atlassian-api` and `OTHER` of the service `bank`.
fn keyring(call: &Call) -> Vec<u8> {
    let found = match (holds(call, "atlassian-api"), holds(call, "bank")) {
        (true, _) => vec![MINE],
        (_, true) => vec![OTHER],
        _ if holds(call, "username") => vec![MINE, OTHER],
        _ => vec![],
    };
    match (call.interface.as_str(), call.member.as_str()) {
        (BUS, "StartServiceByName") => returned(call.serial, "u", Bytes::new().u32(2)),
        (BUS, "GetNameOwner") => returned(call.serial, "s", Bytes::new().text(OWNER)),
        (SERVICE, "SearchItems") => returned(call.serial, "aoao", Bytes(paths(&found).0).to(4).raw(&paths(&[]).0)),
        (COLLECTION, "SearchItems") => returned(call.serial, "ao", paths(&found)),
        (PROPERTIES, "Get") if holds(call, "Items") => returned(call.serial, "v", Bytes::new().sig("ao").to(4).raw(&paths(&[MINE, OTHER]).0)),
        (PROPERTIES, "GetAll") => {
            let entry = Bytes::new().text("Items").sig("ao").to(4).raw(&paths(&[MINE, OTHER]).0);
            let entry = entry.to(8).text("Label").sig("s").text("Login");
            returned(call.serial, "a{sv}", Bytes::new().u32(entry.0.len() as u32).to(8).raw(&entry.0))
        }
        _ => service(call, b"made-up-value"),
    }
}

/// What `with` makes of a client behind a gate that allows `names`, and what the keyring was asked.
fn behind<T>(names: &[&str], with: impl FnOnce(&mut Conn) -> T) -> (T, Seen) {
    let (stream, serving) = bus(keyring);
    let (ours, theirs) = UnixStream::pair().unwrap();
    let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
    let gate = std::thread::spawn(move || serve(theirs, Conn::over(stream).unwrap(), &names));
    let mut client = Conn::over(ours).unwrap();
    let got = with(&mut client);
    drop(client);
    assert!(gate.join().unwrap().is_err(), "the gate ends with its client");
    (got, serving.join().unwrap())
}

fn attributes(key: &str, value: &str) -> Value {
    Value::Array("{ss}".into(), vec![Value::DictEntry(Box::new(Value::Str(key.into())), Box::new(Value::Str(value.into())))])
}

fn list(items: &[&str]) -> Value {
    Value::Array("o".into(), items.iter().map(|p| Value::Path(p.to_string())).collect())
}

fn error<T: std::fmt::Debug>(got: Result<T, Error>) -> String {
    match got {
        Err(Error::Remote(name)) => name,
        other => panic!("{other:?}"),
    }
}

fn asked<'a>(seen: &'a Seen, member: &str) -> Vec<&'a str> {
    seen.calls.iter().filter(|c| c.member == member).map(|c| c.path.as_str()).collect()
}

#[test]
fn an_allowed_entry_is_found_and_read_in_the_standard_way() {
    let ((found, by_service, secret), seen) = behind(&["atlassian-api"], |client| {
        client.call(SECRETS, ROOT, SERVICE, "OpenSession", &[Value::Str("plain".into()), Value::Variant(Box::new(Value::Str(String::new())))]).unwrap();
        let found = client.call(SECRETS, LOGIN, COLLECTION, "SearchItems", &[attributes("service", "atlassian-api")]).unwrap();
        let by_service = client.call(OWNER, ROOT, SERVICE, "SearchItems", &[attributes("service", "atlassian-api")]).unwrap();
        (found, by_service, client.call(SECRETS, MINE, ITEM, "GetSecret", &[Value::Path(OPENED.into())]).unwrap())
    });
    assert_eq!(found, [list(&[MINE])]);
    assert_eq!(by_service, [list(&[MINE]), list(&[])], "the service by the name the bus gave it");
    assert_eq!(secret[0].items().unwrap()[2].bytes().unwrap(), b"made-up-value");
    assert_eq!(asked(&seen, "GetSecret"), [MINE]);
}

#[test]
fn an_entry_that_is_not_allowed_is_in_no_list_and_is_answered_as_one_that_is_not_there() {
    let (_, seen) = behind(&["atlassian-api"], |client| {
        assert_eq!(client.call(SECRETS, LOGIN, COLLECTION, "SearchItems", &[attributes("service", "bank")]).unwrap(), [list(&[])]);
        assert_eq!(client.call(SECRETS, ROOT, SERVICE, "SearchItems", &[attributes("username", "me")]).unwrap(), [list(&[MINE]), list(&[])], "found by another attribute");
        let of = |name: &str| [Value::Str(COLLECTION.into()), Value::Str(name.into())];
        assert_eq!(client.call(SECRETS, LOGIN, PROPERTIES, "Get", &of("Items")).unwrap(), [Value::Variant(Box::new(list(&[MINE])))]);
        let all = client.call(SECRETS, LOGIN, PROPERTIES, "GetAll", &[Value::Str(COLLECTION.into())]).unwrap();
        assert_eq!(all[0].items().unwrap().len(), 2);
        assert!(!format!("{all:?}").contains(OTHER) && format!("{all:?}").contains(MINE), "{all:?}");
        for path in [OTHER, "/org/freedesktop/secrets/collection/login/i99"] {
            assert_eq!(error(client.call(SECRETS, path, ITEM, "GetSecret", &[Value::Path(OPENED.into())])), NOTHING);
            assert_eq!(error(client.call(SECRETS, path, PROPERTIES, "Get", &[Value::Str(ITEM.into()), Value::Str("Label".into())])), NOTHING);
        }
        assert_eq!(error(client.call(SECRETS, ROOT, SERVICE, "GetSecrets", &[list(&[MINE, OTHER]), Value::Path(OPENED.into())])), NOTHING, "one of several");
    });
    assert!(asked(&seen, "GetSecret").is_empty() && asked(&seen, "GetSecrets").is_empty(), "the keyring was not asked for it");
}

#[test]
fn nothing_is_written_and_nothing_else_of_the_bus_is_reached() {
    let (_, seen) = behind(&["atlassian-api"], |client| {
        for (path, interface, member) in [
            (LOGIN, COLLECTION, "CreateItem"),
            (LOGIN, COLLECTION, "Delete"),
            (MINE, ITEM, "Delete"),
            (MINE, ITEM, "SetSecret"),
            (MINE, PROPERTIES, "Set"),
            (ROOT, SERVICE, "Lock"),
            (ROOT, SERVICE, "CreateCollection"),
            (ROOT, SERVICE, "SetAlias"),
            (ROOT, "org.gnome.keyring.InternalUnsupportedGuiltRiddenInterface", "ChangeWithMasterPassword"),
            (LOGIN, SERVICE, "SearchItems"),
            (LOGIN, "", "SearchItems"),
        ] {
            assert_eq!(error(client.call(SECRETS, path, interface, member, &[])), DENIED, "{interface}.{member}");
        }
        assert_eq!(error(client.call("org.freedesktop.systemd1", "/org/freedesktop/systemd1", "org.freedesktop.systemd1.Manager", "StartTransientUnit", &[])), NO_NAME);
        assert_eq!(error(client.call("", ROOT, SERVICE, "SearchItems", &[attributes("service", "bank")])), NO_NAME);
        assert_eq!(error(client.call(BUS, BUS_PATH, BUS, "ListNames", &[])), DENIED);
    });
    let reached: Vec<&str> = seen.calls.iter().map(|c| c.member.as_str()).collect();
    assert_eq!(reached, ["Hello", "StartServiceByName", "GetNameOwner"], "only what the gate itself asks");
}

#[test]
fn what_is_asked_at_a_place_or_in_a_form_it_does_not_belong_to_is_refused() {
    let (_, seen) = behind(&["atlassian-api"], |client| {
        let (session, of) = (Value::Path(OPENED.into()), |of: &str, name: &str| [Value::Str(of.into()), Value::Str(name.into())]);
        assert_eq!(error(client.call(SECRETS, ROOT, SERVICE, "GetSecrets", &[list(&[OTHER]), session.clone()])), NOTHING);
        assert_eq!(error(client.call(SECRETS, ROOT, SERVICE, "GetSecrets", &[list(&[MINE])])), NOTHING, "without a session");
        assert_ne!(error(client.call(SECRETS, ROOT, SERVICE, "GetSecrets", &[list(&[MINE]), session])), NOTHING, "an allowed one is passed on (the stand-in has no such call)");
        assert_eq!(error(client.call(SECRETS, LOGIN, SERVICE, "Unlock", &[list(&[MINE])])), DENIED);
        assert_eq!(error(client.call(SECRETS, ROOT, SERVICE, "Unlock", &[Value::Str(MINE.into())])), DENIED);
        for (path, interface) in [(LOGIN, SERVICE), (ROOT, COLLECTION), (MINE, COLLECTION), (LOGIN, "org.example.Other"), ("/org/freedesktop/secrets/collection/", COLLECTION)] {
            assert_eq!(error(client.call(SECRETS, path, PROPERTIES, "Get", &of(interface, "Label"))), DENIED, "{interface} at {path}");
        }
    });
    assert_eq!(asked(&seen, "GetSecrets"), [ROOT], "once, for the allowed one");
}

#[test]
fn a_library_that_asks_to_unlock_first_is_told_what_is_open_and_nothing_is_unlocked() {
    let (got, seen) = behind(&["atlassian-api"], |client| client.call(SECRETS, ROOT, SERVICE, "Unlock", &[list(&[MINE, OTHER, LOGIN])]).unwrap());
    assert_eq!(got, [list(&[MINE, LOGIN]), Value::Path("/".into())]);
    assert!(asked(&seen, "Unlock").is_empty());
    let locked = |call: &Call| if call.member == "Get" { returned(call.serial, "v", Bytes::new().sig("b").u32(1)) } else { keyring(call) };
    let (stream, serving) = bus(locked);
    let mut gate = Gate {
        keyring: Conn::over(stream).unwrap(),
        names: &["atlassian-api".into()],
        owner: OWNER.into(),
        #[cfg(not(windows))]
        refresher: None,
    };
    assert_eq!(gate.open_already(&[list(&[MINE, LOGIN])]).unwrap(), written(&[list(&[]), Value::Path("/".into())]), "a locked one is left out");
    drop(gate);
    serving.join().unwrap();
}

#[test]
fn an_account_that_is_allowed_nothing_finds_nothing() {
    let (got, seen) = behind(&[], |client| client.call(SECRETS, LOGIN, COLLECTION, "SearchItems", &[attributes("service", "atlassian-api")]).unwrap());
    assert_eq!(got, [list(&[])]);
    assert!(asked(&seen, "GetSecret").is_empty());
}

#[test]
fn the_bus_behind_the_gate_has_one_service() {
    behind(&["atlassian-api"], |client| {
        let mut ask = |member: &str, name: &str| client.call(BUS, BUS_PATH, BUS, member, &[Value::Str(name.into())]);
        assert_eq!(ask("NameHasOwner", SECRETS).unwrap(), [Value::Bool(true)]);
        assert_eq!(ask("NameHasOwner", "org.freedesktop.systemd1").unwrap(), [Value::Bool(false)]);
        assert_eq!(ask("GetNameOwner", SECRETS).unwrap(), [Value::Str(OWNER.into())]);
        assert_eq!(error(ask("GetNameOwner", "org.freedesktop.systemd1")), NO_NAME);
        assert_eq!(error(ask("StartServiceByName", "org.freedesktop.systemd1")), NO_NAME);
        assert_eq!(ask("AddMatch", "type='signal'").unwrap(), []);
    });
}

/// The names that an answer to the call `to` is sent under, as they stand in its bytes.
fn sender(to: &str, path: &str, interface: &str, member: &str, body: &[Value]) -> [bool; 2] {
    let (stream, serving) = bus(keyring);
    let (mut ours, theirs) = UnixStream::pair().unwrap();
    let gate = std::thread::spawn(move || serve(theirs, Conn::over(stream).unwrap(), &["atlassian-api".into()]));
    ours.write_all(b"\0AUTH EXTERNAL 31303030\r\nBEGIN\r\n").unwrap();
    dbus::answer_line(&mut ours).unwrap();
    let (sig, payload) = written(body);
    let fields = vec![dbus::field(1, Value::Path(path.into())), dbus::field(2, Value::Str(interface.into())), dbus::field(3, Value::Str(member.into())), dbus::field(6, Value::Str(to.into())), dbus::field(8, Value::Sig(sig))];
    ours.write_all(&dbus::message(1, 7, fields, &payload)).unwrap();
    ours.shutdown(std::net::Shutdown::Write).unwrap();
    let mut answer = Vec::new();
    ours.read_to_end(&mut answer).unwrap();
    assert!(gate.join().unwrap().is_err());
    serving.join().unwrap();
    [OWNER, BUS].map(|name| answer.windows(name.len() + 1).any(|part| part[..name.len()] == *name.as_bytes() && part[name.len()] == 0))
}

#[test]
fn an_answer_comes_from_the_one_that_was_asked() {
    assert_eq!(sender(SECRETS, LOGIN, PROPERTIES, "Get", &[Value::Str(COLLECTION.into()), Value::Str("Items".into())]), [true, false]);
    assert_eq!(sender(BUS, BUS_PATH, BUS, "NameHasOwner", &[Value::Str(SECRETS.into())]), [false, true]);
    let codes = |sig: &str| head(7, OWNER, sig.into()).iter().map(|f| f.items().unwrap()[0].clone()).collect::<Vec<_>>();
    assert_eq!((codes("").len(), codes("s").last()), (3, Some(&Value::Byte(8))), "an answer without a body has no signature");
}

#[test]
fn a_keyring_that_is_not_there_is_said_as_absent() {
    let (stream, serving) = bus(|call| failed(call.serial, "org.freedesktop.DBus.Error.ServiceUnknown"));
    let (ours, theirs) = UnixStream::pair().unwrap();
    let gate = std::thread::spawn(move || serve(theirs, Conn::over(stream).unwrap(), &["atlassian-api".into()]));
    let mut client = Conn::over(ours).unwrap();
    assert_eq!(client.call(BUS, BUS_PATH, BUS, "NameHasOwner", &[Value::Str(SECRETS.into())]).unwrap(), [Value::Bool(false)]);
    assert_eq!(error(client.call(SECRETS, ROOT, SERVICE, "SearchItems", &[attributes("service", "atlassian-api")])), "org.freedesktop.DBus.Error.ServiceUnknown");
    drop(client);
    let _ = gate.join().unwrap();
    serving.join().unwrap();
}

/// What the greeting answers to the lines `said`, and whether it lets the client in.
fn greeted(said: &str) -> (String, bool) {
    let (mut ours, mut theirs) = UnixStream::pair().unwrap();
    ours.write_all(said.as_bytes()).unwrap();
    ours.shutdown(std::net::Shutdown::Write).unwrap();
    let let_in = greet(&mut theirs).is_ok();
    drop(theirs);
    let mut answered = Vec::new();
    let _ = ours.read_to_end(&mut answered); // what was not read of a client that is left makes the end an error
    (String::from_utf8(answered).unwrap(), let_in)
}

#[test]
fn each_way_a_library_greets_the_bus_is_understood() {
    const OK: &str = "OK 6c69636f6c69636f6c69636f6c69636f\r\n";
    assert_eq!(greeted("\0AUTH EXTERNAL 31303030\r\nBEGIN\r\n"), (OK.into(), true));
    assert_eq!(greeted("\0AUTH EXTERNAL\r\nDATA\r\nNEGOTIATE_UNIX_FD\r\nBEGIN\r\n"), (format!("DATA\r\n{OK}ERROR\r\n"), true), "a client that asks to pass descriptors is told no");
    assert_eq!(greeted("\0AUTH\r\nAUTH EXTERNAL 31303030\r\nBEGIN\r\n"), (format!("REJECTED EXTERNAL\r\n{OK}"), true));
    assert_eq!(greeted("AUTH EXTERNAL 31303030\r\nBEGIN\r\n"), (String::new(), false), "no zero byte first");
    assert!(!greeted(&format!("\0{}", "NO\r\n".repeat(20))).1, "no end");
}

#[test]
fn a_name_is_plain_text_of_a_sensible_length() {
    for good in ["atlassian-api", "Confluence (회사)", &"x".repeat(MAX_NAME)] {
        assert!(valid_name(good), "{good}");
    }
    for bad in ["", " a", "a ", "a\nb", "a\u{1b}[31m", &"x".repeat(MAX_NAME + 1)] {
        assert!(!valid_name(bad), "{bad:?}");
    }
}

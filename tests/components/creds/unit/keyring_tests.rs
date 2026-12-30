//! The tests of the keyring: what is asked of a Secret Service and how its answers are read, against a stand-in service (`test_support.rs`) at the
//! other end of a pair of streams. No test reaches a bus or a keyring of the machine, and every secret here is made up.

use super::*;
use crate::test_support::{bus, failed, returned, service, Bytes, Call, Seen, COLLECTION, ITEM, SESSION};

/// What `with` makes of a store over a service that answers as `answer` says, and what that service saw.
fn stored<T>(answer: impl FnMut(&Call) -> Vec<u8> + Send + 'static, with: impl FnOnce(Result<Store, Error>) -> T) -> (T, Seen) {
    let (stream, serving) = bus(answer);
    let got = with(Store::over(Conn::over(stream).unwrap()));
    (got, serving.join().unwrap())
}

#[test]
fn what_the_bus_says_is_told_as_what_the_person_can_do_about_it() {
    assert_eq!(remote(BusError::NoBus), Error::NoBus);
    assert_eq!(remote(BusError::Remote("org.freedesktop.DBus.Error.ServiceUnknown".into())), Error::NoService);
    assert_eq!(remote(BusError::Remote("org.freedesktop.DBus.Error.NameHasNoOwner".into())), Error::NoService);
    assert_eq!(remote(BusError::Remote("org.freedesktop.Secret.Error.IsLocked".into())), Error::Locked);
    let long = format!("org.example.Bad name\n\u{1b}[31m{}", "x".repeat(100));
    assert_eq!(remote(BusError::Remote(long)), Error::Failed(format!("org.example.Badname[31m{}", "x".repeat(57))), "the text of the other side: plain, and eighty characters");
    assert_eq!(remote(BusError::Protocol("short message")), Error::Failed("short message".into()));
}

#[test]
fn a_secret_is_asked_of_the_item_found_in_the_default_keyring_with_the_session_that_was_opened() {
    let (got, seen) = stored(|call| service(call, b"made-up-value"), |store| store.unwrap().get(&[("application", "lico"), ("ref", "r1")]));
    assert_eq!(got, Ok(b"made-up-value".to_vec()));
    let said: Vec<(&str, &str)> = seen.calls.iter().map(|call| (call.member.as_str(), call.path.as_str())).collect();
    let root = "/org/freedesktop/secrets";
    assert_eq!(said, [("Hello", "/org/freedesktop/DBus"), ("OpenSession", root), ("ReadAlias", root), ("Get", COLLECTION), ("SearchItems", COLLECTION), ("GetSecret", ITEM)]);
    assert!(seen.calls[1..].iter().all(|call| call.destination == "org.freedesktop.secrets"));
    assert_eq!(seen.calls[1].body, Bytes::new().text("plain").sig("s").text("").0, "the session is asked for without a cipher of its own");
    assert_eq!(seen.calls[2].body, Bytes::new().text("default").0);
    assert_eq!(seen.calls[3].body, Bytes::new().text("org.freedesktop.Secret.Collection").text("Locked").0);
    assert_eq!(seen.calls[4].body, Bytes::new().u32(47).to(8).text("application").text("lico").to(8).text("ref").text("r1").0, "what is looked for");
    assert_eq!(seen.calls[5].body, Bytes::new().text(SESSION).0, "the secret is asked for the session that was opened");
}

#[test]
fn a_keyring_that_is_not_there_or_not_open_is_said_and_nothing_more_is_asked_of_it() {
    let no_default = |call: &Call| if call.member == "ReadAlias" { returned(call.serial, "o", Bytes::new().text("/")) } else { service(call, b"") };
    let (got, seen) = stored(no_default, |store| store.err());
    assert_eq!((got, seen.calls.last().unwrap().member.as_str()), (Some(Error::NoDefault), "ReadAlias"));
    let locked = |call: &Call| if call.member == "Get" { returned(call.serial, "v", Bytes::new().sig("b").u32(1)) } else { service(call, b"") };
    assert_eq!(stored(locked, |store| store.err()).0, Some(Error::Locked));
    let absent = |call: &Call| failed(call.serial, "org.freedesktop.DBus.Error.ServiceUnknown");
    assert_eq!(stored(absent, |store| store.err()).0, Some(Error::NoService));
    assert_eq!(stored(|call| service(call, b""), |store| store.err()).0, None, "a default keyring that is open");
}

#[test]
fn a_secret_is_stored_in_place_of_the_one_with_the_same_attributes_and_a_keyring_that_asks_first_is_not_ready() {
    let (got, seen) = stored(|call| service(call, b""), |store| store.unwrap().set(&[("ref", "r1")], "Lico claude key ending 0001", b"made-up-value"));
    assert_eq!(got, Ok(()));
    let create = seen.calls.last().unwrap();
    assert_eq!((create.member.as_str(), create.path.as_str(), create.interface.as_str(), create.sig.as_deref()), ("CreateItem", COLLECTION, "org.freedesktop.Secret.Collection", Some("a{sv}(oayays)b")));
    let properties = Bytes::new().u32(151).to(8).text("org.freedesktop.Secret.Item.Label").sig("s").text("Lico claude key ending 0001").to(8);
    let properties = properties.text("org.freedesktop.Secret.Item.Attributes").sig("a{ss}").u32(15).to(8).text("ref").text("r1");
    let whole = properties.to(8).text(SESSION).u32(0).u32(13).raw(b"made-up-value").text("text/plain").u32(1);
    assert_eq!(create.body, whole.0, "the label, the attributes, the secret as it is for the session, and last: in place of the one that was there");
    let asks = |call: &Call| match call.member.as_str() {
        "CreateItem" => returned(call.serial, "oo", Bytes::new().text("/").text("/org/freedesktop/secrets/prompt/p1")),
        _ => service(call, b""),
    };
    assert_eq!(stored(asks, |store| store.unwrap().set(&[("ref", "r1")], "a label", b"made-up-value")).0, Err(Error::Locked));
}

#[test]
fn what_is_not_in_the_keyring_is_not_found_and_a_deletion_that_asks_first_is_not_done() {
    let empty = |call: &Call| if call.member == "SearchItems" { returned(call.serial, "ao", Bytes::new().u32(0)) } else { service(call, b"") };
    assert_eq!(stored(empty, |store| store.unwrap().get(&[("ref", "r9")])).0, Err(Error::NotFound));
    assert_eq!(stored(empty, |store| store.unwrap().delete(&[("ref", "r9")])).0, Err(Error::NotFound));
    let (got, seen) = stored(|call| service(call, b""), |store| store.unwrap().delete(&[("ref", "r1")]));
    let last = seen.calls.last().unwrap();
    assert_eq!((got, last.member.as_str(), last.path.as_str(), last.interface.as_str(), last.sig.as_deref()), (Ok(()), "Delete", ITEM, "org.freedesktop.Secret.Item", None));
    let asks = |call: &Call| if call.member == "Delete" { returned(call.serial, "o", Bytes::new().text("/org/freedesktop/secrets/prompt/p2")) } else { service(call, b"") };
    assert_eq!(stored(asks, |store| store.unwrap().delete(&[("ref", "r1")])).0, Err(Error::Locked));
}

/// A keyring whose search finds `count` entries of the user `me`, changed at 1700000000.
fn with_entries(count: usize) -> impl FnMut(&Call) -> Vec<u8> + Send + 'static {
    move |call| {
        let says = |text: &str| call.body.windows(text.len()).any(|part| part == text.as_bytes());
        let paths = (0..count).fold(Bytes::new(), |bytes, _| bytes.to(4).text(ITEM)).0;
        match call.member.as_str() {
            "SearchItems" => returned(call.serial, "ao", Bytes::new().u32(paths.len() as u32).raw(&paths)),
            "Get" if says("Attributes") => returned(call.serial, "v", Bytes::new().sig("a{ss}").to(4).u32(20).to(8).text("username").to(4).text("me")),
            "Get" if says("Modified") => returned(call.serial, "v", Bytes::new().sig("t").to(8).u32(1_700_000_000).u32(0)),
            "SetSecret" => returned(call.serial, "", Bytes::new()),
            _ => service(call, b""),
        }
    }
}

#[test]
fn the_entries_of_a_service_are_told_with_their_user_and_the_time_of_their_last_change() {
    let (got, seen) = stored(with_entries(1), |store| store.unwrap().entries("a-service"));
    assert_eq!(got, Ok(vec![Entry { user: "me".into(), changed: 1_700_000_000 }]));
    assert!(seen.calls.iter().all(|call| call.member != "GetSecret"));
    assert_eq!(stored(with_entries(0), |store| store.unwrap().entries("a-service")).0, Ok(vec![]));
}

#[test]
fn a_renewed_entry_keeps_its_names_and_one_that_is_not_there_is_made_as_the_library_of_python_makes_it() {
    let put = |count| stored(with_entries(count), |store| store.unwrap().put("a-service", "me", b"made-up-value"));
    let (got, seen) = put(1);
    let last = seen.calls.last().unwrap();
    assert_eq!((got, last.member.as_str(), last.path.as_str(), last.sig.as_deref()), (Ok(false), "SetSecret", ITEM, Some("(oayays)")));
    assert_eq!(last.body, Bytes::new().text(SESSION).u32(0).u32(13).raw(b"made-up-value").text("text/plain").0);
    let (got, seen) = put(0);
    let last = seen.calls.last().unwrap();
    assert_eq!((got, last.member.as_str()), (Ok(true), "CreateItem"));
    for text in ["application", "Python keyring library", "service", "a-service", "username", "me", "Password for 'me' on 'a-service'"] {
        assert!(last.body.windows(text.len()).any(|part| part == text.as_bytes()), "{text}");
    }
    let (got, seen) = put(2);
    assert_eq!(got, Err(Error::Failed("two entries have these names".into())));
    assert_eq!(seen.calls.last().unwrap().member, "SearchItems", "neither is touched");
}

#[test]
fn the_names_of_the_services_are_counted_and_no_secret_is_asked_for() {
    let answer = |call: &Call| {
        let says = |text: &str| call.body.windows(text.len()).any(|part| part == text.as_bytes());
        let paths = Bytes::new().text(ITEM).text(ITEM).0;
        match call.member.as_str() {
            "Get" if says("Items") => returned(call.serial, "v", Bytes::new().sig("ao").to(4).u32(paths.len() as u32).raw(&paths)),
            "Get" if says("Attributes") => returned(call.serial, "v", Bytes::new().sig("a{ss}").to(4).u32(25).to(8).text("service").text("a-service")),
            _ => service(call, b"made-up-value"),
        }
    };
    let (got, seen) = stored(answer, |store| store.unwrap().services());
    assert_eq!(got, Ok([("a-service".to_string(), 2)].into()));
    assert!(seen.calls.iter().all(|call| call.member != "GetSecret"));
}

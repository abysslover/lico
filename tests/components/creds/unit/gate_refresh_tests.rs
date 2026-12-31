//! Offline tests for transparent host-side auto-refresh inside `gate::serve_with_refresh`.

use std::any::Any;
use std::sync::{Arc, Mutex};

use super::*;
use crate::test_support::{bus, failed, returned, service, Bytes, Call, Seen, SESSION};

const OWNER: &str = ":1.9";
const ITEM_ALICE: &str = "/org/freedesktop/secrets/collection/login/i1";
const ITEM_ALICE_NEW: &str = "/org/freedesktop/secrets/collection/login/i9";
const ITEM_BOB: &str = "/org/freedesktop/secrets/collection/login/i2";
const ITEM_GH: &str = "/org/freedesktop/secrets/collection/login/i3";
const ITEM_PLAIN: &str = "/org/freedesktop/secrets/collection/login/i4";

const NOW: i64 = 1798708440; // 2026-12-31T09:14:00Z
const STALE_JSON: &str = r#"{"access_token":"old-a","refresh_token":"old-r","expires_at":"2026-12-31T09:20:00Z"}"#;
const FRESH_JSON: &str = r#"{"access_token":"new-a","refresh_token":"new-r","expires_at":"2026-12-31T17:14:00Z"}"#;
const BOB_JSON: &str = r#"{"access_token":"bob-a","refresh_token":"bob-r","expires_at":"2026-12-31T17:14:00Z"}"#;

#[derive(Clone)]
struct FakeEntry {
    path: String,
    service: String,
    username: String,
    params: Vec<u8>,
    secret: Vec<u8>,
    content_type: String,
}

#[derive(Clone)]
struct FakeState {
    entries: Vec<FakeEntry>,
    refresh_calls: usize,
    lock_calls: usize,
}

type StateHook = Box<dyn Fn(&mut FakeState) + Send>;

struct FakeRefresher {
    now: i64,
    state: Arc<Mutex<FakeState>>,
    should_succeed: bool,
    on_lock: Option<StateHook>,
    on_refresh: Option<StateHook>,
}

impl GhRefresh for FakeRefresher {
    fn now_unix(&self) -> i64 {
        self.now
    }

    fn lock_host(&mut self, _host: &str) -> Option<Box<dyn Any>> {
        let mut st = self.state.lock().unwrap();
        st.lock_calls += 1;
        if let Some(f) = &self.on_lock {
            f(&mut st);
        }
        Some(Box::new(()))
    }

    fn try_refresh(&mut self, _host: &str) -> bool {
        let mut st = self.state.lock().unwrap();
        st.refresh_calls += 1;
        if !self.should_succeed {
            return false;
        }
        if let Some(f) = &self.on_refresh {
            f(&mut st);
        }
        true
    }
}

fn secret_tuple(entry: &FakeEntry) -> Value {
    Value::Struct(vec![
        Value::Path(SESSION.into()),
        dbus::byte_array(&entry.params),
        dbus::byte_array(&entry.secret),
        Value::Str(entry.content_type.clone()),
    ])
}

fn attr_dict(entry: &FakeEntry) -> Value {
    let mut pairs = vec![Value::DictEntry(
        Box::new(Value::Str("service".into())),
        Box::new(Value::Str(entry.service.clone())),
    )];
    if !entry.username.is_empty() {
        pairs.push(Value::DictEntry(
            Box::new(Value::Str("username".into())),
            Box::new(Value::Str(entry.username.clone())),
        ));
    }
    Value::Array("{ss}".into(), pairs)
}

fn fake_bus(state: Arc<Mutex<FakeState>>) -> (UnixStream, std::thread::JoinHandle<Seen>) {
    bus(move |call: &Call| {
        let st = state.lock().unwrap();
        match (call.interface.as_str(), call.member.as_str()) {
            (BUS, "StartServiceByName") => returned(call.serial, "u", Bytes::new().u32(2)),
            (BUS, "GetNameOwner") => returned(call.serial, "s", Bytes::new().text(OWNER)),
            (SERVICE, "SearchItems") => {
                let sig = call.sig.as_deref().unwrap_or("");
                let vals = dbus::values(sig, &call.body).unwrap_or_default();
                let mut svc = None;
                if let Some(Value::Array(_, items)) = vals.first() {
                    for item in items {
                        if let Value::DictEntry(k, v) = item {
                            if k.string() == Some("service") {
                                svc = v.string().map(str::to_string);
                            }
                        }
                    }
                }
                let matched: Vec<Value> = st
                    .entries
                    .iter()
                    .filter(|e| svc.as_deref().is_some_and(|s| e.service == s))
                    .map(|e| Value::Path(e.path.clone()))
                    .collect();
                let (rsig, rbody) = written(&[Value::Array("o".into(), matched), Value::Array("o".into(), vec![])]);
                returned(call.serial, &rsig, Bytes(rbody))
            }
            (PROPERTIES, "Get") => {
                let sig = call.sig.as_deref().unwrap_or("");
                let vals = dbus::values(sig, &call.body).unwrap_or_default();
                let prop = vals.get(1).and_then(Value::string).unwrap_or("");
                if prop == "Attributes" {
                    if let Some(entry) = st.entries.iter().find(|e| e.path == call.path) {
                        let (rsig, rbody) = written(&[Value::Variant(Box::new(attr_dict(entry)))]);
                        return returned(call.serial, &rsig, Bytes(rbody));
                    }
                    return failed(call.serial, NOTHING);
                }
                service(call, b"")
            }
            (ITEM, "GetSecret") => {
                if let Some(entry) = st.entries.iter().find(|e| e.path == call.path) {
                    let (rsig, rbody) = written(&[secret_tuple(entry)]);
                    returned(call.serial, &rsig, Bytes(rbody))
                } else {
                    failed(call.serial, NOTHING)
                }
            }
            (SERVICE, "GetSecrets") => {
                let sig = call.sig.as_deref().unwrap_or("");
                let vals = dbus::values(sig, &call.body).unwrap_or_default();
                let mut pairs = Vec::new();
                if let Some(wanted) = vals.first().and_then(Value::items) {
                    for p in wanted.iter().filter_map(Value::string) {
                        if let Some(entry) = st.entries.iter().find(|e| e.path == p) {
                            pairs.push(Value::DictEntry(
                                Box::new(Value::Path(p.to_string())),
                                Box::new(secret_tuple(entry)),
                            ));
                        }
                    }
                }
                let (rsig, rbody) = written(&[Value::Array("{o(oayays)}".into(), pairs)]);
                returned(call.serial, &rsig, Bytes(rbody))
            }
            _ => service(call, b""),
        }
    })
}

fn with_gate<T>(
    names: &[&str],
    state: Arc<Mutex<FakeState>>,
    refresher: FakeRefresher,
    f: impl FnOnce(&mut Conn) -> T,
) -> (T, FakeState) {
    let (stream, serving) = fake_bus(state.clone());
    let (ours, theirs) = UnixStream::pair().unwrap();
    let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
    let gate = std::thread::spawn(move || {
        let mut refresher = refresher;
        serve_with_refresh(theirs, Conn::over(stream).unwrap(), &names, Some(&mut refresher))
    });
    let mut client = Conn::over(ours).unwrap();
    let got = f(&mut client);
    drop(client);
    assert!(gate.join().unwrap().is_err());
    serving.join().unwrap();
    let final_state = state.lock().unwrap().clone();
    (got, final_state)
}

fn alice_stale_entries() -> Vec<FakeEntry> {
    vec![
        FakeEntry {
            path: ITEM_ALICE.into(),
            service: "gh:_refreshable:github.com".into(),
            username: "alice".into(),
            params: vec![],
            secret: STALE_JSON.as_bytes().to_vec(),
            content_type: "text/plain".into(),
        },
        FakeEntry {
            path: ITEM_GH.into(),
            service: "gh:github.com".into(),
            username: "alice".into(),
            params: vec![],
            secret: b"old-a".to_vec(),
            content_type: "text/plain".into(),
        },
    ]
}

fn error_name<T: std::fmt::Debug>(got: Result<T, Error>) -> String {
    match got {
        Err(Error::Remote(name)) => name,
        other => panic!("{other:?}"),
    }
}

#[test]
fn get_secret_refreshes_and_handles_object_path_replacement() {
    let state = Arc::new(Mutex::new(FakeState {
        entries: alice_stale_entries(),
        refresh_calls: 0,
        lock_calls: 0,
    }));
    let refresher = FakeRefresher {
        now: NOW,
        state: state.clone(),
        should_succeed: true,
        on_lock: None,
        on_refresh: Some(Box::new(|st| {
            // Simulate CreateItem(replace=true) creating a brand-new D-Bus object path.
            st.entries.retain(|e| e.path != ITEM_ALICE);
            st.entries.push(FakeEntry {
                path: ITEM_ALICE_NEW.into(),
                service: "gh:_refreshable:github.com".into(),
                username: "alice".into(),
                params: vec![],
                secret: FRESH_JSON.as_bytes().to_vec(),
                content_type: "text/plain".into(),
            });
        })),
    };
    let (reply, final_state) = with_gate(&["gh:github.com", "gh:_refreshable:github.com"], state, refresher, |client| {
        client.call(SECRETS, ITEM_ALICE, ITEM, "GetSecret", &[Value::Path(SESSION.into())]).unwrap()
    });
    assert_eq!(reply[0].items().unwrap()[2].bytes().unwrap(), FRESH_JSON.as_bytes());
    assert_eq!((final_state.lock_calls, final_state.refresh_calls), (1, 1));
}

#[test]
fn get_secrets_rekeys_replaced_path_and_matches_username() {
    let mut entries = alice_stale_entries();
    entries.push(FakeEntry {
        path: ITEM_BOB.into(),
        service: "gh:_refreshable:github.com".into(),
        username: "bob".into(),
        params: vec![],
        secret: BOB_JSON.as_bytes().to_vec(),
        content_type: "text/plain".into(),
    });
    let state = Arc::new(Mutex::new(FakeState { entries, refresh_calls: 0, lock_calls: 0 }));
    let refresher = FakeRefresher {
        now: NOW,
        state: state.clone(),
        should_succeed: true,
        on_lock: None,
        on_refresh: Some(Box::new(|st| {
            // Bob is listed FIRST, Alice's replacement gets a new path i9.
            st.entries.retain(|e| e.path != ITEM_ALICE);
            st.entries.push(FakeEntry {
                path: ITEM_ALICE_NEW.into(),
                service: "gh:_refreshable:github.com".into(),
                username: "alice".into(),
                params: vec![],
                secret: FRESH_JSON.as_bytes().to_vec(),
                content_type: "text/plain".into(),
            });
        })),
    };
    let (reply, final_state) = with_gate(&["gh:github.com", "gh:_refreshable:github.com"], state, refresher, |client| {
        let wanted = Value::Array("o".into(), vec![Value::Path(ITEM_ALICE.into()), Value::Path(ITEM_BOB.into())]);
        client.call(SECRETS, ROOT, SERVICE, "GetSecrets", &[wanted, Value::Path(SESSION.into())]).unwrap()
    });
    let entries_out = reply[0].items().unwrap();
    assert_eq!(entries_out.len(), 2);
    let mut found_alice = None;
    let mut found_bob = None;
    for entry in entries_out {
        if let Value::DictEntry(k, v) = entry {
            let bytes = v.items().unwrap()[2].bytes().unwrap();
            match k.string() {
                Some(ITEM_ALICE) => found_alice = Some(bytes),
                Some(ITEM_BOB) => found_bob = Some(bytes),
                other => panic!("unexpected key in GetSecrets reply: {other:?}"),
            }
        }
    }
    assert_eq!(found_alice.as_deref(), Some(FRESH_JSON.as_bytes()));
    assert_eq!(found_bob.as_deref(), Some(BOB_JSON.as_bytes()));
    assert_eq!(final_state.refresh_calls, 1);
}

#[test]
fn double_check_under_lock_skips_spawn_when_already_fresh() {
    let state = Arc::new(Mutex::new(FakeState {
        entries: alice_stale_entries(),
        refresh_calls: 0,
        lock_calls: 0,
    }));
    let refresher = FakeRefresher {
        now: NOW,
        state: state.clone(),
        should_succeed: true,
        on_lock: Some(Box::new(|st| {
            // Another process refreshed before we acquired the flock.
            if let Some(e) = st.entries.iter_mut().find(|e| e.path == ITEM_ALICE) {
                e.secret = FRESH_JSON.as_bytes().to_vec();
            }
        })),
        on_refresh: None,
    };
    let (reply, final_state) = with_gate(&["gh:github.com", "gh:_refreshable:github.com"], state, refresher, |client| {
        client.call(SECRETS, ITEM_ALICE, ITEM, "GetSecret", &[Value::Path(SESSION.into())]).unwrap()
    });
    assert_eq!(reply[0].items().unwrap()[2].bytes().unwrap(), FRESH_JSON.as_bytes());
    assert_eq!(final_state.lock_calls, 1);
    assert_eq!(final_state.refresh_calls, 0);
}

#[test]
fn skips_when_paired_service_missing_encrypted_non_refreshable_or_failed() {
    // 1. Missing paired gh:<host>
    let state = Arc::new(Mutex::new(FakeState { entries: alice_stale_entries(), refresh_calls: 0, lock_calls: 0 }));
    let refresher = FakeRefresher { now: NOW, state: state.clone(), should_succeed: true, on_lock: None, on_refresh: None };
    let (reply, st) = with_gate(&["gh:_refreshable:github.com"], state, refresher, |c| {
        c.call(SECRETS, ITEM_ALICE, ITEM, "GetSecret", &[Value::Path(SESSION.into())]).unwrap()
    });
    assert_eq!(reply[0].items().unwrap()[2].bytes().unwrap(), STALE_JSON.as_bytes());
    assert_eq!((st.lock_calls, st.refresh_calls), (0, 0));

    // 2. DH-encrypted secret (non-empty params)
    let mut enc = alice_stale_entries();
    enc[0].params = vec![1, 2, 3, 4];
    let state = Arc::new(Mutex::new(FakeState { entries: enc, refresh_calls: 0, lock_calls: 0 }));
    let refresher = FakeRefresher { now: NOW, state: state.clone(), should_succeed: true, on_lock: None, on_refresh: None };
    let (reply, st) = with_gate(&["gh:github.com", "gh:_refreshable:github.com"], state, refresher, |c| {
        c.call(SECRETS, ITEM_ALICE, ITEM, "GetSecret", &[Value::Path(SESSION.into())]).unwrap()
    });
    assert_eq!(reply[0].items().unwrap()[2].bytes().unwrap(), STALE_JSON.as_bytes());
    assert_eq!((st.lock_calls, st.refresh_calls), (0, 0));

    // 2b. Non-plaintext content type
    let mut bin = alice_stale_entries();
    bin[0].content_type = "application/octet-stream".into();
    let state = Arc::new(Mutex::new(FakeState { entries: bin, refresh_calls: 0, lock_calls: 0 }));
    let refresher = FakeRefresher { now: NOW, state: state.clone(), should_succeed: true, on_lock: None, on_refresh: None };
    let (reply, st) = with_gate(&["gh:github.com", "gh:_refreshable:github.com"], state, refresher, |c| {
        c.call(SECRETS, ITEM_ALICE, ITEM, "GetSecret", &[Value::Path(SESSION.into())]).unwrap()
    });
    assert_eq!(reply[0].items().unwrap()[2].bytes().unwrap(), STALE_JSON.as_bytes());
    assert_eq!((st.lock_calls, st.refresh_calls), (0, 0));

    // 2c. Already fresh secret (> 600s remaining)
    let mut fresh = alice_stale_entries();
    fresh[0].secret = FRESH_JSON.as_bytes().to_vec();
    let state = Arc::new(Mutex::new(FakeState { entries: fresh, refresh_calls: 0, lock_calls: 0 }));
    let refresher = FakeRefresher { now: NOW, state: state.clone(), should_succeed: true, on_lock: None, on_refresh: None };
    let (reply, st) = with_gate(&["gh:github.com", "gh:_refreshable:github.com"], state, refresher, |c| {
        c.call(SECRETS, ITEM_ALICE, ITEM, "GetSecret", &[Value::Path(SESSION.into())]).unwrap()
    });
    assert_eq!(reply[0].items().unwrap()[2].bytes().unwrap(), FRESH_JSON.as_bytes());
    assert_eq!((st.lock_calls, st.refresh_calls), (0, 0));

    // 3. Non-refreshable service
    let state = Arc::new(Mutex::new(FakeState {
        entries: vec![FakeEntry {
            path: ITEM_PLAIN.into(),
            service: "other-svc".into(),
            username: "me".into(),
            params: vec![],
            secret: STALE_JSON.as_bytes().to_vec(),
            content_type: "text/plain".into(),
        }],
        refresh_calls: 0,
        lock_calls: 0,
    }));
    let refresher = FakeRefresher { now: NOW, state: state.clone(), should_succeed: true, on_lock: None, on_refresh: None };
    let (reply, st) = with_gate(&["gh:github.com", "gh:_refreshable:github.com", "other-svc"], state, refresher, |c| {
        c.call(SECRETS, ITEM_PLAIN, ITEM, "GetSecret", &[Value::Path(SESSION.into())]).unwrap()
    });
    assert_eq!(reply[0].items().unwrap()[2].bytes().unwrap(), STALE_JSON.as_bytes());
    assert_eq!((st.lock_calls, st.refresh_calls), (0, 0));

    // 4. Refresh failure / cooldown -> fail-safe returns original secret
    let state = Arc::new(Mutex::new(FakeState { entries: alice_stale_entries(), refresh_calls: 0, lock_calls: 0 }));
    let refresher = FakeRefresher { now: NOW, state: state.clone(), should_succeed: false, on_lock: None, on_refresh: None };
    let (reply, st) = with_gate(&["gh:github.com", "gh:_refreshable:github.com"], state, refresher, |c| {
        c.call(SECRETS, ITEM_ALICE, ITEM, "GetSecret", &[Value::Path(SESSION.into())]).unwrap()
    });
    assert_eq!(reply[0].items().unwrap()[2].bytes().unwrap(), STALE_JSON.as_bytes());
    assert_eq!(st.refresh_calls, 1);
}

#[test]
fn write_methods_stay_access_denied_with_refresher_enabled() {
    let state = Arc::new(Mutex::new(FakeState { entries: alice_stale_entries(), refresh_calls: 0, lock_calls: 0 }));
    let refresher = FakeRefresher { now: NOW, state: state.clone(), should_succeed: true, on_lock: None, on_refresh: None };
    let (_, st) = with_gate(&["gh:github.com", "gh:_refreshable:github.com"], state, refresher, |client| {
        for (path, iface, member) in [
            ("/org/freedesktop/secrets/collection/login", COLLECTION, "CreateItem"),
            (ITEM_ALICE, ITEM, "SetSecret"),
            (ITEM_ALICE, ITEM, "Delete"),
            (ITEM_ALICE, PROPERTIES, "Set"),
        ] {
            assert_eq!(error_name(client.call(SECRETS, path, iface, member, &[])), DENIED, "{iface}.{member}");
        }
    });
    assert_eq!((st.lock_calls, st.refresh_calls), (0, 0));
}

#[test]
fn refresh_target_rejects_unallowed_refreshable_service_and_handles_missing_username() {
    // 1. TOCTOU defense: item reports gh:_refreshable:other.com while names only allow gh:other.com
    //    (not gh:_refreshable:other.com).
    let state = Arc::new(Mutex::new(FakeState {
        entries: vec![FakeEntry {
            path: ITEM_ALICE.into(),
            service: "gh:_refreshable:other.com".into(),
            username: "alice".into(),
            params: vec![],
            secret: STALE_JSON.as_bytes().to_vec(),
            content_type: "text/plain".into(),
        }],
        refresh_calls: 0,
        lock_calls: 0,
    }));
    let (stream, handle) = fake_bus(state);
    let mut conn = Conn::over(stream).unwrap();
    let names = vec![
        "gh:github.com".to_string(),
        "gh:_refreshable:github.com".to_string(),
        "gh:other.com".to_string(),
    ];
    assert!(refresh_target(&mut conn, &names, ITEM_ALICE).is_none());
    drop(conn);
    handle.join().unwrap();

    // 2. Missing username attribute: SearchItems with 1 replaced path resolves to the new path.
    let state = Arc::new(Mutex::new(FakeState {
        entries: vec![FakeEntry {
            path: ITEM_ALICE.into(),
            service: "gh:_refreshable:github.com".into(),
            username: String::new(),
            params: vec![],
            secret: STALE_JSON.as_bytes().to_vec(),
            content_type: "text/plain".into(),
        }],
        refresh_calls: 0,
        lock_calls: 0,
    }));
    let refresher = FakeRefresher {
        now: NOW,
        state: state.clone(),
        should_succeed: true,
        on_lock: None,
        on_refresh: Some(Box::new(|st| {
            st.entries = vec![FakeEntry {
                path: ITEM_ALICE_NEW.into(),
                service: "gh:_refreshable:github.com".into(),
                username: String::new(),
                params: vec![],
                secret: FRESH_JSON.as_bytes().to_vec(),
                content_type: "text/plain".into(),
            }];
        })),
    };
    let (reply, final_state) = with_gate(&["gh:github.com", "gh:_refreshable:github.com"], state, refresher, |client| {
        client.call(SECRETS, ITEM_ALICE, ITEM, "GetSecret", &[Value::Path(SESSION.into())]).unwrap()
    });
    assert_eq!(reply[0].items().unwrap()[2].bytes().unwrap(), FRESH_JSON.as_bytes());
    assert_eq!(final_state.refresh_calls, 1);
}

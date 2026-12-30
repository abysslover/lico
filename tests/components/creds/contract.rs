use lico_creds::{creds, dbus, keyring};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "lico-creds-contract-{tag}-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn creds_metadata_round_trip_list_find_and_remove() {
    let dir = Scratch::new("crud");
    assert!(creds::list(&dir.0).unwrap().is_empty());
    let r1 = creds::random_ref().unwrap();
    let r2 = creds::random_ref().unwrap();
    assert_eq!(r1.len(), 32);
    assert_ne!(r1, r2);
    assert!(r1.bytes().all(|b| b.is_ascii_hexdigit()));

    creds::add(&dir.0, &r1, "claude", "acct-1", "api_key", "key ending 1234").unwrap();
    creds::add(&dir.0, &r2, "codex", "acct-2", "oauth", "token ending 5678").unwrap();

    let all = creds::list(&dir.0).unwrap();
    assert_eq!(all.len(), 2);
    let found = creds::find(&dir.0, &r1).unwrap().expect("r1 present");
    assert_eq!(found["provider"], "claude");
    assert_eq!(found["account"], "acct-1");
    assert_eq!(found["masked_label"], "key ending 1234");

    creds::remove(&dir.0, &r1).unwrap();
    assert!(creds::find(&dir.0, &r1).unwrap().is_none());
    assert!(creds::find(&dir.0, &r2).unwrap().is_some());
}

#[test]
fn dbus_values_signatures_and_wipe() {
    let ba = dbus::byte_array(b"abc");
    assert_eq!(ba.sig(), "ay");
    assert_eq!(ba.bytes(), Some(b"abc".to_vec()));

    let v = dbus::Value::Struct(vec![
        dbus::Value::Byte(1),
        dbus::Value::Variant(Box::new(dbus::Value::Str("ok".into()))),
    ]);
    assert_eq!(v.sig(), "(yv)");
    assert_eq!(v.items().unwrap().len(), 2);
    assert_eq!(dbus::Value::Path("/a/b".into()).string(), Some("/a/b"));

    let mut secret = b"super-secret".to_vec();
    dbus::wipe(&mut secret);
    assert!(secret.iter().all(|&b| b == 0));

    let mut vec_secret = b"another-secret".to_vec();
    keyring::wipe_secret(&mut vec_secret);
    assert!(vec_secret.is_empty());
}

#[test]
fn keyring_error_exit_codes_and_actions_stay_distinct() {
    for err in [
        keyring::Error::NoBus,
        keyring::Error::NoService,
        keyring::Error::NoDefault,
        keyring::Error::Locked,
    ] {
        assert_eq!(err.exit_code(), 3);
        assert!(!err.action().is_empty());
    }
    assert_eq!(keyring::Error::NotFound.exit_code(), 4);
    assert_eq!(keyring::Error::Failed("boom".into()).exit_code(), 5);
}

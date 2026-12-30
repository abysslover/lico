use super::*;
use std::io::Write;
use lico_os::unix::fs::symlink;

fn home(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lico_browser_engine_{name}_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn mkdirs(path: &Path) {
    std::fs::create_dir_all(path).unwrap();
    let mut at = PathBuf::new();
    for part in path.components() {
        at.push(part);
    }
}

fn dir_mode(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

fn put(dir: &Path, name: &str, content: &[u8], mode: u32) -> PathBuf {
    let p = dir.join(name);
    let mut f = File::create(&p).unwrap();
    f.write_all(content).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode)).unwrap();
    p
}

fn pin_of(engine: &[u8]) -> String {
    sha256::hex_of(engine).unwrap()
}

/// A pinned install in a private home: HOME/.local/share/lico/browser/moli-v1.1.25 with the engine file.
fn installed(name: &str, engine: &[u8]) -> (PathBuf, PathBuf) {
    let h = home(name);
    let dir = Where { home: h.clone(), xdg_data: None, state_dir: h.join("state") }.pinned_dir();
    mkdirs(&dir);
    let mut at = h.clone();
    for part in dir.strip_prefix(&h).unwrap().components() {
        at.push(part);
        dir_mode(&at, 0o700);
    }
    put(&dir, ENGINE_FILE, engine, 0o700);
    (h, dir)
}

#[test]
fn the_pinned_constants_are_the_ones_of_the_release_that_was_measured() {
    assert_eq!(RELEASE, "v1.1.25");
    assert!(ARCHIVE_URL.ends_with("/v1.1.25/moli-x86_64-unknown-linux-gnu.tar.gz") && ARCHIVE_URL.starts_with("https://github.com/"));
    for hash in [ARCHIVE_SHA256, ENGINE_SHA256] {
        assert!(hash.len() == 64 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')), "{hash}");
    }
    assert_eq!((ENGINE_FILE, SETTING_FILE), ("moli", "browser.json"));
}

#[test]
fn the_host_speaks_the_contract_of_the_engine_record() {
    assert_eq!(HOST_CONTRACT, lico_engine::CONTRACT, "also checked when the host is built");
}

#[test]
fn the_pinned_dir_follows_xdg_data_home_else_the_home_directory() {
    let a = Where { home: "/h".into(), xdg_data: None, state_dir: "/s".into() };
    assert_eq!(a.pinned_dir(), PathBuf::from("/h/.local/share/lico/browser/moli-v1.1.25"));
    let b = Where { home: "/h".into(), xdg_data: Some("/h/share".into()), state_dir: "/s".into() };
    assert_eq!(b.pinned_dir(), PathBuf::from("/h/share/lico/browser/moli-v1.1.25"));
}

#[test]
fn a_pinned_engine_whose_hashes_match_is_opened_and_one_that_differs_is_refused() {
    let (h, dir) = installed("pinned", b"engine bytes");
    let pe = pin_of(b"engine bytes");
    assert!(open_pinned(&h, &dir, &Pins { engine: &pe }).is_ok());
    let other = pin_of(b"another engine");
    assert_eq!(open_pinned(&h, &dir, &Pins { engine: &other }).unwrap_err(), Problem::Mismatch, "a different engine");
    // one changed byte in the engine is enough
    put(&dir, ENGINE_FILE, b"engine byteS", 0o700);
    assert_eq!(open_pinned(&h, &dir, &Pins { engine: &pe }).unwrap_err(), Problem::Mismatch);
}

#[test]
fn nothing_installed_is_absent_and_names_the_directory() {
    let h = home("absent");
    let at = Where { home: h.clone(), xdg_data: None, state_dir: h.join("state") };
    match locate(&at, &PINNED) {
        Err(Problem::Absent { dir }) => assert_eq!(dir, at.pinned_dir()),
        other => panic!("{other:?}"),
    }
    // the directory exists and the file does not
    let (h2, dir) = installed("absent2", b"e");
    std::fs::remove_file(dir.join(ENGINE_FILE)).unwrap();
    assert!(matches!(open_pinned(&h2, &dir, &PINNED), Err(Problem::Absent { .. })));
}

#[test]
fn a_directory_or_file_that_others_can_write_or_a_link_is_refused_at_every_level() {
    let pe = pin_of(b"e");
    let pins = Pins { engine: &pe };
    // the directory itself, and each parent below home, group- or world-writable
    for level in 0..5 {
        let (h, dir) = installed(&format!("writable{level}"), b"e");
        let parts: Vec<_> = dir.strip_prefix(&h).unwrap().components().collect();
        let mut at = h.clone();
        for part in &parts[..=level] {
            at.push(part);
        }
        dir_mode(&at, 0o770);
        assert!(matches!(open_pinned(&h, &dir, &pins), Err(Problem::Unsafe(_))), "level {level} group-writable");
        dir_mode(&at, 0o707);
        assert!(matches!(open_pinned(&h, &dir, &pins), Err(Problem::Unsafe(_))), "level {level} world-writable");
        dir_mode(&at, 0o755);
        assert!(open_pinned(&h, &dir, &pins).is_ok(), "level {level}: readable by others is fine, writable is not");
    }
    // the file itself
    let (h, dir) = installed("filemode", b"e");
    std::fs::set_permissions(dir.join(ENGINE_FILE), std::fs::Permissions::from_mode(0o770)).unwrap();
    assert!(matches!(open_pinned(&h, &dir, &pins), Err(Problem::Unsafe(_))));
    std::fs::set_permissions(dir.join(ENGINE_FILE), std::fs::Permissions::from_mode(0o600)).unwrap();
    assert!(matches!(open_pinned(&h, &dir, &pins), Err(Problem::Unsafe(_))), "no execute bit");
    std::fs::set_permissions(dir.join(ENGINE_FILE), std::fs::Permissions::from_mode(0o500)).unwrap();
    assert!(open_pinned(&h, &dir, &pins).is_ok(), "the control: owner read and execute is accepted");
    // a symbolic link as the file, and as a directory on the way
    let (h, dir) = installed("linkfile", b"e");
    let real = put(&dir, "real", b"e", 0o700);
    std::fs::remove_file(dir.join(ENGINE_FILE)).unwrap();
    symlink(&real, dir.join(ENGINE_FILE)).unwrap();
    assert!(matches!(open_pinned(&h, &dir, &pins), Err(Problem::Unsafe(_))), "a link in place of the file");
    let (h, dir) = installed("linkdir", b"e");
    let moved = h.join("moved");
    std::fs::rename(dir.parent().unwrap(), &moved).unwrap();
    symlink(&moved, dir.parent().unwrap()).unwrap();
    assert!(matches!(open_pinned(&h, &dir, &pins), Err(Problem::Unsafe(_))), "a link in place of a directory on the way");
}

#[test]
fn a_setting_that_only_names_the_search_engine_names_no_engine_and_is_no_error() {
    let h = home("search_key");
    let state = h.join("state");
    std::fs::create_dir_all(&state).unwrap();
    put(&state, SETTING_FILE, b"{\"browser_search\": \"https://x.test/?q=%s\"}", 0o600);
    assert_eq!(read_setting(&state).unwrap(), None, "the search key is known: the engine is the pinned one");
    assert_eq!(setting_value(&state, "browser_search"), Some(serde_json::json!("https://x.test/?q=%s")));
    assert_eq!(setting_value(&state, "other"), None);
    put(&state, SETTING_FILE, b"{\"browser_search\": 5, \"auto_install\": false}", 0o600);
    assert_eq!(setting_value(&state, "browser_search"), Some(serde_json::json!(5)), "the value is given as it is: the reader judges it");
    assert!(auto_install_off(&state));
    put(&state, SETTING_FILE, b"{\"browser_search\": \"https://x.test/?q=%s\"}", 0o644);
    assert_eq!(setting_value(&state, "browser_search"), None, "a file others can read says nothing");
    put(&state, SETTING_FILE, b"{\"unknown\": 1}", 0o600);
    assert!(matches!(read_setting(&state), Err(Problem::Setting(_))), "a file of only unknown keys is still refused");
}

#[test]
fn the_old_stealth_setting_of_0_6_2_is_read_and_ignored() {
    let h = home("stealth");
    let state = h.join("state");
    std::fs::create_dir_all(&state).unwrap();
    for content in ["{\"stealth\": true}", "{\"stealth\": false}", "{\"stealth\": true, \"auto_install\": false}"] {
        put(&state, SETTING_FILE, content.as_bytes(), 0o600);
        assert_eq!(read_setting(&state).unwrap(), None, "{content}: a setting that only says stealth names no engine and is no error");
    }
    put(&state, SETTING_FILE, b"{\"stealth\": true}", 0o600);
    assert!(!auto_install_off(&state), "stealth does not touch the self-install");
    put(&state, SETTING_FILE, b"{\"auto_install\": false}", 0o600);
    assert!(auto_install_off(&state));
}

#[test]
fn an_engine_outside_the_home_directory_is_refused() {
    let h = home("outside");
    let elsewhere = home("elsewhere");
    put(&elsewhere, ENGINE_FILE, b"e", 0o700);
    assert!(matches!(check_chain(&h, &elsewhere), Err(Problem::Unsafe(_))));
    assert!(matches!(open_unpinned(&h, &elsewhere), Err(Problem::Unsafe(_))));
}

#[test]
fn the_owners_setting_names_an_unpinned_engine_and_must_be_owner_only() {
    let h = home("setting");
    let state = h.join("state");
    std::fs::create_dir_all(&state).unwrap();
    let engine_dir = h.join("my-engine");
    std::fs::create_dir_all(&engine_dir).unwrap();
    dir_mode(&engine_dir, 0o700);
    put(&engine_dir, ENGINE_FILE, b"not the release", 0o700);
    assert_eq!(read_setting(&state).unwrap(), None, "no file, no setting");
    let at = Where { home: h.clone(), xdg_data: None, state_dir: state.clone() };
    put(&state, SETTING_FILE, format!("{{\"engine_dir\": {:?}}}", engine_dir.to_str().unwrap()).as_bytes(), 0o600);
    let found = locate(&at, &PINNED).unwrap();
    assert!(found.unpinned && found.dir == engine_dir && !found.gpu, "the setting wins and is marked");
    for (word, gpu) in [("true", true), ("false", false), ("\"yes\"", false)] {
        put(&state, SETTING_FILE, format!("{{\"engine_dir\": {:?}, \"gpu\": {word}}}", engine_dir.to_str().unwrap()).as_bytes(), 0o600);
        assert_eq!(locate(&at, &PINNED).unwrap().gpu, gpu, "the graphics card is opened by the word true only: {word}");
    }
    put(&state, SETTING_FILE, b"{\"gpu\": true}", 0o600);
    assert_eq!(read_setting(&state).unwrap(), None, "the word alone names no engine: the pinned one runs, which gets no card");
    for (content, mode, why) in [
        (format!("{{\"engine_dir\": {:?}}}", engine_dir.to_str().unwrap()), 0o640, "group-readable"),
        (format!("{{\"engine_dir\": {:?}}}", engine_dir.to_str().unwrap()), 0o644, "world-readable"),
        ("not json".to_string(), 0o600, "not JSON"),
        ("{}".to_string(), 0o600, "no engine_dir"),
        ("{\"engine_dir\": \"relative/dir\"}".to_string(), 0o600, "relative"),
        ("{\"engine_dir\": \"/a/../b\"}".to_string(), 0o600, "with .."),
    ] {
        put(&state, SETTING_FILE, content.as_bytes(), mode);
        assert!(matches!(read_setting(&state), Err(Problem::Setting(_))), "{why}");
        assert!(locate(&at, &PINNED).is_err(), "{why}: a damaged setting is an error, not a fall back to the pinned engine");
    }
}

#[test]
fn the_open_file_is_what_was_hashed_even_when_the_path_is_replaced_after() {
    let (h, dir) = installed("swap", b"the real engine");
    let pe = pin_of(b"the real engine");
    let opened = open_pinned(&h, &dir, &Pins { engine: &pe }).unwrap();
    put(&dir, "other", b"a different program", 0o700);
    std::fs::rename(dir.join("other"), dir.join(ENGINE_FILE)).unwrap();
    let mut again = opened;
    assert_eq!(hash_of(&mut again).unwrap(), pe, "the descriptor still names the file that was checked");
}

//! Unit tests for `account_chrome` and `account_chrome_watch`: managed regular-file `DevToolsActivePort`
//! copy (`O_NOFOLLOW`-safe for `chrome-devtools-mcp`), legacy symlink upgrade, non-clobber safety,
//! and zero-polling Linux `inotify` live sync (`M33-P68`).

use super::*;
use crate::handoff::Scratch;
use lico_os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::fs;
use std::io::Read;
use std::os::unix::fs::symlink;
use std::time::{Duration, Instant};

fn read_nofollow(path: &Path) -> std::io::Result<String> {
    let mut file = fs::OpenOptions::new().read(true).custom_flags(lico_util::flags::O_NOFOLLOW).open(path)?;
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    Ok(text)
}

#[test]
fn enable_and_disable_syncs_regular_file_readable_with_o_nofollow_and_cleans_on_chrome_exit() {
    let scratch = Scratch::new("account_chrome_regfile_roundtrip");
    let owner_cfg = scratch.0.join("owner_config");
    let acct_home = scratch.0.join("acct_home");
    fs::create_dir_all(owner_cfg.join("google-chrome")).unwrap();
    fs::create_dir_all(owner_cfg.join("chromium")).unwrap();
    fs::create_dir_all(&acct_home).unwrap();

    // Owner has cookies & local state beside DevToolsActivePort (none of which may be linked/copied).
    fs::write(owner_cfg.join("google-chrome/Local State"), b"secret-local-state").unwrap();
    fs::write(owner_cfg.join("google-chrome/Cookies"), b"secret-cookies").unwrap();
    fs::write(owner_cfg.join("google-chrome/DevToolsActivePort"), b"9222\n/devtools/browser/uuid-1\n").unwrap();

    // Enable: copies only google-chrome's live DevToolsActivePort as a 0o600 regular file; chromium (closed) has no file.
    sync_with_owner(true, &acct_home, &owner_cfg);
    let gc_copy = acct_home.join(".config/google-chrome/DevToolsActivePort");
    let cr_copy = acct_home.join(".config/chromium/DevToolsActivePort");
    let meta = fs::symlink_metadata(&gc_copy).unwrap();
    assert!(meta.file_type().is_file(), "must be a regular file, never a symlink");
    assert_eq!(meta.permissions().mode() & 0o777, 0o600);
    assert_eq!(read_nofollow(&gc_copy).unwrap(), "9222\n/devtools/browser/uuid-1\n", "O_RDONLY|O_NOFOLLOW must succeed");
    assert!(fs::symlink_metadata(&cr_copy).is_err(), "closed browser leaves no stale port file");
    assert!(!acct_home.join(".config/google-chrome-beta").exists(), "absent owner browser dir not created");
    assert!(!acct_home.join(".config/google-chrome/Local State").exists(), "profile files never exposed");
    assert!(!acct_home.join(".config/google-chrome/Cookies").exists(), "cookies never exposed");

    // Chrome restarts with rotated UUID -> re-sync updates atomically in place
    fs::write(owner_cfg.join("google-chrome/DevToolsActivePort"), b"9223\n/devtools/browser/uuid-2\n").unwrap();
    sync_with_owner(true, &acct_home, &owner_cfg);
    assert_eq!(read_nofollow(&gc_copy).unwrap(), "9223\n/devtools/browser/uuid-2\n");

    // Chrome exits cleanly (owner file deleted) -> sync removes managed copy & marker so agy sees ENOENT
    fs::remove_file(owner_cfg.join("google-chrome/DevToolsActivePort")).unwrap();
    sync_with_owner(true, &acct_home, &owner_cfg);
    assert!(fs::symlink_metadata(&gc_copy).is_err());
    assert!(fs::symlink_metadata(acct_home.join(".config/google-chrome/.lico-devtools-port")).is_err());

    // Chrome starts again -> copy reappears; disable removes copy and leaves owner file untouched
    fs::write(owner_cfg.join("google-chrome/DevToolsActivePort"), b"9224\n/devtools/browser/uuid-3\n").unwrap();
    sync_with_owner(true, &acct_home, &owner_cfg);
    assert_eq!(read_nofollow(&gc_copy).unwrap(), "9224\n/devtools/browser/uuid-3\n");
    sync_with_owner(false, &acct_home, &owner_cfg);
    assert!(fs::symlink_metadata(&gc_copy).is_err());
    assert_eq!(fs::read_to_string(owner_cfg.join("google-chrome/DevToolsActivePort")).unwrap(), "9224\n/devtools/browser/uuid-3\n");
}

#[test]
fn upgrades_legacy_symlink_seamlessly_and_never_clobbers_user_files_or_foreign_symlinks() {
    let scratch = Scratch::new("account_chrome_safety");
    let owner_cfg = scratch.0.join("owner_config");
    let decoy = scratch.0.join("decoy");
    fs::create_dir_all(owner_cfg.join("google-chrome")).unwrap();
    fs::create_dir_all(owner_cfg.join("chromium")).unwrap();
    fs::create_dir_all(&decoy).unwrap();
    let owner_gc_port = owner_cfg.join("google-chrome/DevToolsActivePort");
    let owner_cr_port = owner_cfg.join("chromium/DevToolsActivePort");
    fs::write(&owner_gc_port, b"9222\n/devtools/browser/upgraded\n").unwrap();
    fs::write(&owner_cr_port, b"9225\n/devtools/browser/cr-ok\n").unwrap();

    // Case 0: legacy 5acbb9d symlink pointing to owner_gc_port is atomically replaced by a 0o600 regular file
    let acct0 = scratch.0.join("acct0");
    fs::create_dir_all(acct0.join(".config/google-chrome")).unwrap();
    let legacy = acct0.join(".config/google-chrome/DevToolsActivePort");
    symlink(&owner_gc_port, &legacy).unwrap();
    assert!(read_nofollow(&legacy).is_err(), "legacy symlink fails O_NOFOLLOW with ELOOP");
    sync_with_owner(true, &acct0, &owner_cfg);
    assert!(fs::symlink_metadata(&legacy).unwrap().file_type().is_file(), "legacy symlink upgraded to regular file");
    assert_eq!(read_nofollow(&legacy).unwrap(), "9222\n/devtools/browser/upgraded\n");

    // Case 0b: legacy symlink is also removed cleanly when disabled
    let acct0b = scratch.0.join("acct0b");
    fs::create_dir_all(acct0b.join(".config/google-chrome")).unwrap();
    let legacy_b = acct0b.join(".config/google-chrome/DevToolsActivePort");
    symlink(&owner_gc_port, &legacy_b).unwrap();
    sync_with_owner(false, &acct0b, &owner_cfg);
    assert!(fs::symlink_metadata(&legacy_b).is_err(), "legacy symlink cleaned on disable");

    // Case 1: account_home/.config is a symlink -> must not follow or write into decoy
    let acct1 = scratch.0.join("acct1");
    fs::create_dir_all(&acct1).unwrap();
    symlink(&decoy, acct1.join(".config")).unwrap();
    sync_with_owner(true, &acct1, &owner_cfg);
    assert!(!decoy.join("google-chrome").exists(), "symlinked .config must not be traversed");

    // Case 2: account_home/.config/google-chrome is a symlink -> skip it, still sync real chromium dir
    let acct2 = scratch.0.join("acct2");
    fs::create_dir_all(acct2.join(".config")).unwrap();
    symlink(&decoy, acct2.join(".config/google-chrome")).unwrap();
    sync_with_owner(true, &acct2, &owner_cfg);
    assert!(!decoy.join("DevToolsActivePort").exists(), "symlinked browser dir must not be traversed");
    assert_eq!(read_nofollow(&acct2.join(".config/chromium/DevToolsActivePort")).unwrap(), "9225\n/devtools/browser/cr-ok\n");

    // Case 3: unmarked regular file and foreign symlink are neither overwritten on enable nor deleted on disable
    let acct3 = scratch.0.join("acct3");
    fs::create_dir_all(acct3.join(".config/google-chrome")).unwrap();
    fs::create_dir_all(acct3.join(".config/chromium")).unwrap();
    let reg = acct3.join(".config/google-chrome/DevToolsActivePort");
    let foreign = acct3.join(".config/chromium/DevToolsActivePort");
    fs::write(&reg, b"user-regular-file").unwrap();
    symlink(decoy.join("other_port"), &foreign).unwrap();

    sync_with_owner(true, &acct3, &owner_cfg);
    assert_eq!(fs::read_to_string(&reg).unwrap(), "user-regular-file");
    assert_eq!(fs::read_link(&foreign).unwrap(), decoy.join("other_port"));

    sync_with_owner(false, &acct3, &owner_cfg);
    assert_eq!(fs::read_to_string(&reg).unwrap(), "user-regular-file", "disable must never remove unmarked regular file");
    assert_eq!(fs::read_link(&foreign).unwrap(), decoy.join("other_port"), "disable must never remove foreign symlink");
}

#[test]
fn removing_account_home_leaves_real_owner_devtools_active_port_intact() {
    let scratch = Scratch::new("account_chrome_remove");
    let owner_cfg = scratch.0.join("owner_config");
    let acct_home = scratch.0.join("acct_home");
    fs::create_dir_all(owner_cfg.join("google-chrome")).unwrap();
    fs::create_dir_all(&acct_home).unwrap();
    let real_port = owner_cfg.join("google-chrome/DevToolsActivePort");
    fs::write(&real_port, b"9222\n/devtools/browser/keep-me\n").unwrap();

    sync_with_owner(true, &acct_home, &owner_cfg);
    fs::remove_dir_all(&acct_home).unwrap();
    assert_eq!(fs::read_to_string(&real_port).unwrap(), "9222\n/devtools/browser/keep-me\n");
}

#[cfg(target_os = "linux")]
#[test]
fn inotify_watcher_syncs_new_uuids_and_deletions_live_and_shuts_down_cleanly() {
    let scratch = Scratch::new("account_chrome_inotify");
    let owner_cfg = scratch.0.join("owner_config");
    let acct_home = scratch.0.join("acct_home");
    fs::create_dir_all(&owner_cfg).unwrap();
    fs::create_dir_all(&acct_home).unwrap();

    let (cfg_cb, home_cb) = (owner_cfg.clone(), acct_home.clone());
    let watch = crate::account_chrome_watch::start(owner_cfg.clone(), move || {
        sync_with_owner(true, &home_cb, &cfg_cb);
    })
    .expect("inotify watcher starts on Linux");

    let wait_until = |what: &str, pred: &dyn Fn() -> bool| {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !pred() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    };

    // Browser dir created AFTER watcher started -> Root watch picks it up and syncs DevToolsActivePort
    let owner_gc = owner_cfg.join("google-chrome");
    let owner_port = owner_gc.join("DevToolsActivePort");
    let acct_copy = acct_home.join(".config/google-chrome/DevToolsActivePort");
    fs::create_dir_all(&owner_gc).unwrap();
    fs::write(&owner_port, b"9222\n/devtools/browser/live-1\n").unwrap();
    wait_until("initial live sync", &|| read_nofollow(&acct_copy).ok().as_deref() == Some("9222\n/devtools/browser/live-1\n"));

    // Chrome restarts with a rotated UUID -> updated automatically (< 500 ms)
    fs::write(&owner_port, b"9223\n/devtools/browser/live-2\n").unwrap();
    wait_until("rotated UUID sync", &|| read_nofollow(&acct_copy).ok().as_deref() == Some("9223\n/devtools/browser/live-2\n"));

    // Chrome exits -> copy removed automatically
    fs::remove_file(&owner_port).unwrap();
    wait_until("delete sync", &|| fs::symlink_metadata(&acct_copy).is_err());

    // Dropping watcher handle closes stop pipe and joins background thread cleanly
    drop(watch);
}

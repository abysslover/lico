//! Unit tests for `account_chrome`: opt-in `DevToolsActivePort` symlink-only bridge (`M33-P68`).

use super::*;
use crate::handoff::Scratch;
use std::fs;
use std::os::unix::fs::symlink;

#[test]
fn enable_and_disable_syncs_only_devtools_active_port_and_tracks_chrome_restarts() {
    let scratch = Scratch::new("account_chrome_roundtrip");
    let owner_cfg = scratch.0.join("owner_config");
    let acct_home = scratch.0.join("acct_home");
    fs::create_dir_all(owner_cfg.join("google-chrome")).unwrap();
    fs::create_dir_all(owner_cfg.join("chromium")).unwrap();
    fs::create_dir_all(&acct_home).unwrap();

    // Owner has cookies & local state beside DevToolsActivePort (none of which may be linked/copied).
    fs::write(owner_cfg.join("google-chrome/Local State"), b"secret-local-state").unwrap();
    fs::write(owner_cfg.join("google-chrome/Cookies"), b"secret-cookies").unwrap();
    fs::write(owner_cfg.join("google-chrome/DevToolsActivePort"), b"9222\n/devtools/browser/uuid-1\n").unwrap();

    // Enable: creates symlinks for present owner browser dirs (even chromium where Chrome is closed -> dangling symlink)
    sync_with_owner(true, &acct_home, &owner_cfg);
    let gc_link = acct_home.join(".config/google-chrome/DevToolsActivePort");
    let cr_link = acct_home.join(".config/chromium/DevToolsActivePort");
    assert!(fs::symlink_metadata(&gc_link).unwrap().file_type().is_symlink());
    assert!(fs::symlink_metadata(&cr_link).unwrap().file_type().is_symlink());
    assert!(!acct_home.join(".config/google-chrome-beta").exists(), "absent owner browser dir not created");
    assert!(!acct_home.join(".config/google-chrome/Local State").exists(), "profile files never exposed");
    assert!(!acct_home.join(".config/google-chrome/Cookies").exists(), "cookies never exposed");

    // Reads live port + UUID through symlink
    assert_eq!(fs::read_to_string(&gc_link).unwrap(), "9222\n/devtools/browser/uuid-1\n");

    // Chrome restarts with a rotated UUID -> immediately visible with zero re-sync
    fs::write(owner_cfg.join("google-chrome/DevToolsActivePort"), b"9223\n/devtools/browser/uuid-2\n").unwrap();
    assert_eq!(fs::read_to_string(&gc_link).unwrap(), "9223\n/devtools/browser/uuid-2\n");

    // Chromium was closed (dangling symlink -> ENOENT), then starts later -> immediately readable
    assert_eq!(fs::read_to_string(&cr_link).unwrap_err().kind(), std::io::ErrorKind::NotFound);
    fs::write(owner_cfg.join("chromium/DevToolsActivePort"), b"9224\n/devtools/browser/cr-1\n").unwrap();
    assert_eq!(fs::read_to_string(&cr_link).unwrap(), "9224\n/devtools/browser/cr-1\n");

    // Disable: removes only Lico's symlinks and leaves owner's real files untouched
    sync_with_owner(false, &acct_home, &owner_cfg);
    assert!(fs::symlink_metadata(&gc_link).is_err());
    assert!(fs::symlink_metadata(&cr_link).is_err());
    assert!(owner_cfg.join("google-chrome/DevToolsActivePort").exists());
    assert!(owner_cfg.join("chromium/DevToolsActivePort").exists());
}

#[test]
fn refuses_symlinked_parents_and_never_clobbers_regular_or_foreign_files() {
    let scratch = Scratch::new("account_chrome_safety");
    let owner_cfg = scratch.0.join("owner_config");
    let decoy = scratch.0.join("decoy");
    fs::create_dir_all(owner_cfg.join("google-chrome")).unwrap();
    fs::create_dir_all(owner_cfg.join("chromium")).unwrap();
    fs::create_dir_all(&decoy).unwrap();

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
    assert!(fs::symlink_metadata(acct2.join(".config/chromium/DevToolsActivePort")).unwrap().file_type().is_symlink());

    // Case 3: existing regular file and foreign symlink are neither overwritten on enable nor deleted on disable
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
    assert_eq!(fs::read_to_string(&reg).unwrap(), "user-regular-file", "disable must never remove regular file");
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

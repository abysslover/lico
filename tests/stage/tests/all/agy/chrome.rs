//! Default-on `agy_chrome` setting (`M33-P68`): mirrors ONLY `DevToolsActivePort` as an `O_NOFOLLOW`-safe
//! `0o600` regular file into isolated `agy` account homes on startup/account creation, tracks live Chrome
//! restarts and exits via zero-polling Linux `inotify`, and toggles live via `settings.set` and
//! `lico settings --agy-chrome on|off` without exposing any other Chrome profile files.

use lico_stage::accounts::{account, home_of};
use lico_stage::agy::agy_host_with;
use lico_stage::{protocol, wait_until, Folder, Start};
use serde_json::{json, Value};
use std::fs;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

fn read_nofollow(path: &Path) -> std::io::Result<String> {
    let mut file = fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(path)?;
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    Ok(text)
}

#[test]
fn agy_chrome_setting_defaults_on_uses_regular_file_with_live_inotify_and_toggles_via_cli() {
    let folder = Folder::new();
    let owner_gc = folder.join("home/.config/google-chrome");
    fs::create_dir_all(&owner_gc).unwrap();
    let owner_port = owner_gc.join("DevToolsActivePort");
    fs::write(&owner_port, b"9222\n/devtools/browser/stage-uuid-1\n").unwrap();
    fs::write(owner_gc.join("Cookies"), b"owner-secret-cookies").unwrap();

    let run = agy_host_with(&folder, &[], Start::default());
    let mut conn = run.conn();
    let acct = account(&mut conn, "agy", "AgyChrome");
    let acct_home = home_of(&folder, &acct).join("home");
    let acct_copy = acct_home.join(".config/google-chrome/DevToolsActivePort");

    // On by default: non-boolean rejected, omitted from status, regular file readable with O_NOFOLLOW
    assert_eq!(conn.refused(json!({"op": "settings.set", "agy_chrome": "yes"})), "bad_request");
    let st0 = conn.ok(json!({"op": "status"}));
    assert_eq!(protocol::reply("status", &st0), [""; 0]);
    assert!(st0["settings"].get("agy_chrome").is_none(), "default-on setting is omitted until set false");
    assert!(fs::symlink_metadata(&acct_copy).unwrap().file_type().is_file(), "must be a regular file, never a symlink");
    assert_eq!(read_nofollow(&acct_copy).unwrap(), "9222\n/devtools/browser/stage-uuid-1\n");
    assert!(!acct_home.join(".config/google-chrome/Cookies").exists(), "other Chrome profile files must never be exposed");

    // Chrome restarts and rotates UUID -> propagates automatically via live inotify (no settings.set or agy restart)
    fs::write(&owner_port, b"9223\n/devtools/browser/stage-uuid-2\n").unwrap();
    wait_until(|| read_nofollow(&acct_copy).ok().as_deref() == Some("9223\n/devtools/browser/stage-uuid-2\n"));

    // Chrome exits cleanly (owner file deleted) -> copy removed automatically via live inotify
    fs::remove_file(&owner_port).unwrap();
    wait_until(|| fs::symlink_metadata(&acct_copy).is_err());

    // Chrome starts again -> copy reappears automatically via live inotify
    fs::write(&owner_port, b"9224\n/devtools/browser/stage-uuid-3\n").unwrap();
    wait_until(|| read_nofollow(&acct_copy).ok().as_deref() == Some("9224\n/devtools/browser/stage-uuid-3\n"));

    // Turn off via CLI (`lico settings --agy-chrome off`): copy removed live, real owner file untouched
    let off = run.cli(&["settings", "--agy-chrome", "off"]);
    assert!(off.status.success(), "{off:?}");
    let show_off = run.cli(&["settings"]);
    assert!(show_off.status.success(), "{show_off:?}");
    let shown: Value = serde_json::from_slice(&show_off.stdout).unwrap();
    assert_eq!(shown["settings"]["agy_chrome"], json!(false));
    let st1 = conn.ok(json!({"op": "status"}));
    assert_eq!(protocol::reply("status", &st1), [""; 0]);
    assert_eq!(st1["settings"]["agy_chrome"], json!(false));
    assert!(fs::symlink_metadata(&acct_copy).is_err(), "copy must be removed when turned off");
    assert_eq!(fs::read_to_string(&owner_port).unwrap(), "9224\n/devtools/browser/stage-uuid-3\n");

    // Turn back on via CLI (`lico settings --agy-chrome on`): omitted again (default on), regular file restored live
    let on = run.cli(&["settings", "--agy-chrome", "on"]);
    assert!(on.status.success(), "{on:?}");
    let st2 = conn.ok(json!({"op": "status"}));
    assert_eq!(protocol::reply("status", &st2), [""; 0]);
    assert!(st2["settings"].get("agy_chrome").is_none());
    assert!(fs::symlink_metadata(&acct_copy).unwrap().file_type().is_file());
    assert_eq!(read_nofollow(&acct_copy).unwrap(), "9224\n/devtools/browser/stage-uuid-3\n");

    // Host startup sync: remove copy while host is stopped, start a fresh host with default settings -> recreated on startup
    drop(conn);
    drop(run);
    fs::remove_file(&acct_copy).unwrap();
    assert!(fs::symlink_metadata(&acct_copy).is_err());
    let run2 = agy_host_with(&folder, &[], Start::default());
    let _conn2 = run2.conn();
    assert!(fs::symlink_metadata(&acct_copy).unwrap().file_type().is_file(), "host startup must sync default-on agy_chrome for existing accounts");
    assert_eq!(read_nofollow(&acct_copy).unwrap(), "9224\n/devtools/browser/stage-uuid-3\n");
}

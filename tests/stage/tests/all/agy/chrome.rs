//! Opt-in `agy_chrome` setting (`M33-P68`): symlinks only `DevToolsActivePort` into isolated
//! `agy` account homes live on `settings.set` and `lico settings --agy-chrome on|off`, without
//! exposing any other Chrome profile files and tracking Chrome restarts automatically.

use lico_stage::accounts::{account, home_of};
use lico_stage::agy::agy_host_with;
use lico_stage::{protocol, Folder, Start};
use serde_json::{json, Value};
use std::fs;

#[test]
fn agy_chrome_setting_toggles_devtools_active_port_symlink_live_via_ipc_and_cli() {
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
    let acct_link = acct_home.join(".config/google-chrome/DevToolsActivePort");

    // Off by default: non-boolean rejected, no symlink created
    assert_eq!(conn.refused(json!({"op": "settings.set", "agy_chrome": "yes"})), "bad_request");
    let st0 = conn.ok(json!({"op": "status"}));
    assert_eq!(protocol::reply("status", &st0), [""; 0]);
    assert!(st0["settings"].get("agy_chrome").is_none());
    assert!(fs::symlink_metadata(&acct_link).is_err());

    // Turn on via CLI (`lico settings --agy-chrome on`): symlink appears live in existing account home
    let on = run.cli(&["settings", "--agy-chrome", "on"]);
    assert!(on.status.success(), "{on:?}");
    let show_on = run.cli(&["settings"]);
    assert!(show_on.status.success(), "{show_on:?}");
    let shown: Value = serde_json::from_slice(&show_on.stdout).unwrap();
    assert_eq!(shown["settings"]["agy_chrome"], json!(true));
    let st1 = conn.ok(json!({"op": "status"}));
    assert_eq!(protocol::reply("status", &st1), [""; 0]);
    assert_eq!(st1["settings"]["agy_chrome"], json!(true));

    assert!(fs::symlink_metadata(&acct_link).unwrap().file_type().is_symlink());
    assert_eq!(fs::read_to_string(&acct_link).unwrap(), "9222\n/devtools/browser/stage-uuid-1\n");
    assert!(!acct_home.join(".config/google-chrome/Cookies").exists(), "other Chrome profile files must never be exposed");

    // Chrome restarts and rotates UUID -> immediately visible through symlink with zero re-sync
    fs::write(&owner_port, b"9223\n/devtools/browser/stage-uuid-2\n").unwrap();
    assert_eq!(fs::read_to_string(&acct_link).unwrap(), "9223\n/devtools/browser/stage-uuid-2\n");

    // Turn off via CLI (`lico settings --agy-chrome off`): symlink removed, real owner file untouched
    let off = run.cli(&["settings", "--agy-chrome", "off"]);
    assert!(off.status.success(), "{off:?}");
    let st2 = conn.ok(json!({"op": "status"}));
    assert_eq!(protocol::reply("status", &st2), [""; 0]);
    assert!(st2["settings"].get("agy_chrome").is_none());
    assert!(fs::symlink_metadata(&acct_link).is_err(), "symlink must be removed when turned off");
    assert_eq!(fs::read_to_string(&owner_port).unwrap(), "9223\n/devtools/browser/stage-uuid-2\n");
}

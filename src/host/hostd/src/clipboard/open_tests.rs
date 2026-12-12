//! The setting `clipboard_write` (class L0, real files in a private folder): it is judged by the safe open of a file (`safe_open`, whose own cases are
//! with it since M28-P10-S3), so a link, a directory, a pipe or a file another can write is never a setting that is on.

use super::settings::{clipboard_write_enabled, set_clipboard_write, settings_path, status_json, MAX_SETTINGS_BYTES};
use crate::handoff::Scratch;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};

extern "C" {
    fn mkfifo(path: *const std::ffi::c_char, mode: u32) -> i32;
}

fn file_of(dir: &Scratch, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.0.join(name);
    std::fs::write(&path, bytes).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    path
}

// ---- the setting clipboard_write -------------------------------------------------------------------------------------------------

fn setting(dir: &Scratch, bytes: &[u8], mode: u32) -> PathBuf {
    let path = dir.0.join("state").join("settings.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let _ = std::fs::remove_file(&path);
    std::fs::write(&path, bytes).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
    path
}

#[test]
fn the_setting_is_off_unless_the_file_says_the_json_boolean_true_and_only_the_user_can_write_it() {
    let d = Scratch::new("setting");
    // the one place: beside handoff, in the state folder
    assert_eq!(settings_path(&d.0.join("state").join("handoff")), d.0.join("state").join("settings.json"));
    // missing: off
    assert!(!clipboard_write_enabled(&d.0.join("state").join("settings.json")));
    // on
    assert!(clipboard_write_enabled(&setting(&d, br#"{"clipboard_write": true}"#, 0o600)));
    assert!(clipboard_write_enabled(&setting(&d, br#"{"other": 1, "clipboard_write":true}"#, 0o644 & !0o022)));
    // every other value is off
    for bytes in [
        &br#"{"clipboard_write": false}"#[..],
        br#"{"clipboard_write": "true"}"#,
        br#"{"clipboard_write": 1}"#,
        br#"{"clipboard_write": "yes"}"#,
        br#"{"clipboard_write": null}"#,
        br#"{"clipboard_write": [true]}"#,
        br#"{}"#,
        br#"[true]"#,
        br#"true"#,
        br#"{"clipboard_write": true"#, // bad JSON
        br#"{"clipboard_write": true} trailing"#,
        b"",
        b"\xff\xfe",
    ] {
        assert!(!clipboard_write_enabled(&setting(&d, bytes, 0o600)), "{}", String::from_utf8_lossy(bytes));
    }
    // a file that the group or others can write is off, whatever it says
    for mode in [0o620, 0o602, 0o666, 0o660, 0o606] {
        assert!(!clipboard_write_enabled(&setting(&d, br#"{"clipboard_write": true}"#, mode)), "{mode:o}");
    }
    // a file over 4 KiB is off, even if it begins with the right words; 4096 exactly is read
    let mut big = br#"{"clipboard_write": true, "pad": ""#.to_vec();
    big.resize(MAX_SETTINGS_BYTES as usize - 2, b'x');
    big.extend_from_slice(b"\"}");
    assert_eq!(big.len() as u64, MAX_SETTINGS_BYTES);
    assert!(clipboard_write_enabled(&setting(&d, &big, 0o600)));
    big.insert(40, b'x');
    assert!(!clipboard_write_enabled(&setting(&d, &big, 0o600)));
}

#[test]
fn the_setting_file_must_be_a_regular_file_not_a_link_a_directory_or_a_pipe() {
    let d = Scratch::new("setting_kinds");
    let real = setting(&d, br#"{"clipboard_write": true}"#, 0o600);
    assert!(clipboard_write_enabled(&real));
    let link = d.0.join("state").join("link.json");
    symlink(&real, &link).unwrap();
    assert!(!clipboard_write_enabled(&link));
    let dir = d.0.join("state").join("dir.json");
    std::fs::create_dir_all(&dir).unwrap();
    assert!(!clipboard_write_enabled(&dir));
    let fifo = d.0.join("state").join("pipe.json");
    let c = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
    assert_eq!(unsafe { mkfifo(c.as_ptr(), 0o600) }, 0);
    assert!(!clipboard_write_enabled(&fifo));
    // a file of another user that says true is off as well
    assert!(!clipboard_write_enabled(Path::new("/etc/passwd")));
}

#[test]
fn the_setting_is_read_at_each_use_so_switching_it_needs_no_restart() {
    let d = Scratch::new("setting_fresh");
    let path = setting(&d, br#"{"clipboard_write": false}"#, 0o600);
    assert!(!clipboard_write_enabled(&path));
    setting(&d, br#"{"clipboard_write": true}"#, 0o600);
    assert!(clipboard_write_enabled(&path));
    setting(&d, br#"{"clipboard_write": false}"#, 0o600);
    assert!(!clipboard_write_enabled(&path));
}

#[test]
fn set_clipboard_write_writes_atomically_mode_0600_preserves_other_keys_and_refuses_links() {
    use std::os::unix::fs::MetadataExt;
    let d = Scratch::new("set_settings");
    let handoff = d.0.join("state").join("handoff");
    assert_eq!(status_json(&handoff), serde_json::json!({"clipboard_write": false, "agent_panes": true, "notifications": true, "group_by": "account", "font_px": 14}));
    let body = set_clipboard_write(&handoff, true).unwrap();
    assert_eq!(body.get("settings"), Some(&serde_json::json!({"clipboard_write": true, "agent_panes": true, "notifications": true, "group_by": "account", "font_px": 14})));
    let body2 = super::settings::update_settings(&handoff, super::settings::Patch { group_by: Some("workspace"), font_px: Some(18), ..Default::default() }).unwrap();
    assert_eq!(body2.get("settings"), Some(&serde_json::json!({"clipboard_write": true, "agent_panes": true, "notifications": true, "group_by": "workspace", "font_px": 18})));
    assert_eq!(super::settings::update_settings(&handoff, super::settings::Patch { font_px: Some(25), ..Default::default() }), Err("bad_request"));
    let path = settings_path(&handoff);
    assert!(clipboard_write_enabled(&path));
    assert_eq!(std::fs::symlink_metadata(&path).unwrap().mode() & 0o777, 0o600);
    // another key in a valid settings file is preserved across a toggle
    setting(&d, br#"{"notifications": false, "clipboard_write": true}"#, 0o600);
    set_clipboard_write(&handoff, false).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved, serde_json::json!({"notifications": false, "clipboard_write": false}));
    // a symbolic link or a directory at settings.json is refused and not followed
    let target = file_of(&d, "outside.json", br#"{"keep": 1}"#);
    std::fs::remove_file(&path).unwrap();
    symlink(&target, &path).unwrap();
    assert_eq!(set_clipboard_write(&handoff, true), Err("settings_failed"));
    assert_eq!(std::fs::read(&target).unwrap(), br#"{"keep": 1}"#);
}

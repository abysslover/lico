use super::*;
use crate::host_settings::{update_settings, Patch};
use serde_json::json;

#[test]
fn remap_path_matches_exact_and_subpaths_never_sibling_prefixes() {
    assert_eq!(remap_path("/work/old", "/work/old", "/work/new").as_deref(), Some("/work/new"));
    assert_eq!(remap_path("/work/old/", "/work/old", "/work/new/").as_deref(), Some("/work/new"));
    assert_eq!(remap_path("/work/old/sub/dir", "/work/old", "/work/new").as_deref(), Some("/work/new/sub/dir"));
    assert_eq!(remap_path("/work/old_other", "/work/old", "/work/new"), None);
    assert_eq!(remap_path("/work/elsewhere", "/work/old", "/work/new"), None);
}

#[test]
fn migrate_paths_rewrites_local_entries_and_leaves_remote_and_global_untouched() {
    let root = std::env::temp_dir().join(format!("lico-settings-mig-{}", lico_util::random::random_hex(6)));
    let state = root.join("state");
    let handoff = state.join("handoff");
    let old_dir = root.join("old_proj");
    let new_dir = root.join("new_proj");
    std::fs::create_dir_all(&handoff).unwrap();
    std::fs::create_dir_all(&old_dir).unwrap();
    std::fs::create_dir_all(&new_dir).unwrap();
    let old_s = old_dir.to_string_lossy().into_owned();
    let new_s = new_dir.to_string_lossy().into_owned();
    let old_sub = format!("{old_s}/sub");
    let new_sub = format!("{new_s}/sub");

    let hist = vec![
        json!({"cwd": "", "global": true, "page": 0}),
        json!({"cwd": old_s, "global": false, "page": 0}),
        json!({"cwd": new_s, "global": false, "page": 0}),
        json!({"cwd": old_sub, "global": false, "page": 1}),
        json!({"cwd": old_s, "global": false, "page": 0, "ssh_host": "gpu1"}),
    ];
    let bms = vec![
        json!({"cwd": old_s, "global": false, "page": 0, "label": "old"}),
        json!({"cwd": old_s, "global": false, "page": 0, "ssh_host": "gpu1", "label": "remote"}),
    ];
    update_settings(
        &handoff,
        Patch { last_cwd: Some(&old_s), dir_history: Some(&hist), dir_history_idx: Some(4), dir_bookmarks: Some(&bms), ..Default::default() },
    )
    .unwrap();

    assert_eq!(migrate_paths(&handoff, &old_s, &new_s), Ok(true));
    let obj = read_object(&settings_path(&handoff)).unwrap();
    assert_eq!(obj["last_cwd"], json!(new_s));
    let h = obj["dir_history"].as_array().unwrap();
    assert_eq!(h.len(), 4, "adjacent duplicate old->new + new collapsed: {h:?}");
    assert_eq!(h[1]["cwd"], json!(new_s));
    assert_eq!(h[2]["cwd"], json!(new_sub));
    assert_eq!(h[3]["cwd"], json!(old_s), "remote ssh_host entry untouched");
    assert_eq!(obj["dir_history_idx"], json!(3), "index clamped to new length");
    let b = obj["dir_bookmarks"].as_array().unwrap();
    assert_eq!(b[0]["cwd"], json!(new_s));
    assert_eq!(b[1]["cwd"], json!(old_s), "remote bookmark untouched");

    // Second run is a no-op.
    assert_eq!(migrate_paths(&handoff, &old_s, &new_s), Ok(false));
    let _ = std::fs::remove_dir_all(&root);
}

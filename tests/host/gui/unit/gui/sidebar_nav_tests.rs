use super::*;
use serde_json::json;

fn entry(global: bool, cwd: &str, label: &str) -> Option<DirBookmarkEntry> {
    DirBookmarkEntry::from_json(&json!({"cwd": cwd, "global": global, "page": 0, "label": label}))
}

#[test]
fn a_new_bookmark_of_the_home_place_is_labelled_home() {
    let loc = DirHistoryEntry { cwd: String::new(), ssh_host: None, global: true, page: 0 };
    assert_eq!(make_bookmark_label(&loc), "Home");
}

#[test]
fn a_bookmark_kept_under_the_legacy_bots_name_is_read_as_home_and_still_opens_it() {
    let old = entry(true, "", "Bots").expect("a legacy global bookmark is still read");
    assert_eq!((old.label.as_str(), old.global), ("Home", true), "the legacy label is read as Home, the place is the same");
    assert_eq!(old.to_json()["label"], "Home", "the next save writes Home");
}

#[test]
fn only_the_global_place_is_migrated_a_folder_called_bots_and_a_label_the_person_chose_stay() {
    assert_eq!(entry(false, "/srv/Bots", "Bots").expect("a folder").label, "Bots", "a folder called Bots is not the global place");
    assert_eq!(entry(true, "", "Quick chats").expect("kept").label, "Quick chats");
}

/// A host that answers each call with the next reply and keeps what it was asked.
fn host(name: &str, replies: Vec<Value>) -> (String, std::thread::JoinHandle<Vec<Value>>) {
    use std::io::{BufRead, BufReader, Write};
    let dir = std::env::temp_dir().join(format!("lico-nav-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("h.sock");
    let listener = lico_os::unix::net::UnixListener::bind(&path).unwrap();
    let answers = move || {
        let mut asked = Vec::new();
        for reply in replies {
            let (stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            asked.push(serde_json::from_str(&line).unwrap());
            (&stream).write_all(format!("{reply}\n").as_bytes()).unwrap();
        }
        asked
    };
    (path.to_string_lossy().into_owned(), std::thread::spawn(answers))
}

fn at_page(page: usize) -> DirHistoryEntry {
    DirHistoryEntry { cwd: "/work/here".into(), ssh_host: None, global: false, page }
}

#[test]
fn what_changes_while_a_save_is_on_its_way_goes_after_it_and_not_beside_it_so_the_last_place_is_the_one_that_is_kept() {
    let (socket, host) = host("order", vec![json!({"ok": 1})]);
    let mut a = crate::gui::scroll_oracle::app(1.0, false);
    a.socket = socket;
    a.ui.sidebar.nav.history = vec![at_page(0), at_page(1)];
    a.ui.sidebar.nav.saving = true;
    a.save_sidebar_nav_async(false, true, false);
    a.ui.sidebar.nav.index = 1;
    a.save_sidebar_nav_async(false, true, false);
    assert!(a.ui.sidebar.nav.saving && a.ui.sidebar.nav.wants == [false, true, false], "nothing is sent beside the save that runs");
    a.on_sidebar_nav_saved(json!({"ok": 1}));
    assert_eq!(host.join().unwrap(), [json!({"op": "settings.set", "dir_history_idx": 1})], "one save, and it says the last place");
    let nav = &a.ui.sidebar.nav;
    assert_eq!((nav.saving, nav.dirty, nav.wants), (false, false, [false; 3]));
}

#[test]
fn a_save_that_is_refused_is_tried_once_more_and_then_waits_for_the_next_change_or_the_end() {
    let no = json!({"ok": 0, "error": "busy"});
    let (socket, host) = host("refused", vec![no.clone(), no, json!({"ok": 1})]);
    let mut a = crate::gui::scroll_oracle::app(1.0, false);
    a.socket = socket;
    a.ui.sidebar.nav.history = vec![at_page(0), at_page(1)];
    a.save_sidebar_nav_async(true, true, false);
    assert!(a.ui.sidebar.nav.dirty && !a.ui.sidebar.nav.saving, "it is not taken for saved");
    a.save_sidebar_nav_async(false, false, true);
    let asked = host.join().unwrap();
    assert_eq!(asked[0], asked[1]);
    assert!(asked[0].get("dir_bookmarks").is_none() && asked[2].get("dir_history").is_some() && asked[2].get("dir_bookmarks").is_some(), "what was refused goes with the next change: {asked:?}");
    assert!(!a.ui.sidebar.nav.dirty);
}

#[test]
fn startup_nav_restore_never_auto_dials_ssh_when_active_or_restored_session_is_local() {
    use crate::gui::ui::Row;

    let ssh_entry = DirHistoryEntry { cwd: "/work/remote".into(), ssh_host: Some("remote-box".into()), global: false, page: 0 };
    let local_row = || Row {
        session: "s_local".into(),
        provider: "agy".into(),
        cwd: "/work/local".into(),
        ..Default::default()
    };

    // Case 1: active local session already selected -> must request local folder.list, never ssh_host
    let (sock1, h1) = host("no_ssh_active", vec![json!({"ok": 1, "entries": []})]);
    let mut a = crate::gui::scroll_oracle::app(1.0, false);
    a.socket = sock1;
    a.ui.rows = vec![local_row()];
    a.session = "s_local".into();
    a.ui.sidebar.nav.history = vec![ssh_entry.clone()];
    a.ui.sidebar.nav.index = 0;
    let _ = a.sidebar_restore_initial_nav();
    let req1 = h1.join().unwrap();
    assert_eq!(req1[0]["op"], json!("folder.list"));
    assert_eq!(req1[0]["cwd"], json!("/work/local"));
    assert!(req1[0].get("ssh_host").is_none(), "must not auto-dial SSH when active session is local: {req1:?}");
    assert_eq!(a.ui.sidebar.ssh_host, None);

    // Case 2: cold GUI startup with `front_wanted` pointing to a local saved session -> stays local, never dials SSH
    let (sock2, h2) = host("no_ssh_restored", vec![json!({"ok": 1, "entries": []})]);
    let mut b = crate::gui::scroll_oracle::app(1.0, false);
    b.socket = sock2;
    b.session.clear();
    b.ui.saved_view = "session".into();
    b.ui.saved_session = "s_local".into();
    b.ui.saved_cwd = "/work/local".into();
    b.ui.rows = vec![local_row()];
    b.ui.folder_tabs.front_wanted = Some("s_local".into());
    b.ui.sidebar.nav.history = vec![ssh_entry.clone()];
    b.ui.sidebar.nav.index = 0;
    let _ = b.sidebar_restore_initial_nav();
    let req2 = h2.join().unwrap();
    assert_eq!(req2[0]["op"], json!("folder.list"));
    assert_eq!(req2[0]["cwd"], json!("/work/local"));
    assert!(req2[0].get("ssh_host").is_none(), "must not auto-dial SSH when restored session is local: {req2:?}");
    assert!(b.ui.folder_tabs.front_wanted.is_none());
    assert_eq!(b.pending_show.as_ref().map(|(id, _)| id.as_str()), Some("s_local"));

    // Case 3: active session IS on the SSH host -> SSH restore is still allowed
    let (sock3, h3) = host("ssh_active_ok", vec![json!({"ok": 1, "entries": []})]);
    let mut c = crate::gui::scroll_oracle::app(1.0, false);
    c.socket = sock3;
    let mut remote_row = local_row();
    remote_row.ssh_host = "remote-box".into();
    c.ui.rows = vec![remote_row];
    c.session = "s_local".into();
    c.ui.sidebar.nav.history = vec![ssh_entry];
    c.ui.sidebar.nav.index = 0;
    assert!(c.sidebar_restore_initial_nav());
    let req3 = h3.join().unwrap();
    assert_eq!(req3[0]["op"], json!("folder.list"));
    assert_eq!(req3[0]["ssh_host"], json!("remote-box"));
    assert_eq!(req3[0]["cwd"], json!("/work/remote"));
}

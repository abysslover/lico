use super::*;
use serde_json::json;

fn entry(global: bool, cwd: &str, label: &str) -> Option<DirBookmarkEntry> {
    DirBookmarkEntry::from_json(&json!({"cwd": cwd, "global": global, "page": 0, "label": label}))
}

#[test]
fn a_new_bookmark_of_the_bots_place_is_labelled_bots() {
    let loc = DirHistoryEntry { cwd: String::new(), ssh_host: None, global: true, page: 0 };
    assert_eq!(make_bookmark_label(&loc), "Bots");
}

#[test]
fn a_bookmark_kept_under_the_old_name_of_the_bots_place_is_read_as_the_new_name_and_still_opens_it() {
    let old = entry(true, "", "Home").expect("an old bookmark is still read");
    assert_eq!((old.label.as_str(), old.global), ("Bots", true), "the old name is read as Bots, the place is the same");
    assert_eq!(old.to_json()["label"], "Bots", "the next save writes the new name");
}

#[test]
fn only_the_bots_place_is_renamed_a_folder_called_home_and_a_label_the_person_chose_stay() {
    assert_eq!(entry(false, "/srv/Home", "Home").expect("a folder").label, "Home", "a folder that is called Home is not the Bots place");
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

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

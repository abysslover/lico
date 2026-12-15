use super::*;
use std::os::unix::fs::PermissionsExt;

/// A private folder of one test, with the folders of a test host under `host` and the folders of a person beside it.
fn world(name: &str) -> (std::path::PathBuf, std::sync::Arc<Shared>) {
    let root = std::env::temp_dir().join(format!("lico_folder_check_{name}_{}", lico_util::random::random_hex(6)));
    let root = {
        std::fs::create_dir_all(&root).unwrap();
        std::fs::canonicalize(&root).unwrap()
    };
    let shared = crate::test_support::shared(&root.join("host"));
    for own in ["registry", "cred", "work", "handoff"] {
        std::fs::create_dir_all(root.join("host").join(own)).unwrap();
    }
    (root, shared)
}

#[test]
fn a_folder_that_is_not_one_is_refused_with_the_word_for_what_is_wrong() {
    let (root, shared) = world("refused");
    let text = |p: &std::path::Path| p.to_str().unwrap().to_string();
    assert_eq!(check_folder(&shared, "/a\u{7}b"), Err("bad_request"), "a control character");
    assert_eq!(check_folder(&shared, ""), Err("bad_request"), "nothing");
    assert_eq!(check_folder(&shared, "some/folder"), Err("folder_not_absolute"));
    assert_eq!(check_folder(&shared, &text(&root.join("not there"))), Err("folder_missing"));
    std::fs::write(root.join("a file"), b"x").unwrap();
    assert_eq!(check_folder(&shared, &text(&root.join("a file"))), Err("folder_not_directory"));
    let closed = root.join("closed");
    std::fs::create_dir(&closed).unwrap();
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o000)).unwrap();
    let said = check_folder(&shared, &text(&closed));
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(said, Err("folder_unreadable"), "a folder that cannot be listed");
    let inside = root.join("closed").join("inner");
    std::fs::create_dir(&inside).unwrap();
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o000)).unwrap();
    let said = check_folder(&shared, &text(&inside));
    std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(said, Err("folder_unreadable"), "a folder whose path cannot be walked is unreadable, not missing");
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn every_folder_of_the_hosts_own_state_and_what_is_inside_one_is_protected_also_through_a_link() {
    let (root, shared) = world("protected");
    let text = |p: &std::path::Path| p.to_str().unwrap().to_string();
    let host = root.join("host");
    for own in ["registry", "log", "accounts", "cred", "work", "handoff"] {
        assert_eq!(check_folder(&shared, &text(&host.join(own))), Err("folder_protected"), "{own}");
        let inner = host.join(own).join("inner");
        std::fs::create_dir_all(&inner).unwrap();
        assert_eq!(check_folder(&shared, &text(&inner)), Err("folder_protected"), "inside {own}");
        let link = root.join(format!("link to {own}"));
        std::os::unix::fs::symlink(&inner, &link).unwrap();
        assert_eq!(check_folder(&shared, &text(&link)), Err("folder_protected"), "a link into {own}");
        assert!(is_own_state(&shared, &std::fs::canonicalize(&inner).unwrap()) && !is_own_state(&shared, &root), "{own}");
    }
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_folder_of_a_person_is_answered_as_its_canonical_path_and_a_folder_that_holds_the_hosts_state_is_allowed() {
    let (root, shared) = world("allowed");
    let text = |p: &std::path::Path| p.to_str().unwrap().to_string();
    let project = root.join("my project");
    std::fs::create_dir(&project).unwrap();
    assert_eq!(check_folder(&shared, &text(&project)), Ok(text(&project)));
    assert_eq!(check_folder(&shared, &format!("{}/../my project/.", text(&project))), Ok(text(&project)), "dots are resolved");
    let link = root.join("link");
    std::os::unix::fs::symlink(&project, &link).unwrap();
    assert_eq!(check_folder(&shared, &text(&link)), Ok(text(&project)), "a link is answered as what it names");
    assert_eq!(check_folder(&shared, &text(&root.join("host"))), Ok(text(&root.join("host"))), "the folder that holds the host's folders (a home folder) is allowed");
    assert_eq!(check_folder(&shared, &text(&root)), Ok(text(&root)));
    let beside = root.join("host").join("registry beside");
    std::fs::create_dir(&beside).unwrap();
    assert_eq!(check_folder(&shared, &text(&beside)), Ok(text(&beside)), "a name that only begins like a folder of the host is another folder");
    std::fs::remove_dir_all(&root).unwrap();
}

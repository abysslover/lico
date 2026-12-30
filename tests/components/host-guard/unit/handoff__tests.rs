use super::*;
use lico_os::unix::fs::PermissionsExt;

const DAY: u64 = 86_400;
const NOW: u64 = 100 * DAY;
const A: &str = "s0123456789abcdef";
const B: &str = "sfedcba9876543210";

fn entry(age: u64, size: u64) -> Entry {
    Entry { path: PathBuf::new(), modified: NOW - age, size }
}

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn a_file_goes_when_it_is_older_than_thirty_days_and_not_a_second_before() {
    let entries = [entry(KEEP_SECS, 1), entry(KEEP_SECS + 1, 1), entry(0, 1), entry(29 * DAY, 1), entry(31 * DAY, 1)];
    let mut gone = doomed(&entries, NOW);
    gone.sort();
    assert_eq!(gone, [1, 4]);
    assert_eq!(doomed(&[], NOW), Vec::<usize>::new());
    assert_eq!(doomed(&[Entry { path: PathBuf::new(), modified: NOW + 5, size: 1 }], NOW), Vec::<usize>::new(), "a clock that went back removes nothing");
}

#[test]
fn over_the_size_limit_the_oldest_go_first_until_the_rest_fits() {
    let mib = 1 << 20;
    let entries = [entry(3 * DAY, 100 * mib), entry(1 * DAY, 100 * mib), entry(5 * DAY, 100 * mib), entry(2 * DAY, 100 * mib)];
    assert_eq!(doomed(&entries, NOW), [2, 0], "400 MiB: the two oldest go, 200 MiB stay");
    let exact = [entry(1, 128 * mib), entry(2, 128 * mib)];
    assert_eq!(doomed(&exact, NOW), Vec::<usize>::new(), "exactly 256 MiB fits");
    let over = [entry(1, 128 * mib), entry(2, 128 * mib + 1)];
    assert_eq!(doomed(&over, NOW), [1]);
    let one = [entry(1, 300 * mib)];
    assert_eq!(doomed(&one, NOW), [0], "a file that alone is over the limit goes too");
    let mixed = [entry(40 * DAY, 200 * mib), entry(2 * DAY, 200 * mib), entry(1 * DAY, 100 * mib)];
    assert_eq!(doomed(&mixed, NOW), [0, 1], "the old file goes for its age and is not counted in the total: 300 MiB are left, so the older of those goes too");
}

#[test]
fn a_stored_file_is_private_whole_and_never_replaces_another() {
    let scratch = Scratch::new("store");
    let root = scratch.0.join("handoff"); // not made yet: the first folder asserted on is the one `store` makes
    let first = store(&root, A, "20261027", "101500", "s111111", "message", b"one").unwrap();
    let second = store(&root, A, "20261027", "101500", "s111111", "message", b"two").unwrap();
    let third = store(&root, A, "20261027", "101500", "s111111", "message", b"three").unwrap();
    assert_eq!(first, root.join(A).join("20261027").join("101500_s111111_message.md"));
    assert_eq!(second.file_name().unwrap(), "101500_s111111_message-2.md");
    assert_eq!(third.file_name().unwrap(), "101500_s111111_message-3.md");
    assert_eq!([&first, &second, &third].map(|p| std::fs::read(p).unwrap()), [b"one".to_vec(), b"two".to_vec(), b"three".to_vec()]);
    assert_eq!([mode(&root), mode(&root.join(A)), mode(&root.join(A).join("20261027")), mode(&first)], [0o700, 0o700, 0o700, 0o600]);
    let left: Vec<String> = std::fs::read_dir(first.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    assert_eq!(left.len(), 3, "no temporary file stays: {left:?}");
    assert!(!root.join(B).exists(), "another receiver's folder is not made");
}

#[test]
fn nothing_is_stored_for_a_name_the_host_did_not_make_or_through_a_link() {
    let root = Scratch::new("refuse");
    for receiver in ["", "..", "s1", "../s0123456789abcde", "s0123456789abcdeg"] {
        assert!(store(&root.0, receiver, "20261027", "101500", "person", "message", b"x").is_err(), "{receiver:?}");
    }
    for (date, time, sender, kind) in [("../x", "1", "p", "m"), ("1", "a/b", "p", "m"), ("1", "1", "", "m"), ("1", "1", "p", "m.md"), ("", "1", "p", "m")] {
        assert!(store(&root.0, A, date, time, sender, kind, b"x").is_err(), "{date:?} {time:?} {sender:?} {kind:?}");
    }
    let elsewhere = Scratch::new("elsewhere");
    lico_os::unix::fs::symlink(&elsewhere.0, root.0.join(A)).unwrap();
    assert!(store(&root.0, A, "20261027", "101500", "person", "message", b"x").is_err(), "an inbox that is a link");
    assert!(std::fs::read_dir(&elsewhere.0).unwrap().next().is_none(), "nothing was written through it");
    remove_inbox(&root.0, A);
    assert!(std::fs::symlink_metadata(root.0.join(A)).is_ok(), "a link is not removed as a folder, and its target is not touched");
}

#[test]
fn what_comes_from_a_project_is_kept_there_and_noted_for_the_receiver_and_the_rest_as_before() {
    let scratch = Scratch::new("put");
    let (root, work) = (scratch.0.join("handoff"), scratch.0.join("work"));
    std::fs::create_dir(&work).unwrap();
    let put_from = |project: Option<&Path>| put(&root, &Origin { project, title: "a_to_b" }, A, "20261228", "101500", "s111111", "message", b"text").unwrap();
    let kept = put_from(Some(&work));
    assert_eq!(kept, work.join(".lico/doc/handoffs/202612/20261228/00001_a_to_b/message.md"));
    assert_eq!(project_file::given(&root.join(A)), [kept.to_str().unwrap()]);
    assert!(folders_in(&root.join(A)).is_empty() && !root.join(B).exists(), "no copy in the state folder");
    for none in [None, Some(scratch.0.join("gone").as_path())] {
        assert!(put_from(none).starts_with(root.join(A).join("20261228")), "{none:?}");
    }
    std::fs::write(scratch.0.join("file"), "").unwrap();
    assert!(put_from(Some(&scratch.0.join("file"))).starts_with(&root), "a project that takes no file");
    assert_eq!(project_file::given(&root.join(A)).len(), 1, "a file in the receiver's own folder needs no note");
    sweep(&root, u64::MAX / 2);
    remove_inbox(&root, A);
    assert!(kept.exists() && !root.join(A).exists(), "neither the age nor the end of the session takes a file out of a project");
}

#[test]
fn a_file_that_cannot_be_noted_for_the_receiver_is_not_left_in_the_project() {
    let scratch = Scratch::new("put-note");
    let (root, work) = (scratch.0.join("handoff"), scratch.0.join("work"));
    std::fs::create_dir(&work).unwrap();
    std::fs::create_dir_all(root.join(A).join("given").join("in the way")).unwrap(); // a folder in the place of the list
    let path = put(&root, &Origin { project: Some(&work), title: "t" }, A, "20261228", "101500", "s111111", "message", b"text").unwrap();
    assert!(path.starts_with(&root), "{path:?}");
    assert_eq!(std::fs::read_dir(work.join(".lico/doc/handoffs/202612/20261228")).unwrap().count(), 0);
}

#[test]
fn deleting_a_session_removes_its_inbox_and_no_other() {
    let root = Scratch::new("remove");
    let kept = store(&root.0, B, "20261027", "101500", "person", "message", b"keep").unwrap();
    store(&root.0, A, "20261027", "101500", "person", "message", b"drop").unwrap();
    remove_inbox(&root.0, "../" );
    remove_inbox(&root.0, A);
    assert!(!root.0.join(A).exists() && kept.exists());
    assert_eq!(inbox(&root.0, A).unwrap(), root.0.join(A), "it comes back when it is needed again");
}

#[test]
fn a_sweep_removes_the_old_files_and_the_date_folders_it_empties() {
    let root = Scratch::new("sweep");
    let old = store(&root.0, A, "20260101", "101500", "person", "message", b"old").unwrap();
    let fresh = store(&root.0, A, "20261027", "101500", "person", "message", b"fresh").unwrap();
    let other = store(&root.0, B, "20260101", "101500", "person", "message", b"other").unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    for path in [&old, &other] {
        let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(now - 31 * DAY)).unwrap();
    }
    sweep(&root.0, now);
    assert!(!old.exists() && !other.exists() && fresh.exists());
    assert!(!old.parent().unwrap().exists() && !other.parent().unwrap().exists(), "the empty date folders go");
    assert!(root.0.join(A).is_dir() && root.0.join(B).is_dir(), "an inbox stays: the session still has it");
    sweep(&root.0, now);
    sweep(&root.0.join("nothing here"), now);
    assert!(fresh.exists());
}

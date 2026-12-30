//! The copy to another computer, with a stand-in for `ssh` that runs the command here, in a temporary folder of its own.

use super::*;
use crate::ssh_remote::tests::test_shared;
use lico_os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

struct Far {
    dir: PathBuf,
    shared: Arc<Shared>,
}

impl Far {
    /// `first`: what the other computer does before it runs the command.
    fn new(first: &str) -> Far {
        let dir = std::env::temp_dir().join(format!("lico_ssh_put_{}", lico_util::random::random_hex(6)));
        std::fs::create_dir_all(dir.join("tmp")).unwrap();
        std::fs::create_dir(dir.join("home")).unwrap();
        let ssh = dir.join("ssh.sh");
        lico_testkit::stand_in(&ssh, &format!("#!/bin/sh\nfor last; do :; done\nexport TMPDIR={} HOME={}\nunset XDG_STATE_HOME\n{first}\nexec sh -c \"$last\"\n", dir.join("tmp").display(), dir.join("home").display()));
        let shared = test_shared(&dir.join("state"), ssh);
        Far { dir, shared }
    }

    fn file(&self, n: usize, name: &str, bytes: &[u8]) -> Outgoing {
        let path = self.dir.join(format!("here{n}"));
        std::fs::write(&path, bytes).unwrap();
        Outgoing { name: name.into(), file: File::open(path).unwrap(), size: bytes.len() as u64 }
    }

    fn folders(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.dir.join("tmp")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }
}

impl Drop for Far {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn every_file_arrives_whole_under_its_own_name_in_one_folder_that_only_its_owner_can_open() {
    let far = Far::new("");
    let big: Vec<u8> = (0..3_000_000u32).map(|n| (n * 7 + n / 251) as u8).collect();
    let names = ["photo.png", "my file's $(id) \u{ac00}.txt", "photo.png", "empty"];
    let paths = put_files(&far.shared, "far", vec![far.file(0, names[0], &big), far.file(1, names[1], b"words"), far.file(2, names[2], b"another"), far.file(3, names[3], b"")]).unwrap();
    let read = |p: &String| std::fs::read(p).unwrap();
    assert!(read(&paths[0]) == big && read(&paths[1]) == b"words" && read(&paths[2]) == b"another" && read(&paths[3]).is_empty());
    let last: Vec<&str> = paths.iter().map(|p| p.rsplit('/').next().unwrap()).collect();
    assert_eq!(last, [names[0], names[1], "2-photo.png", names[3]]);
    let folder = Path::new(&paths[0]).parent().unwrap();
    assert!(paths.iter().all(|p| Path::new(p).parent() == Some(folder)) && folder.starts_with(far.dir.join("tmp")));
    let mode = |p: &Path| std::fs::metadata(p).unwrap().mode() & 0o777;
    assert_eq!((mode(folder), mode(Path::new(&paths[0]))), (0o700, 0o600));
    assert_eq!(far.folders().len(), 1);
}

#[test]
fn a_copy_that_stops_half_way_gives_no_path_and_leaves_no_folder() {
    let far = Far::new("");
    let mut short = far.file(0, "short", b"0123456789");
    short.size = 5000; // the file got shorter after it was opened
    assert_eq!(put_files(&far.shared, "far", vec![far.file(1, "first", b"fine"), short]).unwrap_err(), "remote_failed");
    assert!(far.folders().is_empty(), "{:?}", far.folders());
    let slow = Far::new("case \"$last\" in *put*) sleep 20 ;; esac");
    let began = std::time::Instant::now();
    assert_eq!(put_files_within(&slow.shared, "far", vec![slow.file(0, "a", b"x")], 1).unwrap_err(), "remote_timeout");
    let silent = Far::new("sleep 20");
    assert_eq!(put_files_within(&silent.shared, "far", vec![silent.file(0, "a", b"x")], 1).unwrap_err(), "ssh_unreachable", "it did not even say whether it has the program");
    assert!(began.elapsed().as_secs() < 10);
    let off = Far::new("exit 255");
    assert_eq!(put_files(&off.shared, "far", vec![off.file(0, "a", &vec![1; 500_000])]).unwrap_err(), "ssh_unreachable");
    let bare = Far::new("PATH=/nowhere; exec /bin/sh -c \"$last\"");
    assert_eq!(put_files(&bare.shared, "far", vec![bare.file(0, "a", b"x")]).unwrap_err(), "remote_failed", "not even a shell is found there");
}

#[test]
fn names_that_leave_the_folder_too_many_files_and_too_many_bytes_are_refused_before_anything_is_asked() {
    let far = Far::new("touch \"$TMPDIR/asked\"");
    for name in ["", ".", "..", "../x", "a/b", "a\nb"] {
        assert_eq!(put_files(&far.shared, "far", vec![far.file(0, name, b"x")]).unwrap_err(), "bad_request", "{name:?}");
    }
    assert_eq!(put_files(&far.shared, "far", Vec::new()).unwrap_err(), "bad_request");
    assert_eq!(put_files(&far.shared, "far", (0..33).map(|n| far.file(n, &format!("f{n}"), b"x")).collect()).unwrap_err(), "bad_request");
    let half = |n: usize| Outgoing { size: PUT_MAX_BYTES / 2 + 1, ..far.file(n, &format!("f{n}"), b"x") };
    assert_eq!(put_files(&far.shared, "far", vec![half(0), half(1)]).unwrap_err(), "too_large");
    assert!(far.folders().is_empty());
}

#[test]
fn the_next_copy_takes_away_old_copies_and_nothing_else() {
    let far = Far::new("");
    let tmp = far.dir.join("tmp");
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(8 * 86400);
    for name in ["lico-files-old", "lico-files-new", "other-old", "kept"] {
        std::fs::create_dir(tmp.join(name)).unwrap();
        std::fs::write(tmp.join(name).join("inside"), b"x").unwrap();
    }
    lico_os::unix::fs::symlink(tmp.join("kept"), tmp.join("lico-files-link")).unwrap();
    for name in ["lico-files-old", "other-old", "kept"] {
        File::open(tmp.join(name)).unwrap().set_modified(old).unwrap();
    }
    put_files(&far.shared, "far", vec![far.file(0, "a", b"x")]).unwrap();
    let left = far.folders();
    assert!(!left.contains(&"lico-files-old".to_string()), "{left:?}");
    assert!(["lico-files-new", "other-old", "kept", "lico-files-link"].iter().all(|n| left.contains(&n.to_string())) && left.len() == 5, "{left:?}");
    assert!(tmp.join("kept/inside").exists(), "a link is not followed");
}

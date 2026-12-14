use super::*;
use std::os::unix::fs::PermissionsExt;

struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Self {
        let p = std::env::temp_dir().join(format!("lico_cf_{tag}_{}", lico_util::random::random_hex(6)));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn mark_stale(path: &Path) {
    let epoch = [[1i64, 0i64], [1i64, 0i64]];
    let c = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
    extern "C" {
        fn utimensat(dirfd: i32, pathname: *const std::ffi::c_char, times: *const [i64; 2], flags: i32) -> i32;
    }
    assert_eq!(unsafe { utimensat(-100, c.as_ptr(), epoch.as_ptr(), 0) }, 0);
}

#[test]
fn captures_dir_sits_beside_handoff_and_prepare_creates_empty_0700_dir() {
    let root = Dir::new("prep");
    let handoff = root.0.join("handoff");
    let dir = captures_dir(&handoff);
    assert_eq!(dir, root.0.join("captures"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("leftover.png"), b"old").unwrap();
    prepare(&handoff).unwrap();
    let mode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
}

#[test]
fn files_sweeps_stale_refuses_at_max_and_drop_cleans_only_its_own_stem() {
    let root = Dir::new("files");
    let dir = root.0.join("captures");
    std::fs::create_dir_all(&dir).unwrap();

    for i in 0..MAX_FILES {
        std::fs::write(dir.join(format!("fresh_{i}.png")), b"x").unwrap();
    }
    let err = Files::new(dir.clone()).err().expect("MAX_FILES fresh entries must refuse");
    assert_eq!(err, busy());

    std::fs::remove_file(dir.join("fresh_0.png")).unwrap();
    let stale = dir.join("stale.png");
    std::fs::write(&stale, b"x").unwrap();
    mark_stale(&stale);

    let files = Files::new(dir.clone()).expect("stale leftover is swept");
    assert!(!stale.exists());
    let full_path = files.full.clone();
    assert_eq!(files.full_arg(), full_path.to_string_lossy());
    std::fs::write(&full_path, b"full").unwrap();
    let agent = dir.join(format!("{}.agent.png", files.stem));
    std::fs::write(&agent, b"agent").unwrap();
    let tmp = dir.join(format!("{}.tmp", files.stem));
    std::fs::write(&tmp, b"tmp").unwrap();

    drop(files);
    assert!(!full_path.exists());
    assert!(!agent.exists());
    assert!(!tmp.exists());
    assert!(dir.join("fresh_1.png").exists(), "unrelated files stay");
    assert!(dir.join("fresh_2.png").exists());
    assert!(dir.join("fresh_3.png").exists());
}

#[test]
fn try_lock_allows_one_at_a_time_and_releases_on_drop() {
    let _serial = test_lock();
    let first = try_lock().expect("first acquires lock");
    assert!(try_lock().is_none(), "second fails while held");
    drop(first);
    assert!(try_lock().is_some(), "next acquires after drop");
}

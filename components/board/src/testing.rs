//! A folder of its own for a test that works on a board (M28-P03; it was `db_tests::scratch` in the host).

use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A temporary folder removed when dropped, restoring owner write/search bits first so read-only test fixtures never leak.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Deref for Scratch {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for Scratch {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        make_tree_writable(&self.0);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn make_tree_writable(root: &Path) {
    use lico_os::unix::fs::PermissionsExt;
    let Ok(meta) = std::fs::symlink_metadata(root) else { return };
    if meta.file_type().is_symlink() {
        return;
    }
    if meta.is_dir() {
        let mode = meta.permissions().mode();
        if mode & 0o700 != 0o700 {
            let _ = std::fs::set_permissions(root, std::fs::Permissions::from_mode(mode | 0o700));
        }
        if let Ok(entries) = std::fs::read_dir(root) {
            for entry in entries.flatten() {
                make_tree_writable(&entry.path());
            }
        }
    } else {
        let mode = meta.permissions().mode();
        if mode & 0o600 != 0o600 {
            let _ = std::fs::set_permissions(root, std::fs::Permissions::from_mode(mode | 0o600));
        }
    }
}

pub fn scratch() -> Scratch {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("lico-board-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    make_tree_writable(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

/// An open `Board` that owns the temporary folder holding its database file.
pub struct TestBoard {
    pub board: crate::Board,
    _dir: Scratch,
}

impl Deref for TestBoard {
    type Target = crate::Board;
    fn deref(&self) -> &crate::Board {
        &self.board
    }
}

impl DerefMut for TestBoard {
    fn deref_mut(&mut self) -> &mut crate::Board {
        &mut self.board
    }
}

pub fn test_board() -> TestBoard {
    let dir = scratch();
    let board = crate::Board::open(&dir.join("board.sqlite")).unwrap();
    TestBoard { board, _dir: dir }
}

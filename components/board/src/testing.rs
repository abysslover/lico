//! A folder of its own for a test that works on a board (M28-P03; it was `db_tests::scratch` in the host).

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

pub fn scratch() -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("lico-board-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

//! Public contract of `lico-gui-files`: directory operations, archive vetting and execution, and sidebar tab labels/palettes.

use lico_gui_files::archive::{
    compress_within, extract_within, free_name, kind_of, member_problem, stem_of, tar_listing,
    zip_listing, Format, Member, MAX_MEMBERS, MAX_TOTAL, RUN_LIMIT,
};
use lico_gui_files::dirops::{
    describe, human_bytes, make_dir, name_problem, protected, remove, rename, COUNT_LIMIT,
    MAX_NAME_BYTES,
};
use lico_gui_files::sidebar_tabs::{palette, TAB_LABELS};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "lico-gui-files-contract-{tag}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl std::ops::Deref for Scratch {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn dirops_contract_validates_names_and_operates_without_clobbering() {
    assert_eq!(MAX_NAME_BYTES, 255);
    assert_eq!(COUNT_LIMIT, 5_000);
    assert!(name_problem("\u{200b}").is_some_and(|w| w.contains("shows nothing")));
    assert_eq!(name_problem("  valid-name "), None);

    let root = Scratch::new("dirops");
    let made = make_dir(&root, "  alpha ").unwrap();
    assert_eq!(made, root.join("alpha"));
    std::fs::write(made.join("note.txt"), "hello").unwrap();
    assert_eq!(describe(&made).unwrap(), "a folder with 1 item");
    assert_eq!(human_bytes(2048), "2.0 KiB");

    let renamed = rename(&root, "alpha", "beta").unwrap();
    assert_eq!(renamed, root.join("beta"));
    assert!(renamed.join("note.txt").is_file());

    let home = root.join("home/user");
    std::fs::create_dir_all(&home).unwrap();
    assert!(protected(&home, Some(&home)));
    assert!(!protected(&home.join("sub"), Some(&home)));

    remove(&renamed).unwrap();
    assert!(!renamed.exists());
}

#[test]
fn archive_contract_vets_listings_and_roundtrips_without_overwriting() {
    assert_eq!(MAX_MEMBERS, 100_000);
    assert_eq!(MAX_TOTAL, 8 << 30);
    assert_eq!(kind_of("backup.TAR.GZ"), Some((Format::Tar, 7)));
    assert_eq!(stem_of("backup.TAR.GZ"), Some("backup"));

    let bad = Member { kind: '-', size: 1, name: "../escape".into() };
    assert!(member_problem(&[bad]).is_some_and(|w| w.contains("goes up")));
    assert!(zip_listing("Archive:  a.zip\nEmpty zip file.\n").unwrap().is_empty());
    assert!(tar_listing("").unwrap().is_empty());

    let root = Scratch::new("archive");
    let src = root.join("work");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(src.join("a.txt"), "one").unwrap();

    assert_eq!(free_name(&root, "work", ".zip").as_deref(), Some("work.zip"));
    let zip_name = compress_within(&root, "work", RUN_LIMIT).unwrap();
    assert_eq!(zip_name, "work.zip");
    assert_eq!(free_name(&root, "work", ".zip").as_deref(), Some("work 2.zip"));

    let out = extract_within(&root.join(&zip_name), RUN_LIMIT).unwrap();
    assert_eq!(out, root.join("work 2"));
    assert_eq!(std::fs::read_to_string(out.join("work/a.txt")).unwrap(), "one");
}

#[test]
fn sidebar_tabs_contract_exposes_three_labels_and_distinct_palettes() {
    assert_eq!(TAB_LABELS, ["Directories", "Chats", "Bots"]);
    let bars: Vec<u32> = (0..3).map(|i| palette(i, true).bar).collect();
    assert!(bars[0] != bars[1] && bars[1] != bars[2] && bars[0] != bars[2]);
    for i in 0..3 {
        assert_ne!(palette(i, true).fill, palette(i, false).fill);
    }
}

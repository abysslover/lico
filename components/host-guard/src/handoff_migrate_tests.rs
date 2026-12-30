use super::*;
use crate::handoff::{mode_of, Scratch};

const S1: &str = "s0123456789abcdef";
const S2: &str = "sfedcba9876543210";

#[test]
fn copy_handoffs_preserves_perms_gitignore_handles_collisions_and_is_idempotent() {
    let scratch = Scratch::new("handoff-mig");
    let (old, new, inboxes) = (scratch.0.join("old"), scratch.0.join("new"), scratch.0.join("handoff"));
    std::fs::create_dir_all(&old).unwrap();
    std::fs::create_dir_all(&new).unwrap();

    let f1 = project_file::keep(&old, "20261230", "alpha", "record", b"first body").unwrap();
    let f2 = project_file::keep(&old, "20261230", "beta", "message", b"second body").unwrap();
    // Pre-existing conflicting 00001_alpha/record.md in `new` with different content.
    let existing = project_file::keep(&new, "20261230", "alpha", "record", b"different body").unwrap();
    assert_eq!(existing.file_name().unwrap(), "record.md");

    let in1 = crate::handoff::inbox(&inboxes, S1).unwrap();
    let in2 = crate::handoff::inbox(&inboxes, S2).unwrap();
    project_file::give(&in1, &f1).unwrap();
    project_file::give(&in1, &f2).unwrap();
    project_file::give(&in2, &f1).unwrap();

    assert_eq!(count_handoffs(&old), 2);
    assert_eq!(count_given_entries(&inboxes, &old), (2, 3));

    let rep = copy_handoffs(&old, &new).unwrap();
    assert_eq!((rep.copied, rep.skipped, rep.renamed), (2, 0, 1));
    assert!(f1.exists() && f2.exists(), "source handoffs are never removed");
    let dst_root = new.join(".lico/doc/handoffs");
    assert_eq!(mode_of(&dst_root), 0o700);
    assert_eq!(mode_of(&dst_root.join(".gitignore")), 0o600);
    assert!(std::fs::read_to_string(dst_root.join(".gitignore")).unwrap().contains("Git leaves out"));
    let mapped1 = &rep.map[&f1];
    let mapped2 = &rep.map[&f2];
    assert_ne!(mapped1, &existing, "collision allocates a new numbered directory");
    assert_eq!(std::fs::read(mapped1).unwrap(), b"first body");
    assert_eq!(std::fs::read(mapped2).unwrap(), b"second body");
    assert_eq!(std::fs::read(&existing).unwrap(), b"different body");
    assert_eq!(mode_of(mapped1), 0o600);
    assert_eq!(mode_of(mapped1.parent().unwrap()), 0o700);

    let (upd_inboxes, rewritten) = rewrite_inboxes(&inboxes, &old, &new, &rep.map).unwrap();
    assert_eq!((upd_inboxes, rewritten), (2, 3));
    assert_eq!(project_file::given(&in1), vec![mapped1.to_str().unwrap(), mapped2.to_str().unwrap()]);
    assert_eq!(project_file::given(&in2), vec![mapped1.to_str().unwrap()]);

    // Re-running after collision-rename skips both f1 (matched in its renamed 00002_ dir) and f2 cleanly with zero new copies or renames.
    let rep2 = copy_handoffs(&old, &new).unwrap();
    assert_eq!((rep2.copied, rep2.skipped, rep2.renamed), (0, 2, 0), "both f1 (renamed) and f2 match byte-for-byte and are skipped");
    assert!(!new.join(".lico/doc/handoffs/202612/20261230/00003_alpha").exists());
    let (upd2, rew2) = rewrite_inboxes(&inboxes, &old, &new, &rep2.map).unwrap();
    assert_eq!((upd2, rew2), (0, 0));
}

#[test]
fn rewrite_inboxes_handles_already_moved_old_folder_when_files_exist_at_new() {
    let scratch = Scratch::new("handoff-moved");
    let (old, new, inboxes) = (scratch.0.join("old"), scratch.0.join("new"), scratch.0.join("handoff"));
    std::fs::create_dir_all(&old).unwrap();
    let f1 = project_file::keep(&old, "20261230", "gamma", "record", b"moved body").unwrap();
    let in1 = crate::handoff::inbox(&inboxes, S1).unwrap();
    project_file::give(&in1, &f1).unwrap();
    // Simulate user running `mv old new` BEFORE `project.migrate`.
    std::fs::rename(&old, &new).unwrap();
    assert!(!old.exists());

    let rep = copy_handoffs(&old, &new).unwrap();
    assert_eq!((rep.copied, rep.skipped), (0, 0));
    let (inb, rew) = rewrite_inboxes(&inboxes, &old, &new, &rep.map).unwrap();
    assert_eq!((inb, rew), (1, 1));
    let expected = new.join(".lico/doc/handoffs/202612/20261230/00001_gamma/record.md");
    assert_eq!(project_file::given(&in1), vec![expected.to_str().unwrap()]);
}

#[test]
fn copy_handoffs_ignores_symlinks_and_empty_source() {
    let scratch = Scratch::new("handoff-sym");
    let (old, new, outside) = (scratch.0.join("old"), scratch.0.join("new"), scratch.0.join("outside"));
    std::fs::create_dir_all(&old).unwrap();
    std::fs::create_dir_all(&new).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    let secret = outside.join("secret.md");
    std::fs::write(&secret, b"do not copy").unwrap();
    let item = old.join(".lico/doc/handoffs/202612/20261230/00001_s");
    std::fs::create_dir_all(&item).unwrap();
    lico_os::unix::fs::symlink(&secret, item.join("record.md")).unwrap();

    let rep = copy_handoffs(&old, &new).unwrap();
    assert_eq!((rep.copied, rep.skipped), (0, 0));
    assert!(!new.join(".lico").exists(), "nothing created when no valid regular files exist");
}

#[test]
fn copy_images_copies_verbatim_skips_thumbs_remote_symlinks_and_is_idempotent() {
    let scratch = Scratch::new("images-mig");
    let (old, new, outside) = (scratch.0.join("old"), scratch.0.join("new"), scratch.0.join("outside"));
    std::fs::create_dir_all(&old).unwrap();
    std::fs::create_dir_all(&new).unwrap();
    std::fs::create_dir_all(&outside).unwrap();

    let src_imgs = old.join(".lico/images");
    crate::project_images::ensure_images_dir(&src_imgs).unwrap();
    crate::project_images::ensure_thumbs_dir(&src_imgs).unwrap();
    let remote = src_imgs.join(".remote");
    std::fs::create_dir_all(&remote).unwrap();

    let png = b"\x89PNG\r\n\x1a\nfake-png-payload";
    let jpg = b"\xff\xd8\xff\xe0fake-jpg-payload";
    std::fs::write(src_imgs.join("image_00000001.png"), png).unwrap();
    std::fs::write(src_imgs.join("image_00000002.jpg"), jpg).unwrap();
    std::fs::write(src_imgs.join(".thumbs/image_00000001.png"), b"thumb").unwrap();
    std::fs::write(remote.join("image_00000001.path"), b"/remote/x.png").unwrap();
    let secret = outside.join("secret.png");
    std::fs::write(&secret, b"secret").unwrap();
    lico_os::unix::fs::symlink(&secret, src_imgs.join("image_00000003.png")).unwrap();

    assert_eq!(copy_images(&old, &new).unwrap(), 2);
    let dst_imgs = new.join(".lico/images");
    assert_eq!(mode_of(&dst_imgs), 0o700);
    assert_eq!(mode_of(&dst_imgs.join(".gitignore")), 0o600);
    assert_eq!(mode_of(&dst_imgs.join("image_00000001.png")), 0o600);
    assert_eq!(std::fs::read(dst_imgs.join("image_00000001.png")).unwrap(), png);
    assert_eq!(std::fs::read(dst_imgs.join("image_00000002.jpg")).unwrap(), jpg);
    assert!(!dst_imgs.join("image_00000003.png").exists(), "symlink skipped");
    assert!(!dst_imgs.join(".thumbs").exists(), ".thumbs skipped");
    assert!(!dst_imgs.join(".remote").exists(), ".remote skipped");

    // Re-running is idempotent (0 new copies).
    assert_eq!(copy_images(&old, &new).unwrap(), 0);
}

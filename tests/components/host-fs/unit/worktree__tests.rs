use super::*;

fn init_repo(dir: &Path) -> String {
    std::fs::create_dir_all(dir).unwrap();
    let s = dir.to_str().unwrap();
    assert!(run_git(&["-C", s, "init", "-b", "main"]).unwrap().0);
    assert!(run_git(&["-C", s, "config", "user.email", "test@example.invalid"]).unwrap().0);
    assert!(run_git(&["-C", s, "config", "user.name", "Test"]).unwrap().0);
    std::fs::write(dir.join("README.md"), "root\n").unwrap();
    assert!(run_git(&["-C", s, "add", "README.md"]).unwrap().0);
    assert!(run_git(&["-C", s, "commit", "-m", "initial"]).unwrap().0);
    lico_os::real_path(dir).unwrap().to_str().unwrap().to_string()
}

#[test]
fn branch_validation_accepts_normal_names_and_rejects_options_hidden_chars_and_bad_refs() {
    assert_eq!(check_branch("feat/login-fix").unwrap(), "feat/login-fix");
    assert_eq!(check_branch("  fix_123  ").unwrap(), "fix_123");
    for bad in ["", "   ", "-f", "--orphan", ".hidden", "a..b", "bad space", "bad~1", "bad:ref", "end.lock", "end/", "a\u{200b}b", &"x".repeat(81)] {
        assert!(check_branch(bad).is_err(), "accepted bad branch: {bad:?}");
    }
}

#[test]
fn create_dirty_check_and_remove_keep_the_branch_and_never_touch_the_parent_repo() {
    let base = std::env::temp_dir().join(format!("lico_wt_test_{}", lico_util::random::random_hex(6)));
    let repo = init_repo(&base.join("repo"));
    std::fs::write(Path::new(&repo).join("parent_untracked.txt"), "keep me\n").unwrap();
    let ws = base.join("workspaces");
    let id = "s0123456789abcdef";
    let wt = create_in(&ws, &repo, id, "feat/wt-one").expect("create worktree");
    assert!(wt.join("README.md").is_file() && exists_in(&ws, id));
    assert_eq!(check_in_err(create_in(&ws, &repo, "s89abcdef01234567", "feat/wt-one")), "branch_exists");

    // Clean worktree: allowed without force_dirty, default policy ("keep") does not remove.
    assert_eq!(check_before_remove_in(&ws, id, true, None, false), Ok(false));
    assert_eq!(check_before_remove_in(&ws, id, true, Some("keep"), false), Ok(false));
    assert_eq!(check_before_remove_in(&ws, id, true, Some("remove"), false), Ok(true));

    // Dirty worktree (untracked file): refused without force_dirty, allowed with force_dirty.
    std::fs::write(wt.join("draft.txt"), "uncommitted\n").unwrap();
    assert!(is_dirty(&wt));
    assert_eq!(check_before_remove_in(&ws, id, true, Some("remove"), false), Err("worktree_dirty"));
    assert_eq!(check_before_remove_in(&ws, id, true, Some("remove"), true), Ok(true));

    remove_checked_in(&ws, Some(&repo), id);
    assert!(!exists_in(&ws, id) && !wt.exists());
    // Branch is kept, parent repo working tree (including its own untracked file) is untouched (SF-07).
    assert!(run_git(&["-C", &repo, "show-ref", "--verify", "--quiet", "refs/heads/feat/wt-one"]).unwrap().0);
    assert_eq!(std::fs::read_to_string(Path::new(&repo).join("parent_untracked.txt")).unwrap(), "keep me\n");
    let _ = std::fs::remove_dir_all(&base);
}

fn check_in_err(r: Result<PathBuf, &'static str>) -> &'static str {
    r.expect_err("expected error")
}

use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempTree(PathBuf);
impl TempTree {
    fn new() -> Self {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("lico-fsview-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn dummy_shared(state_root: &Path) -> std::sync::Arc<Shared> {
    for sub in ["reg", "logs", "accounts", "cred", "ws", "handoff"] {
        std::fs::create_dir_all(state_root.join(sub)).unwrap();
    }
    let accounts_dir = state_root.join("accounts");
    let cfg = lico_core::core::Config {
        login_bin: None,
        login_args: Vec::new(),
        login_timeout: 5,
        log_dir: state_root.join("logs"),
        agent: PathBuf::from("/bin/true"),
        retain: 64,
        window: 64,
        queue_bytes: 65536,
        payload: 64,
        max_sessions: 8,
        codex: PathBuf::from("/bin/true"),
        codex_args: Vec::new(),
        claude: PathBuf::from("/bin/true"),
        claude_args: Vec::new(),
        cred_bin: PathBuf::from("/bin/true"),
        cred_args: Vec::new(),
        cred_dir: state_root.join("cred"),
        job_bin: PathBuf::from("/bin/true"),
        workspace_root: state_root.join("ws"),
        handoff_dir: state_root.join("handoff"),
        accounts_dir: accounts_dir.clone(),
        registry_dir: state_root.join("reg"),
        ssh_bin: PathBuf::from("/bin/false"),
        ssh_config: None,
        text: true,
        realistic_text: false,
    };
    std::sync::Arc::new(crate::test_support::shared_with(cfg))
}

#[test]
fn folder_list_sorts_dirs_first_marks_html_and_hides_dotfiles_by_default() {
    let tree = TempTree::new();
    let state = tree.0.join("state");
    let shared = dummy_shared(&state);
    let work = tree.0.join("work");
    std::fs::create_dir_all(work.join("zeta")).unwrap();
    std::fs::create_dir_all(work.join("Alpha")).unwrap();
    std::fs::create_dir_all(work.join(".git")).unwrap();
    std::fs::write(work.join(".env"), b"KEY=1").unwrap();
    std::fs::write(work.join("report.HTML"), b"<h1>ok</h1>").unwrap();
    std::fs::write(work.join("slides.pptx"), b"PK\x03\x04").unwrap();
    std::fs::write(work.join("notes.md"), b"hello").unwrap();
    std::fs::write(work.join("bad\u{202E}name.txt"), b"skip").unwrap();
    lico_os::unix::fs::symlink(work.join("notes.md"), work.join("shortcut")).unwrap();
    lico_os::unix::fs::symlink(work.join("Alpha"), work.join("alpha_link")).unwrap();
    lico_os::unix::fs::symlink(work.join("nonexistent.txt"), work.join("dangling")).unwrap();

    let res = folder_list(&shared, work.to_str().unwrap(), false).expect("folder_list default");
    assert_eq!(res["show_hidden"], json!(false));
    let entries = res["entries"].as_array().unwrap();
    let names: Vec<&str> = entries.iter().map(|e| e["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        vec!["Alpha", "alpha_link", "zeta", "dangling", "notes.md", "report.HTML", "shortcut", "slides.pptx"]
    );
    assert_eq!(entries[0]["kind"], json!("dir"));
    assert_eq!(entries[1]["kind"], json!("dir"));
    assert_eq!(entries[3]["kind"], json!("link"));
    assert_eq!(entries[4]["is_html"], json!(false));
    assert_eq!(entries[4]["external"], json!(false));
    assert_eq!(entries[5]["is_html"], json!(true));
    assert_eq!(entries[5]["external"], json!(true));
    assert_eq!(entries[6]["kind"], json!("file"));
    assert_eq!(entries[6]["size"], json!(5));
    assert_eq!(entries[7]["is_html"], json!(false));
    assert_eq!(entries[7]["external"], json!(true));

    let res_all = folder_list(&shared, work.to_str().unwrap(), true).expect("folder_list hidden on");
    assert_eq!(res_all["show_hidden"], json!(true));
    let all_names: Vec<&str> = res_all["entries"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
    assert_eq!(
        all_names,
        vec![".git", "Alpha", "alpha_link", "zeta", ".env", "dangling", "notes.md", "report.HTML", "shortcut", "slides.pptx"]
    );
    assert!(!all_names.contains(&".") && !all_names.contains(&".."));
}

#[test]
fn folder_list_and_read_follow_safe_symlinks_while_refusing_protected_state_dirs() {
    let tree = TempTree::new();
    let state = tree.0.join("state");
    let shared = dummy_shared(&state);
    let work = tree.0.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let secret = state.join("logs").join("secret.txt");
    std::fs::write(&secret, b"private").unwrap();
    let real = work.join("real.txt");
    std::fs::write(&real, b"ok").unwrap();
    let link = work.join("link.txt");
    lico_os::unix::fs::symlink(&real, &link).unwrap();
    let secret_link = work.join("secret_link.txt");
    lico_os::unix::fs::symlink(&secret, &secret_link).unwrap();
    let logs_link = work.join("logs_dir_link");
    lico_os::unix::fs::symlink(state.join("logs"), &logs_link).unwrap();
    let dangling = work.join("dangling.txt");
    lico_os::unix::fs::symlink(work.join("nope.txt"), &dangling).unwrap();

    assert_eq!(folder_list(&shared, state.join("logs").to_str().unwrap(), false), Err("folder_protected"));
    assert_eq!(folder_list(&shared, logs_link.to_str().unwrap(), false), Err("folder_protected"));
    assert_eq!(folder_read(&shared, secret.to_str().unwrap()), Err("folder_protected"));
    assert_eq!(folder_read(&shared, secret_link.to_str().unwrap()), Err("folder_protected"));
    assert_eq!(folder_read(&shared, logs_link.to_str().unwrap()), Err("folder_protected"));
    let r_link = folder_read(&shared, link.to_str().unwrap()).expect("safe symlink file read");
    assert_eq!(r_link["text"], json!("ok"));
    assert_eq!(folder_read(&shared, dangling.to_str().unwrap()), Err("file_missing"));
    assert_eq!(folder_read(&shared, work.to_str().unwrap()), Err("file_not_regular"));
    assert_eq!(folder_read(&shared, "relative/path.txt"), Err("folder_not_absolute"));
    assert_eq!(folder_read(&shared, work.join("missing.txt").to_str().unwrap()), Err("file_missing"));
}

#[test]
fn folder_read_detects_binary_normalizes_crlf_and_truncates_utf8_cleanly() {
    let tree = TempTree::new();
    let state = tree.0.join("state");
    let shared = dummy_shared(&state);
    let work = tree.0.join("work");
    std::fs::create_dir_all(&work).unwrap();

    let bin = work.join("image.png");
    std::fs::write(&bin, b"\x89PNG\r\n\x1a\n\x00\x01").unwrap();
    let r_bin = folder_read(&shared, bin.to_str().unwrap()).unwrap();
    assert_eq!(r_bin["binary"], json!(true));
    assert_eq!(r_bin["text"], json!(""));

    let txt = work.join("readme.txt");
    std::fs::write(&txt, "line1\r\nline2\r한글\u{202E}\tkept\n").unwrap();
    let r_txt = folder_read(&shared, txt.to_str().unwrap()).unwrap();
    assert_eq!(r_txt["binary"], json!(false));
    assert_eq!(r_txt["truncated"], json!(false));
    assert_eq!(r_txt["text"], json!("line1\nline2\n한글\tkept\n"));

    // 65,535 ASCII bytes + 3-byte '한' straddling the 65,536-byte boundary
    let mut big = vec![b'a'; MAX_PREVIEW_BYTES - 1];
    big.extend_from_slice("한글".as_bytes());
    let big_path = work.join("big.txt");
    std::fs::write(&big_path, &big).unwrap();
    let r_big = folder_read(&shared, big_path.to_str().unwrap()).unwrap();
    assert_eq!(r_big["binary"], json!(false));
    assert_eq!(r_big["truncated"], json!(true));
    assert_eq!(r_big["text"].as_str().unwrap().len(), MAX_PREVIEW_BYTES - 1);
}

#[test]
fn folder_list_returns_over_500_entries_without_truncating() {
    let tree = TempTree::new();
    let state = tree.0.join("state");
    let shared = dummy_shared(&state);
    let work = tree.0.join("large");
    std::fs::create_dir_all(&work).unwrap();
    for i in 0..620 {
        std::fs::write(work.join(format!("item_{i:04}.txt")), b"x").unwrap();
    }
    let res = folder_list(&shared, work.to_str().unwrap(), false).expect("large folder_list");
    assert_eq!(res["truncated"], json!(false));
    assert_eq!(res["entries"].as_array().unwrap().len(), 620);
}

#[test]
fn write_file_atomic_preserves_mode_and_checks_mtime() {
    let tree = TempTree::new();
    let work = tree.0.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let file = work.join("note.md");
    std::fs::write(&file, "# old\n").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).unwrap();
    let before_mtime = modified(&std::fs::symlink_metadata(&file).unwrap()).unwrap();

    let body = "# new\n한글 내용\n";
    let res = write_file(&work, "note.md", body, Some(before_mtime)).expect("atomic write");
    assert_eq!(res["ok"], json!(true));
    assert_eq!(res["size"], json!(body.len()));
    assert_eq!(res["path"], json!(lico_os::real_path(&file).unwrap().to_str().unwrap()));
    assert!(res["mtime"].as_u64().is_some());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), body);
    assert_eq!(std::fs::symlink_metadata(&file).unwrap().permissions().mode() & 0o7777, 0o640);

    let leftover: Vec<_> = std::fs::read_dir(&work)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with(".lico-write-"))
        .collect();
    assert!(leftover.is_empty(), "temp file leaked: {leftover:?}");

    assert_eq!(write_file(&work, "note.md", "stale", Some(before_mtime.saturating_add(99))), Err("modified_externally"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), body);
}

#[test]
fn write_file_refuses_symlinks_traversal_oversize_nul_and_protected_dirs() {
    let tree = TempTree::new();
    let state = tree.0.join("state");
    let shared = dummy_shared(&state);
    let work = tree.0.join("work");
    std::fs::create_dir_all(work.join("sub")).unwrap();
    let real = work.join("real.md");
    std::fs::write(&real, "keep").unwrap();
    let link = work.join("link.md");
    lico_os::unix::fs::symlink(&real, &link).unwrap();
    let secret = state.join("logs").join("secret.md");
    std::fs::write(&secret, "secret").unwrap();

    // Symlink target refused without touching link or target
    assert_eq!(write_file(&work, "link.md", "hack", None), Err("file_not_regular"));
    assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
    assert_eq!(std::fs::read_to_string(&real).unwrap(), "keep");

    // Traversal, separators, empty, dot, missing, directory
    for bad in ["", ".", "..", "../escape.md", "sub/real.md", "/etc/passwd", "a\\b.md"] {
        assert_eq!(write_file(&work, bad, "x", None), Err("bad_request"), "name={bad:?}");
    }
    assert_eq!(write_file(&work, "missing.md", "x", None), Err("file_missing"));
    assert_eq!(write_file(&work, "sub", "x", None), Err("file_not_regular"));
    assert_eq!(write_file(Path::new("relative"), "real.md", "x", None), Err("folder_not_absolute"));

    // Oversize and NUL byte
    let too_big = "a".repeat(MAX_PREVIEW_BYTES + 1);
    assert_eq!(write_file(&work, "real.md", &too_big, None), Err("too_large"));
    assert_eq!(write_file(&work, "real.md", "ab\0cd", None), Err("invalid_content"));
    assert_eq!(std::fs::read_to_string(&real).unwrap(), "keep");

    // Host-guarded folder_write refuses protected state dirs and strips "ok" from Reply map
    assert_eq!(folder_write(&shared, state.join("logs").to_str().unwrap(), "secret.md", "x", None), Err("folder_protected"));
    let rep = folder_write(&shared, work.to_str().unwrap(), "real.md", "updated", None).expect("folder_write");
    assert!(!rep.contains_key("ok"), "must not overwrite ipc reply_fields ok: 1");
    assert_eq!(rep["size"], json!(7));
    assert_eq!(std::fs::read_to_string(&real).unwrap(), "updated");
}

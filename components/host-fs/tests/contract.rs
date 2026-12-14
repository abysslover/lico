use lico_core::core::{Config, Shared};
use lico_core::kept::Settings;
use lico_host_fs::{capture_files, folder_check, fsview, host_settings, png_head, safe_open, settings_record, worktree};
use serde_json::json;
use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "lico-host-fs-contract-{tag}-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn shared_for(root: &Path) -> Arc<Shared> {
    for sub in ["log", "accounts", "cred", "work", "handoff", "registry"] {
        std::fs::create_dir_all(root.join(sub)).unwrap();
    }
    let cfg = Config {
        login_bin: None,
        login_args: Vec::new(),
        login_timeout: 60,
        log_dir: root.join("log"),
        agent: PathBuf::new(),
        retain: 64,
        window: 16,
        queue_bytes: 65536,
        payload: 4096,
        max_sessions: 8,
        codex: PathBuf::new(),
        codex_args: Vec::new(),
        claude: PathBuf::new(),
        claude_args: Vec::new(),
        cred_bin: PathBuf::new(),
        cred_args: Vec::new(),
        job_bin: PathBuf::new(),
        cred_dir: root.join("cred"),
        workspace_root: root.join("work"),
        handoff_dir: root.join("handoff"),
        accounts_dir: root.join("accounts"),
        registry_dir: root.join("registry"),
        ssh_bin: PathBuf::new(),
        ssh_config: None,
        text: true,
        realistic_text: false,
    };
    Arc::new(Shared {
        cfg,
        sessions: RwLock::new(Vec::new()),
        views: Mutex::new(HashMap::new()),
        started: Instant::now(),
        pending_creates: AtomicUsize::new(0),
        accounts: Default::default(),
        logins: Default::default(),
        clip: Default::default(),
        calls: Default::default(),
        panes: Default::default(),
    })
}

#[test]
fn safe_open_and_png_head_contract() {
    let d = Scratch::new("png");
    let slot = d.0.join("slot.png");
    std::fs::write(&slot, b"").unwrap();
    std::fs::set_permissions(&slot, std::fs::Permissions::from_mode(0o600)).unwrap();

    let mut enc = lico_png::PngEncoder::new(Vec::new(), 4, 3).unwrap();
    for _ in 0..3 {
        enc.push_row(&[1u8; 12]).unwrap();
    }
    let png = enc.finish().unwrap();
    safe_open::write_slot(&slot, &png).unwrap();

    let opened = safe_open::open_regular(&slot, 1, safe_open::MAX_IMAGE_FILE).unwrap();
    let bytes = safe_open::read_checked(opened, safe_open::MAX_IMAGE_FILE).unwrap();
    assert_eq!(png_head::png_size(&bytes), Ok((4, 3)));
}

#[test]
fn settings_and_record_contract() {
    let d = Scratch::new("settings");
    let handoff = d.0.join("handoff");
    std::fs::create_dir_all(&handoff).unwrap();
    let rep = host_settings::update_settings(
        &handoff,
        host_settings::Patch { font_px: Some(16), theme: Some("light"), ..Default::default() },
    )
    .unwrap();
    assert_eq!(rep["settings"]["font_px"], json!(16));
    assert_eq!(rep["settings"]["theme"], json!("light"));

    let chosen = Settings {
        cwd: Some("/work/app".into()),
        name: Some("demo".into()),
        model: Some("opus".into()),
        effort: Some("high".into()),
        ..Settings::default()
    };
    let fields = serde_json::Value::Object(settings_record::settings_record_fields(&chosen));
    assert_eq!(settings_record::settings_from_record(&fields, "s1").unwrap(), chosen);
}

#[test]
fn folder_check_fsview_capture_files_and_worktree_contract() {
    let d = Scratch::new("fs");
    let shared = shared_for(&d.0.join("state"));
    let work = d.0.join("work");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("hello.txt"), b"hello").unwrap();

    let canon = folder_check::check_folder(&shared, work.to_str().unwrap()).unwrap();
    let list = fsview::folder_list(&shared, &canon, false).unwrap();
    assert_eq!(list["entries"].as_array().unwrap().len(), 1);
    let read = fsview::folder_read(&shared, work.join("hello.txt").to_str().unwrap()).unwrap();
    assert_eq!(read["text"], json!("hello"));

    capture_files::prepare(&shared.cfg.handoff_dir).unwrap();
    assert!(capture_files::captures_dir(&shared.cfg.handoff_dir).is_dir());
    assert!(worktree::valid_branch_shape("feat/contract-check"));
    assert!(!worktree::valid_branch_shape("-bad"));
}

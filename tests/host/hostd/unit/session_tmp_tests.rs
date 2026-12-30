//! Unit tests for per-provider, per-session temporary directory isolation (`session_tmp.rs`).

use super::*;
use std::collections::HashSet;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lico_session_tmp_{name}_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn short_session_name_keeps_unix_paths_well_below_40_bytes() {
    let short = short_session_name("s3080197f1a2b3c4d").unwrap();
    assert_eq!(short, "s3080197f");
    for provider in PROVIDERS {
        let path = format!("/tmp/{provider}/{short}");
        assert!(path.len() < 40, "{path} is {} bytes", path.len());
    }
    assert_eq!(short_session_name("s1234"), Some("s1234".into()));
    assert!(short_session_name("").is_none());
    assert!(short_session_name("..").is_none());
    assert!(short_session_name(".hidden").is_none());
    assert!(short_session_name("a/b").is_none());
}

#[test]
fn missing_provider_root_is_created_owner_only_with_marked_leaf_and_reused_on_restart() {
    let root = scratch("create");
    let _clean = Cleanup(root.clone());
    let base = root.join("tmp");
    let state = root.join("state");
    let fallback = state.join("tmp");
    std::fs::create_dir_all(&base).unwrap();
    std::fs::create_dir_all(&state).unwrap();

    let uid = current_uid();
    let dir = prepare_with_uid(&base, &fallback, "claude", "s309b993a11223344", &state, uid).unwrap();
    assert_eq!(dir, base.join("claude").join("s309b993a"));
    assert!(dir.is_dir());
    assert!(dir.join(MARKER).is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::symlink_metadata(base.join("claude")).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(std::fs::symlink_metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(std::fs::symlink_metadata(dir.join(MARKER)).unwrap().permissions().mode() & 0o777, 0o600);
    }

    // Re-preparing the same session (e.g., resume/reconnect) reuses the same directory.
    std::fs::write(dir.join("kept.txt"), b"ok").unwrap();
    let again = prepare_with_uid(&base, &fallback, "claude", "s309b993a11223344", &state, uid).unwrap();
    assert_eq!(again, dir);
    assert_eq!(std::fs::read(dir.join("kept.txt")).unwrap(), b"ok");
}

#[cfg(unix)]
#[test]
fn user_owned_symlink_provider_root_is_accepted_and_keeps_short_path() {
    let root = scratch("symlink_ok");
    let _clean = Cleanup(root.clone());
    let base = root.join("tmp");
    let target = root.join("big_disk").join("agy_tmp");
    let state = root.join("state");
    let fallback = state.join("tmp");
    std::fs::create_dir_all(&base).unwrap();
    std::fs::create_dir_all(&target).unwrap();
    std::fs::create_dir_all(&state).unwrap();

    let link = base.join("agy");
    std::os::unix::fs::symlink(&target, &link).unwrap();

    let dir = prepare_with_uid(&base, &fallback, "agy", "s3080197f99887766", &state, current_uid()).unwrap();
    assert_eq!(dir, link.join("s3080197f"), "returned path uses the short symlink root");
    assert!(target.join("s3080197f").is_dir(), "leaf is created inside the symlink target");
    assert!(target.join("s3080197f").join(MARKER).is_file());
}

#[cfg(unix)]
#[test]
fn untrusted_or_unusable_root_and_leaf_symlink_fall_back_to_state_dir() {
    use std::os::unix::fs::PermissionsExt;
    let root = scratch("fallback");
    let _clean = Cleanup(root.clone());
    let base = root.join("tmp");
    let state = root.join("state");
    let fallback = state.join("tmp");
    std::fs::create_dir_all(&base).unwrap();
    std::fs::create_dir_all(&state).unwrap();
    let uid = current_uid();

    // 1. Foreign owner (simulated by passing mismatched uid) -> falls back to state dir.
    let foreign_dir = base.join("codex");
    std::fs::create_dir_all(&foreign_dir).unwrap();
    let other_uid = uid.wrapping_add(1);
    assert!(!check_existing_root(&foreign_dir, other_uid), "foreign-owned real dir is rejected");

    let foreign_link_target = root.join("target_dir");
    std::fs::create_dir_all(&foreign_link_target).unwrap();
    let foreign_link = base.join("agy");
    std::os::unix::fs::symlink(&foreign_link_target, &foreign_link).unwrap();
    assert!(!check_existing_root(&foreign_link, other_uid), "foreign-owned symlink is rejected");

    // 2. Broken symlink -> rejected, falls back to state dir.
    let broken = base.join("local");
    std::os::unix::fs::symlink(root.join("does_not_exist"), &broken).unwrap();
    let fb_local = prepare_with_uid(&base, &fallback, "local", "s88a6e4f011223344", &state, uid).unwrap();
    assert_eq!(fb_local, fallback.join("local").join("s88a6e4f0"));
    assert!(fb_local.is_dir());

    // 3. World-writable non-sticky root dir -> rejected, falls back to state dir;
    //    sticky world-writable user-owned dir (0o1777) -> accepted.
    let ww = base.join("synthetic");
    std::fs::create_dir_all(&ww).unwrap();
    std::fs::set_permissions(&ww, std::fs::Permissions::from_mode(0o777)).unwrap();
    let fb_synth = prepare_with_uid(&base, &fallback, "synthetic", "s1122334455667788", &state, uid).unwrap();
    assert_eq!(fb_synth, fallback.join("synthetic").join("s11223344"));

    std::fs::set_permissions(&ww, std::fs::Permissions::from_mode(0o1777)).unwrap();
    let ok_sticky = prepare_with_uid(&base, &fallback, "synthetic", "s2233445566778899", &state, uid).unwrap();
    assert_eq!(ok_sticky, ww.join("s22334455"));

    // 3b. User-owned symlink pointing to a foreign-owned target (/tmp when non-root) -> rejected, falls back.
    if uid != 0 {
        let foreign_target_base = root.join("foreign_target_tmp");
        std::fs::create_dir_all(&foreign_target_base).unwrap();
        std::os::unix::fs::symlink(Path::new("/tmp"), foreign_target_base.join("codex")).unwrap();
        let fb_foreign_target =
            prepare_with_uid(&foreign_target_base, &fallback, "codex", "s9988776655443322", &state, uid).unwrap();
        assert_eq!(fb_foreign_target, fallback.join("codex").join("s99887766"));
    }

    // 3c. Regular file at provider root -> rejected, falls back to state dir.
    let file_root_base = root.join("file_root_tmp");
    std::fs::create_dir_all(&file_root_base).unwrap();
    std::fs::write(file_root_base.join("agy"), b"not a dir").unwrap();
    let fb_file = prepare_with_uid(&file_root_base, &fallback, "agy", "s7766554433221100", &state, uid).unwrap();
    assert_eq!(fb_file, fallback.join("agy").join("s77665544"));

    // 4. Symlink at the leaf -> rejected, falls back to state dir without touching symlink target.
    let claude_root = base.join("claude");
    std::fs::create_dir_all(&claude_root).unwrap();
    std::fs::set_permissions(&claude_root, std::fs::Permissions::from_mode(0o700)).unwrap();
    let decoy = root.join("decoy");
    std::fs::create_dir_all(&decoy).unwrap();
    std::os::unix::fs::symlink(&decoy, claude_root.join("saaaa1111")).unwrap();
    let fb_claude = prepare_with_uid(&base, &fallback, "claude", "saaaa1111bbbb2222", &state, uid).unwrap();
    assert_eq!(fb_claude, fallback.join("claude").join("saaaa1111"));
    assert!(!decoy.join(MARKER).exists(), "symlink target at leaf is never written to");

    // 5. Pre-existing non-Lico directory with the same name -> never adopted, falls back.
    let preexisting = claude_root.join("sbbbb2222");
    std::fs::create_dir_all(&preexisting).unwrap();
    std::fs::write(preexisting.join("user.txt"), b"mine").unwrap();
    let fb_pre = prepare_with_uid(&base, &fallback, "claude", "sbbbb2222cccc3333", &state, uid).unwrap();
    assert_eq!(fb_pre, fallback.join("claude").join("sbbbb2222"));
    assert!(!preexisting.join(MARKER).exists());
    assert_eq!(std::fs::read(preexisting.join("user.txt")).unwrap(), b"mine");
}

#[test]
fn cleanup_and_startup_sweep_remove_only_this_hosts_lico_marked_orphan_dirs() {
    let root = scratch("cleanup");
    let _clean = Cleanup(root.clone());
    let base = root.join("tmp");
    let state_a = root.join("state_a");
    let state_b = root.join("state_b");
    let fb_a = state_a.join("tmp");
    let fb_b = state_b.join("tmp");
    for d in [&base, &state_a, &state_b] {
        std::fs::create_dir_all(d).unwrap();
    }
    let uid = current_uid();

    let kept_id = "s1111aaaa00001111";
    let gone_id = "s2222bbbb00002222";
    let deleted_id = "s3333cccc00003333";
    let other_host_id = "s4444dddd00004444";

    let kept_dir = prepare_with_uid(&base, &fb_a, "agy", kept_id, &state_a, uid).unwrap();
    let gone_dir = prepare_with_uid(&base, &fb_a, "agy", gone_id, &state_a, uid).unwrap();
    let deleted_dir = prepare_with_uid(&base, &fb_a, "claude", deleted_id, &state_a, uid).unwrap();
    let other_host_dir = prepare_with_uid(&base, &fb_b, "agy", other_host_id, &state_b, uid).unwrap();

    // Sibling pre-existing file, non-Lico directory, and symlink in /tmp/agy and /tmp/claude.
    let sibling_file = base.join("agy").join("preexisting.log");
    let sibling_dir = base.join("agy").join("manual_dir");
    let sibling_claude = base.join("claude").join("keep_me.txt");
    std::fs::write(&sibling_file, b"preserve").unwrap();
    std::fs::create_dir_all(&sibling_dir).unwrap();
    std::fs::write(sibling_dir.join("data"), b"keep").unwrap();
    std::fs::write(&sibling_claude, b"keep").unwrap();
    #[cfg(unix)]
    let symlink_target = {
        let tgt = root.join("sym_victim");
        std::fs::create_dir_all(&tgt).unwrap();
        std::fs::write(tgt.join("precious"), b"keep").unwrap();
        write_marker(&tgt, "s9999eeee00009999", &state_tag(&state_a)).unwrap();
        std::os::unix::fs::symlink(&tgt, base.join("agy").join("s9999eeee")).unwrap();
        tgt
    };

    // Permanent deletion removes ONLY `deleted_id`.
    assert_eq!(remove_session_in(&base, &fb_a, &state_a, deleted_id, uid), 1);
    assert!(!deleted_dir.exists());
    assert!(sibling_claude.is_file(), "sibling file in /tmp/claude is preserved");

    // Host A startup sweep keeps `kept_id`, removes `gone_id`, preserves siblings, symlinks, and Host B's dir.
    let keep: HashSet<String> = [kept_id.to_string()].into_iter().collect();
    assert_eq!(sweep_orphans_in(&base, &fb_a, &state_a, &keep, uid), 1);
    assert!(kept_dir.is_dir(), "registered session dir is preserved");
    assert!(!gone_dir.exists(), "orphaned session dir of this host is swept");
    assert!(other_host_dir.is_dir(), "another host's session dir is preserved");
    assert!(sibling_file.is_file(), "sibling file in /tmp/agy is preserved");
    assert!(sibling_dir.join("data").is_file(), "pre-existing non-Lico subdir is preserved");
    #[cfg(unix)]
    assert!(symlink_target.join("precious").is_file(), "symlink leaf is never followed or deleted during sweep");
}

#[test]
fn apply_env_sets_platform_tmp_variables_and_override_scopes_cleanly() {
    let dir = Path::new("/tmp/codex/s88a6e4f0");
    let mut cmd = Command::new("echo");
    apply_env(&mut cmd, dir);
    let envs: std::collections::BTreeMap<String, String> = cmd
        .get_envs()
        .filter_map(|(k, v)| Some((k.to_string_lossy().into_owned(), v?.to_string_lossy().into_owned())))
        .collect();
    assert_eq!(envs.get("TMPDIR").map(String::as_str), Some("/tmp/codex/s88a6e4f0"));
    #[cfg(windows)]
    {
        assert_eq!(envs.get("TEMP").map(String::as_str), Some("/tmp/codex/s88a6e4f0"));
        assert_eq!(envs.get("TMP").map(String::as_str), Some("/tmp/codex/s88a6e4f0"));
    }

    assert!(current_override().is_none());
    with_override(Some(dir.to_path_buf()), || {
        assert_eq!(current_override().as_deref(), Some(dir));
    });
    assert!(current_override().is_none());
}

#[cfg(unix)]
#[test]
fn claude_and_codex_receive_isolated_tmpdir_and_purge_cleans_only_session_dir() {
    use crate::session::Session;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    static SPAWNER: std::sync::Once = std::sync::Once::new();
    SPAWNER.call_once(lico_procs::init_spawner);

    let root = scratch("providers");
    let _clean = Cleanup(root.clone());
    let _alone = crate::test_shared::alone_with_the_tools();
    let mut cfg = crate::test_shared::config(&root);
    std::fs::create_dir_all(&cfg.handoff_dir).unwrap();
    std::fs::create_dir_all(&cfg.registry_dir).unwrap();
    let claude_out = root.join("claude_tmpdir.txt");
    let fake_claude = root.join("fake_claude.sh");
    lico_testkit::stand_in(
        &fake_claude,
        &format!("#!/bin/sh\nprintf '%s' \"$TMPDIR\" > '{}'\nwhile IFS= read -r _; do :; done\n", claude_out.display()),
    );
    let codex_out = root.join("codex_tmpdir.txt");
    let fake_codex = root.join("fake_codex.sh");
    lico_testkit::stand_in(
        &fake_codex,
        &format!(
            "#!/bin/sh\nprintf '%s' \"$TMPDIR\" > '{}'\nwhile IFS= read -r line; do\n  case \"$line\" in\n    *'\"initialize\"'*) printf '%s\\n' '{{\"id\":1,\"result\":{{}}}}' ;;\n    *'\"thread/start\"'*) printf '%s\\n' '{{\"id\":2,\"result\":{{\"thread\":{{\"id\":\"th-1\"}}}}}}' ;;\n  esac\ndone\n",
            codex_out.display()
        ),
    );
    cfg.claude = fake_claude;
    cfg.codex = fake_codex;
    let shared = Arc::new(crate::test_shared::shared_with(cfg));
    crate::tools::reset(root.join("tools")).unwrap();

    // 1. Claude session receives isolated TMPDIR and purge cleans it up.
    let cid = format!("s{}", lico_util::random::random_hex(8));
    let cshort = short_session_name(&cid).unwrap();
    let csession = Arc::new(Mutex::new(Session::new(cid.clone(), false, &shared.cfg.log_dir, 100, 20)));
    shared.sessions.write().unwrap().push(csession.clone());
    crate::claude::start_with_resume(&shared, &csession, None).unwrap();
    let wait_non_empty = |path: &Path| -> PathBuf {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if let Ok(s) = std::fs::read_to_string(path) {
                if !s.is_empty() {
                    return PathBuf::from(s);
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        PathBuf::from(std::fs::read_to_string(path).unwrap_or_default())
    };
    let got_claude = wait_non_empty(&claude_out);
    assert!(got_claude.is_dir(), "claude TMPDIR exists: {got_claude:?}");
    assert_eq!(got_claude.file_name().and_then(|n| n.to_str()), Some(cshort.as_str()));
    assert!(got_claude.join(MARKER).is_file());
    assert!(got_claude.starts_with(lico_os::real_path(&root).unwrap()) || got_claude.starts_with(&root), "the folders of a host in a temporary folder go with it: {got_claude:?}");
    let cgen = csession.lock().unwrap().generation as i64;
    crate::core::session_purge(&shared, &cid, cgen).unwrap();
    assert!(!got_claude.exists(), "session_purge removed Lico-created claude session dir");

    // 2. Codex session receives isolated TMPDIR and purge cleans it up.
    let xid = format!("s{}", lico_util::random::random_hex(8));
    let xshort = short_session_name(&xid).unwrap();
    let xsession = Arc::new(Mutex::new(Session::new(xid.clone(), false, &shared.cfg.log_dir, 100, 20)));
    shared.sessions.write().unwrap().push(xsession.clone());
    crate::codex::start_with_resume(&shared, &xsession, None).unwrap();
    let got_codex = wait_non_empty(&codex_out);
    assert!(got_codex.is_dir(), "codex TMPDIR exists: {got_codex:?}");
    assert_eq!(got_codex.file_name().and_then(|n| n.to_str()), Some(xshort.as_str()));
    assert!(got_codex.join(MARKER).is_file());
    let xgen = xsession.lock().unwrap().generation as i64;
    crate::core::session_purge(&shared, &xid, xgen).unwrap();
    assert!(!got_codex.exists(), "session_purge removed Lico-created codex session dir");

    // 3. Terminal opened with a local session's TMPDIR override passes TMPDIR to the shell.
    let lid = format!("s{}", lico_util::random::random_hex(8));
    let local_tmp = prepare(&shared, "local", &lid).unwrap();
    let work = lico_os::real_path({
        let w = root.join("local_term_work");
        std::fs::create_dir_all(&w).unwrap();
        w
    })
    .unwrap();
    let term_out = work.join("local_tmpdir.txt");
    let shell = work.join("print_tmp.sh");
    lico_testkit::stand_in(&shell, &format!("#!/bin/sh\nprintf '%s' \"$TMPDIR\" > '{}'\nexec sleep 10\n", term_out.display()));
    let port = crate::terminal::Port::new();
    let open = serde_json::json!({"op": "terminal.open", "cwd": work.to_string_lossy(), "shell": shell.to_string_lossy()})
        .as_object()
        .unwrap()
        .clone();
    let opaque: lico_driver::Opaque = shared.clone();
    lico_driver::Ops::call(&port, &opaque, "terminal.list", &serde_json::Map::new()).unwrap();
    with_override(Some(local_tmp.clone()), || lico_driver::Ops::call(&port, &opaque, "terminal.open", &open)).unwrap();
    let got_term = wait_non_empty(&term_out);
    lico_driver::Ops::stop(&port);
    assert_eq!(got_term, local_tmp);
    remove_session(&shared, &lid);
    assert!(!local_tmp.exists(), "remove_session cleaned up local session dir");
}

#[test]
fn sweep_pre_filters_names_and_handles_primary_and_fallback_long_ids() {
    assert!(sweep_name_ok("s3080197f", true));
    assert!(sweep_name_ok("s1234", true));
    assert!(!sweep_name_ok("s3080197f1", true), "primary rejects names longer than SHORT_LEN");
    assert!(sweep_name_ok("s3080197f1a2b3c4d", false), "fallback accepts full collision session IDs");
    assert!(!sweep_name_ok("file.log", true));
    assert!(!sweep_name_ok("file.log", false));
    assert!(!sweep_name_ok(".hidden", true));
    assert!(!sweep_name_ok("bad/name", false));

    let root = scratch("prefilter");
    let _clean = Cleanup(root.clone());
    let base = root.join("tmp");
    let state = root.join("state");
    let fb = state.join("tmp");
    std::fs::create_dir_all(&base).unwrap();
    std::fs::create_dir_all(&state).unwrap();
    let uid = current_uid();

    let primary_orphan = prepare_with_uid(&base, &fb, "codex", "saaaa111100001111", &state, uid).unwrap();
    // Force a full-ID collision leaf in fallback (same 9-char prefix, different full session ID).
    let holder = prepare_with_uid(&base, &fb, "claude", "sbbbb222200001111", &state, uid).unwrap();
    let fb_short = prepare_with_uid(&base, &fb, "claude", "sbbbb222200002222", &state, uid).unwrap();
    let fb_full = prepare_with_uid(&base, &fb, "claude", "sbbbb222200003333", &state, uid).unwrap();
    assert_eq!(fb_full.file_name().and_then(|n| n.to_str()), Some("sbbbb222200003333"));

    // Populate unrelated noise entries in /tmp/codex (long names, dotted files, regular files).
    for i in 0..50 {
        std::fs::write(base.join("codex").join(format!("noise_{i}.log")), b"x").unwrap();
    }
    let long_dir = base.join("codex").join("long_unrelated_dir_name");
    std::fs::create_dir_all(&long_dir).unwrap();
    write_marker(&long_dir, "scccc333300001111", &state_tag(&state)).unwrap();

    let keep: HashSet<String> = ["sbbbb222200001111".into(), "sbbbb222200002222".into()].into_iter().collect();
    assert_eq!(sweep_orphans_in(&base, &fb, &state, &keep, uid), 2);
    assert!(!primary_orphan.exists(), "primary orphan swept");
    assert!(!fb_full.exists(), "fallback full-ID collision orphan swept");
    assert!(holder.is_dir() && fb_short.is_dir(), "kept sessions preserved");
    assert!(long_dir.is_dir(), "primary pre-filter skipped long directory name untouched");
    assert!(base.join("codex").join("noise_0.log").is_file(), "unrelated files preserved");
}

#[test]
fn sweep_orphans_in_with_checks_live_predicate_dynamically_for_race_safety() {
    let root = scratch("race_safe");
    let _clean = Cleanup(root.clone());
    let base = root.join("tmp");
    let state = root.join("state");
    let fb = state.join("tmp");
    std::fs::create_dir_all(&base).unwrap();
    std::fs::create_dir_all(&state).unwrap();
    let uid = current_uid();

    let orphan_id = "sdddd444400001111";
    let newborn_id = "seeee555500002222";
    let orphan_dir = prepare_with_uid(&base, &fb, "agy", orphan_id, &state, uid).unwrap();
    let newborn_dir = prepare_with_uid(&base, &fb, "agy", newborn_id, &state, uid).unwrap();

    // Simulate a session created after startup before sweep reaches its directory.
    let live_now = std::sync::Mutex::new(HashSet::from([newborn_id.to_string()]));
    let removed = sweep_orphans_in_with(&base, &fb, &state, |id| live_now.lock().unwrap().contains(id), uid);
    assert_eq!(removed, 1);
    assert!(!orphan_dir.exists(), "orphan removed");
    assert!(newborn_dir.is_dir(), "post-startup live session preserved by dynamic predicate");
}

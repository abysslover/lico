//! Per-provider, per-session temporary directory isolation (`M34-P06`).
//!
//! Assigns each agent session a short, owner-only temporary directory (`/tmp/<provider>/<short>` on
//! Unix, `<temp_dir>/lico/<provider>/<short>` on Windows) and passes it via `TMPDIR` (and `TEMP`/`TMP`
//! on Windows) so concurrent sessions never collide in shared `/tmp`.
//!
//! Safety guarantees:
//! - On Unix, `/tmp/<provider>` may already exist as a user-owned symlink (for example redirecting to
//!   a larger volume). A symlink is accepted only when both the symlink itself and its canonicalized
//!   target directory are owned by the current user (and not world-writable without the sticky bit).
//! - If `/tmp/<provider>` is owned by another user, unusable, or uncreatable, falls back to an
//!   owner-only directory under Lico's own state directory (`<state_dir>/tmp/<provider>`).
//! - Leaf session directories reject symlinks, enforce `0o700` (or owner-only NTFS DACL on Windows),
//!   and write a `.lico-session` marker carrying the full session ID and state-dir fingerprint.
//! - Cleanup removes ONLY Lico-marked leaf directories belonging to this host's state directory and
//!   never touches sibling files, non-Lico directories, symlinks, or `/tmp/<provider>` itself.

use crate::core::Shared;
use std::cell::RefCell;
use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

/// All session provider buckets supported for isolated temporary directories.
pub const PROVIDERS: [&str; 5] = ["agy", "claude", "codex", "local", "synthetic"];

const MARKER: &str = ".lico-session";
const SHORT_LEN: usize = 9;
const MAX_MARKER_BYTES: u64 = 256;

#[cfg(unix)]
extern "C" {
    fn getuid() -> u32;
}

thread_local! {
    static OVERRIDE: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Runs `body` with a thread-local session temp directory override (used when an agent opens a
/// terminal tab via the MCP `pane` tool so the child shell inherits that session's `TMPDIR`).
pub fn with_override<R>(dir: Option<PathBuf>, body: impl FnOnce() -> R) -> R {
    struct Guard(Option<PathBuf>);
    impl Drop for Guard {
        fn drop(&mut self) {
            OVERRIDE.with(|cell| *cell.borrow_mut() = self.0.take());
        }
    }
    let prev = OVERRIDE.with(|cell| cell.replace(dir));
    let _guard = Guard(prev);
    body()
}

/// Returns the active thread-local session temp directory override, if any.
pub fn current_override() -> Option<PathBuf> {
    OVERRIDE.with(|cell| cell.borrow().clone())
}

fn current_uid() -> u32 {
    #[cfg(unix)]
    {
        unsafe { getuid() }
    }
    #[cfg(not(unix))]
    {
        0
    }
}

fn valid_provider(provider: &str) -> bool {
    PROVIDERS.contains(&provider)
}

fn valid_session_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id != "."
        && id != ".."
        && !id.starts_with('.')
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Short directory leaf derived from `session_id` (up to 9 ASCII chars, keeping `/tmp/<provider>/<short>`
/// around 18-24 bytes, well below the 108-byte Unix domain socket path limit).
pub fn short_session_name(session_id: &str) -> Option<String> {
    if !valid_session_id(session_id) {
        return None;
    }
    let len = session_id.len().min(SHORT_LEN);
    Some(session_id[..len].to_string())
}

fn state_dir_of(shared: &Shared) -> PathBuf {
    shared
        .cfg
        .registry_dir
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| shared.cfg.workspace_root.clone())
}

/// Where the folders of the sessions are. A host whose own state lies in a temporary folder (every test starts one) keeps them there too: they go when that folder goes, and the person's `/tmp/<provider>`
/// holds only what a session of theirs has. (16,000 folders of tests stood in it on 2026-12-29, and each start of a host read them all.)
fn primary_base(state_dir: &Path) -> PathBuf {
    let real = |path: &Path| lico_os::real_path(path).unwrap_or_else(|_| path.to_path_buf());
    let state = real(state_dir);
    if [std::env::temp_dir(), PathBuf::from("/tmp")].iter().any(|temp| state_dir.starts_with(temp) || state.starts_with(real(temp))) {
        return state_dir.join("tmp");
    }
    #[cfg(windows)]
    {
        std::env::temp_dir().join("lico")
    }
    #[cfg(not(windows))]
    {
        PathBuf::from("/tmp")
    }
}

/// Deterministic 128-bit fingerprint of `state_dir` (double FNV-1a) so different Lico hosts on the
/// same machine never delete each other's session temp directories and no raw host path is written
/// into `/tmp`.
pub(crate) fn state_tag(state_dir: &Path) -> String {
    let canonical = lico_os::real_path(state_dir).unwrap_or_else(|_| state_dir.to_path_buf());
    let bytes = canonical.to_string_lossy();
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x84222325cbf29ce4;
    for b in bytes.as_bytes() {
        h1 ^= u64::from(*b);
        h1 = h1.wrapping_mul(0x100000001b3);
        h2 ^= u64::from(*b).wrapping_add(0x9e);
        h2 = h2.wrapping_mul(0x100000001b3);
    }
    format!("{h1:016x}{h2:016x}")
}

#[cfg(unix)]
fn root_dir_safe_unix(meta: &std::fs::Metadata, my_uid: u32) -> bool {
    use std::os::unix::fs::MetadataExt;
    if !meta.is_dir() || meta.uid() != my_uid {
        return false;
    }
    let mode = meta.mode();
    (mode & 0o002) == 0 || (mode & 0o1000) != 0
}

#[cfg(unix)]
fn check_existing_root(root: &Path, my_uid: u32) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(meta) = std::fs::symlink_metadata(root) else {
        return false;
    };
    if meta.file_type().is_symlink() {
        if meta.uid() != my_uid {
            return false;
        }
        let Ok(target) = std::fs::canonicalize(root) else {
            return false;
        };
        let Ok(target_meta) = std::fs::metadata(&target) else {
            return false;
        };
        return root_dir_safe_unix(&target_meta, my_uid);
    }
    root_dir_safe_unix(&meta, my_uid)
}

#[cfg(windows)]
fn check_existing_root(root: &Path, _my_uid: u32) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(root) else {
        return false;
    };
    if meta.file_type().is_symlink() {
        if !lico_os::path_is_mine(root) {
            return false;
        }
        let Ok(target) = lico_os::real_path(root) else {
            return false;
        };
        return std::fs::metadata(&target).is_ok_and(|m| m.is_dir()) && lico_os::path_is_mine(&target);
    }
    meta.is_dir() && lico_os::path_is_mine(root)
}

#[cfg(unix)]
fn ensure_provider_root(root: &Path, my_uid: u32) -> bool {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    match std::fs::symlink_metadata(root) {
        Ok(_) => check_existing_root(root, my_uid),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            match std::fs::DirBuilder::new().mode(0o700).create(root) {
                Ok(()) => {
                    let _ = std::fs::set_permissions(root, std::fs::Permissions::from_mode(0o700));
                    matches!(
                        std::fs::symlink_metadata(root),
                        Ok(m) if !m.file_type().is_symlink() && m.is_dir() && m.uid() == my_uid && (m.mode() & 0o077) == 0
                    )
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => check_existing_root(root, my_uid),
                Err(_) => false,
            }
        }
        Err(_) => false,
    }
}

#[cfg(windows)]
fn ensure_provider_root(root: &Path, my_uid: u32) -> bool {
    match std::fs::symlink_metadata(root) {
        Ok(_) => check_existing_root(root, my_uid),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            if let Some(parent) = root.parent() {
                if std::fs::create_dir_all(parent).is_err() {
                    return false;
                }
                lico_os::restrict_private(parent);
            }
            match std::fs::create_dir(root) {
                Ok(()) => {
                    lico_os::restrict_private(root);
                    check_existing_root(root, my_uid)
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => check_existing_root(root, my_uid),
                Err(_) => false,
            }
        }
        Err(_) => false,
    }
}

fn ensure_owner_dir(dir: &Path, my_uid: u32) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
        if let Err(err) = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir) {
            if err.kind() != std::io::ErrorKind::AlreadyExists {
                return false;
            }
        }
        let Ok(meta) = std::fs::symlink_metadata(dir) else {
            return false;
        };
        if meta.file_type().is_symlink() || !meta.is_dir() || meta.uid() != my_uid {
            return false;
        }
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
        true
    }
    #[cfg(windows)]
    {
        let _ = my_uid;
        if std::fs::create_dir_all(dir).is_err() {
            return false;
        }
        let Ok(meta) = std::fs::symlink_metadata(dir) else {
            return false;
        };
        if meta.file_type().is_symlink() || !meta.is_dir() || !lico_os::path_is_mine(dir) {
            return false;
        }
        lico_os::restrict_private(dir);
        true
    }
}

fn write_marker(leaf: &Path, session_id: &str, tag: &str) -> std::io::Result<()> {
    let path = leaf.join(MARKER);
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(&path)?;
    lico_os::restrict_private(&path);
    writeln!(file, "{session_id}")?;
    writeln!(file, "{tag}")?;
    Ok(())
}

fn read_marker(leaf: &Path, my_uid: u32) -> Option<(String, String)> {
    let path = leaf.join(MARKER);
    let meta = std::fs::symlink_metadata(&path).ok()?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_MARKER_BYTES {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.uid() != my_uid {
            return None;
        }
    }
    #[cfg(windows)]
    {
        let _ = my_uid;
        if !lico_os::path_is_mine(&path) {
            return None;
        }
    }
    let file = std::fs::File::open(&path).ok()?;
    let mut buf = String::new();
    file.take(MAX_MARKER_BYTES).read_to_string(&mut buf).ok()?;
    let mut lines = buf.lines();
    let rec_id = lines.next()?.trim();
    let rec_tag = lines.next()?.trim();
    if lines.any(|extra| !extra.trim().is_empty()) {
        return None;
    }
    if !valid_session_id(rec_id) || rec_tag.len() != 32 || !rec_tag.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some((rec_id.to_string(), rec_tag.to_string()))
}

fn leaf_is_owned_dir(leaf: &Path, my_uid: u32) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(leaf) else {
        return false;
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        meta.uid() == my_uid
    }
    #[cfg(windows)]
    {
        let _ = my_uid;
        lico_os::path_is_mine(leaf)
    }
}

fn tighten_leaf(leaf: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(leaf, std::fs::Permissions::from_mode(0o700));
    }
    #[cfg(windows)]
    {
        lico_os::restrict_private(leaf);
    }
}

fn ensure_leaf_in(root: &Path, leaf_name: &str, session_id: &str, tag: &str, my_uid: u32) -> Option<PathBuf> {
    let leaf = root.join(leaf_name);
    match std::fs::symlink_metadata(&leaf) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            #[cfg(unix)]
            let created = {
                use std::os::unix::fs::DirBuilderExt;
                std::fs::DirBuilder::new().mode(0o700).create(&leaf)
            };
            #[cfg(windows)]
            let created = std::fs::create_dir(&leaf);
            match created {
                Ok(()) => {
                    tighten_leaf(&leaf);
                    if !leaf_is_owned_dir(&leaf, my_uid) {
                        return None;
                    }
                    if write_marker(&leaf, session_id, tag).is_err() {
                        let _ = std::fs::remove_dir(&leaf);
                        return None;
                    }
                    Some(leaf)
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    reuse_leaf(&leaf, session_id, tag, my_uid)
                }
                Err(_) => None,
            }
        }
        Ok(_) => reuse_leaf(&leaf, session_id, tag, my_uid),
        Err(_) => None,
    }
}

fn reuse_leaf(leaf: &Path, session_id: &str, tag: &str, my_uid: u32) -> Option<PathBuf> {
    if !leaf_is_owned_dir(leaf, my_uid) {
        return None;
    }
    let (rec_id, rec_tag) = read_marker(leaf, my_uid)?;
    if rec_id != session_id || rec_tag != tag {
        return None;
    }
    tighten_leaf(leaf);
    Some(leaf.to_path_buf())
}

pub(crate) fn prepare_with_uid(
    base_tmp: &Path,
    fallback_root: &Path,
    provider: &str,
    session_id: &str,
    state_dir: &Path,
    my_uid: u32,
) -> Option<PathBuf> {
    if !valid_provider(provider) {
        return None;
    }
    let short = short_session_name(session_id)?;
    let tag = state_tag(state_dir);

    let provider_root = base_tmp.join(provider);
    if ensure_provider_root(&provider_root, my_uid) {
        if let Some(leaf) = ensure_leaf_in(&provider_root, &short, session_id, &tag, my_uid) {
            return Some(leaf);
        }
    }

    let fb_provider = fallback_root.join(provider);
    if ensure_owner_dir(fallback_root, my_uid) && ensure_owner_dir(&fb_provider, my_uid) {
        if let Some(leaf) = ensure_leaf_in(&fb_provider, &short, session_id, &tag, my_uid) {
            return Some(leaf);
        }
        if short != session_id {
            if let Some(leaf) = ensure_leaf_in(&fb_provider, session_id, session_id, &tag, my_uid) {
                return Some(leaf);
            }
        }
    }
    None
}

/// Ensures an isolated, owner-only temporary directory exists for `(provider, session_id)`.
pub fn prepare(shared: &Shared, provider: &str, session_id: &str) -> Option<PathBuf> {
    let state = state_dir_of(shared);
    let fallback = state.join("tmp");
    prepare_with_uid(&primary_base(&state), &fallback, provider, session_id, &state, current_uid())
}

/// Sets `TMPDIR` (and `TEMP`/`TMP` on Windows) on `command` to `dir`.
pub fn apply_env(command: &mut Command, dir: &Path) {
    command.env("TMPDIR", dir);
    #[cfg(windows)]
    command.env("TEMP", dir).env("TMP", dir);
}

/// Prepares the session temporary directory and applies `TMPDIR` (and `TEMP`/`TMP` on Windows) to `command`.
pub fn apply(shared: &Shared, provider: &str, session_id: &str, command: &mut Command) -> Option<PathBuf> {
    let dir = prepare(shared, provider, session_id)?;
    apply_env(command, &dir);
    Some(dir)
}

fn remove_if_owned_marker(
    leaf: &Path,
    expected_session: Option<&str>,
    expected_tag: &str,
    is_live: Option<&dyn Fn(&str) -> bool>,
    my_uid: u32,
) -> bool {
    if !leaf_is_owned_dir(leaf, my_uid) {
        return false;
    }
    let Some((rec_id, rec_tag)) = read_marker(leaf, my_uid) else {
        return false;
    };
    if rec_tag != expected_tag {
        return false;
    }
    if let Some(wanted) = expected_session {
        if rec_id != wanted {
            return false;
        }
    }
    if let Some(live) = is_live {
        if live(&rec_id) {
            return false;
        }
    }
    std::fs::remove_dir_all(leaf).is_ok()
}

pub(crate) fn remove_session_in(
    base_tmp: &Path,
    fallback_root: &Path,
    state_dir: &Path,
    session_id: &str,
    my_uid: u32,
) -> usize {
    let Some(short) = short_session_name(session_id) else {
        return 0;
    };
    let tag = state_tag(state_dir);
    let mut removed = 0;
    for provider in PROVIDERS {
        let primary_root = base_tmp.join(provider);
        if check_existing_root(&primary_root, my_uid)
            && remove_if_owned_marker(&primary_root.join(&short), Some(session_id), &tag, None, my_uid)
        {
            removed += 1;
        }
        let fb_root = fallback_root.join(provider);
        if check_existing_root(&fb_root, my_uid) {
            if remove_if_owned_marker(&fb_root.join(&short), Some(session_id), &tag, None, my_uid) {
                removed += 1;
            }
            if short != session_id
                && remove_if_owned_marker(&fb_root.join(session_id), Some(session_id), &tag, None, my_uid)
            {
                removed += 1;
            }
        }
    }
    removed
}

/// Removes any Lico-created session temporary directory for `session_id` when the session is
/// permanently deleted (`session.purge` / failed start rollback). Never touches non-Lico paths.
pub fn remove_session(shared: &Shared, session_id: &str) {
    let state = state_dir_of(shared);
    let fallback = state.join("tmp");
    remove_session_in(&primary_base(&state), &fallback, &state, session_id, current_uid());
}

/// Pre-filters a directory entry name before calling `stat()` or opening `.lico-session`:
/// primary roots only ever hold `short_session_name` (`<= SHORT_LEN` valid session chars, no dots);
/// fallback roots may also hold full collision session IDs (`<= 64` valid session chars).
pub(crate) fn sweep_name_ok(name: &str, primary: bool) -> bool {
    valid_session_id(name) && (!primary || name.len() <= SHORT_LEN)
}

fn sweep_root(root: &Path, expected_tag: &str, is_live: &dyn Fn(&str) -> bool, my_uid: u32, primary: bool) -> usize {
    if !check_existing_root(root, my_uid) {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !sweep_name_ok(name_str, primary) {
            continue;
        }
        // Uses dirent d_type on Linux to skip regular files and symlinks without an extra stat().
        if !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        if remove_if_owned_marker(&entry.path(), None, expected_tag, Some(is_live), my_uid) {
            removed += 1;
        }
    }
    removed
}

pub(crate) fn sweep_orphans_in_with<F: Fn(&str) -> bool>(
    base_tmp: &Path,
    fallback_root: &Path,
    state_dir: &Path,
    is_live: F,
    my_uid: u32,
) -> usize {
    let tag = state_tag(state_dir);
    let mut removed = 0;
    for provider in PROVIDERS {
        removed += sweep_root(&base_tmp.join(provider), &tag, &is_live, my_uid, true);
        removed += sweep_root(&fallback_root.join(provider), &tag, &is_live, my_uid, false);
    }
    removed
}

#[cfg(test)]
pub(crate) fn sweep_orphans_in(
    base_tmp: &Path,
    fallback_root: &Path,
    state_dir: &Path,
    keep: &HashSet<String>,
    my_uid: u32,
) -> usize {
    sweep_orphans_in_with(base_tmp, fallback_root, state_dir, |id| keep.contains(id), my_uid)
}

/// On host startup, removes orphaned Lico-marked session temp directories belonging to `state_dir`
/// for which `is_live(session_id)` returns false. Intended to run asynchronously after `host.sock`
/// binds so large `/tmp/<provider>` directories never delay startup, while `is_live` re-checks live
/// sessions right before removal so sessions created after startup are never deleted.
pub fn sweep_orphans_with<F: Fn(&str) -> bool>(state_dir: &Path, is_live: F) {
    let fallback = state_dir.join("tmp");
    sweep_orphans_in_with(&primary_base(state_dir), &fallback, state_dir, is_live, current_uid());
}

/// Convenience wrapper for callers with a static set of session IDs to keep.
pub fn sweep_orphans(state_dir: &Path, keep: &HashSet<String>) {
    sweep_orphans_with(state_dir, |id| keep.contains(id));
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/session_tmp_tests.rs"]
mod tests;

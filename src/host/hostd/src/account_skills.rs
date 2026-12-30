//! Read-only global skills mirror for account-isolated sessions (`M34-P10`).
//!
//! Isolated accounts run with a private `HOME` (and `CLAUDE_CONFIG_DIR` / `CODEX_HOME` for Claude
//! and Codex), so providers cannot see the owner's global skills (`~/.agents/skills`,
//! `~/.gemini/config/skills`, `~/.gemini/antigravity-cli/skills`, `~/.gemini/skills`,
//! `~/.claude/skills`, `~/.codex/skills`). Raw symlinks are unsafe (a session following a symlink
//! can mutate the owner's original files) and require elevated privileges on Windows.
//!
//! Instead, Lico mirrors valid global skill directories (real directories containing a regular
//! `SKILL.md`) as read-only copies marked with `.lico-managed`:
//! - Regular files only: symlinks, FIFOs, sockets, devices, secret-shaped files, and oversized
//!   files are skipped; target parent components are checked against symlinks before writing.
//! - Unix permissions: `0o500` for mirrored directories and executable scripts (`scripts/*.sh`,
//!   `*.py`), `0o400` for non-executable files and `.lico-managed`.
//! - Windows permissions: `readonly` attribute on mirrored files plus `lico_os::restrict_private`
//!   owner-only NTFS DACLs.
//! - User-authored skills already present in an account home without `.lico-managed` (and
//!   provider-managed hidden entries such as Codex's `.system/`) are never overwritten or removed.

use lico_os::unix::fs::{DirBuilderExt, OpenOptionsExt};
#[cfg(unix)]
use lico_os::unix::fs::PermissionsExt;
use lico_util::flags::{O_NOFOLLOW, O_NONBLOCK};
use std::collections::BTreeSet;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};


pub const MANAGED_MARKER: &str = ".lico-managed";
const MANAGED_CONTENT: &[u8] = b"managed by lico account-skills\n";
const STAGE_PREFIX: &str = ".lico-skills-stage-";
const OLD_PREFIX: &str = ".lico-skills-old-";

pub const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
pub const MAX_SKILL_BYTES: u64 = 8 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_FILES_PER_SKILL: usize = 256;
pub const MAX_SKILLS_PER_ROOT: usize = 200;
pub const MAX_DEPTH: usize = 16;

const SKIP_DIRS: &[&str] = &[".git", "node_modules", "__pycache__", ".venv", "venv"];
const SECRET_EXACT: &[&str] = &[".netrc", ".npmrc", ".pypirc", ".pgpass", ".htpasswd", "auth.json", "id_rsa", "id_ed25519", "id_ecdsa", "id_dsa"];
const SECRET_EXTS: &[&str] = &[".key", ".pem", ".p12", ".pfx", ".jks", ".keystore", ".kdbx"];
const SECRET_WORDS: &[&str] = &["credential", "credentials", "secret", "secrets", "token", "tokens", "password", "passwords", "apikey", "privatekey"];

fn sync_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

pub(crate) fn owner_home() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("USERPROFILE")
            .filter(|v| !v.is_empty())
            .or_else(|| std::env::var_os("HOME").filter(|v| !v.is_empty()))
            .map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("HOME").filter(|v| !v.is_empty()).map(PathBuf::from)
    }
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Synchronizes global skills from the host owner's home into a local account's isolated home(s).
pub(crate) fn sync_account(account_home: &Path, provider_home: &Path, provider: &str) {
    let Some(owner) = owner_home() else { return };
    let owner_claude = env_path("CLAUDE_CONFIG_DIR");
    let owner_codex = env_path("CODEX_HOME");
    sync_account_from(&owner, owner_claude.as_deref(), owner_codex.as_deref(), account_home, provider_home, provider);
}

/// Core testable sync entry point: mirrors valid global skills from `owner_home` into the
/// provider's discovered roots under `account_home` / `provider_home`.
pub(crate) fn sync_account_from(
    owner_home: &Path,
    owner_claude_cfg: Option<&Path>,
    owner_codex_home: Option<&Path>,
    account_home: &Path,
    provider_home: &Path,
    provider: &str,
) {
    let _guard = sync_lock().lock().unwrap_or_else(|p| p.into_inner());
    let pairs = root_pairs(owner_home, owner_claude_cfg, owner_codex_home, account_home, provider_home, provider);
    let mut total_remaining = MAX_TOTAL_BYTES;
    for (src_root, dst_base, dst_rel) in pairs {
        sync_root(&src_root, &dst_base, &dst_rel, &mut total_remaining);
    }
}

/// Empirically verified global skill discovery roots per provider:
/// - `agy`: `$HOME/.agents/skills`, `$HOME/.gemini/config/skills`,
///   `$HOME/.gemini/antigravity-cli/skills`, `$HOME/.gemini/skills` (plus IDE/tilde parity roots
///   `.gemini/antigravity/skills` and `.claude/skills`).
/// - `claude`: `$CLAUDE_CONFIG_DIR/skills` (`provider_home/skills`), plus tilde parity roots
///   `$HOME/.claude/skills` and `$HOME/.agents/skills`.
/// - `codex`: `$HOME/.agents/skills` and `$CODEX_HOME/skills` (`provider_home/skills`), plus
///   tilde parity root `$HOME/.codex/skills`.
fn root_pairs(
    owner_home: &Path,
    owner_claude_cfg: Option<&Path>,
    owner_codex_home: Option<&Path>,
    account_home: &Path,
    provider_home: &Path,
    provider: &str,
) -> Vec<(PathBuf, PathBuf, PathBuf)> {
    let mut pairs = Vec::new();
    let home_pair = |rel: &str| (owner_home.join(rel), account_home.to_path_buf(), PathBuf::from(rel));
    match provider {
        "agy" => {
            for rel in [
                ".agents/skills",
                ".gemini/config/skills",
                ".gemini/antigravity-cli/skills",
                ".gemini/skills",
                ".gemini/antigravity/skills",
                ".claude/skills",
            ] {
                pairs.push(home_pair(rel));
            }
        }
        "claude" => {
            let claude_src = owner_claude_cfg.map(Path::to_path_buf).unwrap_or_else(|| owner_home.join(".claude")).join("skills");
            pairs.push((claude_src, provider_home.to_path_buf(), PathBuf::from("skills")));
            pairs.push(home_pair(".claude/skills"));
            pairs.push(home_pair(".agents/skills"));
        }
        "codex" => {
            pairs.push(home_pair(".agents/skills"));
            let codex_src = owner_codex_home.map(Path::to_path_buf).unwrap_or_else(|| owner_home.join(".codex")).join("skills");
            pairs.push((codex_src, provider_home.to_path_buf(), PathBuf::from("skills")));
            pairs.push(home_pair(".codex/skills"));
        }
        _ => {}
    }
    pairs
}

fn paths_overlap(a: &Path, b: &Path) -> bool {
    let a = lico_os::real_path(a).unwrap_or_else(|_| a.to_path_buf());
    let b = lico_os::real_path(b).unwrap_or_else(|_| b.to_path_buf());
    a == b || a.starts_with(&b) || b.starts_with(&a)
}

fn valid_skill_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && !name.starts_with('.')
        && name != "."
        && name != ".."
        && !name.contains('/')
        && !name.contains('\\')
        && !name.chars().any(char::is_control)
}

pub(crate) fn is_secret_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower == MANAGED_MARKER || lower == ".env" || lower.starts_with(".env.") {
        return true;
    }
    if SECRET_EXACT.contains(&lower.as_str()) {
        return true;
    }
    if SECRET_EXTS.iter().any(|ext| lower.ends_with(ext)) {
        return true;
    }
    if ["id_rsa.", "id_ed25519.", "id_ecdsa.", "id_dsa."].iter().any(|p| lower.starts_with(p)) {
        return true;
    }
    lower.split(['.', '_', '-']).any(|seg| SECRET_WORDS.contains(&seg))
}

/// Checks that no existing component of `rel` under `base` is a symlink or non-directory.
/// When `create` is true, creates missing components with mode `0o700` and owner-only ACLs.
fn resolve_safe_target_root(base: &Path, rel: &Path, create: bool) -> Option<PathBuf> {
    if !fs::symlink_metadata(base).is_ok_and(|m| m.file_type().is_dir()) {
        return None;
    }
    let mut cur = base.to_path_buf();
    for comp in rel.components() {
        let Component::Normal(part) = comp else { return None };
        cur.push(part);
        match fs::symlink_metadata(&cur) {
            Ok(meta) => {
                if !meta.file_type().is_dir() {
                    return None; // refuse symlink or non-dir
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                if !create {
                    return None;
                }
                DirBuilder::new().mode(0o700).create(&cur).ok()?;
                lico_os::restrict_private(&cur);
            }
            Err(_) => return None,
        }
    }
    Some(cur)
}

fn collect_source_skills(src_root: &Path) -> Vec<(String, PathBuf)> {
    let Ok(meta) = fs::symlink_metadata(src_root) else { return Vec::new() };
    if !meta.file_type().is_dir() {
        return Vec::new();
    }
    let Ok(rd) = fs::read_dir(src_root) else { return Vec::new() };
    let mut found = Vec::new();
    for entry in rd.flatten() {
        let Ok(name) = entry.file_name().into_string() else { continue };
        if !valid_skill_name(&name) {
            continue;
        }
        let path = entry.path();
        let Ok(smeta) = fs::symlink_metadata(&path) else { continue };
        if !smeta.file_type().is_dir() {
            continue; // skip symlinks and regular files
        }
        let skill_md = path.join("SKILL.md");
        let Ok(md_meta) = fs::symlink_metadata(&skill_md) else { continue };
        if !md_meta.file_type().is_file() || md_meta.len() > MAX_FILE_BYTES {
            continue;
        }
        found.push((name, path));
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found.truncate(MAX_SKILLS_PER_ROOT);
    found
}

fn is_managed_skill_dir(dir: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(dir) else { return false };
    if !meta.file_type().is_dir() {
        return false;
    }
    fs::symlink_metadata(dir.join(MANAGED_MARKER)).is_ok_and(|m| m.file_type().is_file())
}

fn sync_root(src_root: &Path, dst_base: &Path, dst_rel: &Path, total_remaining: &mut u64) {
    let planned_dst = dst_base.join(dst_rel);
    if paths_overlap(src_root, &planned_dst) {
        return;
    }
    let src_skills = collect_source_skills(src_root);
    let Some(dst_root) = resolve_safe_target_root(dst_base, dst_rel, !src_skills.is_empty()) else {
        return;
    };
    cleanup_temp_dirs(&dst_root);
    let wanted: BTreeSet<&str> = src_skills.iter().map(|(n, _)| n.as_str()).collect();
    remove_stale_managed(&dst_root, &wanted);
    for (name, src_skill) in &src_skills {
        if *total_remaining == 0 {
            break;
        }
        let dst_skill = dst_root.join(name);
        if fs::symlink_metadata(&dst_skill).is_ok() && !is_managed_skill_dir(&dst_skill) {
            continue; // preserve user-authored skill or non-managed entry
        }
        let _ = mirror_one_skill(src_skill, &dst_root, &dst_skill, total_remaining);
    }
}

fn cleanup_temp_dirs(dst_root: &Path) {
    let Ok(rd) = fs::read_dir(dst_root) else { return };
    for entry in rd.flatten() {
        let Ok(name) = entry.file_name().into_string() else { continue };
        if name.starts_with(STAGE_PREFIX) || name.starts_with(OLD_PREFIX) {
            remove_managed_dir(&entry.path());
        }
    }
}

fn remove_stale_managed(dst_root: &Path, wanted: &BTreeSet<&str>) {
    let Ok(rd) = fs::read_dir(dst_root) else { return };
    for entry in rd.flatten() {
        let Ok(name) = entry.file_name().into_string() else { continue };
        if name.starts_with('.') || wanted.contains(name.as_str()) {
            continue;
        }
        let path = entry.path();
        if is_managed_skill_dir(&path) {
            remove_managed_dir(&path);
        }
    }
}

struct CopyBudget {
    files_left: usize,
    skill_bytes_left: u64,
    total_bytes_left: u64,
}

fn mirror_one_skill(src_skill: &Path, dst_root: &Path, dst_skill: &Path, total_remaining: &mut u64) -> io::Result<()> {
    let stage = dst_root.join(format!("{STAGE_PREFIX}{}-{}", std::process::id(), lico_util::random::random_hex(6)));
    DirBuilder::new().mode(0o700).create(&stage)?;
    lico_os::restrict_private(&stage);

    let mut budget = CopyBudget {
        files_left: MAX_FILES_PER_SKILL,
        skill_bytes_left: MAX_SKILL_BYTES,
        total_bytes_left: *total_remaining,
    };
    let mut subdirs = Vec::new();
    let result = (|| -> io::Result<()> {
        copy_tree(src_skill, &stage, 0, &mut budget, &mut subdirs)?;
        if !fs::symlink_metadata(stage.join("SKILL.md")).is_ok_and(|m| m.file_type().is_file()) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "missing SKILL.md"));
        }
        write_readonly_file(&stage.join(MANAGED_MARKER), MANAGED_CONTENT, false)?;
        for dir in subdirs.into_iter().rev() {
            set_dir_readonly(&dir)?;
        }
        set_dir_readonly(&stage)?;
        swap_staged(&stage, dst_root, dst_skill)
    })();

    if result.is_ok() {
        *total_remaining = budget.total_bytes_left;
    } else {
        remove_managed_dir(&stage);
    }
    result
}

fn copy_tree(src: &Path, dst: &Path, depth: usize, budget: &mut CopyBudget, subdirs: &mut Vec<PathBuf>) -> io::Result<()> {
    if depth > MAX_DEPTH {
        return Ok(());
    }
    let Ok(rd) = fs::read_dir(src) else { return Ok(()) };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let Ok(name) = entry.file_name().into_string() else { continue };
        if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\\') {
            continue;
        }
        let src_path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&src_path) else { continue };
        let ft = meta.file_type();
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            if depth >= MAX_DEPTH || SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            let dst_dir = dst.join(&name);
            DirBuilder::new().mode(0o700).create(&dst_dir)?;
            lico_os::restrict_private(&dst_dir);
            subdirs.push(dst_dir.clone());
            copy_tree(&src_path, &dst_dir, depth + 1, budget, subdirs)?;
        } else if ft.is_file() {
            if is_secret_filename(&name) {
                continue;
            }
            if budget.files_left == 0 {
                continue;
            }
            let cap = MAX_FILE_BYTES.min(budget.skill_bytes_left).min(budget.total_bytes_left);
            if meta.len() > cap {
                continue;
            }
            if let Ok((bytes, executable)) = read_regular_bounded(&src_path, cap) {
                let len = bytes.len() as u64;
                if write_readonly_file(&dst.join(&name), &bytes, executable).is_ok() {
                    budget.files_left -= 1;
                    budget.skill_bytes_left -= len;
                    budget.total_bytes_left -= len;
                }
            }
        }
    }
    Ok(())
}

fn read_regular_bounded(path: &Path, max_bytes: u64) -> io::Result<(Vec<u8>, bool)> {
    let file = OpenOptions::new().read(true).custom_flags(O_NOFOLLOW | O_NONBLOCK).open(path)?;
    let meta = file.metadata()?;
    if !meta.file_type().is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a regular file"));
    }
    if meta.len() > max_bytes {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "file exceeds size cap"));
    }
    #[cfg(unix)]
    let executable = (meta.permissions().mode() & 0o111) != 0;
    #[cfg(not(unix))]
    let executable = false;

    let mut buf = Vec::with_capacity(meta.len() as usize);
    file.take(max_bytes + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > max_bytes {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "file grew beyond size cap"));
    }
    Ok((buf, executable))
}

fn write_readonly_file(path: &Path, bytes: &[u8], executable: bool) -> io::Result<()> {
    let mut out = OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?;
    out.write_all(bytes)?;
    out.flush()?;
    drop(out);
    set_file_readonly(path, executable)
}

fn swap_staged(stage: &Path, dst_root: &Path, dst_skill: &Path) -> io::Result<()> {
    if fs::symlink_metadata(dst_skill).is_ok() {
        let old = dst_root.join(format!("{OLD_PREFIX}{}-{}", std::process::id(), lico_util::random::random_hex(6)));
        if fs::rename(dst_skill, &old).is_ok() {
            if let Err(err) = fs::rename(stage, dst_skill) {
                let _ = fs::rename(&old, dst_skill);
                return Err(err);
            }
            remove_managed_dir(&old);
            return Ok(());
        }
        remove_managed_dir(dst_skill);
    }
    fs::rename(stage, dst_skill)
}

fn set_file_readonly(path: &Path, executable: bool) -> io::Result<()> {
    #[cfg(unix)]
    {
        let mode = if executable { 0o500 } else { 0o400 };
        fs::set_permissions(path, fs::Permissions::from_mode(mode))
    }
    #[cfg(windows)]
    {
        let _ = executable;
        let mut perms = fs::metadata(path)?.permissions();
        perms.set_readonly(true);
        fs::set_permissions(path, perms)?;
        lico_os::restrict_private(path);
        Ok(())
    }
}

fn set_dir_readonly(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        fs::set_permissions(path, fs::Permissions::from_mode(0o500))
    }
    #[cfg(windows)]
    {
        lico_os::restrict_private(path);
        Ok(())
    }
}

fn set_entry_writable(path: &Path, is_dir: bool) {
    #[cfg(unix)]
    {
        let mode = if is_dir { 0o700 } else { 0o600 };
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode));
    }
    #[cfg(windows)]
    {
        let _ = is_dir;
        if let Ok(mut perms) = fs::metadata(path).map(|m| m.permissions()) {
            perms.set_readonly(false);
            let _ = fs::set_permissions(path, perms);
        }
    }
}

/// Restores owner write permissions on directories and regular files under `path` without ever
/// following symlinks, so `remove_dir_all` can delete trees containing `0o500`/`0o400` mirrors.
pub(crate) fn make_removable(path: &Path) {
    make_removable_depth(path, 0);
}

fn make_removable_depth(path: &Path, depth: usize) {
    if depth > MAX_DEPTH + 8 {
        return;
    }
    let Ok(meta) = fs::symlink_metadata(path) else { return };
    let ft = meta.file_type();
    if ft.is_symlink() {
        return;
    }
    if ft.is_dir() {
        set_entry_writable(path, true);
        if let Ok(rd) = fs::read_dir(path) {
            for entry in rd.flatten() {
                make_removable_depth(&entry.path(), depth + 1);
            }
        }
    } else if ft.is_file() {
        set_entry_writable(path, false);
    }
}

fn remove_managed_dir(path: &Path) {
    let Ok(meta) = fs::symlink_metadata(path) else { return };
    if meta.file_type().is_symlink() {
        return;
    }
    make_removable(path);
    let _ = fs::remove_dir_all(path);
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/account_skills_tests.rs"]
mod tests;

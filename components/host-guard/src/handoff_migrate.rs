//! Migrating project handoff files (`<OLD>/.lico/doc/handoffs/` -> `<NEW>/.lico/doc/handoffs/`) and rewriting session
//! inbox `given` lists so `read_handoff` keeps working after a project moves.
//!
//! Never modifies or removes anything under `<OLD>`, never follows symlinks, preserves `0755`/`0700`/`0600` permissions
//! and `.gitignore`, skips byte-identical files for idempotency, and allocates the next `NNNNN_` prefix on name collision.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use lico_os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use lico_util::flags::O_NOFOLLOW;

use crate::project_file::{self, folder, number, GIVEN, IGNORE, MOST_GIVEN, NUMBERS, PLACE};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CopyReport {
    pub copied: usize,
    pub skipped: usize,
    pub renamed: usize,
    pub map: HashMap<PathBuf, PathBuf>,
}

fn handoffs_root(project: &Path) -> PathBuf {
    let mut p = project.to_path_buf();
    for seg in PLACE {
        p.push(seg);
    }
    p
}

fn is_real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_dir())
}

fn is_real_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file())
}

fn is_digits(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| b.is_ascii_digit())
}

fn walk_handoff_files(root: &Path) -> Vec<(String, String, String, String, PathBuf)> {
    let mut out = Vec::new();
    if !is_real_dir(root) {
        return out;
    }
    let Ok(months) = std::fs::read_dir(root) else { return out };
    for m_ent in months.flatten() {
        let m_name = m_ent.file_name().to_string_lossy().into_owned();
        let m_path = m_ent.path();
        if !is_digits(&m_name, 6) || !is_real_dir(&m_path) {
            continue;
        }
        let Ok(days) = std::fs::read_dir(&m_path) else { continue };
        for d_ent in days.flatten() {
            let d_name = d_ent.file_name().to_string_lossy().into_owned();
            let d_path = d_ent.path();
            if !is_digits(&d_name, 8) || !is_real_dir(&d_path) {
                continue;
            }
            let Ok(items) = std::fs::read_dir(&d_path) else { continue };
            for i_ent in items.flatten() {
                let i_name = i_ent.file_name().to_string_lossy().into_owned();
                let i_path = i_ent.path();
                if number(&i_name).is_none() || !is_real_dir(&i_path) {
                    continue;
                }
                let Ok(files) = std::fs::read_dir(&i_path) else { continue };
                for f_ent in files.flatten() {
                    let f_name = f_ent.file_name().to_string_lossy().into_owned();
                    let f_path = f_ent.path();
                    if f_name.starts_with('.') || !f_name.ends_with(".md") || !is_real_file(&f_path) {
                        continue;
                    }
                    out.push((m_name.clone(), d_name.clone(), i_name.clone(), f_name, f_path));
                }
            }
        }
    }
    out.sort();
    out
}

/// Counts plain `.md` handoff files under `<from>/.lico/doc/handoffs/` (for `dry_run` preview).
pub fn count_handoffs(from: &Path) -> usize {
    walk_handoff_files(&handoffs_root(from)).len()
}

/// Counts `(inboxes_with_matches, matching_entries)` across `<handoff_dir>/<sid>/given` pointing into `<from>/.lico/doc/handoffs/`.
pub fn count_given_entries(handoff_dir: &Path, from: &Path) -> (usize, usize) {
    let prefix = handoffs_root(from);
    let Ok(read) = std::fs::read_dir(handoff_dir) else { return (0, 0) };
    let (mut inboxes, mut entries) = (0usize, 0usize);
    for ent in read.flatten() {
        let name = ent.file_name().to_string_lossy().into_owned();
        let inbox = ent.path();
        if !lico_core::wire::valid_session_id(&name) || !is_real_dir(&inbox) {
            continue;
        }
        let hits = project_file::given(&inbox).into_iter().filter(|line| Path::new(line).starts_with(&prefix)).count();
        if hits > 0 {
            inboxes += 1;
            entries += hits;
        }
    }
    (inboxes, entries)
}

fn ensure_handoffs_base(project: &Path) -> std::io::Result<PathBuf> {
    let mut at = project.to_path_buf();
    for (n, name) in PLACE.into_iter().enumerate() {
        at.push(name);
        folder(&at, if n + 1 < PLACE.len() { 0o755 } else { 0o700 })?;
    }
    lico_os::restrict_private(&at);
    match std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(at.join(".gitignore")) {
        Ok(mut file) => file.write_all(IGNORE.as_bytes())?,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    Ok(at)
}

fn write_private_file(dest: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = dest.parent().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "no parent"))?;
    let tmp = parent.join(format!(".tmp-{}", lico_util::random::random_hex(8)));
    let res = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .and_then(|mut f| {
            f.write_all(bytes)?;
            f.sync_all()
        })
        .and_then(|()| std::fs::rename(&tmp, dest));
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// Copies handoff files from `<from>/.lico/doc/handoffs/` into `<to>/.lico/doc/handoffs/` non-destructively and idempotently.
pub fn copy_handoffs(from: &Path, to: &Path) -> std::io::Result<CopyReport> {
    let mut report = CopyReport::default();
    let files = walk_handoff_files(&handoffs_root(from));
    if files.is_empty() {
        return Ok(report);
    }
    let dst_base = ensure_handoffs_base(to)?;
    let _one = NUMBERS.lock().unwrap_or_else(|e| e.into_inner());
    for (month, day, item_dir, file_name, src_path) in files {
        let bytes = std::fs::read(&src_path)?;
        let m_dst = dst_base.join(&month);
        folder(&m_dst, 0o700)?;
        lico_os::restrict_private(&m_dst);
        let d_dst = m_dst.join(&day);
        folder(&d_dst, 0o700)?;
        lico_os::restrict_private(&d_dst);

        let preferred_dir = d_dst.join(&item_dir);
        let preferred_file = preferred_dir.join(&file_name);
        if is_real_file(&preferred_file) {
            if std::fs::read(&preferred_file).is_ok_and(|existing| existing == bytes) {
                report.skipped += 1;
                report.map.insert(src_path, preferred_file);
                continue;
            }
            // Same day & numbered folder holds a different file: first check sibling `NNNNN_<title>` dirs for an identical copy (idempotent re-run).
            let title_part = item_dir.split_once('_').map_or("session", |(_, t)| t);
            let suffix = format!("_{title_part}");
            let mut existing_match = None;
            let mut last = 0u32;
            for ent in std::fs::read_dir(&d_dst)?.flatten() {
                let name = ent.file_name().to_string_lossy().into_owned();
                if let Some(n) = number(&name) {
                    last = last.max(n);
                }
                if existing_match.is_none() && name.ends_with(&suffix) && is_real_dir(&ent.path()) {
                    let cand = ent.path().join(&file_name);
                    if is_real_file(&cand) && std::fs::read(&cand).is_ok_and(|b| b == bytes) {
                        existing_match = Some(cand);
                    }
                }
            }
            if let Some(matched) = existing_match {
                report.skipped += 1;
                report.map.insert(src_path, matched);
                continue;
            }
            let next_dir = d_dst.join(format!("{:05}_{title_part}", last + 1));
            std::fs::DirBuilder::new().mode(0o700).create(&next_dir)?;
            lico_os::restrict_private(&next_dir);
            let next_file = next_dir.join(&file_name);
            write_private_file(&next_file, &bytes)?;
            report.copied += 1;
            report.renamed += 1;
            report.map.insert(src_path, next_file);
        } else {
            folder(&preferred_dir, 0o700)?;
            lico_os::restrict_private(&preferred_dir);
            write_private_file(&preferred_file, &bytes)?;
            report.copied += 1;
            report.map.insert(src_path, preferred_file);
        }
    }
    Ok(report)
}

/// Rewrites `<handoff_dir>/<sid>/given` across all session inboxes from old handoff paths to their new paths under `<to>`.
/// Returns `(inboxes_updated, entries_rewritten)`.
pub fn rewrite_inboxes(handoff_dir: &Path, from: &Path, to: &Path, map: &HashMap<PathBuf, PathBuf>) -> std::io::Result<(usize, usize)> {
    let old_prefix = handoffs_root(from);
    let new_prefix = handoffs_root(to);
    let Ok(read) = std::fs::read_dir(handoff_dir) else { return Ok((0, 0)) };
    let _one = NUMBERS.lock().unwrap_or_else(|e| e.into_inner());
    let (mut inboxes_updated, mut entries_rewritten) = (0usize, 0usize);
    for ent in read.flatten() {
        let name = ent.file_name().to_string_lossy().into_owned();
        let inbox = ent.path();
        if !lico_core::wire::valid_session_id(&name) || !is_real_dir(&inbox) {
            continue;
        }
        let given_path = inbox.join(GIVEN);
        if !is_real_file(&given_path) {
            continue;
        }
        let current = project_file::given(&inbox);
        let mut changed = false;
        let mut out = Vec::with_capacity(current.len());
        let mut seen = HashSet::new();
        for line in current {
            let p = Path::new(&line);
            let mapped = if let Some(dst) = map.get(p) {
                dst.to_str().map(str::to_string)
            } else if let Ok(rel) = p.strip_prefix(&old_prefix) {
                let cand = new_prefix.join(rel);
                if is_real_file(&cand) { cand.to_str().map(str::to_string) } else { None }
            } else {
                None
            };
            let next_line = match mapped {
                Some(new_str) if new_str != line => {
                    changed = true;
                    entries_rewritten += 1;
                    new_str
                }
                _ => line,
            };
            if seen.insert(next_line.clone()) {
                out.push(next_line);
            } else {
                changed = true;
            }
        }
        if changed {
            let start = out.len().saturating_sub(MOST_GIVEN);
            let body = if out[start..].is_empty() { String::new() } else { out[start..].join("\n") + "\n" };
            let next = inbox.join(format!(".{GIVEN}-{}", lico_util::random::random_hex(8)));
            let written = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&next)
                .and_then(|mut f| {
                    f.write_all(body.as_bytes())?;
                    f.sync_all()
                })
                .and_then(|()| std::fs::rename(&next, &given_path));
            if let Err(e) = written {
                let _ = std::fs::remove_file(&next);
                return Err(e);
            }
            inboxes_updated += 1;
        }
    }
    Ok((inboxes_updated, entries_rewritten))
}

#[cfg(test)]
#[path = "../../../tests/components/host-guard/unit/handoff_migrate_tests.rs"]
mod tests;

fn files_equal(a: &Path, b: &Path) -> bool {
    let (Ok(mut fa), Ok(mut fb)) = (
        std::fs::OpenOptions::new().read(true).custom_flags(O_NOFOLLOW).open(a),
        std::fs::OpenOptions::new().read(true).custom_flags(O_NOFOLLOW).open(b),
    ) else {
        return false;
    };
    let (Ok(ma), Ok(mb)) = (fa.metadata(), fb.metadata()) else { return false };
    if ma.len() != mb.len() {
        return false;
    }
    let (mut ba, mut bb) = ([0u8; 65536], [0u8; 65536]);
    loop {
        let Ok(na) = fa.read(&mut ba) else { return false };
        if na == 0 {
            return true;
        }
        if fb.read_exact(&mut bb[..na]).is_err() || ba[..na] != bb[..na] {
            return false;
        }
    }
}

/// Copies `<from>/.lico/images/` verbatim into `<to>/.lico/images/` non-destructively and idempotently,
/// skipping `.thumbs/`, `.remote/`, hidden files, and symlinks while enforcing `0700`/`0600`/`O_NOFOLLOW`.
pub fn copy_images(from: &Path, to: &Path) -> std::io::Result<usize> {
    let src_dir = from.join(".lico").join("images");
    if !is_real_dir(&src_dir) {
        return Ok(0);
    }
    let mut entries: Vec<(String, PathBuf)> = Vec::new();
    for ent in std::fs::read_dir(&src_dir)?.flatten() {
        let name = ent.file_name().to_string_lossy().into_owned();
        let path = ent.path();
        if name.starts_with('.') || !is_real_file(&path) {
            continue;
        }
        entries.push((name, path));
    }
    if entries.is_empty() {
        return Ok(0);
    }
    entries.sort();
    let dst_dir = to.join(".lico").join("images");
    crate::project_images::ensure_images_dir(&dst_dir)?;
    let mut copied = 0usize;
    for (name, src_path) in entries {
        let dst_path = dst_dir.join(&name);
        if std::fs::symlink_metadata(&dst_path).is_ok() {
            if is_real_file(&dst_path) && files_equal(&src_path, &dst_path) {
                continue;
            }
            continue; // never overwrite existing file or symlink at destination
        }
        let mut src = std::fs::OpenOptions::new().read(true).custom_flags(O_NOFOLLOW).open(&src_path)?;
        let tmp = dst_dir.join(format!(".tmp-mig-{}", lico_util::random::random_hex(8)));
        let res = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(O_NOFOLLOW)
            .open(&tmp)
            .and_then(|mut dst| {
                let _ = dst.set_permissions(std::fs::Permissions::from_mode(0o600));
                std::io::copy(&mut src, &mut dst)?;
                dst.sync_all()
            })
            .and_then(|()| std::fs::rename(&tmp, &dst_path));
        if let Err(e) = res {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        copied += 1;
    }
    Ok(copied)
}

//! On-demand working-directory listing and bounded regular-file preview (`M04-P04`).
//!
//! Reads a chosen directory or regular UTF-8 file strictly once per explicit call (`folder.list`, `folder.read`),
//! never installing `inotify` watchers or background polling timers. Reuses `folder_check::check_folder` so host state,
//! credentials, logs, and scratch roots are refused, and opens regular files with `O_NOFOLLOW | O_NONBLOCK` plus `fstat`.

use std::io::{Read, Write};
use lico_os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};

use serde_json::{json, Value};

use lico_core::core::{Reply, Shared};
use lico_util::flags::{O_NOFOLLOW, O_NONBLOCK};
use lico_util::random::random_hex;
use lico_core::session::obj;

pub const MAX_ENTRIES: usize = 10_000;
pub const MAX_PREVIEW_BYTES: usize = 64 * 1024;

struct EntryItem {
    name: String,
    kind: &'static str,
    size: u64,
    is_html: bool,
    external: bool,
    modified: Option<u64>,
}

/// When it was changed, in unix seconds; none when the file system does not say or it was before 1970.
fn modified(meta: &std::fs::Metadata) -> Option<u64> {
    meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs())
}

pub fn is_html_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".html") || lower.ends_with(".htm")
}

/// Returns `true` when a regular file name belongs to a web, document, image, media, archive, database, or native-binary
/// family that should open in the operating system's default application (`xdg-open`) rather than the text viewer.
pub fn uses_system_opener(name: &str) -> bool {
    let Some((_, ext)) = name.rsplit_once('.') else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "html"
            | "htm"
            | "xhtml"
            | "pdf"
            | "epub"
            | "rtf"
            | "pptx"
            | "ppt"
            | "docx"
            | "doc"
            | "xlsx"
            | "xls"
            | "odt"
            | "ods"
            | "odp"
            | "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "svg"
            | "bmp"
            | "ico"
            | "tiff"
            | "tif"
            | "avif"
            | "heic"
            | "mp3"
            | "wav"
            | "ogg"
            | "flac"
            | "m4a"
            | "aac"
            | "mp4"
            | "webm"
            | "mkv"
            | "mov"
            | "avi"
            | "zip"
            | "tar"
            | "gz"
            | "tgz"
            | "bz2"
            | "xz"
            | "zst"
            | "7z"
            | "rar"
            | "sqlite"
            | "sqlite3"
            | "db"
            | "parquet"
            | "wasm"
            | "so"
            | "dylib"
            | "dll"
            | "exe"
            | "dmg"
            | "deb"
            | "rpm"
            | "appimage"
    )
}

/// Lists one directory on demand: directories first, then files/symlinks in case-insensitive name order.
/// Dot-prefixed entries (`.git`, `.env`, etc.) are hidden by default (`show_hidden = false`), and `.` / `..` are never listed.
pub fn folder_list(shared: &Shared, cwd: &str, show_hidden: bool) -> Reply {
    let canon = crate::folder_check::check_folder(shared, cwd)?;
    let canon_path = Path::new(&canon);
    let parent = canon_path
        .parent()
        .and_then(|p| p.to_str())
        .filter(|s| !s.is_empty() && *s != canon)
        .and_then(|s| crate::folder_check::check_folder(shared, s).ok());

    let iter = std::fs::read_dir(canon_path).map_err(|_| "folder_unreadable")?;
    let mut items: Vec<EntryItem> = Vec::new();
    for entry in iter.flatten() {
        let Ok(name) = entry.file_name().into_string() else { continue };
        if name.is_empty()
            || name == "."
            || name == ".."
            || (!show_hidden && name.starts_with('.'))
            || name.chars().count() > 255
            || name.chars().any(lico_util::shape::refused_char)
        {
            continue;
        }
        let Ok(ft) = entry.file_type() else { continue };
        let mut changed = None;
        let (kind, size, is_html, external) = if ft.is_symlink() {
            match Ok(entry.path()).and_then(|at| if lico_reach::answers(&at, lico_reach::GLANCE) { std::fs::metadata(at) } else { Err(std::io::ErrorKind::TimedOut.into()) }) {
                Ok(tmeta) if tmeta.is_dir() => {
                    changed = modified(&tmeta);
                    ("dir", 0, false, false)
                }
                Ok(tmeta) if tmeta.is_file() => {
                    changed = modified(&tmeta);
                    let link_t = std::fs::read_link(entry.path()).ok();
                    let tname = link_t.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str()).unwrap_or("");
                    (
                        "file",
                        tmeta.len(),
                        is_html_name(&name) || is_html_name(tname),
                        uses_system_opener(&name) || uses_system_opener(tname),
                    )
                }
                _ => ("link", 0, false, false),
            }
        } else if ft.is_dir() {
            changed = entry.metadata().ok().as_ref().and_then(modified);
            ("dir", 0, false, false)
        } else if ft.is_file() {
            let meta = entry.metadata().ok();
            changed = meta.as_ref().and_then(modified);
            ("file", meta.map_or(0, |m| m.len()), is_html_name(&name), uses_system_opener(&name))
        } else {
            continue;
        };
        items.push(EntryItem { name, kind, size, is_html, external, modified: changed });
    }

    items.sort_by(|a, b| {
        let da = u8::from(a.kind != "dir");
        let db = u8::from(b.kind != "dir");
        da.cmp(&db)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });

    let truncated = items.len() > MAX_ENTRIES;
    items.truncate(MAX_ENTRIES);
    let entries: Vec<Value> = items
        .into_iter()
        .map(|e| {
            let mut entry = json!({"name": e.name, "kind": e.kind, "size": e.size, "is_html": e.is_html, "external": e.external});
            if let Some(at) = e.modified {
                entry["modified"] = json!(at);
            }
            entry
        })
        .collect();

    Ok(obj(json!({
        "cwd": canon,
        "parent": parent,
        "entries": entries,
        "truncated": truncated,
        "show_hidden": show_hidden,
    })))
}

pub fn decode_utf8_preview(raw: &[u8], truncated: bool) -> Option<&str> {
    if raw.contains(&0) {
        return None;
    }
    match std::str::from_utf8(raw) {
        Ok(s) => Some(s),
        Err(e) if truncated && e.error_len().is_none() => std::str::from_utf8(&raw[..e.valid_up_to()]).ok(),
        Err(_) => None,
    }
}

pub fn sanitize_preview_text(raw_str: &str) -> String {
    let lf = raw_str.replace("\r\n", "\n").replace('\r', "\n");
    lf.chars()
        .filter(|&c| c == '\n' || c == '\t' || !lico_util::shape::refused_char(c))
        .collect()
}

/// Reads at most `64 KiB` of a regular file (following symlinks whose resolved target is an allowed regular file,
/// while refusing protected private state roots, directories, broken links, and special files).
pub fn folder_read(shared: &Shared, path: &str) -> Reply {
    if !lico_util::shape::valid_path_shape(path) {
        return Err("bad_request");
    }
    let p = Path::new(path);
    if !p.is_absolute() {
        return Err("folder_not_absolute");
    }
    if path == "/" || path.ends_with('/') {
        if let Err(code @ "folder_protected") = crate::folder_check::check_folder(shared, path) {
            return Err(code);
        }
        return Err("file_not_regular");
    }
    let Some(name) = p
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty() && *n != "." && *n != ".." && n.chars().count() <= 255 && !n.chars().any(lico_util::shape::refused_char))
    else {
        return Err("file_not_regular");
    };
    let Some(raw_parent) = p.parent().and_then(|d| d.to_str()) else {
        return Err("file_not_regular");
    };
    let parent_arg = if raw_parent.is_empty() { "/" } else { raw_parent };
    let canon_parent = crate::folder_check::check_folder(shared, parent_arg)?;
    let target = Path::new(&canon_parent).join(name);
    let Some(full_str) = target.to_str().filter(|s| lico_util::shape::valid_path_shape(s)).map(str::to_string) else {
        return Err("bad_request");
    };

    let lmeta = std::fs::symlink_metadata(&target).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "file_missing"
        } else {
            "file_unreadable"
        }
    })?;
    let open_path = if lmeta.file_type().is_symlink() {
        let resolved = lico_os::real_path(&target).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                "file_missing"
            } else {
                "file_unreadable"
            }
        })?;
        let Some(res_str) = resolved.to_str().filter(|s| lico_util::shape::valid_path_shape(s)) else {
            return Err("file_unreadable");
        };
        let res_parent = resolved.parent().and_then(|d| d.to_str()).unwrap_or("/");
        let res_parent_arg = if res_parent.is_empty() { "/" } else { res_parent };
        crate::folder_check::check_folder(shared, res_parent_arg)?;
        let rmeta = std::fs::symlink_metadata(&resolved).map_err(|_| "file_unreadable")?;
        if !rmeta.file_type().is_file() {
            if rmeta.file_type().is_dir() {
                if let Err(code @ "folder_protected") = crate::folder_check::check_folder(shared, res_str) {
                    return Err(code);
                }
            }
            return Err("file_not_regular");
        }
        resolved
    } else if !lmeta.file_type().is_file() {
        if lmeta.file_type().is_dir() {
            if let Err(code @ "folder_protected") = crate::folder_check::check_folder(shared, &full_str) {
                return Err(code);
            }
        }
        return Err("file_not_regular");
    } else {
        target
    };

    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(O_NOFOLLOW | O_NONBLOCK)
        .open(&open_path)
        .map_err(|_| "file_unreadable")?;
    let fd_meta = file.metadata().map_err(|_| "file_unreadable")?;
    if !fd_meta.is_file() {
        return Err("file_not_regular");
    }

    let mut raw = Vec::new();
    file.take((MAX_PREVIEW_BYTES + 1) as u64)
        .read_to_end(&mut raw)
        .map_err(|_| "file_unreadable")?;
    let truncated = raw.len() > MAX_PREVIEW_BYTES;
    if truncated {
        raw.truncate(MAX_PREVIEW_BYTES);
    }

    let Some(decoded) = decode_utf8_preview(&raw, truncated) else {
        return Ok(obj(json!({
            "path": full_str,
            "cwd": canon_parent,
            "name": name,
            "size": fd_meta.len(),
            "binary": true,
            "truncated": false,
            "text": "",
        })));
    };
    let clean = sanitize_preview_text(decoded);
    Ok(obj(json!({
        "path": full_str,
        "cwd": canon_parent,
        "name": name,
        "size": fd_meta.len(),
        "mtime": modified(&fd_meta),
        "binary": false,
        "truncated": truncated,
        "text": clean,
    })))
}

struct TempGuard(Option<PathBuf>);

impl TempGuard {
    fn disarm(&mut self) {
        self.0 = None;
    }
}

impl Drop for TempGuard {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn valid_entry_name(name: &str) -> bool {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.chars().count() > 255
        || name.contains('/')
        || name.contains('\\')
        || name.chars().any(lico_util::shape::refused_char)
    {
        return false;
    }
    let mut comps = Path::new(name).components();
    matches!(comps.next(), Some(Component::Normal(_))) && comps.next().is_none()
}

fn create_temp_in(dir: &Path, mode: u32) -> Result<(PathBuf, std::fs::File), &'static str> {
    let pid = std::process::id();
    for _ in 0..16 {
        let candidate = dir.join(format!(".lico-write-{pid}-{}.tmp", random_hex(6)));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(O_NOFOLLOW | O_NONBLOCK)
            .mode(mode)
            .open(&candidate)
        {
            Ok(file) => return Ok((candidate, file)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err("write_failed"),
        }
    }
    Err("write_failed")
}

/// Atomically replaces an existing regular UTF-8 file inside `folder` (no symlinks, no traversal,
/// bounded by `MAX_PREVIEW_BYTES`, NUL rejected, optional `expected_mtime` guard, preserves Unix mode).
pub fn write_file(folder: &Path, name: &str, content: &str, expected_mtime: Option<u64>) -> Result<Value, &'static str> {
    if !folder.to_str().is_some_and(lico_util::shape::valid_path_shape) {
        return Err("bad_request");
    }
    if !folder.is_absolute() {
        return Err("folder_not_absolute");
    }
    if !valid_entry_name(name) {
        return Err("bad_request");
    }
    if content.len() > MAX_PREVIEW_BYTES {
        return Err("too_large");
    }
    if content.as_bytes().contains(&0) {
        return Err("invalid_content");
    }
    if !lico_reach::answers(folder, lico_reach::PATIENCE) {
        return Err(lico_reach::SILENT);
    }
    let canon_folder = lico_os::real_path(folder).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "folder_missing"
        } else {
            "folder_unreadable"
        }
    })?;
    if !canon_folder.is_dir() {
        return Err("folder_not_directory");
    }
    if std::fs::read_dir(&canon_folder).is_err() {
        return Err("folder_unreadable");
    }

    let target = canon_folder.join(name);
    let lmeta = std::fs::symlink_metadata(&target).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "file_missing"
        } else {
            "file_unreadable"
        }
    })?;
    if !lmeta.file_type().is_file() {
        return Err("file_not_regular");
    }
    let resolved = lico_os::real_path(&target).map_err(|_| "file_unreadable")?;
    if resolved.parent() != Some(canon_folder.as_path()) || resolved.file_name().and_then(|n| n.to_str()) != Some(name) {
        return Err("file_not_regular");
    }
    let Some(resolved_str) = resolved.to_str().filter(|s| lico_util::shape::valid_path_shape(s)).map(str::to_string) else {
        return Err("bad_request");
    };
    if let Some(exp) = expected_mtime {
        if modified(&lmeta) != Some(exp) {
            return Err("modified_externally");
        }
    }

    let mode = lmeta.permissions().mode() & 0o7777;
    let (tmp_path, mut tmp_file) = create_temp_in(&canon_folder, mode)?;
    let mut guard = TempGuard(Some(tmp_path.clone()));
    tmp_file.write_all(content.as_bytes()).map_err(|_| "write_failed")?;
    tmp_file.set_permissions(std::fs::Permissions::from_mode(mode)).map_err(|_| "write_failed")?;
    tmp_file.sync_all().map_err(|_| "write_failed")?;
    let new_mtime = tmp_file.metadata().ok().as_ref().and_then(modified).unwrap_or(0);
    drop(tmp_file);
    std::fs::rename(&tmp_path, &target).map_err(|_| "write_failed")?;
    guard.disarm();

    Ok(json!({
        "ok": true,
        "path": resolved_str,
        "size": content.len(),
        "mtime": new_mtime,
    }))
}

/// Host-guarded wrapper for `folder.write`: enforces `folder_check::check_folder` (rejecting protected
/// host state roots) and strips `"ok"` so `ipc::reply_fields` preserves canonical integer `"ok": 1`.
pub fn folder_write(shared: &Shared, folder: &str, name: &str, content: &str, expected_mtime: Option<u64>) -> Reply {
    let canon = crate::folder_check::check_folder(shared, folder)?;
    let mut map = obj(write_file(Path::new(&canon), name, content, expected_mtime)?);
    map.remove("ok");
    Ok(map)
}

#[cfg(test)]
#[path = "../../../tests/components/host-fs/unit/fsview__tests.rs"]
mod tests;

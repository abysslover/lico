//! The folders of that computer: what is in one, the beginning of a file, and whether a folder can be worked in. The folder of Lico's accounts is refused.

use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::paths::{expanded, open_regular, protected, real, text};

/// The folder as it is, every link followed, when it is one and may be shown.
fn folder(raw: &str) -> Result<PathBuf, &'static str> {
    let path = expanded(raw);
    if std::fs::metadata(&path).is_err() {
        return Err("folder_missing");
    }
    let canon = real(&path);
    match std::fs::metadata(&canon) {
        Err(_) => Err("folder_missing"),
        Ok(meta) if !meta.is_dir() => Err("folder_not_directory"),
        Ok(_) if protected(&canon) => Err("folder_protected"),
        Ok(_) => Ok(canon),
    }
}

pub fn checked(raw: &str) -> Result<String, &'static str> {
    let canon = folder(raw)?;
    std::fs::read_dir(&canon).map_err(|_| "folder_unreadable")?;
    text(&canon).map(str::to_string).ok_or("folder_unreadable")
}

pub fn list(raw: &str, hidden: bool) -> Result<Value, &'static str> {
    let canon = folder(raw)?;
    let mut items = Vec::new();
    for entry in std::fs::read_dir(&canon).map_err(|_| "folder_unreadable")?.flatten() {
        let Ok(name) = entry.file_name().into_string() else { continue };
        if (!hidden && name.starts_with('.')) || name.chars().count() > 255 {
            continue;
        }
        let Ok(kind) = entry.file_type() else { continue };
        // a link is shown as what it leads to; one that leads nowhere, or to no file and no folder, is a link
        let meta = if kind.is_symlink() { std::fs::metadata(entry.path()) } else { entry.metadata() };
        items.push(match meta {
            Ok(m) if m.is_dir() => json!([name, "dir", 0, m.mtime()]),
            Ok(m) if m.is_file() => json!([name, "file", m.len(), m.mtime()]),
            _ if kind.is_symlink() => json!([name, "link", 0]),
            _ => continue,
        });
    }
    let parent = canon.parent().and_then(text);
    Ok(json!({"cwd": text(&canon).ok_or("folder_unreadable")?, "parent": parent, "items": items}))
}

pub fn read(raw: &str, most: usize) -> Result<Value, &'static str> {
    let path = expanded(raw);
    let (Some(above), Some(name)) = (path.parent(), path.file_name()) else { return Err("file_not_regular") };
    let above = folder(above.to_str().ok_or("folder_unreadable")?)?;
    let target = above.join(name);
    let gone = |e: std::io::Error| if e.kind() == std::io::ErrorKind::NotFound { "file_missing" } else { "file_unreadable" };
    let mut open = target.clone();
    let mut meta = std::fs::symlink_metadata(&target).map_err(gone)?;
    if meta.file_type().is_symlink() {
        open = real(&target);
        meta = std::fs::symlink_metadata(&open).map_err(gone)?;
    }
    if protected(&open) {
        return Err("folder_protected");
    }
    if !meta.is_file() {
        return Err("file_not_regular");
    }
    let (file, meta) = open_regular(&open).map_err(|_| "file_unreadable")?.ok_or("file_not_regular")?;
    let mut data = Vec::new();
    file.take(most as u64 + 1).read_to_end(&mut data).map_err(|_| "file_unreadable")?;
    let said = |p: &Path| text(p).map(str::to_string).ok_or("file_unreadable");
    Ok(json!({"path": said(&target)?, "cwd": said(&above)?, "size": meta.len(), "hex": lico_util::hex::hex(&data)}))
}

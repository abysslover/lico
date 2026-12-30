//! Persistent project-local storage for pasted and dropped chat images (`<project>/.lico/images/image_00000001.<ext>`).
//!
//! Originals are stored byte-for-byte with zero forced downscaling (bounded only by disk space). Every directory below `.lico` is `0700` (`restrict_private`), every file is `0600`
//! (`O_NOFOLLOW`), and `.lico/images/.gitignore` keeps images out of Git without touching project files. Non-project sessions (scratch/Bot/`$HOME`) fall back to `<state>/images/<session>/`,
//! and SSH sessions keep a local mirror under `<state>/images/ssh/<host>/<session>/` for instant GUI hover previews alongside remote upload helpers.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use lico_os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use lico_util::flags::{O_NOFOLLOW, O_NONBLOCK};

/// Folders from a project root down to the image store.
pub const PLACE: [&str; 2] = [".lico", "images"];
/// Sidecar thumbnail directory inside an image store.
pub const THUMBS_DIR: &str = ".thumbs";
/// Sidecar directory inside an SSH local mirror caching uploaded remote paths.
pub const REMOTE_DIR: &str = ".remote";
/// Inline token prefix and exact byte length (`[image_00000001]`).
pub const TOKEN_PREFIX: &str = "[image_";
pub const TOKEN_LEN: usize = 16;
/// Highest 8-digit sequence number.
pub const MAX_IMAGE_ID: u32 = 99_999_999;
/// Extensions checked when resolving `[image_NNNNNNNN]` on disk.
pub const SUPPORTED_EXTS: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];
const COPY_BUF: usize = 64 * 1024;
const IGNORE: &str = "# Lico keeps pasted and dropped chat images here. It stays on this computer: Git leaves out this folder.\n*\n";

static ALLOC_LOCK: OnceLock<Mutex<HashMap<PathBuf, u32>>> = OnceLock::new();

fn alloc_table() -> &'static Mutex<HashMap<PathBuf, u32>> {
    ALLOC_LOCK.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Metadata of an image committed to an image store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedImage {
    pub id: u32,
    pub token: String,
    pub path: PathBuf,
    pub ext: &'static str,
    pub size: u64,
}

/// A parsed `[image_NNNNNNNN]` token byte span inside a text string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TokenSpan {
    pub start: usize,
    pub end: usize,
    pub id: u32,
}

fn invalid(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, what.to_string())
}

fn invalid_data(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

fn safe_segment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(64));
    for c in raw.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
            out.push(c);
        } else {
            out.push('_');
        }
        if out.len() >= 64 {
            break;
        }
    }
    let trimmed = out.trim_matches('.');
    if trimmed.is_empty() { "default".into() } else { trimmed.into() }
}

/// Formats a numeric image ID into its canonical 16-byte inline token (`[image_00000001]`).
pub fn format_token(id: u32) -> String {
    format!("[image_{id:08}]")
}

/// Canonical filename stem (`image_00000001`).
pub fn format_stem(id: u32) -> String {
    format!("image_{id:08}")
}

/// Detects the canonical extension from the first 12+ image magic bytes (zero pixel decoding, no dimension cap).
pub fn detect_ext(head: &[u8]) -> Option<&'static str> {
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if head.len() >= 12 && head.starts_with(b"RIFF") && &head[8..12] == b"WEBP" {
        Some("webp")
    } else if head.starts_with(b"GIF87a") || head.starts_with(b"GIF89a") {
        Some("gif")
    } else {
        None
    }
}

/// Media type for a canonical image extension.
pub fn mime_for_ext(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "application/octet-stream",
    }
}

/// Project-local `.lico/images` directory when the session belongs to a project (worktrees share their repository root).
pub fn project_images_dir(cwd: Option<&str>, repository: Option<&str>) -> Option<PathBuf> {
    let project = crate::project_file::project_of(cwd, repository)?;
    Some(project.join(PLACE[0]).join(PLACE[1]))
}

/// Derives the Lico state folder from the host `handoff_dir` (same rule as `pasted::pasted_dir`).
pub fn state_dir_from_handoff(handoff_dir: &Path) -> PathBuf {
    handoff_dir.parent().unwrap_or(Path::new(".")).to_path_buf()
}

/// Local image store directory for a session:
/// - SSH session: `<state_dir>/images/ssh/<ssh_host>/<session_id>` (local mirror for instant hover preview)
/// - Project session: `<project>/.lico/images`
/// - Scratch / Bot / `$HOME`: `<state_dir>/images/<session_id>`
pub fn session_images_dir(state_dir: &Path, session_id: &str, cwd: Option<&str>, repository: Option<&str>, ssh_host: Option<&str>) -> PathBuf {
    if let Some(host) = ssh_host.filter(|h| !h.is_empty()) {
        return state_dir.join("images").join("ssh").join(safe_segment(host)).join(safe_segment(session_id));
    }
    if let Some(dir) = project_images_dir(cwd, repository) {
        return dir;
    }
    state_dir.join("images").join(safe_segment(session_id))
}

/// Remote `.lico/images` directory path on an SSH host (`<remote_project>/.lico/images`).
pub fn remote_images_dir(remote_cwd: Option<&str>, remote_repo: Option<&str>) -> Option<String> {
    let base = remote_repo.filter(|s| !s.is_empty()).or_else(|| remote_cwd.filter(|s| !s.is_empty()))?;
    if !base.starts_with('/') || base.contains(['\0', '\n', '\r']) {
        return None;
    }
    let clean = base.trim_end_matches('/');
    if clean.is_empty() {
        return None;
    }
    Some(format!("{clean}/.lico/images"))
}

/// Remote image file path helper (`<remote_project>/.lico/images/image_NNNNNNNN.<ext>`).
pub fn remote_image_path(remote_project: &str, id: u32, ext: &str) -> Option<String> {
    if id == 0 || id > MAX_IMAGE_ID || !SUPPORTED_EXTS.contains(&ext) {
        return None;
    }
    let dir = remote_images_dir(Some(remote_project), None)?;
    Some(format!("{dir}/image_{id:08}.{ext}"))
}

/// Creates a single directory with `mode`, refusing a symlink in its place.
fn ensure_real_dir(path: &Path, mode: u32) -> io::Result<()> {
    match std::fs::DirBuilder::new().mode(mode).create(path) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    let meta = std::fs::symlink_metadata(path)?;
    if !meta.file_type().is_dir() {
        return Err(invalid("not a folder"));
    }
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
    Ok(())
}

/// Ensures an image store directory exists with `0700` permissions (`.lico` `0755`), refuses symlinks, and writes `.gitignore` (`0600`) inside project `.lico/images/`.
pub fn ensure_images_dir(dir: &Path) -> io::Result<()> {
    let is_project_lico = dir.file_name().and_then(|n| n.to_str()) == Some(PLACE[1])
        && dir.parent().and_then(|p| p.file_name()).and_then(|n| n.to_str()) == Some(PLACE[0]);
    if is_project_lico {
        let lico_dir = dir.parent().ok_or_else(|| invalid("missing .lico parent"))?;
        ensure_real_dir(lico_dir, 0o755)?;
        ensure_real_dir(dir, 0o700)?;
        lico_os::restrict_private(dir);
        let ignore = dir.join(".gitignore");
        match OpenOptions::new().write(true).create_new(true).mode(0o600).custom_flags(O_NOFOLLOW).open(&ignore) {
            Ok(mut f) => {
                let _ = f.set_permissions(std::fs::Permissions::from_mode(0o600));
                f.write_all(IGNORE.as_bytes())?;
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                if !std::fs::symlink_metadata(&ignore)?.file_type().is_file() {
                    return Err(invalid(".gitignore is not a regular file"));
                }
            }
            Err(e) => return Err(e),
        }
        return Ok(());
    }
    let mut missing = Vec::new();
    let mut cur = dir;
    while !cur.exists() {
        missing.push(cur.to_path_buf());
        match cur.parent() {
            Some(p) if p != cur => cur = p,
            _ => break,
        }
    }
    for path in missing.into_iter().rev() {
        ensure_real_dir(&path, 0o700)?;
    }
    let meta = std::fs::symlink_metadata(dir)?;
    if !meta.file_type().is_dir() {
        return Err(invalid("image store is not a folder"));
    }
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    lico_os::restrict_private(dir);
    Ok(())
}

/// Ensures `<dir>/.thumbs` exists (`0700`, no symlink) and returns its path.
pub fn ensure_thumbs_dir(dir: &Path) -> io::Result<PathBuf> {
    ensure_images_dir(dir)?;
    let thumbs = dir.join(THUMBS_DIR);
    ensure_real_dir(&thumbs, 0o700)?;
    lico_os::restrict_private(&thumbs);
    Ok(thumbs)
}

/// Allocates a private (`0600`, `O_NOFOLLOW`, `O_CREAT|O_EXCL`) temporary file inside `dir` for streaming writes.
pub fn allocate_temp(dir: &Path) -> io::Result<(PathBuf, File)> {
    ensure_images_dir(dir)?;
    for _ in 0..8 {
        let path = dir.join(format!(".tmp-{}.part", lico_util::random::random_hex(12)));
        match OpenOptions::new().write(true).create_new(true).mode(0o600).custom_flags(O_NOFOLLOW).open(&path) {
            Ok(file) => {
                let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
                return Ok((path, file));
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, "could not allocate temporary image file"))
}

fn parse_filename_id(name: &str) -> Option<u32> {
    let rest = name.strip_prefix("image_")?;
    let (digits, ext) = rest.split_once('.')?;
    if digits.len() != 8 || !digits.bytes().all(|b| b.is_ascii_digit()) || !SUPPORTED_EXTS.contains(&ext) {
        return None;
    }
    digits.parse::<u32>().ok().filter(|&id| id >= 1 && id <= MAX_IMAGE_ID)
}

fn scan_max_id(dir: &Path) -> io::Result<u32> {
    let mut max_id = 0u32;
    for entry in std::fs::read_dir(dir)?.flatten() {
        if let Some(id) = parse_filename_id(&entry.file_name().to_string_lossy()) {
            max_id = max_id.max(id);
        }
    }
    Ok(max_id)
}

fn any_ext_exists(dir: &Path, id: u32) -> bool {
    SUPPORTED_EXTS.iter().any(|ext| std::fs::symlink_metadata(dir.join(format!("image_{id:08}.{ext}"))).is_ok())
}

fn sibling_ext_exists(dir: &Path, id: u32, own_ext: &str) -> bool {
    SUPPORTED_EXTS.iter().filter(|&&ext| ext != own_ext).any(|ext| std::fs::symlink_metadata(dir.join(format!("image_{id:08}.{ext}"))).is_ok())
}

/// Verifies magic bytes of `tmp_path` (no symlink, regular file, >= 8 bytes) and atomically commits it to the next unused `image_NNNNNNNN.<ext>` in `dir`.
/// Always removes `tmp_path` on both success and failure.
pub fn commit_temp(dir: &Path, tmp_path: &Path) -> io::Result<SavedImage> {
    let res = commit_temp_inner(dir, tmp_path);
    let _ = std::fs::remove_file(tmp_path);
    res
}

fn commit_temp_inner(dir: &Path, tmp_path: &Path) -> io::Result<SavedImage> {
    ensure_images_dir(dir)?;
    let mut file = OpenOptions::new().read(true).custom_flags(O_NOFOLLOW | O_NONBLOCK).open(tmp_path)?;
    let meta = file.metadata()?;
    if !meta.file_type().is_file() {
        return Err(invalid("temporary image is not a regular file"));
    }
    let size = meta.len();
    if size < 8 {
        return Err(invalid_data("image file is too small"));
    }
    let mut head = [0u8; 16];
    let n = file.read(&mut head)?;
    let ext = detect_ext(&head[..n]).ok_or_else(|| invalid_data("unsupported image format (expected PNG, JPEG, WebP, or GIF)"))?;
    drop(file);
    let _ = std::fs::set_permissions(tmp_path, std::fs::Permissions::from_mode(0o600));

    let canon_dir = lico_os::real_path(dir).unwrap_or_else(|_| dir.to_path_buf());
    let mut guard = alloc_table().lock().unwrap_or_else(|e| e.into_inner());
    let start = match guard.get(&canon_dir).copied() {
        Some(next) => next,
        None => scan_max_id(&canon_dir)?.saturating_add(1).max(1),
    };
    let mut id = start;
    while id <= MAX_IMAGE_ID {
        if any_ext_exists(&canon_dir, id) {
            id += 1;
            continue;
        }
        let dest = canon_dir.join(format!("image_{id:08}.{ext}"));
        match std::fs::hard_link(tmp_path, &dest) {
            Ok(()) => {
                if sibling_ext_exists(&canon_dir, id, ext) {
                    let _ = std::fs::remove_file(&dest);
                    id += 1;
                    continue;
                }
                guard.insert(canon_dir, id.saturating_add(1));
                return Ok(SavedImage { id, token: format_token(id), path: dest, ext, size });
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                id += 1;
                continue;
            }
            Err(e) if matches!(e.kind(), io::ErrorKind::Unsupported | io::ErrorKind::PermissionDenied) => {
                // Filesystems without hard_link support: reserve via O_EXCL then rename.
                match OpenOptions::new().write(true).create_new(true).mode(0o600).custom_flags(O_NOFOLLOW).open(&dest) {
                    Ok(_) => {
                        std::fs::rename(tmp_path, &dest)?;
                        guard.insert(canon_dir, id.saturating_add(1));
                        return Ok(SavedImage { id, token: format_token(id), path: dest, ext, size });
                    }
                    Err(ce) if ce.kind() == io::ErrorKind::AlreadyExists => {
                        id += 1;
                        continue;
                    }
                    Err(ce) => return Err(ce),
                }
            }
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(io::ErrorKind::Other, "image id sequence exhausted"))
}

/// Copies an existing image file verbatim into `dir` using a 64 KiB streaming buffer (zero downscaling, zero full-file RAM buffer).
/// Cleans up partial temp files on any error (including `ENOSPC`).
pub fn copy_image_file(src: &Path, dir: &Path) -> io::Result<SavedImage> {
    let mut reader = OpenOptions::new().read(true).custom_flags(O_NONBLOCK).open(src)?;
    let meta = reader.metadata()?;
    if !meta.file_type().is_file() {
        return Err(invalid("source image is not a regular file"));
    }
    let mut head = [0u8; 16];
    let head_len = read_prefix(&mut reader, &mut head)?;
    if head_len < 8 || detect_ext(&head[..head_len]).is_none() {
        return Err(invalid_data("source file is not a PNG, JPEG, WebP, or GIF image"));
    }
    let (tmp_path, mut writer) = allocate_temp(dir)?;
    let write_res = (|| -> io::Result<()> {
        writer.write_all(&head[..head_len])?;
        let mut buf = vec![0u8; COPY_BUF];
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            writer.write_all(&buf[..n])?;
        }
        writer.flush()
    })();
    drop(writer);
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e);
    }
    commit_temp(dir, &tmp_path)
}

fn read_prefix(reader: &mut File, buf: &mut [u8]) -> io::Result<usize> {
    let mut total = 0;
    while total < buf.len() {
        match reader.read(&mut buf[total..]) {
            Ok(0) => break,
            Ok(n) => total += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(total)
}

/// Saves raw image bytes verbatim into `dir` (validates magic header, zero downscaling).
pub fn save_image_bytes(bytes: &[u8], dir: &Path) -> io::Result<SavedImage> {
    if bytes.len() < 8 || detect_ext(bytes).is_none() {
        return Err(invalid_data("bytes are not a PNG, JPEG, WebP, or GIF image"));
    }
    let (tmp_path, mut writer) = allocate_temp(dir)?;
    let res = writer.write_all(bytes).and_then(|()| writer.flush());
    drop(writer);
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e);
    }
    commit_temp(dir, &tmp_path)
}

/// Parses an exact 16-byte `[image_NNNNNNNN]` token (`00000001`..`99999999`).
pub fn parse_token_id(token: &str) -> Option<u32> {
    if token.len() != TOKEN_LEN || !token.starts_with(TOKEN_PREFIX) || !token.ends_with(']') {
        return None;
    }
    let digits = &token[TOKEN_PREFIX.len()..TOKEN_LEN - 1];
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u32>().ok().filter(|&id| id >= 1 && id <= MAX_IMAGE_ID)
}

/// Scans `text` in O(N) for every valid `[image_NNNNNNNN]` token in appearance order.
pub fn parse_tokens(text: &str) -> Vec<TokenSpan> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i + TOKEN_LEN <= bytes.len() {
        if &bytes[i..i + TOKEN_PREFIX.len()] == TOKEN_PREFIX.as_bytes() {
            if let Some(slice) = text.get(i..i + TOKEN_LEN) {
                if let Some(id) = parse_token_id(slice) {
                    out.push(TokenSpan { start: i, end: i + TOKEN_LEN, id });
                    i += TOKEN_LEN;
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

/// Stateless O(1) resolution of a token ID against `dir` (refuses symlinks).
pub fn resolve_token(dir: &Path, id: u32) -> Option<PathBuf> {
    if id == 0 || id > MAX_IMAGE_ID {
        return None;
    }
    for ext in SUPPORTED_EXTS {
        let candidate = dir.join(format!("image_{id:08}.{ext}"));
        if std::fs::symlink_metadata(&candidate).is_ok_and(|m| m.file_type().is_file()) {
            return Some(candidate);
        }
    }
    None
}

/// Sidecar thumbnail path `<dir>/.thumbs/image_NNNNNNNN.png` for a stored image file.
pub fn thumb_path_for(original: &Path) -> Option<PathBuf> {
    let stem = original.file_stem()?.to_str()?;
    let digits = stem.strip_prefix("image_")?;
    if digits.len() != 8 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let parent = original.parent()?;
    Some(parent.join(THUMBS_DIR).join(format!("{stem}.png")))
}

/// Sidecar file path inside an SSH local mirror recording the uploaded remote path for `id`.
pub fn remote_cache_path(mirror_dir: &Path, id: u32) -> PathBuf {
    mirror_dir.join(REMOTE_DIR).join(format!("image_{id:08}.path"))
}

/// Reads a previously cached remote path for `id` from an SSH mirror (refuses symlinks).
pub fn read_remote_path(mirror_dir: &Path, id: u32) -> Option<String> {
    let path = remote_cache_path(mirror_dir, id);
    let file = OpenOptions::new().read(true).custom_flags(O_NOFOLLOW | O_NONBLOCK).open(path).ok()?;
    if !file.metadata().ok()?.file_type().is_file() {
        return None;
    }
    let mut text = String::new();
    file.take(4096).read_to_string(&mut text).ok()?;
    let trimmed = text.trim();
    (trimmed.starts_with('/') && !trimmed.contains(['\0', '\n', '\r'])).then(|| trimmed.to_string())
}

/// Records the uploaded remote path for `id` inside an SSH mirror (`0700`/`0600`, atomic rename).
pub fn write_remote_path(mirror_dir: &Path, id: u32, remote_path: &str) -> io::Result<()> {
    if !remote_path.starts_with('/') || remote_path.contains(['\0', '\n', '\r']) {
        return Err(invalid("invalid remote image path"));
    }
    ensure_images_dir(mirror_dir)?;
    let rdir = mirror_dir.join(REMOTE_DIR);
    ensure_real_dir(&rdir, 0o700)?;
    lico_os::restrict_private(&rdir);
    let tmp = rdir.join(format!(".tmp-{}.path", lico_util::random::random_hex(8)));
    let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).custom_flags(O_NOFOLLOW).open(&tmp)?;
    let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
    let res = file.write_all(remote_path.as_bytes()).and_then(|()| file.flush());
    drop(file);
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, remote_cache_path(mirror_dir, id))
}

/// Expands `[image_NNNNNNNN]` tokens inline into `[image_NNNNNNNN: <path>]` using `resolve`.
/// Unresolved tokens stay untouched as `[image_NNNNNNNN]`. Returns `(expanded, resolved_pairs)`.
pub fn expand_tokens_with<F>(text: &str, mut resolve: F) -> (String, Vec<(u32, String)>)
where
    F: FnMut(u32) -> Option<String>,
{
    let spans = parse_tokens(text);
    if spans.is_empty() {
        return (text.to_string(), Vec::new());
    }
    let mut out = String::with_capacity(text.len() + spans.len() * 64);
    let mut resolved = Vec::new();
    let mut cursor = 0;
    for sp in spans {
        out.push_str(&text[cursor..sp.start]);
        if let Some(path) = resolve(sp.id) {
            out.push_str(&format!("[image_{:08}: {path}]", sp.id));
            resolved.push((sp.id, path));
        } else {
            out.push_str(&text[sp.start..sp.end]);
        }
        cursor = sp.end;
    }
    out.push_str(&text[cursor..]);
    (out, resolved)
}

#[cfg(test)]
#[path = "../../../tests/components/host-guard/unit/project_images_tests.rs"]
mod tests;

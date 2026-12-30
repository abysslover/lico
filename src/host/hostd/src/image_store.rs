//! Host-side resolution of inline `[image_NNNNNNNN]` tokens on person inputs.
//!
//! For `claude`, `codex`, and `agy`, tokens expand inline to `[image_NNNNNNNN: /abs/path/...]` while the session transcript records the clean user text with `[image_NNNNNNNN]`.
//! For SSH sessions, any local mirror files not yet uploaded are streamed in batches via `lico_ssh::ssh_put::put_files`, with remote paths cached in `<mirror>/.remote/` so later turns never
//! re-upload. For `local` sessions with `vision == true`, up to `LOCAL_MAX_IMAGES` referenced files are also downscaled in RAM (never mutating disk) into `InputImage` payloads; text-only
//! `local` sessions (`vision != Some(true)`) receive the expanded paths cleanly without failing `attachment_unsupported`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use lico_calls::ResolvedImages;
use lico_core::core::{find, Shared};
use lico_driver::InputImage;
use lico_host_fs::safe_open::{open_regular, read_checked};
use lico_host_guard::project_images::{
    detect_ext, expand_tokens_with, mime_for_ext, parse_tokens, read_remote_path, resolve_token, session_images_dir, state_dir_from_handoff, write_remote_path,
};
use lico_screen::fit::{fit, SOURCE_MAX};
use lico_screen::pasted::base64;
use lico_ssh::ssh_put::{put_files, Outgoing, PUT_MAX_FILES};

/// Maximum inline images attached per turn for a `local` vision session (matches `lico-local`'s `DEFAULT_MAX_IMAGES`).
pub const LOCAL_MAX_IMAGES: usize = 4;

struct SessionImageCtx {
    cwd: Option<String>,
    worktree_repo: Option<String>,
    local_vision: bool,
    ssh_host: Option<String>,
}

fn session_ctx(shared: &Shared, session: &str) -> Option<SessionImageCtx> {
    let found = find(shared, session)?;
    let (cwd, worktree_repo, local_vision) = {
        let s = found.lock().unwrap();
        let local_vision = s.provider == "local" && s.settings.target.as_ref().and_then(|t| t.vision) == Some(true);
        (s.settings.cwd.clone(), s.settings.worktree_repo.clone(), local_vision)
    };
    let ssh_host = crate::file_place::works_on(shared, session);
    Some(SessionImageCtx { cwd, worktree_repo, local_vision, ssh_host })
}

/// Resolves the local image store directory for `session` (`<project>/.lico/images`, `<state>/images/<sid>`, or `<state>/images/ssh/<host>/<sid>`).
pub fn session_dir(shared: &Shared, session: &str) -> Option<PathBuf> {
    let ctx = session_ctx(shared, session)?;
    let state_dir = state_dir_from_handoff(&shared.cfg.handoff_dir);
    Some(session_images_dir(
        &state_dir,
        session,
        ctx.cwd.as_deref(),
        ctx.worktree_repo.as_deref(),
        ctx.ssh_host.as_deref(),
    ))
}

/// Resolves `[image_NNNNNNNN]` tokens in `text` for `session`, uploading uncached SSH mirror images via `lico_ssh::ssh_put::put_files`.
pub fn resolve_for_input(shared: &Shared, session: &str, text: &str) -> ResolvedImages {
    resolve_for_input_with(shared, session, text, |host, files| put_files(shared, host, files))
}

/// Testable core of `resolve_for_input` with an injectable SSH uploader.
pub(crate) fn resolve_for_input_with<U>(shared: &Shared, session: &str, text: &str, mut uploader: U) -> ResolvedImages
where
    U: FnMut(&str, Vec<Outgoing>) -> Result<Vec<String>, &'static str>,
{
    let spans = parse_tokens(text);
    if spans.is_empty() {
        return ResolvedImages::default();
    }
    let Some(ctx) = session_ctx(shared, session) else {
        return ResolvedImages::default();
    };
    let state_dir = state_dir_from_handoff(&shared.cfg.handoff_dir);
    let local_dir = session_images_dir(
        &state_dir,
        session,
        ctx.cwd.as_deref(),
        ctx.worktree_repo.as_deref(),
        ctx.ssh_host.as_deref(),
    );

    let mut unique_ids = Vec::new();
    let mut seen = HashSet::new();
    for sp in &spans {
        if seen.insert(sp.id) {
            unique_ids.push(sp.id);
        }
    }

    let mut local_paths: HashMap<u32, PathBuf> = HashMap::new();
    for &id in &unique_ids {
        if let Some(path) = resolve_token(&local_dir, id) {
            local_paths.insert(id, path);
        }
    }

    let wire_paths: HashMap<u32, String> = match ctx.ssh_host.as_deref() {
        None => local_paths
            .iter()
            .map(|(&id, p)| (id, p.to_string_lossy().into_owned()))
            .collect(),
        Some(host) => resolve_ssh_paths(&local_dir, host, &unique_ids, &local_paths, &mut uploader),
    };

    let (expanded, resolved) = expand_tokens_with(text, |id| wire_paths.get(&id).cloned());
    let wire_text = (!resolved.is_empty()).then_some(expanded);

    let local_images = if ctx.local_vision {
        load_local_vision_images(&unique_ids, &local_paths)
    } else {
        Vec::new()
    };

    ResolvedImages { wire_text, local_images }
}

fn resolve_ssh_paths<U>(
    mirror_dir: &Path,
    host: &str,
    unique_ids: &[u32],
    local_paths: &HashMap<u32, PathBuf>,
    uploader: &mut U,
) -> HashMap<u32, String>
where
    U: FnMut(&str, Vec<Outgoing>) -> Result<Vec<String>, &'static str>,
{
    let mut out = HashMap::new();
    let mut pending: Vec<(u32, PathBuf)> = Vec::new();
    for &id in unique_ids {
        if let Some(cached) = read_remote_path(mirror_dir, id) {
            out.insert(id, cached);
        } else if let Some(local) = local_paths.get(&id) {
            pending.push((id, local.clone()));
        }
    }
    for chunk in pending.chunks(PUT_MAX_FILES) {
        let mut batch_ids = Vec::with_capacity(chunk.len());
        let mut files = Vec::with_capacity(chunk.len());
        for (id, path) in chunk {
            let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_string) else {
                continue;
            };
            let Ok(opened) = open_regular(path, 8, u64::MAX) else {
                continue;
            };
            batch_ids.push(*id);
            files.push(Outgoing { name, file: opened.file, size: opened.size });
        }
        if files.is_empty() {
            continue;
        }
        match uploader(host, files) {
            Ok(paths) if paths.len() == batch_ids.len() => {
                for (id, remote_path) in batch_ids.into_iter().zip(paths) {
                    let _ = write_remote_path(mirror_dir, id, &remote_path);
                    out.insert(id, remote_path);
                }
            }
            Ok(_) => {
                eprintln!("lico-host: ssh image upload returned mismatched path count for host={host}");
            }
            Err(code) => {
                eprintln!("lico-host: ssh image upload failed host={host} error={code}");
            }
        }
    }
    out
}

fn load_local_vision_images(unique_ids: &[u32], local_paths: &HashMap<u32, PathBuf>) -> Vec<InputImage> {
    let mut images = Vec::new();
    for &id in unique_ids {
        if images.len() >= LOCAL_MAX_IMAGES {
            break;
        }
        let Some(path) = local_paths.get(&id) else {
            continue;
        };
        if let Some(img) = load_one_vision_image(path) {
            images.push(img);
        }
    }
    if !images.is_empty() {
        lico_util::heap::trim_heap();
    }
    images
}

/// Loads one original image from disk and fits it in RAM for a `local` vision HTTP payload (never modifies the file on disk).
fn load_one_vision_image(path: &Path) -> Option<InputImage> {
    let opened = open_regular(path, 8, SOURCE_MAX as u64).ok()?;
    let raw = read_checked(opened, SOURCE_MAX as u64).ok()?;
    let fitted = fit(raw).ok()?;
    let ext = detect_ext(&fitted.bytes)?;
    let mime = mime_for_ext(ext).to_string();
    let size = fitted.bytes.len() as u64;
    let data = base64::encode(&fitted.bytes);
    Some(InputImage { mime, data, size })
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/image_store_tests.rs"]
mod tests;

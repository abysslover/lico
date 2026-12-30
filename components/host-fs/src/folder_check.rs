//! The check of a folder a person picked, as a leaf of the host (M28-P10-S2). It lived in `folders`, and `worktree`, `chats` and `fsview` named `folders` for it,
//! while `folders` names them for other things: three edges of the cycle of the host's modules that were this one function. It names the kernel's `Shared` (the folders of the
//! host's own state are in its configuration) and nothing else of the host.

use lico_core::core::Shared;
use lico_util::shape::valid_path_shape;
use std::path::Path;

/// The folder a person picked, checked: absolute, answering, present, a directory, listable, and neither equal to nor inside
/// (symbolic links resolved) any directory of the host's own state or the scratch workspaces. A folder that
/// contains them (a home folder) is allowed. Returns the canonical path.
pub fn check_folder(shared: &Shared, text: &str) -> Result<String, &'static str> {
    if !valid_path_shape(text) {
        return Err("bad_request");
    }
    let path = Path::new(text);
    if !path.is_absolute() {
        return Err("folder_not_absolute");
    }
    if !lico_reach::answers(path, lico_reach::PATIENCE) {
        return Err(lico_reach::SILENT); // a folder of the network whose other side is gone: only it is refused (`M31-P07w`)
    }
    let canonical = lico_os::real_path(path).map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { "folder_missing" } else { "folder_unreadable" })?;
    if !canonical.is_dir() {
        return Err("folder_not_directory");
    }
    if std::fs::read_dir(&canonical).is_err() {
        return Err("folder_unreadable");
    }
    if is_own_state(shared, &canonical) {
        return Err("folder_protected");
    }
    canonical.to_str().filter(|s| valid_path_shape(s)).map(str::to_string).ok_or("folder_unreadable")
}

/// Whether a path (with its links resolved) is one of the directories of the host's own state or the scratch workspaces, or inside one.
pub fn is_own_state(shared: &Shared, canonical: &Path) -> bool {
    let c = &shared.cfg;
    [&c.registry_dir, &c.log_dir, &c.accounts_dir, &c.cred_dir, &c.workspace_root, &c.handoff_dir]
        .into_iter()
        .any(|own| canonical.starts_with(lico_os::real_path(own).unwrap_or_else(|_| own.to_path_buf())))
}

#[cfg(test)]
#[path = "../../../tests/components/host-fs/unit/folder_check_tests.rs"]
mod tests;

//! Opt-in `DevToolsActivePort` symlink-only bridge for isolated `agy` account homes (`M33-P68`).
//!
//! When the person enables `agy_chrome` (`More -> Settings -> agy may use my Chrome`, or
//! `lico settings --agy-chrome on`), Lico symlinks ONLY `DevToolsActivePort` inside each present
//! Chrome/Chromium browser config directory under `<account_home>/.config/<browser>/` to the
//! owner's corresponding `<owner_config>/<browser>/DevToolsActivePort`. No other Chrome profile
//! file (`Cookies`, `Local State`, `Login Data`, `Preferences`) is ever linked or copied.
//! Because Chrome rotates the WebSocket UUID on every restart and deletes the file on clean exit,
//! a symlink tracks restarts automatically with zero polling and returns clean `ENOENT` when
//! Chrome is closed.

use std::fs;
use std::path::{Path, PathBuf};

/// Chrome/Chromium config subdirectories checked by `agy` `/browser` and `chrome-devtools-mcp`.
pub const BROWSER_DIRS: [&str; 4] = ["google-chrome", "chromium", "google-chrome-beta", "google-chrome-unstable"];

/// The sole remote-debugging discovery file exposed inside each browser directory.
pub const PORT_FILE: &str = "DevToolsActivePort";

/// Resolves the owner's Chrome config root from the host environment (`CHROME_CONFIG_HOME` ->
/// `XDG_CONFIG_HOME` -> `<HOME>/.config`), matching `agy`'s own discovery order.
pub fn owner_config_root() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("CHROME_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    let home = std::env::var_os("HOME").filter(|v| !v.is_empty())?;
    Some(PathBuf::from(home).join(".config"))
}

/// Synchronizes `DevToolsActivePort` symlinks inside `account_home` against the host owner's
/// Chrome config root. Takes effect immediately for running `agy` sessions without restart.
pub(crate) fn sync(enabled: bool, account_home: &Path) {
    let Some(owner_config) = owner_config_root() else {
        return;
    };
    sync_with_owner(enabled, account_home, &owner_config);
}

#[cfg(unix)]
fn is_real_dir(path: &Path) -> Result<bool, ()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_dir() => Ok(true), // false for symlinks and regular files
        Ok(_) => Err(()),                                  // symlink or non-dir: refuse to traverse
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(()),
    }
}

#[cfg(unix)]
fn ensure_real_dir(path: &Path) -> bool {
    use lico_os::unix::fs::DirBuilderExt;
    match is_real_dir(path) {
        Ok(true) => true,
        Ok(false) => fs::DirBuilder::new().mode(0o700).create(path).is_ok() && is_real_dir(path) == Ok(true),
        Err(()) => false,
    }
}

/// Core symlink-only synchronizer parameterized by `owner_config` for hermetic unit testing.
pub(crate) fn sync_with_owner(enabled: bool, account_home: &Path, owner_config: &Path) {
    #[cfg(not(unix))]
    {
        let _ = (enabled, account_home, owner_config);
    }
    #[cfg(unix)]
    {
        let acct_config = account_home.join(".config");
        if enabled {
            if !ensure_real_dir(&acct_config) {
                return;
            }
            for browser in BROWSER_DIRS {
                let owner_browser = owner_config.join(browser);
                if !fs::metadata(&owner_browser).is_ok_and(|m| m.is_dir()) {
                    continue;
                }
                let acct_browser = acct_config.join(browser);
                if !ensure_real_dir(&acct_browser) {
                    continue;
                }
                let target = owner_browser.join(PORT_FILE);
                let link = acct_browser.join(PORT_FILE);
                match fs::symlink_metadata(&link) {
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                        let _ = std::os::unix::fs::symlink(&target, &link);
                    }
                    Ok(meta) if meta.file_type().is_symlink() => {
                        // Already pointing at our expected target: leave in place; foreign symlink: never clobber.
                    }
                    Ok(_) | Err(_) => {}
                }
            }
        } else {
            if is_real_dir(&acct_config) != Ok(true) {
                return;
            }
            for browser in BROWSER_DIRS {
                let acct_browser = acct_config.join(browser);
                if is_real_dir(&acct_browser) != Ok(true) {
                    continue;
                }
                let expected = owner_config.join(browser).join(PORT_FILE);
                let link = acct_browser.join(PORT_FILE);
                if let Ok(meta) = fs::symlink_metadata(&link) {
                    if meta.file_type().is_symlink() && fs::read_link(&link).ok().as_deref() == Some(expected.as_path()) {
                        let _ = fs::remove_file(&link);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "account_chrome_tests.rs"]
mod tests;

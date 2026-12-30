//! Default-on `DevToolsActivePort` regular-file bridge for isolated `agy` account homes (`M33-P68`).
//!
//! When `agy_chrome` is enabled (on by default; toggled live via `More -> Settings -> agy may use my Chrome`
//! or `lico settings --agy-chrome on|off`), Lico mirrors ONLY `DevToolsActivePort` as an atomic `0o600`
//! regular file inside each matching Chrome/Chromium browser directory under `<account_home>/.config/<browser>/`,
//! accompanied by a `0o600` `.lico-devtools-port` ownership marker.
//!
//! Why regular file (never symlink): `chrome-devtools-mcp` / Puppeteer opens `DevToolsActivePort` with
//! `O_RDONLY | O_NOFOLLOW`, which fails with `ELOOP` on a symlink. A zero-polling Linux `inotify` watcher
//! (`account_chrome_watch`) keeps the copied file synchronized on every Chrome restart/exit with 0 wake-ups/sec
//! while idle. No other Chrome profile file (`Cookies`, `Local State`, `Login Data`, `Preferences`) is ever
//! copied or linked.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Chrome/Chromium config subdirectories checked by `agy` `/browser` and `chrome-devtools-mcp`.
pub const BROWSER_DIRS: [&str; 4] = ["google-chrome", "chromium", "google-chrome-beta", "google-chrome-unstable"];

/// The sole remote-debugging discovery file exposed inside each browser directory.
pub const PORT_FILE: &str = "DevToolsActivePort";

/// Sibling `0o600` marker recording that `DevToolsActivePort` in this directory is managed by Lico.
const MARKER_FILE: &str = ".lico-devtools-port";

/// Maximum size accepted when reading the owner's `DevToolsActivePort` (~60 bytes in practice).
const MAX_PORT_BYTES: u64 = 4096;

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

/// Synchronizes managed `DevToolsActivePort` regular files inside `account_home` against the host
/// owner's Chrome config root. Takes effect immediately for running `agy` sessions without restart.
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

/// Reads the owner's `DevToolsActivePort` only when it is a regular file (never a symlink) <= `MAX_PORT_BYTES`.
#[cfg(unix)]
fn read_owner_port(path: &Path) -> Option<Vec<u8>> {
    use lico_os::unix::fs::OpenOptionsExt;
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || meta.len() > MAX_PORT_BYTES {
        return None;
    }
    let mut file = fs::OpenOptions::new().read(true).custom_flags(lico_util::flags::O_NOFOLLOW).open(path).ok()?;
    let opened = file.metadata().ok()?;
    if !opened.is_file() || opened.len() > MAX_PORT_BYTES {
        return None;
    }
    let mut bytes = Vec::with_capacity(opened.len() as usize);
    Read::by_ref(&mut file)
        .take(MAX_PORT_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= MAX_PORT_BYTES).then_some(bytes)
}

#[cfg(unix)]
fn has_marker(marker: &Path) -> bool {
    fs::symlink_metadata(marker).is_ok_and(|m| m.file_type().is_file())
}

/// True when `dest` is managed by Lico: either `.lico-devtools-port` is present as a regular file,
/// or `dest` is a legacy `5acbb9d` symlink pointing directly to `expected_owner_port`.
#[cfg(unix)]
fn is_managed(dest: &Path, marker: &Path, expected_owner_port: &Path) -> bool {
    if has_marker(marker) {
        return true;
    }
    fs::symlink_metadata(dest).is_ok_and(|m| {
        m.file_type().is_symlink() && fs::read_link(dest).ok().as_deref() == Some(expected_owner_port)
    })
}

#[cfg(unix)]
fn ensure_marker(marker: &Path) {
    use lico_os::unix::fs::{OpenOptionsExt, PermissionsExt};
    if has_marker(marker) {
        return;
    }
    if let Ok(file) = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(lico_util::flags::O_NOFOLLOW)
        .open(marker)
    {
        let _ = file.set_permissions(fs::Permissions::from_mode(0o600));
    }
}

#[cfg(unix)]
fn write_atomic_0600(dir: &Path, dest: &Path, bytes: &[u8]) -> bool {
    use lico_os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let tmp = dir.join(format!(".{PORT_FILE}.lico.{}", lico_util::random::random_hex(8)));
    let ok = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(lico_util::flags::O_NOFOLLOW)
        .open(&tmp)
        .and_then(|mut file| {
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
            file.write_all(bytes)
        })
        .and_then(|()| fs::rename(&tmp, dest))
        .is_ok();
    if !ok {
        let _ = fs::remove_file(&tmp);
    }
    ok
}

/// Core regular-file synchronizer parameterized by `owner_config` for hermetic unit testing.
pub(crate) fn sync_with_owner(enabled: bool, account_home: &Path, owner_config: &Path) {
    #[cfg(not(unix))]
    {
        let _ = (enabled, account_home, owner_config);
    }
    #[cfg(unix)]
    {
        let acct_config = account_home.join(".config");
        for browser in BROWSER_DIRS {
            let owner_port = owner_config.join(browser).join(PORT_FILE);
            let owner_bytes = enabled.then(|| read_owner_port(&owner_port)).flatten();
            let acct_browser = acct_config.join(browser);
            let dest = acct_browser.join(PORT_FILE);
            let marker = acct_browser.join(MARKER_FILE);

            if let Some(bytes) = owner_bytes {
                if !ensure_real_dir(&acct_config) {
                    return;
                }
                if !ensure_real_dir(&acct_browser) {
                    continue;
                }
                match fs::symlink_metadata(&dest) {
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                        if write_atomic_0600(&acct_browser, &dest, &bytes) {
                            ensure_marker(&marker);
                        }
                    }
                    Ok(meta) => {
                        if !is_managed(&dest, &marker, &owner_port) {
                            continue; // never clobber user regular file or foreign symlink
                        }
                        if meta.file_type().is_file() && fs::read(&dest).ok().as_deref() == Some(bytes.as_slice()) {
                            ensure_marker(&marker);
                            continue; // already up to date: zero unnecessary disk writes
                        }
                        if write_atomic_0600(&acct_browser, &dest, &bytes) {
                            ensure_marker(&marker);
                        }
                    }
                    Err(_) => {}
                }
            } else {
                if is_real_dir(&acct_config) != Ok(true) {
                    return;
                }
                if is_real_dir(&acct_browser) != Ok(true) {
                    continue;
                }
                match fs::symlink_metadata(&dest) {
                    Ok(_) if is_managed(&dest, &marker, &owner_port) => {
                        let _ = fs::remove_file(&dest);
                        if has_marker(&marker) {
                            let _ = fs::remove_file(&marker);
                        }
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound && has_marker(&marker) => {
                        let _ = fs::remove_file(&marker);
                    }
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/account_chrome_tests.rs"]
mod tests;

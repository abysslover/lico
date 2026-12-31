//! One-click reveal / open in the OS file manager (`Nautilus` / `Explorer` / `Finder`, `M33-P95`).
//! Respects `LICO_OPEN_CMD` (hermetic test hook) and `LICO_NO_AUTO_OPEN` (no-op guard).

use std::path::Path;
use std::process::{Command, Stdio};

use lico_gui_primitives::lang;

/// RFC 3986 percent-encoding for a local filesystem path as a `file://` URI.
/// Preserves ASCII unreserved bytes (`A-Z a-z 0-9 - . _ ~`) and `/`, encoding everything else as `%XX`.
pub(crate) fn file_uri(path: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(path.len() + 16);
    out.push_str(if path.starts_with('/') { "file://" } else { "file:///" });
    for &b in path.as_bytes() {
        let keep = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/');
        if keep {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0F) as usize] as char);
        }
    }
    out
}

/// Parent directory for fallback directory open when a file-reveal call fails.
fn parent_dir(path: &str) -> &str {
    Path::new(path).parent().and_then(|p| p.to_str()).filter(|p| !p.is_empty()).unwrap_or("/")
}

/// Opens `path` in the OS file manager; when `is_dir` is false, selects/reveals the file where supported.
/// Honors `LICO_OPEN_CMD` (spawns `$LICO_OPEN_CMD <path>`) and `LICO_NO_AUTO_OPEN` (returns `Ok(())`).
pub(crate) fn reveal_in_file_manager(path: &str, is_dir: bool) -> Result<(), &'static str> {
    if let Some(cmd) = std::env::var("LICO_OPEN_CMD").ok().filter(|s| !s.trim().is_empty()) {
        return Command::new(cmd)
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|_| "could not run LICO_OPEN_CMD");
    }
    if std::env::var_os("LICO_NO_AUTO_OPEN").is_some() {
        return Ok(());
    }
    reveal_platform(path, is_dir)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn reveal_platform(path: &str, is_dir: bool) -> Result<(), &'static str> {
    if is_dir {
        return Command::new("xdg-open")
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|_| "xdg-open is not available");
    }
    let uri = format!("array:string:{}", file_uri(path));
    let dbus = Command::new("dbus-send")
        .args([
            "--session",
            "--dest=org.freedesktop.FileManager1",
            "--type=method_call",
            "/org/freedesktop/FileManager1",
            "org.freedesktop.FileManager1.ShowItems",
            &uri,
            "string:",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match dbus {
        Ok(mut child) => {
            let fallback = parent_dir(path).to_string();
            std::thread::spawn(move || {
                if child.wait().is_ok_and(|st| !st.success()) {
                    let _ = Command::new("xdg-open")
                        .arg(&fallback)
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::null())
                        .spawn();
                }
            });
            Ok(())
        }
        Err(_) => Command::new("xdg-open")
            .arg(parent_dir(path))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|_| "xdg-open is not available"),
    }
}

#[cfg(windows)]
fn reveal_platform(path: &str, is_dir: bool) -> Result<(), &'static str> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let win_path = path.replace('/', "\\");
    let mut cmd = Command::new("explorer.exe");
    cmd.creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if is_dir {
        cmd.arg(&win_path);
    } else {
        cmd.arg(format!("/select,{win_path}"));
    }
    cmd.spawn().map(|_| ()).map_err(|_| "explorer.exe is not available")
}

#[cfg(target_os = "macos")]
fn reveal_platform(path: &str, is_dir: bool) -> Result<(), &'static str> {
    let mut cmd = Command::new("open");
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if !is_dir {
        cmd.arg("-R");
    }
    cmd.arg(path).spawn().map(|_| ()).map_err(|_| "open is not available")
}

/// Calls `reveal_in_file_manager` and formats a localized user-facing status message.
pub(crate) fn reveal_status(path: &str, is_dir: bool) -> String {
    let name = Path::new(path).file_name().and_then(|n| n.to_str()).filter(|n| !n.is_empty()).unwrap_or(path);
    let custom = std::env::var("LICO_OPEN_CMD").ok().filter(|s| !s.trim().is_empty()).is_some();
    match reveal_in_file_manager(path, is_dir) {
        Ok(()) if !custom && std::env::var_os("LICO_NO_AUTO_OPEN").is_some() => {
            lang::say(&format!("Opened in file manager (LICO_NO_AUTO_OPEN): {name}")).into_owned()
        }
        Ok(()) => lang::say(&format!("Opened in file manager: {name}")).into_owned(),
        Err(why) => lang::say(&format!("Could not open file manager: {why}")).into_owned(),
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/reveal_tests.rs"]
mod tests;

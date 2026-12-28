//! Cross-platform OS abstraction (`M34`): on Unix re-exports `std::os`, on Windows provides native Win32 implementations for sockets, ConPTY, process/memory inspection, clipboard, and owner-only file security.
#[cfg(unix)]
pub use std::os::{fd, linux, unix};
#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::{fd, linux, unix};
#[cfg(windows)]
pub mod clipboard;
#[cfg(windows)]
pub mod conpty;
#[cfg(windows)]
pub mod sec;
#[cfg(windows)]
pub mod sys;

use std::path::{Path, PathBuf};

/// A path from the root of the system: `/x`, and on Windows `C:\x`, `C:/x`, or UNC `\\server\share`.
pub fn rooted(path: impl AsRef<str>) -> bool {
    let p = path.as_ref().as_bytes();
    if cfg!(windows) {
        (p.len() > 2 && p[0].is_ascii_alphabetic() && p[1] == b':' && matches!(p[2], b'\\' | b'/'))
            || (p.len() > 3 && p[0] == b'\\' && p[1] == b'\\' && p[2] != b'\\')
    } else {
        p.first() == Some(&b'/')
    }
}

/// `std::fs::canonicalize`, without the `\\?\` prefix Windows adds that other programs reject.
pub fn real_path(path: impl AsRef<Path>) -> std::io::Result<PathBuf> {
    let real = std::fs::canonicalize(path)?;
    #[cfg(windows)]
    if let Some(short) = real.to_str().and_then(|p| p.strip_prefix(r"\\?\")).filter(|p| rooted(p)) {
        return Ok(short.into());
    }
    Ok(real)
}

/// Restricts a file or directory to the current owner on Windows (protected NTFS DACL).
/// On Unix, callers already set `0o600`/`0o700` modes via `OpenOptionsExt`/`DirBuilderExt`.
pub fn restrict_private(path: &Path) {
    #[cfg(windows)]
    {
        let _ = sec::restrict_owner_only(path);
    }
    #[cfg(not(windows))]
    {
        let _ = path;
    }
}

/// Whether `path` belongs to the current user (without reading `/proc/self` on Windows).
pub fn path_is_mine(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let Ok(me) = std::fs::metadata("/proc/self") else { return false };
        std::fs::metadata(path).is_ok_and(|m| m.uid() == me.uid())
    }
    #[cfg(windows)]
    {
        sec::path_is_mine(path)
    }
}

/// Replaces `target` with `new_exe`, handling Windows' lock on a running executable by renaming
/// the running image aside to `<target>.old` first (cleaned up by `cleanup_old_exe` on next start).
pub fn replace_exe(target: &Path, new_exe: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::fs::rename(new_exe, target)
    }
    #[cfg(windows)]
    {
        if std::fs::rename(new_exe, target).is_ok() {
            return Ok(());
        }
        let mut old = target.as_os_str().to_os_string();
        old.push(".old");
        let old = PathBuf::from(old);
        let _ = std::fs::remove_file(&old);
        std::fs::rename(target, &old)?;
        if let Err(err) = std::fs::rename(new_exe, target) {
            let _ = std::fs::rename(&old, target);
            return Err(err);
        }
        Ok(())
    }
}

/// Best-effort removal of `<current_exe>.old` left behind by a previous Windows in-place binary replacement.
pub fn cleanup_old_exe() {
    #[cfg(windows)]
    if let Ok(exe) = std::env::current_exe() {
        let mut old = exe.into_os_string();
        old.push(".old");
        let _ = std::fs::remove_file(PathBuf::from(old));
    }
}

/// Environment helpers for spawned child processes. On Windows no program runs without core system
/// location variables (Winsock requires `SystemRoot`), so `env_bare` retains system-only keys while
/// `env_home` isolates an account session's profile (`HOME`, `USERPROFILE`, `APPDATA`, `LOCALAPPDATA`,
/// `HOMEDRIVE`, `HOMEPATH`).
pub trait Bare {
    fn env_bare(&mut self) -> &mut Self;
    fn env_home(&mut self, home: &Path) -> &mut Self;
}

impl Bare for std::process::Command {
    fn env_bare(&mut self) -> &mut Self {
        self.env_clear();
        #[cfg(windows)]
        for key in [
            "SystemRoot", "SystemDrive", "windir", "ComSpec", "PATHEXT", "TEMP", "TMP",
            "USERPROFILE", "APPDATA", "LOCALAPPDATA", "ProgramData", "ProgramFiles",
            "ProgramFiles(x86)", "NUMBER_OF_PROCESSORS", "PROCESSOR_ARCHITECTURE", "OS",
        ] {
            if let Some(value) = std::env::var_os(key) {
                self.env(key, value);
            }
        }
        self
    }

    fn env_home(&mut self, home: &Path) -> &mut Self {
        self.env("HOME", home);
        #[cfg(windows)]
        {
            let roaming = home.join("AppData").join("Roaming");
            let local = home.join("AppData").join("Local");
            let _ = std::fs::create_dir_all(&roaming);
            let _ = std::fs::create_dir_all(&local);
            self.env("USERPROFILE", home).env("APPDATA", &roaming).env("LOCALAPPDATA", &local);
            if let Some(s) = home.to_str() {
                let bytes = s.as_bytes();
                if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
                    self.env("HOMEDRIVE", &s[..2]).env("HOMEPATH", if bytes.len() > 2 { &s[2..] } else { r"\" });
                } else {
                    self.env_remove("HOMEDRIVE").env_remove("HOMEPATH");
                }
            }
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rooted_matches_platform_paths() {
        if cfg!(windows) {
            assert!(rooted(r"C:\Users\me"));
            assert!(rooted("D:/work"));
            assert!(rooted(r"\\server\share"));
            assert!(!rooted("/usr/bin"));
            assert!(!rooted("relative"));
        } else {
            assert!(rooted("/usr/bin"));
            assert!(!rooted("relative"));
            assert!(!rooted(r"C:\Users\me"));
        }
    }

    #[test]
    fn env_home_sets_profile_vars_and_replace_exe_swaps_files() {
        let dir = std::env::temp_dir().join(format!("lico-os-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut cmd = std::process::Command::new("echo");
        cmd.env_bare().env_home(&dir);
        let envs: std::collections::BTreeMap<_, _> = cmd.get_envs().map(|(k, v)| (k.to_string_lossy().into_owned(), v.map(|x| x.to_string_lossy().into_owned()))).collect();
        assert_eq!(envs.get("HOME").and_then(|v| v.as_deref()), Some(dir.to_string_lossy().as_ref()));
        #[cfg(windows)]
        {
            assert_eq!(envs.get("USERPROFILE").and_then(|v| v.as_deref()), Some(dir.to_string_lossy().as_ref()));
            assert!(envs.get("APPDATA").and_then(|v| v.as_deref()).is_some());
            assert!(envs.get("LOCALAPPDATA").and_then(|v| v.as_deref()).is_some());
        }
        let target = dir.join("prog.bin");
        let next = dir.join("prog.new");
        std::fs::write(&target, b"old").unwrap();
        std::fs::write(&next, b"new").unwrap();
        replace_exe(&target, &next).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new");
        assert!(path_is_mine(&target));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

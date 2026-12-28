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

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Standard user-space tool directories searched alongside `PATH` so freshly installed provider
/// binaries (`claude`, `codex`, `agy`) are discovered immediately without restarting Lico.
pub fn default_program_dirs(home: Option<&Path>, local_appdata: Option<&Path>, appdata: Option<&Path>) -> Vec<PathBuf> {
    let mut extras = Vec::new();
    if let Some(home) = home {
        extras.push(home.join(".local").join("bin"));
        extras.push(home.join("bin"));
    }
    #[cfg(windows)]
    {
        let local = local_appdata.map(Path::to_path_buf).or_else(|| home.map(|h| h.join("AppData").join("Local")));
        if let Some(local) = local {
            extras.push(local.join("agy").join("bin"));
            extras.push(local.join("Programs").join("OpenAI").join("Codex").join("bin"));
        }
        let roaming = appdata.map(Path::to_path_buf).or_else(|| home.map(|h| h.join("AppData").join("Roaming")));
        if let Some(roaming) = roaming {
            extras.push(roaming.join("npm"));
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (local_appdata, appdata);
    }
    extras
}

/// Resolves a program name or path to an existing executable file across `PATH` and standard user
/// tool directories (probing `PATHEXT` with `.exe` preferred on Windows, and checking execute bits
/// on Unix). Returns `None` when the program is not installed.
pub fn find_program(program: &Path) -> Option<PathBuf> {
    let home = if cfg!(windows) {
        std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)
    } else {
        std::env::var_os("HOME").map(PathBuf::from)
    };
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let roaming = std::env::var_os("APPDATA").map(PathBuf::from);
    let extras = default_program_dirs(home.as_deref(), local.as_deref(), roaming.as_deref());
    find_program_with(program, std::env::var_os("PATH").as_deref(), std::env::var_os("PATHEXT").as_deref(), &extras)
}

/// Resolves a program name or path to an executable file across `PATH` and standard user tool
/// directories (`~/.local/bin`, `~/bin` on Unix; `%USERPROFILE%\.local\bin`, `%USERPROFILE%\bin`,
/// `%LOCALAPPDATA%\agy\bin`, `%LOCALAPPDATA%\Programs\OpenAI\Codex\bin`, `%APPDATA%\npm` on Windows).
/// Returns `program` unchanged when not found.
pub fn resolve_program(program: &Path) -> PathBuf {
    find_program(program).unwrap_or_else(|| program.to_path_buf())
}

/// Probes `program` across `path_env` and `extra_dirs` using the host OS executable rules.
pub fn find_program_with(program: &Path, path_env: Option<&OsStr>, pathext: Option<&OsStr>, extra_dirs: &[PathBuf]) -> Option<PathBuf> {
    find_program_mode(program, path_env, pathext, extra_dirs, cfg!(windows))
}

fn find_program_mode(program: &Path, path_env: Option<&OsStr>, pathext: Option<&OsStr>, extra_dirs: &[PathBuf], windows_mode: bool) -> Option<PathBuf> {
    if program.as_os_str().is_empty() {
        return None;
    }
    if windows_mode {
        let mut exts: Vec<String> = vec![".exe".to_string()];
        let raw_ext = pathext.and_then(|e| e.to_str()).unwrap_or(".EXE;.CMD;.BAT;.COM");
        for part in raw_ext.split(';').map(str::trim).filter(|s| s.starts_with('.') && s.len() > 1) {
            let lower = part.to_ascii_lowercase();
            if !exts.contains(&lower) {
                exts.push(lower);
            }
        }
        let probe = |base: &Path| -> Option<PathBuf> {
            if base.extension().is_some() {
                return base.is_file().then(|| base.to_path_buf());
            }
            for ext in &exts {
                let mut os = base.as_os_str().to_os_string();
                os.push(ext);
                let cand = PathBuf::from(os);
                if cand.is_file() {
                    return Some(cand);
                }
            }
            base.is_file().then(|| base.to_path_buf())
        };
        if program.components().count() > 1 {
            return probe(program);
        }
        let mut dirs: Vec<PathBuf> = path_env.map(|p| std::env::split_paths(p).collect()).unwrap_or_default();
        dirs.extend(extra_dirs.iter().cloned());
        for dir in dirs.into_iter().filter(|d| !d.as_os_str().is_empty()) {
            if let Some(found) = probe(&dir.join(program)) {
                return Some(found);
            }
        }
        return None;
    }
    let is_exec = |p: &Path| -> bool {
        use crate::unix::fs::PermissionsExt;
        std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    if program.components().count() > 1 {
        return is_exec(program).then(|| program.to_path_buf());
    }
    let mut dirs: Vec<PathBuf> = path_env.map(|p| std::env::split_paths(p).collect()).unwrap_or_default();
    dirs.extend(extra_dirs.iter().cloned());
    for dir in dirs.into_iter().filter(|d| d.is_absolute()) {
        let cand = dir.join(program);
        if is_exec(&cand) {
            return Some(cand);
        }
    }
    None
}

#[cfg(test)]
fn resolve_program_with(program: &Path, path_env: Option<&OsStr>, pathext: Option<&OsStr>, extra_dirs: &[PathBuf]) -> PathBuf {
    find_program_mode(program, path_env, pathext, extra_dirs, true).unwrap_or_else(|| program.to_path_buf())
}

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

/// Where the Rust programs of the person are installed. `cargo` on the `PATH` asks `RUSTUP_HOME` or the home for its toolchain, and in the home of an account there is none: every build
/// of a session stopped there. The folder holds programs only; what signs in to a registry is in `CARGO_HOME`, which is not handed on.
fn rust_tools(of: &dyn Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
    let named = of("RUSTUP_HOME").map(PathBuf::from);
    let own = of(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(|home| PathBuf::from(home).join(".rustup"));
    named.or(own).filter(|folder| folder.is_absolute() && folder.join("toolchains").is_dir())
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
        if let Some(tools) = rust_tools(&|name| std::env::var_os(name)) {
            self.env("RUSTUP_HOME", tools);
        }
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
    fn the_rust_programs_of_the_person_are_found_from_the_home_of_an_account_and_only_where_there_are_some() {
        let dir = std::env::temp_dir().join(format!("lico-os-rust-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (home, other) = (dir.join("me"), dir.join("tools"));
        let of = |named: Option<PathBuf>| {
            let home = home.clone();
            rust_tools(&move |name| match name {
                "RUSTUP_HOME" => named.clone().map(Into::into),
                "HOME" | "USERPROFILE" => Some(home.clone().into()),
                _ => None,
            })
        };
        assert_eq!(of(None), None, "no Rust there: nothing is named");
        std::fs::create_dir_all(home.join(".rustup/toolchains")).unwrap();
        std::fs::create_dir_all(other.join("toolchains")).unwrap();
        assert_eq!(of(None), Some(home.join(".rustup")));
        assert_eq!(of(Some(other.clone())), Some(other), "a place the person named goes first");
        let _ = std::fs::remove_dir_all(&dir);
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

    #[test]
    fn resolve_program_finds_cmd_shims_and_prefers_exe() {
        let dir = std::env::temp_dir().join(format!("lico-os-resolve-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let bin = dir.join("bin");
        let npm = dir.join("npm");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&npm).unwrap();
        std::fs::write(npm.join("codex.cmd"), b"@echo off\r\n").unwrap();
        std::fs::write(bin.join("claude.cmd"), b"@echo off\r\n").unwrap();
        std::fs::write(bin.join("claude.exe"), b"MZ").unwrap();
        let path_env = std::env::join_paths([&bin]).unwrap();
        assert_eq!(resolve_program_with(Path::new("claude"), Some(&path_env), Some(OsStr::new(".CMD;.EXE")), &[npm.clone()]), bin.join("claude.exe"), ".exe wins over .cmd in same dir");
        assert_eq!(resolve_program_with(Path::new("codex"), Some(&path_env), Some(OsStr::new(".EXE;.CMD;.BAT")), &[npm.clone()]), npm.join("codex.cmd"), "finds npm .cmd shim");
        assert_eq!(resolve_program_with(Path::new("missing_tool"), Some(&path_env), None, &[npm]), PathBuf::from("missing_tool"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn find_program_discovers_user_bin_and_windows_provider_dirs() {
        let dir = std::env::temp_dir().join(format!("lico-os-find-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let local_bin = dir.join(".local").join("bin");
        let agy_bin = dir.join("Local").join("agy").join("bin");
        let codex_bin = dir.join("Local").join("Programs").join("OpenAI").join("Codex").join("bin");
        std::fs::create_dir_all(&local_bin).unwrap();
        std::fs::create_dir_all(&agy_bin).unwrap();
        std::fs::create_dir_all(&codex_bin).unwrap();
        std::fs::write(agy_bin.join("agy.exe"), b"MZ").unwrap();
        std::fs::write(codex_bin.join("codex.exe"), b"MZ").unwrap();
        assert_eq!(find_program_mode(Path::new("agy"), None, None, &[agy_bin.clone(), codex_bin.clone()], true), Some(agy_bin.join("agy.exe")));
        assert_eq!(find_program_mode(Path::new("codex"), None, None, &[agy_bin, codex_bin.clone()], true), Some(codex_bin.join("codex.exe")));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let extras = default_program_dirs(Some(&dir), None, None);
            let non_exec = local_bin.join("claude");
            std::fs::write(&non_exec, b"not-runnable\n").unwrap();
            std::fs::set_permissions(&non_exec, std::fs::Permissions::from_mode(0o644)).unwrap();
            assert_eq!(find_program_with(Path::new("claude"), None, None, &extras), None, "non-executable file ignored on unix");
            let _ = std::fs::remove_file(&non_exec);
            let bin_file = local_bin.join("claude");
            let status = std::process::Command::new("sh")
                .args(["-c", "printf '#!/bin/sh\\n' > \"$1\" && chmod 755 \"$1\"", "_"])
                .arg(&bin_file)
                .status()
                .unwrap();
            assert!(status.success());
            assert_eq!(find_program_with(Path::new("claude"), None, None, &extras), Some(bin_file));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

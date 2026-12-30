//! The engine file (M17-P06): where it lives, who may have written it, whether it is the pinned release, and the open file that is run. The file is opened ONCE, checked with
//! `fstat` on the open descriptor, hashed from that descriptor and run through that descriptor (`lico_sandbox::confine_fd`), so that what runs is what was hashed.
//! No environment variable and no flag skips the hash; the only other engine is the one the owner names in the owner-only file `browser.json` of the state directory.

use super::sha256;
use std::fs::{File, OpenOptions};
use std::io::{Seek, SeekFrom};
use lico_os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// The pinned release of the engine (the record of `lico-engine`), the download page of its archive and the SHA-256 of the archive (for the person who downloads it), and the SHA-256 of the engine file Lico checks.
pub use lico_engine::{ARCHIVE_SHA256, ARCHIVE_URL, ENGINE_FILE, ENGINE_SHA256, RELEASE};
/// The number of the engine contract the host speaks (the engine's side is `lico_engine::CONTRACT`; SPEC.md of `lico-engine`).
pub const HOST_CONTRACT: u32 = 1;
// A record that names another contract does not build: the host never starts an engine of a contract it does not speak.
const _: () = assert!(HOST_CONTRACT == lico_engine::CONTRACT);
/// The owner-only file of the state directory that names an engine that is not the pinned release.
pub const SETTING_FILE: &str = "browser.json";

extern "C" {
    fn getuid() -> u32;
}
const O_NOFOLLOW: i32 = 0o400_000;
const O_CLOEXEC: i32 = 0o2_000_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Nothing is installed where it should be: the message shows where to put it.
    Absent { dir: PathBuf },
    /// A file or a directory on the way may be written by someone else, is not a plain file or directory, or is not below the home directory.
    Unsafe(&'static str),
    /// The file is not the pinned release.
    Mismatch,
    /// The owner's setting file is damaged or not owner-only.
    Setting(&'static str),
    Io(&'static str),
}

/// The hash that is expected (the product's constant; a test gives its own).
pub struct Pins<'a> {
    pub engine: &'a str,
}

#[cfg(test)]
pub const PINNED: Pins<'static> = Pins { engine: ENGINE_SHA256 };

/// What `locate` found: the open engine file (the one to run), its directory (the fence lets the program read it) and whether it is not the pinned release.
#[derive(Debug)]
pub struct Located {
    pub file: File,
    pub dir: PathBuf,
    pub unpinned: bool,
    /// The owner's own engine draws 3D (`"gpu": true` beside its `engine_dir`): the fence opens the graphics card to it.
    pub gpu: bool,
}

/// Where the host looks: the home directory, `XDG_DATA_HOME` if set, and the state directory (for the setting file).
#[derive(Clone, Debug)]
pub struct Where {
    pub home: PathBuf,
    pub xdg_data: Option<PathBuf>,
    pub state_dir: PathBuf,
}

impl Where {
    pub fn of_process(state_dir: PathBuf) -> Option<Where> {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        let xdg_data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
        home.is_absolute().then_some(Where { home, xdg_data, state_dir })
    }

    /// `DATA/lico/browser/moli-v1.1.25`, DATA being `XDG_DATA_HOME` or `HOME/.local/share`.
    pub fn pinned_dir(&self) -> PathBuf {
        let data = self.xdg_data.clone().unwrap_or_else(|| self.home.join(".local/share"));
        data.join("lico/browser").join(lico_engine::dir_name())
    }
}

fn mine(m: &std::fs::Metadata) -> bool {
    m.uid() == unsafe { getuid() }
}

/// Every directory from the one below `home` down to `dir` (itself included) is a real directory (no symbolic link), belongs to this user and cannot be written by the group or
/// others. The home directory itself is the owner's own business and is not checked.
pub fn check_chain(home: &Path, dir: &Path) -> Result<(), Problem> {
    let below = dir.strip_prefix(home).map_err(|_| Problem::Unsafe("the engine must be below the home directory"))?;
    let mut at = home.to_path_buf();
    for part in below.components() {
        at.push(part);
        let m = match std::fs::symlink_metadata(&at) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Problem::Absent { dir: dir.to_path_buf() }),
            Err(_) => return Err(Problem::Io("a directory on the way to the engine cannot be read")),
        };
        if m.file_type().is_symlink() {
            return Err(Problem::Unsafe("a directory on the way to the engine is a symbolic link"));
        }
        if !m.is_dir() {
            return Err(Problem::Unsafe("a part of the way to the engine is not a directory"));
        }
        if !mine(&m) {
            return Err(Problem::Unsafe("a directory on the way to the engine belongs to someone else"));
        }
        if m.permissions().mode() & 0o022 != 0 {
            return Err(Problem::Unsafe("a directory on the way to the engine can be written by others"));
        }
    }
    Ok(())
}

/// Opens `dir/name` once, without following a link, and checks the OPEN file: a regular file of this user that others cannot write, with an execute bit when `executable`.
fn open_checked(dir: &Path, name: &str, executable: bool) -> Result<File, Problem> {
    let file = match OpenOptions::new().read(true).custom_flags(O_NOFOLLOW | O_CLOEXEC).open(dir.join(name)) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Problem::Absent { dir: dir.to_path_buf() }),
        Err(_) => return Err(Problem::Unsafe("the engine file cannot be opened (a symbolic link, or no right to read it)")),
    };
    let m = file.metadata().map_err(|_| Problem::Io("the engine file cannot be inspected"))?;
    if !m.is_file() {
        return Err(Problem::Unsafe("the engine is not a plain file"));
    }
    if !mine(&m) {
        return Err(Problem::Unsafe("the engine file belongs to someone else"));
    }
    if m.permissions().mode() & 0o022 != 0 {
        return Err(Problem::Unsafe("the engine file can be written by others"));
    }
    if executable && m.permissions().mode() & 0o100 == 0 {
        return Err(Problem::Unsafe("the engine file is not executable"));
    }
    Ok(file)
}

fn hash_of(file: &mut File) -> Result<String, Problem> {
    file.seek(SeekFrom::Start(0)).map_err(|_| Problem::Io("the engine file cannot be read"))?;
    sha256::hex_of(&mut *file).map_err(|_| Problem::Io("the engine file cannot be read"))
}

/// The pinned engine: the directory and every parent below home are safe, the open `moli` is hashed from its descriptor.
pub fn open_pinned(home: &Path, dir: &Path, pins: &Pins<'_>) -> Result<File, Problem> {
    check_chain(home, dir)?;
    let mut engine = open_checked(dir, ENGINE_FILE, true)?;
    if hash_of(&mut engine)? != pins.engine {
        return Err(Problem::Mismatch);
    }
    Ok(engine)
}

/// An engine the owner named: safe to the same degree, but not hashed (the tab says so).
pub fn open_unpinned(home: &Path, dir: &Path) -> Result<File, Problem> {
    check_chain(home, dir)?;
    open_checked(dir, ENGINE_FILE, true)
}

/// The owner's setting: `{"engine_dir": "/absolute/path"}` in an owner-only regular file. `Ok(None)` when there is no file.
pub fn read_setting(state_dir: &Path) -> Result<Option<PathBuf>, Problem> {
    let path = state_dir.join(SETTING_FILE);
    let file = match OpenOptions::new().read(true).custom_flags(O_NOFOLLOW | O_CLOEXEC).open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(Problem::Setting("the engine setting cannot be opened")),
    };
    let m = file.metadata().map_err(|_| Problem::Setting("the engine setting cannot be inspected"))?;
    if !m.is_file() || !mine(&m) || m.permissions().mode() & 0o077 != 0 {
        return Err(Problem::Setting("the engine setting must be a plain file of this user that only the owner can use"));
    }
    let mut text = String::new();
    std::io::Read::read_to_string(&mut std::io::Read::take(&file, 4096), &mut text).map_err(|_| Problem::Setting("the engine setting cannot be read"))?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|_| Problem::Setting("the engine setting is not JSON"))?;
    let Some(dir) = value.get("engine_dir").and_then(|v| v.as_str()) else {
        // a setting that only says `auto_install`, `browser_search` (M22-P05b) or `gpu` (M31-P18: it is about an engine that is named here, and says nothing without one) names no engine; `stealth` (a setting of 0.6.2, for an engine that is gone) is read and ignored, so an old file is not an error
        return if ["auto_install", "stealth", "browser_search", "gpu"].iter().any(|k| value.get(k).is_some()) { Ok(None) } else { Err(Problem::Setting("the engine setting has no engine_dir")) };
    };
    let dir = PathBuf::from(dir);
    if !dir.is_absolute() || dir.components().any(|c| matches!(c, std::path::Component::ParentDir | std::path::Component::CurDir)) {
        return Err(Problem::Setting("engine_dir must be an absolute path without . or .."));
    }
    Ok(Some(dir))
}

/// One key of the owner's setting file: `Some(value)` when the file is a plain owner-only file of this user, is JSON (an object) and holds `name`; `None` otherwise (a missing,
/// damaged or group- or world-readable file, a link, says nothing).
pub fn setting_value(state_dir: &Path, name: &str) -> Option<serde_json::Value> {
    let file = OpenOptions::new().read(true).custom_flags(O_NOFOLLOW | O_CLOEXEC).open(state_dir.join(SETTING_FILE)).ok()?;
    let m = file.metadata().ok()?;
    if !m.is_file() || !mine(&m) || m.permissions().mode() & 0o077 != 0 {
        return None;
    }
    let mut text = String::new();
    let _ = std::io::Read::read_to_string(&mut std::io::Read::take(&file, 4096), &mut text);
    serde_json::from_str::<serde_json::Value>(&text).ok()?.get(name).cloned()
}

/// One flag of the owner's setting file: `Some(b)` when `setting_value` holds `name` as a boolean.
fn setting_flag(state_dir: &Path, name: &str) -> Option<bool> {
    setting_value(state_dir, name)?.as_bool()
}

/// Whether the owner turned the self-install off (`{"auto_install": false}` in the owner-only setting file; nothing else turns it on or off, and a missing or unreadable file leaves it on).
pub fn auto_install_off(state_dir: &Path) -> bool {
    setting_flag(state_dir, "auto_install") == Some(false)
}

/// Finds the engine to run: the owner's setting if there is one (unpinned), else the pinned release.
pub fn locate(at: &Where, pins: &Pins<'_>) -> Result<Located, Problem> {
    if let Some(dir) = read_setting(&at.state_dir)? {
        let file = open_unpinned(&at.home, &dir)?;
        return Ok(Located { file, dir, unpinned: true, gpu: setting_flag(&at.state_dir, "gpu") == Some(true) });
    }
    let dir = at.pinned_dir();
    let file = open_pinned(&at.home, &dir, pins)?;
    Ok(Located { file, dir, unpinned: false, gpu: false }) // (the pinned release draws no 3D)
}

#[cfg(test)]
#[path = "../../../tests/components/browser/unit/engine__tests.rs"]
mod tests;

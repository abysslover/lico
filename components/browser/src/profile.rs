//! The fence profile of the engine (decided by the lead under the owner's delegation, mail 149, from the second measurement; for Moli by the M20 plan, from the trial) as data: what
//! it may read, run, write, connect to and bind, its whole environment and its limits, and the few files the host writes for it. Nothing here starts anything; `lico_sandbox` does, from this data.

use lico_sandbox::{Confinement, Limits};
use std::path::{Path, PathBuf};

/// The system directories the engine runs from; those that do not exist on this machine are left out.
pub const SYSTEM_DIRS: [&str; 3] = ["/usr", "/lib", "/lib64"];
/// Files the engine reads: the loader's cache and the random source.
pub const READ_FILES: [&str; 2] = ["/etc/ld.so.cache", "/dev/urandom"];
/// The one device it writes.
pub const NULL_DEVICE: &str = "/dev/null";
/// The system's bundle of certificate authorities, in the order they are tried: the first one that is a file is read by the engine and named to it (`--ca-cert`). The engine's own default
/// (`/usr/lib/ssl/cert.pem`) is a link into `/etc` that the fence does not let it follow (MEASURED, the Moli trial).
pub const CA_BUNDLES: [&str; 4] = ["/etc/ssl/certs/ca-certificates.crt", "/etc/pki/tls/certs/ca-bundle.crt", "/etc/ssl/ca-bundle.pem", "/etc/ssl/cert.pem"];
/// The least time between two frames of the page, in milliseconds. The engine sends a frame only when the page has changed (MEASURED, the Moli trial); its default is 1000.
pub const SCREENCAST_INTERVAL_MS: u32 = 100;
/// The same for an engine that draws 3D, whose pages move all the time. MEASURED in the window with a 3D face and `--realtime`: 24 to 30 frames in a second, which is
/// then what the engine can draw; 33 ms gives 22.
pub const MOVING_INTERVAL_MS: u32 = 16;
/// What an engine that draws 3D reads and writes beyond the rest (M31-P18, MEASURED with the driver of NVIDIA behind this fence: with these three a page draws, without the list or
/// without the devices it does not; `/sys`, `/dev/dri` and the other devices of the card are not needed): the list of the drivers, and the two devices of the card.
pub const DRIVER_LIST: &str = "/etc/vulkan/icd.d";
pub const CARD_DEVICES: [&str; 2] = ["/dev/nvidiactl", "/dev/nvidia0"];
/// `RLIMIT_DATA` of the engine: the private memory it may map, not the address space (an engine reserves address space it never uses). Obscura (MEASURED, P06 probe): at 1 GiB the
/// engine cannot start (V8 fails to reserve its code range); at 2 and 3 GiB it starts and a page that allocates without end stops it; at 4 GiB the same; with no limit that
/// page runs on. Moli is a V8 engine too and starts under the same value (MEASURED, the Moli trial), so the value stays at the first one that is not flaky.
pub const DATA_LIMIT: u64 = 4 << 30;
/// Open files of the engine.
pub const OPEN_FILES: u64 = 1024;

pub struct Params<'a> {
    pub engine_dir: &'a Path,
    pub font_dir: Option<&'a Path>,
    pub scratch: &'a Path,
    pub cdp_port: u16,
    pub guard_port: u16,
    /// `http://lico:TOKEN@127.0.0.1:PORT`, the guard with the per-start credentials.
    pub proxy_url: &'a str,
    /// The system's bundle of certificate authorities (`find_ca_bundle`); without one the engine cannot check a secure site, and the tab says what it can.
    pub ca_bundle: Option<&'a Path>,
    /// The engine draws 3D: how often it sends a frame; and whether the card and its driver are on this machine (`card_is_here`), which the fence then opens to it.
    pub gpu: bool,
    pub card: bool,
}

/// Whether `exists` finds everything an engine that draws 3D needs beyond the rest (without it the engine still starts and shows every page but the 3D in it).
pub fn card_is_here(exists: &dyn Fn(&Path) -> bool) -> bool {
    exists(Path::new(DRIVER_LIST)) && CARD_DEVICES.iter().all(|d| exists(Path::new(d)))
}

pub fn existing_system_dirs() -> Vec<PathBuf> {
    SYSTEM_DIRS.iter().map(PathBuf::from).filter(|p| p.is_dir()).collect()
}

/// The first of `CA_BUNDLES` that `is_file` says is a file (a test gives its own question).
pub fn find_ca_bundle(is_file: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    CA_BUNDLES.iter().map(PathBuf::from).find(|p| is_file(p))
}

/// The file the host writes for the engine's font library: the system fonts, the Korean font directory when there is one, and a cache directory the engine may write. The engine has no
/// option for a font directory; its library reads this file (`FONTCONFIG_FILE`) instead of the system's own configuration, which the fence does not let it read.
pub fn fontconfig_file(font_dir: Option<&Path>, cache_dir: &Path) -> String {
    let mut dirs = String::from("<dir>/usr/share/fonts</dir>");
    if let Some(d) = font_dir {
        dirs.push_str(&format!("<dir>{}</dir>", xml_text(&d.to_string_lossy())));
    }
    format!("<?xml version=\"1.0\"?><fontconfig>{dirs}<cachedir>{}</cachedir></fontconfig>\n", xml_text(&cache_dir.to_string_lossy()))
}

fn xml_text(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Where the host writes the font file and where the font library caches, both in the engine's scratch directory.
pub fn fontconfig_path(scratch: &Path) -> PathBuf {
    scratch.join("fonts.conf")
}

pub fn font_cache_dir(scratch: &Path) -> PathBuf {
    scratch.join("fc-cache")
}

/// The confinement: read and run the engine's directory and the system directories; read the loader cache, the random source, the certificate bundle and the font directory; write one
/// scratch directory and `/dev/null`; TCP to the guard's port ONLY; bind the CDP port; the environment is the engine's own home and temporary directory (the scratch directory), its
/// font file and the proxy; the working directory is the scratch directory. There is no port 80 or 443.
pub fn confinement(p: &Params<'_>, system_dirs: &[PathBuf]) -> Confinement {
    let mut read_exec = vec![p.engine_dir.to_path_buf()];
    read_exec.extend(system_dirs.iter().cloned());
    let mut read: Vec<PathBuf> = READ_FILES.iter().map(PathBuf::from).collect();
    if let Some(ca) = p.ca_bundle {
        read.push(ca.to_path_buf());
    }
    if let Some(f) = p.font_dir {
        read.push(f.to_path_buf());
    }
    let mut read_write = vec![p.scratch.to_path_buf(), PathBuf::from(NULL_DEVICE)];
    if p.gpu && p.card {
        read.push(DRIVER_LIST.into());
        read_write.extend(CARD_DEVICES.map(PathBuf::from));
    }
    let scratch = p.scratch.to_string_lossy().into_owned();
    let mut env: Vec<(String, String)> = vec![("HOME".into(), scratch.clone()), ("TMPDIR".into(), scratch), ("FONTCONFIG_FILE".into(), fontconfig_path(p.scratch).to_string_lossy().into_owned())];
    // the engine's library reads one of these spellings; all go to the guard, and no variable lets any address go around it
    for name in ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy", "ALL_PROXY"] {
        env.push((name.into(), p.proxy_url.into()));
    }
    Confinement {
        read_exec,
        read,
        read_write,
        connect_ports: vec![p.guard_port],
        bind_ports: vec![p.cdp_port],
        env,
        cwd: p.scratch.to_path_buf(),
        limits: Limits { address_space: None, data: Some(DATA_LIMIT), cpu_seconds: None, open_files: Some(OPEN_FILES) },
        ..Confinement::default()
    }
}

/// The engine's arguments: `serve` on the loopback address and the CDP port, with the layout and the resources (without them there are no pictures), the frame interval, and the certificate bundle
/// when there is one. An engine that draws 3D runs in the time of the clock (`--realtime`): without it a page that loads its scene while it animates did not finish loading in 60 seconds on a busy computer, and with it did (MEASURED).
/// The proxy goes by the environment, never by an argument (a command line is readable by others).
pub fn args(p: &Params<'_>) -> Vec<String> {
    let mut a: Vec<String> = ["serve", "--host", "127.0.0.1", "--port"].map(String::from).to_vec();
    a.push(p.cdp_port.to_string());
    a.extend(["--layout", "--resource"].map(String::from));
    if p.gpu {
        a.push("--realtime".into());
    }
    a.push("--screencast-interval-ms".into());
    a.push(if p.gpu { MOVING_INTERVAL_MS } else { SCREENCAST_INTERVAL_MS }.to_string());
    if let Some(ca) = p.ca_bundle {
        a.push("--ca-cert".into());
        a.push(ca.to_string_lossy().into_owned());
    }
    a.extend(["--log-level", "warn"].map(String::from));
    a
}

#[cfg(test)]
#[path = "../../../tests/components/browser/unit/profile__tests.rs"]
mod tests;

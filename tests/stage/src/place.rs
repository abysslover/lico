//! Where things are: the repository, the built program, and a private folder for one test.

use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

pub fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().expect("the repository is there")
}

/// The folder of the built program (`LICO_BUILD_ROOT`, `LICO_BUILD_PROFILE`), with the names it is started under beside it.
pub fn build() -> PathBuf {
    static ONCE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    ONCE.get_or_init(|| {
        let root = std::env::var_os("LICO_BUILD_ROOT").map(PathBuf::from).unwrap_or_else(|| repo().join("private/build"));
        let profile = std::env::var("LICO_BUILD_PROFILE").unwrap_or_else(|_| "release".into());
        assert!(matches!(profile.as_str(), "gate" | "release"), "unknown LICO_BUILD_PROFILE: {profile}");
        let folder = root.join("host_hostd").join(profile);
        assert!(folder.join("lico").exists(), "the program is not built: {}", folder.join("lico").display());
        for role in ["lico-host", "lico-cred", "lico-candidate-a2"] {
            let link = folder.join(role);
            if std::fs::read_link(&link).ok().as_deref() != Some(Path::new("lico")) {
                let _ = std::fs::remove_file(&link);
                if let Err(cause) = std::os::unix::fs::symlink("lico", &link) {
                    assert_eq!(cause.kind(), std::io::ErrorKind::AlreadyExists, "{}: {cause}", link.display()); // (another test process made it)
                }
            }
        }
        folder
    })
    .clone()
}

fn private(path: &Path) {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(path).unwrap_or_else(|cause| panic!("{}: {cause}", path.display()));
}

/// A folder of the owner alone, short enough for the path of a socket also when the repository lies deep.
pub fn short_base(name: &str) -> PathBuf {
    let near = repo().join("private").join(name);
    // `cargo xtask` gives a run a folder of its own and looks afterwards for what a test left in it
    if let Some(given) = std::env::var_os("LICO_STAGE_FOLDERS") {
        let given = PathBuf::from(given).join(name);
        private(&given);
        return given;
    }
    if near.as_os_str().len() <= 62 {
        private(&near);
        return near;
    }
    let run = PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() }));
    let root = if run.is_dir() { run } else { PathBuf::from(std::env::var_os("HOME").expect("HOME")).join(".cache") }.join("lico-p");
    private(&root.join(name));
    root.join(name)
}

/// A private folder of one test; it goes when the value is dropped.
pub struct Folder(PathBuf);

impl Folder {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Folder {
        let path = short_base("runs").join(format!("run-{}", lico_util::random::random_hex(4)));
        private(&path);
        Folder(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// A folder inside, made.
    pub fn folder(&self, name: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(&path).unwrap_or_else(|cause| panic!("{}: {cause}", path.display()));
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // a process that is just ending may still write one more file, and a test may have closed a folder
        for _ in 0..50 {
            if std::fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            opened(&self.0);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        eprintln!("left behind: {}", self.0.display());
    }
}

fn opened(at: &Path) {
    let Ok(meta) = at.symlink_metadata() else { return };
    if meta.is_dir() {
        let _ = std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o700));
        for entry in std::fs::read_dir(at).into_iter().flatten().flatten() {
            opened(&entry.path());
        }
    }
}

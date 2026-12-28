//! Takes the files that are sent: one new folder with a name nobody can guess, for its owner only, in the temporary folder of this computer. The paths are said once every
//! byte is there; a copy that stops half way takes its folder away again.

use std::fs::{DirBuilder, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use lico_os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::json;

use super::paths::{me, names, text};
use super::{say, write_failed};

const MARK: &str = "lico-files-";

/// A new folder in the first temporary folder that takes one.
fn folder() -> std::io::Result<PathBuf> {
    let set = ["TMPDIR", "TEMP", "TMP"].iter().filter_map(|name| std::env::var_os(name).map(PathBuf::from)).filter(|p| p.is_absolute());
    let mut last = ErrorKind::NotFound.into();
    for base in set.chain(["/tmp", "/var/tmp", "/usr/tmp"].map(PathBuf::from)) {
        let made = base.join(format!("{MARK}{}", lico_util::random::random_hex(8)));
        match DirBuilder::new().mode(0o700).create(&made) {
            Ok(()) => return Ok(made),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Takes away the folders of earlier copies of this user that are older than `days`.
fn clean(base: &Path, days: u64) {
    let old = SystemTime::now().checked_sub(Duration::from_secs(days * 86_400));
    for name in names(base).unwrap_or_default().iter().filter(|n| n.starts_with(MARK)) {
        let path = base.join(name);
        let Ok(seen) = std::fs::symlink_metadata(&path) else { continue };
        if seen.is_dir() && seen.uid() == me() && old.zip(seen.modified().ok()).is_some_and(|(old, at)| at < old) {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}

fn fill(made: &Path, list: &[(String, u64)]) -> std::io::Result<Vec<String>> {
    let mut from = std::io::stdin().lock();
    let mut paths = Vec::with_capacity(list.len());
    for (name, size) in list {
        if name.is_empty() || name == "." || name == ".." || name.contains('/') {
            return Err(ErrorKind::InvalidInput.into());
        }
        let path = made.join(name);
        let mut out = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path)?;
        if std::io::copy(&mut (&mut from).take(*size), &mut out)? != *size {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        out.flush()?;
        paths.push(text(&path).ok_or(ErrorKind::InvalidInput)?.to_string());
    }
    Ok(paths)
}

/// `names`: a JSON list of pairs, the name of a file and its bytes, in the order they come on standard input.
pub fn receive(names: &str, days: u64) {
    let made = match folder() {
        Ok(made) => made,
        Err(e) => return say(&format!("LICO_ERR={}", write_failed(&e))),
    };
    clean(made.parent().unwrap_or(Path::new("/")), days);
    let list: Result<Vec<(String, u64)>, _> = serde_json::from_str::<serde_json::Value>(names).map_err(|_| ErrorKind::InvalidInput.into()).and_then(|v| {
        let pairs = v.as_array().map(|all| all.iter().map(|p| Some((p.get(0)?.as_str()?.to_string(), p.get(1)?.as_u64()?))).collect::<Option<Vec<_>>>());
        pairs.flatten().ok_or_else(|| ErrorKind::InvalidInput.into())
    });
    match list.and_then(|list| fill(&made, &list)) {
        Ok(paths) => say(&format!("LICO_OK={}", json!(paths))),
        Err(e) => {
            let _ = std::fs::remove_dir_all(&made);
            say(&format!("LICO_ERR={}", write_failed(&e)));
        }
    }
}

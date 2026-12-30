//! The global rules of the person in the home of an account (`M33-P49`, card 49).
//!
//! A program reads the rules a person has for all projects from its own folder (`~/.claude/CLAUDE.md`, `~/.codex/AGENTS.md`, `~/.gemini/GEMINI.md`). A session of an account has a home of its
//! own and never saw them. Each start of such a session copies the file there, to be read only, with a first line that says which file to change instead. A file the account has of its own stays as
//! it is: only a copy that is still what Lico wrote (its sum is kept beside it) is renewed or taken away. The person can turn it off (`global_rules` in the settings).

use lico_os::unix::fs::OpenOptionsExt;
use lico_util::sha256::hex_of;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Rules longer than this are no rules: they would fill the context of every session.
const MAX_BYTES: u64 = 256 * 1024;

/// The file of the person and the folder and name of its copy.
struct Rules {
    from: PathBuf,
    folder: PathBuf,
    name: &'static str,
}

fn rules_of(provider: &str, owner_home: &Path, owner_folder: Option<PathBuf>, account_home: &Path, provider_home: &Path) -> Option<Rules> {
    let (from, folder, name) = match provider {
        "claude" => (owner_folder.unwrap_or_else(|| owner_home.join(".claude")), provider_home.to_path_buf(), "CLAUDE.md"),
        "codex" => (owner_folder.unwrap_or_else(|| owner_home.join(".codex")), provider_home.to_path_buf(), "AGENTS.md"),
        "agy" => (owner_home.join(".gemini"), account_home.join(".gemini"), "GEMINI.md"),
        _ => return None,
    };
    Some(Rules { from: from.join(name), folder, name })
}

/// Brings the copy of an account up to date, before one of its sessions starts. What cannot be done is left: a session without the rules is better than none.
pub(crate) fn sync(on: bool, provider: &str, account_home: &Path, provider_home: &Path) {
    let Some(owner) = crate::account_skills::owner_home() else { return };
    let variable = if provider == "codex" { "CODEX_HOME" } else { "CLAUDE_CONFIG_DIR" };
    let own = std::env::var_os(variable).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(rules) = rules_of(provider, &owner, own, account_home, provider_home) {
        if let Err(cause) = put(on, &rules) {
            eprintln!("lico-host: the global rules did not reach an account provider={provider} cause={:?}", cause.kind());
        }
    }
}

fn put(on: bool, rules: &Rules) -> std::io::Result<()> {
    let copy = rules.folder.join(rules.name);
    let sum = rules.folder.join(format!(".{}.lico-copy", rules.name));
    let is = |path: &Path| std::fs::symlink_metadata(path).ok();
    if is(&rules.folder).is_some_and(|m| !m.is_dir()) || lico_os::real_path(&rules.from).ok().zip(lico_os::real_path(&copy).ok()).is_some_and(|(a, b)| a == b) {
        return Ok(()); // a link in the place of the folder is not followed; the file of the person is no copy of itself
    }
    let there = is(&copy);
    if let Some(meta) = &there {
        let written = std::fs::read_to_string(&sum).unwrap_or_default();
        if !meta.is_file() || meta.len() > 2 * MAX_BYTES || written.trim() != hex_of(&std::fs::read(&copy)?) {
            return Ok(()); // the account's own
        }
    }
    let wanted = if on { read(&rules.from).map(|text| format!("<!-- A copy that Lico renews at the start of every session. To change a rule, change {} -->\n{text}", rules.from.display())) } else { None };
    let Some(wanted) = wanted else {
        if there.is_some() {
            remove(&copy)?;
            remove(&sum)?;
        }
        return Ok(());
    };
    if there.is_some() && std::fs::read(&copy)? == wanted.as_bytes() {
        return Ok(());
    }
    std::fs::create_dir_all(&rules.folder)?;
    // the sum goes first: a start that breaks off between the two leaves the old copy, which then counts as the account's own only until the sum fits again
    write(&sum, hex_of(wanted.as_bytes()).as_bytes())?;
    write(&copy, wanted.as_bytes())
}

/// The text of a regular file (a link of the person to one counts), when it is one of rules: not empty, not too long.
fn read(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok().filter(|m| m.is_file() && m.len() <= MAX_BYTES)?;
    let mut text = String::with_capacity(meta.len() as usize);
    std::fs::File::open(path).ok()?.take(MAX_BYTES).read_to_string(&mut text).ok()?;
    (!text.trim().is_empty()).then_some(text)
}

fn remove(path: &Path) -> std::io::Result<()> {
    crate::account_skills::make_removable(path);
    match std::fs::remove_file(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        done => done,
    }
}

/// Writes a file that is read only, whole or not at all.
fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let next = path.with_file_name(format!(".lico-rules-{}-{}", std::process::id(), lico_util::random::random_hex(6)));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&next)?;
    let done = file.write_all(bytes).and_then(|()| file.sync_all()).and_then(|()| {
        drop(file);
        remove(path)?; // Windows replaces no file that is read only
        std::fs::rename(&next, path)?;
        lico_os::restrict_private(path);
        let mut rights = std::fs::metadata(path)?.permissions();
        rights.set_readonly(true);
        std::fs::set_permissions(path, rights)
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&next);
    }
    done
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/account_rules_tests.rs"]
mod tests;

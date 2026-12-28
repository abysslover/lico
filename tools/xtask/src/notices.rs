//! Third-party notices of the single executable, assembled from the crates it is built from.
//!
//! Every package of `Cargo.lock` whose source cargo fetched gets its name, version, license expression and the license and notice files its source ships; identical texts are written once and name
//! the crates that carry them. The result is committed as `src/host/hostd/NOTICES.txt` and compiled into the program.

use crate::toml;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const FILE: &str = "src/host/hostd/NOTICES.txt";

const ALLOWED: [&str; 14] = [
    "MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib", "Unicode-3.0", "Unicode-DFS-2016", "0BSD", "CC0-1.0", "BSL-1.0", "Apache-2.0 WITH LLVM-exception", "Unlicense", "LGPL-2.1-or-later",
];

/// One crate, as its source says it.
pub struct Crate {
    pub name: String,
    pub version: String,
    pub license: String,
    pub authors: Vec<String>,
    pub repository: String,
    /// The license and notice files, in the order of their names.
    pub texts: Vec<String>,
}

/// The unpacked sources of the crates: of `CARGO_HOME`, else of `private/cargo-home`.
pub fn sources(repo: &Path) -> Result<PathBuf, String> {
    let home = std::env::var_os("CARGO_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| repo.join("private/cargo-home"));
    let mut found: Vec<PathBuf> = std::fs::read_dir(home.join("registry/src")).into_iter().flatten().flatten().map(|e| e.path()).collect();
    found.sort();
    found.into_iter().next().ok_or_else(|| "the crate sources are not in the local registry (build once first)".to_string())
}

/// The crates of the Linux build: those of the lock file whose source cargo fetched. The lock file also names crates of other platforms, which are neither downloaded nor compiled into this program.
pub fn crates(repo: &Path, sources: &Path) -> Result<Vec<Crate>, String> {
    let lock = toml::parse(&std::fs::read_to_string(repo.join("Cargo.lock")).map_err(|e| format!("Cargo.lock: {e}"))?)?;
    let mut named: Vec<(String, String)> = Vec::new();
    for package in lock["package"].as_array().ok_or("Cargo.lock names no package")? {
        let word = |key: &str| package[key].as_str().unwrap_or("").to_string();
        if word("source").starts_with("registry+") && sources.join(format!("{}-{}", word("name"), word("version"))).is_dir() {
            named.push((word("name"), word("version")));
        }
    }
    named.sort();
    named.into_iter().map(|(name, version)| read(sources, name, version)).collect()
}

fn read(sources: &Path, name: String, version: String) -> Result<Crate, String> {
    let folder = sources.join(format!("{name}-{version}"));
    let manifest = std::fs::read_to_string(folder.join("Cargo.toml")).map_err(|e| format!("{name} {version}: {e}"))?;
    let package = package_words(&manifest).map_err(|e| format!("{name} {version}: {e}"))?;
    let word = |key: &str| package[key].as_str().unwrap_or("").to_string();
    let mut files: Vec<PathBuf> = std::fs::read_dir(&folder).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).filter(|p| p.is_file() && is_notice(&p.file_name().unwrap_or_default().to_string_lossy())).collect();
    files.sort();
    let mut texts = Vec::new();
    for file in files {
        let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        texts.push(String::from_utf8_lossy(&bytes).replace("\r\n", "\n").replace('\r', "\n").trim().to_string());
    }
    let license = if word("license").is_empty() { word("license-file") } else { word("license") };
    let authors = package["authors"].as_array().into_iter().flatten().filter_map(|a| a.as_str().map(str::to_string)).collect();
    Ok(Crate { license, authors, repository: word("repository"), name, version, texts })
}

/// What the notices need of the `[package]` table of a manifest. The rest of a foreign manifest is not read: it may hold what `toml::parse` does not know (a text over several lines).
fn package_words(manifest: &str) -> Result<serde_json::Value, String> {
    let mut wanted = String::new();
    let mut inside = false;
    let mut open = false;
    for line in manifest.lines() {
        if open {
            wanted += &format!("{line}\n");
            open = !line.trim_end().ends_with(']');
        } else if line.starts_with('[') {
            inside = line.trim() == "[package]";
        } else if inside && ["license", "license-file", "authors", "repository"].contains(&line.split('=').next().unwrap_or("").trim()) {
            wanted += &format!("{line}\n");
            open = line.trim_end().ends_with('[');
        }
    }
    toml::parse(&wanted)
}

/// Whether a file of this name states a license: `LICENSE`, `licence-mit`, `COPYING.txt`, `NOTICE`, `UNLICENSE`.
pub fn is_notice(name: &str) -> bool {
    let name = name.to_lowercase();
    ["license", "licence", "copying", "notice", "unlicense"].iter().any(|word| name.strip_prefix(word).is_some_and(|rest| rest.is_empty() || rest.starts_with(['-', '_', '.'])))
}

/// Whether the project can use a crate with this license expression: every `AND` part needs an accepted license among its `OR` choices.
pub fn acceptable(expression: &str) -> bool {
    let plain = expression.replace(['(', ')'], " ").split_whitespace().collect::<Vec<_>>().join(" ");
    plain.split(" AND ").all(|part| part.split(" OR ").flat_map(|choice| choice.split('/')).any(|choice| ALLOWED.contains(&choice.trim())))
}

/// The notices as they must be committed.
pub fn text(crates: &[Crate]) -> String {
    let mut out: Vec<String> = [
        "THIRD-PARTY NOTICES",
        "",
        "The Lico executable is built from its own source, which is under the MIT License (see `lico licenses`, first part), and from",
        "the open-source crates listed here. Each crate is listed with its license expression; where the expression offers a choice",
        "the program may be used under any one of the licenses named. The license and notice texts the crates ship follow, each once.",
        "",
        "== CRATES ==",
    ]
    .map(str::to_string)
    .into();
    let or = |text: &str, other: &str| if text.is_empty() { other.to_string() } else { text.to_string() };
    for c in crates {
        out.push(format!("{} {} | {} | {}", c.name, c.version, or(&c.license, "NO LICENSE FIELD"), or(&c.authors.join("; "), "(authors not stated)")));
    }
    out.extend(["", "== CRATES THAT SHIP NO LICENSE TEXT =="].map(str::to_string));
    for c in crates.iter().filter(|c| c.texts.is_empty()) {
        out.push(format!(
            "{} {}: license field '{}'; the crate ships no license file and states no copyright holder here. Its repository, {}, is where its license and copyright are stated; the license text it is offered under follows the crate list (the MIT License text below).",
            c.name, c.version, c.license, or(&c.repository, "not stated")
        ));
    }
    out.extend(["", "== LICENSE AND NOTICE TEXTS =="].map(str::to_string));
    // each text once, in the order of the first crate that carries it
    let mut order: Vec<&str> = Vec::new();
    let mut carried: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for c in crates {
        for text in &c.texts {
            if !carried.contains_key(text.as_str()) {
                order.push(text);
            }
            carried.entry(text).or_default().insert(format!("{} {}", c.name, c.version));
        }
    }
    let line = "-".repeat(78);
    for text in order {
        let by = carried[text].iter().cloned().collect::<Vec<_>>().join(", ");
        out.extend([String::new(), line.clone(), format!("Carried by: {by}"), line.clone(), text.to_string()]);
    }
    out.join("\n") + "\n"
}

/// What is wrong with the committed notices, or with the licenses the program is built from.
pub fn problems(crates: &[Crate], committed: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut missing = false;
    for c in crates {
        let name = format!("{} {}", c.name, c.version);
        if !committed.contains(&format!("{name} | ")) {
            missing = true;
            found.push(format!("{name}: not listed in the notices"));
        }
        if c.license.is_empty() {
            found.push(format!("{name}: no license field"));
        } else if !acceptable(&c.license) {
            found.push(format!("{name}: license '{}' is not one the project accepts", c.license));
        }
        if c.texts.is_empty() && c.authors.is_empty() && c.repository.is_empty() {
            found.push(format!("{name}: ships no license text and names neither an author nor a repository"));
        }
    }
    if missing {
        found.push("not listed means one of two things: a crate of the Linux build is new (`cargo xtask notices --write`), or `cargo metadata` or `cargo fetch` without a platform filter unpacked the crates of other platforms into the registry (take those folders away, the packed crates stay)".into());
    } else if committed != text(crates) {
        found.push(format!("{FILE} is not what the crates say: `cargo xtask notices --write`"));
    }
    found
}

/// `cargo xtask notices [--write]`.
pub fn run(repo: &Path, write: bool) -> Result<usize, String> {
    let crates = crates(repo, &sources(repo)?)?;
    let file = repo.join(FILE);
    if write {
        std::fs::write(&file, text(&crates)).map_err(|e| format!("{FILE}: {e}"))?;
    }
    let found = problems(&crates, &std::fs::read_to_string(&file).map_err(|e| format!("{FILE}: {e}"))?);
    if found.is_empty() { Ok(crates.len()) } else { Err(found.join("\n")) }
}

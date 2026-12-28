//! `cargo xtask gate`: everything that must hold for a commit. The checks that read come first and are all made, so one run names all that is wrong; then the program is built once, and the tests
//! of the program and of the tools and last the stage (`crate::stage`) run against it. The components are not run: a receipt says that their tests passed on these very bytes.
//!
//! `--staged` is the commit's own form: what is tested is what lies in the folder, so that must be what the commit takes.

use crate::stage::{self, Bench, Ran, Refused, OF_A_HOOK};
use crate::{components, files, toml};
use serde_json::Value;
use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

pub const STAGE: &str = "lico-stage";

/// The commit that is being made. Git names its index in the environment, for `git commit FILE` and `git commit -a` have one of their own; builds and tests ask git about folders of
/// their own, so the names are taken out of the environment once they are read here.
struct Commit<'a> {
    root: &'a Path,
    of_a_hook: Vec<(&'static str, OsString)>,
}

impl Commit<'_> {
    fn new(root: &Path) -> Commit<'_> {
        Commit { root, of_a_hook: OF_A_HOOK.iter().filter_map(|name| Some((*name, std::env::var_os(name)?))).collect() }
    }

    fn git(&self, args: &[&str]) -> Result<String, String> {
        let done = Command::new("git").arg("-C").arg(self.root).args(args).envs(self.of_a_hook.iter().cloned()).output().map_err(|e| format!("git: {e}"))?;
        if done.status.success() { Ok(String::from_utf8_lossy(&done.stdout).into_owned()) } else { Err(format!("git {}: {}", args.join(" "), String::from_utf8_lossy(&done.stderr).trim())) }
    }

    /// The files that lie here otherwise than the commit takes them: changed and not staged, or not known to git.
    fn unlike(&self) -> Result<Vec<String>, String> {
        let mut unlike = lines(&self.git(&["-c", "core.quotePath=off", "diff", "--name-only", "--no-ext-diff"])?);
        unlike.extend(lines(&self.git(&["-c", "core.quotePath=off", "ls-files", "--others", "--exclude-standard"])?));
        Ok(unlike)
    }

    /// The state of the tree, to be compared after the run: the commit, what is staged, and the bytes that lie beside it.
    fn state(&self) -> Result<String, String> {
        let mut all = String::new();
        for args in [&["rev-parse", "HEAD"][..], &["ls-files", "-s"], &["diff", "--no-ext-diff"], &["ls-files", "--others", "--exclude-standard"]] {
            all += &self.git(args)?;
        }
        Ok(all)
    }
}

fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_string).collect()
}

/// The packages whose tests the gate runs itself: every member that is no component and has a test, the stage last.
pub fn packages(root: &Path) -> Result<Vec<String>, String> {
    let read = |file: &Path| toml::parse(&std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?).map_err(|e| format!("{}: {e}", file.display()));
    let workspace = read(&root.join("Cargo.toml"))?;
    let mut found = Vec::new();
    for member in workspace["workspace"]["members"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|member| !member.starts_with("components/")) {
        let name = read(&root.join(member).join("Cargo.toml"))?["package"]["name"].as_str().ok_or_else(|| format!("{member}/Cargo.toml has no package name"))?.to_string();
        if name != STAGE && has_a_test(&root.join(member)) {
            found.push(name);
        }
    }
    found.push(STAGE.to_string());
    Ok(found)
}

fn has_a_test(folder: &Path) -> bool {
    std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).any(|path| {
        if path.is_dir() {
            return has_a_test(&path);
        }
        path.extension().is_some_and(|e| e == "rs") && std::fs::read_to_string(&path).is_ok_and(|text| text.contains("#[test]"))
    })
}

/// What can be seen without building.
fn read_only(commit: &Commit, toolchain: &str, staged: bool) -> Result<Vec<String>, String> {
    let (root, mut wrong) = (commit.root, Vec::new());
    if staged {
        wrong.extend(commit.unlike()?.into_iter().map(|file| format!("{file}: it lies here otherwise than the commit takes it, so the tests would not be of the commit: stage it or take it away")));
    }
    wrong.extend(files::problems(root, &files::of_the_tree(root)?)?);
    wrong.extend(components::check(root));
    wrong.extend(components::verify(root, toolchain).into_iter().map(|why| format!("{why} (cargo xtask test --stale --record runs its tests)")));
    Ok(wrong)
}

pub fn run(root: &Path, toolchain: &str, staged: bool) -> Result<(), Refused> {
    let commit = Commit::new(root);
    let before = commit.state()?;
    let wrong = read_only(&commit, toolchain, staged)?;
    if !wrong.is_empty() {
        return Err(Refused { failed: wrong, broken: Vec::new() });
    }
    let changed = lines(&commit.git(&["-c", "core.quotePath=off", "diff", "--name-only", "HEAD"])?);
    let release = files::Table::read(root)?;
    let release = release.of_the_release(&changed);
    if !release.is_empty() {
        println!("the bytes of the release may change ({}): run `cargo xtask accept` and `cargo xtask stage --release` before it goes out", release.join(", "));
    }
    for of_a_hook in OF_A_HOOK {
        std::env::remove_var(of_a_hook); // from here on git is asked by builds and tests, about folders of their own
    }
    let bench = Bench::new(root, false)?;
    let mut all = vec![bench.build_program()?];
    for package in packages(root)? {
        // the tests of one that does not build are red, and the others are run all the same
        all.push(bench.tests(&package, &[]).unwrap_or_else(|why| Ran { name: package.clone(), failed: vec![format!("{package}: {why}")], ..Ran::default() }));
    }
    if commit.state()? != before {
        all.push(Ran { failed: vec!["the tree was changed while its tests ran, so they are of no commit: run it again".to_string()], ..Ran::default() });
    }
    stage::tell(&bench, &all, true)
}

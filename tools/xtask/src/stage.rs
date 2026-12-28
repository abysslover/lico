//! `cargo xtask stage [WORD...]`: builds the program and runs the tests with the real program (`tests/stage`) whose names hold one of the words, or all of them.
//! A warning of the build is a failure. The commit gate runs it before the Python suite, which goes as its tests are written here.

use std::path::{Path, PathBuf};
use std::process::Command;

/// One executable stands for every role: the name it is started under says which.
const ROLES: [&str; 3] = ["lico-host", "lico-cred", "lico-candidate-a2"];

/// The arguments that link with the `lld` of the toolchain, as every other build of this folder does, so that no build throws away what another one made.
fn linker(rustc_says: &str, sysroot: &str, given: &str) -> String {
    let host = rustc_says.lines().find_map(|l| l.strip_prefix("host: ")).unwrap_or_default();
    let place = Path::new(sysroot).join("lib/rustlib").join(host).join("bin/gcc-ld");
    if host.is_empty() || given.contains("-fuse-ld=lld") || !place.join("ld.lld").is_file() {
        return given.to_string();
    }
    format!("{given} -C link-arg=-B{} -C link-arg=-fuse-ld=lld", place.display()).trim().to_string()
}

fn said_by(program: &str, args: &[&str]) -> String {
    Command::new(program).args(args).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

/// The warnings of a build, without the lines that only count them.
fn warnings(said: &str) -> Vec<&str> {
    said.lines().filter(|l| l.starts_with("warning:") && !(l.contains("generated") && l.contains("warning"))).collect()
}

fn cargo(root: &Path, target: &Path, flags: &str, args: &[&str]) -> Result<(), String> {
    let mut run = Command::new("cargo");
    run.args(args).args(["--profile", "gate", "--locked", "--offline", "--target-dir"]).arg(target).current_dir(root).env("RUSTFLAGS", flags);
    let done = run.output().map_err(|e| format!("cargo: {e}"))?;
    let said = String::from_utf8_lossy(&done.stderr);
    if !done.status.success() {
        return Err(format!("cargo {} failed:\n{said}", args.join(" ")));
    }
    match warnings(&said) {
        none if none.is_empty() => Ok(()),
        some => Err(format!("cargo {} printed {} warning(s) and none is allowed:\n{}", args.join(" "), some.len(), some.join("\n"))),
    }
}

fn link_roles(folder: &Path) -> Result<(), String> {
    for role in ROLES {
        let link = folder.join(role);
        if std::fs::read_link(&link).is_ok_and(|to| to == Path::new("lico")) {
            continue;
        }
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink("lico", &link).map_err(|e| format!("{}: {e}", link.display()))?;
    }
    Ok(())
}

pub fn run(root: &Path, words: &[String]) -> Result<(), String> {
    let root = root.canonicalize().map_err(|e| format!("{}: {e}", root.display()))?;
    let build = std::env::var_os("LICO_BUILD_ROOT").map(PathBuf::from).unwrap_or_else(|| root.join("private/build"));
    let target = build.join("host_hostd");
    let flags = linker(&said_by("rustc", &["-vV"]), &said_by("rustc", &["--print", "sysroot"]), &std::env::var("RUSTFLAGS").unwrap_or_default());
    cargo(&root, &target, &flags, &["build", "-p", "lico", "-p", "lico-host", "-p", "lico-fake-engine", "--bins"])?;
    link_roles(&target.join("gate"))?;
    cargo(&root, &target, &flags, &["test", "-p", "lico-stage", "--no-run"])?;
    let mut tests = Command::new("cargo");
    tests.args(["test", "--quiet", "-p", "lico-stage", "--profile", "gate", "--locked", "--offline", "--target-dir"]).arg(&target).arg("--").args(words);
    tests.current_dir(&root).env("RUSTFLAGS", &flags).env("LICO_BUILD_ROOT", &build).env("LICO_BUILD_PROFILE", "gate");
    match tests.status() {
        Ok(end) if end.success() => Ok(()),
        Ok(end) => Err(format!("the tests with the real program: {end}")),
        Err(e) => Err(format!("cargo: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_warning_is_seen_and_the_line_that_counts_them_is_not_one() {
        let said = "   Compiling a\nwarning: unused variable: `x`\n  --> a.rs:1\nwarning: `a` (lib) generated 1 warning\n";
        assert_eq!(warnings(said), ["warning: unused variable: `x`"]);
        assert!(warnings("    Finished `gate` profile\n").is_empty());
    }

    #[test]
    fn the_linker_is_named_only_where_it_is_and_only_once() {
        let folder = std::env::temp_dir().join(format!("lico-xtask-linker-{}", std::process::id()));
        let place = folder.join("lib/rustlib/x/bin/gcc-ld");
        std::fs::create_dir_all(&place).unwrap();
        let (says, root) = ("rustc 1\nhost: x\n", folder.to_str().unwrap());
        assert_eq!(linker(says, root, "-g"), "-g", "no lld in the toolchain");
        std::fs::write(place.join("ld.lld"), "").unwrap();
        let named = linker(says, root, "");
        assert_eq!(named, format!("-C link-arg=-B{} -C link-arg=-fuse-ld=lld", place.display()));
        assert_eq!(linker(says, root, &named), named);
        assert_eq!(linker("", root, ""), "");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

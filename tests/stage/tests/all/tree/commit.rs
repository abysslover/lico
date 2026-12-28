//! The commit the program carries (`src/host/hostd/build.rs`): the variable `LICO_COMMIT` when it is set, else the commit of the checkout, with `-dirty` after it when the program has changes,
//! else `unknown`. The script is compiled alone and run in throw-away repositories, as cargo runs it.

use super::sources::{git, write};
use lico_stage::{build, repo, Folder};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The compiled script, once for all tests.
fn script() -> &'static Path {
    static ONCE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    ONCE.get_or_init(|| {
        let built = build().join("commit_script_of_the_tests");
        let mut rustc = Command::new("rustc");
        let done = rustc.args(["--edition", "2021", "-o"]).arg(&built).arg(repo().join("src/host/hostd/build.rs")).output().unwrap();
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
        built
    })
}

/// A repository with one commit; the package is a folder below its top, as in the real tree.
fn package(folder: &Folder) -> PathBuf {
    let top = folder.folder("repo");
    write(&top, &[("pkg/src/main.rs", "fn main() {}\n"), ("pkg/Cargo.toml", "[package]\n"), ("other.txt", "no part of the package\n")]);
    git(&top, &["init", "-q", "-b", "trunk"]);
    commit(&top, "first");
    top
}

fn commit(top: &Path, words: &str) {
    git(top, &["add", "-A"]);
    git(top, &["commit", "-q", "-m", words]);
}

fn head(top: &Path) -> String {
    git(top, &["rev-parse", "--short=7", "HEAD"]).trim().to_string()
}

/// What the script asked cargo to do.
struct Said {
    commit: String,
    watched: Vec<String>,
    variables: Vec<String>,
    warnings: Vec<String>,
    package: PathBuf,
}

impl Said {
    fn watches(&self) -> BTreeSet<PathBuf> {
        self.watched.iter().filter_map(|path| self.package.join(path).canonicalize().ok()).collect()
    }
}

fn run(package: &Path, more: &[(&str, &str)]) -> Said {
    let mut run = Command::new(script());
    run.current_dir(package).env_clear().env("PATH", std::env::var_os("PATH").unwrap()).env("CARGO_MANIFEST_DIR", package).env("OUT_DIR", package);
    run.env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_SYSTEM", "/dev/null").envs(more.iter().copied());
    let done = run.output().unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let said = String::from_utf8(done.stdout).unwrap();
    let all = |start: &str| said.lines().filter_map(|line| line.strip_prefix(start)).map(str::to_string).collect::<Vec<_>>();
    let commits = all("cargo:rustc-env=LICO_BUILT_COMMIT=");
    assert_eq!(commits.len(), 1, "{said}");
    let (watched, variables, warnings) = (all("cargo:rerun-if-changed="), all("cargo:rerun-if-env-changed="), all("cargo:warning="));
    Said { commit: commits[0].clone(), watched, variables, warnings, package: package.to_path_buf() }
}

#[test]
fn a_clean_checkout_gives_its_commit_and_only_a_change_of_the_package_makes_it_dirty() {
    let folder = Folder::new();
    let top = package(&folder);
    let (pkg, clean) = (top.join("pkg"), head(&top));
    assert!(clean.len() == 7 && clean.chars().all(|c| c.is_ascii_hexdigit()));
    let now = || run(&pkg, &[]).commit;
    assert_eq!(now(), clean);
    write(&top, &[("other.txt", "changed outside the package\n"), ("stray.txt", "new, outside\n")]);
    assert_eq!(now(), clean, "tests and notes change all the time, the program does not");
    write(&pkg, &[("src/main.rs", "fn main() { }\n")]);
    assert_eq!(now(), format!("{clean}-dirty"));
    git(&top, &["checkout", "--", "pkg/src/main.rs"]);
    assert_eq!(now(), clean);
    write(&pkg, &[("src/new.rs", "\n")]);
    assert_eq!(now(), format!("{clean}-dirty"), "a file git does not know yet is a change too");
}

#[test]
fn a_change_of_a_component_is_one_of_the_program_and_its_receipt_is_not() {
    let folder = Folder::new();
    let top = package(&folder);
    write(&top, &[("components/c/src/lib.rs", "pub fn f() {}\n"), ("components/c/RECEIPT.json", "{}\n")]);
    commit(&top, "a component");
    let (pkg, clean, c) = (top.join("pkg"), head(&top), top.join("components/c").canonicalize().unwrap());
    let first = run(&pkg, &[]);
    assert_eq!(first.commit, clean);
    let watches = first.watches();
    assert!(watches.contains(&c.join("src")), "cargo must look at a component's sources again");
    assert!(!watches.contains(c.parent().unwrap()) && !watches.contains(&c.join("RECEIPT.json")), "and not build again for its receipt or its text");
    write(&c, &[("RECEIPT.json", "{\"recorded\": 1}\n")]);
    assert_eq!(run(&pkg, &[]).commit, clean);
    write(&c, &[("src/lib.rs", "pub fn f() { }\n")]);
    assert_eq!(run(&pkg, &[]).commit, format!("{clean}-dirty"));
    git(&top, &["checkout", "--", "components/c/src/lib.rs"]);
    write(&c, &[("src/new.rs", "\n")]);
    assert_eq!(run(&pkg, &[]).commit, format!("{clean}-dirty"));
    write(&c, &[("Cargo.toml", "[package]\nname = \"c\"\n")]);
    assert!(run(&pkg, &[]).watches().contains(&c.join("Cargo.toml")));
}

#[test]
fn a_checkout_that_cannot_say_what_changed_is_not_called_clean() {
    let folder = Folder::new();
    let top = package(&folder);
    let clean = head(&top);
    std::fs::write(top.join(".git/index"), "not an index").unwrap(); // the commit can still be read, the state of the tree cannot
    assert_eq!(run(&top.join("pkg"), &[]).commit, format!("{clean}-dirty"));
}

#[test]
fn the_variable_wins_and_a_value_that_is_no_commit_is_said_and_ignored() {
    let folder = Folder::new();
    let top = package(&folder);
    let (pkg, clean) = (top.join("pkg"), head(&top));
    for (given, taken) in [("ABCDEF0123456789abcdef0123456789abcdef01", "abcdef0"), ("abcdef0-dirty", "abcdef0-dirty"), ("1234567", "1234567"), ("", &clean)] {
        assert_eq!(run(&pkg, &[("LICO_COMMIT", given)]).commit, taken, "{given:?}");
    }
    for bad in ["not a commit", "123456", "v1.2.3", "abcdef0; rm -rf", "abcdef0-dirty-dirty", "g123456"] {
        let said = run(&pkg, &[("LICO_COMMIT", bad)]);
        assert!(said.commit == clean && said.warnings.iter().any(|w| w.contains("LICO_COMMIT")), "{bad:?}: {} {:?}", said.commit, said.warnings);
    }
}

#[test]
fn without_a_checkout_or_without_git_the_commit_is_unknown() {
    let folder = Folder::new();
    let loose = folder.folder("loose/pkg");
    write(&loose, &[("src/main.rs", "fn main() {}\n")]);
    assert_eq!(run(&loose, &[("GIT_CEILING_DIRECTORIES", folder.path().to_str().unwrap())]).commit, "unknown", "an exported tree");
    let (pkg, nowhere) = (package(&folder).join("pkg"), folder.folder("empty"));
    let no_git = ("PATH", nowhere.to_str().unwrap());
    assert_eq!(run(&pkg, &[no_git]).commit, "unknown", "a computer without git");
    assert_eq!(run(&pkg, &[no_git, ("LICO_COMMIT", "abcdef0")]).commit, "abcdef0");
}

#[test]
fn cargo_builds_again_when_the_commit_or_the_variable_changes_also_in_a_worktree() {
    let folder = Folder::new();
    let top = package(&folder);
    let side = folder.join("side");
    git(&top, &["worktree", "add", "-q", "-b", "feature", side.to_str().unwrap()]);
    let pkg = side.join("pkg");
    let before = run(&pkg, &[]);
    assert!(before.variables.iter().any(|name| name == "LICO_COMMIT"));
    let own = PathBuf::from(git(&pkg, &["rev-parse", "--absolute-git-dir"]).trim());
    let common = pkg.join(git(&pkg, &["rev-parse", "--git-common-dir"]).trim()).canonicalize().unwrap();
    let watched: BTreeSet<PathBuf> = before.watched.iter().map(|path| plain(&pkg.join(path))).collect();
    for path in [own.join("HEAD"), common.join("refs/heads/feature"), common.join("packed-refs"), pkg.join("src")] {
        assert!(watched.contains(&plain(&path)), "{} is not watched: {:?}", path.display(), before.watched);
    }
    write(&pkg, &[("src/main.rs", "fn main() { }\n")]);
    git(&pkg, &["commit", "-q", "-a", "-m", "second"]);
    let after = run(&pkg, &[]).commit;
    assert!(after == head(&pkg) && after != before.commit);
}

/// The path without links in the part of it that is there: what is watched need not be there yet (the packed refs).
fn plain(path: &Path) -> PathBuf {
    let there = path.parent().unwrap().canonicalize().unwrap_or_else(|_| path.parent().unwrap().to_path_buf());
    path.canonicalize().unwrap_or_else(|_| there.join(path.file_name().unwrap()))
}

/// Cargo takes a watched path that is missing as changed at every build, and then compiles and links the whole program again each time.
#[test]
fn every_path_that_cargo_is_told_to_watch_is_there_in_the_real_package() {
    let package = repo().join("src/host/hostd");
    let said = run(&package, &[]);
    let missing: Vec<_> = said.watched.iter().filter(|path| !path.contains(".git") && !package.join(path).exists()).collect();
    assert!(missing.is_empty(), "{missing:?}");
    assert!(said.watched.len() >= 7, "{:?}", said.watched);
}

#[test]
fn the_profile_of_the_gate_builds_fast() {
    let gate = lico_xtask::toml::parse(&std::fs::read_to_string(repo().join("Cargo.toml")).unwrap()).unwrap()["profile"]["gate"].take();
    let wanted = [("inherits", "dev".into()), ("opt-level", 0.into()), ("debug", "line-tables-only".into()), ("incremental", true.into()), ("codegen-units", serde_json::Value::from(16))];
    for (name, value) in wanted {
        assert_eq!(gate[name], value, "{name}");
    }
    assert_eq!(gate["package"]["*"]["opt-level"], 2, "what is not ours is built once and runs fast");
}

/// The seam that lets the system tests name a made-up release server is only in a build with the feature `install_seam` (`cargo xtask system`).
#[test]
fn the_program_has_no_way_to_name_another_address_or_hash_of_the_browser_engine() {
    let read = |path: &Path| String::from_utf8_lossy(&std::fs::read(path).unwrap()).to_ascii_lowercase();
    let holds = |program: &str, words: &str| program.contains(&words.to_ascii_lowercase());
    let program = read(&build().join("lico"));
    assert!(!holds(&program, "LICO_INSTALL_SEAM_FILE"), "the seam is in the plain build");
    assert!(holds(&program, "https://github.com/lexmount/moli/releases/download/v1.1.25/moli-x86_64-unknown-linux-gnu.tar.gz"));
    assert!(!holds(&program, "obscura"), "the engine that was given up is not named");
    let with_the_seam = build().join("../../system/release/lico");
    if with_the_seam.exists() {
        assert!(holds(&read(&with_the_seam), "LICO_INSTALL_SEAM_FILE"), "the look can tell a build that has it");
    }
}

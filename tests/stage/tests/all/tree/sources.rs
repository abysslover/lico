//! The files of a tree as a guard reads them: what git tracks, or, where there is no `.git` (an exported tree), what is no product of a build.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

const SKIPPED: [&str; 7] = [".git", "private", "target", "__pycache__", ".venv", "venv", "node_modules"];

/// A hook tells git which repository it works on; these runs are told by their folder.
fn of_no_hook(run: &mut Command) {
    for of_a_hook in ["GIT_INDEX_FILE", "GIT_DIR", "GIT_WORK_TREE", "GIT_PREFIX"] {
        run.env_remove(of_a_hook);
    }
}

pub fn git(root: &Path, args: &[&str]) -> String {
    let mut run = Command::new("git");
    run.arg("-C").arg(root).args(args).env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_SYSTEM", "/dev/null");
    for (name, value) in [("NAME", "t"), ("EMAIL", "t@example.invalid")] {
        run.env(format!("GIT_AUTHOR_{name}"), value).env(format!("GIT_COMMITTER_{name}"), value);
    }
    of_no_hook(&mut run);
    let done = run.output().unwrap();
    assert!(done.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&done.stderr));
    String::from_utf8(done.stdout).unwrap()
}

/// The texts of files as the last commit has them, all of one run of git: a run for each took half a minute while other tests kept the disk busy.
pub fn committed(root: &Path, files: &[String]) -> BTreeMap<String, String> {
    let mut run = Command::new("git");
    run.arg("-C").arg(root).args(["cat-file", "--batch"]).stdin(Stdio::piped()).stdout(Stdio::piped());
    of_no_hook(&mut run);
    let mut run = run.spawn().unwrap();
    let asked: String = files.iter().map(|name| format!("HEAD:{name}\n")).collect();
    let mut to = run.stdin.take().unwrap();
    let writes = std::thread::spawn(move || to.write_all(asked.as_bytes()).unwrap());
    let given = run.wait_with_output().unwrap();
    writes.join().unwrap();
    assert!(given.status.success(), "{}", given.status);
    let (mut rest, mut all) = (&given.stdout[..], BTreeMap::new());
    for name in files {
        // `<object> blob <size>`, the bytes, a line end
        let end = rest.iter().position(|b| *b == b'\n').unwrap();
        let head = std::str::from_utf8(&rest[..end]).unwrap();
        let size: usize = head.split(' ').nth(2).filter(|_| head.contains(" blob ")).unwrap_or_else(|| panic!("{name}: {head}")).parse().unwrap();
        all.insert(name.clone(), String::from_utf8(rest[end + 1..end + 1 + size].to_vec()).unwrap());
        rest = &rest[end + 2 + size..];
    }
    all
}

/// The names git gives for `ls-files` with these arguments.
pub fn listed(root: &Path, args: &[&str]) -> Vec<String> {
    git(root, &[&["ls-files", "-z"], args].concat()).split('\0').filter(|name| !name.is_empty()).map(str::to_string).collect()
}

fn walk(root: &Path, at: &Path, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(at).unwrap().flatten() {
        let (path, name) = (entry.path(), entry.file_name().to_string_lossy().to_string());
        if !entry.file_type().unwrap().is_dir() {
            found.push(path.strip_prefix(root).unwrap().to_str().unwrap().to_string());
        } else if !SKIPPED.contains(&name.as_str()) && !name.starts_with("build") {
            walk(root, &path, found); // a directory `build…` is a product, a file of that name is source
        }
    }
}

/// The names of the source files of a tree.
pub fn names(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    if root.join(".git").exists() {
        found = listed(root, &[]);
    } else {
        walk(root, root, &mut found);
    }
    found.sort_by(|a, b| a.split('/').cmp(b.split('/')));
    found.dedup();
    found
}

/// The file as it is on the disk; none for what is gone, a link, or no text.
pub fn text(root: &Path, name: &str) -> Option<String> {
    let path = root.join(name);
    let kind = std::fs::symlink_metadata(&path).ok()?;
    if !kind.is_file() {
        return None;
    }
    String::from_utf8(std::fs::read(path).ok()?).ok().filter(|text| !text.contains('\0'))
}

/// Those of these files that are text, in the order given. 64 are read at a time: a disk that others keep busy then gives them in a third of the time that eight take.
pub fn read(root: &Path, names: &[String]) -> Vec<(String, String)> {
    let some = |names: &[String]| -> Vec<_> { names.iter().filter_map(|name| text(root, name).map(|text| (name.clone(), text))).collect() };
    std::thread::scope(|threads| {
        let parts: Vec<_> = names.chunks(names.len().div_ceil(64).max(1)).map(|part| threads.spawn(move || some(part))).collect();
        parts.into_iter().flat_map(|part| part.join().unwrap()).collect()
    })
}

/// Every source file that is text.
pub fn texts(root: &Path) -> Vec<(String, String)> {
    read(root, &names(root))
}

/// The Rust sources of the program, its components, its tools and its tests, with those git does not know yet and does not ignore.
pub fn rust(root: &Path) -> BTreeMap<String, String> {
    let mut found = names(root);
    if root.join(".git").exists() {
        found.extend(listed(root, &["--others", "--exclude-standard"]));
    }
    found.retain(|name| name.ends_with(".rs") && ["components/", "src/host/", "tests/", "tools/"].iter().any(|top| name.starts_with(top)));
    read(root, &found).into_iter().collect()
}

/// Writes the files of a small tree.
pub fn write(root: &Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        std::fs::create_dir_all(root.join(name).parent().unwrap()).unwrap();
        std::fs::write(root.join(name), text).unwrap();
    }
}

#[test]
fn the_sources_are_what_is_tracked_as_it_is_now_and_what_is_new_and_not_ignored() {
    let folder = lico_stage::Folder::new();
    let root = folder.path();
    let at = |name: &str| root.join("components/a").join(name);
    write(root, &[("components/a/kept.rs", "fn c() {}\n"), ("components/a/changed.rs", "fn old() {}\n"), ("components/a/gone.rs", "fn g() {}\n")]);
    write(root, &[("tools/note.txt", "no source\n"), ("other/outside.rs", "of no root\n"), (".gitignore", "ignored.rs\n")]);
    git(root, &["init", "-q"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "first"]);
    std::fs::write(at("changed.rs"), "fn new() {}\n").unwrap();
    std::fs::remove_file(at("gone.rs")).unwrap();
    std::fs::write(at("untracked.rs"), "fn u() {}\n").unwrap();
    std::fs::write(at("ignored.rs"), "fn i() {}\n").unwrap();
    let found: Vec<_> = rust(root).into_iter().collect();
    let wanted = [("components/a/changed.rs", "fn new() {}\n"), ("components/a/kept.rs", "fn c() {}\n"), ("components/a/untracked.rs", "fn u() {}\n")];
    assert_eq!(found, wanted.map(|(name, text)| (name.to_string(), text.to_string())));

    let plain = lico_stage::Folder::new();
    write(plain.path(), &[("src/host/x.rs", "fn fb() {}\n"), ("target/src/host/y.rs", "a product\n")]);
    assert_eq!(rust(plain.path()).into_keys().collect::<Vec<_>>(), ["src/host/x.rs"], "a tree without git is walked");
}

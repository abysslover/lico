//! The third-party notices: which crates are named, which licenses are accepted, what is said when the committed text is not what the crates say.

use lico_xtask::notices::{acceptable, crates, is_notice, problems, text};
use std::fs;
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("notices").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("sources")).unwrap();
    dir
}

fn locked(root: &Path, names: &[&str]) {
    let of = |name: &&str| format!("[[package]]\nname = \"{name}\"\nversion = \"1.0.0\"\nsource = \"registry+https://example.org/index\"\nchecksum = \"00\"\n\n");
    fs::write(root.join("Cargo.lock"), format!("version = 4\n\n[[package]]\nname = \"own\"\nversion = \"1.0.0\"\n\n{}", names.iter().map(of).collect::<String>())).unwrap();
}

fn unpacked(root: &Path, name: &str, package: &str, files: &[(&str, &str)]) {
    let folder = root.join("sources").join(format!("{name}-1.0.0"));
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("Cargo.toml"), format!("[package]\nname = \"{name}\"\ndescription = \"\"\"\nover\nlines [\n\"\"\"\n{package}\n[dependencies.x]\nlicense = \"none of it\"\n")).unwrap();
    for (file, text) in files {
        fs::write(folder.join(file), text).unwrap();
    }
}

#[test]
fn a_text_is_written_once_and_names_every_crate_that_carries_it() {
    let root = scratch("notices-text");
    locked(&root, &["beta", "alpha", "of-another-system", "bare"]);
    unpacked(&root, "beta", "license = \"MIT\"\nauthors = [\n    \"B One\",\n    \"B Two\",\n]", &[("LICENSE-MIT", "the same\r\nwords\n\n"), ("README.md", "not this")]);
    unpacked(&root, "alpha", "license = \"MIT OR Apache-2.0\"", &[("LICENSE-APACHE", "first of alpha"), ("license", "the same\nwords"), ("NOTICE", "a notice")]);
    unpacked(&root, "bare", "license = \"ISC\"\nrepository = \"https://example.org/bare\"", &[]);
    let all = crates(&root, &root.join("sources")).unwrap();
    assert_eq!(all.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["alpha", "bare", "beta"], "neither the program itself nor a crate that was not fetched");
    let written = text(&all);
    let line = "-".repeat(78);
    let end = format!("== LICENSE AND NOTICE TEXTS ==\n\n{line}\nCarried by: alpha 1.0.0\n{line}\nfirst of alpha\n\n{line}\nCarried by: alpha 1.0.0\n{line}\na notice\n\n{line}\nCarried by: alpha 1.0.0, beta 1.0.0\n{line}\nthe same\nwords\n");
    assert!(written.ends_with(&end), "{written}");
    let list = "== CRATES ==\nalpha 1.0.0 | MIT OR Apache-2.0 | (authors not stated)\nbare 1.0.0 | ISC | (authors not stated)\nbeta 1.0.0 | MIT | B One; B Two\n\n== CRATES THAT SHIP NO LICENSE TEXT ==\nbare 1.0.0: license field 'ISC'; ";
    assert!(written.contains(list) && written.contains("Its repository, https://example.org/bare, is where"), "{written}");
    assert_eq!(problems(&all, &written), Vec::<String>::new());
    assert!(problems(&all, &written.replace("a notice", "another")).concat().contains("is not what the crates say"));
}

#[test]
fn a_crate_that_is_not_listed_or_whose_license_is_not_accepted_or_not_stated_is_named() {
    let root = scratch("notices-problems");
    locked(&root, &["good", "strange", "silent"]);
    unpacked(&root, "good", "license = \"MIT\"\nauthors = [\"G\"]", &[]);
    let one = text(&crates(&root, &root.join("sources")).unwrap());
    unpacked(&root, "strange", "license = \"GPL-3.0\"\nauthors = [\"S\"]", &[]);
    unpacked(&root, "silent", "", &[]);
    let said = problems(&crates(&root, &root.join("sources")).unwrap(), &one);
    for wanted in ["silent 1.0.0: not listed in the notices", "silent 1.0.0: no license field", "silent 1.0.0: ships no license text and names neither an author nor a repository", "strange 1.0.0: not listed in the notices", "strange 1.0.0: license 'GPL-3.0' is not one the project accepts"] {
        assert!(said.iter().any(|line| line == wanted), "{wanted}\n{said:?}");
    }
    assert!(!said.iter().any(|line| line.starts_with("good")), "{said:?}");
}

#[test]
fn an_expression_is_accepted_when_every_part_of_it_offers_a_license_the_project_takes() {
    for good in ["MIT", "MIT OR GPL-3.0", "MIT/Apache-2.0", "(MIT OR Apache-2.0) AND Unicode-3.0", "Apache-2.0 WITH LLVM-exception OR MIT"] {
        assert!(acceptable(good), "{good}");
    }
    for bad in ["GPL-3.0", "MIT AND GPL-3.0", "", "MITX", "(MIT OR ISC) AND (GPL-2.0 OR GPL-3.0)"] {
        assert!(!acceptable(bad), "{bad}");
    }
    for file in ["LICENSE", "LICENCE.md", "license-mit", "COPYING", "NOTICE.txt", "UNLICENSE", "License_1_0"] {
        assert!(is_notice(file), "{file}");
    }
    for file in ["LICENSES", "README", "noticeboard.md", "src"] {
        assert!(!is_notice(file), "{file}");
    }
}

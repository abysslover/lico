//! The records of solid files (`src/solid_records.rs`), on small git trees written for the purpose: when a change inside a solid file keeps those that use it out,
//! when a record has to be earned again, and when it goes.

use lico_xtask::solid_records::{record, records, shown, shown_together, solid_change, stale, Got, HEADER};
use super::solid_tree::*;
use std::fs;
use std::process::Command;

fn why_not(root: &std::path::Path, path: &str) -> String {
    solid_change(path, None, root).expect_err("the change asks those that use the component").expect("the file has a record")
}

fn another_body() -> String {
    KEEP_TEXT.replace("self.solid += more;", "self.solid = self.solid + more;")
}

#[test]
fn a_change_inside_a_solid_file_keeps_those_that_use_it_out_once_its_record_is_earned_again() {
    let root = a_tree(&scratch("solid_change"), true);
    write(&root, KEEP, &another_body());
    assert!(why_not(&root, KEEP).starts_with("its record is of another content of the file"), "a file that changed has to earn its record again");
    assert_eq!(stale(&root).unwrap(), [(KEEP.to_string(), "the file changed since it was measured")]);
    earns(&root, KEEP);
    assert_eq!(stale(&root).unwrap(), []);
    assert_eq!(solid_change(KEEP, None, &root), Ok(()));

    let bare = a_tree(&scratch("solid_change_bare"), false);
    write(&bare, KEEP, &another_body());
    assert_eq!(solid_change(KEEP, None, &bare), Err(None), "a file with no record is asked about as it was");
    assert_eq!(solid_change("tests/solid.toml", None, &root), Err(None), "no source of a component");
}

#[test]
fn a_solid_file_asks_those_that_use_it_when_its_promise_or_the_tests_of_its_component_changed() {
    let (at, body) = (scratch("solid_asks"), another_body());
    let (promise, value, line) = ("what it promises changed", "a text or a number in the bodies of its functions changed", "a line of the tests of its component was taken away or changed");
    let changed = |old: &str, new: &str| { assert!(body.contains(old)); body.replace(old, new) };
    for (n, (said, keep, other)) in [
        (promise, changed("pub const CAP: usize = 4;", "pub const CAP: usize = 5;"), None),
        (promise, changed("more: usize) -> bool", "more: usize, _why: &str) -> bool"), None),
        (value, changed("return false;", "return more == 0;"), None),
        (value, changed("return false;", "return \"no\" == \"yes\";"), None),
        (value, changed("return false;", "return 'n' == 'y';"), None),
        (line, body.clone(), Some((KEEP_TESTS, KEEP_TESTS_TEXT.replace("4);", "5);")))),
        (line, body.clone(), Some((CONTRACT, "\n".to_string()))),
        (line, changed("solid: 4 }.add(1)", "solid: 4 }.add(2)"), None),
    ].into_iter().enumerate() {
        let root = a_tree(&at.join(n.to_string()), true);
        write(&root, KEEP, &keep);
        if let Some((name, text)) = &other {
            write(&root, name, text);
        }
        earns(&root, KEEP);
        assert!(why_not(&root, KEEP).starts_with(said), "{n}: {said}: {}", why_not(&root, KEEP));
    }

    let root = a_tree(&at.join("later"), true);
    write(&root, KEEP, &body);
    earns(&root, KEEP);
    write(&root, CONTRACT, &format!("{CONTRACT_TEXT}#[test]\nfn one_more() {{}}\n"));
    assert!(why_not(&root, KEEP).starts_with("its record is of other tests of the component"), "tests that changed after the measure are not the tests that noticed");
    assert_eq!(stale(&root).unwrap(), [(KEEP.to_string(), "the tests of its component changed since it was measured")]);
    earns(&root, KEEP);
    assert_eq!(solid_change(KEEP, None, &root), Ok(()), "a test that was added takes nothing away");
    write(&root, KEEP, &format!("{body}// a note\n"));
    earns(&root, KEEP);
    assert_eq!(solid_change(KEEP, None, &root), Ok(()), "a comment is no promise");

    commit(&root, "bodies and a test");
    let first = git(&root, &["rev-list", "--max-parents=0", "HEAD"]).trim().to_string();
    let capped = body.replace("pub const CAP: usize = 4;", "pub const CAP: usize = 5;");
    write(&root, KEEP, &capped);
    earns(&root, KEEP);
    commit(&root, "another cap");
    write(&root, KEEP, &capped.replace("return false;", "return more > CAP;"));
    earns(&root, KEEP);
    assert_eq!(solid_change(KEEP, None, &root), Ok(()), "against the commit before it, only a body changed");
    assert!(solid_change(KEEP, Some(&first), &root).unwrap_err().unwrap().starts_with(promise), "against the first commit, the cap changed too");

    let new = "components/a/src/fresh.rs";
    write(&root, new, "pub fn f() -> bool {\n    true\n}\n");
    earns(&root, new);
    assert_eq!(why_not(&root, new), "the file is new");
}

#[test]
fn a_file_one_change_of_which_went_unnoticed_gets_no_record_and_loses_the_one_it_had() {
    let root = a_tree(&scratch("solid_lost"), true);
    let missed = Got { built: 5, noticed: 4, missed: vec![(8, "gt".into(), "if self.solid + more > CAP {".into())], ..Got::default() };
    let nothing = Got { no_build: 2, ..Got::default() };
    let recorded = |got: &Got| record(&[(KEEP.to_string(), got.clone())].into(), &root).unwrap();
    assert_eq!(recorded(&missed), [""; 0]);
    assert!(records(&root).is_empty());
    assert_eq!(recorded(&nothing), [""; 0], "a file no change of which was built has shown nothing");
    assert!(!nothing.holds() && !missed.holds() && all_noticed().holds());
    assert_eq!(recorded(&all_noticed()), [KEEP]);
    assert_eq!(stale(&root).unwrap(), []);
    fs::remove_file(root.join(KEEP)).unwrap();
    assert_eq!(stale(&root).unwrap(), [(KEEP.to_string(), "no source of a component is there")], "the record of a file that is gone is to be taken away");

    let said = |args: &[&str]| {
        let done = Command::new(env!("CARGO_BIN_EXE_xtask")).arg("solid").args(args).arg("--root").arg(&root).output().unwrap();
        (done.status.code(), String::from_utf8(done.stdout).unwrap())
    };
    assert_eq!(said(&["list"]), (Some(0), format!("to measure again     5 changes  {KEEP}  (no source of a component is there)\n1 record(s), 1 to measure again\n")));
    assert_eq!(said(&["verify"]).0, Some(1), "a record that is not of the tree is a fault");
    assert_eq!(said(&["again"]), (Some(0), "every record is of the tree as it is (1 of files that are gone taken away)\n".to_string()));
    assert_eq!(said(&["list"]), (Some(0), "0 record(s), 0 to measure again\n".to_string()));
    for wrong in [&["measure"][..], &["measure", "Cargo.toml"], &["mesure", KEEP], &["measure", KEEP, "--wrokers", "2"], &["changes"]] {
        assert_eq!(said(wrong), (Some(2), String::new()), "{wrong:?}");
    }
}

#[test]
fn the_records_are_written_in_order_each_in_the_same_five_lines() {
    let root = a_tree(&scratch("solid_written"), false);
    let other = "components/a/src/a.rs";
    write(&root, other, "pub fn f() -> bool {\n    true\n}\n");
    earns(&root, KEEP);
    earns(&root, other);
    let found = records(&root);
    let line = |path: &str| format!("\n[[solid]]\nfile = \"{path}\"\nsource = \"{}\"\ntests = \"{}\"\nchanges = 5\n", found[path].source, found[path].tests);
    assert_eq!(text(&root, "tests/solid.toml"), format!("{HEADER}{}{}", line(other), line(KEEP)));
    assert_eq!(found[KEEP].source, lico_xtask::sha256::hex(KEEP_TEXT.as_bytes()));
    assert_eq!(found[KEEP].tests, found[other].tests, "the tests are those of the whole component");
}

#[test]
fn many_files_of_a_commit_are_read_at_once_as_each_by_itself() {
    let root = a_tree(&scratch("solid_shown"), true);
    let gone = "components/a/src/does_not_exist.rs";
    write(&root, KEEP, "changed since\n");
    let asked: Vec<String> = [KEEP, gone, KEEP_TESTS, CONTRACT].map(str::to_string).into();
    let got = shown_together(&root, "HEAD", &asked);
    assert_eq!(got, asked.iter().map(|path| (path.clone(), shown(&root, "HEAD", path))).collect());
    assert_eq!((got[gone].as_deref(), got[KEEP].as_deref(), got[CONTRACT].as_deref()), (None, Some(KEEP_TEXT), Some(CONTRACT_TEXT)));
    assert!(shown_together(&root, "HEAD", &[]).is_empty());
}

#[test]
fn external_tests_components_dir_is_tracked_by_solid_records() {
    let root = a_tree(&scratch("solid_ext_tests"), true);
    let ext = "tests/components/a/ext.rs";
    let ext_text = "#[test]\nfn ext_ok() { assert_eq!(lico_a::keep::CAP, 4); }\n";
    write(&root, ext, ext_text);
    assert_eq!(stale(&root).unwrap(), [(KEEP.to_string(), "the tests of its component changed since it was measured")]);
    earns(&root, KEEP);
    commit(&root, "add external test");

    // Adding another external test keeps previous test lines intact once re-earned.
    let ext2 = "tests/components/a/unit/more.rs";
    write(&root, ext2, "#[test]\nfn more_ok() {}\n");
    assert_eq!(stale(&root).unwrap(), [(KEEP.to_string(), "the tests of its component changed since it was measured")]);
    earns(&root, KEEP);
    assert_eq!(solid_change(KEEP, None, &root), Ok(()));

    // Changing a line in the external test is caught by solid_change against HEAD.
    write(&root, ext, &ext_text.replace("4);", "5);"));
    earns(&root, KEEP);
    assert!(why_not(&root, KEEP).starts_with("a line of the tests of its component was taken away or changed"));
}

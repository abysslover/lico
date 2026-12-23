//! The contract of `lico-testkit`: its two public names and the invariants of `SPEC.md`, through the public names only.

use lico_testkit::{copied, stand_in};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lico_testkit_contract_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn mode(path: &std::path::Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

#[test]
fn a_stand_in_holds_the_text_it_was_given_byte_for_byte_and_is_a_program_of_its_owner_alone() {
    let dir = scratch("text");
    let program = dir.join("a name with a space");
    let text = "#!/bin/sh\nprintf '%s|' \"$@\"\n# a line with \"quotes\", a $variable, a `tick` and no end of line";
    stand_in(&program, text);
    assert_eq!(std::fs::read(&program).unwrap(), text.as_bytes());
    assert_eq!(mode(&program), 0o700);
    assert_eq!(Command::new(&program).args(["one", "two words"]).output().unwrap().stdout, b"one|two words|");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_copy_has_the_bytes_and_the_mode_of_what_it_copies_and_writes_over_what_was_there() {
    let dir = scratch("copy");
    let (data, program, to) = (dir.join("data"), dir.join("program"), dir.join("to"));
    let bytes: Vec<u8> = (0..70_000u32).map(|i| (i * 131 + 7) as u8).collect();
    std::fs::write(&data, &bytes).unwrap();
    std::fs::set_permissions(&data, std::fs::Permissions::from_mode(0o640)).unwrap();
    copied(&data, &to);
    assert_eq!((std::fs::read(&to).unwrap(), mode(&to)), (bytes, 0o640));
    stand_in(&program, "#!/bin/sh\necho copied\n");
    copied(&program, &to);
    assert_eq!((mode(&to), Command::new(&to).output().unwrap().stdout), (0o700, b"copied\n".to_vec()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_cannot_be_written_or_copied_is_a_failed_test_not_a_test_that_goes_on() {
    let dir = scratch("refused");
    let missing = dir.join("no such folder").join("program");
    assert!(std::panic::catch_unwind(|| stand_in(&missing, "#!/bin/sh\n")).is_err());
    assert!(std::panic::catch_unwind(|| stand_in(&dir, "#!/bin/sh\n")).is_err(), "a folder is no place for a program");
    assert!(std::panic::catch_unwind(|| copied(&missing, &dir.join("to"))).is_err());
    assert!(!dir.join("to").exists() || std::fs::read(dir.join("to")).unwrap().is_empty(), "nothing of a copy that failed is taken for the file");
    let _ = std::fs::remove_dir_all(&dir);
}

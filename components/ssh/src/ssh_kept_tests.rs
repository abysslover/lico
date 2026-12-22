//! The list of the records kept on another computer, with the stand-in for `ssh` of `ssh_record`'s tests: the far end runs here, in a home of its own.

use super::*;
use crate::ssh_record::tests::Far;
use std::os::unix::fs::{MetadataExt, PermissionsExt};

const A: &str = "s00000000000000aa";
const B: &str = "s00000000000000bb";
const C: &str = "s00000000000000cc";

fn names(listed: &Listed) -> Vec<&str> {
    listed.kept.iter().map(|k| k.name.as_str()).collect()
}

fn aged(far: &Far, name: &str, secs: i64) {
    let done = std::process::Command::new("touch").arg("-d").arg(format!("@{secs}")).arg(far.record(name)).status().unwrap();
    assert!(done.success());
}

#[test]
fn the_holder_writes_a_note_beside_the_record_whole_and_owner_only_and_the_removal_takes_it() {
    let far = Far::new("");
    let mut held = far.hold(A).unwrap().held;
    let about = far.folder().join(format!("{A}.about"));
    held.note(br#"{"title":"first"}"#).unwrap();
    assert_eq!((std::fs::read(&about).unwrap(), std::fs::metadata(&about).unwrap().mode() & 0o777), (br#"{"title":"first"}"#.to_vec(), 0o600));
    held.note(br#"{"title":"second, and longer"}"#).unwrap();
    assert_eq!(std::fs::read(&about).unwrap(), br#"{"title":"second, and longer"}"#.to_vec(), "replaced whole, not added to");
    assert!(!far.folder().join(format!("{A}.about.new")).exists(), "nothing of the writing is left beside it");
    assert_eq!(held.note(&vec![b'x'; NOTE_MAX + 1]), Err("too_large"), "refused here, nothing is asked");
    held.note(&vec![b'y'; NOTE_MAX]).unwrap();
    assert_eq!(std::fs::read(&about).unwrap().len(), NOTE_MAX);
    held.add(b"{\"v\":1,\"t\":\"user\",\"text\":\"still held\"}\n").unwrap(); // the record is served as before after a note
    drop(held);
    crate::ssh_record::remove(&far.shared, "far", "local", A, 5).unwrap();
    assert!(!about.exists() && !far.record(A).exists(), "the note goes with its record");
}

#[test]
fn the_records_of_a_folder_are_named_newest_first_with_their_note_or_else_their_first_words() {
    let far = Far::new("");
    assert_eq!(list(&far.shared, "far", "local", None), Ok(Listed::default()), "a computer that keeps none");
    let work = far.dir.join("home/work");
    std::fs::create_dir_all(&work).unwrap();
    let note = |name: &str, text: String| {
        let path = far.folder().join(format!("{name}.about"));
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
    };
    far.with_record(A, "{\"v\":1,\"t\":\"user\",\"text\":\"  \u{c548}\u{b155}, what is here?  \"}\n{\"v\":1,\"t\":\"assistant\",\"text\":\"files\"}\n".as_bytes(), 0o600);
    far.with_record(B, b"{\"v\":1,\"t\":\"user\",\"text\":\"second\"}\n", 0o600);
    far.with_record(C, b"", 0o600);
    note(A, format!("{{\"cwd\":\"{}\",\"model\":\"m1\"}}", work.display()));
    note(B, "{\"cwd\":\"~/work\",\"title\":\"A title\"}".to_string()); // a folder named from the home sign is that folder there
    for (name, at) in [(A, 1_700_000_300), (B, 1_700_000_200), (C, 1_700_000_100)] {
        aged(&far, name, at);
    }
    let all = list(&far.shared, "far", "local", None).unwrap();
    assert_eq!((names(&all), all.left_out), (vec![A, B, C], false), "newest first");
    let a = &all.kept[0];
    assert_eq!((a.bytes, a.changed_at, a.first.as_str()), (std::fs::metadata(far.record(A)).unwrap().len(), 1_700_000_300, "\u{c548}\u{b155}, what is here?"));
    assert_eq!(a.about.as_ref().unwrap()["model"], "m1");
    assert_eq!((all.kept[1].first.as_str(), all.kept[1].about.as_ref().unwrap()["title"].as_str()), ("", Some("A title")), "a title: the record is not read for words");
    assert_eq!((all.kept[2].about.clone(), all.kept[2].first.as_str(), all.kept[2].bytes), (None, "", 0));
    // a folder: the records whose note names it; the home: the ones that name none
    assert_eq!(names(&list(&far.shared, "far", "local", Some(work.to_str().unwrap())).unwrap()), vec![A, B]);
    assert_eq!(names(&list(&far.shared, "far", "local", Some("~/work")).unwrap()), vec![A, B]);
    assert_eq!(names(&list(&far.shared, "far", "local", Some("~")).unwrap()), vec![C]);
    assert_eq!(names(&list(&far.shared, "far", "local", Some("/nowhere")).unwrap()), Vec::<&str>::new());
    for bad in ["relative", "/with\nnewline", ""] {
        assert_eq!(list(&far.shared, "far", "local", Some(bad)), Err("bad_request"), "{bad:?}");
    }
    assert_eq!(list(&far.shared, "far", "../x", None), Err("bad_request"));
}

#[test]
fn a_link_a_record_open_to_others_a_note_that_is_no_note_and_a_name_that_is_none_are_left_out_or_read_as_missing() {
    let far = Far::new("");
    far.with_record(A, b"{\"v\":1,\"t\":\"user\",\"text\":\"mine\"}\n", 0o600);
    far.with_record(B, b"{\"v\":1,\"t\":\"user\",\"text\":\"open\"}\n", 0o644);
    far.with_record("Not_A_Name", b"", 0o600);
    std::fs::write(far.dir.join("elsewhere"), b"{\"v\":1,\"t\":\"user\",\"text\":\"not here\"}\n").unwrap();
    std::os::unix::fs::symlink(far.dir.join("elsewhere"), far.record(C)).unwrap();
    // notes: one too long, then one that is a link to a note, then one that is no object
    let about = far.folder().join(format!("{A}.about"));
    for text in [format!("{{\"title\":\"{}\"}}", "x".repeat(NOTE_MAX)), "[1,2]".to_string(), "not json".to_string()] {
        std::fs::write(&about, text).unwrap();
        std::fs::set_permissions(&about, std::fs::Permissions::from_mode(0o600)).unwrap();
        let listed = list(&far.shared, "far", "local", None).unwrap();
        assert_eq!((names(&listed), listed.kept[0].about.clone(), listed.kept[0].first.as_str()), (vec![A], None, "mine"));
    }
    std::fs::remove_file(&about).unwrap();
    std::fs::write(far.dir.join("a_note"), b"{\"title\":\"through a link\"}").unwrap();
    std::os::unix::fs::symlink(far.dir.join("a_note"), &about).unwrap();
    assert_eq!(list(&far.shared, "far", "local", None).unwrap().kept[0].about, None);
    // a folder open to others is refused whole, as `hold` refuses it
    std::fs::set_permissions(far.folder(), std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(list(&far.shared, "far", "local", None), Err("record_refused"));
}

#[test]
fn more_records_than_the_list_names_are_said_so_and_a_computer_without_python_or_without_an_answer_is_said_so() {
    let far = Far::new("");
    far.with_record(A, b"", 0o600);
    for i in 0..LIST_MAX {
        std::fs::write(far.folder().join(format!("s{:016x}.jsonl", 0x1000 + i)), b"").unwrap();
    }
    let done = std::process::Command::new("sh").arg("-c").arg(format!("chmod 600 {}/*.jsonl", far.folder().display())).status().unwrap();
    assert!(done.success());
    aged(&far, A, 4_000_000_000);
    let listed = list(&far.shared, "far", "local", None).unwrap();
    assert_eq!((listed.kept.len(), listed.left_out, listed.kept[0].name.as_str()), (LIST_MAX, true, A), "the newest are the ones named");
    let bare = Far::new("mkdir -p \"$HOME/bin\"; ln -sf /bin/sh \"$HOME/bin/sh\"; PATH=\"$HOME/bin\"");
    assert_eq!(list(&bare.shared, "far", "local", None), Err("remote_python_missing"));
    assert_eq!(list(&Far::new("exit 255").shared, "far", "local", None), Err("ssh_unreachable"));
    assert_eq!(list(&Far::new("echo 'LICO_KEPT {\"name\":\"s00000000000000aa\",\"bytes\":0,\"at\":1,\"about\":null,\"first\":\"\"}'; exit 0").shared, "far", "local", None), Err("remote_failed"), "an answer without its last line is no answer");
}

#[test]
fn one_record_is_read_by_its_name_whatever_its_folder_and_one_that_is_not_there_is_none() {
    let far = Far::new("");
    assert_eq!(one_of(&far.shared, "far", "local", A), Ok(None), "no folder there at all");
    far.with_record(A, b"{\"v\":1,\"t\":\"user\",\"text\":\"hello there\"}\n", 0o600);
    far.with_record(B, b"", 0o600);
    std::fs::write(far.folder().join(format!("{B}.about")), br#"{"cwd":"/somewhere/else","model":"m"}"#).unwrap();
    std::fs::set_permissions(far.folder().join(format!("{B}.about")), std::fs::Permissions::from_mode(0o600)).unwrap();
    let a = one_of(&far.shared, "far", "local", A).unwrap().unwrap();
    assert_eq!((a.name.as_str(), a.first.as_str(), a.about.is_none()), (A, "hello there", true));
    let b = one_of(&far.shared, "far", "local", B).unwrap().unwrap();
    assert_eq!((b.name.as_str(), b.about.as_ref().and_then(|n| n.get("model")).and_then(Value::as_str)), (B, Some("m")));
    assert_eq!(one_of(&far.shared, "far", "local", C), Ok(None));
    assert_eq!(one_of(&far.shared, "far", "local", "../x"), Err("bad_request"));
    far.with_record(C, b"x\n", 0o644);
    assert_eq!(one_of(&far.shared, "far", "local", C), Ok(None), "a record open to others is not read");
}

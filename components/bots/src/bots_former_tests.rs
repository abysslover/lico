//! Tests of the move of a pinned Bot to another directory (M25-P28d) in the record (`bots.rs`): `set_dir`, `restore`, the former folders and how they are read back. The state folders are made under the
//! temporary directory; nothing here names a folder of the owner. The last two tests are of the read itself (M28-P09): a record that changed is never answered from the read before it.

use super::*;
use std::os::unix::fs::MetadataExt;
use std::sync::atomic::{AtomicUsize, Ordering};

fn state() -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("lico-bots-former-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn bot(n: u8, dir: &str) -> Bot {
    Bot { id: format!("{:012x}", n), dir: dir.into(), session: format!("s{:016x}", n), program: "claude".into(), created_at: 1, paused: false, origin: None, pinned_at: 1, former: Vec::new() }
}

fn read(state: &Path, n: u8) -> Bot {
    load(state).unwrap().into_iter().find(|b| b.id == bot(n, "").id).unwrap()
}

#[test]
fn a_move_changes_the_folder_alone_and_the_folder_it_leaves_is_a_former_folder_newest_first() {
    let state = state();
    let first = Bot { origin: Some("/work/before".into()), pinned_at: 7, paused: true, created_at: 3, ..bot(1, "/work/a") };
    add(&state, first.clone()).unwrap();
    add(&state, bot(2, "/work/other")).unwrap();
    assert_eq!(set_dir(&state, &first.id, "/work/b").unwrap(), first, "it returns the Bot as it was");
    assert_eq!(set_dir(&state, &first.id, "/work/c").unwrap().dir, "/work/b");
    let now = read(&state, 1);
    assert_eq!((now.dir.as_str(), now.former.clone()), ("/work/c", vec!["/work/b".to_string(), "/work/a".to_string()]), "newest first");
    assert_eq!((&now.id, &now.session, &now.program, now.created_at, now.pinned_at, &now.origin, now.paused), (&first.id, &first.session, &first.program, 3, 7, &first.origin, true), "the address, the session, the program, the times, the place and the pause are the Bot's as before");
    assert_eq!(read(&state, 2), bot(2, "/work/other"), "no other record is touched");
}

#[test]
fn a_move_to_the_folder_the_bot_is_in_is_no_move_and_writes_nothing() {
    let state = state();
    add(&state, bot(1, "/work/a")).unwrap();
    let (before, file) = (std::fs::read(state.join(FILE)).unwrap(), std::fs::metadata(state.join(FILE)).unwrap().ino());
    assert_eq!(set_dir(&state, &bot(1, "").id, "/work/a").unwrap(), bot(1, "/work/a"));
    assert_eq!(std::fs::read(state.join(FILE)).unwrap(), before, "the file is the file of before, byte for byte");
    assert_eq!(std::fs::metadata(state.join(FILE)).unwrap().ino(), file, "and it was not written again (a write replaces the file, so the file would be another one)");
}

#[test]
fn a_folder_that_another_bot_holds_or_a_bot_that_is_not_there_is_refused_and_nothing_changes() {
    let state = state();
    add(&state, bot(1, "/work/a")).unwrap();
    add(&state, bot(2, "/work/b")).unwrap();
    let before = std::fs::read(state.join(FILE)).unwrap();
    assert_eq!(set_dir(&state, &bot(1, "").id, "/work/b"), Err("bot_exists"));
    assert_eq!(set_dir(&state, &bot(9, "").id, "/work/z"), Err("unknown_bot"));
    assert_eq!(std::fs::read(state.join(FILE)).unwrap(), before);
}

#[test]
fn the_former_folders_are_at_most_eight_none_twice_and_the_folder_it_moves_back_to_is_no_former_folder() {
    let state = state();
    add(&state, bot(1, "/work/0")).unwrap();
    let id = bot(1, "").id;
    for n in 1..=12 {
        set_dir(&state, &id, &format!("/work/{n}")).unwrap();
    }
    let now = read(&state, 1);
    let expected: Vec<String> = (4..=11).rev().map(|n| format!("/work/{n}")).collect();
    assert_eq!((now.dir.as_str(), now.former.clone()), ("/work/12", expected), "the eight newest, and /work/0 to /work/3 are forgotten");
    assert_eq!(now.former.len(), MAX_FORMER);
    set_dir(&state, &id, "/work/9").unwrap(); // back to one of them
    let back = read(&state, 1);
    assert_eq!(back.dir, "/work/9");
    assert!(!back.former.contains(&"/work/9".to_string()), "the folder it is in is no former folder: {:?}", back.former);
    assert_eq!(back.former.first().map(String::as_str), Some("/work/12"), "the one it left is the newest");
    let mut seen = back.former.clone();
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), back.former.len(), "none twice: {:?}", back.former);
    set_dir(&state, &id, "/work/12").unwrap();
    set_dir(&state, &id, "/work/9").unwrap();
    let again = read(&state, 1);
    assert_eq!(again.former.iter().filter(|f| *f == "/work/12").count(), 1, "going and coming back does not list a folder twice: {:?}", again.former);
}

#[test]
fn a_move_that_is_undone_puts_the_record_back_as_it_was_the_former_folders_too() {
    let state = state();
    let was = Bot { former: vec!["/work/old".into()], ..bot(1, "/work/a") };
    add(&state, was.clone()).unwrap();
    let before = std::fs::read(state.join(FILE)).unwrap();
    let returned = set_dir(&state, &was.id, "/work/b").unwrap();
    assert_eq!(returned, was);
    assert_ne!(std::fs::read(state.join(FILE)).unwrap(), before);
    restore(&state, returned).unwrap();
    assert_eq!(std::fs::read(state.join(FILE)).unwrap(), before, "the file is as it was");
    assert_eq!(restore(&state, bot(9, "/work/z")), Err("unknown_bot"));
}

#[test]
fn an_undo_never_makes_a_folder_twice_when_another_bot_took_the_folder_meanwhile() {
    let state = state();
    add(&state, bot(1, "/work/a")).unwrap();
    let was = set_dir(&state, &bot(1, "").id, "/work/b").unwrap();
    add(&state, bot(2, "/work/a")).unwrap(); // the folder the first Bot left was pinned by a person meanwhile
    assert_eq!(restore(&state, was), Err("bot_exists"));
    let all = load(&state).expect("the file is still a record");
    assert_eq!((read(&state, 1).dir, read(&state, 2).dir, all.len()), ("/work/b".to_string(), "/work/a".to_string(), 2), "the Bot stays where the move put it");
}

#[test]
fn the_former_folders_are_written_read_back_and_told_in_the_json_of_a_bot() {
    let state = state();
    let with = Bot { former: vec!["/work/x".into(), "/work/y".into()], ..bot(1, "/work/a") };
    add(&state, with.clone()).unwrap();
    assert_eq!(load(&state).unwrap(), vec![with.clone()]);
    assert_eq!(with.json(false)["former"], json!(["/work/x", "/work/y"]));
    assert_eq!(bot(2, "/work/b").json(false)["former"], json!([]), "a Bot that never moved says an empty list");
}

#[test]
fn a_record_of_an_older_build_has_no_former_folders_and_one_that_cannot_be_trusted_is_not_a_record() {
    let state = state();
    let entry = |former: Value| json!({"bots": [{"bot": bot(1, "").id, "dir": "/work/a", "session": bot(1, "").session, "program": "claude", "former": former}]});
    let old = json!({"bots": [{"bot": bot(1, "").id, "dir": "/work/a", "session": bot(1, "").session, "program": "claude"}]});
    std::fs::write(state.join(FILE), old.to_string()).unwrap();
    assert_eq!(load(&state).unwrap()[0].former, Vec::<String>::new(), "an older file never gets a folder invented");
    std::fs::write(state.join(FILE), entry(json!(["/work/x"])).to_string()).unwrap();
    assert_eq!(load(&state).unwrap()[0].former, vec!["/work/x".to_string()]);
    let nine: Vec<String> = (0..=MAX_FORMER).map(|n| format!("/work/f{n}")).collect();
    for (bad, why) in [
        (json!("/work/x"), "not a list"),
        (json!([3]), "not a folder"),
        (json!(["work/relative"]), "not an absolute path"),
        (json!(["/work/a"]), "the Bot's own folder"),
        (json!(["/work/x", "/work/x"]), "a folder twice"),
        (json!(nine), "more than the most"),
    ] {
        std::fs::write(state.join(FILE), entry(bad).to_string()).unwrap();
        assert!(load(&state).is_err(), "{why}");
    }
    let eight: Vec<String> = (0..MAX_FORMER).map(|n| format!("/work/f{n}")).collect();
    std::fs::write(state.join(FILE), entry(json!(eight)).to_string()).unwrap();
    assert_eq!(load(&state).unwrap()[0].former.len(), MAX_FORMER, "the most is allowed");
}

#[test]
fn the_record_is_written_before_the_program_is_brought_back_and_put_back_as_it_was_if_that_is_refused() {
    let state = state();
    add(&state, bot(1, "/work/a")).unwrap();
    let id = bot(1, "").id;
    let before = std::fs::read(state.join(FILE)).unwrap();
    let seen_by_the_program = std::cell::RefCell::new(None);
    let refused: Result<(Bot, ()), _> = move_record(&state, &id, "/work/b", || {
        *seen_by_the_program.borrow_mut() = Some(read(&state, 1).dir);
        Err("busy")
    });
    assert_eq!(refused, Err("busy"), "the code of the refusal is the one that is told");
    assert_eq!(seen_by_the_program.borrow().as_deref(), Some("/work/b"), "the program is told its new folder, so the record holds it by then");
    assert_eq!(std::fs::read(state.join(FILE)).unwrap(), before, "and it is as it was after the refusal");
    let said = move_record(&state, &id, "/work/b", || Ok(true));
    assert_eq!(said, Ok((bot(1, "/work/a"), true)), "the Bot as it was, and what the program side said");
    assert_eq!((read(&state, 1).dir, read(&state, 1).former), ("/work/b".to_string(), vec!["/work/a".to_string()]));
    add(&state, bot(2, "/work/taken")).unwrap();
    let ran = std::cell::Cell::new(false);
    let taken = move_record(&state, &id, "/work/taken", || {
        ran.set(true);
        Ok(())
    });
    assert_eq!((taken, ran.get()), (Err("bot_exists"), false), "a folder the record refuses is a move that the program side is never asked to make");
}

#[test]
fn a_record_written_again_at_the_same_size_with_the_time_of_the_file_put_back_is_read_again() {
    // the read before was kept by the time and the size of the file: a second write within one step of the file system's clock (or one that puts the time back, as here, so that the
    // test does not depend on the clock) was answered with the record of before
    let state = state();
    let entry = |former: &str| json!({"bots": [{"bot": bot(1, "").id, "dir": "/work/a", "session": bot(1, "").session, "program": "claude", "former": [former]}]}).to_string();
    std::fs::write(state.join(FILE), entry("/work/x")).unwrap();
    let written = std::fs::metadata(state.join(FILE)).unwrap().modified().unwrap();
    assert_eq!(load(&state).unwrap()[0].former, vec!["/work/x".to_string()]);
    std::fs::write(state.join(FILE), entry("/work/y")).unwrap();
    std::fs::File::options().write(true).open(state.join(FILE)).unwrap().set_modified(written).unwrap();
    let now = std::fs::metadata(state.join(FILE)).unwrap();
    assert_eq!((now.modified().unwrap(), now.len()), (written, entry("/work/x").len() as u64), "the time and the size are those of the first write");
    assert_eq!(load(&state).unwrap()[0].former, vec!["/work/y".to_string()], "and the record is the second one");
    std::fs::write(state.join(FILE), entry("/work/a")).unwrap();
    assert!(load(&state).is_err(), "a record that cannot be right, of the same size, is not hidden by the good one read before it");
}

#[test]
fn a_read_is_kept_only_of_a_file_that_had_been_still_for_longer_than_a_step_of_the_clock() {
    let changed_at = |seconds: i64| Some((7, 120, seconds, 0));
    assert!(still(&None, 0), "no file: nothing to race with, and a file that appears has a stamp");
    assert!(!still(&changed_at(100), 100) && !still(&changed_at(100), 100 + STILL_S), "changed in this step, or as long ago as the longest step: read again");
    assert!(still(&changed_at(100), 101 + STILL_S), "still for longer than that: kept");
    assert!(!still(&changed_at(100), 50), "a file changed after now (the clock went back) is never kept");
    let file = state().join(FILE);
    std::fs::write(&file, "{}").unwrap();
    std::fs::File::options().write(true).open(&file).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000)).unwrap();
    let on_disk = std::fs::metadata(&file).unwrap();
    assert_eq!(on_disk.mtime(), 1_000, "a program put the time of the file where it wanted");
    assert_eq!(stamp(&file), Some((on_disk.ino(), 2, on_disk.ctime(), on_disk.ctime_nsec())), "the stamp is the time of the last change, which stays the kernel's");
    assert!(on_disk.ctime() > 1_000 && stamp(&state().join("absent")).is_none(), "and what is not there has no stamp");
}

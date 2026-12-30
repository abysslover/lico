//! The tests of a store of agy and its log: they are of one time or do not stand side by side, wherever a pass is ended.

use super::*;

const DB_SOURCE: &str = ".gemini/antigravity-cli/conversations/c1.db";
const WAL_SOURCE: &str = ".gemini/antigravity-cli/conversations/c1.db-wal";

/// agy ends: it writes what its log had into the store, and removes the log.
fn close_the_store(t: &Tree, secs: u64) {
    fs::write(source(t, DB_SOURCE), [8u8; 6000]).unwrap();
    set_mtime(&source(t, DB_SOURCE), secs);
    fs::remove_file(source(t, WAL_SOURCE)).unwrap();
}

fn has(t: &Tree, path: &str) -> bool {
    archived(t, "agy", path).exists()
}

#[test]
fn a_store_that_is_copied_without_a_log_is_not_left_beside_the_log_of_the_copy_before() {
    let t = tree();
    run_pass(&t);
    let old = fs::read(archived(&t, "agy", AGY_WAL)).unwrap();
    close_the_store(&t, 1_790_000_000);
    let dry = run_with(&t, |c| c.dry_run = true);
    assert_eq!((dry.per_agent["agy"].kept_prev, has(&t, AGY_WAL)), (1, true), "a dry run says it and does nothing");
    let report = run_with(&t, |c| c.now = NOW + 10);
    let aside = format!("{AGY_WAL}.prev-{}", NOW + 10);
    assert_eq!((report.per_agent["agy"].replaced, report.per_agent["agy"].kept_prev, report.per_agent["agy"].gone), (1, 1, 0));
    assert_eq!(fs::read(archived(&t, "agy", AGY_DB)).unwrap(), [8u8; 6000]);
    assert!(!has(&t, AGY_WAL), "the old log would hide what the new store says");
    assert_eq!(fs::read(archived(&t, "agy", &aside)).unwrap(), old, "and it is kept");
    assert_eq!((events(&t, "agy", AGY_WAL), events(&t, "agy", &aside)), (vec!["copied".to_string(), "moved".into()], vec!["kept_prev".to_string()]));
    let agy = status_lines(&t.arch.0).into_iter().find(|l| l.starts_with("agy:")).unwrap();
    assert!(agy.contains("2 files") && agy.contains("0 gone from the source, 1 old copies kept"), "{agy}");

    let told = lines_of_manifest(&t).len();
    run_with(&t, |c| c.now = NOW + 20);
    assert_eq!(lines_of_manifest(&t).len(), told, "said once");
    // the conversation goes on and has a log again: it is one of its own
    fs::write(source(&t, WAL_SOURCE), [3u8; 40]).unwrap();
    run_with(&t, |c| c.now = NOW + 30);
    assert_eq!(fs::read(archived(&t, "agy", AGY_WAL)).unwrap(), [3u8; 40]);
    assert_eq!(events(&t, "agy", AGY_WAL), ["copied", "moved", "copied"]);
}

/// The archive as the passes before 0.0.6 left it: the store was copied anew at `NOW + 10`, and the log only said to be gone.
fn leave_as_before(t: &Tree) {
    run_pass(t);
    let mut lines = manifest::load(&t.arch.0);
    close_the_store(t, 1_790_000_000);
    fs::write(archived(t, "agy", AGY_DB), fs::read(source(t, DB_SOURCE)).unwrap()).unwrap();
    let mut take = |path: &str| lines.remove(&("agy".to_string(), path.to_string())).unwrap();
    let (db, wal) = (take(AGY_DB), take(AGY_WAL));
    manifest::append(&t.arch.0, &[Entry { size: 6000, mtime_ns: 1_790_000_000_000_000_000, event: "replaced".into(), at: NOW + 10, ..db }, Entry { event: "gone".into(), at: NOW + 10, ..wal }]).unwrap();
}

#[test]
fn an_archive_that_has_the_log_of_an_older_store_beside_a_newer_one_is_put_right_by_its_manifest() {
    for source_is_gone in [false, true] {
        let t = tree();
        leave_as_before(&t);
        if source_is_gone {
            fs::remove_file(source(&t, DB_SOURCE)).unwrap();
        }
        let dry = run_with(&t, |c| (c.dry_run, c.now) = (true, NOW + 20));
        assert_eq!((dry.per_agent["agy"].kept_prev, has(&t, AGY_WAL)), (1, true));
        let report = run_with(&t, |c| c.now = NOW + 20);
        assert_eq!((report.per_agent["agy"].kept_prev, report.per_agent["agy"].failed), (1, 0), "{:?}", report.errors);
        assert!(has(&t, AGY_DB) && !has(&t, AGY_WAL) && has(&t, &format!("{AGY_WAL}.prev-{}", NOW + 20)), "source gone: {source_is_gone}");
        assert_eq!(run_with(&t, |c| c.now = NOW + 30).per_agent.get("agy").map_or(0, |t| t.kept_prev), 0, "once");
    }
}

#[test]
fn a_store_and_its_log_that_are_gone_together_or_not_copied_again_yet_stay_a_pair() {
    let t = tree();
    run_pass(&t);
    fs::remove_file(source(&t, DB_SOURCE)).unwrap();
    fs::remove_file(source(&t, WAL_SOURCE)).unwrap();
    for pass in 1..3 {
        run_with(&t, |c| c.now = NOW + pass);
        assert!(has(&t, AGY_DB) && has(&t, AGY_WAL), "gone in one pass: read together");
    }

    // the log is gone a pass before the store, which was written a moment ago: the copy of the store is still the one that belongs to the log
    let t = tree();
    age_all(&t.home.0, 1_790_000_000);
    run_pass(&t);
    close_the_store(&t, NOW as u64);
    let report = run_with(&t, |c| (c.now, c.quiet_secs) = (NOW + 10, 60));
    assert_eq!((report.per_agent["agy"].recent, report.per_agent["agy"].gone), (1, 1));
    assert!(has(&t, AGY_WAL));
    fs::remove_file(source(&t, DB_SOURCE)).unwrap();
    run_with(&t, |c| c.now = NOW + 20);
    assert_eq!((events(&t, "agy", AGY_DB), has(&t, AGY_WAL)), (vec!["copied".to_string(), "gone".into()], true), "the store went before it was copied again");
}

#[test]
fn a_log_that_went_away_while_its_store_stayed_as_it_was_and_one_that_no_line_speaks_of_are_set_aside_too() {
    let t = tree();
    run_pass(&t);
    fs::remove_file(source(&t, WAL_SOURCE)).unwrap();
    run_with(&t, |c| c.now = NOW + 10);
    assert!(has(&t, AGY_DB) && !has(&t, AGY_WAL));
    assert_eq!(events(&t, "agy", AGY_WAL), ["copied", "gone", "moved"]);

    let t = tree();
    fs::remove_file(source(&t, WAL_SOURCE)).unwrap();
    put(&archived(&t, "agy", AGY_WAL), b"left by a pass that was ended");
    run_pass(&t);
    let aside = format!("{AGY_WAL}.prev-{NOW}");
    assert_eq!((has(&t, AGY_WAL), fs::read(archived(&t, "agy", &aside)).unwrap()), (false, b"left by a pass that was ended".to_vec()));
    let line = lines_of_manifest(&t).into_iter().find(|v| v["path"] == aside.as_str()).unwrap();
    assert_eq!((line["event"].as_str(), line["size"].as_u64()), (Some("kept_prev"), Some(29)));
}

/// One more line of the log, as a pass writes it that finds it gone or back.
fn say_of_the_log(t: &Tree, event: &str, at: i64) {
    let line = manifest::load(&t.arch.0).remove(&("agy".to_string(), AGY_WAL.to_string())).unwrap();
    manifest::append(&t.arch.0, &[Entry { event: event.into(), at, ..line }]).unwrap();
}

fn delete_the_conversation(t: &Tree) {
    for rel in [DB_SOURCE, WAL_SOURCE] {
        let _ = fs::remove_file(source(t, rel));
    }
}

#[test]
fn the_log_of_an_older_store_is_set_aside_also_when_the_store_was_opened_again_with_an_empty_log() {
    // while the program has the store open
    let t = tree();
    leave_as_before(&t);
    let old = fs::read(archived(&t, "agy", AGY_WAL)).unwrap();
    fs::write(source(&t, WAL_SOURCE), b"").unwrap();
    let dry = run_with(&t, |c| (c.dry_run, c.now) = (true, NOW + 20));
    assert_eq!((dry.per_agent["agy"].kept_prev, has(&t, AGY_WAL)), (1, true));
    let report = run_with(&t, |c| {
        c.now = NOW + 20;
        c.free = |_| Some(0);
    });
    assert!(!report.stopped_for_space, "an empty log needs no room");
    assert_eq!((report.per_agent["agy"].kept_prev, report.per_agent["agy"].replaced, report.per_agent["agy"].bytes), (1, 1, 0));
    let aside = format!("{AGY_WAL}.prev-{}", NOW + 20);
    assert_eq!((fs::read(archived(&t, "agy", AGY_WAL)).unwrap(), fs::read(archived(&t, "agy", &aside)).unwrap()), (vec![], old.clone()));
    assert_eq!((events(&t, "agy", AGY_WAL), events(&t, "agy", &aside)), (vec!["copied".to_string(), "gone".into(), "replaced".into()], vec!["kept_prev".to_string()]));
    let told = lines_of_manifest(&t).len();
    fs::write(source(&t, WAL_SOURCE), b"").unwrap(); // opened once more
    run_with(&t, |c| c.now = NOW + 30);
    assert_eq!(lines_of_manifest(&t).len(), told, "an empty log over an empty one is nothing to do");

    // an earlier version said only that the log is back, and then both went away
    for source_is_gone in [true, false] {
        let t = tree();
        leave_as_before(&t);
        say_of_the_log(&t, "seen", NOW + 20);
        if source_is_gone {
            delete_the_conversation(&t);
        }
        run_with(&t, |c| c.now = NOW + 30);
        assert_eq!(fs::read(archived(&t, "agy", AGY_DB)).unwrap(), [8u8; 6000]);
        assert!(!has(&t, AGY_WAL) && fs::read(archived(&t, "agy", &format!("{AGY_WAL}.prev-{}", NOW + 30))).unwrap() == old, "source gone: {source_is_gone}");
    }
}

#[test]
fn a_store_that_has_no_copy_of_a_log_gets_none_for_an_empty_one() {
    let t = tree();
    fs::remove_file(source(&t, WAL_SOURCE)).unwrap();
    run_pass(&t);
    let told = lines_of_manifest(&t).len();
    fs::write(source(&t, WAL_SOURCE), b"").unwrap();
    run_with(&t, |c| c.now = NOW + 10);
    assert_eq!((has(&t, AGY_WAL), lines_of_manifest(&t).len()), (false, told));
}

#[test]
fn the_order_of_the_lines_and_not_the_clock_says_which_of_store_and_log_is_newer() {
    // the clock was ahead when the two were copied, and was set back before they went away
    let t = tree();
    run_with(&t, |c| c.now = NOW + 30_000);
    delete_the_conversation(&t);
    for pass in 0..3 {
        run_with(&t, |c| c.now = NOW + pass);
        assert!(has(&t, AGY_DB) && has(&t, AGY_WAL), "they are of one time");
    }
    assert_eq!(events(&t, "agy", AGY_WAL), ["copied", "gone"]);

    // the log was gone a pass before the store was copied anew, by a clock that was set back in between
    let t = tree();
    leave_as_before(&t);
    let lines: Vec<String> = fs::read_to_string(t.arch.0.join(manifest::NAME)).unwrap().lines().map(str::to_string).collect();
    let (rest, last) = lines.split_at(lines.len() - 2);
    let store = last[0].replace(&(NOW + 10).to_string(), &(NOW - 5000).to_string());
    fs::write(t.arch.0.join(manifest::NAME), format!("{}\n{}\n{store}\n", rest.join("\n"), last[1])).unwrap();
    delete_the_conversation(&t);
    run_with(&t, |c| c.now = NOW - 4000);
    assert!(has(&t, AGY_DB) && !has(&t, AGY_WAL), "the store is the newer one");
}

#[test]
fn a_log_that_is_back_as_it_was_beside_a_store_that_changed_is_the_log_of_it() {
    let t = tree();
    age_all(&t.home.0, 1_780_000_000);
    run_pass(&t);
    let log = fs::read(source(&t, WAL_SOURCE)).unwrap();
    delete_the_conversation(&t);
    run_with(&t, |c| c.now = NOW + 10);
    put(&source(&t, DB_SOURCE), &[8u8; 6000]);
    put(&source(&t, WAL_SOURCE), &log);
    set_mtime(&source(&t, WAL_SOURCE), 1_780_000_000);
    run_with(&t, |c| c.now = NOW + 20);
    delete_the_conversation(&t);
    run_with(&t, |c| c.now = NOW + 30);
    assert_eq!((fs::read(archived(&t, "agy", AGY_DB)).unwrap(), fs::read(archived(&t, "agy", AGY_WAL)).unwrap()), (vec![8u8; 6000], log));
    assert_eq!(events(&t, "agy", AGY_WAL), ["copied", "gone", "seen", "gone"]);

    // both are back and changed, and the pass was killed after the first of its two lines
    let t = one_conversation();
    age_all(&t.home.0, 1_780_000_000);
    run_pass(&t);
    delete_the_conversation(&t);
    run_with(&t, |c| c.now = NOW + 10);
    put(&source(&t, DB_SOURCE), &[8u8; 6000]);
    put(&source(&t, WAL_SOURCE), &[3u8; 900]);
    set_mtime(&source(&t, DB_SOURCE), 1_790_000_000); // the older of the two is copied first
    run_with(&t, |c| c.now = NOW + 20);
    let path = t.arch.0.join(manifest::NAME);
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, &text[..text.trim_end().rfind('\n').unwrap() + 1]).unwrap();
    delete_the_conversation(&t);
    run_with(&t, |c| c.now = NOW + 30);
    assert_eq!((fs::read(archived(&t, "agy", AGY_DB)).unwrap(), fs::read(archived(&t, "agy", AGY_WAL)).unwrap()), (vec![8u8; 6000], vec![3u8; 900]));
}

/// A home with one conversation of agy and nothing else (these tests make very many passes).
fn one_conversation() -> Tree {
    let t = Tree { home: Scratch::new("home"), arch: Scratch::new("arch") };
    put(&source(&t, DB_SOURCE), &[7u8; 5000]);
    put(&source(&t, WAL_SOURCE), &[9u8; 700]);
    t
}

/// What a state is called, and how it is made.
type Prepared = (&'static str, fn(&Tree));

/// The states in which a pass changes a store or its log. The log that is in the archive before it is `[9; 700]` in each, and it is not the log of the store of eights that the program has now.
fn before_a_kill() -> [Prepared; 9] {
    fn changed(t: &Tree, log: &[u8]) {
        put(&source(t, DB_SOURCE), &[8u8; 6000]);
        put(&source(t, WAL_SOURCE), log);
        age_all(&t.home.0, 1_790_000_000);
    }
    [
        ("an older store's log, and the program has an empty one", |t| {
            leave_as_before(t);
            put(&source(t, WAL_SOURCE), b"");
        }),
        ("an older store's log, and the program has none", leave_as_before),
        ("an older store's log, and the program has one as long", |t| {
            leave_as_before(t);
            put(&source(t, WAL_SOURCE), &[3u8; 700]);
        }),
        ("an older store's log, and both changed", |t| {
            leave_as_before(t);
            changed(t, &[3u8; 900]);
        }),
        ("the program folded the log into the store", |t| {
            run_pass(t);
            close_the_store(t, 1_790_000_000);
        }),
        ("the store changed and the log got shorter", |t| {
            run_pass(t);
            changed(t, &[3u8; 40]);
        }),
        ("the store got shorter and the log is as long", |t| shortened(t, Some(700))),
        ("the store got shorter and the log too", |t| shortened(t, Some(40))),
        ("the store got shorter and there is no log", |t| shortened(t, None)),
    ]
}

/// What has to be so after a pass was ended somewhere and others followed: nothing is lost, no old log beside the new store, and the archive is what the program has when it still has it.
fn is_whole(t: &Tree, what: &str) {
    let folder = archived(t, "agy", "main/conversations");
    let held: Vec<Vec<u8>> = fs::read_dir(&folder).unwrap().flatten().map(|e| fs::read(e.path()).unwrap()).collect();
    assert!(held.contains(&vec![9u8; 700]), "{what}: the old log is kept");
    assert!(!what.starts_with("the store got shorter") || held.contains(&vec![7u8; 5000]), "{what}: the old store is kept");
    let of = |path: &str| fs::read(archived(t, "agy", path)).ok();
    assert!(of(AGY_DB).is_none_or(|store| store[0] != 8) || of(AGY_WAL) != Some(vec![9u8; 700]), "{what}: the old log is beside the new store");
    if let Ok(store) = fs::read(source(t, DB_SOURCE)) {
        assert_eq!((of(AGY_DB), of(AGY_WAL).unwrap_or_default()), (Some(store), fs::read(source(t, WAL_SOURCE)).unwrap_or_default()), "{what}: what the program has");
        let told = lines_of_manifest(t).len();
        run_with(t, |c| c.now = NOW + 900);
        assert_eq!(lines_of_manifest(t).len(), told, "{what}: nothing is left to do");
    }
}

#[test]
fn a_pass_that_is_killed_between_any_two_steps_is_put_right_by_the_next() {
    for (what, prepare) in before_a_kill() {
        for source_is_gone in [false, true] {
            let mut steps = 0;
            loop {
                let t = one_conversation();
                prepare(&t);
                let killed = killed_after(&t, steps, NOW + 20);
                if source_is_gone {
                    delete_the_conversation(&t);
                }
                run_with(&t, |c| c.now = NOW + 30);
                is_whole(&t, &format!("{what}, killed after {steps} steps, source gone: {source_is_gone}"));
                if !killed {
                    break;
                }
                steps += 1;
            }
            assert!(steps > 0, "{what}: no step");
        }
    }
}

#[test]
fn a_pass_that_is_killed_while_it_writes_its_lines_is_put_right_by_the_next() {
    for (what, prepare) in before_a_kill() {
        for source_is_gone in [false, true] {
            for (k, half) in (0..5).flat_map(|k| [(k, false), (k, true)]) {
                let t = one_conversation();
                prepare(&t);
                let path = t.arch.0.join(manifest::NAME);
                let before = fs::read_to_string(&path).unwrap();
                run_with(&t, |c| c.now = NOW + 20);
                let after = fs::read_to_string(&path).unwrap();
                let new: Vec<&str> = after[before.len()..].split_inclusive('\n').collect();
                let Some(cut) = new.get(k) else { break };
                fs::write(&path, format!("{before}{}{}", new[..k].concat(), if half { &cut[..cut.len() / 2] } else { "" })).unwrap();
                if source_is_gone {
                    delete_the_conversation(&t);
                }
                run_with(&t, |c| c.now = NOW + 30);
                is_whole(&t, &format!("{what}, {k} lines, half of the next: {half}, source gone: {source_is_gone}"));
            }
        }
    }
}

/// A conversation that is in the archive, and that the program made shorter since (the store by a vacuum): the store that is kept then needs its own log. The new log is as long, longer, shorter, or none.
fn shortened(t: &Tree, log: Option<usize>) {
    run_pass(t);
    delete_the_conversation(t);
    put(&source(t, DB_SOURCE), &[8u8; 4000]);
    if let Some(len) = log {
        put(&source(t, WAL_SOURCE), &vec![3u8; len]);
    }
    age_all(&t.home.0, 1_790_000_000);
}

#[test]
fn a_store_that_is_kept_because_the_new_one_is_smaller_keeps_its_log_with_it() {
    for log in [Some(700), Some(900), Some(40), Some(0), None] {
        let t = one_conversation();
        shortened(&t, log);
        put(&archived(&t, "agy", &format!("{AGY_DB}.prev-{}", NOW + 10)), b"kept in the same second before");
        let report = run_with(&t, |c| c.now = NOW + 10);
        assert_eq!((report.per_agent["agy"].kept_prev, report.per_agent["agy"].failed), (2, 0), "{log:?}");
        let of = |path: &str| fs::read(archived(&t, "agy", path)).ok();
        let aside = format!(".prev-{}-1", NOW + 10);
        assert_eq!((of(&format!("{AGY_DB}{aside}")), of(&format!("{AGY_WAL}{aside}"))), (Some(vec![7u8; 5000]), Some(vec![9u8; 700])), "{log:?}: under one end");
        assert_eq!((of(AGY_DB), of(AGY_WAL)), (Some(vec![8u8; 4000]), log.map(|len| vec![3u8; len])), "{log:?}");
        assert_eq!((events(&t, "agy", &format!("{AGY_DB}{aside}")), events(&t, "agy", &format!("{AGY_WAL}{aside}"))), (vec!["kept_prev".to_string()], vec!["kept_prev".to_string()]));
    }
}

/// The archive as a pass of an earlier version left it that was ended after it had put the store in place at `NOW + 10`, before it said that the log is gone. Gives the lines of the two.
fn left_by_a_pass_that_was_ended(t: &Tree) -> (Entry, Entry) {
    run_pass(t);
    let mut lines = manifest::load(&t.arch.0);
    let mut take = |path: &str| lines.remove(&("agy".to_string(), path.to_string())).unwrap();
    let (db, wal) = (take(AGY_DB), take(AGY_WAL));
    close_the_store(t, 1_790_000_000);
    fs::write(archived(t, "agy", AGY_DB), fs::read(source(t, DB_SOURCE)).unwrap()).unwrap();
    let db = Entry { size: 6000, mtime_ns: 1_790_000_000_000_000_000, event: "replaced".into(), at: NOW + 10, ..db };
    manifest::append(&t.arch.0, std::slice::from_ref(&db)).unwrap();
    (db, wal)
}

fn gone(entry: &Entry, at: i64) -> Entry {
    Entry { event: "gone".into(), at, ..entry.clone() }
}

#[test]
fn a_log_that_only_a_later_pass_said_to_be_gone_is_set_aside_when_no_line_tells_that_it_was_there() {
    let t = one_conversation();
    let (db, wal) = left_by_a_pass_that_was_ended(&t);
    manifest::append(&t.arch.0, &[gone(&wal, NOW + 20), gone(&db, NOW + 30)]).unwrap();
    delete_the_conversation(&t);
    let report = run_with(&t, |c| c.now = NOW + 40);
    assert_eq!((report.per_agent["agy"].kept_prev, report.per_agent["agy"].failed), (1, 0));
    assert!(has(&t, AGY_DB) && !has(&t, AGY_WAL));
    assert_eq!(fs::read(archived(&t, "agy", &format!("{AGY_WAL}.prev-{}", NOW + 40))).unwrap(), [9u8; 700], "nothing is lost");
}

#[test]
fn a_log_that_was_there_after_its_store_was_put_in_place_stays_with_it() {
    // the two were gone in one pass; something else was said to be gone by the pass that put the store there, or by one after it, which would have said it of the log too
    for (other, log, store) in [(None, 20, 20), (Some(10), 20, 30), (Some(15), 20, 30)] {
        let t = one_conversation();
        let (db, wal) = left_by_a_pass_that_was_ended(&t);
        let mut lines: Vec<Entry> = other.map(|at| gone(&Entry { agent: "codex".into(), path: HISTORY_OF_CODEX.into(), ..wal.clone() }, NOW + at)).into_iter().collect();
        lines.extend([gone(&db, NOW + store), gone(&wal, NOW + log)]);
        lines.sort_by_key(|line| line.at); // (of one time the store is first, as a pass writes them)
        manifest::append(&t.arch.0, &lines).unwrap();
        delete_the_conversation(&t);
        for pass in 4..6 {
            run_with(&t, |c| c.now = NOW + pass * 10);
            assert!(has(&t, AGY_DB) && has(&t, AGY_WAL), "said of another: {other:?}");
        }
    }
}

const HISTORY_OF_CODEX: &str = "main/history.jsonl";

#[test]
fn a_store_that_changed_while_its_log_did_not_says_so_and_the_two_stay_a_pair() {
    let t = one_conversation();
    age_all(&t.home.0, 1_780_000_000);
    run_pass(&t);
    put(&source(&t, DB_SOURCE), &[8u8; 6000]);
    set_mtime(&source(&t, DB_SOURCE), 1_790_000_000);
    run_with(&t, |c| c.now = NOW + 10);
    assert_eq!((events(&t, "agy", AGY_WAL), events(&t, "agy", AGY_DB)), (vec!["copied".to_string(), "seen".into()], vec!["copied".to_string(), "replaced".into()]));
    // the log goes while the store was written a moment ago, and then the store goes: the copy of the store is still the one the log belongs to
    fs::remove_file(source(&t, WAL_SOURCE)).unwrap();
    set_mtime(&source(&t, DB_SOURCE), NOW as u64 + 20);
    run_with(&t, |c| (c.now, c.quiet_secs) = (NOW + 20, 60));
    delete_the_conversation(&t);
    for pass in 3..5 {
        run_with(&t, |c| c.now = NOW + pass * 10);
        assert!(has(&t, AGY_DB) && has(&t, AGY_WAL));
    }
    assert_eq!(events(&t, "agy", AGY_WAL), ["copied", "seen", "gone"]);
}

#[test]
fn a_store_that_is_kept_has_its_log_also_when_that_one_changes_only_later() {
    // after the store got shorter beside a log that did not change, a pass is ended at each step, and then: nothing, the program writes its log anew with the same length, or it deletes the two
    for later in 0..3 {
        let mut steps = 0;
        loop {
            let t = one_conversation();
            age_all(&t.home.0, 1_780_000_000);
            run_pass(&t);
            put(&source(&t, DB_SOURCE), &[8u8; 4000]);
            set_mtime(&source(&t, DB_SOURCE), 1_790_000_000);
            let killed = killed_after(&t, steps, NOW + 10);
            match later {
                0 => {}
                1 => {
                    put(&source(&t, WAL_SOURCE), &[3u8; 700]);
                    set_mtime(&source(&t, WAL_SOURCE), 1_790_000_100);
                }
                _ => delete_the_conversation(&t),
            }
            run_with(&t, |c| c.now = NOW + 20);
            let what = format!("killed after {steps} steps, later: {later}");
            let of = |path: &str| fs::read(archived(&t, "agy", path)).ok();
            let held: Vec<Vec<u8>> = fs::read_dir(archived(&t, "agy", "main/conversations")).unwrap().flatten().map(|e| fs::read(e.path()).unwrap()).collect();
            assert!(held.contains(&vec![7u8; 5000]) && held.contains(&vec![9u8; 700]), "{what}: both are kept");
            if let Ok(log) = fs::read(source(&t, WAL_SOURCE)) {
                assert_eq!((of(AGY_DB), of(AGY_WAL)), (Some(vec![8u8; 4000]), Some(log)), "{what}: what the program has");
            }
            if !killed {
                let end = format!(".prev-{}", NOW + 10);
                assert_eq!((of(&format!("{AGY_DB}{end}")), of(&format!("{AGY_WAL}{end}"))), (Some(vec![7u8; 5000]), Some(vec![9u8; 700])), "{what}: under one end");
            }
            let told = lines_of_manifest(&t).len();
            run_with(&t, |c| c.now = NOW + 30);
            assert_eq!(lines_of_manifest(&t).len(), told, "{what}: nothing is left to do");
            if !killed {
                break;
            }
            steps += 1;
        }
        assert!(steps > 6, "{steps} steps");
    }
}

#[test]
fn a_log_whose_store_is_gone_is_not_put_beside_the_older_store_that_is_archived() {
    for log in [700, 900, 40, 0] {
        let t = one_conversation();
        age_all(&t.home.0, 1_780_000_000);
        run_pass(&t);
        // the program wrote its log, and its deletion stopped after the store
        fs::remove_file(source(&t, DB_SOURCE)).unwrap();
        put(&source(&t, WAL_SOURCE), &vec![3u8; log]);
        for pass in 1..3 {
            let report = run_with(&t, |c| c.now = NOW + pass * 10);
            let did = report.per_agent.get("agy").cloned().unwrap_or_default();
            assert_eq!((did.gone, did.replaced, did.kept_prev, did.failed), (if pass == 1 { 2 } else { 0 }, 0, 0, 0), "{log}: neither that is archived is what the program has");
            assert_eq!((fs::read(archived(&t, "agy", AGY_DB)).unwrap(), fs::read(archived(&t, "agy", AGY_WAL)).unwrap()), (vec![7u8; 5000], vec![9u8; 700]), "{log}: the pair stays a pair");
        }
        // the conversation is back: the two are taken together
        put(&source(&t, DB_SOURCE), &[8u8; 6000]);
        run_with(&t, |c| c.now = NOW + 30);
        assert_eq!(fs::read(archived(&t, "agy", AGY_DB)).unwrap(), [8u8; 6000]);
        assert_eq!(fs::read(archived(&t, "agy", AGY_WAL)).unwrap(), vec![3u8; log]);
    }

    // the log that is archived is that of a store before: it is set aside as ever, and the one that is alone does not take its place
    let t = one_conversation();
    leave_as_before(&t);
    fs::remove_file(source(&t, DB_SOURCE)).unwrap();
    put(&source(&t, WAL_SOURCE), &[3u8; 700]);
    run_with(&t, |c| c.now = NOW + 20);
    assert_eq!((has(&t, AGY_DB), has(&t, AGY_WAL), fs::read(archived(&t, "agy", &format!("{AGY_WAL}.prev-{}", NOW + 20))).unwrap()), (true, false, vec![9u8; 700]));

    // no store is archived: such a log is all there is of the conversation
    let t = one_conversation();
    fs::remove_file(source(&t, DB_SOURCE)).unwrap();
    run_pass(&t);
    assert_eq!(fs::read(archived(&t, "agy", AGY_WAL)).unwrap(), [9u8; 700]);
}

/// The log as the program left it whose deletion was stopped after the store, at this time.
fn a_log_alone(t: &Tree, log: &[u8], secs: u64) {
    let _ = fs::remove_file(source(t, DB_SOURCE));
    put(&source(t, WAL_SOURCE), log);
    set_mtime(&source(t, WAL_SOURCE), secs);
}

#[test]
fn a_log_whose_store_is_gone_is_kept_beside_the_pair_that_is_archived_wherever_a_pass_is_ended() {
    let held = |t: &Tree| -> Vec<Vec<u8>> { fs::read_dir(archived(t, "agy", "main/conversations")).unwrap().flatten().map(|e| fs::read(e.path()).unwrap()).collect() };
    let pair = |t: &Tree| (fs::read(archived(t, "agy", AGY_DB)).unwrap(), fs::read(archived(t, "agy", AGY_WAL)).unwrap());
    let old = (vec![7u8; 5000], vec![9u8; 700]);
    // longer than the archived one (the program added to it and not to the store, which is then the very store that is archived), as long, and shorter
    for log in [[vec![9u8; 700], vec![3u8; 200]].concat(), vec![3u8; 700], vec![3u8; 40]] {
        let mut steps = 0;
        loop {
            let t = one_conversation();
            age_all(&t.home.0, 1_780_000_000);
            run_pass(&t);
            a_log_alone(&t, &log, 1_790_000_000);
            let killed = killed_after(&t, steps, NOW + 10);
            let what = format!("{} bytes, killed after {steps} steps", log.len());
            run_with(&t, |c| c.now = NOW + 20);
            assert_eq!((pair(&t), held(&t).len(), held(&t).contains(&log)), (old.clone(), 3, true), "{what}: once, and the pair stays a pair");
            let told = lines_of_manifest(&t).len();
            let did = run_with(&t, |c| c.now = NOW + 30).per_agent["agy"].clone();
            assert_eq!((did.unchanged, did.gone, lines_of_manifest(&t).len()), (1, 0, told), "{what}: nothing is left to do");
            // it is written once more and then deleted: each that was seen stays, and the pair too
            a_log_alone(&t, &[4u8; 700], 1_790_000_100);
            run_with(&t, |c| c.now = NOW + 40);
            delete_the_conversation(&t);
            run_with(&t, |c| c.now = NOW + 50);
            assert_eq!((pair(&t), held(&t).len(), held(&t).contains(&log), held(&t).contains(&vec![4u8; 700])), (old.clone(), 4, true, true), "{what}");
            if !killed {
                break;
            }
            steps += 1;
        }
        assert!(steps > 3, "{steps} steps");
    }
}

#[test]
fn a_log_whose_store_is_gone_and_that_is_archived_as_it_is_is_not_copied_again() {
    let t = one_conversation();
    age_all(&t.home.0, 1_780_000_000);
    run_pass(&t);
    fs::remove_file(source(&t, DB_SOURCE)).unwrap();
    for pass in 1..3 {
        let did = run_with(&t, |c| c.now = NOW + pass * 10).per_agent["agy"].clone();
        assert_eq!((did.unchanged, did.copied, did.gone), (1, 0, usize::from(pass == 1)), "only the store is gone");
    }
    delete_the_conversation(&t);
    for pass in 3..5 {
        run_with(&t, |c| c.now = NOW + pass * 10);
        assert!(has(&t, AGY_DB) && has(&t, AGY_WAL), "gone one after the other: still a pair");
    }
    assert_eq!(fs::read_dir(archived(&t, "agy", "main/conversations")).unwrap().count(), 2);
}

/// The state of a pair in the archive: the first byte of the store and of its log, none for one that is not there.
fn pair_of(t: &Tree) -> (Option<u8>, Option<u8>) {
    let first = |path: &str| fs::read(archived(t, "agy", path)).ok().map(|bytes| bytes[0]);
    (first(AGY_DB), first(AGY_WAL))
}

/// Both of a pair changed, and the pass that takes them is ended at every step; the one that is put in place first is the older one. Then the program deletes its store, or its log, or both, and the next pass is
/// ended at every step too. What stands side by side is of one time, and it is the new pair when one of it was in place.
#[test]
fn a_store_and_its_log_are_both_put_in_place_when_a_pass_was_ended_between_the_two() {
    let new = (vec![8u8; 6000], vec![3u8; 900]);
    let mut between = 0;
    for (store_secs, log_secs) in [(1_790_000_000, 1_790_000_100), (1_790_000_100, 1_790_000_000)] {
        for deleted in [&[DB_SOURCE][..], &[WAL_SOURCE], &[DB_SOURCE, WAL_SOURCE]] {
            let ended = |steps: usize| {
                let t = one_conversation();
                age_all(&t.home.0, 1_780_000_000);
                run_pass(&t);
                put(&source(&t, DB_SOURCE), &new.0);
                put(&source(&t, WAL_SOURCE), &new.1);
                set_mtime(&source(&t, DB_SOURCE), store_secs);
                set_mtime(&source(&t, WAL_SOURCE), log_secs);
                let killed = killed_after(&t, steps, NOW + 10);
                deleted.iter().for_each(|rel| fs::remove_file(source(&t, rel)).unwrap());
                (t, killed)
            };
            for steps in 0.. {
                let (t, killed) = ended(steps);
                let left = pair_of(&t);
                between += usize::from(matches!(left, (Some(8), Some(9)) | (Some(7), Some(3))));
                let one_is_in_place = left != (Some(7), Some(9));
                for again in 0.. {
                    let (t, _) = ended(steps);
                    let killed_again = killed_after(&t, again, NOW + 20);
                    for pass in 3..5 {
                        run_with(&t, |c| c.now = NOW + pass * 10);
                    }
                    let what = format!("killed after {steps} and {again} steps, {deleted:?} deleted, times {store_secs} {log_secs}");
                    match pair_of(&t) {
                        // (a store that is there without a log is copied so, and the log that was archived is set aside)
                        (Some(8), None) if deleted == [WAL_SOURCE] => {}
                        pair if one_is_in_place => assert_eq!(pair, (Some(8), Some(3)), "{what}"),
                        pair => assert!(matches!(pair, (Some(7), Some(9)) | (Some(8), Some(3))), "{what}: {pair:?}"),
                    }
                    let told = lines_of_manifest(&t).len();
                    run_with(&t, |c| c.now = NOW + 50);
                    assert_eq!(lines_of_manifest(&t).len(), told, "{what}: nothing is left to do");
                    if !killed_again {
                        break;
                    }
                }
                if !killed {
                    break;
                }
            }
        }
    }
    assert!(between >= 6, "no pass was ended between the two");
}

/// What is not whole any more, or is beside another store than the pass had put there, is not put in place, and what is in its place is never lost.
#[test]
fn the_other_one_of_a_pair_is_put_in_place_only_when_the_bytes_say_that_it_belongs_there() {
    const PART: &str = "main/conversations/c1.db-wal.part";
    for (path, bytes, pair) in [("", vec![], (8, 3)), (PART, vec![3u8; 300], (8, 9)), (PART, vec![4u8; 900], (8, 9)), (AGY_DB, vec![6u8; 6000], (6, 9))] {
        let t = one_conversation();
        age_all(&t.home.0, 1_780_000_000);
        run_pass(&t);
        put(&source(&t, DB_SOURCE), &[8u8; 6000]);
        put(&source(&t, WAL_SOURCE), &[3u8; 900]);
        set_mtime(&source(&t, DB_SOURCE), 1_790_000_000); // the older one is put in place first
        let ended = (0..20).any(|steps| killed_after(&t, steps, NOW + 10) && pair_of(&t) == (Some(8), Some(9)));
        assert!(ended && has(&t, PART), "between the two");
        if !path.is_empty() {
            put(&archived(&t, "agy", path), &bytes);
        }
        delete_the_conversation(&t);
        run_with(&t, |c| c.now = NOW + 20);
        assert_eq!((pair_of(&t), has(&t, PART)), ((Some(pair.0), Some(pair.1)), false), "{path} {}", bytes.len());
        let aside = fs::read(archived(&t, "agy", &format!("{AGY_WAL}.prev-{}", NOW + 20))).ok();
        assert_eq!(aside, (pair.1 == 3).then(|| vec![9u8; 700]), "the log that was there is kept");
        if pair.1 == 3 {
            assert_eq!((events(&t, "agy", AGY_DB), events(&t, "agy", AGY_WAL)), (vec!["copied".to_string(), "replaced".into(), "gone".into()], vec!["copied".to_string(), "moved".into(), "replaced".into(), "gone".into()]));
        }
    }
}

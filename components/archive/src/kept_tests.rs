//! The tests of what is kept when a source got smaller, was emptied or is gone, of the making of new copies, and of what a pass says that stopped (`M33-P52`, after two reviews of 0.0.6).

use super::*;

const HISTORY: &str = "main/history.jsonl";
const SOURCE: &str = ".claude/history.jsonl";

/// A home with nothing but the history of Claude.
fn one_history(text: &[u8]) -> Tree {
    let t = Tree { home: Scratch::new("home"), arch: Scratch::new("arch") };
    write(&t, SOURCE, text, 1_780_000_000);
    t
}

fn write(t: &Tree, rel: &str, text: &[u8], secs: u64) {
    put(&source(t, rel), text);
    set_mtime(&source(t, rel), secs);
}

fn at(t: &Tree, now: i64) -> Report {
    run_with(t, |c| c.now = now)
}

/// The names of the files below `dir` that are no copies: what a pass makes and has not put in place.
fn half_made(dir: &Path) -> Vec<String> {
    let files = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    let names = files.flat_map(|path| if path.is_dir() { half_made(&path) } else { vec![path.file_name().unwrap().to_string_lossy().into_owned()] });
    names.filter(|name| name.contains(".part") && name != "x.part").collect()
}

/// The bytes of every file below `dir`.
fn bytes_below(dir: &Path) -> Vec<Vec<u8>> {
    let files = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    files.flat_map(|path| if path.is_dir() { bytes_below(&path) } else { vec![fs::read(path).unwrap()] }).collect()
}

#[test]
fn a_copy_that_no_line_tells_of_is_kept_when_the_source_is_shorter() {
    // the pass that appended, or made the first copy, was ended before it wrote its line
    for first in [false, true] {
        let t = one_history(b"one\n");
        if !first {
            at(&t, NOW);
        }
        write(&t, SOURCE, b"one\ntwo\nthree\n", 1_780_000_100);
        let manifest = t.arch.0.join(manifest::NAME);
        let before = fs::read(&manifest).unwrap_or_default();
        at(&t, NOW + 10);
        fs::write(&manifest, before).unwrap();
        write(&t, SOURCE, b"new\nfour\n", 1_780_000_200);
        let report = at(&t, NOW + 20);
        let aside = format!("{HISTORY}.prev-{}", NOW + 20);
        assert_eq!((report.per_agent["claude"].kept_prev, report.per_agent["claude"].failed), (1, 0), "first copy: {first}");
        assert_eq!(fs::read(archived(&t, "claude", &aside)).unwrap(), b"one\ntwo\nthree\n", "first copy: {first}");
        assert_eq!(fs::read(archived(&t, "claude", HISTORY)).unwrap(), b"new\nfour\n");
        let line = lines_of_manifest(&t).into_iter().find(|v| v["path"] == aside.as_str()).unwrap();
        assert_eq!((line["event"].as_str(), line["size"].as_u64()), (Some("kept_prev"), Some(14)), "the line is of the bytes that are kept");
    }
}

#[test]
fn a_copy_that_has_to_be_kept_and_cannot_be_read_is_not_written_over() {
    let t = one_history(b"one\ntwo\n");
    at(&t, NOW);
    let copy = archived(&t, "claude", HISTORY);
    fs::write(&copy, b"one\ntwo\nthree\n").unwrap();
    fs::set_permissions(&copy, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::File::open(&copy).is_ok() {
        return; // the tests run as one who may read everything
    }
    let report = at(&t, NOW + 10);
    assert_eq!((report.per_agent["claude"].failed, report.per_agent["claude"].replaced, report.errors.len()), (1, 0, 1));
    fs::set_permissions(&copy, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(fs::read(&copy).unwrap(), b"one\ntwo\nthree\n");
}

#[test]
fn the_copy_of_a_source_that_was_emptied_is_kept_before_the_source_grows_again() {
    let t = one_history(b"one\ntwo\n");
    at(&t, NOW);
    write(&t, SOURCE, b"", 1_780_000_100);
    assert_eq!(run_with(&t, |c| (c.dry_run, c.now) = (true, NOW + 10)).per_agent["claude"].kept_prev, 1);
    let report = at(&t, NOW + 10);
    assert_eq!((report.per_agent["claude"].replaced, report.per_agent["claude"].kept_prev), (1, 1));
    let aside = archived(&t, "claude", &format!("{HISTORY}.prev-{}", NOW + 10));
    assert_eq!((fs::read(&aside).unwrap(), fs::read(archived(&t, "claude", HISTORY)).unwrap()), (b"one\ntwo\n".to_vec(), vec![]));
    let told = lines_of_manifest(&t).len();
    for secs in [1_780_000_100, 1_780_000_200] {
        write(&t, SOURCE, b"", secs);
        let report = at(&t, NOW + 20);
        assert_eq!((report.per_agent["claude"].replaced, report.per_agent["claude"].kept_prev, lines_of_manifest(&t).len()), (0, 0, told), "nothing is done, and nothing is said to be");
    }
    write(&t, SOURCE, b"other words\n", 1_780_000_300);
    at(&t, NOW + 30);
    assert_eq!((fs::read(&aside).unwrap(), fs::read(archived(&t, "claude", HISTORY)).unwrap()), (b"one\ntwo\n".to_vec(), b"other words\n".to_vec()));
}

#[test]
fn a_time_that_is_far_ahead_is_not_a_moment_ago() {
    let t = one_history(b"one\n");
    write(&t, SOURCE, b"one\n", NOW as u64 + 31_000_000);
    write(&t, ".codex/history.jsonl", b"soon\n", NOW as u64 + 30);
    // the time of the store is ahead, and its log is written now: the pair is still in use
    write(&t, ".gemini/antigravity-cli/conversations/c1.db", b"store", NOW as u64 + 31_000_000);
    write(&t, ".gemini/antigravity-cli/conversations/c1.db-wal", b"log", NOW as u64 - 5);
    let report = run_with(&t, |c| c.quiet_secs = 60);
    let of = |agent: &str| (report.per_agent[agent].copied, report.per_agent[agent].recent);
    assert_eq!((of("claude"), of("codex"), of("agy")), ((1, 0), (0, 1), (0, 2)));
    assert_eq!(fs::read(archived(&t, "claude", HISTORY)).unwrap(), b"one\n");
}

const PART: &str = "main/projects/-p/s/tool-results/x.part";
const PART_SOURCE: &str = ".claude/projects/-p/s/tool-results/x.part";

#[test]
fn a_source_whose_own_name_ends_in_part_is_copied_once_and_its_copy_stays() {
    let t = one_history(b"one\n");
    write(&t, PART_SOURCE, b"part of an answer", 1_780_000_000);
    write(&t, PART_SOURCE.strip_suffix(".part").unwrap(), b"the answer", 1_780_000_100); // it was made as `x.part` once
    at(&t, NOW);
    let second = at(&t, NOW + 10);
    assert_eq!((second.per_agent["claude"].unchanged, second.per_agent["claude"].replaced), (3, 0));
    fs::remove_file(source(&t, PART_SOURCE)).unwrap();
    fs::remove_file(t.arch.0.join(making::MAKING)).unwrap(); // also in an archive that an earlier version left, by its line
    for pass in 2..4 {
        at(&t, NOW + pass * 10);
        assert_eq!(fs::read(archived(&t, "claude", PART)).unwrap(), b"part of an answer");
    }
    assert_eq!(events(&t, "claude", PART), ["copied", "gone"]);
}

#[test]
fn what_a_pass_left_half_made_is_known_by_what_it_wrote_down_and_not_by_its_name() {
    let t = one_history(b"one\n");
    write(&t, PART_SOURCE, b"part of an answer", 1_780_000_000);
    at(&t, NOW);
    let note = t.arch.0.join(making::MAKING);
    assert_eq!(fs::metadata(&note).unwrap().permissions().mode() & 0o777, 0o600, "it holds names: it is the person's alone");
    // the second name was cut while it was written: what it names so far is a copy
    fs::write(&note, format!("claude/main/projects/-p/a.jsonl.part-1\0claude/{HISTORY}")).unwrap();
    put(&archived(&t, "claude", "main/projects/-p/a.jsonl.part-1"), b"half of a copy whose source is gone");
    fs::remove_file(source(&t, PART_SOURCE)).unwrap();
    fs::remove_file(source(&t, SOURCE)).unwrap();
    at(&t, NOW + 10);
    assert_eq!(half_made(&t.arch.0), Vec::<String>::new());
    assert_eq!((fs::read(archived(&t, "claude", HISTORY)).unwrap(), fs::read(archived(&t, "claude", PART)).unwrap()), (b"one\n".to_vec(), b"part of an answer".to_vec()));
}

/// The name a new copy would be made under is that of a copy: this one is not touched, wherever the pass is ended.
#[test]
fn a_new_copy_is_never_made_over_a_copy_that_has_such_a_name() {
    let (whole, whole_source) = (PART.strip_suffix(".part").unwrap(), PART_SOURCE.strip_suffix(".part").unwrap());
    let mut steps = 0;
    loop {
        let t = one_history(b"one\n");
        write(&t, PART_SOURCE, b"part of an answer", 1_780_000_000);
        write(&t, whole_source, b"the answer", 1_780_000_100);
        at(&t, NOW);
        fs::remove_file(source(&t, PART_SOURCE)).unwrap();
        write(&t, whole_source, b"another answer", 1_780_000_200);
        let killed = killed_after(&t, steps, NOW + 10);
        at(&t, NOW + 20);
        assert_eq!((fs::read(archived(&t, "claude", PART)).unwrap(), fs::read(archived(&t, "claude", whole)).unwrap()), (b"part of an answer".to_vec(), b"another answer".to_vec()), "killed after {steps} steps");
        assert_eq!(half_made(&t.arch.0), Vec::<String>::new(), "killed after {steps} steps");
        if !killed {
            break;
        }
        steps += 1;
    }
    assert!(steps > 3, "{steps} steps");
}

#[test]
fn a_new_copy_that_cannot_be_put_in_place_is_not_left_behind() {
    let t = one_history(b"one\n");
    fs::create_dir_all(archived(&t, "claude", HISTORY)).unwrap(); // a folder has its place
    write(&t, ".codex/history.jsonl", b"soon\n", 1_780_000_100); // what is made next is written down over it
    let report = at(&t, NOW);
    assert_eq!((report.per_agent["claude"].failed, report.per_agent["claude"].copied, report.per_agent["codex"].copied), (1, 0, 1));
    assert_eq!(half_made(&t.arch.0), Vec::<String>::new());
}

/// Any folder of the archive may be a link to another disk: no rename goes there from another folder. (Without a second disk to try it on there is nothing to test here; that no rename leaves its folder is asked
/// in every test, `on_one_mount`.)
#[test]
fn a_folder_of_the_archive_that_is_on_another_disk_gets_its_copies_too() {
    use lico_os::unix::fs::MetadataExt;
    for link in ["claude", "claude/main", "claude/main/projects", "claude/main/projects/-p"] {
        let t = Tree { arch: Scratch::below(std::env::temp_dir(), "arch"), ..one_history(b"one\ntwo\n") };
        write(&t, ".claude/projects/-p/a.jsonl", b"one\ntwo\n", 1_780_000_000);
        let other = Scratch::new("other");
        if fs::metadata(&other.0).unwrap().dev() == fs::metadata(&t.arch.0).unwrap().dev() {
            return;
        }
        fs::create_dir_all(t.arch.0.join(link).parent().unwrap()).unwrap();
        symlink(&other.0, t.arch.0.join(link)).unwrap();
        assert_eq!((at(&t, NOW).per_agent["claude"].copied, bytes_below(&other.0).is_empty()), (2, false), "{link}");
        write(&t, ".claude/projects/-p/a.jsonl", b"new\n", 1_780_000_100);
        let report = at(&t, NOW + 10);
        assert_eq!((report.per_agent["claude"].kept_prev, &report.errors), (1, &vec![]), "{link}");
        assert_eq!(fs::read(archived(&t, "claude", "main/projects/-p/a.jsonl")).unwrap(), b"new\n");
        assert_eq!((half_made(&t.arch.0), half_made(&other.0)), (vec![], vec![]), "{link}");
    }
}

#[test]
fn a_pass_that_stops_for_space_does_not_count_what_it_did_not_do() {
    let t = one_history(b"one\ntwo\n");
    at(&t, NOW);
    write(&t, SOURCE, b"new\n", 1_780_000_100); // it would replace the copy and keep the old one
    let report = run_with(&t, |c| {
        c.now = NOW + 10;
        c.free = |_| Some(0);
    });
    let did = &report.per_agent["claude"];
    assert_eq!((report.stopped_for_space, did.seen, did.copied, did.replaced, did.kept_prev, did.bytes), (true, 1, 0, 0, 0, 0));
    assert_eq!(fs::read(archived(&t, "claude", HISTORY)).unwrap(), b"one\ntwo\n");
}

/// Every place a pass can be ended at, for a source that was copied, grew, got shorter, was emptied, or has a name that ends in `.part`: what the archive had is still there, also when the source is gone when the
/// next pass comes, nothing half made is left, and nothing half made is at a name of a copy.
#[test]
fn a_pass_that_is_killed_while_it_copies_loses_nothing_and_leaves_nothing_behind() {
    const OLD: &[u8] = b"one\ntwo\n";
    for new in [&b"one\ntwo\nthree\n"[..], b"new\n", b""] {
        for source_is_gone in [false, true] {
            let mut steps = 0;
            loop {
                let t = one_history(OLD);
                at(&t, NOW);
                // as an earlier version left it: nothing says what is being made, a leftover, and a copy that only looks like one
                fs::remove_file(t.arch.0.join(making::MAKING)).unwrap();
                put(&archived(&t, "claude", "main/history.jsonl.part"), b"half");
                write(&t, SOURCE, new, 1_780_000_100);
                write(&t, PART_SOURCE, b"part of an answer", 1_780_000_200);
                let killed = killed_after(&t, steps, NOW + 10);
                let put_there = archived(&t, "claude", PART).exists();
                if source_is_gone {
                    fs::remove_file(source(&t, SOURCE)).unwrap();
                    fs::remove_file(source(&t, PART_SOURCE)).unwrap();
                }
                for pass in 2..4 {
                    at(&t, NOW + pass * 10);
                }
                let what = format!("to {} bytes, killed after {steps} steps, source gone: {source_is_gone}", new.len());
                let held = bytes_below(&t.arch.0.join("claude"));
                assert!(held.iter().any(|bytes| bytes.starts_with(OLD)), "{what}: what was kept");
                assert_eq!((half_made(&t.arch.0), held.contains(&b"half".to_vec())), (vec![], false), "{what}: nothing half made is left");
                let copy = fs::read(archived(&t, "claude", HISTORY)).ok();
                assert!(copy.is_none() || copy.as_deref() == Some(OLD) || copy.as_deref() == Some(new), "{what}: a copy is whole");
                if !source_is_gone {
                    assert_eq!(copy.as_deref(), Some(new), "{what}");
                }
                if put_there || !source_is_gone {
                    assert_eq!(fs::read(archived(&t, "claude", PART)).unwrap(), b"part of an answer", "{what}: a copy that has no line yet is no leftover");
                }
                if !killed {
                    break;
                }
                steps += 1;
            }
            assert!(steps > 5, "{steps} steps");
        }
    }
}

#[test]
fn the_line_of_an_old_copy_that_is_kept_is_of_the_bytes_that_are_kept() {
    let t = one_history(b"first text\n");
    at(&t, NOW);
    let manifest = t.arch.0.join(manifest::NAME);
    let before = fs::read(&manifest).unwrap();
    // as long as before, and the pass was ended when the copy was in place and before its line was whole
    write(&t, SOURCE, b"other text\n", 1_780_000_100);
    at(&t, NOW + 10);
    fs::write(&manifest, before).unwrap();
    write(&t, SOURCE, b"short\n", 1_780_000_200);
    at(&t, NOW + 20);
    let aside = format!("{HISTORY}.prev-{}", NOW + 20);
    assert_eq!(fs::read(archived(&t, "claude", &aside)).unwrap(), b"other text\n");
    let line = lines_of_manifest(&t).into_iter().find(|v| v["path"] == aside.as_str()).unwrap();
    assert_eq!((line["event"].as_str(), line["size"].as_u64()), (Some("kept_prev"), Some(11)));
    let hash = sha256::hex_of(b"other text\n");
    assert_eq!((line["head"].as_str(), line["tail"].as_str()), (Some(hash.as_str()), Some(hash.as_str())));
    assert_ne!(line["sha256"].as_str(), Some(sha256::hex_of(b"first text\n").as_str()));
    assert_ne!(line["mtime_ns"].as_i64(), Some(1_780_000_000_000_000_000), "nor the time of the text before");
}

#[test]
fn a_half_made_copy_that_could_not_be_removed_is_removed_by_a_later_pass() {
    // named by the pass that made it, or left by an earlier version, which named nothing
    for named in [true, false] {
        let t = one_history(b"one\n");
        at(&t, NOW);
        let half = "claude/main/projects/-p/a.jsonl.part";
        put(&t.arch.0.join(half), b"half of a copy whose source is gone");
        let note = t.arch.0.join(making::MAKING);
        if named { fs::write(&note, format!("{half}\0")).unwrap() } else { fs::remove_file(&note).unwrap() }
        let folder = t.arch.0.join(half).parent().unwrap().to_path_buf();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o500)).unwrap();
        let shut = fs::File::create(folder.join("try")).is_err();
        // more than one new copy is made in the pass that cannot remove it, and in the one after
        for (pass, secs) in [(1, 1_780_000_100), (2, 1_780_000_200)] {
            write(&t, SOURCE, format!("new {pass}\n").as_bytes(), secs);
            write(&t, ".codex/history.jsonl", format!("soon {pass}\n").as_bytes(), secs + 1);
            at(&t, NOW + pass * 10);
        }
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
        if !shut {
            return; // the tests run as one who may write everywhere
        }
        assert_eq!(half_made(&t.arch.0), ["a.jsonl.part"], "named: {named}");
        at(&t, NOW + 30);
        assert_eq!(half_made(&t.arch.0), Vec::<String>::new(), "named: {named}");
        assert_eq!(fs::read(archived(&t, "claude", HISTORY)).unwrap(), b"new 2\n");
    }
}

/// What is half made can have the name of a source that comes later. When the copy of that source has the name, it is not removed any more, also when the removal failed in the very pass that put it there.
#[test]
fn a_copy_that_has_the_name_of_what_could_not_be_removed_is_not_removed_for_it() {
    // its removal is asked for twice in a pass that finds the source: before anything else, and when the source is found
    for failures in [1, 2] {
        let mut steps = 0;
        loop {
            let t = one_history(b"one\n");
            at(&t, NOW);
            let half = format!("claude/{PART}");
            put(&t.arch.0.join(&half), b"half");
            fs::write(t.arch.0.join(making::MAKING), format!("{half}\0")).unwrap();
            write(&t, SOURCE, b"new\n", 1_780_000_100); // it is copied before the other, and what is named is written down again
            write(&t, PART_SOURCE, b"part of an answer", 1_780_000_200);
            STUCK.set(failures);
            let killed = killed_after(&t, steps, NOW + 10);
            STUCK.set(0);
            let put_there = fs::read(archived(&t, "claude", PART)).is_ok_and(|bytes| bytes == b"part of an answer");
            fs::remove_file(source(&t, PART_SOURCE)).unwrap();
            for pass in 2..4 {
                at(&t, NOW + pass * 10);
            }
            let copy = fs::read(archived(&t, "claude", PART)).ok();
            if put_there || failures == 1 {
                assert_eq!(copy, put_there.then(|| b"part of an answer".to_vec()), "{failures} failures, killed after {steps} steps");
            }
            if !killed {
                break;
            }
            steps += 1;
        }
        assert!(steps > 5, "{steps} steps");
    }
}

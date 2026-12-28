//! The measure of solid files (`src/solid.rs`) with a real, tiny crate that cargo builds in the real cage; where the end of a run is what is asked about, with a run
//! that is only played.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

mod solid_tree;

use lico_xtask::solid::{measure, report, report_times, work_folder, Measure, Runner, Times, PATIENCE};
use lico_xtask::solid_kept::End;
use lico_xtask::solid_records::{record, records, Got, Results};
use lico_xtask::solid_run::{cargo_test, own_env, Caged, Ran, Run, MEMORY};
use solid_tree::*;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

const XTASK: &str = env!("CARGO_BIN_EXE_xtask");
const LARGER: &str = "pub fn larger(a: i32, b: i32) -> bool {\n    a > b\n}\n\n";
const BOTH: &str = "pub fn both(a: bool, b: bool) -> bool {\n    a && b\n}\n\n";

fn caged(root: &Path, memory: u64) -> Caged {
    Caged::new(root, &own_env(), memory, Path::new(XTASK)).unwrap()
}

/// Measures the one source of the tiny crate at `at/tree`.
fn measured(at: &Path, reuse: bool, patience: (f64, f64), run: Runner) -> Result<(Got, Times), String> {
    let (results, times) = measure(&[LIB.to_string()], &Measure { root: &at.join("tree"), work: &at.join("work"), workers: 1, reuse, patience, run })?;
    assert_eq!(results.keys().collect::<Vec<_>>(), [LIB]);
    Ok((results[LIB].clone(), times))
}

/// The same, with cargo and the cage, every change.
fn whole(at: &Path) -> Result<Got, String> {
    let cage = caged(&at.join("tree"), MEMORY);
    measured(at, false, PATIENCE, &|run| cargo_test(&cage, run)).map(|(got, _)| got)
}

fn missed(got: &Got) -> Vec<(usize, &str)> {
    got.missed.iter().map(|(no, kind, _)| (*no, kind.as_str())).collect()
}

fn played(end: End, said: &str, seconds: f64) -> Result<Ran, String> {
    Ok(Ran { end, said: said.to_string(), seconds })
}

#[test]
fn the_tests_of_the_component_run_for_each_change_and_it_is_said_which_went_unnoticed() {
    let at = scratch("solid_measure");
    let root = at.join("tree");
    let source = format!("{LARGER}{BOTH}pub fn next_even(from: i32) -> i32 {{\n    let mut n = from;\n    loop {{\n        n += 1;\n        if n % 2 == 1 {{ continue; }}\n        break n;\n    }}\n}}\n\npub fn depth(n: u32) -> u32 {{\n    if n == 0 {{ return 0; }}\n    1 + depth(n - 1)\n}}\n");
    let even = "assert!(next_even(1) == 2 && next_even(2) == 4); assert!(depth(3) == 3);";
    let roomy = "    #[test]\n    fn roomy() { let big: Vec<u8> = Vec::with_capacity(1 << 30); assert!(big.capacity() >= 1 << 30); }\n";
    let strict = format!("#[cfg(test)]\nmod tests {{\n    use super::*;\n    #[test]\n    fn strict() {{ assert!(larger(2, 1) && !larger(1, 1)); assert!(both(true, true) && !both(true, false)); {even} }}\n{roomy}}}\n");
    let loose = format!("#[cfg(test)]\nmod tests {{\n    use super::*;\n    #[test]\n    fn loose() {{ assert!(larger(2, 1) && !larger(1, 1)); assert!(both(true, true)); {even} }}\n}}\n");
    let held = format!("{source}{strict}");
    a_crate(&root, &held);
    let got = whole(&at).unwrap();
    // eight changes; `break;` for `continue;` does not build, and a change that does not build shows nothing; `depth(n + 1)` never comes back and the test program dies
    // of it, which is a change noticed
    assert_eq!(got, Got { built: 7, noticed: 7, no_build: 1, ..Got::default() });
    assert_eq!(record(&[(LIB.to_string(), got)].into(), &root).unwrap(), [LIB]);
    assert_eq!(records(&root)[LIB].changes, 7);
    assert_eq!((text(&root, LIB), text(&at, &format!("work/tree0/{LIB}"))), (held.clone(), held.clone()), "the change is made in a copy, and taken back there");

    write(&root, LIB, &format!("{source}{loose}"));
    let got = whole(&at).unwrap();
    assert_eq!((got.noticed, got.missed.clone(), got.kept), (6, vec![(6, "and".to_string(), "a && b".to_string())], 0), "asked for whole, a measure takes nothing from the one before");
    assert!(record(&[(LIB.to_string(), got)].into(), &root).unwrap().is_empty());
    assert!(records(&root).is_empty(), "the record it had is gone");

    write(&root, LIB, &held.replace("larger(2, 1)", "larger(1, 2)"));
    let refused = whole(&at).expect_err("tests that fail as the tree is were taken for tests that notice");
    assert!(refused.contains("lico-tiny: its own tests do not pass as the tree is"), "{refused}");
    assert!(!at.join("work/place0/scratch").exists(), "a measure that says it cannot go on leaves nothing in its scratch folder either");

    write(&root, LIB, &held);
    let little = caged(&root, 1 << 29); // `roomy` asks for more than this
    let refused = measured(&at, false, PATIENCE, &|run| cargo_test(&little, run)).expect_err("a test program asked for more memory than the measure gives, and got it");
    assert!(refused.contains("do not pass as the tree is") && refused.contains("a test program died"), "{refused}");
}

#[test]
fn an_end_the_measure_does_not_know_is_a_change_that_went_unnoticed() {
    let at = scratch("solid_unknown");
    let text = "pub fn larger(a: i32, b: i32) -> bool {\n    a > b\n}\n";
    a_crate(&at.join("tree"), text);
    let no_space = "error: failed to write `target/x`\n\nCaused by:\n  No space left on device (os error 28)\n";
    let (got, _) = measured(&at, false, PATIENCE, &|run| if fs::read_to_string(run.tree.join(LIB)).unwrap() == text { played(End::Survived, "", 0.1) } else { played(End::Unknown, no_space, 0.1) }).unwrap();
    assert!(got.built == 1 && got.noticed == 0 && !got.holds(), "{got:?}");
    assert_eq!(got.missed, [(2, "gt".to_string(), "a > b   [the run ended in a way the measure does not know: No space left on device (os error 28)]".to_string())]);
}

#[test]
fn the_patience_is_by_the_time_of_the_tests_alone_and_the_tests_as_they_are_run_once() {
    let at = scratch("solid_patience");
    a_crate(&at.join("tree"), LARGER);
    let calls = Mutex::new(Vec::new());
    let said = "test result: ok. 4 passed; 0 failed; finished in 0.25s\ntest result: ok. 2 passed; 0 failed; finished in 1.50s\n";
    let play = |run: &Run| {
        calls.lock().unwrap().push((run.only.contains(&"--lib"), run.limit));
        // 50 s with the build, but the tests themselves say 1.75 s
        if run.only.is_empty() { played(End::Survived, said, 50.0) } else { played(End::Noticed, "tests::t", 0.2) }
    };
    let (got, _) = measured(&at, false, (10.0, 20.0), &play).unwrap();
    assert_eq!((got.noticed, std::mem::take(&mut *calls.lock().unwrap())), (1, vec![(false, 1800.0), (true, 35.0)]));
    measured(&at, false, (40.0, 20.0), &play).unwrap();
    assert_eq!(calls.lock().unwrap()[1], (true, 40.0), "and never less than the least");
}

#[test]
fn a_change_that_makes_the_tests_run_without_end_is_stopped_counted_as_noticed_and_counted_apart() {
    let at = scratch("solid_no_end");
    let root = at.join("tree");
    a_crate(&root, "pub fn halvings(from: u32) -> u32 {\n    let (mut n, mut steps) = (from, 0);\n    loop {\n        if n <= 1 {\n            break;\n        }\n        n /= 2;\n        steps += 1;\n    }\n    steps\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n    #[test]\n    fn halves() { assert!(halvings(EIGHT.trim().parse().unwrap()) == 3 && halvings(1) == 0); }\n    const EIGHT: &str = include_str!(\"../../../tests/fixtures/eight.txt\");\n}\n");
    write(&root, "tests/fixtures/eight.txt", "8\n"); // a source may read a fixture of the tree: the copy holds those too
    let cage = caged(&root, MEMORY);
    // the build needs a share of the patience too: the runs that change something are given it, and no more
    let (got, times) = measured(&at, false, (8.0, 2.0), &|run| cargo_test(&cage, run)).unwrap();
    // `<=` to `>`, `break;` to `continue;` (a loop without end), `+=` to `-=`
    assert!(got.built == 3 && got.noticed == 3 && got.missed.is_empty(), "{got:?}");
    assert!(got.no_end >= 1 && got.waited.len() as u64 == got.no_end, "the loop without end is counted among those noticed, and apart: {got:?}");
    let waited = (5, "break".to_string(), "break;   [did not end: tests::halves]".to_string());
    assert!(got.waited.contains(&waited), "each change that was noticed only by waiting is named, with the tests that did not end: {got:?}");
    let said = report(&[(LIB.to_string(), got)].into());
    assert!(said.contains(&"    noticed only by tests that did not end: line 5 (break): break;   [did not end: tests::halves]".to_string()), "{said:?}");
    let long: Vec<f64> = times.each.iter().filter(|one| one.end == End::NoEnd).map(|one| one.seconds).collect();
    assert!(times.each.len() == 3 && !long.is_empty() && long.iter().all(|s| *s >= 8.0), "the seconds of each change are kept, and the waiting is the patience: {times:?}");
    assert!(times.changes >= times.each.iter().map(|one| one.seconds).sum::<f64>() - 0.5 && times.unchanged > 0.0, "one worker: the changes take what each of them took: {times:?}");
    let said = report_times(&times, 4);
    assert!(said[0].ends_with("(3 run on 3 worker(s), 0 not run)") && said.len() == 5 && said[2].contains("s  no_end    components/tiny/src/lib.rs:"), "{said:?}");
}

/// Through the program itself, as a person calls it: what is asked is what a changed source finds of the person, and what it can do.
#[test]
fn what_a_changed_source_does_stays_in_the_cage() {
    let at = scratch("solid_caged");
    let root = at.join("tree");
    a_crate(&root, r##"pub fn tidy(keep: bool, path: &str) -> bool {
    if !keep {
        return std::fs::remove_file(path).is_ok();
    }
    false
}

pub fn stop(mine: bool) -> bool {
    if !mine {
        return std::process::Command::new("sh").args(["-c", "kill -TERM 0"]).status().is_ok();
    }
    false
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_kept_file_stays() {
        let guarded = concat!(env!("CARGO_MANIFEST_DIR"), "/guarded.txt");
        assert!(!super::tidy(true, guarded));
        assert!(std::path::Path::new(guarded).exists());
    }
    #[test]
    fn nothing_is_stopped() { assert!(!super::stop(true)); }
    #[test]
    fn the_places_are_of_the_cage_and_empty() {
        let of = |name: &str| std::env::var(name).unwrap_or_default();
        assert!(of("HOME").ends_with("/scratch/home") && of("XDG_RUNTIME_DIR").ends_with("/scratch/run") && of("TMPDIR").ends_with("/scratch/tmp"));
        assert!(of("LICO_NOT_FOR_THE_CAGE").is_empty() && of("DISPLAY").is_empty() && of("DBUS_SESSION_BUS_ADDRESS").is_empty());
        assert!(!of("TMPDIR").contains("a_long_name"), "a socket of a test lives under this folder, and its whole name has 107 bytes at most");
        let mark = std::path::Path::new(&of("TMPDIR")).join("mark");
        assert!(!mark.exists(), "what an earlier run left is still there");
        std::fs::write(&mark, "left").unwrap();
        let locked = std::path::Path::new(&of("TMPDIR")).join("locked");
        assert!(!locked.exists(), "a folder an earlier run locked is still there");
        std::fs::create_dir_all(locked.join("inner")).unwrap();
        std::fs::write(locked.join("inner").join("kept"), "left").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0)).unwrap();
    }
    #[test]
    fn a_hundred_threads_at_once_have_room() {
        let gate = std::sync::Arc::new(std::sync::Barrier::new(100));
        let all: Vec<_> = (0..100u8).map(|i| {
            let gate = gate.clone();
            std::thread::spawn(move || {
                let held = vec![i; 4096];
                gate.wait();
                held.len()
            })
        }).collect();
        assert!(all.into_iter().all(|thread| thread.join().unwrap() == 4096));
    }
}
"##);
    write(&root, "components/tiny/guarded.txt", "kept\n");
    fs::create_dir(at.join("work")).unwrap();
    let link = at.join("a_long_name_that_is_a_link_".repeat(3));
    std::os::unix::fs::symlink(at.join("work"), &link).unwrap();

    // a compiler that writes down what it is asked: inside the cage it cannot
    let (bin, asked) = (at.join("bin"), at.join("asked"));
    fs::create_dir(&bin).unwrap();
    let real = String::from_utf8(Command::new("sh").args(["-c", "command -v rustc"]).output().unwrap().stdout).unwrap();
    lico_testkit::stand_in(&bin.join("rustc"), &format!("#!/bin/sh\n{{ echo \"$*\" >> '{}'; }} 2>/dev/null\nexec '{}' \"$@\"\n", asked.display(), real.trim()));
    let done = Command::new(XTASK).args(["solid", "measure", LIB, "--workers", "1", "--root"]).arg(&root).env("LICO_NOT_FOR_THE_CAGE", "a key").env("DISPLAY", ":0").env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/x")
        .env("PATH", format!("{}:{}", bin.display(), std::env::var("PATH").unwrap())).env("LICO_BUILD_ROOT", &link).output().unwrap();
    let said = String::from_utf8(done.stdout).unwrap();
    assert_eq!(fs::read_to_string(&asked).unwrap(), "-vV\n--print sysroot\n", "the compiler is asked once, not at every run");
    assert_eq!(text(&at, "work/solid/tree0/components/tiny/guarded.txt"), "kept\n", "the change that removes what it was told to keep removed it: nothing held it");
    assert!(!at.join("work/solid/place0/scratch").exists(), "what the last run left (a folder it locked too) is taken away when the measure ends");
    // with `if keep` the file is asked to be removed, the cage refuses, and the test sees a file that stayed; with `if mine` the test program signals its group, which is
    // itself alone (the build goes on and says that a test program died)
    let unnoticed: Vec<&str> = said.lines().filter_map(|line| line.trim_start().strip_prefix("not noticed: ")).collect();
    assert!(said.starts_with(&format!("not solid            3 of    6 changes noticed  {LIB}\n")), "{said} {}", String::from_utf8_lossy(&done.stderr));
    assert_eq!(unnoticed, ["line 2 (not): if !keep {", "line 3 (ok): return std::fs::remove_file(path).is_ok();", "line 10 (ok): return std::process::Command::new(\"sh\").args([\"-c\", \"kill -TERM 0\"]).status().is_ok();"]);
    assert_eq!((done.status.code(), records(&root).len()), (Some(1), 0));
}

#[test]
fn the_linker_of_the_compiler_is_used_when_it_is_there_and_runs_in_the_cage() {
    let at = scratch("solid_linker");
    let env = caged(&at, MEMORY).env(&at);
    let sysroot = Command::new("rustc").args(["--print", "sysroot"]).output().unwrap().stdout;
    let host = String::from_utf8(Command::new("rustc").arg("-vV").output().unwrap().stdout).unwrap().lines().find_map(|line| line.strip_prefix("host: ").map(str::to_string)).unwrap();
    let folder = Path::new(String::from_utf8(sysroot).unwrap().trim()).join("lib/rustlib").join(host).join("bin/gcc-ld");
    if folder.join("ld.lld").is_file() {
        assert_eq!(env["RUSTFLAGS"], format!("-C link-arg=-B{} -C link-arg=-fuse-ld=lld", folder.display()));
        assert!(Command::new(XTASK).args(["cage", "--limit", "10", "--"]).arg(folder.join("ld.lld")).arg("--version").status().unwrap().success());
    } else {
        assert!(!env.contains_key("RUSTFLAGS"));
    }
}

#[test]
fn the_tests_inside_the_library_run_first_and_the_rest_only_when_they_noticed_nothing() {
    let at = scratch("solid_first");
    let root = at.join("tree");
    a_crate(&root, &format!("{LARGER}{BOTH}#[cfg(test)]\nmod tests {{\n    #[test]\n    fn inside() {{ assert!(super::larger(2, 1) && !super::larger(1, 1)); }}\n}}\n"));
    write(&root, "components/tiny/tests/beside.rs", "#[test]\nfn beside() { assert!(lico_tiny::both(true, true) && !lico_tiny::both(true, false)); }\n");
    let (runs, cage) = (Mutex::new(Vec::new()), caged(&root, MEMORY));
    let (got, _) = measured(&at, false, PATIENCE, &|run| {
        let source = text(run.tree, LIB);
        let line = |no: usize| source.lines().nth(no).unwrap().trim().to_string();
        runs.lock().unwrap().push((line(1), line(5), run.only.contains(&"--lib")));
        cargo_test(&cage, run)
    }).unwrap();
    assert_eq!(got, Got { built: 2, noticed: 2, ..Got::default() }, "`>` is held inside the library, `&&` only by the test beside it");
    let runs = runs.into_inner().unwrap();
    let of = |which: &dyn Fn(bool, bool) -> bool| runs.iter().filter(|(larger, both, _)| which(larger == "a > b", both == "a && b")).map(|(_, _, lib)| *lib).collect::<Vec<_>>();
    assert_eq!(of(&|larger, both| larger && both), [false], "unchanged, the tests are run whole once, the library's not first: {runs:?}");
    assert_eq!(of(&|larger, _| !larger), [true], "a change the library notices is built and run once: {runs:?}");
    assert_eq!(of(&|_, both| !both), [true, false], "one it does not notice is given to the rest, which notices it: {runs:?}");
}

#[test]
fn a_change_inside_one_function_runs_the_changes_of_that_function_and_a_test_that_was_added_runs_none() {
    let at = scratch("solid_reuse");
    let root = at.join("tree");
    let holds = "#[cfg(test)]\nmod tests {\n    use super::*;\n    #[test]\n    fn holds() { assert!(larger(2, 1) && !larger(1, 1)); assert!(both(true, true) && !both(true, false)); }\n}\n";
    let another = BOTH.replace("    a && b\n", "    let all = a && b;\n    all\n");
    a_crate(&root, &format!("{LARGER}{BOTH}{holds}"));
    let (cage, runs) = (caged(&root, MEMORY), Mutex::new(0));
    let again = |reuse: bool| {
        *runs.lock().unwrap() = 0;
        measured(&at, reuse, PATIENCE, &|run| { *runs.lock().unwrap() += 1; cargo_test(&cage, run) }).map(|(got, times)| {
            assert_eq!(times.kept, got.kept);
            (got, times.each.iter().map(|one| (one.line, one.kind, one.end)).collect::<Vec<_>>(), *runs.lock().unwrap())
        })
    };
    let two = Got { built: 2, noticed: 2, ..Got::default() };
    let (got, each, _) = again(true).unwrap();
    assert_eq!((&got, each.len()), (&two, 2), "nothing was measured before: both run");

    write(&root, LIB, &format!("{LARGER}{another}{holds}"));
    let (got, each, ran) = again(true).unwrap();
    assert_eq!(got, Got { kept: 1, ..two.clone() }, "`both` changed, `larger` is as it was measured");
    assert_eq!((each, ran), (vec![(6, "and", End::Noticed)], 2), "the tests as they are once, and the one change of the function that changed");
    let results: Results = [(LIB.to_string(), got)].into();
    assert_eq!(report(&results), [format!("SOLID                2 of    2 changes noticed (1 as the last measure found them)  {LIB}"), "1 of 1 file(s) solid; 2 of 2 changes noticed; 1 run now, 1 taken as the last measure found them".to_string()]);
    assert_eq!(record(&results, &root).unwrap(), [LIB]);
    assert_eq!(records(&root)[LIB].changes, 2, "the record counts every change, run now or before");

    let added = holds.replacen("    #[test]\n", "    #[test]\n    fn added() { assert!(!larger(1, 2)); }\n    #[test]\n", 1);
    write(&root, LIB, &format!("{LARGER}{another}{added}"));
    let (got, each, ran) = again(true).unwrap();
    assert_eq!((got, each, ran), (Got { kept: 2, ..two.clone() }, vec![], 1), "a test was added and none taken away: no change runs, and the tests as they are run once, for they must pass");
    let (got, each, _) = again(false).unwrap();
    assert_eq!((got, each.len()), (two, 2), "asked for whole, every change runs");

    write(&root, LIB, &format!("{LARGER}{another}{}", added.replace("assert!(!larger(1, 2))", "assert!(larger(1, 2))")));
    assert!(again(true).unwrap_err().contains("do not pass as the tree is"));

    write(&root, LIB, &format!("{LARGER}{another}{}", holds.replace(" && !both(true, false)", "")));
    let (got, each, _) = again(true).unwrap();
    assert_eq!((got.kept, each.len(), missed(&got)), (0, 2, vec![(6, "and")]), "a line of the tests was changed: nothing is taken from the last measure, and the change the line held goes unnoticed");
    let (got, each, _) = again(true).unwrap();
    assert!(got.kept == 1 && each == [(6, "and", End::Survived)] && !got.holds(), "a change that went unnoticed is run every time: {got:?} {each:?}");
}

#[test]
fn the_work_lies_under_the_build_root_or_the_target_folder_or_the_private_folder_of_the_tree() {
    let at = |named: &[(&str, &str)]| work_folder(Path::new("/r"), |name| named.iter().find(|(n, _)| *n == name).map(|(_, folder)| folder.to_string())).display().to_string();
    assert_eq!(at(&[]), "/r/private/build/solid");
    assert_eq!(at(&[("CARGO_TARGET_DIR", "/t")]), "/t/solid");
    assert_eq!(at(&[("CARGO_TARGET_DIR", "/t"), ("LICO_BUILD_ROOT", "/b")]), "/b/solid");
    assert_eq!(at(&[("CARGO_TARGET_DIR", ""), ("LICO_BUILD_ROOT", "")]), "/r/private/build/solid");
}

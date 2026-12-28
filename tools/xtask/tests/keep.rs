//! A job and everything it starts: named when it outlives the job, ended, and counted. The jobs are small shell scripts.

use lico_xtask::keep::{self, Ended};
use lico_xtask::stage::{judge, Budget};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const XTASK: &str = env!("CARGO_BIN_EXE_xtask");

/// A folder of the test for the job's own (`job`), its log and what the script writes down (`$OUT`).
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Place {
        let at = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("keep_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        std::fs::create_dir_all(at.join("job")).unwrap();
        Place(at)
    }

    fn script(&self, text: &str) -> Command {
        let mut sh = Command::new("sh");
        sh.args(["-c", text]).env("OUT", &self.0);
        sh
    }

    fn run(&self, text: &str, limit: Duration) -> Ended {
        keep::run(Path::new(XTASK), &self.script(text), limit, &self.0.join("job"), &self.0.join("log")).unwrap()
    }

    /// A process whose number the script wrote.
    fn pid(&self, name: &str) -> u32 {
        until("the script wrote a number", || std::fs::read_to_string(self.0.join(name)).ok().and_then(|text| text.strip_suffix('\n')?.parse().ok()))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[track_caller]
fn until<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(Instant::now() < end, "in 20 s it never came to be that {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn runs(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| !stat.rsplit(") ").next().unwrap_or_default().starts_with(['Z', 'X']))
}

/// One that is in a session of its own, with a parent that is gone: as a host of Lico that a window started.
const DETACHED: &str = "setsid sh -c 'echo $$ > $OUT/pid.new; mv $OUT/pid.new $OUT/pid; exec sleep 600' >/dev/null 2>&1 & while [ ! -f $OUT/pid ]; do sleep 0.01; done; ";

#[test]
fn a_job_says_its_end_its_words_and_that_nothing_is_left() {
    let place = Place::new("pass");
    let ended = place.run("echo said; echo wrong >&2; echo $TMPDIR; exit 7", Duration::from_secs(20));
    assert_eq!((ended.code, ended.stopped, ended.passed()), (Some(7), false, false), "{ended:?}");
    assert!(ended.left.is_empty(), "{ended:?}");
    assert_eq!(std::fs::read_to_string(place.0.join("log")).unwrap(), format!("said\nwrong\n{}\n", place.0.join("job").display()));
    assert!(std::fs::read_dir(place.0.join("job")).unwrap().next().is_none(), "the keeper leaves nothing of its own");
    assert!(place.run("exit 0", Duration::from_secs(20)).passed());
    let short = place.run("sleep 0.3 &", Duration::from_secs(20));
    assert!(short.left.is_empty(), "one that is about to end is waited for: {short:?}");
}

#[test]
fn a_process_that_went_into_a_session_of_its_own_is_named_and_ended() {
    let place = Place::new("detached");
    let ended = place.run(&format!("{DETACHED} exit 0"), Duration::from_secs(20));
    let pid = place.pid("pid");
    assert_eq!(ended.code, Some(0));
    assert_eq!(ended.left, [format!("the process {pid}: sleep 600")]);
    assert!(!runs(pid), "it still runs");
}

#[test]
fn a_job_over_its_time_is_stopped_with_all_it_started() {
    let place = Place::new("limit");
    let ended = place.run(&format!("{DETACHED} echo begun; exec sleep 601"), Duration::from_secs(5));
    assert!(ended.stopped && !ended.passed(), "{ended:?}");
    assert!((5.0..20.0).contains(&ended.wall_s), "{ended:?}");
    assert!(!runs(place.pid("pid")));
    assert_eq!(std::fs::read_to_string(place.0.join("log")).unwrap(), "begun\n");
}

#[test]
fn all_of_a_job_ends_when_whoever_asked_for_it_is_killed() {
    let place = Place::new("caller");
    // the caller is a shell that holds the keeper's input, as `keep::run` does; a kill gives it no moment to clean up
    let folder = place.0.join("job");
    let line = format!("sleep 602 | {XTASK} keep 600000 {} -- sh -c \"$JOB\"", folder.display());
    let mut caller = Command::new("sh").args(["-c", &line]).env("OUT", &place.0).env("JOB", format!("{DETACHED} echo $$ > $OUT/job.new; mv $OUT/job.new $OUT/own; exec sleep 603")).stdin(Stdio::null()).spawn().unwrap();
    let (detached, own) = (place.pid("pid"), place.pid("own"));
    assert!(runs(detached) && runs(own));
    let holder = children(caller.id()).into_iter().find(|pid| std::fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|line| line.starts_with(b"sleep"))).expect("the one that holds the input");
    assert!(Command::new("kill").args(["-KILL", &holder.to_string()]).status().unwrap().success());
    until("all of the job ended", || (!runs(detached) && !runs(own)).then_some(()));
    until("the folder of the job was removed", || (!folder.exists()).then_some(()));
    caller.wait().unwrap();
}

fn children(of: u32) -> Vec<u32> {
    let all = std::fs::read_dir("/proc").unwrap().flatten().filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok());
    all.filter(|pid| std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| stat.rsplit(") ").next().and_then(|rest| rest.split(' ').nth(1)) == Some(&of.to_string()))).collect()
}

/// Holds `mib` of memory: `tail` must keep one line of that length whole until its input ends, and that is after the file `$OUT/enough` came.
fn holds(mib: u32) -> String {
    format!("{{ head -c {mib}M /dev/zero; while [ ! -f $OUT/enough ]; do sleep 0.02; done; }} | tail -n 1 >/dev/null")
}

#[test]
fn the_memory_of_everything_the_job_started_is_counted_together_and_named() {
    let place = Place::new("memory");
    let small = place.run("sleep 0.3", Duration::from_secs(20));
    assert!((0.1..50.0).contains(&small.peak_mib), "{small:?}");
    let own = holds(80);
    // both hold it until a third sees 160 MiB in the hands of `tail`s that were started here, and for some looks of the keeper more
    let both = "kib=0; while [ $kib -lt 163840 ]; do sleep 0.02; kib=$(for p in $(pgrep -x tail); do grep -qz \"^OUT=$OUT$\" /proc/$p/environ 2>/dev/null && grep VmRSS /proc/$p/status; done | awk '{all += $2} END {print all + 0}'); done; sleep 0.3; : > $OUT/enough";
    let ended = place.run(&format!("setsid sh -c '{own}' & ({both}) & {own}; wait"), Duration::from_secs(60));
    assert!((160.0..400.0).contains(&ended.peak_mib), "two of 80 MiB, one of them in a session of its own: {ended:?}");
    assert_eq!(ended.held[0].0, "tail", "{ended:?}");
    assert!(ended.held[0].1 >= 160.0, "{ended:?}");
}

#[test]
fn the_files_of_a_display_that_was_killed_are_named_and_removed_and_no_others() {
    let place = Place::new("display");
    let xvfb = |end: &str| format!("exec 3>$OUT/number; Xvfb -displayfd 3 -screen 0 64x64x24 -nolisten tcp 2>/dev/null & x=$!; while [ ! -s $OUT/number ]; do sleep 0.01; done; sleep 0.5; {end}");
    let socket = || format!("/tmp/.X11-unix/X{}", std::fs::read_to_string(place.0.join("number")).unwrap().trim());
    let killed = place.run(&xvfb("kill -KILL $x"), Duration::from_secs(30));
    assert_eq!(killed.left, [format!("the file of a display that was killed: {}", socket())]);
    let asked = place.run(&xvfb("kill -TERM $x; wait"), Duration::from_secs(30));
    assert!(asked.left.is_empty(), "one that was asked to end took its file with it: {asked:?}");
    // a server that ended as it should, and while the job still runs another one takes its name: the disk may give its socket the same number, and it is not touched
    let number = 20_000 + std::process::id() % 10_000;
    let again = format!("Xvfb :{number} -screen 0 64x64x24 -nolisten tcp 2>/dev/null & x=$!; while [ ! -S /tmp/.X11-unix/X{number} ]; do sleep 0.01; done; sleep 0.5; kill -TERM $x; wait; : > $OUT/ended; while [ ! -f $OUT/taken ]; do sleep 0.01; done");
    let (ended, mut foreign) = std::thread::scope(|threads| {
        let job = threads.spawn(|| place.run(&again, Duration::from_secs(30)));
        until("the first one ended", || place.0.join("ended").exists().then_some(()));
        let foreign = Command::new("Xvfb").args([&format!(":{number}"), "-screen", "0", "64x64x24", "-nolisten", "tcp"]).stderr(Stdio::null()).spawn().unwrap();
        until("the other one took the name", || Path::new(&format!("/tmp/.X11-unix/X{number}")).exists().then_some(()));
        std::fs::write(place.0.join("taken"), "").unwrap();
        (job.join().unwrap(), foreign)
    });
    let there = Path::new(&format!("/tmp/.X11-unix/X{number}")).exists();
    assert!(Command::new("kill").arg(foreign.id().to_string()).status().unwrap().success());
    foreign.wait().unwrap();
    assert!(there && ended.left.is_empty(), "{ended:?}");
    // the number of a dead one is taken by another server, whose files are not touched
    let mut other = Command::new("sh").args(["-c", "exec Xvfb -displayfd 1 -screen 0 64x64x24 -nolisten tcp 2>/dev/null"]).stdout(Stdio::piped()).spawn().unwrap();
    let mut number = String::new();
    std::io::BufRead::read_line(&mut std::io::BufReader::new(other.stdout.take().unwrap()), &mut number).unwrap();
    let theirs = PathBuf::from(format!("/tmp/.X11-unix/X{}", number.trim()));
    assert!(place.run(&xvfb("kill -TERM $x; wait"), Duration::from_secs(30)).left.is_empty());
    assert!(theirs.exists(), "the display of another job is still there");
    assert!(Command::new("kill").arg(other.id().to_string()).status().unwrap().success());
    other.wait().unwrap();
}

const BUDGET: &str = "default_s = 2\ncold_run_s = 10\npeak_rss_mib = 100\nbuild_peak_rss_mib = 100\njob_s = 9\nbuild_jobs = 1\n";

#[test]
fn a_run_is_held_to_its_budget_and_every_broken_bound_is_named() {
    let budget = Budget::parse(&format!("{BUDGET}[[allow]]\ntest = \"slow::\"\nseconds = 5\nreason = \"it waits for a clock\"\n")).unwrap();
    let said = "running 4 tests\ntest a::quick ... ok <0.100s>\ntest a::long ... ok <2.500s>\ntest slow::one ... ok <4.000s>\ntest slow::two ... ok <5.500s>\n\ntest result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 6.00s\n";
    let ended = Ended { code: Some(0), wall_s: 6.0, peak_mib: 50.0, held: vec![("lico".into(), 40.0)], ..Ended::default() };
    let ran = judge(&ended, said, &budget, 9);
    assert_eq!((ran.passed, ran.tests_failed, ran.times.len()), (4, 0, 4));
    assert_eq!(ran.failed, Vec::<String>::new());
    assert_eq!(ran.broken, ["a::long took 2.5 s, over its budget of 2 s", "slow::two took 5.5 s, over its budget of 5 s"]);
    let heavy = judge(&Ended { peak_mib: 101.0, left: vec!["the process 7: lico".into()], ..ended.clone() }, said, &budget, 9);
    assert_eq!(heavy.broken[2..], ["the tests held 101 MiB, over the bound of 100 MiB (lico 40)", "left behind: the process 7: lico"]);
    let cut = judge(&ended, "running 700 tests\ntest a::quick ... ok <0.100s>\n", &budget, 9);
    assert_eq!(cut.failed, ["it ended before its tests did: it began 700 and told of 0"], "one of them called `exit(0)`");
    let some = judge(&ended, "running 3 tests\n\ntest result: ok. 1 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 0.10s\n", &budget, 9);
    assert!(some.failed.is_empty() && some.ignored == 2 && some.line().contains("2 not run (ignored)"), "{some:?}");
    let red = judge(&Ended { code: Some(101), ..ended.clone() }, "test a::b ... FAILED <0.100s>\n\nfailures:\n\n---- a::b stdout ----\nwhy it failed\n\n\nfailures:\n    a::b\n\ntest result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s\n", &budget, 9);
    assert_eq!((red.passed, red.tests_failed), (0, 1));
    assert!(red.failed[0].contains("a::b") && red.failed[0].contains("exit Some(101)"), "{:?}", red.failed);
    let hung = judge(&Ended { stopped: true, code: None, ..ended }, "", &budget, 9);
    assert_eq!(hung.failed, ["it did not end within 9 s and was stopped with all it had started"]);
}

#[test]
fn a_budget_without_a_bound_or_an_exception_without_a_reason_is_refused() {
    assert!(Budget::parse(BUDGET).is_ok());
    for name in ["default_s", "cold_run_s", "peak_rss_mib", "build_peak_rss_mib", "job_s", "build_jobs"] {
        let without: String = BUDGET.lines().filter(|line| !line.starts_with(&format!("{name} "))).map(|line| format!("{line}\n")).collect();
        assert!(Budget::parse(&without).unwrap_err().contains(name));
        assert!(Budget::parse(&format!("{without}{name} = 0\n")).is_err(), "a bound of nothing");
    }
    let excepted = |reason: &str| Budget::parse(&format!("{BUDGET}[[allow]]\ntest = \"a::\"\nseconds = 5\n{reason}"));
    assert!(excepted("reason = \"a clock\"\n").is_ok());
    assert!(excepted("").is_err() && excepted("reason = \" \"\n").is_err());
    let own = Budget::read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    assert!(own.is_ok(), "{own:?}");
}

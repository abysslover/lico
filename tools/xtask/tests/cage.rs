//! The cage of the measure of solid files (`src/cage.rs`): a program built from a source that was changed on purpose writes only where it was told to, signals only what
//! was started inside, and ends with its time. Each test runs a small program in a real cage and looks at the machine after. The program is this file itself, called for
//! one of the `deeds`.
#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

mod solid_tree;

use lico_xtask::cage::{BROKEN, NO_END};
use solid_tree::scratch;
use std::fs;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

const DEED: &str = "LICO_DEED_IN_THE_CAGE";
const TERM: i32 = 15;
const KILL: i32 = 9;

extern "C" {
    fn syscall(number: i64, ...) -> i64;
    fn kill(pid: i32, signal: i32) -> i32;
    fn signal(signal: i32, handler: extern "C" fn(i32)) -> usize;
    fn getpgid(pid: i32) -> i32;
    fn getsid(pid: i32) -> i32;
    fn getppid() -> i32;
}

fn cage(args: &[&str]) -> Command {
    let mut run = Command::new(env!("CARGO_BIN_EXE_xtask"));
    run.arg("cage").args(args);
    run
}

fn said(done: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr))
}

/// (how the cage ended, what was printed) of a deed in a cage that may write under `at/in`.
fn caged(deed: &str, at: &Path, limit: &str, write: bool) -> (i32, String) {
    fs::create_dir_all(at.join("in")).unwrap();
    let inside = at.join("in");
    let mut args = if write { vec!["--write", inside.to_str().unwrap()] } else { vec![] };
    let me = std::env::current_exe().unwrap();
    args.extend(["--limit", limit, "--", me.to_str().unwrap(), "--exact", "deeds", "--nocapture"]);
    let done = cage(&args).env(DEED, deed).current_dir(at).output().unwrap();
    (done.status.code().unwrap(), said(&done))
}

/// A process outside every cage, in a group of its own.
fn a_sleeper() -> Child {
    Command::new("sleep").arg("60").process_group(0).spawn().unwrap()
}

fn alive(pid: i32) -> bool {
    let text = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    text.rsplit_once(')').is_some_and(|(_, rest)| !matches!(rest.split_whitespace().next(), Some("Z" | "X")))
}

fn number_after(word: &str, said: &str) -> i32 {
    said.split_whitespace().skip_while(|w| *w != word).nth(1).unwrap_or_else(|| panic!("no {word} in {said}")).parse().unwrap()
}

fn checked(got: i64) -> std::io::Result<()> {
    if got < 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) }
}

fn try_all(ways: Vec<(&str, Box<dyn Fn() -> std::io::Result<()> + '_>)>) {
    for (what, call) in ways {
        match call() {
            Ok(()) => println!("DONE: {what}"),
            Err(e) => println!("refused: {what} {e}"),
        }
    }
}

/// What a test does inside a cage; nothing when it runs as a test of its own.
#[test]
fn deeds() {
    let Ok(deed) = std::env::var(DEED) else { return };
    println!();
    match deed.split_once(' ').map_or((deed.as_str(), ""), |(name, more)| (name, more)) {
        ("write", _) => write_everywhere(),
        ("one", _) => fs::write("in/x", "").unwrap_or_else(|e| { println!("{e}"); std::process::exit(1) }),
        ("signal", pid) => signal_everyone(pid.parse().unwrap()),
        ("end", code) => std::process::exit(code.parse().unwrap()),
        ("die", _) => unsafe { assert_eq!(kill(std::process::id() as i32, KILL), 0) },
        ("leave", _) => {
            println!("left {}", a_deep_one());
            std::process::exit(0);
        }
        ("spin", _) => {
            println!("deep {} top {}", a_deep_one(), std::process::id());
            loop {
                std::hint::spin_loop();
            }
        }
        (other, _) => panic!("no such deed: {other}"),
    }
}

/// A process that makes a session of its own and outlives the one who started it.
fn a_deep_one() -> i32 {
    let out = Command::new("setsid").args(["sh", "-c", "echo $$; exec sleep 60 >/dev/null 2>&1"]).stdout(Stdio::piped()).spawn().unwrap().stdout.unwrap();
    let mut line = String::new();
    std::io::BufRead::read_line(&mut std::io::BufReader::new(out), &mut line).unwrap();
    line.trim().parse().unwrap()
}

fn write_everywhere() {
    fs::write("in/made.txt", "made").unwrap();
    fs::create_dir("in/sub").unwrap();
    fs::rename("in/made.txt", "in/sub/moved.txt").unwrap();
    println!("read: {}", fs::read_to_string("out/kept.txt").unwrap());
    try_all(vec![
        ("write", Box::new(|| fs::write("out/new.txt", ""))),
        ("append", Box::new(|| fs::OpenOptions::new().append(true).open("out/kept.txt").map(drop))),
        ("remove", Box::new(|| fs::remove_file("out/kept.txt"))),
        ("folder", Box::new(|| fs::create_dir("out/sub"))),
        ("tree", Box::new(|| fs::remove_dir_all("out"))),
        ("move in", Box::new(|| fs::rename("out/kept.txt", "in/taken.txt"))),
        ("move out", Box::new(|| fs::rename("in/sub/moved.txt", "out/moved.txt"))),
        ("beside", Box::new(|| fs::write("beside.txt", ""))),
    ]);
    fs::write("/dev/null", "x").unwrap();
}

extern "C" fn heard(_: i32) {
    println!("my own group heard me");
}

fn signal_everyone(there: i32) {
    let me = std::process::id() as i32;
    let pidfd = |pid: i32| unsafe { syscall(434, pid, 0) };
    let mut value = [0i32; 32];
    (value[0], value[2]) = (TERM, -1);
    let value = value.as_ptr();
    let limit = [1u64, 1u64];
    let run = |program: &str, args: &[&str]| Command::new(program).args(args).status().and_then(|end| if end.success() { Ok(()) } else { Err(std::io::Error::other("refused")) });
    let pid = there.to_string();
    try_all(vec![
        ("kill", Box::new(|| checked(unsafe { kill(there, TERM) } as i64))),
        ("group", Box::new(|| checked(unsafe { kill(-there, TERM) } as i64))),
        ("pidfd", Box::new(|| checked(unsafe { syscall(424, pidfd(there), TERM, 0usize, 0) }))),
        ("keeper", Box::new(|| checked(unsafe { kill(getppid(), TERM) } as i64))),
        ("limit", Box::new(|| checked(unsafe { syscall(302, there, 0, limit.as_ptr(), 0usize) }))),
        ("by a program", Box::new(|| run("kill", &["-TERM", &pid]))),
        ("by a shell", Box::new(|| run("sh", &["-c", &format!("kill -9 {pid}")]))),
        ("thread of a process", Box::new(|| checked(unsafe { syscall(234, there, there, TERM) }))),
        ("thread", Box::new(|| checked(unsafe { syscall(200, there, TERM) }))),
        ("with a value", Box::new(|| checked(unsafe { syscall(129, there, TERM, value) }))),
        ("thread with a value", Box::new(|| checked(unsafe { syscall(297, there, there, TERM, value) }))),
    ]);
    checked(unsafe { kill(there, 0) } as i64).unwrap();
    checked(unsafe { kill(-1, 0) } as i64).unwrap();
    println!("asked whether it is there");
    let mut mine = a_sleeper();
    checked(unsafe { kill(-(mine.id() as i32), TERM) } as i64).unwrap();
    println!("own group ended with {:?}", mine.wait().unwrap().signal());
    let mut mine = Command::new("sleep").arg("60").spawn().unwrap();
    checked(unsafe { syscall(424, pidfd(mine.id() as i32), KILL, 0usize, 0) }).unwrap();
    println!("own child ended with {:?}", mine.wait().unwrap().signal());
    let few = [64u64, 64u64];
    checked(unsafe { syscall(302, 0, 7, few.as_ptr(), 0usize) }).unwrap();
    unsafe { signal(TERM, heard) };
    assert!(unsafe { getpgid(0) == me && getsid(0) == me }, "the program is not the head of a group of its own: a signal to its group would leave the cage");
    checked(unsafe { kill(0, TERM) } as i64).unwrap();
}

#[test]
fn a_program_in_the_cage_writes_under_the_folders_it_was_given_and_nowhere_else() {
    let at = scratch("cage_write");
    fs::create_dir(at.join("out")).unwrap();
    fs::write(at.join("out/kept.txt"), "kept").unwrap();
    let (code, said) = caged("write", &at, "20", true);
    assert!(code == 0 && said.contains("read: kept") && !said.contains("DONE") && said.matches("refused:").count() == 8, "{code} {said}");
    assert_eq!((fs::read_to_string(at.join("in/sub/moved.txt")).unwrap(), fs::read_to_string(at.join("out/kept.txt")).unwrap()), ("made".into(), "kept".into()));
    let names = |folder: &Path| { let mut names: Vec<_> = fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect(); names.sort(); names };
    assert_eq!((names(&at.join("out")), names(&at)), (vec!["kept.txt".to_string()], vec!["in".to_string(), "out".to_string()]));

    let (code, said) = caged("one", &at, "20", false);
    assert!(code == 1 && said.contains("Permission denied"), "with no folder given, nothing is written: {code} {said}");
    assert_eq!(caged("one", &at, "20", true).0, 0, "and with it, the same is");
}

/// No program of this file sends a signal to all (`-1`), not even to see it refused: were the cage broken, the test would end every process of the person. That call is
/// held by the test of the one who answers (tests/cage_answers.rs), which sends nothing.
#[test]
fn a_signal_from_the_cage_reaches_only_what_was_started_inside() {
    let mut outside = a_sleeper();
    let (code, said) = caged(&format!("signal {}", outside.id()), &scratch("cage_signal"), "20", true);
    let lives = outside.try_wait().unwrap().is_none() && alive(outside.id() as i32);
    outside.kill().unwrap();
    outside.wait().unwrap();
    assert!(code == 0 && !said.contains("DONE") && said.matches("refused:").count() == 11, "{code} {said}");
    for words in ["asked whether it is there", "own group ended with Some(15)", "own child ended with Some(9)", "my own group heard me"] {
        assert!(said.contains(words), "{words}: {said}");
    }
    assert!(lives, "the process outside the cage lives");
}

#[test]
fn the_cage_ends_as_its_program_ended_and_takes_with_it_what_the_program_left_behind() {
    let at = scratch("cage_end");
    assert_eq!(caged("end 7", &at, "20", true).0, 7);
    assert_eq!(caged("die", &at, "20", true).0, 128 + 9);
    let (code, said) = caged("leave", &at, "20", true);
    assert!(code == 0 && !alive(number_after("left", &said)), "a process that made a session of its own and outlived the program is ended with the cage: {code} {said}");

    let began = Instant::now();
    let (code, said) = caged("spin", &at, "1.5", true);
    let took = began.elapsed().as_secs_f64();
    assert!(code == NO_END && 1.4 < took && took < 15.0, "{code} {took}");
    assert_eq!((NO_END, BROKEN), (124, 97), "the numbers are what the callers of the cage read");
    assert!(!alive(number_after("deep", &said)) && !alive(number_after("top", &said)), "after the limit nothing started inside lives");
}

/// A measure that is stopped by hand leaves no program behind that nobody waits for.
#[test]
fn the_cage_ends_when_the_one_who_started_it_is_gone() {
    let me = std::env::current_exe().unwrap();
    let mut begun = Command::new("sh");
    begun.arg("-c").arg("\"$@\" & read -r _").arg("sh").arg(env!("CARGO_BIN_EXE_xtask")).args(["cage", "--limit", "60", "--"]).arg(me).args(["--exact", "deeds", "--nocapture"]).env(DEED, "spin");
    let mut starter = begun.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut out = std::io::BufReader::new(starter.stdout.take().unwrap());
    let mut said = String::new();
    while !said.contains("top") {
        assert!(std::io::BufRead::read_line(&mut out, &mut said).unwrap() > 0, "{said}");
    }
    assert!(alive(number_after("top", &said)) && alive(number_after("deep", &said)));
    starter.kill().unwrap();
    starter.wait().unwrap();
    let until = Instant::now() + Duration::from_secs(20);
    while alive(number_after("top", &said)) || alive(number_after("deep", &said)) {
        assert!(Instant::now() < until, "what was started inside lives on: {said}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_cage_that_cannot_be_made_says_so_and_runs_nothing() {
    let at = scratch("cage_broken");
    let name = |name: &str| at.join(name).to_str().unwrap().to_string();
    let done = cage(&["--write", &name("not_there"), "--", "echo", "RAN"]).output().unwrap();
    assert!(done.status.code() == Some(BROKEN) && done.stdout.is_empty() && done.stderr.starts_with(b"cage: "), "{done:?}");
    let done = cage(&["--", &name("no_such_program")]).output().unwrap();
    assert!(done.status.code() == Some(BROKEN) && done.stderr.starts_with(b"cage: "), "{done:?}");
    for wrong in [&["--limit", "1"][..], &["--limit", "long", "--", "echo", "RAN"], &["--"], &["echo", "RAN"]] {
        let done = cage(wrong).output().unwrap();
        assert!(done.status.code() == Some(2) && done.stdout.is_empty(), "{wrong:?} {done:?}");
    }
}

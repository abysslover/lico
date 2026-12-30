//! The one who answers the questions of a cage (`src/cage.rs`) reads the call as the kernel gives it. Uses a dedicated keeper subprocess so it can run in parallel with other tests.

use lico_xtask::cage::{all_inside, allowed, inside, KILL, PIDFD_SEND_SIGNAL, PRLIMIT64, RT_SIGQUEUEINFO, RT_TGSIGQUEUEINFO, TGKILL, TKILL};
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};

extern "C" {
    fn getpgid(pid: i32) -> i32;
    fn getppid() -> i32;
    fn kill(pid: i32, signal: i32) -> i32;
}

struct Keeper {
    proc: Child,
    child: i32,
}

impl Drop for Keeper {
    fn drop(&mut self) {
        unsafe {
            kill(self.child, 9);
        }
        let _ = self.proc.kill();
        let _ = self.proc.wait();
    }
}

#[test]
fn the_one_who_answers_reads_the_call_as_the_kernel_gives_it() {
    // Dedicated keeper subprocess whose sole descendant is `child`, isolated from sibling test threads.
    let mut proc = Command::new("sh")
        .args(["-c", "sleep 60 >/dev/null 2>&1 & echo $!; wait"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(proc.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let child: i32 = line.trim().parse().unwrap();
    let keeper = proc.id() as i32;
    let _held = Keeper { proc, child };
    let term = 15;
    assert!(inside(child, keeper) && !inside(keeper, keeper) && !inside(1, keeper) && !inside(std::process::id() as i32, keeper) && !inside(unsafe { getppid() }, keeper));
    assert!(!inside(0, keeper) && !inside(-1, keeper) && !inside(4_194_999, keeper), "what is not there is not inside");

    let deep = Command::new("sh").args(["-c", "sleep 60 >/dev/null 2>&1 & echo $!"]).output().unwrap();
    let grandchild: i32 = String::from_utf8(deep.stdout).unwrap().trim().parse().unwrap(); // its parent, the shell, is gone: it is not this keeper's any more
    let found = all_inside(keeper);
    let grandchild_is_inside = inside(grandchild, keeper);
    assert!(Command::new("kill").args(["-9", &grandchild.to_string()]).status().unwrap().success());
    assert!(!grandchild_is_inside);
    assert_eq!(found, [child], "only this keeper's own child: the keeper ends what is inside, so one process too many here is one process of the person ended");

    let ask = |number: i64, args: [i64; 3]| allowed(number, child, &[args[0] as u64, args[1] as u64, args[2] as u64, 0, 0, 0], keeper);
    let (its, mine) = (child as i64, keeper as i64);
    assert!(ask(KILL, [its, term, 0]));
    assert!(!ask(KILL, [mine, term, 0]), "the keeper itself is not inside");
    assert!(!ask(KILL, [-1, term, 0]) && ask(KILL, [-1, 0, 0]));
    assert!(!ask(KILL, [0xFFFF_FFFF, term, 0]), "the process is the low half of the argument");
    assert!(!ask(KILL, [-(unsafe { getpgid(0) } as i64), term, 0]), "a group that holds a process from outside (the test runner's own)");
    assert!(!ask(KILL, [-4_194_999, term, 0]), "a group that is not there");
    assert!(ask(TGKILL, [its, its, term]) && !ask(TGKILL, [1, 1, term]));
    assert!(ask(TGKILL, [1, 1, 0]) && !ask(TKILL, [1, term, 0]));
    assert!(!ask(TKILL, [0, term, 0]) && ask(KILL, [0, term, 0]));
    assert!(ask(PRLIMIT64, [0, 7, 0]) && !ask(PRLIMIT64, [1, 7, 0]) && !ask(PRLIMIT64, [1, 0, 0]), "a limit is no signal, also the one numbered 0");
    assert!(ask(RT_SIGQUEUEINFO, [its, term, 0]) && !ask(RT_SIGQUEUEINFO, [1, term, 0]) && !ask(RT_TGSIGQUEUEINFO, [1, 1, term]));
    assert!(!ask(PIDFD_SEND_SIGNAL, [999, term, 0]), "a descriptor that names no process");
}

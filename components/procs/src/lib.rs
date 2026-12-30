//! The processes a host starts for its sessions: the one thread that spawns every provider (so the parent-death signal follows a long-lived thread), the list of provider
//! processes kept outside every session lock, and the stop that reaches each group. Std only; moved out of `core` unchanged (M16-P07: `core` is held at its size) and out of the
//! host into this component without a change of behaviour (M28-P06a): only the visibility of five names changed.

use lico_os::unix::process::CommandExt;
use std::process::{Child, Command};
use std::sync::{mpsc, Mutex};
use std::thread;

mod hand;
pub use hand::{adopt, carried, carry, children, pipes, reap, rest, Gate, Input, Output, Pass, Pipes, DOORS, LAST, LINE_WAIT, PIPES};

enum Job {
    Spawn(Command, mpsc::Sender<std::io::Result<Child>>),
    Become(Command, Vec<i32>, mpsc::Sender<std::io::Error>),
}
static SPAWNER: std::sync::OnceLock<Mutex<mpsc::Sender<Job>>> = std::sync::OnceLock::new();

fn serve(jobs: mpsc::Receiver<Job>) {
    for job in jobs {
        match job {
            Job::Spawn(mut command, reply) => drop(reply.send(command.spawn())),
            Job::Become(command, keep, reply) => drop(reply.send(hand::become_another(command, &keep))),
        }
    }
}

/// Agents are all spawned from one long-lived thread: the parent-death signal follows the
/// thread that created the child, so an agent created from a request thread would be killed
/// when that thread (a closed connection) ends.
pub fn init_spawner() {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || serve(rx));
    let _ = SPAWNER.set(Mutex::new(tx));
}

/// Makes the calling thread, which must be the main thread of the process, the one that spawns, and runs `body` on a thread of its own (M31-P12): the children of a main thread go on when it
/// becomes another program (`renew`). Never returns: when `body` does, the process goes on with the threads it started.
pub fn run_as_spawner(body: impl FnOnce() + Send + 'static) -> ! {
    let (tx, rx) = mpsc::channel();
    let _ = SPAWNER.set(Mutex::new(tx));
    let started = thread::Builder::new().name("lico-host".into()).stack_size(8 * 1024 * 1024).spawn(move || {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)).is_err() {
            std::process::exit(101); // as a panic of the main thread ends a process
        }
    });
    started.expect("the first thread of the host");
    serve(rx);
    rest()
}

/// Becomes `command` in place: the same pid, the same children, and the descriptors `keep` open in it. Returns only when it could not, with the reason; the process is then as it was.
pub fn renew(command: Command, keep: Vec<i32>) -> std::io::Error {
    let (reply, wait) = mpsc::channel();
    match send(Job::Become(command, keep, reply)) {
        Ok(()) => wait.recv().unwrap_or_else(|_| std::io::Error::other("spawner stopped")),
        Err(error) => error,
    }
}

fn send(job: Job) -> std::io::Result<()> {
    SPAWNER.get().expect("spawner").lock().unwrap().send(job).map_err(|_| std::io::Error::other("spawner stopped"))
}

pub fn spawn_provider_process(mut command: Command) -> std::io::Result<Child> {
    unsafe {
        command.pre_exec(|| {
            prctl(1, 9, 0, 0, 0); // PR_SET_PDEATHSIG, SIGKILL: no provider outlives its host
            setsid(); // its own process group, so a stop reaches the helpers it starts too
            Ok(())
        });
    }
    let child = spawn_agent(command)?;
    note_provider(child.id());
    Ok(child)
}

/// The provider processes of this host with the start time of each, kept OUTSIDE every session lock: the stop reaches a provider even when its
/// session is stuck behind a lock that is held for long or poisoned.
static PROVIDERS: Mutex<Vec<(u32, String)>> = Mutex::new(Vec::new());

/// (start time, process group) of a process; the fields are counted after the last `)` because the name may hold spaces and brackets.
fn stat_start_group(pid: u32) -> Option<(String, u32)> {
    #[cfg(windows)]
    if true {
        return lico_os::sys::start_time(pid).map(|start| (start, pid));
    }
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let fields: Vec<&str> = stat.rsplit_once(") ")?.1.split(' ').collect();
    Some((fields.get(19)?.to_string(), fields.get(2)?.parse().ok()?))
}

pub fn note_provider(pid: u32) {
    let mut list = PROVIDERS.lock().unwrap_or_else(|e| e.into_inner());
    list.retain(|(p, start)| stat_start_group(*p).map_or(false, |(s, _)| s == *start)); // the ones that ended are forgotten
    if let Some((start, _)) = stat_start_group(pid) {
        list.push((pid, start));
    }
}

/// The start time of `pid` as `/proc` says it: the same for the whole life of a process, so a later signal can check that the pid was not reused (M23-P02: a terminal's shell).
pub fn start_time(pid: u32) -> Option<String> {
    stat_start_group(pid).map(|(start, _)| start)
}

/// Sends `signal` to the group of `pid` only while `pid` is still the process whose start time was `start` and still leads its group; false when it is not.
pub fn signal_group(pid: u32, start: &str, signal: i32) -> bool {
    if stat_start_group(pid).is_some_and(|(s, group)| s == start && group == pid) {
        unsafe { kill(-(pid as i32), signal) };
        true
    } else {
        false
    }
}

/// Kill the group of every provider that is still the process that was noted (a pid that was reused is not signalled) and still leads its group.
pub fn end_listed_groups() {
    let list = PROVIDERS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for (pid, start) in list {
        if stat_start_group(pid).map_or(false, |(s, group)| s == start && group == pid) {
            unsafe { kill(-(pid as i32), 9) };
        }
    }
}

/// Ends and reaps those of `children` that no `note_provider` named: what the build before had started for itself and nobody waits for any more (M31-P12).
pub fn end_unnamed(children: &[u32]) {
    let named: Vec<u32> = PROVIDERS.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|(pid, _)| *pid).collect();
    for pid in children.iter().copied().filter(|pid| *pid > 1 && !named.contains(pid)) {
        let leads = stat_start_group(pid).is_some_and(|(_, group)| group == pid);
        unsafe { kill(if leads { -(pid as i32) } else { pid as i32 }, 9) };
        thread::spawn(move || reap(pid));
    }
}

pub fn spawn_agent(command: Command) -> std::io::Result<Child> {
    let (reply, wait) = mpsc::channel();
    send(Job::Spawn(command, reply))?;
    let child = wait.recv().map_err(|_| std::io::Error::other("spawner stopped"))?;
    #[cfg(windows)]
    if let Ok(child) = &child {
        lico_os::sys::hold(child.id());
    }
    child
}

extern "C" {
    fn kill(pid: i32, signal: i32) -> i32;
    fn prctl(option: i32, arg2: u64, arg3: u64, arg4: u64, arg5: u64) -> i32;
    fn setsid() -> i32;
}

#[cfg(test)]
#[path = "../../../tests/components/procs/unit/tests.rs"]
mod tests;

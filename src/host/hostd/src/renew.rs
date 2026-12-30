//! The host becomes another build of itself and the programs of its sessions go on (M31-P12): `host.renew`. A window of a newer build asks for it in place of a stop. The process replaces its
//! program (`lico_procs::renew`), so the programs stay its children with their pipes, the terminals stay open, and what waits at the socket is served by the new build. Only what this host
//! started goes over, and only to a program that the owner's own window names by its place and its content.
//!
//! The order: the doors are shut and the requests under way end; the programs are read to the end of a line and what they were given is written; what each session, each program and each
//! adapter holds in memory is said in words; the process becomes the new build, which reads the words (`taken`, `take_over`). From the shut doors on there is no way back into the old work: when
//! no build can be started, the host ends as a stop does, and the window starts one. A program that cannot go over (it does not come to the end of its line, it lives in the host itself) is
//! ended and is brought back by the window, as every one was before.

use std::fs::File;
use std::io::Read;
use std::net::TcpListener;
use lico_os::fd::{AsRawFd, IntoRawFd, RawFd};
use lico_os::unix::fs::{FileExt, MetadataExt};
use lico_os::unix::net::UnixListener;
use lico_os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, TryLockError};
use std::thread;
use std::time::{Duration, Instant};

use lico_driver::{Given, Opaque, Ops};
use lico_procs::{adopt, DOORS, PIPES};
use serde_json::{json, Map, Value};

use crate::core::{self, Shared};
use crate::program;
use crate::session::{obj, Session, State};
use crate::wire::text;

/// What a new build waits for and settles: whether the program of a session is being changed now, and what becomes of a session whose change was not over when the build before ended (M36-P01).
pub(crate) type Changes = (fn() -> bool, fn(&Arc<Shared>, &Arc<Mutex<Session>>));
/// Set at the start of the host (`parts::register`): this module is below the socket and does not name it.
pub(crate) static CHANGED: OnceLock<Changes> = OnceLock::new();
/// What the sessions are is being written down for the next build: from here on none takes the place of another one (M36-P01). It is set before the list is read, and asked under the lock that changes the list.
pub(crate) static OVER: AtomicBool = AtomicBool::new(false);

/// The form of the words between two builds: a build that reads another one answers `ASK` with its number, and the programs are not handed to it.
const FORMAT: u64 = 1;
/// Asked of the program before anything is touched; a build that does not know the word answers with its usage and an error.
const ASK: &str = "--reads-hand-over";
/// The descriptor of the words, for the new build alone.
const GIVEN: &str = "--hand-over";

/// The reply goes out before the doors are shut.
const REPLY_DELAY: Duration = Duration::from_millis(300);
/// How long the requests under way are waited for; a session that is being made is waited for longer.
const REQUESTS: Duration = Duration::from_secs(2);
const CREATES: Duration = Duration::from_secs(10);
/// How long a program that is being changed for one with an empty context is waited for (M36-P01): as long as the start of one takes. After it the new build goes on with the change where it stands.
pub(crate) const CHANGES: Duration = Duration::from_secs(12);
/// The same, as this host uses it: `LICO_RENEW_CHANGES_MS` (from 200 ms to `CHANGES`, never longer) lets a test host reach the limit sooner; read once.
fn changes_limit() -> Duration {
    static D: OnceLock<Duration> = OnceLock::new();
    *D.get_or_init(|| lico_util::knob::shortened("LICO_RENEW_CHANGES_MS", Duration::from_millis(200), CHANGES))
}
/// How long the programs may take to come to the end of a line and to read what they were given.
const PROGRAMS: Duration = Duration::from_secs(5);
/// The process is another one, or has ended, after this long.
const DEADLINE: Duration = Duration::from_secs(30);

/// What of the start of this host the next build needs.
pub struct Standing {
    pub args: Vec<String>,
    pub lock: RawFd,
    pub socket: RawFd,
    pub http: Option<(RawFd, String)>,
}

static STANDING: OnceLock<Standing> = OnceLock::new();

/// The host stands: from now on it can be renewed.
pub fn serve(standing: Standing) {
    if STANDING.set(standing).is_ok() {
        lico_driver::register_ops(Arc::new(Renewal));
    }
}

/// Whether `args` only ask which form this build reads (it is answered here).
pub fn answered(args: &[String]) -> bool {
    let asked = args.iter().any(|a| a == ASK);
    if asked {
        println!("{FORMAT}");
    }
    asked
}

struct Renewal;

impl Ops for Renewal {
    fn names(&self) -> &'static [&'static str] {
        &["host.renew"]
    }

    fn valid(&self, _op: &str, request: &Map<String, Value>) -> bool {
        let of = |key: &str| request.get(key).and_then(Value::as_str);
        request.keys().all(|key| ["op", "v", "id", "build", "exe", "to"].contains(&key.as_str()))
            && request.get("v").is_none_or(|v| v.as_i64() == Some(1))
            && request.get("id").is_none_or(|id| id.as_str().is_some_and(|id| id.chars().count() <= 64))
            && ["build", "to"].iter().all(|key| of(key).is_some_and(|b| (1..=32).contains(&b.len())))
            && of("exe").is_some_and(|path| lico_os::rooted(path) && lico_util::shape::valid_path_shape(path))
    }

    fn call(&self, shared: &Opaque, _op: &str, request: &Map<String, Value>) -> Result<Map<String, Value>, &'static str> {
        let shared: Arc<Shared> = shared.clone().downcast().map_err(|_| "bad_request")?;
        begin(&shared, text(request, "build"), text(request, "exe"), text(request, "to"))
    }

    fn stop(&self) {}
}

/// `host.renew`: this host, of the build `build`, becomes the program at `exe`, whose build is `to`. Nothing is touched when it is refused.
fn begin(shared: &Arc<Shared>, build: &str, exe: &str, to: &str) -> Result<Map<String, Value>, &'static str> {
    #[cfg(windows)]
    {
        let _ = (shared, build, exe, to);
        return Err("option_unavailable"); // Windows updates by stop-and-restart + replace_exe, not Unix exec fd inheritance
    }
    #[cfg(not(windows))]
    {
    static BEGUN: AtomicBool = AtomicBool::new(false);
    let standing = STANDING.get().ok_or("option_unavailable")?;
    if build != core::build_id() {
        return Err("build_changed");
    }
    if crate::hooks::running_logins(shared) > 0 {
        return Err("busy"); // a sign-in is never cut
    }
    let program = opened(exe, to).filter(reads).ok_or("option_unavailable")?;
    if BEGUN.swap(true, Ordering::SeqCst) {
        return Err("stopping");
    }
    let (shared, exe) = (shared.clone(), exe.to_string());
    thread::spawn(move || {
        thread::sleep(REPLY_DELAY);
        if DOORS.shut() {
            become_it(&shared, standing, &program, &exe);
        }
        BEGUN.store(false, Ordering::SeqCst); // no door could be shut: the host is as it was
    });
    Ok(obj(json!({"renewing": true})))
    }
}

extern "C" {
    fn getuid() -> u32;
}

/// The program at `exe`, held open: what is looked at here is what is started. Its content is the build that was named, and nobody but the owner (or the system) can have put it there.
fn opened(exe: &str, to: &str) -> Option<File> {
    let file = File::open(exe).ok()?;
    let meta = file.metadata().ok()?;
    let ours = meta.is_file() && (meta.uid() == 0 || meta.uid() == unsafe { getuid() }) && meta.mode() & 0o002 == 0;
    (ours && format!("{:016x}", crate::wire::fnv1a(At(&file, 0)).0) == to).then_some(file)
}

/// A reader that leaves the place of the file alone.
struct At<'a>(&'a File, u64);

impl Read for At<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.0.read_at(buf, self.1)?;
        self.1 += n as u64;
        Ok(n)
    }
}

/// The open program under a name that can be started.
fn command(program: &File, name: &str) -> Command {
    let mut command = Command::new(format!("/proc/self/fd/{}", program.as_raw_fd()));
    command.arg0(name).arg("host");
    command
}

/// Whether the program reads the words of this build; one that does not answer in time does not.
fn reads(program: &File) -> bool {
    let Ok(mut child) = command(program, "lico").arg(ASK).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { return false };
    let until = Instant::now() + Duration::from_secs(5);
    let good = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if Instant::now() < until => thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    let mut said = String::new();
    good && child.stdout.take().is_some_and(|out| out.take(64).read_to_string(&mut said).is_ok()) && said.trim() == FORMAT.to_string()
}

// ---------------------------------------------------------------- the old build

/// A program that goes over: the kind of its adapter, whether that is a driver, its number, and what the adapter gave.
struct Over {
    kind: &'static str,
    driver: bool,
    pid: u32,
    given: Given,
}

/// Whether the work under way is waited for still, after `waited`: requests, a session that is being made, a program that is being changed.
fn to_wait_for(waited: Duration, requests: bool, creates: bool, changes: bool, limit: Duration) -> bool {
    requests && (waited < REQUESTS || creates && waited < CREATES) || changes && waited < limit
}

fn become_it(shared: &Arc<Shared>, standing: &Standing, program: &File, exe: &str) {
    thread::spawn(|| {
        // whatever the work below waits for, the process ends and its window starts another one
        thread::sleep(DEADLINE);
        lico_procs::end_listed_groups();
        std::process::exit(0);
    });
    let limit = changes_limit();
    let began = Instant::now();
    while to_wait_for(began.elapsed(), DOORS.inside() > 0, shared.pending_creates.load(Ordering::SeqCst) > 0, CHANGED.get().is_some_and(|changes| changes.0()), limit) {
        thread::sleep(Duration::from_millis(5));
    }
    OVER.store(true, Ordering::SeqCst);
    let sessions: Vec<Arc<Mutex<Session>>> = shared.sessions.read().unwrap_or_else(|e| e.into_inner()).clone();
    PIPES.shut(); // when it could not be, no reader comes to rest, and every program is ended below
    let until = Instant::now() + PROGRAMS;
    let work: Vec<_> = sessions.iter().map(|session| { let session = session.clone(); thread::spawn(move || hand(&session, until)) }).collect();
    let (ops, mut keep) = lico_driver::hand_over_all(until);
    let over: Vec<Option<Over>> = work.into_iter().map(|one| one.join().unwrap_or(None)).collect();
    crate::vdisplay::stop_all();
    crate::computer::real::stop_all();
    let for_save = shared.clone();
    core::within(Duration::from_millis(1500), move || crate::registry::save(&for_save));
    let until = Instant::now() + Duration::from_secs(2);
    let said: Vec<Value> = sessions.iter().zip(over).filter_map(|(session, over)| say(session, over, until, &mut keep)).collect();
    let (tools, listener) = crate::tools::hand_over();
    let http = standing.http.as_ref().map(|(fd, token)| json!([fd, token]));
    let words = json!({"was": core::build_id(), "lock": standing.lock, "socket": standing.socket, "http": http, "tools": tools, "sessions": said, "ops": ops});
    keep.extend([standing.lock, standing.socket]);
    keep.extend(listener);
    keep.extend(standing.http.as_ref().map(|(fd, _)| *fd));
    match lico_procs::carry(words.to_string().as_bytes()) {
        Ok(memory) => {
            keep.push(memory);
            eprintln!("lico-host: the new build could not be started: {}", go(command(program, exe), standing, memory, &keep));
            if let Ok(own) = File::open("/proc/self/exe") {
                let name = std::env::current_exe().unwrap_or_default().to_string_lossy().to_string(); // the build that runs, which reads its own words
                eprintln!("lico-host: and this one could not be started again: {}", go(command(&own, &name), standing, memory, &keep));
            }
        }
        Err(why) => eprintln!("lico-host: nothing could be handed to the new build: {why}"),
    }
    lico_procs::end_listed_groups();
    std::process::exit(0);
}

/// Becomes `command` with the arguments of this host; returns only when it could not.
fn go(mut command: Command, standing: &Standing, memory: RawFd, keep: &[RawFd]) -> std::io::Error {
    command.args(own_args(&standing.args)).arg(GIVEN).arg(memory.to_string());
    lico_procs::renew(command, keep.to_vec())
}

/// The arguments the host was first started with: the ones after its name, without the word of an earlier change.
fn own_args(args: &[String]) -> Vec<String> {
    let mut own = Vec::new();
    let mut rest = args.iter().skip(1);
    while let Some(arg) = rest.next() {
        if arg == GIVEN {
            rest.next();
        } else {
            own.push(arg.clone());
        }
    }
    own
}

/// The program of one session, on a thread of its own; none when there is none or it cannot go over.
fn hand(session: &Arc<Mutex<Session>>, until: Instant) -> Option<Over> {
    let (pid, provider, linked, driver) = {
        let mut s = session.lock().ok()?;
        if s.state != State::Running || s.agent_pid == 0 || s.purged || s.keeps_lines_in_memory() {
            return None;
        }
        (s.agent_pid, s.provider, program::of_link(&s), s.driver.as_mut().and_then(|link| link.hand_over()))
    };
    match linked {
        Some(program) => program.hand_over(session, until).map(|given| Over { kind: program.kind(), driver: false, pid, given }),
        None => driver?(until).map(|given| Over { kind: provider, driver: true, pid, given }),
    }
}

/// The words of one session. Its lock is taken and never given back: nothing changes in it any more. A program that does not go over ends here, and nothing of its turn is said, only how far a change of its program had come.
fn say(session: &Arc<Mutex<Session>>, over: Option<Over>, until: Instant, keep: &mut Vec<RawFd>) -> Option<Value> {
    let Some(mut s) = locked(session, until) else {
        return None; // stuck behind something that does not end: its program is ended with what the new build finds and does not know
    };
    s.sync_log();
    let over = over.filter(|over| over.pid == s.agent_pid);
    let cut = over.is_none() && s.state == State::Running;
    if cut {
        s.stop_process();
    }
    let words = if !cut { s.hand_over() } else if s.going_on { s.hand_over_change() } else { Value::Null };
    let program = over.map(|over| {
        keep.extend([over.given.input, over.given.output]);
        json!({"kind": over.kind, "driver": over.driver, "pid": over.pid, "input": over.given.input, "output": over.given.output, "said": over.given.said})
    });
    let said = json!({"session": s.id, "words": words, "program": program});
    std::mem::forget(s);
    Some(said)
}

fn locked(session: &Mutex<Session>, until: Instant) -> Option<MutexGuard<'_, Session>> {
    loop {
        match session.try_lock() {
            Ok(guard) => return Some(guard),
            Err(TryLockError::Poisoned(_)) => return None,
            Err(TryLockError::WouldBlock) if Instant::now() < until => thread::sleep(Duration::from_millis(5)),
            Err(TryLockError::WouldBlock) => return None,
        }
    }
}

// ---------------------------------------------------------------- the new build

/// What the build before left to this one.
pub struct Taken {
    words: Value,
    born: Vec<u32>,
    pub lock: RawFd, // never closed by this process: the lock is let go when it ends
    pub socket: UnixListener,
    pub http: Option<(TcpListener, String)>,
}

/// Reads it, before this host starts anything of its own. `None`: an ordinary start. An error: this build was handed something it cannot go on with.
pub fn taken(args: &[String]) -> Option<Result<Taken, &'static str>> {
    let fd = args.windows(2).rfind(|w| w[0] == GIVEN)?[1].parse().ok();
    let read = || -> Option<Taken> {
        let words: Value = serde_json::from_slice(&lico_procs::carried(fd?).ok()?).ok()?;
        let descriptor = |said: &Value| adopt(i32::try_from(said.as_i64()?).ok()?);
        let http = match &words["http"] {
            Value::Null => None,
            said => Some((TcpListener::from(descriptor(&said[0])?), said[1].as_str()?.to_string())),
        };
        let (lock, socket) = (descriptor(&words["lock"])?.into_raw_fd(), UnixListener::from(descriptor(&words["socket"])?));
        Some(Taken { born: lico_procs::children(), lock, socket, http, words })
    };
    let _ = std::fs::write("/proc/self/comm", "lico"); // the system named the process after the descriptor it was started from
    Some(read().ok_or("the words of the build before cannot be read"))
}

impl Taken {
    /// The sessions of the registry get back what they held in memory and the programs that run; then the tool connection and the adapters. What is left of the build before is ended.
    pub fn go_on(self, shared: &Arc<Shared>, tools: PathBuf) -> std::io::Result<()> {
        let mut goes_on = Vec::new();
        for said in self.words["sessions"].as_array().into_iter().flatten() {
            let Some(session) = said["session"].as_str().and_then(|id| core::find(shared, id)) else { continue };
            if !said["words"].is_null() {
                session.lock().unwrap().take_over(&said["words"], crate::pending::held_text());
            }
            if !said["program"].is_null() && !program_of(shared, &session, &said["program"]) {
                let mut s = session.lock().unwrap(); // its program is ended below: it is as after a cut
                s.agent_pid = 0;
                s.set_state(State::Disconnected);
                s.set_busy(false);
                s.drop_requests();
            } else if !said["program"].is_null() {
                goes_on.push(session.lock().unwrap().id.clone());
            }
        }
        crate::tools::take_over(shared, tools, &self.words["tools"], &goes_on)?;
        if let Some(ops) = self.words["ops"].as_object() {
            lico_driver::take_over_all(ops);
        }
        if let Some(changes) = CHANGED.get() { settle(shared, changes.1); }
        lico_procs::end_unnamed(&self.born);
        crate::flags::mark_dirty();
        Ok(())
    }
}

/// A program was being changed when the build before ended: `end` brings each such session to where that change can end well. It may take one out of the list, so the list is not held (a `for` over the guard would hold it to its end).
fn settle(shared: &Arc<Shared>, end: fn(&Arc<Shared>, &Arc<Mutex<Session>>)) {
    let all = shared.sessions.read().unwrap().clone();
    for session in all {
        end(shared, &session);
    }
}

/// The program of a session is its own again; false when it is not, and then it is not named (`note_provider`) and ends.
fn program_of(shared: &Arc<Shared>, session: &Arc<Mutex<Session>>, said: &Value) -> bool {
    let number = |key: &str| said[key].as_i64().and_then(|n| i32::try_from(n).ok());
    let file = |key: &str| number(key).and_then(adopt).map(File::from);
    let (Some(pid), Some(input), Some(output), Some(kind)) = (number("pid").filter(|pid| *pid > 1), file("input"), file("output"), said["kind"].as_str()) else { return false };
    let pid = pid as u32;
    {
        let mut s = session.lock().unwrap();
        let since = (s.state_at, s.last_active_at);
        s.set_state(State::Running); // it never stopped running: the times stay
        (s.state_at, s.last_active_at) = since;
    }
    let (shared, words) = (program::handle(shared), &said["said"]);
    let good = if said["driver"] == true {
        let of: Opaque = session.clone();
        lico_driver::get(kind).and_then(|driver| driver.take_over(&shared, &of, pid, words, input, output).ok()).is_some_and(|link| {
            let mut s = session.lock().unwrap();
            let alive = link.alive(); // one that ended meanwhile has told so itself, and saw no link to take
            s.driver = alive.then_some(link);
            alive
        })
    } else {
        program::of_kind(kind).take_over(&shared, session, pid, words, input, output).is_ok()
    };
    if good {
        lico_procs::note_provider(pid);
    }
    good
}

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/renew_tests.rs"]
mod tests;

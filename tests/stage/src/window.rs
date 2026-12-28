//! The window of the product on a private display. What it shows is read from the display; what it says of itself (`ui`) tells where a thing is and when it is drawn.

use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use crate::{build, proc, short_base, wait_upto, Conn, Display, Folder, Host, InputMethod, Proc, Shot, LIGHT};

/// The main area starts right of the session list.
pub const TEXT_X: usize = 334;

/// What windows of one test share: a private folder with the homes, the display and the socket of the host. A clone is the same desk. The host at the socket, and the one a window started for
/// itself, end with it.
#[derive(Clone)]
pub struct Desk(Rc<Ground>);

pub struct Ground {
    pub folder: Folder,
    pub display: Display,
    /// `XDG_RUNTIME_DIR`: a short path, for the path of a socket has a limit.
    pub runtime: PathBuf,
    pub socket: PathBuf,
    env: RefCell<Vec<(String, OsString)>>,
    host: RefCell<Option<Proc>>,
    method: RefCell<Option<InputMethod>>,
    /// The host at the socket belongs to someone else.
    borrowed: bool,
}

impl Deref for Desk {
    type Target = Ground;
    fn deref(&self) -> &Ground {
        &self.0
    }
}

impl Desk {
    #[allow(clippy::new_without_default)]
    #[track_caller]
    pub fn new() -> Desk {
        Desk::sized(1200, 800)
    }

    #[track_caller]
    pub fn sized(width: u16, height: u16) -> Desk {
        Desk::made(width, height, None)
    }

    /// A desk for windows beside a host that a test started itself.
    #[track_caller]
    pub fn beside(host: &Host) -> Desk {
        Desk::made(1200, 800, Some(host.socket.clone()))
    }

    #[track_caller]
    fn made(width: u16, height: u16, socket: Option<PathBuf>) -> Desk {
        let folder = Folder::new();
        let display = Display::sized(width, height);
        let name = folder.path().file_name().unwrap().to_string_lossy().into_owned();
        let runtime = short_base("rt").join(name.trim_start_matches("run-"));
        for made in [runtime.clone(), folder.join("home"), folder.join("state")] {
            std::fs::create_dir_all(&made).unwrap();
            std::fs::set_permissions(&made, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
        }
        let memory = crate::host::memory_file(folder.path());
        let env: Vec<(String, OsString)> = [
            ("PATH", "/usr/bin:/bin".into()),
            ("LANG", "C.UTF-8".into()),
            ("HOME", folder.join("home").into_os_string()),
            ("XDG_RUNTIME_DIR", runtime.clone().into()),
            ("XDG_STATE_HOME", folder.join("state").into()),
            ("DISPLAY", display.name.clone().into()),
            ("LICO_MEMINFO", memory.into()),
        ]
        .map(|(name, value): (&str, OsString)| (name.to_string(), value))
        .into();
        // a copy of the program with faults in it, by which a test is shown to notice one, is told here which of them it has
        let fault = std::env::var_os("LICO_FAULT").map(|named| ("LICO_FAULT".to_string(), named));
        let env = env.into_iter().chain(fault).collect();
        let borrowed = socket.is_some();
        let socket = socket.unwrap_or_else(|| runtime.join("lico/host.sock"));
        Desk(Rc::new(Ground { folder, display, runtime, socket, env: RefCell::new(env), host: RefCell::new(None), method: RefCell::new(None), borrowed }))
    }

    /// Opens the window of the product. It starts a host when none is at the socket.
    #[track_caller]
    pub fn open(&self) -> Window {
        self.open_with(&build().join("lico"))
    }

    /// The same with another file of the program.
    #[track_caller]
    pub fn open_with(&self, program: &Path) -> Window {
        let mut gui = self.command_of(program, &["gui"]);
        gui.stdin(Stdio::piped());
        let window = Window::of(self, gui, |title| title == "Lico" || title.strip_prefix("Lico ").is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit())));
        window.ready();
        window
    }

    /// The same with a standard input that is closed: it cannot be asked where a thing is.
    #[track_caller]
    pub fn open_deaf(&self) -> Window {
        let mut gui = self.command(&["gui"]);
        gui.stdin(Stdio::null());
        let window = Window::of(self, gui, |title| title.starts_with("Lico"));
        window.ready();
        window
    }

    /// Opens the window under its measuring name, which does as it is told line by line (`show ID`, `status`, `lines`, `text`) and prints the text it is given. `args` are for example `--ui`.
    #[track_caller]
    pub fn candidate(&self, args: &[&str]) -> Window {
        self.candidate_of(&self.socket, args)
    }

    /// The same for the host at another socket: one display for several hosts, one after the other.
    #[track_caller]
    pub fn candidate_of(&self, socket: &Path, args: &[&str]) -> Window {
        let mut gui = Command::new(build().join("lico-candidate-a2"));
        gui.arg("--socket").arg(socket).args(args).env_clear().envs(self.environment()).env("LICO_GUI_EVENTS", "1").stdin(Stdio::piped());
        let window = Window::of(self, gui, |title| title.starts_with("Lico candidate"));
        window.expect("ready", None);
        window
    }
}

impl Ground {
    /// A variable of everything that is started here from now on.
    pub fn set(&self, name: &str, value: impl Into<OsString>) -> &Ground {
        let mut env = self.env.borrow_mut();
        env.retain(|(have, _)| have != name);
        env.push((name.into(), value.into()));
        self
    }

    /// Puts a folder first on the `PATH`: a stand-in for a program is found there.
    pub fn path_first(&self, folder: &Path) -> &Ground {
        let mut path = folder.as_os_str().to_owned();
        path.push(":/usr/bin:/bin");
        self.set("PATH", path)
    }

    pub fn environment(&self) -> Vec<(String, OsString)> {
        self.env.borrow().clone()
    }

    /// The program with these arguments, in the environment of this desk.
    pub fn command(&self, args: &[&str]) -> Command {
        self.command_of(&build().join("lico"), args)
    }

    /// The same with another file of the program.
    pub fn command_of(&self, program: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(program);
        command.args(args).env_clear().envs(self.environment()).stdin(Stdio::null());
        command
    }

    /// The program as a command against the host of this desk.
    #[track_caller]
    pub fn cli(&self, args: &[&str]) -> std::process::Output {
        crate::proc::run(&mut self.command(&[&["--socket", self.socket.to_str().unwrap()], args].concat()), crate::COMMAND)
    }

    /// The folder in which the host keeps what it must not forget.
    pub fn state(&self) -> PathBuf {
        self.folder.join("state/lico")
    }

    /// Starts a host at the socket the window looks for, with `sessions` synthetic ones; after `stop_host` it finds what the one before left.
    #[track_caller]
    pub fn host(&self, sessions: u32, args: &[OsString]) {
        self.host_of(&build().join("lico"), sessions, args);
    }

    /// The same with another build.
    #[track_caller]
    pub fn host_of(&self, program: &Path, sessions: u32, args: &[OsString]) {
        let at = self.socket.parent().unwrap();
        std::fs::create_dir_all(at).unwrap();
        std::fs::set_permissions(at, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
        let mut host = Command::new(program);
        host.arg("host").arg("--socket").arg(&self.socket).arg("--state-dir").arg(self.state()).args(["--sessions", &sessions.to_string(), "--producing", "0"]).args(args);
        host.env_clear().envs(self.environment()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(std::fs::File::create(self.folder.join("host.err")).unwrap());
        let mut host = Proc::start(host);
        let mut line = String::new();
        BufReader::new(host.0.stdout.take().unwrap()).read_line(&mut line).unwrap();
        assert!(line.contains("\"pid\""), "the host did not start: {line:?} {}", self.host_errors());
        *self.host.borrow_mut() = Some(host);
    }

    pub fn host_errors(&self) -> String {
        std::fs::read(self.folder.join("host.err")).map(|e| String::from_utf8_lossy(&e).into_owned()).unwrap_or_default()
    }

    pub fn host_pid(&self) -> Option<i32> {
        self.host.borrow().as_ref().map(Proc::pid)
    }

    /// Ends that host as a crash does: no goodbye, and what it wrote stays for the next start.
    pub fn stop_host(&self) {
        self.host.borrow_mut().take();
    }

    /// A client of the host at the socket.
    #[track_caller]
    pub fn conn(&self) -> Conn {
        Conn::new(&self.socket)
    }

    /// Gives the display the Hangul input method. The windows opened from here on use it.
    #[track_caller]
    pub fn with_input_method(&self) {
        let method = InputMethod::on(&self.display);
        for (name, value) in method.client_env() {
            self.set(&name, value);
        }
        *self.method.borrow_mut() = Some(method);
    }

    /// The input method begins in Latin again, as a first window finds it.
    #[track_caller]
    pub fn input_method_again(&self) {
        self.method.borrow().as_ref().expect("with_input_method").again();
    }

    pub fn has_input_method(&self) -> bool {
        self.method.borrow().is_some()
    }

    /// The person was last in `folder`, so the window begins there and its strip shows the tabs of that folder. `more` are further settings.
    #[track_caller]
    pub fn last_in(&self, folder: &Path, more: Value) {
        std::fs::create_dir_all(folder).unwrap();
        let mut request = serde_json::json!({"op": "settings.set", "last_cwd": folder, "last_view": "start"});
        for (name, value) in more.as_object().into_iter().flatten() {
            request[name] = value.clone();
        }
        self.conn().ok(request);
    }
}

impl Drop for Ground {
    fn drop(&mut self) {
        if !self.borrowed {
            // the host a window started is found through its own socket, never by a name
            let pid = std::os::unix::net::UnixStream::connect(&self.socket).ok().and_then(|mut sock| {
                sock.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
                sock.write_all(b"{\"op\":\"hello\"}\n{\"op\":\"status\"}\n").ok()?;
                let mut lines = BufReader::new(sock).lines();
                lines.by_ref().take(8).filter_map(|l| serde_json::from_str::<Value>(&l.ok()?).ok()).find_map(|v| v["pid"].as_i64())
            });
            let mut own = self.host.borrow_mut().take();
            if let Some(own) = own.as_mut() {
                proc::signal(own.pid(), libc::SIGTERM);
                own.ends_within(Duration::from_secs(5));
            }
            if let Some(pid) = pid.map(|p| p as i32).filter(|p| !proc::ended(*p)) {
                proc::signal(pid, libc::SIGTERM);
                // one that is ending still writes into its folder: the folder goes when it is gone
                let end = Instant::now() + Duration::from_secs(5);
                while !proc::ended(pid) && Instant::now() < end {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        }
        self.method.borrow_mut().take();
        let _ = std::fs::remove_dir_all(&self.runtime);
    }
}

pub struct Window {
    pub desk: Desk,
    proc: RefCell<Proc>,
    stdin: RefCell<Option<ChildStdin>>,
    events: Receiver<Value>,
    titled: fn(&str) -> bool,
    id: Cell<Option<u32>>,
}

impl Deref for Window {
    type Target = Ground;
    fn deref(&self) -> &Ground {
        &self.desk.0
    }
}

/// Why a window has not drawn what the host says: every session it lists must have the state, the activity and the time of the last activity (or of the last change of the state, when that is
/// later) of the host's `status`, and no frame may be owed for a list it took. None: it has.
pub fn unsettled(status: &Value, account: &Value) -> Option<String> {
    let word = |value: &Value| value.as_str().unwrap_or("").to_string();
    let time = |value: &Value| value.as_i64().unwrap_or(0);
    let list = |rows: &Value, at: &dyn Fn(&Value) -> i64| -> std::collections::BTreeMap<String, (String, String, i64)> {
        rows.as_array().unwrap().iter().map(|r| (word(&r["session"]), (word(&r["state"]), word(&r["activity"]), at(r)))).collect()
    };
    let of_programs = status["sessions"].as_array().unwrap().iter().filter(|s| s["provider"].is_string()).cloned().collect();
    let host = list(&of_programs, &|s| time(&s["last_active_at"]).max(time(&s["state_at"])));
    let window = list(&account["rows"], &|r| time(&r["last_active_at"]));
    let frame = &account["frame"];
    if time(&frame["listings"]) == 0 {
        Some(format!("it took no list yet: {frame}"))
    } else if time(&frame["listing_drawn"]) < time(&frame["listing_wanted"]) {
        Some(format!("a frame is owed: {frame}"))
    } else {
        (window != host).then(|| format!("window {window:?}\nhost {host:?}"))
    }
}

/// The middle of a rectangle (left, top, right, bottom) of `ui`.
#[track_caller]
pub fn centre(rect: &Value) -> (f64, f64) {
    let at = |n: usize| rect[n].as_f64().unwrap_or_else(|| panic!("no rectangle: {rect}"));
    ((at(0) + at(2)) / 2.0, (at(1) + at(3)) / 2.0)
}

fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

impl Window {
    fn of(desk: &Desk, mut command: Command, titled: fn(&str) -> bool) -> Window {
        command.stdout(Stdio::piped()).stderr(Stdio::null());
        let mut proc = Proc::start(command);
        let (give, events) = std::sync::mpsc::channel();
        let out = BufReader::new(proc.0.stdout.take().unwrap());
        std::thread::spawn(move || {
            for line in out.lines().map_while(Result::ok) {
                if let Ok(event) = serde_json::from_str::<Value>(&line) {
                    if give.send(event).is_err() {
                        break;
                    }
                }
            }
        });
        let stdin = proc.0.stdin.take();
        Window { desk: desk.clone(), proc: RefCell::new(proc), stdin: RefCell::new(stdin), events, titled, id: Cell::new(None) }
    }

    fn hears(&self) -> bool {
        self.stdin.borrow().is_some()
    }

    #[track_caller]
    fn ready(&self) {
        let end = Instant::now() + Duration::from_secs(20);
        while Instant::now() < end {
            if !self.alive() {
                return; // it ended by itself: what the test looks at next says so
            }
            if self.events.recv_timeout(ms(200)).is_ok_and(|e| e["ev"] == "ready") {
                break;
            }
        }
        if self.hears() {
            let end = Instant::now() + Duration::from_secs(5);
            while self.alive() && self.frames() < 1 && Instant::now() < end {
                std::thread::sleep(ms(20));
            }
        } else {
            std::thread::sleep(ms(500));
        }
        if self.alive() {
            let since = self.frames();
            self.focus();
            self.settle(since, if self.has_input_method() { 400 } else { 80 });
        }
    }

    pub fn alive(&self) -> bool {
        self.proc.borrow_mut().runs()
    }

    pub fn pid(&self) -> i32 {
        self.proc.borrow().pid()
    }

    pub fn kill(&self) {
        self.proc.borrow_mut().kill();
    }

    pub fn ends_within(&self, upto: Duration) -> Option<std::process::ExitStatus> {
        self.proc.borrow_mut().ends_within(upto)
    }

    /// Closes its standard input.
    pub fn close_stdin(&self) {
        self.stdin.borrow_mut().take();
    }

    /// The window as the display has it.
    #[track_caller]
    pub fn id(&self) -> u32 {
        if let Some(id) = self.id.get() {
            return id;
        }
        let id = wait_upto(Duration::from_secs(10), || self.display.windows(self.titled).pop());
        self.id.set(Some(id));
        id
    }

    pub fn title(&self) -> String {
        self.display.title(self.id())
    }

    /// Gives it the keyboard as soon as it can be seen; a window manager may take its time to show it, and then this gives up.
    pub fn focus(&self) {
        let end = Instant::now() + Duration::from_secs(2);
        while self.alive() && Instant::now() < end {
            if self.display.windows(self.titled).pop().is_some_and(|id| self.display.focus(id)) {
                return;
            }
            std::thread::sleep(ms(20));
        }
    }

    // ---- what it says

    /// Tells it a line.
    #[track_caller]
    pub fn send(&self, line: &str) {
        self.try_send(line).unwrap_or_else(|cause| panic!("the window ended before {line:?}: {cause}"));
    }

    fn try_send(&self, line: &str) -> std::io::Result<()> {
        let mut stdin = self.stdin.borrow_mut();
        let stdin = stdin.as_mut().ok_or(std::io::ErrorKind::BrokenPipe)?;
        writeln!(stdin, "{line}")?;
        stdin.flush()
    }

    /// The next event of its own, when one comes within `upto`.
    pub fn event(&self, upto: Duration) -> Option<Value> {
        self.events.recv_timeout(upto).ok()
    }

    fn try_expect(&self, event: &str, why: Option<&str>, upto: Duration) -> Result<Value, RecvTimeoutError> {
        let end = Instant::now() + upto;
        loop {
            let said = self.events.recv_timeout(end.saturating_duration_since(Instant::now()))?;
            if said["ev"] == event && why.is_none_or(|why| said["why"] == why) {
                return Ok(said);
            }
        }
    }

    /// Waits for an event (with this `why`); the ones before it are passed over.
    #[track_caller]
    pub fn expect(&self, event: &str, why: Option<&str>) -> Value {
        self.try_expect(event, why, Duration::from_secs(20)).unwrap_or_else(|cause| panic!("no {event}/{why:?} from the window: {cause}"))
    }

    /// What it says of itself: where everything is that it drew last.
    #[track_caller]
    pub fn ui(&self) -> Value {
        self.try_ui().expect("the window says what it shows")
    }

    fn try_ui(&self) -> Option<Value> {
        self.try_send("ui").ok()?;
        self.try_expect("ui", None, Duration::from_secs(10)).ok()
    }

    /// Asks it until `check` has an answer, and returns that.
    #[track_caller]
    pub fn when<T>(&self, check: impl FnMut(&Value) -> Option<T>) -> T {
        self.when_upto(Duration::from_secs(10), check)
    }

    #[track_caller]
    fn when_upto<T>(&self, upto: Duration, mut check: impl FnMut(&Value) -> Option<T>) -> T {
        let end = Instant::now() + upto;
        let mut said = Value::Null;
        wait_upto(upto + Duration::from_secs(20), || {
            said = self.ui();
            let found = check(&said);
            let shown = |place: &str| said.pointer(place).cloned().unwrap_or_default();
            assert!(
                found.is_some() || Instant::now() < end,
                "the condition was not reached in {upto:?}; the window says: selected {}, header {}, terminal {} {}, panel {}, box {}",
                shown("/selected"),
                shown("/header"),
                shown("/terminal/lines"),
                shown("/terminal/status"),
                shown("/panel"),
                shown("/editor/text")
            );
            found
        })
    }

    /// Asks it until `check` holds, and returns what it said then.
    #[track_caller]
    pub fn until(&self, mut check: impl FnMut(&Value) -> bool) -> Value {
        self.when(|u| check(u).then(|| u.clone()))
    }

    /// The same for what the host itself takes seconds to notice.
    #[track_caller]
    pub fn until_upto(&self, upto: Duration, mut check: impl FnMut(&Value) -> bool) -> Value {
        self.when_upto(upto, |u| check(u).then(|| u.clone()))
    }

    /// Its `status` line.
    #[track_caller]
    pub fn status(&self) -> Value {
        self.send("status");
        self.expect("state", Some("status"))
    }

    /// The lines of the conversation it shows.
    #[track_caller]
    pub fn lines(&self) -> Vec<Value> {
        self.send("lines");
        self.expect("lines", None)["lines"].as_array().unwrap().clone()
    }

    /// Shows a session, and returns when it has at least `at_least` lines and has drawn them.
    #[track_caller]
    pub fn show(&self, session: &str, at_least: usize) {
        let before = self.frames();
        self.send(&format!("show {session}"));
        self.expect("state", Some("subscribed"));
        wait_upto(Duration::from_secs(15), || (self.lines().len() >= at_least).then_some(()));
        if at_least > 0 {
            self.until(|u| u["frame"]["frames"].as_u64() > Some(before) && u["frame"]["lines_shaped"].as_u64() > Some(0));
        }
        self.quiet(ms(80));
    }

    // ---- its frames

    /// How many frames it has drawn; 0 when it cannot be asked.
    pub fn frames(&self) -> u64 {
        self.try_frames().unwrap_or(0)
    }

    fn try_frames(&self) -> Option<u64> {
        self.try_ui()?["frame"]["frames"].as_u64()
    }

    /// Waits until it has drawn after `since` frames and then nothing for a moment (longer with an input method, whose answer comes from another process), at most `upto` milliseconds.
    pub fn settle(&self, since: u64, upto: u64) -> bool {
        if !self.hears() {
            std::thread::sleep(ms(upto));
            return false;
        }
        let (quiet, step) = if self.has_input_method() { (ms(300), ms(30)) } else { (ms(40), ms(15)) };
        let end = Instant::now() + ms(upto);
        let (mut last, mut changed) = (since, None::<Instant>);
        while Instant::now() < end {
            let Some(frames) = self.try_frames() else { return true }; // it ended: nothing more to wait for
            if frames != last {
                (last, changed) = (frames, Some(Instant::now()));
            } else if changed.is_some_and(|at| at.elapsed() >= quiet) {
                return true;
            }
            std::thread::sleep(step);
        }
        last != since
    }

    /// Waits until it has drawn nothing for `still`, at most three seconds.
    pub fn quiet(&self, still: Duration) {
        let end = Instant::now() + Duration::from_secs(3);
        let (mut last, mut since) = (None, Instant::now());
        while Instant::now() < end {
            let frames = self.frames();
            if last != Some(frames) {
                (last, since) = (Some(frames), Instant::now());
            } else if since.elapsed() >= still {
                return;
            }
            std::thread::sleep(ms(20));
        }
    }

    fn after(&self, plain: u64, method: u64) -> u64 {
        if self.has_input_method() { method } else { plain }
    }

    // ---- the hands of the person

    /// Presses a key such as `Return` or `ctrl+shift+o` and waits for what it draws.
    #[track_caller]
    pub fn key(&self, word: &str) {
        self.keys(&[word]);
    }

    #[track_caller]
    pub fn keys(&self, words: &[&str]) {
        let since = self.frames();
        self.display.keys(words, ms(12));
        self.settle(since, self.after(200, 900));
    }

    #[track_caller]
    pub fn hold(&self, word: &str, long: Duration) {
        let since = self.frames();
        self.display.key_repeats(true);
        self.display.key_down(word);
        std::thread::sleep(long);
        self.display.key_up(word);
        self.display.key_repeats(false);
        self.settle(since, 600);
    }

    #[track_caller]
    pub fn type_text(&self, text: &str) {
        let since = self.frames();
        self.display.type_text(text, ms(self.after(5, 40)));
        self.settle(since, self.after(200, 900));
    }

    fn on_screen(&self, at: (f64, f64)) -> (f64, f64) {
        let (x, y, ..) = self.display.place(self.id());
        (at.0.trunc() + f64::from(x), at.1.trunc() + f64::from(y))
    }

    /// Clicks a point of the window.
    #[track_caller]
    pub fn click(&self, at: (f64, f64)) {
        self.clicks(at, 1, 1);
    }

    /// Clicks with a button, `times` times.
    #[track_caller]
    pub fn clicks(&self, at: (f64, f64), button: u8, times: u32) {
        let since = self.frames();
        let (x, y) = self.on_screen(at);
        self.display.point(x, y);
        self.display.press(button, times);
        self.settle(since, self.after(200, 700));
    }

    /// Puts the pointer at a point of the window.
    #[track_caller]
    pub fn point(&self, at: (f64, f64)) {
        let since = self.frames();
        let (x, y) = self.on_screen(at);
        self.display.point(x, y);
        self.settle(since, self.after(160, 700));
    }

    /// Drags from one point of the window to another in `steps` steps.
    #[track_caller]
    pub fn drag(&self, from: (f64, f64), to: (f64, f64), steps: u32) {
        let since = self.frames();
        let (from, to) = (self.on_screen(from), self.on_screen(to));
        self.display.point(from.0, from.1);
        self.display.button(1, true);
        for step in 1..=steps {
            let part = f64::from(step) / f64::from(steps);
            self.display.point(from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part);
            std::thread::sleep(ms(15));
        }
        self.display.button(1, false);
        self.settle(since, self.after(200, 700));
    }

    // ---- what the display shows of it

    pub fn shot(&self) -> Shot {
        self.display.shot()
    }

    /// The light points of the main area.
    pub fn ink(&self) -> usize {
        self.shot().bright((TEXT_X, 0, usize::MAX, usize::MAX), LIGHT)
    }

    /// The light points of the last line of text of the main area, above the hint line and the path bar: the input line.
    pub fn prompt_ink(&self) -> usize {
        let shot = self.shot();
        let lit: Vec<usize> = (22..shot.height - 24 - 18).map(|y| shot.bright((TEXT_X, y, usize::MAX, y + 1), LIGHT)).collect();
        let Some(end) = lit.iter().rposition(|n| *n > 0) else { return 0 };
        lit[..=end].iter().rev().take_while(|n| **n > 0).sum()
    }

    /// How many rows of text (18 points each) of the main area carry text.
    pub fn text_rows(&self) -> usize {
        let shot = self.shot();
        (0..shot.height).step_by(18).filter(|top| shot.bright((TEXT_X, *top, usize::MAX, top + 18), LIGHT) > 15).count()
    }

    // ---- its list and its tabs

    /// What it says once what it has drawn is what the host says now (`unsettled`). The place of a tab or of a row is read from this and from no earlier account: a tab that is opened, closed or
    /// pinned moves the ones after it.
    #[track_caller]
    pub fn settled(&self) -> Value {
        let mut conn = self.conn();
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            let status = conn.call(serde_json::json!({"op": "status"}));
            let account = self.ui();
            let Some(why) = unsettled(&status, &account) else { return account };
            assert!(Instant::now() < end, "the window did not draw what the host says: {why}");
            std::thread::sleep(ms(15));
        }
    }

    /// The tab of a session in the settled window, waited for when it is not there yet.
    #[track_caller]
    pub fn tab(&self, session: &str) -> Value {
        wait_upto(Duration::from_secs(10), || self.settled()["tabs"]["items"].as_array().unwrap().iter().find(|t| t["session"] == session).cloned())
    }

    /// A point of a session's tab that selects it: between its left edge and its close button.
    #[track_caller]
    pub fn tab_body(&self, session: &str) -> (f64, f64) {
        let tab = self.tab(session);
        ((tab["rect"][0].as_f64().unwrap() + tab["close_rect"][0].as_f64().unwrap()) / 2.0, centre(&tab["rect"]).1)
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let proc = self.proc.get_mut();
        if proc.runs() {
            proc::signal(proc.pid(), libc::SIGTERM);
            proc.ends_within(Duration::from_secs(5));
        }
    }
}

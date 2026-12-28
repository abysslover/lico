//! A demo window (M31-P19) that stays: a window of Lico with sample conversations on a private virtual display that reloads on every new build.
//! Requires `lico-stand-in` built beside `lico-demo` (the sample conversations run against the test stand-ins).
//!
//!   lico-demo run [--binary PATH] [--folder PATH] [--port N]
//!   lico-demo do STEP... [--folder PATH]
//!   lico-demo stop [--folder PATH]

use lico_stage::{accounts, build, repo, Desk, Folder, Proc, Window};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const DEFAULT_PORT: u16 = 18870;
const WORDS: [(&str, &str); 3] = [
    ("claude-work", "What changed today?\n\n- the last line of the window\n- the menu of a web address, http://localhost:8888/report\n\nSee `src/a.rs:12` and [the plan](plan.md)."),
    ("codex-work", "Run the tests of the last change and say what failed."),
    ("agy-work", "Read plan.md and name the open steps."),
];
const PAGE: &[u8] = concat!(
    "<!doctype html><meta charset=\"utf-8\"><title>Lico demo</title><style>body{margin:0;background:#111;color:#aaa;font:14px sans-serif}img{display:block;max-width:100%}p{margin:6px}</style>\n",
    "<img id=\"i\" src=\"/now.png\"><p id=\"t\"></p><script>\n",
    "let n=0;async function go(){for(;;){try{const r=await(await fetch('/next?after='+n)).json();",
    "if(r.n!==n){n=r.n;i.src='/now.png?'+n;t.textContent=r.said}}catch(e){t.textContent='the demo is not running';await new Promise(f=>setTimeout(f,2000))}}}\n",
    "const i=document.getElementById('i'),t=document.getElementById('t');go()</script>"
)
.as_bytes();

static STOP: AtomicBool = AtomicBool::new(false);
static SEND_SEQ: AtomicU64 = AtomicU64::new(1);

extern "C" fn on_term(_: libc::c_int) {
    STOP.store(true, Ordering::SeqCst);
}

fn install_signal_handlers() {
    // SAFETY: installing a plain async-signal-safe atomic flag handler without SA_RESTART so blocking syscalls wake cleanly.
    unsafe {
        let mut act: libc::sigaction = std::mem::zeroed();
        act.sa_sigaction = on_term as *const () as libc::sighandler_t;
        libc::sigemptyset(&mut act.sa_mask);
        act.sa_flags = 0;
        libc::sigaction(libc::SIGTERM, &act, std::ptr::null_mut());
        libc::sigaction(libc::SIGINT, &act, std::ptr::null_mut());
    }
}

fn panic_text(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "step panicked".to_string()
    }
}

struct FdGuard(libc::c_int);

impl Drop for FdGuard {
    fn drop(&mut self) {
        if self.0 >= 0 {
            // SAFETY: owns the pipe file descriptor.
            unsafe { libc::close(self.0) };
        }
    }
}

struct DoorGuard {
    listener: Option<UnixListener>,
    path: PathBuf,
}

impl DoorGuard {
    fn bind(folder: &Path) -> Result<Self, String> {
        if !folder.exists() {
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder).map_err(|e| e.to_string())?;
        }
        let path = folder.join("demo.sock");
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).map_err(|e| e.to_string())?;
        let guard = Self { listener: Some(listener), path };
        std::fs::set_permissions(&guard.path, std::fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
        guard.listener.as_ref().unwrap().set_nonblocking(true).map_err(|e| e.to_string())?;
        Ok(guard)
    }

    fn listener(&self) -> &UnixListener {
        self.listener.as_ref().unwrap()
    }
}

impl Drop for DoorGuard {
    fn drop(&mut self) {
        self.listener.take();
        let _ = std::fs::remove_file(&self.path);
    }
}

struct ShownState {
    number: u64,
    said: String,
}

struct Shown {
    folder: PathBuf,
    inner: Mutex<ShownState>,
    changed: Condvar,
}

impl Shown {
    fn new(folder: PathBuf) -> Arc<Self> {
        Arc::new(Self { folder, inner: Mutex::new(ShownState { number: 0, said: String::new() }), changed: Condvar::new() })
    }

    fn wake(&self) {
        self.changed.notify_all();
    }

    fn put(&self, window: &Window, said: &str) -> Result<u64, String> {
        let part = self.folder.join("part.png");
        if let Err(payload) = catch_unwind(AssertUnwindSafe(|| window.shot().png(&part))) {
            let _ = std::fs::remove_file(&part);
            return Err(panic_text(payload));
        }
        let mut st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::rename(&part, self.folder.join("now.png")).map_err(|e| e.to_string())?;
        st.number += 1;
        st.said = said.to_string();
        let n = st.number;
        self.changed.notify_all();
        Ok(n)
    }

    fn after(&self, number: u64, upto: Duration, stop: &AtomicBool) -> Value {
        let end = Instant::now() + upto;
        let mut st = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        while st.number == number && !stop.load(Ordering::Relaxed) && !STOP.load(Ordering::Relaxed) {
            let Some(rem) = end.checked_duration_since(Instant::now()) else { break };
            let (guard, timeout) = self.changed.wait_timeout(st, rem).unwrap_or_else(|e| e.into_inner());
            st = guard;
            if timeout.timed_out() {
                break;
            }
        }
        json!({"n": st.number, "said": st.said})
    }
}

fn respond(stream: &mut TcpStream, status: &str, kind: &str, body: &[u8]) {
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len());
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
}

fn handle_http(mut stream: TcpStream, shown: Arc<Shown>, stop: Arc<AtomicBool>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf = [0u8; 4096];
    let n = loop {
        match stream.read(&mut buf) {
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Ok(n) => break n,
            Err(_) => return,
        }
    };
    let req = String::from_utf8_lossy(&buf[..n]);
    let target = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path == "/" {
        respond(&mut stream, "200 OK", "text/html; charset=utf-8", PAGE);
    } else if path == "/now.png" {
        match std::fs::read(shown.folder.join("now.png")) {
            Ok(bytes) => respond(&mut stream, "200 OK", "image/png", &bytes),
            Err(_) => respond(&mut stream, "404 Not Found", "text/plain", b"not found"),
        }
    } else if path == "/next" {
        if let Some(after) = query.strip_prefix("after=").and_then(|v| v.parse::<u64>().ok()) {
            let body = shown.after(after, Duration::from_secs(25), &stop).to_string();
            respond(&mut stream, "200 OK", "application/json", body.as_bytes());
        } else {
            respond(&mut stream, "404 Not Found", "text/plain", b"bad query");
        }
    } else {
        respond(&mut stream, "404 Not Found", "text/plain", b"not found");
    }
}

struct PageServer {
    port: u16,
    stop: Arc<AtomicBool>,
    wake_write: FdGuard,
    shown: Arc<Shown>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl PageServer {
    fn start(shown: Arc<Shown>, port: u16) -> Result<Self, String> {
        let listener = TcpListener::bind(("127.0.0.1", port)).or_else(|_| TcpListener::bind(("127.0.0.1", 0))).map_err(|e| e.to_string())?;
        let actual = listener.local_addr().map_err(|e| e.to_string())?.port();
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let mut fds = [-1 as libc::c_int; 2];
        // SAFETY: valid 2-element pipe array.
        if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
            return Err("pipe failed".into());
        }
        let wake_read = FdGuard(fds[0]);
        let wake_write = FdGuard(fds[1]);
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();
        let shown_bg = shown.clone();
        let thread = std::thread::spawn(move || {
            let _read_guard = wake_read;
            loop {
                if stop_bg.load(Ordering::SeqCst) {
                    break;
                }
                let mut pfds = [
                    libc::pollfd { fd: listener.as_raw_fd(), events: libc::POLLIN, revents: 0 },
                    libc::pollfd { fd: _read_guard.0, events: libc::POLLIN, revents: 0 },
                ];
                // SAFETY: valid pollfd array of length 2.
                let rc = unsafe { libc::poll(pfds.as_mut_ptr(), 2, -1) };
                if stop_bg.load(Ordering::SeqCst) || (rc > 0 && pfds[1].revents != 0) {
                    break;
                }
                if rc > 0 && pfds[0].revents & libc::POLLIN != 0 {
                    while let Ok((stream, _)) = listener.accept() {
                        let _ = stream.set_nonblocking(false);
                        let shown = shown_bg.clone();
                        let stop = stop_bg.clone();
                        std::thread::spawn(move || handle_http(stream, shown, stop));
                    }
                }
            }
        });
        Ok(Self { port: actual, stop, wake_write, shown, thread: Some(thread) })
    }
}

impl Drop for PageServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let byte = [1u8];
        // SAFETY: wake_write is an open pipe fd owned by self.
        unsafe { libc::write(self.wake_write.0, byte.as_ptr().cast(), 1) };
        self.shown.wake();
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

/// Drops `window` before `_desk` (Rust drops struct fields in declaration order) so the GUI stops before host/Xvfb/folder teardown.
struct Scene {
    window: Window,
    _desk: Desk,
    sessions: BTreeMap<String, String>,
}

fn demo_program_args(folder: &Folder) -> Result<Vec<OsString>, String> {
    let stand_in = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .ancestors()
        .skip(1)
        .map(|p| p.join("lico-stand-in"))
        .find(|p| p.exists())
        .ok_or_else(|| "lico-stand-in must be built beside lico-demo".to_string())?;
    let fixtures = repo().join("tests/fixtures");
    let mut args: Vec<OsString> = Vec::new();
    for (kind, fixture) in [
        ("claude", "claude_stream/turn_with_permission.json"),
        ("codex", "codex_app_server/turn_with_approval.json"),
        ("agy", "agy_acp/turn_with_permission.json"),
    ] {
        for a in [
            OsString::from(kind),
            "--received".into(),
            folder.join(&format!("{kind}_received.txt")).into(),
            "--fixture".into(),
            fixtures.join(fixture).into(),
            "--reads".into(),
            "yes".into(),
        ] {
            args.push(format!("--{kind}-arg").into());
            args.push(a);
        }
        args.push(format!("--{kind}").into());
        args.push(stand_in.clone().into());
    }
    args.extend(["--cred-dir".into(), folder.join("credentials").into()]);
    Ok(args)
}

fn open_scene(binary: &Path) -> Result<Scene, String> {
    match catch_unwind(AssertUnwindSafe(|| -> Result<Scene, String> {
        let desk = Desk::new();
        let work = desk.folder.join("work");
        std::fs::create_dir_all(work.join("src")).map_err(|e| e.to_string())?;
        std::fs::set_permissions(&work, std::fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
        std::fs::write(work.join("plan.md"), "# Plan\n\n1. first step\n2. second step\n").map_err(|e| e.to_string())?;
        std::fs::write(work.join("src/a.rs"), "fn main() {}\n".repeat(20)).map_err(|e| e.to_string())?;
        let args = demo_program_args(&desk.folder)?;
        desk.host_of(binary, 0, &args);
        let mut conn = desk.conn();
        let claude_acct = accounts::account(&mut conn, "claude", "Sample");
        let codex_acct = accounts::account(&mut conn, "codex", "Sample");
        let mut sessions = BTreeMap::new();
        for (name, words) in WORDS {
            let kind = name.split('-').next().unwrap();
            let mut req = json!({"op": "session.create", "kind": kind, "cwd": work.to_str().unwrap(), "name": name, "mode": "auto"});
            if kind == "claude" {
                req["account"] = json!(&claude_acct);
            } else if kind == "codex" {
                req["account"] = json!(&codex_acct);
            }
            let made = conn.call(req);
            if made["ok"] != 1 {
                return Err(format!("no sample conversation {name}: {made}"));
            }
            let sid = made["session"].as_str().ok_or_else(|| format!("missing session id for {name}"))?.to_string();
            conn.ok(json!({"op": "input", "session": &sid, "generation": &made["generation"], "request_id": format!("demo-{name}"), "text": words}));
            sessions.insert(name.to_string(), sid);
        }
        drop(conn);
        let window = desk.open_with(binary);
        one_step(&window, &sessions, &json!({"tab": "claude-work"}))?;
        Ok(Scene { window, _desk: desk, sessions })
    })) {
        Ok(res) => res,
        Err(payload) => Err(panic_text(payload)),
    }
}

fn one_step(window: &Window, sessions: &BTreeMap<String, String>, step: &Value) -> Result<Option<Value>, String> {
    let map = step.as_object().ok_or_else(|| format!("not a step: {step}"))?;
    if let Some(tab) = map.get("tab").and_then(Value::as_str) {
        let sid = sessions.get(tab).ok_or_else(|| format!("unknown tab: {tab}"))?;
        if window.ui()["selected"].as_str() != Some(sid.as_str()) {
            window.click(window.tab_body(sid));
        }
        Ok(None)
    } else if let Some(pt) = map.get("click").and_then(Value::as_array) {
        let (x, y) = (pt.first().and_then(Value::as_f64).ok_or("bad click x")?, pt.get(1).and_then(Value::as_f64).ok_or("bad click y")?);
        let button = map.get("button").and_then(Value::as_u64).unwrap_or(1) as u8;
        window.clicks((x, y), button, 1);
        Ok(None)
    } else if let Some(pt) = map.get("hover").and_then(Value::as_array) {
        let (x, y) = (pt.first().and_then(Value::as_f64).ok_or("bad hover x")?, pt.get(1).and_then(Value::as_f64).ok_or("bad hover y")?);
        window.point((x, y));
        Ok(None)
    } else if let Some(key) = map.get("key").and_then(Value::as_str) {
        window.key(key);
        Ok(None)
    } else if let Some(text) = map.get("type").and_then(Value::as_str) {
        window.type_text(text);
        Ok(None)
    } else if let Some(pair) = map.get("send").and_then(Value::as_array) {
        let (name, words) = (pair.first().and_then(Value::as_str).ok_or("bad send name")?, pair.get(1).and_then(Value::as_str).ok_or("bad send words")?);
        let sid = sessions.get(name).ok_or_else(|| format!("unknown session: {name}"))?;
        let mut conn = window.conn();
        let now = conn.session(sid);
        let rid = format!("demo-send-{}", SEND_SEQ.fetch_add(1, Ordering::Relaxed));
        conn.ok(json!({"op": "input", "session": sid, "generation": &now["generation"], "request_id": rid, "text": words}));
        window.settle(window.frames(), 1500);
        Ok(None)
    } else if let Some(look) = map.get("look") {
        let place = window.state().join("look.json");
        let before = window.ui()["look"]["read"].clone();
        let part = place.with_extension("new");
        std::fs::write(&part, look.to_string()).map_err(|e| e.to_string())?;
        std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
        std::fs::rename(&part, &place).map_err(|e| e.to_string())?;
        let end = Instant::now() + Duration::from_secs(10);
        let now = loop {
            let cur = window.ui()["look"].clone();
            if cur["read"] != before {
                break cur;
            }
            if Instant::now() >= end {
                return Err("the window did not take up the look".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        window.settle(window.frames(), 500);
        if let Some(trouble) = now["trouble"].as_str().filter(|s| !s.is_empty()) {
            return Err(trouble.to_string());
        }
        Ok(None)
    } else if let Some(path) = map.get("ui").and_then(Value::as_str) {
        let mut cur = window.ui();
        for part in path.split('.').filter(|s| !s.is_empty()) {
            cur = if let Some(arr) = cur.as_array() {
                let idx: usize = part.parse().map_err(|_| format!("bad index {part}"))?;
                arr.get(idx).cloned().ok_or_else(|| format!("index out of range {idx}"))?
            } else {
                cur.get(part).cloned().ok_or_else(|| format!("missing key {part}"))?
            };
        }
        Ok(Some(cur))
    } else {
        Err(format!("not a step: {step}"))
    }
}

fn try_step(window: &Window, sessions: &BTreeMap<String, String>, step: &Value) -> Result<Option<Value>, String> {
    match catch_unwind(AssertUnwindSafe(|| one_step(window, sessions, step))) {
        Ok(res) => res,
        Err(payload) => Err(panic_text(payload)),
    }
}

fn stamp_of(binary: &Path) -> Option<(u64, i64, i64)> {
    let m = std::fs::metadata(binary).ok()?;
    Some((m.ino(), m.mtime(), m.mtime_nsec()))
}

enum Next {
    Build,
    Again,
    Stop,
    Fail(String),
}

fn spawn_watch(binary: &Path) -> Proc {
    let mut cmd = Command::new(binary);
    cmd.args(["wait", "change"]).arg(binary).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    Proc::start(cmd)
}

fn ask(folder: &Path, step: &Value) -> Result<Value, String> {
    let mut stream = UnixStream::connect(folder.join("demo.sock")).map_err(|e| e.to_string())?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    stream.write_all(format!("{step}\n").as_bytes()).map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).map_err(|e| e.to_string())?;
    serde_json::from_str(&line).map_err(|e| e.to_string())
}

fn answer_guest(
    mut guest: UnixStream, folder: &Path, window: &Window, sessions: &BTreeMap<String, String>, shown: &Shown, steps: &mut Vec<Value>, version: &str,
) -> Option<Next> {
    let _ = guest.set_read_timeout(Some(Duration::from_secs(10)));
    let mut line = String::new();
    let read_ok = BufReader::new(&guest).read_line(&mut line).is_ok();
    let mut word = None;
    let reply = if !read_ok {
        json!({"ok": 0, "why": "read failed"})
    } else {
        match serde_json::from_str::<Value>(&line) {
            Err(e) => json!({"ok": 0, "why": e.to_string()}),
            Ok(step) => {
                if step["stop"] == true {
                    word = Some(Next::Stop);
                    json!({"ok": 1})
                } else if step["again"] == true {
                    steps.clear();
                    word = Some(Next::Again);
                    json!({"ok": 1})
                } else if let Some(dest) = step["png"].as_str() {
                    match std::fs::read(folder.join("now.png")).and_then(|bytes| std::fs::write(dest, bytes)) {
                        Ok(()) => json!({"ok": 1}),
                        Err(e) => json!({"ok": 0, "why": e.to_string()}),
                    }
                } else {
                    match try_step(window, sessions, &step) {
                        Ok(Some(said)) => json!({"ok": 1, "said": said}),
                        Ok(None) => match shown.put(window, version) {
                            Ok(picture) => {
                                steps.push(step);
                                json!({"ok": 1, "picture": picture})
                            }
                            Err(why) => {
                                word = Some(Next::Fail(why.clone()));
                                json!({"ok": 0, "why": why})
                            }
                        },
                        Err(why) => {
                            if window.frames() == 0 {
                                word = Some(Next::Fail(why.clone()));
                            }
                            json!({"ok": 0, "why": why})
                        }
                    }
                }
            }
        }
    };
    let _ = guest.write_all(format!("{reply}\n").as_bytes());
    word
}

fn run_demo_inner(binary: PathBuf, folder: PathBuf, port: u16) -> Result<i32, String> {
    if ask(&folder, &json!({"ui": "frame.frames"})).is_ok() {
        println!("a demo runs already");
        return Ok(1);
    }
    install_signal_handlers();
    let door = DoorGuard::bind(&folder)?;
    let shown = Shown::new(folder.clone());
    let server = PageServer::start(shown.clone(), port)?;
    println!("http://127.0.0.1:{}/", server.port);
    let _ = std::io::stdout().flush();

    let mut steps: Vec<Value> = Vec::new();
    while !STOP.load(Ordering::Relaxed) {
        let began = Instant::now();
        let stamp = stamp_of(&binary);
        let scene = open_scene(&binary)?;
        if STOP.load(Ordering::Relaxed) {
            break;
        }
        let mut kept = Vec::new();
        for step in std::mem::take(&mut steps) {
            match try_step(&scene.window, &scene.sessions, &step) {
                Ok(_) => kept.push(step),
                Err(why) => {
                    println!("left out {step}: {why}");
                    let _ = std::io::stdout().flush();
                }
            }
        }
        steps = kept;
        let version = Command::new(&binary).arg("--version").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
        let picture = shown.put(&scene.window, &version)?;
        let secs = (began.elapsed().as_secs_f64() * 10.0).round() / 10.0;
        println!("{}", json!({"picture": picture, "of": version, "seconds": secs}));
        let _ = std::io::stdout().flush();

        let mut watch = spawn_watch(&binary);
        let mut drawn = scene.window.frames();
        let next = loop {
            if STOP.load(Ordering::Relaxed) {
                break Next::Stop;
            }
            let cur_stamp = stamp_of(&binary);
            if cur_stamp.is_some() && cur_stamp != stamp {
                break Next::Build;
            }
            let watch_fd = watch.0.stdout.as_ref().map(|s| s.as_raw_fd()).unwrap_or(-1);
            let mut pfds = [
                libc::pollfd { fd: door.listener().as_raw_fd(), events: libc::POLLIN, revents: 0 },
                libc::pollfd { fd: watch_fd, events: libc::POLLIN, revents: 0 },
            ];
            // SAFETY: valid pollfd array of length 2.
            let rc = unsafe { libc::poll(pfds.as_mut_ptr(), 2, 1000) };
            if STOP.load(Ordering::Relaxed) {
                break Next::Stop;
            }
            if rc > 0 && pfds[1].revents != 0 {
                let _ = watch.ends_within(Duration::from_secs(2));
                while stamp_of(&binary).is_none() && !STOP.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(50));
                }
                watch = spawn_watch(&binary);
            }
            if rc > 0 && pfds[0].revents & libc::POLLIN != 0 {
                if let Ok((guest, _)) = door.listener().accept() {
                    if let Some(word) = answer_guest(guest, &folder, &scene.window, &scene.sessions, &shown, &mut steps, &version) {
                        break word;
                    }
                }
            }
            let now_frames = scene.window.frames();
            if rc == 0 && now_frames != drawn {
                drawn = now_frames;
                if let Err(why) = shown.put(&scene.window, &version) {
                    break Next::Fail(why);
                }
            }
        };
        drop(watch);
        drop(scene);
        match next {
            Next::Stop => break,
            Next::Fail(why) => return Err(why),
            Next::Build | Next::Again => {}
        }
    }
    Ok(0)
}

fn run_demo(binary: PathBuf, folder: PathBuf, port: u16) -> i32 {
    match catch_unwind(AssertUnwindSafe(|| run_demo_inner(binary, folder, port))) {
        Ok(Ok(code)) => code,
        Ok(Err(why)) => {
            eprintln!("lico-demo: {why}");
            1
        }
        Err(payload) => {
            eprintln!("lico-demo: {}", panic_text(payload));
            1
        }
    }
}

fn main() {
    let mut binary: Option<PathBuf> = None;
    let mut folder: Option<PathBuf> = None;
    let mut port = DEFAULT_PORT;
    let mut pos = Vec::new();
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--binary" => binary = Some(PathBuf::from(it.next().expect("--binary needs a path"))),
            "--folder" => folder = Some(PathBuf::from(it.next().expect("--folder needs a path"))),
            "--port" => port = it.next().expect("--port needs a number").parse().expect("invalid port"),
            other => pos.push(other.to_string()),
        }
    }
    let Some(what) = pos.first().map(String::as_str) else {
        eprintln!("usage: lico-demo <run|do|stop> [STEP...] [--binary PATH] [--folder PATH] [--port N]");
        std::process::exit(1);
    };
    let folder = folder.unwrap_or_else(|| repo().join("private/demo"));
    let code = match what {
        "run" => {
            let binary = binary.unwrap_or_else(|| build().join("lico"));
            run_demo(binary.canonicalize().unwrap_or(binary), folder, port)
        }
        "do" | "stop" => {
            let steps: Result<Vec<Value>, _> = if what == "stop" {
                Ok(vec![json!({"stop": true})])
            } else {
                pos[1..].iter().map(|s| serde_json::from_str(s)).collect()
            };
            match steps {
                Err(e) => {
                    eprintln!("invalid JSON step: {e}");
                    1
                }
                Ok(steps) => {
                    let mut rc = 0;
                    for step in steps {
                        match ask(&folder, &step) {
                            Ok(reply) => {
                                println!("{reply}");
                                if reply["ok"] != 1 {
                                    rc = 1;
                                    break;
                                }
                            }
                            Err(e) => {
                                eprintln!("{e}");
                                rc = 1;
                                break;
                            }
                        }
                    }
                    rc
                }
            }
        }
        other => {
            eprintln!("unknown subcommand {other}");
            1
        }
    };
    std::process::exit(code);
}

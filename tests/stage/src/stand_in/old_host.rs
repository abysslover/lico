//! `old-host --socket PATH`: a host this source cannot start any more: one from before `host.stop`, or one that does not know a request. Every operation but `status` and `account.list` is
//! refused with the word in FAKE_HOST_ERROR (`unknown_op` when it is not set). It prints a line with its pid when it listens, as the real host.
//!
//! FAKE_HOST_BUILD       the build its status names (`none`, the default: it names none, as the hosts before builds had names)
//! FAKE_HOST_CHILD       a file: a long sleep in a group of its own is started, a provider that outlives its host, and its pid written there
//! FAKE_HOST_PROVIDER    a file: a provider as the real old build started it, which the kernel ends with the host, and a helper of it that stays in its group; both pids are written there
//! FAKE_HOST_STOP        what `host.stop` does: `exit` answers and ends at once, as the real host; `die` ends without an answer; `linger` closes the connection without an answer and for one more
//!                       second listens and says nothing (a host that was told to end, before the kernel closed its socket); `handover` answers, starts a successor of the build in
//!                       FAKE_HOST_SUCCESSOR on the same socket and ends when that listens, so that the socket is never without a listener
//! FAKE_HOST_LIFETIME    it ends after so many seconds

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::process::{exit, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static DYING: AtomicBool = AtomicBool::new(false);

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

fn ends_after(long: Duration, with: i32) {
    std::thread::spawn(move || {
        std::thread::sleep(long);
        exit(with);
    });
}

pub fn run(args: &[String]) {
    let path = args.iter().position(|a| a == "--socket").and_then(|at| args.get(at + 1)).expect("--socket PATH").clone();
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    if let Some(seconds) = var("FAKE_HOST_LIFETIME") {
        ends_after(Duration::from_secs_f64(seconds.parse().unwrap()), 0);
    }
    if let Some(file) = var("FAKE_HOST_CHILD") {
        let child = Command::new("sleep").arg("300").process_group(0).spawn().unwrap();
        std::fs::write(file, child.id().to_string()).unwrap();
    }
    if let Some(file) = var("FAKE_HOST_PROVIDER") {
        let mut provider = Command::new(std::env::current_exe().unwrap());
        provider.args(["old-provider", &file]).process_group(0);
        // SAFETY: the call is allowed between fork and exec; this thread is the one that lasts as long as the host.
        unsafe {
            provider.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                Ok(())
            });
        }
        provider.spawn().unwrap();
    }
    println!("{}", json!({"pid": std::process::id()}));
    for stream in listener.incoming().flatten() {
        let path = path.clone();
        std::thread::spawn(move || serve(stream, &path));
    }
}

/// `old-provider FILE`: a provider with a helper in its own group.
pub fn provider(args: &[String]) {
    let helper = Command::new("sleep").arg("300").spawn().unwrap();
    std::fs::write(&args[0], format!("{} {}", std::process::id(), helper.id())).unwrap();
    std::thread::sleep(Duration::from_secs(300));
}

fn serve(stream: UnixStream, path: &str) {
    let mut out = stream.try_clone().unwrap();
    for line in BufReader::new(stream).lines().map_while(Result::ok) {
        if DYING.load(Ordering::SeqCst) {
            continue; // it still listens and says nothing more
        }
        let Ok(request) = serde_json::from_str::<Value>(&line) else { return };
        let mut said = |reply: Value| writeln!(out, "{reply}").is_ok();
        if request["op"] == "host.stop" {
            let stopping = json!({"v": 1, "ok": 1, "id": request["id"], "stopping": true});
            match var("FAKE_HOST_STOP").as_deref() {
                Some("linger") => {
                    DYING.store(true, Ordering::SeqCst);
                    ends_after(Duration::from_secs(1), 1);
                    let _ = out.shutdown(std::net::Shutdown::Both);
                    return;
                }
                Some("die") => exit(1),
                Some("exit") => {
                    said(stopping);
                    exit(0); // the kernel ends the provider, not its helper
                }
                Some("handover") => {
                    said(stopping);
                    let mut next = Command::new(std::env::current_exe().unwrap());
                    next.args(["old-host", "--socket", path]).env("FAKE_HOST_BUILD", var("FAKE_HOST_SUCCESSOR").unwrap()).env("FAKE_HOST_STOP", "").stdout(Stdio::piped());
                    let mut next = next.spawn().unwrap();
                    BufReader::new(next.stdout.take().unwrap()).read_line(&mut String::new()).unwrap(); // it listens now, at the same path
                    exit(0);
                }
                _ => {}
            }
        }
        if !said(answer(&request)) {
            return;
        }
    }
}

fn answer(request: &Value) -> Value {
    let mut reply = match request["op"].as_str() {
        Some("status") => json!({"v": 1, "ok": 1, "pid": std::process::id(), "logins_running": 0, "sessions": []}),
        Some("account.list") => json!({"v": 1, "ok": 1, "accounts": [{"account": "acc1", "provider": "codex", "label": "Work", "default": true}]}),
        _ => json!({"v": 1, "ok": 0, "error": var("FAKE_HOST_ERROR").unwrap_or("unknown_op".into())}),
    };
    if let Some(id) = request.get("id") {
        reply["id"] = id.clone();
    }
    if let Some(build) = var("FAKE_HOST_BUILD").filter(|b| b != "none" && request["op"] == "status") {
        reply["build"] = build.into();
    }
    reply
}

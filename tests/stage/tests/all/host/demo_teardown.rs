//! The demo window goes over to each new build with the same view, turns bad or panicking steps into answers, needs no build for `do`/`stop`/`run --binary`,
//! preserves existing folder modes, and leaves no process, display, runtime folder, HTTP server or socket behind on stop or failure (M31-P19, M33-P42).

use lico_stage::{build, http, proc, Folder, Proc};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn sibling_bin(name: &str) -> PathBuf {
    std::env::current_exe()
        .unwrap()
        .ancestors()
        .skip(1)
        .map(|p| p.join(name))
        .find(|p| p.exists())
        .unwrap_or_else(|| panic!("{name} is built with the tests"))
}

fn demo_bin() -> PathBuf {
    sibling_bin("lico-demo")
}

fn demo_ask(folder: &Path, step: &Value) -> Value {
    let mut stream = UnixStream::connect(folder.join("demo.sock")).expect("connect demo.sock");
    stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    stream.write_all(format!("{step}\n").as_bytes()).unwrap();
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).unwrap();
    serde_json::from_str(&line).unwrap_or_else(|e| panic!("bad JSON from demo.sock: {e} ({line:?})"))
}

fn line_reader(pipe: std::process::ChildStdout) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(pipe).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    rx
}

#[track_caller]
fn next_line(rx: &mpsc::Receiver<String>, upto: Duration) -> String {
    rx.recv_timeout(upto).unwrap_or_else(|e| panic!("no line from lico-demo within {upto:?}: {e}"))
}

fn parse_port(address: &str) -> u16 {
    let rest = address.strip_prefix("http://127.0.0.1:").and_then(|s| s.strip_suffix('/')).unwrap_or_else(|| panic!("unexpected demo address: {address:?}"));
    rest.parse().unwrap_or_else(|e| panic!("bad port in {address:?}: {e}"))
}

fn mode_of(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// Every `/proc/<pid>` entry (even if zombie) whose command line contains `needle`.
fn proc_entries_matching(needle: &[u8]) -> Vec<i32> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|s| s.parse::<i32>().ok()) else { continue };
        let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else { continue };
        if cmdline.windows(needle.len()).any(|w| w == needle) {
            found.push(pid);
        }
    }
    found
}

fn gui_pid_of(program: &Path) -> i32 {
    let pids: Vec<i32> = proc_entries_matching(program.as_os_str().as_encoded_bytes())
        .into_iter()
        .filter(|pid| std::fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|c| c.split(|b| *b == 0).any(|arg| arg == b"gui")))
        .collect();
    assert_eq!(pids.len(), 1, "expected exactly 1 gui process for {}: {pids:?}", program.display());
    pids[0]
}

fn desk_dirs_of(pid: i32) -> (PathBuf, PathBuf) {
    let env = proc::environ(pid);
    let runtime = PathBuf::from(env.get("XDG_RUNTIME_DIR").expect("XDG_RUNTIME_DIR"));
    let state = PathBuf::from(env.get("XDG_STATE_HOME").expect("XDG_STATE_HOME"));
    let root = state.parent().expect("desk root folder").to_path_buf();
    (runtime, root)
}

fn xvfb_for_display(display: &str) -> Vec<i32> {
    proc_entries_matching(b"Xvfb")
        .into_iter()
        .filter(|pid| std::fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|c| c.split(|b| *b == 0).any(|arg| arg == display.as_bytes())))
        .collect()
}

/// Ensures any leaked child processes matching `needles` are cleaned up even if an assertion fails.
struct StrayReaper(Vec<Vec<u8>>);

impl Drop for StrayReaper {
    fn drop(&mut self) {
        for needle in &self.0 {
            for pid in proc_entries_matching(needle) {
                if !proc::ended(pid) {
                    proc::signal(pid, libc::SIGKILL);
                }
            }
        }
    }
}

#[test]
fn the_demo_window_goes_over_to_a_new_build_with_the_same_view_and_leaves_nothing_when_it_is_told_to_end() {
    let folder = Folder::new();
    let program = folder.join("lico");
    lico_testkit::copied(&build().join("lico"), &program);
    let _reaper = StrayReaper(vec![program.as_os_str().as_encoded_bytes().to_vec()]);

    let mut cmd = Command::new(demo_bin());
    cmd.args(["run", "--binary"]).arg(&program).arg("--folder").arg(folder.path()).args(["--port", "0"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut demo = Proc::start(cmd);
    let lines = line_reader(demo.0.stdout.take().unwrap());

    let address = next_line(&lines, Duration::from_secs(15));
    let port = parse_port(address.trim());
    let first: Value = serde_json::from_str(&next_line(&lines, Duration::from_secs(30))).unwrap();
    assert!(first["picture"].as_u64().unwrap_or(0) >= 1, "{first}");
    let first_gui = gui_pid_of(&program);
    let (first_runtime, first_root) = desk_dirs_of(first_gui);

    assert_eq!(demo_ask(folder.path(), &json!({"key": "ctrl+n"}))["ok"], 1);
    assert_eq!(demo_ask(folder.path(), &json!({"ui": "panel.title"}))["said"], "New session");

    let bad_tab = demo_ask(folder.path(), &json!({"tab": "no such"}));
    assert!(bad_tab["ok"] == 0 && !bad_tab["why"].as_str().unwrap_or("").is_empty(), "a step that cannot be done is an answer and not the end: {bad_tab}");
    let bad_key = demo_ask(folder.path(), &json!({"key": "NoSuchKey"}));
    assert!(bad_key["ok"] == 0 && !bad_key["why"].as_str().unwrap_or("").is_empty(), "an unknown key is an answer and not the end: {bad_key}");
    let bad_send = demo_ask(folder.path(), &json!({"send": ["no-such", "hi"]}));
    assert!(bad_send["ok"] == 0 && !bad_send["why"].as_str().unwrap_or("").is_empty(), "unknown send session is an answer: {bad_send}");
    // real refused send: crash claude-work, then send to the exited session
    assert_eq!(demo_ask(folder.path(), &json!({"send": ["claude-work", "crash"]}))["ok"], 1);
    let end = Instant::now() + Duration::from_secs(10);
    let refused_send = loop {
        let ans = demo_ask(folder.path(), &json!({"send": ["claude-work", "after-crash"]}));
        if ans["ok"] == 0 {
            break ans;
        }
        assert!(Instant::now() < end, "crashed session kept accepting input: {ans}");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(!refused_send["why"].as_str().unwrap_or("").is_empty(), "refused send has a reason: {refused_send}");
    assert_eq!(demo_ask(folder.path(), &json!({"ui": "panel.title"}))["said"], "New session", "demo stayed alive after refused steps");

    assert_eq!(demo_ask(folder.path(), &json!({"look": {"colors": {"#101418": "#123456"}, "line_gap": 3}}))["ok"], 1, "M31-P20: a look without a build");
    assert_eq!(demo_ask(folder.path(), &json!({"ui": "look.line_gap"}))["said"], 3);
    let bad_look = demo_ask(folder.path(), &json!({"look": {"line_gap": 99}}));
    assert!(bad_look["ok"] == 0 && bad_look.to_string().contains("line_gap"), "{bad_look}");
    assert_eq!(demo_ask(folder.path(), &json!({"ui": "look.line_gap"}))["said"], 3, "a bad file changes nothing");

    let replacement = folder.join("new");
    lico_testkit::copied(&build().join("lico"), &replacement);
    std::fs::rename(&replacement, &program).unwrap();

    let second: Value = serde_json::from_str(&next_line(&lines, Duration::from_secs(30))).unwrap();
    assert!(second["picture"].as_u64() > first["picture"].as_u64(), "first={first} second={second}");
    assert!(!Path::new(&format!("/proc/{first_gui}")).exists(), "old gui {first_gui} stayed alive across rebuild");
    assert!(!first_runtime.exists() && !first_root.exists(), "old scene folders left behind after rebuild");
    let second_gui = gui_pid_of(&program);
    let second_display = proc::environ(second_gui).get("DISPLAY").cloned().expect("DISPLAY");
    let (second_runtime, second_root) = desk_dirs_of(second_gui);

    assert_eq!(demo_ask(folder.path(), &json!({"ui": "panel.title"}))["said"], "New session");
    assert_eq!(demo_ask(folder.path(), &json!({"ui": "look.line_gap"}))["said"], 3, "the look goes over to the new build");

    let next_ans = http::ask(port, http::Ask { method: "GET", path: "/next?after=0", ..Default::default() });
    assert_eq!(next_ans.status, 200, "{next_ans:?}");
    assert_eq!(next_ans.json()["said"], second["of"]);
    let png_ans = http::ask(port, http::Ask { method: "GET", path: "/now.png", ..Default::default() });
    assert_eq!(png_ans.status, 200, "{png_ans:?}");
    assert!(png_ans.body.starts_with(b"\x89PNG\r\n\x1a\n"), "now.png did not start with PNG signature");

    proc::signal(demo.pid(), libc::SIGTERM);
    let status = demo.ends_within(Duration::from_secs(15)).expect("lico-demo did not stop within 15s of SIGTERM");
    assert_eq!(status.code(), Some(0), "lico-demo exit status: {status:?}");
    assert!(!folder.join("demo.sock").exists(), "demo.sock was left behind after SIGTERM");
    assert!(!second_runtime.exists() && !second_root.exists(), "scene folders left behind after SIGTERM");
    assert!(xvfb_for_display(&second_display).is_empty(), "Xvfb for {second_display} left behind after SIGTERM");
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err(), "HTTP page server port {port} stayed open after SIGTERM");
    let left = proc_entries_matching(program.as_os_str().as_encoded_bytes());
    assert!(left.is_empty(), "a program of the demo is still there: {left:?}");
}

#[test]
fn the_demo_leaves_out_a_failing_step_on_rebuild_replay_and_keeps_going() {
    let folder = Folder::new();
    let real_lico = build().join("lico");
    let real_stand_in = sibling_bin("lico-stand-in");
    let program = folder.join("lico");
    lico_testkit::copied(&real_lico, &program);

    // Build-2 stand-in wrapper turns claude-work's initial prompt into `crash` and closes stdin, so replay of a later `send` fails with a host refusal.
    let claude_crash = folder.join("claude-crash");
    let claude_script = format!(
        concat!(
            "#!/bin/sh\n",
            "case \"$*\" in\n",
            "  *--input-format*)\n",
            "    (while IFS= read -r line; do\n",
            "       case \"$line\" in\n",
            "         *\"What changed today?\"*) printf '%s\\n' '{{\"type\":\"user\",\"message\":{{\"role\":\"user\",\"content\":[{{\"type\":\"text\",\"text\":\"crash\"}}]}}}}'; exit 0 ;;\n",
            "         *) printf '%s\\n' \"$line\" ;;\n",
            "       esac\n",
            "     done) | exec \"{0}\" \"$@\" ;;\n",
            "  *) exec \"{0}\" \"$@\" ;;\n",
            "esac\n"
        ),
        real_stand_in.display(),
    );
    lico_testkit::stand_in(&claude_crash, &claude_script);
    let build2 = folder.join("lico-build2");
    let build2_script = format!(
        "#!/bin/sh\nif [ \"$1\" = \"host\" ]; then\n  exec \"{}\" \"$@\" --claude \"{}\"\nfi\nexec \"{}\" \"$@\"\n",
        real_lico.display(),
        claude_crash.display(),
        real_lico.display(),
    );
    lico_testkit::stand_in(&build2, &build2_script);
    let _reaper = StrayReaper(vec![program.as_os_str().as_encoded_bytes().to_vec(), claude_crash.as_os_str().as_encoded_bytes().to_vec()]);

    let mut cmd = Command::new(demo_bin());
    cmd.args(["run", "--binary"]).arg(&program).arg("--folder").arg(folder.path()).args(["--port", "0"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut demo = Proc::start(cmd);
    let lines = line_reader(demo.0.stdout.take().unwrap());

    let address = next_line(&lines, Duration::from_secs(15));
    let port = parse_port(address.trim());
    let first: Value = serde_json::from_str(&next_line(&lines, Duration::from_secs(30))).unwrap();
    assert!(first["picture"].as_u64().unwrap_or(0) >= 1, "{first}");

    // Order matters: `send` succeeds on build 1, fails on build 2; `ctrl+n` and `look` after it must still replay cleanly.
    assert_eq!(demo_ask(folder.path(), &json!({"send": ["claude-work", "turn-two"]}))["ok"], 1);
    assert_eq!(demo_ask(folder.path(), &json!({"key": "ctrl+n"}))["ok"], 1);
    assert_eq!(demo_ask(folder.path(), &json!({"look": {"colors": {"#101418": "#123456"}, "line_gap": 3}}))["ok"], 1);

    std::fs::rename(&build2, &program).unwrap();

    let mut left_out = Vec::new();
    let second: Value = loop {
        let line = next_line(&lines, Duration::from_secs(30));
        if line.starts_with("left out ") {
            left_out.push(line);
        } else if line.starts_with('{') {
            break serde_json::from_str(&line).unwrap();
        }
    };
    assert!(left_out.iter().any(|l| l.contains("turn-two")), "expected 'left out' line for failing replayed step, got {left_out:?}");
    assert!(second["picture"].as_u64() > first["picture"].as_u64(), "first={first} second={second}");
    assert_eq!(demo_ask(folder.path(), &json!({"ui": "panel.title"}))["said"], "New session", "steps after failed replay step still ran");
    assert_eq!(demo_ask(folder.path(), &json!({"ui": "look.line_gap"}))["said"], 3);

    proc::signal(demo.pid(), libc::SIGTERM);
    let status = demo.ends_within(Duration::from_secs(15)).expect("lico-demo did not stop after replay test");
    assert_eq!(status.code(), Some(0), "exit status: {status:?}");
    assert!(!folder.join("demo.sock").exists());
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
    assert!(proc_entries_matching(program.as_os_str().as_encoded_bytes()).is_empty());
}

#[test]
fn the_demo_do_stop_and_run_binary_need_no_build_and_preserve_existing_folder_mode() {
    let folder = Folder::new();
    let program = folder.join("lico");
    lico_testkit::copied(&build().join("lico"), &program);
    let empty_build = folder.folder("empty-build");
    let existing = folder.folder("existing-755");
    std::fs::set_permissions(&existing, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(mode_of(&existing), 0o755);
    let _reaper = StrayReaper(vec![program.as_os_str().as_encoded_bytes().to_vec()]);

    let mut run_cmd = Command::new(demo_bin());
    run_cmd
        .args(["run", "--binary"])
        .arg(&program)
        .arg("--folder")
        .arg(&existing)
        .args(["--port", "0"])
        .env("LICO_BUILD_ROOT", &empty_build)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut demo = Proc::start(run_cmd);
    let lines = line_reader(demo.0.stdout.take().unwrap());

    let address = next_line(&lines, Duration::from_secs(15));
    let port = parse_port(address.trim());
    let first: Value = serde_json::from_str(&next_line(&lines, Duration::from_secs(30))).unwrap();
    assert!(first["picture"].as_u64().unwrap_or(0) >= 1, "{first}");
    assert_eq!(mode_of(&existing), 0o755, "run --folder must not change the mode of an existing folder");

    let do_out = proc::run(
        Command::new(demo_bin()).args(["do", r#"{"key":"ctrl+n"}"#, r#"{"ui":"panel.title"}"#, "--folder"]).arg(&existing).env("LICO_BUILD_ROOT", &empty_build).stdin(Stdio::null()),
        Duration::from_secs(20),
    );
    assert!(do_out.status.success(), "do failed without a build: {do_out:?}");
    let do_stdout = String::from_utf8(do_out.stdout).unwrap();
    assert!(do_stdout.contains("New session"), "do stdout: {do_stdout:?}");

    let stop_out = proc::run(Command::new(demo_bin()).args(["stop", "--folder"]).arg(&existing).env("LICO_BUILD_ROOT", &empty_build).stdin(Stdio::null()), Duration::from_secs(15));
    assert!(stop_out.status.success(), "stop failed without a build: {stop_out:?}");
    let status = demo.ends_within(Duration::from_secs(15)).expect("lico-demo did not stop after `stop`");
    assert_eq!(status.code(), Some(0), "exit status: {status:?}");
    assert!(!existing.join("demo.sock").exists());
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
    assert!(proc_entries_matching(program.as_os_str().as_encoded_bytes()).is_empty());

    // When the folder does not exist yet, `run --folder` creates it with mode 0700.
    let fresh = folder.join("fresh-700");
    assert!(!fresh.exists());
    let mut fresh_cmd = Command::new(demo_bin());
    fresh_cmd
        .args(["run", "--binary"])
        .arg(&program)
        .arg("--folder")
        .arg(&fresh)
        .args(["--port", "0"])
        .env("LICO_BUILD_ROOT", &empty_build)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut fresh_demo = Proc::start(fresh_cmd);
    let fresh_lines = line_reader(fresh_demo.0.stdout.take().unwrap());
    let _ = next_line(&fresh_lines, Duration::from_secs(15));
    let _ = next_line(&fresh_lines, Duration::from_secs(30));
    assert_eq!(mode_of(&fresh), 0o700, "newly created demo folder must be 0700");
    proc::signal(fresh_demo.pid(), libc::SIGTERM);
    assert_eq!(fresh_demo.ends_within(Duration::from_secs(15)).and_then(|s| s.code()), Some(0));
    assert!(!fresh.join("demo.sock").exists());
}

#[test]
fn the_demo_tears_down_host_display_server_and_socket_when_startup_fails() {
    let folder = Folder::new();
    let real_lico = build().join("lico");
    let wrapper = folder.join("lico-fail-gui");
    let info_file = folder.join("host.info");
    let script = format!(
        "#!/bin/sh\nif [ \"$1\" = \"host\" ]; then\n  printf '%s\\n%s\\n%s\\n%s\\n' \"$$\" \"$DISPLAY\" \"$XDG_RUNTIME_DIR\" \"$XDG_STATE_HOME\" > \"{}\"\n  exec \"{}\" \"$@\"\nfi\nexit 1\n",
        info_file.display(),
        real_lico.display(),
    );
    lico_testkit::stand_in(&wrapper, &script);
    let _reaper = StrayReaper(vec![wrapper.as_os_str().as_encoded_bytes().to_vec()]);

    let mut cmd = Command::new(demo_bin());
    cmd.args(["run", "--binary"]).arg(&wrapper).arg("--folder").arg(folder.path()).args(["--port", "0"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut demo = Proc::start(cmd);
    let lines = line_reader(demo.0.stdout.take().unwrap());

    let address = next_line(&lines, Duration::from_secs(15));
    let port = parse_port(address.trim());

    let status = demo.ends_within(Duration::from_secs(20)).expect("lico-demo did not exit after startup failure");
    assert!(!status.success(), "expected non-zero exit when gui startup fails: {status:?}");

    let info = std::fs::read_to_string(&info_file).expect("host started before gui failure");
    let parts: Vec<&str> = info.lines().collect();
    assert_eq!(parts.len(), 4, "host info: {info:?}");
    let host_pid: i32 = parts[0].parse().unwrap();
    let display = parts[1];
    let runtime_dir = PathBuf::from(parts[2]);
    let desk_root = PathBuf::from(parts[3]).parent().unwrap().to_path_buf();

    assert!(!Path::new(&format!("/proc/{host_pid}")).exists(), "real lico host PID {host_pid} still exists in /proc after demo failure");
    assert!(proc_entries_matching(wrapper.as_os_str().as_encoded_bytes()).is_empty(), "wrapper processes left behind");
    assert!(xvfb_for_display(display).is_empty(), "Xvfb for {display} left behind");
    assert!(!runtime_dir.exists() && !desk_root.exists(), "scene folders left behind after startup failure: {runtime_dir:?} {desk_root:?}");
    assert!(!folder.join("demo.sock").exists(), "demo.sock was left behind after startup failure");
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err(), "HTTP page server port {port} stayed open after startup failure");
}

#[test]
fn the_demo_tears_down_everything_when_the_window_dies_before_a_step() {
    let folder = Folder::new();
    let program = folder.join("lico");
    lico_testkit::copied(&build().join("lico"), &program);
    let _reaper = StrayReaper(vec![program.as_os_str().as_encoded_bytes().to_vec()]);

    let mut cmd = Command::new(demo_bin());
    cmd.args(["run", "--binary"]).arg(&program).arg("--folder").arg(folder.path()).args(["--port", "0"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut demo = Proc::start(cmd);
    let lines = line_reader(demo.0.stdout.take().unwrap());

    let address = next_line(&lines, Duration::from_secs(15));
    let port = parse_port(address.trim());
    let first: Value = serde_json::from_str(&next_line(&lines, Duration::from_secs(30))).unwrap();
    assert!(first["picture"].as_u64().unwrap_or(0) >= 1, "{first}");

    let gui_pid = gui_pid_of(&program);
    let (runtime_dir, desk_root) = desk_dirs_of(gui_pid);
    proc::signal(gui_pid, libc::SIGKILL);
    lico_stage::wait_until(|| proc::ended(gui_pid));

    let reply = demo_ask(folder.path(), &json!({"ui": "panel.title"}));
    assert_eq!(reply["ok"], 0, "step against dead window must answer ok=0: {reply}");

    let status = demo.ends_within(Duration::from_secs(15)).expect("lico-demo did not exit after fatal step failure");
    assert!(!status.success(), "expected non-zero exit on fatal step failure: {status:?}");
    assert!(!folder.join("demo.sock").exists(), "demo.sock left behind after fatal step failure");
    assert!(!runtime_dir.exists() && !desk_root.exists(), "scene folders left behind after fatal step failure: {runtime_dir:?} {desk_root:?}");
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err(), "HTTP page server port {port} stayed open after fatal step failure");
    let left = proc_entries_matching(program.as_os_str().as_encoded_bytes());
    assert!(left.is_empty(), "demo processes left behind after fatal step failure: {left:?}");
}

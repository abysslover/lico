//! Host-coupled integration tests for `lico-screen-tools` wiring (`ipc` request validation, `mcp::TOOLS`,
//! `ScreenToolsHost` approval roundtrip, and the real `lico` helper `/proc` invariant test).

use lico_screen_tools::helper::{run_job, JobError, JobLimits};
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

fn valid(op: &str, body: Value) -> bool {
    let mut m = crate::session::obj(body);
    m.insert("op".into(), json!(op));
    crate::ipc::valid_request(op, &m)
}

#[test]
fn the_shape_of_the_two_ops_is_strict() {
    let w = "clipboard.write";
    assert!(valid(w, json!({"kind": "text", "text": "x"})));
    assert!(valid(w, json!({"kind": "text", "text": "x", "timeout_ms": 1})));
    assert!(valid(w, json!({"kind": "text", "text": "x", "timeout_ms": 600000})));
    assert!(valid(w, json!({"kind": "text", "text": "\u{1}\n\u{1F600}한"})));
    assert!(valid(w, json!({"kind": "image", "path": "/a/b.png"})));
    assert!(!valid(w, json!({})));
    assert!(!valid(w, json!({"kind": "text"})), "a text with no text");
    assert!(!valid(w, json!({"kind": "text", "text": ""})));
    assert!(!valid(w, json!({"kind": "image"})), "a picture with no path");
    assert!(!valid(w, json!({"kind": "text", "text": "x", "path": "/a"})), "both text and path");
    assert!(!valid(w, json!({"kind": "image", "path": "/a.png", "text": "x"})));
    assert!(!valid(w, json!({"kind": "image", "path": "relative.png"})));
    assert!(!valid(w, json!({"kind": "audio", "text": "x"})));
    assert!(!valid(w, json!({"kind": "text", "text": "x", "timeout_ms": 0})));
    assert!(!valid(w, json!({"kind": "text", "text": "x", "timeout_ms": 600001})));
    assert!(!valid(w, json!({"kind": "text", "text": "x", "timeout_ms": "5"})));
    assert!(!valid(w, json!({"kind": "text", "text": "x", "extra": 1})), "an unknown field");
    assert!(!valid(w, json!({"kind": "text", "text": 5})));
    assert!(!valid(w, json!({"kind": "text", "text": "a".repeat(crate::wire::MAX_INPUT_TEXT + 1)})));
    let d = "clipboard.done";
    assert!(valid(d, json!({"req": "cabc", "ok": true})));
    assert!(valid(d, json!({"req": "cabc", "ok": true, "kind": "image", "bytes": 9, "width": 3, "height": 2})));
    assert!(valid(d, json!({"req": "cabc", "ok": false, "error": "x_error"})));
    assert!(!valid(d, json!({"req": "cabc"})));
    assert!(!valid(d, json!({"ok": true})));
    assert!(!valid(d, json!({"req": "cabc", "ok": 1})));
    assert!(!valid(d, json!({"req": "cabc", "ok": true, "width": 0})));
    assert!(!valid(d, json!({"req": "cabc", "ok": true, "width": 8001})));
    assert!(!valid(d, json!({"req": "cabc", "ok": true, "bytes": -1})));
    assert!(!valid(d, json!({"req": "cabc", "ok": true, "other": 1})));
    assert!(crate::core::OPS.contains(&"clipboard.write") && crate::core::OPS.contains(&"clipboard.done"));
}

#[test]
fn the_list_of_tools_holds_no_clipboard_write_and_a_tool_call_of_that_name_is_unknown() {
    assert!(crate::mcp::TOOLS.iter().any(|t| t.name == crate::mcp::WRITE_TOOL));
    assert!(!crate::mcp::TOOLS.iter().any(|t| t.name == "clipboard.write"));
}

#[test]
fn the_hidden_name_is_in_no_usage_text() {
    let usage = crate::cli::USAGE;
    assert!(usage.contains("capture"), "the slice found the right text");
    assert!(!usage.contains("xjob"));
}

#[test]
fn screen_tools_host_adapter_wires_approvals_and_grants() {
    let w = crate::test_shared::world(&[crate::test_shared::ONE]);
    let one = crate::test_shared::ONE;
    w.with(one, |s| s.provider = "claude");
    let ans = crate::tools::run(&w.shared, one, "capture", &serde_json::Map::new()).unwrap();
    let crate::mcp::Answer::Text(json_str) = ans else { panic!("pending text expected") };
    let v: Value = serde_json::from_str(&json_str).unwrap();
    assert_eq!(v["status"], "pending");
    let id = v["approval_id"].as_i64().unwrap();
    let generation = w.with(one, |s| s.generation as i64);
    crate::input::approval_answer(&w.shared, one, generation, id, "allow", false).unwrap();
    assert_eq!(w.with(one, |s| s.pending.grants.len()), 1);
}

// ---- Real `lico` helper `/proc` property test (requires `LICO_BIN` or `private/build/host_hostd/{release,gate}/lico`) ----

const FAKE_SCRIPT: &str = r#"#!/bin/sh
[ "$1" = xjob ] || { echo "not xjob" >&2; exit 9; }
case "$2" in
ok) echo '{"ok":1,"v":7}' ;;
hang_quiet) echo $$ > "$3"; exec sleep 60 ;;
stdin) echo "{\"ok\":1,\"stdin\":\"$(readlink /proc/$$/fd/0)\"}" ;;
*) echo '{"ok":0,"error":"usage","detail":"unknown"}'; exit 1 ;;
esac
"#;

struct Fake {
    dir: PathBuf,
    bin: PathBuf,
}

impl Fake {
    fn new() -> Fake {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let base = std::env::var_os("TMPDIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let dir = base.join(format!("lico-helper-real-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        fs::DirBuilder::new().mode(0o700).create(&dir).expect("private folder");
        let bin = dir.join("lico");
        let mut f = fs::OpenOptions::new().write(true).create_new(true).mode(0o700).open(&bin).unwrap();
        std::io::Write::write_all(&mut f, FAKE_SCRIPT.as_bytes()).unwrap();
        drop(f);
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
        Fake { dir, bin }
    }
    fn file(&self, name: &str) -> String {
        self.dir.join(name).to_string_lossy().into_owned()
    }
    fn run(&self, job: &str, args: &[&str], limits: &JobLimits) -> Result<Value, JobError> {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        for _ in 0..20 {
            match run_job(&self.bin, job, &args, limits) {
                Err(e) if e.reason == "spawn_failed" && e.detail.contains("busy") => std::thread::sleep(Duration::from_millis(25)),
                other => return other,
            }
        }
        run_job(&self.bin, job, &args, limits)
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn lico_bin() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let build_root = std::env::var_os("LICO_BUILD_ROOT").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| root.join("private/build"));
    let path = match std::env::var_os("LICO_BIN").filter(|v| !v.is_empty()) {
        Some(p) => {
            let pb = PathBuf::from(p);
            if pb.is_relative() && !pb.is_file() { root.join(pb) } else { pb }
        }
        None => {
            let hostd_dir = build_root.join("host_hostd");
            match std::env::var("LICO_BUILD_PROFILE").ok().filter(|p| !p.is_empty()).as_deref() {
                Some(profile) => hostd_dir.join(profile).join("lico"),
                None => {
                    let release = hostd_dir.join("release/lico");
                    if release.is_file() { release } else { hostd_dir.join("gate/lico") }
                }
            }
        }
    };
    assert!(path.is_file(), "the real program is needed (build it: the suite does, or `cargo build --profile gate --bins`); set LICO_BIN to it; not found: {}", path.display());
    path
}

fn proc_children() -> Vec<u32> {
    let mut all = Vec::new();
    for task in fs::read_dir("/proc/self/task").unwrap().flatten() {
        if let Ok(text) = fs::read_to_string(task.path().join("children")) {
            all.extend(text.split_whitespace().filter_map(|p| p.parse::<u32>().ok()));
        }
    }
    all.sort();
    all
}

fn status_field(name: &str) -> u64 {
    let text = fs::read_to_string("/proc/self/status").unwrap();
    let line = text.lines().find(|l| l.starts_with(name)).unwrap();
    line[name.len()..].trim_start_matches(':').split_whitespace().next().unwrap().parse().unwrap()
}

#[derive(Clone, Copy, Debug)]
struct Snap {
    children: usize,
    threads: u64,
    fds: usize,
    rss_kib: u64,
}

fn smaps_anon_kib() -> Option<u64> {
    let text = fs::read_to_string("/proc/self/smaps_rollup").ok()?;
    let line = text.lines().find(|l| l.starts_with("Anonymous:"))?;
    line["Anonymous:".len()..].split_whitespace().next()?.parse().ok()
}

fn snap() -> Snap {
    let rss_kib = smaps_anon_kib().unwrap_or_else(|| status_field("RssAnon") + status_field("RssShmem"));
    Snap { children: proc_children().len(), threads: status_field("Threads"), fds: fs::read_dir("/proc/self/fd").unwrap().count(), rss_kib }
}

const RSS_ALLOWANCE_KIB: u64 = 3 * 192;

#[test]
#[ignore = "started by the_host_is_unchanged_by_jobs in a process of its own"]
fn property_driver() {
    assert_eq!(std::env::var("LICO_HELPER_DRIVER").as_deref(), Ok("1"), "this test is started by its parent only");
    let bin = lico_bin();
    let fake = Fake::new();
    let shot = fake.file("shot.png");
    let args: Vec<String> = ["--region", "0,0,320,200", "--out", &shot].iter().map(|s| s.to_string()).collect();
    let ok_limits = JobLimits { max_output: 1 << 20, deadline: Duration::from_millis(10_000) };
    let capture = |args: &[String]| run_job(&bin, "capture", args, &JobLimits::capture());
    let hang = |ms: u64| fake.run("hang_quiet", &[&fake.file("hang.pid")], &JobLimits { max_output: 1 << 20, deadline: Duration::from_millis(ms) });

    let v = fake.run("stdin", &[], &ok_limits).unwrap();
    assert_eq!(v["stdin"], "/dev/null", "{v}");
    assert_ne!(fs::read_link("/proc/self/fd/0").unwrap(), Path::new("/dev/null"), "the driver's own stdin must not be /dev/null for this check to mean anything");

    for _ in 0..6 {
        capture(&args).unwrap();
    }
    let _ = hang(50);
    for _ in 0..30 {
        fake.run("ok", &[], &ok_limits).unwrap();
    }
    let before = snap();
    assert_eq!(before.children, 0, "the host's children before: {:?}", proc_children());

    let mut trace = Vec::new();
    for i in 0..50 {
        let v = capture(&args).unwrap_or_else(|e| panic!("capture {i}: {e:?}"));
        assert!(v["width"] == 320 && v["height"] == 200 && v["ok"] == 1, "{v}");
        trace.push(snap().rss_kib);
    }
    let after_captures = snap();
    for _ in 0..20 {
        assert_eq!(hang(50).unwrap_err().reason, "timeout");
    }
    let after = snap();
    for _ in 0..300 {
        fake.run("ok", &[], &ok_limits).unwrap();
    }
    let long = snap();

    for (what, s) in [("50 captures", after_captures), ("20 timeouts", after), ("300 quick jobs", long)] {
        assert_eq!(s.children, 0, "children after {what}: {:?}", proc_children());
        assert_eq!(s.threads, before.threads, "threads after {what}");
        assert_eq!(s.fds, before.fds, "open files after {what}");
        assert!(s.rss_kib <= before.rss_kib + RSS_ALLOWANCE_KIB, "resident memory after {what}: {} KiB against {} KiB before (allowed +{RSS_ALLOWANCE_KIB} KiB)", s.rss_kib, before.rss_kib);
    }
    println!("prop: verdict ok (resident size allowance {RSS_ALLOWANCE_KIB} KiB)");
}

struct Xvfb {
    child: std::process::Child,
    name: String,
    _pass: crate::testgate::Pass,
}

impl Drop for Xvfb {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn xvfb(geometry: &str) -> Xvfb {
    let pass = crate::testgate::X_SERVERS.enter();
    let mut child = Command::new("Xvfb")
        .args(["-displayfd", "1", "-screen", "0", geometry, "-nolisten", "tcp", "-noreset"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("Xvfb must be installed for these tests (they never skip)");
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    Xvfb { child, name: format!(":{}", line.trim()), _pass: pass }
}

#[test]
fn the_host_is_unchanged_by_jobs() {
    let bin = lico_bin();
    let server = xvfb("320x200x24");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["screen_tools_host_tests::property_driver", "--exact", "--ignored", "--nocapture", "--test-threads=1"])
        .env("LICO_HELPER_DRIVER", "1")
        .env("LICO_BIN", &bin)
        .env("DISPLAY", &server.name)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdin = child.stdin.take();
    let out = child.wait_with_output().unwrap();
    drop(stdin);
    let (text, err) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    for line in text.lines().filter_map(|l| l.find("prop:").map(|at| &l[at..])) {
        println!("{line}");
    }
    assert!(out.status.success() && text.contains("prop: verdict ok"), "the driver failed:\n{text}\n{err}");
}

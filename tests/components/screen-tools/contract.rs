//! Public contract of `lico-screen-tools`: screen tools, computer actions, real-screen grants,
//! helper job execution, clipboard relay, pasted adapter, vdisplay adapter, testgate, and xjob.

use lico_screen_tools::computer::real::{grant_at, revoke, seconds_left_at, DEFAULT_SECS};
use lico_screen_tools::computer::xact::{parse_args, parse_combo, scale_point};
use lico_screen_tools::helper::{run_job, JobLimits};
use lico_screen_tools::screentools::{self, work, TEXT_MAX};
use lico_screen_tools::testgate::{Gate, X_SERVERS};
use lico_screen_tools::{clipwrite, pasted, vdisplay, xjob, Answer, ApprovalRequest, Asked, ScreenToolsHost};
use serde_json::{json, Map};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let base = std::env::var_os("TMPDIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let dir = base.join(format!("lico-screen-tools-contract-{tag}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone)]
struct ContractHost {
    bin: PathBuf,
    handoff: PathBuf,
    held: Arc<AtomicUsize>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl ScreenToolsHost for ContractHost {
    fn job_bin(&self) -> &Path { &self.bin }
    fn handoff_dir(&self) -> &Path { &self.handoff }
    fn held_text(&self) -> &Arc<AtomicUsize> { &self.held }
    fn session_running(&self, _: &str) -> bool { true }
    fn has_grant(&self, _: &str, _: &str, _: &str, _: u64) -> bool { false }
    fn take_grant(&self, _: &str, _: &str, _: &str, _: u64) -> bool { false }
    fn give_grant(&self, _: &str, _: &'static str, _: &str, _: u64) -> bool { true }
    fn sweep_pending(&self, _: &str) {}
    fn pending_approval(&self, caller: &str, req: &ApprovalRequest<'_>, _: u64, _: &Arc<AtomicUsize>) -> Result<Asked, String> {
        self.asked.lock().unwrap().push(format!("{caller}:{}:{}", req.tool, req.target));
        Ok(Asked::New(1))
    }
    fn deliver_to_session(&self, _: &str, _: i64, _: &str) {}
    fn clipboard_has_window(&self) -> bool { false }
    fn clipboard_relay(&self, _: &str) -> Result<(), &'static str> { Err("no_window") }
}

#[test]
fn screentools_host_port_and_constants_contract() {
    assert_eq!(TEXT_MAX, 64 * 1024);
    assert_eq!(clipwrite::TIMEOUT_DEFAULT_MS, 3000);
    assert_eq!(clipwrite::TIMEOUT_CEILING_MS, 600_000);
    assert_eq!(DEFAULT_SECS, 900);
    assert!(work::failed("no_display", "x").starts_with("no_display: "));

    let dir = Scratch::new("port");
    let host = ContractHost {
        bin: dir.0.join("missing"),
        handoff: dir.0.join("handoff"),
        held: Arc::default(),
        asked: Arc::default(),
    };
    let ans = screentools::capture(&host, "s-contract", &Map::new()).unwrap();
    assert!(matches!(ans, Answer::Text(t) if t.contains("\"approval_id\":1")));
    assert_eq!(host.asked.lock().unwrap().as_slice(), ["s-contract:capture:screen"]);
}

#[test]
fn xjob_vdisplay_pasted_and_computer_xact_contract() {
    assert!(xjob::lookup("capture").is_some());
    assert!(xjob::lookup("clipboard_read").is_some());
    assert!(xjob::lookup("computer").is_some());
    assert!(xjob::lookup("unknown").is_none());
    assert!(vdisplay::info("nonexistent-session").is_none());
    assert!(pasted::valid_name(&format!("{}.png", "a".repeat(32))));
    assert!(!pasted::valid_name("../bad"));

    let parsed = parse_args(&["--action".into(), "click".into(), "--x".into(), "10".into(), "--y".into(), "20".into(), "--out".into(), "/tmp/o.png".into()]).unwrap();
    assert_eq!(parsed.out, PathBuf::from("/tmp/o.png"));
    assert_eq!(scale_point(640, 400, 1280, 800, 1568).unwrap(), (640, 400));
    assert_eq!(parse_combo("ctrl+l").unwrap(), (vec![0xffe3], b'l' as u32));

    let base = Instant::now();
    grant_at("s-contract", base, Duration::from_secs(60));
    assert_eq!(seconds_left_at("s-contract", base + Duration::from_secs(10)), Some(50));
    assert!(revoke("s-contract"));
}

#[test]
fn helper_and_testgate_contract() {
    static G: Gate = Gate::new(2);
    let _p1 = G.enter();
    let _p2 = X_SERVERS.enter();
    let dir = Scratch::new("helper");
    let err = run_job(&dir.0.join("missing"), "ok", &[], &JobLimits { max_output: 1024, deadline: Duration::from_millis(500) }).unwrap_err();
    assert_eq!(err.reason, "spawn_failed");
    assert_eq!(json!(err.reason), "spawn_failed");
}

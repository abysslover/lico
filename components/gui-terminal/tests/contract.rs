//! Public contract of `lico-gui-terminal`: screen parser and geometry, key routing,
//! `agy` binary detection, `TermState`/`TermHost` lifecycle, and self-contained `call_watch`.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use lico_gui_terminal::agy;
use lico_gui_terminal::keys::{route, Held, Lico, Logical, NamedKey, Routed};
use lico_gui_terminal::paint::{self, text_request};
use lico_gui_terminal::screen::{self, Screen, Sel, Wire};
use lico_gui_terminal::{call_watch, start_target, StartContext, TermHost, TermJob, TermState};
use serde_json::{json, Value};

#[derive(Default)]
struct ContractHost {
    term: TermState,
    socket: String,
    flash: Option<String>,
    dirty: bool,
    calls: Vec<(Value, u64, TermJob)>,
}

impl TermHost for ContractHost {
    fn term(&self) -> &TermState { &self.term }
    fn term_mut(&mut self) -> &mut TermState { &mut self.term }
    fn socket(&self) -> &str { &self.socket }
    fn spawn_call(&mut self, request: Value, timeout_s: u64, job: TermJob) {
        self.calls.push((request, timeout_s, job));
    }
    fn spawn_watch(&mut self, _request: Value, _tab: String, _gen: u64) {}
    fn copy_text(&mut self, _text: String) -> bool { true }
    fn start_paste(&mut self, _selection: &'static [u8]) {}
    fn set_flash(&mut self, msg: Option<String>) { self.flash = msg; }
    fn set_dirty(&mut self) { self.dirty = true; }
    fn obscured(&self) -> bool { false }
    fn overlay_open(&self) -> bool { false }
    fn preedit(&self) -> &str { "" }
    fn on_activate(&mut self) {}
    fn on_drop(&mut self, _clear_view: bool) {}
    fn with_pane_cue(&self, header: String, _tab_id: &str) -> String { header }
}

fn temp_sock_path() -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    std::env::temp_dir().join(format!("lico-gui-term-contract-{}-{}.sock", std::process::id(), N.fetch_add(1, Ordering::Relaxed)))
}

#[test]
fn screen_keys_and_start_target_contract() {
    let parsed = Screen::parse(&json!({
        "seq": 1, "cols": 80, "rows": 24, "title": "sh",
        "lines": [[["hi", -1, -1, 0]]], "running": true
    })).unwrap();
    assert_eq!(parsed.plain_lines(), vec!["hi"]);
    assert_eq!(screen::grid_of(800.0, 480.0, 10.0, 20.0), (80, 24));

    let modes = Wire::default().modes();
    assert_eq!(route(Logical::Char("C"), None, Held { ctrl: true, shift: true, ..Default::default() }, &modes), Routed::Lico(Lico::Copy));
    assert_eq!(route(Logical::Named(NamedKey::Enter), None, Held::default(), &modes), Routed::Send(b"\r".to_vec()));

    let ctx = StartContext { sidebar_ssh: Some("gpu"), sidebar_cwd: "/srv", ..Default::default() };
    assert_eq!(start_target(&ctx), (Some("gpu".into()), Some("/srv".into())));
    assert!(!agy::installed(None, None));
}

#[test]
fn term_host_lifecycle_and_call_watch_contract() {
    let mut host = ContractHost::default();
    lico_gui_terminal::view::on_async(&mut host, TermJob::Open, json!({"ok": 1, "tab": "t1", "cwd": "/work/proj", "cols": 80, "rows": 24}));
    assert!(lico_gui_terminal::view::active(&host));
    assert_eq!(paint::tab_entries(&host), vec![("t1".into(), ">_ proj".into(), true)]);
    assert_eq!(text_request("t1", Sel { anchor: (4, 8), focus: (2, 1) }), json!({"op": "terminal.text", "tab": "t1", "from": [2, 1], "to": [4, 8]}));

    let missing = call_watch("/nonexistent/lico-gui-terminal.sock", json!({"op": "terminal.watch"}));
    assert_eq!(missing["ok"], 0);

    let sock = temp_sock_path();
    let _ = std::fs::remove_file(&sock);
    let listener = UnixListener::bind(&sock).unwrap();
    let srv = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut req = String::new();
        BufReader::new(&stream).read_line(&mut req).unwrap();
        writeln!(stream, "{{\"ok\":1,\"seq\":9,\"tab\":\"t1\"}}").unwrap();
    });
    let reply = call_watch(sock.to_str().unwrap(), json!({"op": "terminal.watch", "tab": "t1", "seq": 0}));
    srv.join().unwrap();
    let _ = std::fs::remove_file(&sock);
    assert_eq!(reply["ok"], 1);
    assert_eq!(reply["seq"], 9);
}

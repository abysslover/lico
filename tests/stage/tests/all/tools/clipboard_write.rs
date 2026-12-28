//! `lico clipboard write` through the real executables (`M02-P04`, `S04b`, `XF-04`): real host + real window + `xclip` + raw X11 INCR requestor + window doubles.

use super::alone;
use lico_stage::pictures::{forged_head, make_png};
use lico_stage::{host, proc, wait_upto, Conn, Desk, Ends, Folder, Host, Proc, Start, Window};
use serde_json::{json, Value};
use std::ffi::CString;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, Property, SelectionRequestEvent, WindowClass};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

const TEXT_MAX: usize = 65536;
const IMAGE_MAX: usize = 3 * 1024 * 1024;
const CHUNK: usize = 128 * 1024;

#[track_caller]
fn cli(sock: &Path, args: &[&str], cwd: Option<&Path>, timeout: Duration) -> (i32, Option<Value>, String) {
    let mut cmd = alone(&[&["--socket", sock.to_str().unwrap(), "clipboard", "write"], args].concat());
    if let Some(c) = cwd {
        cmd.current_dir(c);
    }
    let done = proc::run(&mut cmd, timeout);
    let stdout = String::from_utf8(done.stdout).unwrap();
    let stderr = String::from_utf8_lossy(&done.stderr).into_owned();
    let lines: Vec<&str> = stdout.lines().collect();
    assert!(lines.len() <= 1, "{stdout:?}");
    let parsed = lines.first().map(|l| serde_json::from_str(l).unwrap());
    (done.status.code().unwrap(), parsed, stderr)
}

fn xclip_out(display: &str, target: &str) -> (i32, Vec<u8>) {
    let path = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".into());
    let mut cmd = Command::new("xclip");
    cmd.args(["-o", "-selection", "clipboard", "-t", target]).env_clear().env("DISPLAY", display).env("PATH", &path).stdin(Stdio::null());
    let done = proc::run(&mut cmd, Duration::from_secs(20));
    (done.status.code().unwrap(), done.stdout)
}

fn read_back(display: &str, args: &[&str]) -> (i32, Value) {
    let mut cmd = alone(&[&["clipboard", "read"], args].concat());
    cmd.env("DISPLAY", display);
    let done = proc::run(&mut cmd, Duration::from_secs(30));
    let stdout = String::from_utf8(done.stdout).unwrap();
    (done.status.code().unwrap(), serde_json::from_str(stdout.lines().next().unwrap()).unwrap())
}

fn padded(mut head: Vec<u8>, total: usize) -> Vec<u8> {
    let mut s: u64 = 0x2545_f491_4f6c_dd1d ^ (total as u64);
    head.reserve(total - head.len());
    while head.len() < total {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        head.push((s >> 24) as u8);
    }
    head
}

fn ready_window() -> (Desk, Window) {
    let desk = Desk::new();
    desk.host(1, &[]);
    let w = desk.open();
    let sid = desk.conn().ok(json!({"op": "session.list"}))["sessions"][0]["session"].as_str().unwrap().to_string();
    w.send(&format!("show {sid}"));
    wait_upto(Duration::from_secs(20), || {
        let (code, _, _) = cli(&desk.socket, &["--text", "ready", "--timeout-ms", "800"], None, Duration::from_secs(10));
        (code == 0).then_some(())
    });
    (desk, w)
}

struct RawX {
    conn: RustConnection,
    win: u32,
}

enum AskRes {
    Refused,
    Data,
    Incr(u32, Vec<usize>, Vec<u8>),
}

impl RawX {
    fn connect(display: &str) -> Self {
        let (conn, screen) = RustConnection::connect(Some(display)).unwrap();
        let root = conn.setup().roots[screen].root;
        let win = conn.generate_id().unwrap();
        let aux = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
        conn.create_window(0, win, root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &aux).unwrap().check().unwrap();
        Self { conn, win }
    }

    fn atom(&self, name: &str) -> u32 {
        self.conn.intern_atom(false, name.as_bytes()).unwrap().reply().unwrap().atom
    }

    fn owner(&self, selection: u32) -> u32 {
        self.conn.get_selection_owner(selection).unwrap().reply().unwrap().owner
    }

    fn next_event<T>(&self, timeout: Duration, mut pick: impl FnMut(Event) -> Option<T>) -> T {
        let end = Instant::now() + timeout;
        loop {
            while let Some(ev) = self.conn.poll_for_event().unwrap() {
                if let Some(found) = pick(ev) {
                    return found;
                }
            }
            assert!(Instant::now() < end, "timed out waiting for X11 event");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn send_selection_request(&self, to_window: u32, selection: u32, target: u32, prop: u32) {
        let ev = SelectionRequestEvent {
            response_type: x11rb::protocol::xproto::SELECTION_REQUEST_EVENT,
            sequence: 0,
            time: 0,
            owner: to_window,
            requestor: self.win,
            selection,
            target,
            property: prop,
        };
        self.conn.send_event(false, to_window, EventMask::NO_EVENT, ev).unwrap().check().unwrap();
    }

    fn ask(&self, target_name: &str, stall: bool) -> AskRes {
        let (selection, target, prop, incr) = (self.atom("CLIPBOARD"), self.atom(target_name), self.atom("LICO_RAW_PROP"), self.atom("INCR"));
        self.conn.convert_selection(self.win, selection, target, prop, x11rb::CURRENT_TIME).unwrap().check().unwrap();
        let notify = self.next_event(Duration::from_secs(10), |ev| match ev {
            Event::SelectionNotify(e) => Some(e),
            _ => None,
        });
        if notify.property == 0 {
            return AskRes::Refused;
        }
        while self.conn.poll_for_event().unwrap().is_some() {}
        let reply = self.conn.get_property(true, self.win, prop, AtomEnum::ANY, 0, 0x3FFF_FFFF).unwrap().reply().unwrap();
        if reply.type_ != incr {
            return AskRes::Data;
        }
        let announced = reply.value32().unwrap().next().unwrap();
        if stall {
            return AskRes::Incr(announced, Vec::new(), Vec::new());
        }
        let (mut sizes, mut out) = (Vec::new(), Vec::new());
        loop {
            self.next_event(Duration::from_secs(15), |ev| match ev {
                Event::PropertyNotify(e) if e.atom == prop && e.state == Property::NEW_VALUE => Some(()),
                _ => None,
            });
            let chunk = self.conn.get_property(true, self.win, prop, AtomEnum::ANY, 0, 0x3FFF_FFFF).unwrap().reply().unwrap().value;
            sizes.push(chunk.len());
            if chunk.is_empty() {
                return AskRes::Incr(announced, sizes, out);
            }
            out.extend_from_slice(&chunk);
        }
    }
}

fn double(h: &Host, kind: &str) -> Conn {
    let mut c = h.conn();
    c.ok(json!({"op": "view.attach", "session": h.sessions[0], "kind": kind, "after": -1}));
    c
}

fn wait_for_event(c: &mut Conn, name: &str, timeout: Duration) -> Value {
    c.patience(timeout);
    loop {
        let m = c.read();
        if m["ev"] == name {
            return m;
        }
    }
}

fn spawn_cli(sock: &Path, args: Vec<String>) -> std::thread::JoinHandle<((i32, Option<Value>, String), f64)> {
    let sock = sock.to_path_buf();
    std::thread::spawn(move || {
        let began = Instant::now();
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let res = cli(&sock, &refs, None, Duration::from_secs(30));
        (res, began.elapsed().as_secs_f64())
    })
}

#[test]
fn texts_are_written_and_read_back_exactly_by_two_readers_and_the_text_limit_is_exact() {
    let (desk, _w) = ready_window();
    let display = desk.display.name.as_str();
    for text in ["plain ascii text", "파일을 읽습니다 안녕하세요", "an emoji \u{1F642} here", "two\nlines\n", "quotes \" back\\slash\ttab", "x"] {
        let (code, ans, err) = cli(&desk.socket, &["--text", text], None, Duration::from_secs(30));
        assert!(code == 0 && ans == Some(json!({"ok": 1, "kind": "text", "bytes": text.len()})), "{ans:?} {err}");
        assert_eq!(xclip_out(display, "UTF8_STRING"), (0, text.as_bytes().to_vec()));
        let (rc, got) = read_back(display, &["--kind", "text"]);
        assert!(rc == 0 && got["text"] == text, "{got}");
    }
    let big = "a".repeat(TEXT_MAX);
    let (code, ans, _) = cli(&desk.socket, &["--text", &big], None, Duration::from_secs(30));
    assert!(code == 0 && ans == Some(json!({"ok": 1, "kind": "text", "bytes": TEXT_MAX})), "{ans:?}");
    assert_eq!(xclip_out(display, "UTF8_STRING"), (0, big.as_bytes().to_vec()));
    let over_s = format!("{big}a");
    let (code, ans, _) = cli(&desk.socket, &["--text", &over_s], None, Duration::from_secs(30));
    assert!(code == 2 && ans.as_ref().is_some_and(|a| a["error"] == "too_large"), "{ans:?}");
    assert_eq!(xclip_out(display, "UTF8_STRING"), (0, big.as_bytes().to_vec()));

    let dir = Folder::new();
    let (exact, over) = (dir.join("exact.txt"), dir.join("over.txt"));
    let mut exact_bytes = "한".as_bytes().repeat(21845);
    exact_bytes.push(b'a');
    let mut over_bytes = exact_bytes.clone();
    over_bytes.push(b'a');
    for (p, data) in [(&exact, &exact_bytes), (&over, &over_bytes)] {
        std::fs::write(p, data).unwrap();
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let (code, ans, _) = cli(&desk.socket, &["--text-file", exact.to_str().unwrap()], None, Duration::from_secs(30));
    assert!(code == 0 && ans == Some(json!({"ok": 1, "kind": "text", "bytes": TEXT_MAX})), "{ans:?}");
    assert_eq!(xclip_out(display, "UTF8_STRING"), (0, exact_bytes));
    let (code, ans, _) = cli(&desk.socket, &["--text-file", over.to_str().unwrap()], None, Duration::from_secs(30));
    assert!(code == 2 && ans.as_ref().is_some_and(|a| a["error"] == "too_large"), "{ans:?}");
}

#[test]
fn a_small_picture_is_written_and_read_back_equal_to_the_file_by_two_readers() {
    let (desk, _w) = ready_window();
    let display = desk.display.name.as_str();
    let (png, _) = make_png(40, 30, false);
    let dir = Folder::new();
    let src = dir.join("small.png");
    std::fs::write(&src, &png).unwrap();
    std::fs::set_permissions(&src, std::fs::Permissions::from_mode(0o600)).unwrap();
    let (code, ans, err) = cli(&desk.socket, &["--image", src.to_str().unwrap()], None, Duration::from_secs(30));
    assert!(code == 0 && ans == Some(json!({"ok": 1, "kind": "image", "bytes": png.len(), "width": 40, "height": 30})), "{ans:?} {err}");
    assert_eq!(xclip_out(display, "image/png"), (0, png.clone()));
    let out = dir.join("back.png");
    let (rc, got) = read_back(display, &["--kind", "image", "--out", out.to_str().unwrap()]);
    assert!(rc == 0 && got["bytes"] == png.len() && got["width"] == 40 && got["height"] == 30 && std::fs::read(&out).unwrap() == png, "{got}");
    let (code, ans, _) = cli(&desk.socket, &["--image", "small.png"], Some(dir.path()), Duration::from_secs(30));
    assert!(code == 0 && ans.as_ref().is_some_and(|a| a["bytes"] == png.len()), "{ans:?}");
}

#[test]
fn a_picture_of_two_megabytes_of_noise_goes_by_incr_and_arrives_whole() {
    let (desk, _w) = ready_window();
    let display = desk.display.name.as_str();
    let (png, _) = make_png(800, 900, true);
    assert!(2_000_000 < png.len() && png.len() < IMAGE_MAX);
    let dir = Folder::new();
    let src = dir.join("noise.png");
    std::fs::write(&src, &png).unwrap();
    std::fs::set_permissions(&src, std::fs::Permissions::from_mode(0o600)).unwrap();
    let (code, ans, _) = cli(&desk.socket, &["--image", src.to_str().unwrap()], None, Duration::from_secs(30));
    assert!(code == 0 && ans == Some(json!({"ok": 1, "kind": "image", "bytes": png.len(), "width": 800, "height": 900})), "{ans:?}");
    let (xc, xdata) = xclip_out(display, "image/png");
    assert!(xc == 0 && xdata == png);
    let out = dir.join("noise-back.png");
    let (rc, got) = read_back(display, &["--kind", "image", "--out", out.to_str().unwrap()]);
    assert!(rc == 0 && std::fs::read(&out).unwrap() == png && got["bytes"] == png.len());

    let raw = RawX::connect(display);
    let AskRes::Incr(announced, sizes, data) = raw.ask("image/png", false) else { panic!("expected INCR") };
    assert!(announced as usize == png.len() && data == png && !sizes.is_empty());
    assert!(sizes.iter().all(|&s| s <= CHUNK), "{sizes:?}");
    assert!(*sizes.last().unwrap() == 0 && sizes.iter().filter(|&&s| s == 0).count() == 1, "{sizes:?}");
    assert_eq!(sizes.len(), png.len().div_ceil(CHUNK) + 1);
}

#[test]
fn a_second_write_replaces_the_first_and_targets_follow_what_is_held_and_the_other_form_is_refused() {
    let (desk, _w) = ready_window();
    let display = desk.display.name.as_str();
    let (png, _) = make_png(20, 10, false);
    let dir = Folder::new();
    let src = dir.join("p.png");
    std::fs::write(&src, &png).unwrap();
    std::fs::set_permissions(&src, std::fs::Permissions::from_mode(0o600)).unwrap();
    let raw = RawX::connect(display);
    assert_eq!(cli(&desk.socket, &["--text", "first"], None, Duration::from_secs(30)).0, 0);
    assert_eq!(cli(&desk.socket, &["--text", "second"], None, Duration::from_secs(30)).0, 0);
    assert_eq!(xclip_out(display, "UTF8_STRING"), (0, b"second".to_vec()));
    let targets = String::from_utf8(xclip_out(display, "TARGETS").1).unwrap();
    assert_eq!(targets.split_whitespace().collect::<Vec<_>>(), ["TARGETS", "UTF8_STRING", "STRING", "TEXT"]);
    assert!(xclip_out(display, "image/png").1.is_empty() && matches!(raw.ask("image/png", false), AskRes::Refused));
    assert_eq!(cli(&desk.socket, &["--image", src.to_str().unwrap()], None, Duration::from_secs(30)).0, 0);
    let targets = String::from_utf8(xclip_out(display, "TARGETS").1).unwrap();
    assert_eq!(targets.split_whitespace().collect::<Vec<_>>(), ["TARGETS", "image/png"]);
    assert_eq!(xclip_out(display, "image/png"), (0, png));
    for target in ["UTF8_STRING", "STRING", "TEXT"] {
        assert!(matches!(raw.ask(target, false), AskRes::Refused), "{target}");
    }
    assert!(xclip_out(display, "UTF8_STRING").1.is_empty());
    assert_eq!(cli(&desk.socket, &["--text", "third"], None, Duration::from_secs(30)).0, 0);
    assert!(xclip_out(display, "image/png").1.is_empty());
}

#[test]
fn another_client_taking_the_selection_makes_the_window_release_its_content() {
    let (desk, _w) = ready_window();
    let display = desk.display.name.as_str();
    assert_eq!(cli(&desk.socket, &["--text", "mine"], None, Duration::from_secs(30)).0, 0);
    let raw = RawX::connect(display);
    let (clipboard, utf8, prop) = (raw.atom("CLIPBOARD"), raw.atom("UTF8_STRING"), raw.atom("LICO_RAW_PROP"));
    let mine = raw.owner(clipboard);
    assert_ne!(mine, 0);
    let path = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".into());
    let mut cmd = Command::new("xclip");
    cmd.args(["-quiet", "-selection", "clipboard", "-i"]).env_clear().env("DISPLAY", display).env("PATH", &path).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut thief = Proc::start(cmd);
    thief.0.stdin.take().unwrap().write_all(b"taken by another client").unwrap();
    wait_upto(Duration::from_secs(5), || {
        let cur = raw.owner(clipboard);
        (cur != 0 && cur != mine).then_some(())
    });
    assert_eq!(xclip_out(display, "UTF8_STRING"), (0, b"taken by another client".to_vec()));
    raw.send_selection_request(mine, clipboard, utf8, prop);
    let notify = raw.next_event(Duration::from_secs(5), |ev| match ev {
        Event::SelectionNotify(e) => Some(e),
        _ => None,
    });
    assert_eq!(notify.property, 0, "window answered with content it should have released");
    assert_eq!(cli(&desk.socket, &["--text", "back again"], None, Duration::from_secs(30)).0, 0);
    assert_eq!(xclip_out(display, "UTF8_STRING"), (0, b"back again".to_vec()));
}

#[test]
fn a_stalled_requestor_of_a_large_picture_does_not_block_a_second_requestor() {
    let (desk, _w) = ready_window();
    let display = desk.display.name.as_str();
    let (png, _) = make_png(800, 900, true);
    let dir = Folder::new();
    let src = dir.join("noise.png");
    std::fs::write(&src, &png).unwrap();
    std::fs::set_permissions(&src, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(cli(&desk.socket, &["--image", src.to_str().unwrap()], None, Duration::from_secs(30)).0, 0);
    let stalled = RawX::connect(display);
    assert!(matches!(stalled.ask("image/png", true), AskRes::Incr(..)));
    let began = Instant::now();
    let (code, data) = xclip_out(display, "image/png");
    assert!(code == 0 && data == png && began.elapsed() < Duration::from_secs(6));
    assert_eq!(cli(&desk.socket, &["--text", "after the stall"], None, Duration::from_secs(10)).0, 0);
}

#[test]
fn bad_files_are_refused_with_their_reason_and_a_good_one_of_the_exact_limit_is_taken() {
    let (desk, _w) = ready_window();
    let display = desk.display.name.as_str();
    assert_eq!(cli(&desk.socket, &["--text", "kept"], None, Duration::from_secs(30)).0, 0);
    let dir = Folder::new();
    let put = |name: &str, data: &[u8], m: u32| -> String {
        let p = dir.join(name);
        std::fs::write(&p, data).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(m)).unwrap();
        p.to_string_lossy().into_owned()
    };
    let refused = |path: &str, reason: &str| {
        let (code, ans, _) = cli(&desk.socket, &["--image", path], None, Duration::from_secs(30));
        let ans = ans.unwrap();
        assert!(code == 2 && ans["ok"] == 0 && ans["error"] == reason, "{path}: {ans}");
        assert_eq!(xclip_out(display, "UTF8_STRING"), (0, b"kept".to_vec()));
    };
    let real = put("real.png", &make_png(10, 10, false).0, 0o600);
    let link = dir.join("link.png");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    refused(link.to_str().unwrap(), "write_failed");
    refused(dir.path().to_str().unwrap(), "write_failed");
    let fifo = dir.join("pipe.png");
    let c = CString::new(fifo.to_str().unwrap()).unwrap();
    // SAFETY: valid NUL-terminated path for mkfifo.
    unsafe { assert_eq!(libc::mkfifo(c.as_ptr(), 0o600), 0) };
    let began = Instant::now();
    refused(fifo.to_str().unwrap(), "write_failed");
    assert!(began.elapsed() < Duration::from_secs(5));
    refused(dir.join("missing.png").to_str().unwrap(), "write_failed");
    refused("/etc/passwd", "write_failed");
    refused(&put("empty.png", b"", 0o600), "bad_image");
    refused(&put("words.png", &b"this is not a picture, just words ".repeat(5), 0o600), "bad_image");
    refused(&put("jpeg.png", &[b"\xff\xd8\xff\xe0".as_slice(), &b"jpeg".repeat(100)].concat(), 0o600), "bad_image");
    refused(&put("wide.png", &padded(forged_head(9000, 20), 400), 0o600), "too_large");
    refused(&put("high.png", &padded(forged_head(20, 9000), 400), 0o600), "too_large");
    refused(&put("over.png", &padded(forged_head(10, 10), IMAGE_MAX + 1), 0o600), "too_large");
    let exact = put("exact.png", &padded(forged_head(10, 10), IMAGE_MAX), 0o600);
    let (code, ans, _) = cli(&desk.socket, &["--image", &exact], None, Duration::from_secs(30));
    assert!(code == 0 && ans == Some(json!({"ok": 1, "kind": "image", "bytes": IMAGE_MAX, "width": 10, "height": 10})), "{ans:?}");
    assert_eq!(xclip_out(display, "image/png").1, std::fs::read(&exact).unwrap());
    assert_eq!(cli(&desk.socket, &["--image", &put("open.png", &make_png(5, 5, false).0, 0o666)], None, Duration::from_secs(30)).0, 0);
}

#[test]
fn usage_errors_exit_one_and_say_what_is_wrong_and_a_missing_host_is_said_as_the_other_commands_say_it() {
    let (desk, _w) = ready_window();
    let cases: &[&[&str]] = &[
        &[], &["--text"], &["--text", ""], &["--text", "a", "--image", "/x.png"], &["--text", "a", "--text", "b"], &["--image"], &["--image", ""],
        &["--text", "a", "--timeout-ms", "0"], &["--text", "a", "--timeout-ms", "600001"], &["--text", "a", "--timeout-ms", "abc"],
        &["--text", "a", "--timeout-ms", "-1"], &["--text", "a", "--bogus", "1"], &["--timeout-ms", "100"], &["hello"],
    ];
    for args in cases {
        let (code, ans, _) = cli(&desk.socket, args, None, Duration::from_secs(30));
        let ans = ans.unwrap();
        assert!(code == 1 && ans["ok"] == 0 && ans["error"] == "usage" && ans["detail"].as_str().is_some_and(|s| !s.is_empty()), "{args:?}: {ans}");
    }
    let (code, out, err) = cli(Path::new("/nonexistent/host.sock"), &["--text", "a"], None, Duration::from_secs(10));
    assert!(code == 3 && out.is_none() && err.starts_with("cannot reach the host"), "{code} {out:?} {err:?}");
    let ctrl = "\x01".repeat(TEXT_MAX);
    let (code, ans, _) = cli(&desk.socket, &["--text", &ctrl], None, Duration::from_secs(30));
    assert!(code == 2 && ans.as_ref().is_some_and(|a| a["error"] == "too_large"), "{ans:?}");
}

#[test]
fn without_a_window_the_answer_is_no_window_in_under_a_second() {
    let folder = Folder::new();
    let h = host(&folder, Start { sessions: 1, producing: 0, ..Start::default() });
    let began = Instant::now();
    let (code, ans, _) = cli(&h.socket, &["--text", "x", "--timeout-ms", "5000"], None, Duration::from_secs(10));
    assert!(code == 2 && ans.as_ref().is_some_and(|a| a["ok"] == 0 && a["error"] == "no_window") && began.elapsed() < Duration::from_secs(1));
    let cli_view = double(&h, "cli");
    let began = Instant::now();
    let (code, ans, _) = cli(&h.socket, &["--image", "/etc/hostname", "--timeout-ms", "5000"], None, Duration::from_secs(10));
    assert!(code == 2 && ans.as_ref().is_some_and(|a| a["error"] == "no_window") && began.elapsed() < Duration::from_secs(1));
    drop(cli_view);
    let win = double(&h, "gui");
    drop(win);
    std::thread::sleep(Duration::from_millis(300));
    let began = Instant::now();
    let (code, ans, _) = cli(&h.socket, &["--text", "x", "--timeout-ms", "5000"], None, Duration::from_secs(10));
    assert!(code == 2 && ans.as_ref().is_some_and(|a| a["error"] == "no_window") && began.elapsed() < Duration::from_secs(2));
}

#[test]
fn a_window_that_does_not_confirm_gives_timeout_within_the_limit_and_a_late_confirmation_changes_nothing() {
    let folder = Folder::new();
    let h = host(&folder, Start { sessions: 1, producing: 0, ..Start::default() });
    let mut win = double(&h, "gui");
    let th = spawn_cli(&h.socket, ["--text", "hello", "--timeout-ms", "700"].map(String::from).into());
    let pushed = wait_for_event(&mut win, "clip.write", Duration::from_secs(5));
    assert!(pushed["kind"] == "text" && pushed["text"] == "hello" && pushed["req"].as_str().unwrap().starts_with('c'), "{pushed}");
    let ((code, ans, _), secs) = th.join().unwrap();
    assert!(code == 2 && ans.as_ref().is_some_and(|a| a["ok"] == 0 && a["error"] == "timeout") && (0.6..=1.7).contains(&secs), "{ans:?} {secs}");
    let req = pushed["req"].as_str().unwrap();
    let late = win.call(json!({"op": "clipboard.done", "req": req, "ok": true, "kind": "text", "bytes": 5}));
    assert!(late["ok"] == 0 && late["error"] == "unknown_request", "{late}");
    assert_eq!(win.call(json!({"op": "clipboard.done", "req": req, "ok": true, "kind": "text", "bytes": 5}))["error"], "unknown_request");
}

#[test]
fn a_window_that_goes_away_while_the_host_waits_ends_the_wait_with_no_window() {
    let folder = Folder::new();
    let h = host(&folder, Start { sessions: 1, producing: 0, ..Start::default() });
    let mut win = double(&h, "gui");
    let th = spawn_cli(&h.socket, ["--text", "hello", "--timeout-ms", "20000"].map(String::from).into());
    wait_for_event(&mut win, "clip.write", Duration::from_secs(5));
    drop(win);
    let ((_, ans, _), secs) = th.join().unwrap();
    assert!(ans.as_ref().is_some_and(|a| a["error"] == "no_window") && secs < 5.0, "{ans:?} {secs}");
}

#[test]
fn the_newest_window_gets_the_request_the_older_one_never_sees_it_and_only_the_right_confirmation_counts() {
    let folder = Folder::new();
    let h = host(&folder, Start { sessions: 1, producing: 0, ..Start::default() });
    let mut older = double(&h, "gui");
    let mut newest = double(&h, "gui");
    let th = spawn_cli(&h.socket, ["--text", "for the newest", "--timeout-ms", "6000"].map(String::from).into());
    let pushed = wait_for_event(&mut newest, "clip.write", Duration::from_secs(5));
    assert_eq!(pushed["text"], "for the newest");
    older.patience(Duration::from_millis(700));
    loop {
        match older.try_read() {
            Ok(m) => assert_ne!(m["ev"], "clip.write", "older window was sent the request"),
            Err(Ends::Silent) => break,
            Err(Ends::Closed) => panic!("older closed"),
        }
    }
    older.patience(Duration::from_secs(5));
    let req = pushed["req"].as_str().unwrap();
    let wrong_conn = older.call(json!({"op": "clipboard.done", "req": req, "ok": true, "kind": "text", "bytes": 14}));
    assert!(wrong_conn["ok"] == 0 && wrong_conn["error"] == "unknown_request", "{wrong_conn}");
    let wrong_id = newest.call(json!({"op": "clipboard.done", "req": format!("c{}", "0".repeat(16)), "ok": true, "kind": "text", "bytes": 14}));
    assert!(wrong_id["ok"] == 0 && wrong_id["error"] == "unknown_request", "{wrong_id}");
    std::thread::sleep(Duration::from_millis(200));
    assert!(!th.is_finished());
    assert_eq!(newest.call(json!({"op": "clipboard.done", "req": req, "ok": true, "kind": "text", "bytes": 14}))["ok"], 1);
    let ((code, ans, _), _) = th.join().unwrap();
    assert!(code == 0 && ans == Some(json!({"ok": 1, "kind": "text", "bytes": 14})), "{ans:?}");
}

#[test]
fn the_window_reports_its_own_failure_and_the_command_says_it() {
    let folder = Folder::new();
    let h = host(&folder, Start { sessions: 1, producing: 0, ..Start::default() });
    let mut win = double(&h, "gui");
    for (said, wanted) in [("bad_image", "bad_image"), ("too_large", "too_large"), ("write_failed", "write_failed"), ("x_error", "x_error"), ("surprise", "x_error")] {
        let th = spawn_cli(&h.socket, ["--image", "/etc/hostname", "--timeout-ms", "5000"].map(String::from).into());
        let pushed = wait_for_event(&mut win, "clip.write", Duration::from_secs(5));
        assert!(pushed["kind"] == "image" && pushed["path"] == "/etc/hostname" && pushed.get("text").is_none(), "{pushed}");
        win.ok(json!({"op": "clipboard.done", "req": &pushed["req"], "ok": false, "error": said}));
        let ((code, ans, _), _) = th.join().unwrap();
        assert!(code == 2 && ans.as_ref().is_some_and(|a| a["error"] == wanted), "{said}: {ans:?}");
    }
}

#[test]
fn the_host_refuses_malformed_requests_and_confirmations() {
    let folder = Folder::new();
    let h = host(&folder, Start { sessions: 1, producing: 0, ..Start::default() });
    let mut c = h.conn();
    let bad = [
        json!({"op": "clipboard.write"}),
        json!({"op": "clipboard.write", "kind": "text"}),
        json!({"op": "clipboard.write", "kind": "text", "text": ""}),
        json!({"op": "clipboard.write", "kind": "image", "path": "relative.png"}),
        json!({"op": "clipboard.write", "kind": "text", "text": "x", "path": "/a"}),
        json!({"op": "clipboard.write", "kind": "text", "text": "x", "timeout_ms": 0}),
        json!({"op": "clipboard.write", "kind": "text", "text": "x", "extra": 1}),
        json!({"op": "clipboard.done"}),
        json!({"op": "clipboard.done", "req": "c1", "ok": 1}),
        json!({"op": "clipboard.done", "req": "c1", "ok": true, "width": 0}),
    ];
    for req in bad {
        let ans = c.call(req.clone());
        assert!(ans["ok"] == 0 && matches!(ans["error"].as_str(), Some("bad_request" | "invalid_request" | "bad_field" | "unknown_request")), "{req}: {ans}");
    }
    assert_eq!(c.call(json!({"op": "clipboard.done", "req": "cabcdef", "ok": true}))["error"], "unknown_request");
    let ops = c.ok(json!({"op": "hello"}))["ops"].as_array().unwrap().clone();
    assert!(ops.contains(&json!("clipboard.write")) && ops.contains(&json!("clipboard.done")));
}

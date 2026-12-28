//! `lico clipboard read` and the hidden job `clipboard_read` through the real executable (`M02-P04`, `S04a`, `XF-04`).

use super::{alone, mode};
use lico_png::testing::read_png;
use lico_stage::pictures::{forged_head, make_png};
use lico_stage::{proc, repo, Display, Folder, Owners};
use serde_json::{json, Value};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const ROUTES: [(&str, [&str; 2]); 2] = [("cmd", ["clipboard", "read"]), ("job", ["xjob", "clipboard_read"])];

struct ContGuard(i32);
impl Drop for ContGuard {
    fn drop(&mut self) {
        proc::signal(self.0, libc::SIGCONT);
    }
}

#[track_caller]
fn lico(route: [&str; 2], args: &[&str], display: Option<&str>, cwd: Option<&Path>, umask: Option<u32>) -> (i32, Value) {
    let mut cmd = alone(&[&route[..], args].concat());
    if let Some(d) = display {
        cmd.env("DISPLAY", d);
    }
    if let Some(c) = cwd {
        cmd.current_dir(c);
    }
    if let Some(m) = umask {
        // SAFETY: `umask` is async-signal-safe between fork and exec.
        unsafe {
            cmd.pre_exec(move || {
                libc::umask(m as libc::mode_t);
                Ok(())
            });
        }
    }
    let done = proc::run(&mut cmd, Duration::from_secs(60));
    let stdout = String::from_utf8(done.stdout).unwrap();
    let stderr = String::from_utf8_lossy(&done.stderr);
    assert!(!stdout.contains(['\u{0085}', '\u{2028}', '\u{2029}']), "unescaped separator in {stdout:?}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 1, "stdout={stdout:?} stderr={stderr:?}");
    (done.status.code().unwrap(), serde_json::from_str(lines[0]).unwrap())
}

#[track_caller]
fn both(args: &[&str], display: Option<&str>, cwd: Option<&Path>, umask: Option<u32>) -> (i32, Value) {
    let a = lico(ROUTES[0].1, args, display, cwd, umask);
    let b = lico(ROUTES[1].1, args, display, cwd, umask);
    assert_eq!(a, b);
    a
}

fn im_rgb(path: &Path) -> Vec<u8> {
    let mut cmd = Command::new("convert");
    cmd.args([path.to_str().unwrap(), "rgb:-"]).stdin(Stdio::null());
    let done = proc::run(&mut cmd, Duration::from_secs(20));
    assert_eq!(done.status.code(), Some(0), "{}", String::from_utf8_lossy(&done.stderr));
    done.stdout
}

#[test]
fn a_text_is_read_whole_through_both_routes() {
    let display = Display::sized(400, 240);
    let mut owners = Owners::new(&display);
    let cases = [
        "clipboard canary text",
        "파일을 읽습니다 안녕하세요",
        "emoji \u{1F642} and é",
        "quotes \" back\\slash\nnew line\ttab end",
        "x",
        "separators \u{2028} and \u{2029} and \u{0085} and \x0b and \x0c end",
    ];
    for text in cases {
        owners.own(text.as_bytes(), "clipboard", None);
        let (code, ans) = both(&["--kind", "text"], Some(&display.name), None, None);
        assert_eq!(code, 0, "{ans}");
        assert_eq!(ans, json!({"ok": 1, "kind": "text", "selection": "clipboard", "text": text, "bytes": text.len()}));
    }
    let (code, ans) = both(&[], Some(&display.name), None, None);
    assert!(code == 0 && ans["kind"] == "text" && ans["selection"] == "clipboard", "{ans}");
}

#[test]
fn the_two_selections_hold_different_texts_and_each_read_gets_its_own() {
    let display = Display::sized(400, 240);
    let mut owners = Owners::new(&display);
    owners.own(b"the clipboard text", "clipboard", None);
    owners.own(b"the primary text", "primary", None);
    assert_eq!(both(&["--selection", "clipboard"], Some(&display.name), None, None).1["text"], "the clipboard text");
    let (code, ans) = both(&["--selection", "primary"], Some(&display.name), None, None);
    assert!(code == 0 && ans["text"] == "the primary text" && ans["selection"] == "primary", "{ans}");
    assert_eq!(both(&[], Some(&display.name), None, None).1["text"], "the clipboard text");
}

#[test]
fn the_text_limit_is_exact_and_nothing_is_cut() {
    let display = Display::sized(400, 240);
    let mut owners = Owners::new(&display);
    owners.own(&vec![b'a'; 65536], "clipboard", None);
    let (code, ans) = both(&[], Some(&display.name), None, None);
    assert!(code == 0 && ans["bytes"] == 65536, "{ans}");
    owners.own(&vec![b'a'; 65537], "clipboard", None);
    let (code, ans) = both(&[], Some(&display.name), None, None);
    assert!(code == 2 && ans["error"] == "too_large" && ans.get("text").is_none(), "{ans}");
    owners.own("가나다".as_bytes(), "clipboard", None);
    assert_eq!(both(&["--max-bytes", "9"], Some(&display.name), None, None).0, 0);
    let (code, ans) = both(&["--max-bytes", "8"], Some(&display.name), None, None);
    assert!(code == 2 && ans["error"] == "too_large", "{ans}");
}

#[test]
fn an_empty_text_and_no_owner_are_empty() {
    let display = Display::sized(400, 240);
    let mut owners = Owners::new(&display);
    owners.own(b"", "clipboard", None);
    let (code, ans) = both(&[], Some(&display.name), None, None);
    assert!(code == 2 && ans["error"] == "empty", "{ans}");
    let path = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".into());
    let mut probe = Command::new("xclip");
    probe.args(["-selection", "primary", "-o"]).env_clear().env("DISPLAY", &display.name).env("PATH", &path).stdin(Stdio::null());
    assert_ne!(proc::run(&mut probe, Duration::from_secs(5)).status.code(), Some(0));
    let (code, ans) = both(&["--selection", "primary"], Some(&display.name), None, None);
    assert!(code == 2 && ans["error"] == "empty" && ans["detail"].as_str().is_some_and(|s| !s.is_empty()), "{ans}");
}

#[test]
fn a_small_picture_is_saved_and_read_back_by_two_readers() {
    let display = Display::sized(400, 240);
    let mut owners = Owners::new(&display);
    let (png, pixels) = make_png(40, 30, false);
    owners.own(&png, "clipboard", Some("image/png"));
    let dir = Folder::new();
    for (name, route) in ROUTES {
        let out = dir.join(&format!("small-{name}.png"));
        let (code, ans) = lico(route, &["--kind", "image", "--out", out.to_str().unwrap()], Some(&display.name), None, None);
        assert_eq!(code, 0, "{ans}");
        assert_eq!(ans, json!({"ok": 1, "kind": "image", "selection": "clipboard", "path": out.to_str().unwrap(), "bytes": png.len(), "width": 40, "height": 30}));
        let written = std::fs::read(&out).unwrap();
        assert_eq!(written, png);
        let dec = read_png(&written).unwrap();
        assert!((dec.w, dec.h) == (40, 30) && dec.pix == pixels);
        assert_eq!(im_rgb(&out), pixels);
        let mut id = Command::new("identify");
        id.args(["-format", "%wx%h", out.to_str().unwrap()]).stdin(Stdio::null());
        let id_out = proc::run(&mut id, Duration::from_secs(10));
        assert!(id_out.status.code() == Some(0) && id_out.stdout == b"40x30");
    }
    let out = dir.join("auto.png");
    let (code, ans) = both(&["--kind", "auto", "--out", out.to_str().unwrap()], Some(&display.name), None, None);
    assert!(code == 0 && ans["kind"] == "image" && ans["bytes"] == png.len() && std::fs::read(&out).unwrap() == png, "{ans}");
}

#[test]
fn a_picture_over_the_request_size_arrives_whole_by_incr_and_the_limit_is_exact() {
    let display = Display::sized(400, 240);
    let mut owners = Owners::new(&display);
    let (png, pixels) = make_png(800, 900, true);
    assert!(2_000_000 < png.len() && png.len() < 3_145_728, "len={}", png.len());
    owners.own(&png, "clipboard", Some("image/png"));
    let dir = Folder::new();
    for (name, route) in ROUTES {
        let out = dir.join(&format!("big-{name}.png"));
        let (code, ans) = lico(route, &["--kind", "image", "--out", out.to_str().unwrap()], Some(&display.name), None, None);
        assert!(code == 0 && ans["bytes"] == png.len() && ans["width"] == 800 && ans["height"] == 900, "{ans}");
        let written = std::fs::read(&out).unwrap();
        assert!(written == png && read_png(&written).unwrap().pix == pixels && im_rgb(&out) == pixels);
    }
    let exact = dir.join("exact.png");
    let max_exact = png.len().to_string();
    assert_eq!(both(&["--kind", "image", "--out", exact.to_str().unwrap(), "--max-bytes", &max_exact], Some(&display.name), None, None).0, 0);
    let short = dir.join("short.png");
    let max_short = (png.len() - 1).to_string();
    let (code, ans) = both(&["--kind", "image", "--out", short.to_str().unwrap(), "--max-bytes", &max_short], Some(&display.name), None, None);
    assert!(code == 2 && ans["error"] == "too_large" && !short.exists(), "{ans}");
}

#[test]
fn a_picture_that_is_too_wide_or_not_a_png_is_refused_and_leaves_nothing() {
    let display = Display::sized(400, 240);
    let mut owners = Owners::new(&display);
    let dir = Folder::new();
    let out = dir.join("x.png");
    let out_s = out.to_str().unwrap();
    owners.own(&forged_head(9000, 20), "clipboard", Some("image/png"));
    let (code, ans) = both(&["--kind", "image", "--out", out_s], Some(&display.name), None, None);
    assert!(code == 2 && ans["error"] == "too_large", "{ans}");
    owners.own(&forged_head(8000, 8000), "clipboard", Some("image/png"));
    let (code, ans) = both(&["--kind", "image", "--out", out_s], Some(&display.name), None, None);
    assert!(code == 0 && ans["width"] == 8000 && ans["height"] == 8000, "{ans}");
    std::fs::remove_file(&out).unwrap();
    let jpeg = [b"\xff\xd8\xff\xe0".as_slice(), &b"jpeg".repeat(100)].concat();
    for blob in [b"this is not a PNG at all".repeat(20), jpeg, forged_head(0, 5), forged_head(5, 0)] {
        owners.own(&blob, "clipboard", Some("image/png"));
        let (code, ans) = both(&["--kind", "image", "--out", out_s], Some(&display.name), None, None);
        assert!(code == 2 && ans["error"] == "bad_image", "{ans}");
    }
    assert!(std::fs::read_dir(dir.path()).unwrap().count() == 0 && !out.exists());
}

#[test]
fn a_format_the_kind_cannot_use_is_unsupported_not_empty() {
    let display = Display::sized(400, 240);
    let mut owners = Owners::new(&display);
    owners.own(b"\xff\xd8\xff\xe0 jpeg bytes", "clipboard", Some("image/jpeg"));
    let dir = Folder::new();
    let jp = dir.join("j.png");
    for kind in ["image", "auto", "text"] {
        let mut args = vec!["--kind", kind];
        if kind != "text" {
            args.extend(["--out", jp.to_str().unwrap()]);
        }
        let (code, ans) = both(&args, Some(&display.name), None, None);
        assert!(code == 2 && ans["error"] == "unsupported_format", "{kind}: {ans}");
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    owners.own(b"<b>html</b>", "clipboard", Some("text/html"));
    let (code, ans) = both(&["--kind", "text"], Some(&display.name), None, None);
    assert!(code == 2 && ans["error"] == "unsupported_format", "{ans}");
    owners.own(b"just words", "clipboard", None);
    let tp = dir.join("t.png");
    let (code, ans) = both(&["--kind", "image", "--out", tp.to_str().unwrap()], Some(&display.name), None, None);
    assert!(code == 2 && ans["error"] == "unsupported_format" && std::fs::read_dir(dir.path()).unwrap().count() == 0, "{ans}");
    let (code, ans) = both(&["--kind", "auto", "--out", tp.to_str().unwrap()], Some(&display.name), None, None);
    assert!(code == 0 && ans["kind"] == "text" && ans["text"] == "just words" && std::fs::read_dir(dir.path()).unwrap().count() == 0, "{ans}");
}

#[test]
fn an_owner_that_never_answers_gives_timeout_within_the_limit_and_a_second() {
    let display = Display::sized(400, 240);
    let mut owners = Owners::new(&display);
    let pid = owners.own(b"never delivered", "clipboard", None);
    proc::signal(pid, libc::SIGSTOP);
    let _cont = ContGuard(pid);
    for (_, route) in ROUTES {
        let started = Instant::now();
        let (code, ans) = lico(route, &["--timeout-ms", "400"], Some(&display.name), None, None);
        let took = started.elapsed().as_secs_f64();
        assert!(code == 2 && ans["error"] == "timeout" && (0.4..1.4).contains(&took), "{ans} took={took:.3}");
    }
}

#[test]
fn the_file_is_private_never_follows_a_link_and_the_path_is_absolute() {
    let display = Display::sized(400, 240);
    let mut owners = Owners::new(&display);
    let (png, _) = make_png(9, 7, false);
    owners.own(&png, "clipboard", Some("image/png"));
    for umask in [0o022u32, 0o077] {
        let dir = Folder::new();
        for (name, route) in ROUTES {
            let out = dir.join(&format!("mode-{name}.png"));
            assert_eq!(lico(route, &["--kind", "image", "--out", out.to_str().unwrap()], Some(&display.name), None, Some(umask)).0, 0);
            assert_eq!(mode(&out), 0o600);
            let rel = format!("rel-{name}.png");
            let (code, ans) = lico(route, &["--kind", "image", "--out", &rel], Some(&display.name), Some(dir.path()), Some(umask));
            let abs = dir.join(&rel);
            assert!(code == 0 && ans["path"] == abs.to_str().unwrap() && std::fs::read(&abs).unwrap() == png, "{ans}");
        }
        let secret = dir.join("target.txt");
        std::fs::write(&secret, "CANARY-untouched").unwrap();
        let link = dir.join("link.png");
        std::os::unix::fs::symlink(&secret, &link).unwrap();
        assert_eq!(lico(ROUTES[0].1, &["--kind", "image", "--out", link.to_str().unwrap()], Some(&display.name), None, Some(umask)).0, 0);
        assert!(std::fs::read_to_string(&secret).unwrap() == "CANARY-untouched" && !std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink() && std::fs::read(&link).unwrap() == png);
        let missing = dir.join("no/such/x.png");
        let (code, ans) = lico(ROUTES[0].1, &["--kind", "image", "--out", missing.to_str().unwrap()], Some(&display.name), None, Some(umask));
        assert!(code == 2 && ans["error"] == "write_failed" && !dir.join("no").exists(), "{ans}");
        assert!(!std::fs::read_dir(dir.path()).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().ends_with(".tmp")));
    }
}

#[test]
fn no_display_says_so() {
    for (_, route) in ROUTES {
        let (code, ans) = lico(route, &["--kind", "text"], None, None, None);
        assert!(code == 2 && ans["error"] == "no_display" && ans["detail"].as_str().is_some_and(|s| !s.is_empty()), "{ans}");
    }
}

#[test]
fn usage_errors_are_one_json_line_with_exit_1_and_make_no_file() {
    let cases: &[&[&str]] = &[
        &["--selection"], &["--kind"], &["--out"], &["--max-bytes"], &["--timeout-ms"],
        &["--selection", "secondary"], &["--kind", "png"], &["--max-bytes", "0"], &["--max-bytes", "-5"], &["--max-bytes", "x"],
        &["--timeout-ms", "0"], &["--timeout-ms", "1.5"],
        &["--selection", "primary", "--selection", "primary"], &["--kind", "text", "--kind", "text"],
        &["--max-bytes", "9", "--max-bytes", "9"], &["--timeout-ms", "9", "--timeout-ms", "9"],
        &["--kind", "image", "--out", "a.png", "--out", "b.png"],
        &["--kind", "image"], &["--kind", "auto"], &["--out", "x.png"], &["--kind", "text", "--out", "x.png"],
        &["--bogus"], &["stray"],
    ];
    for args in cases {
        let dir = Folder::new();
        for (_, route) in ROUTES {
            let (code, ans) = lico(route, args, None, Some(dir.path()), None);
            assert!(code == 1 && ans["ok"] == 0 && ans["error"] == "usage" && ans["detail"].as_str().is_some_and(|s| !s.is_empty()), "{args:?}: {ans}");
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}

#[test]
fn write_is_not_there_yet_and_the_usage_text_names_the_read_but_not_the_hidden_job() {
    for args in [&["clipboard", "write", "x"][..], &["clipboard"], &["clipboard", "paste"]] {
        let done = proc::run(&mut alone(args), Duration::from_secs(20));
        let ans: Value = serde_json::from_slice(&done.stdout).unwrap();
        assert!(done.status.code() == Some(1) && ans["error"] == "usage", "{args:?}: {ans}");
    }
    let help = proc::run(&mut alone(&["help"]), Duration::from_secs(20));
    let combined = format!("{}{}", String::from_utf8_lossy(&help.stdout), String::from_utf8_lossy(&help.stderr));
    assert!(combined.contains("clipboard read") && !combined.contains("xjob"), "{combined}");
    let mut git = Command::new("git");
    git.args(["-C", repo().to_str().unwrap(), "ls-files", "*README*"]).stdin(Stdio::null());
    let out = proc::run(&mut git, Duration::from_secs(10));
    assert_eq!(out.status.code(), Some(0));
    let tracked: Vec<String> = String::from_utf8_lossy(&out.stdout).split_whitespace().map(str::to_string).collect();
    assert!(!tracked.is_empty());
    for name in tracked {
        let raw = std::fs::read(repo().join(&name)).unwrap();
        assert!(!String::from_utf8_lossy(&raw).contains("xjob"), "{name}");
    }
}

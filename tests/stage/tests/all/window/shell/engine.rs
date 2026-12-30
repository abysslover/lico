//! The window with the engine of the browser itself. What needs the real engine or a build with the feature `install_seam` is ignored in a run of the suite and is started by hand:
//!
//!     LICO_REAL_ENGINE_DIR=FOLDER [LICO_PICTURES=FOLDER] cargo test -p lico-stage --test stage_window -- --ignored --nocapture shell::engine::real
//!     [LICO_SEAM_BIN=PROGRAM] [LICO_PICTURES=FOLDER] cargo test -p lico-stage --test stage_window -- --ignored --nocapture shell::engine::install
//!
//! `FOLDER` holds `moli` of the pinned release; the program with the seam is what `cargo xtask system` builds. Every page and every download comes from this machine.

use super::composition::{KEYS, TEXT};
use lico_stage::model_server::{ModelServer, Route, Routes};
use lico_stage::{build, wait_upto, Desk, Window};
use lico_xtask::sha256;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

const PAGE: &str = "<html><head><meta charset='utf-8'><title>한글 시험 페이지</title></head><body style='font-size:28px'><h1>안녕하세요 Lico</h1><p>브라우저 탭의 한글 글꼴 시험입니다.</p></body></html>";
/// A page that tells its server every value of its field.
const FIELD: &str = "<html><head><meta charset='utf-8'><title>input</title></head><body style='margin:0'><input id='f' style='position:absolute;left:10px;top:10px;width:420px;height:44px;font-size:28px'><script>document.getElementById('f').addEventListener('input',function(e){fetch('/v?x='+encodeURIComponent(e.target.value))});</script></body></html>";

fn picture(window: &Window, name: &str) {
    if let Some(folder) = std::env::var_os("LICO_PICTURES").map(PathBuf::from) {
        std::fs::create_dir_all(&folder).unwrap();
        window.shot().png(&folder.join(name));
    }
}

fn runs_the_real_engine(desk: &Desk) {
    let given = PathBuf::from(std::env::var_os("LICO_REAL_ENGINE_DIR").expect("LICO_REAL_ENGINE_DIR names the folder of the real engine"));
    let folder = desk.folder.join("home/engine");
    lico_stage::seeds::private_folder(&folder);
    lico_testkit::copied(&given.join("moli"), &folder.join("moli"));
    std::fs::set_permissions(folder.join("moli"), std::fs::Permissions::from_mode(0o700)).unwrap();
    desk.browser_setting(json!({"engine_dir": folder}));
}

fn pages() -> ModelServer {
    let page = |text: &str| Route::text("200 OK", "text/html; charset=utf-8", text);
    ModelServer::new(Routes::from([("/".into(), page(PAGE)), ("/input".into(), page(FIELD))]))
}

/// What the browser part of the window says once its header holds `part`.
#[track_caller]
fn header(window: &Window, part: &str) -> String {
    let mut last = Value::Null;
    let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        wait_upto(Duration::from_secs(25), || {
            last = window.browser();
            last["header"].as_str().filter(|header| header.contains(part)).map(str::to_string)
        })
    }));
    found.unwrap_or_else(|_| panic!("no {part:?} in the header: {last}"))
}

#[track_caller]
fn drawn(window: &Window) -> Value {
    window.until_upto(Duration::from_secs(25), |u| u["browser"]["tabs"].as_array().is_some_and(|tabs| tabs.iter().any(|t| t["decoded"] == true)))["browser"].take()
}

fn memory(pid: i32, name: &str) -> f64 {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
    status.lines().find_map(|l| l.strip_prefix(name)?.split_whitespace().next()?.parse::<f64>().ok()).unwrap() / 1024.0
}

/// MEASURED: what a page of the real engine costs the window at four sizes, with Korean in the page and in its title.
#[test]
#[ignore = "needs the real engine: see the head of this file"]
fn real_pages_are_drawn_at_four_sizes() {
    let server = pages();
    for (scale, width, height, full) in [("1", 1200, 800, false), ("2", 2400, 1600, false), ("1", 1920, 1080, true), ("2", 3840, 2160, true)] {
        let desk = Desk::sized(width, height);
        desk.set("WINIT_X11_SCALE_FACTOR", scale);
        runs_the_real_engine(&desk);
        let window = desk.open();
        if full {
            window.display.resize(window.id(), width.into(), height.into());
        }
        window.quiet(Duration::from_millis(500));
        let idle = memory(window.pid(), "VmRSS:");
        window.open_page(&format!("http://localhost:{}/", server.port), true);
        drawn(&window);
        header(&window, "한글 시험 페이지");
        window.quiet(Duration::from_millis(500));
        let b = window.browser();
        let (shown, peak) = (memory(window.pid(), "VmRSS:"), memory(window.pid(), "VmHWM:"));
        println!(
            "{width}x{height} at scale {scale}: page {}x{} px, picture {} bytes; the window has {idle:.1} MiB idle, {shown:.1} MiB with the tab, at most {peak:.1} MiB",
            b["rect"][2], b["rect"][3], b["tabs"][0]["png_bytes"]
        );
        picture(&window, &format!("real_page_{width}x{height}_scale{scale}.png"));
    }
}

/// The person clicks the field of a page and composes Korean: the page is given the committed text.
#[test]
#[ignore = "needs the real engine: see the head of this file"]
fn real_page_is_given_the_korean_that_is_typed() {
    let server = pages();
    let desk = Desk::new();
    desk.with_input_method();
    runs_the_real_engine(&desk);
    let window = desk.open();
    window.open_page(&format!("http://localhost:{}/input", server.port), true);
    let rect = drawn(&window)["rect"].take();
    std::thread::sleep(Duration::from_secs(1)); // the script of the page runs after its first picture
    window.click((rect[0].as_f64().unwrap() + 60.0, rect[1].as_f64().unwrap() + 30.0));
    window.until(|u| u["browser"]["page_focus"] == true);
    std::thread::sleep(Duration::from_millis(450));
    window.key("shift+space");
    std::thread::sleep(Duration::from_millis(250));
    window.display.keys(&KEYS, Duration::from_millis(60));
    let values = || server.got().iter().filter_map(|got| got.path.strip_prefix("/v?x=").map(decoded)).collect::<Vec<_>>();
    let full = wait_upto(Duration::from_secs(10), || values().last().filter(|last| last.trim() == TEXT.trim()).cloned());
    println!("the page had {} events of its field, the last with {full:?}", values().len());
    picture(&window, "real_page_korean.png");
}

fn decoded(text: &str) -> String {
    let mut parts = text.split('%');
    let mut out = parts.next().unwrap().as_bytes().to_vec();
    for part in parts {
        out.push(u8::from_str_radix(&part[..2], 16).unwrap());
        out.extend(part[2..].bytes());
    }
    String::from_utf8(out).unwrap()
}

/// A release in the shape of Moli's on this machine, with the stand-in of the engine. It is sent when the sender says so: until then its server takes no connection.
fn release(desk: &Desk, right: bool) -> std::sync::mpsc::Sender<()> {
    let name = "moli-v1.1.25-x86_64-unknown-linux-gnu";
    let folder = desk.folder.folder(&format!("release/{name}/licenses"));
    let folder = folder.parent().unwrap();
    lico_testkit::copied(&build().join("lico-fake-engine"), &folder.join("moli"));
    std::fs::write(folder.join("README.md"), "a readme\n").unwrap();
    std::fs::write(folder.join("licenses/NOTICE.txt"), "a notice\n").unwrap();
    let archive = desk.folder.join("release.tar.gz");
    assert!(std::process::Command::new("tar").arg("-czf").arg(&archive).arg("-C").arg(folder.parent().unwrap()).arg(name).status().unwrap().success());
    let hash = |path: &Path| sha256::hex(&std::fs::read(path).unwrap());
    let bytes = std::fs::read(&archive).unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let seam = json!({
        "url": format!("http://127.0.0.1:{}/a.tar.gz", listener.local_addr().unwrap().port()),
        "archive_sha256": if right { hash(&archive) } else { "0".repeat(64) },
        "engine_sha256": hash(&folder.join("moli")),
        "max_archive": 64 << 20,
    });
    let file = desk.folder.join("seam.json");
    std::fs::write(&file, seam.to_string()).unwrap();
    desk.set("LICO_INSTALL_SEAM_FILE", file);
    let (go, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        if wait.recv().is_err() {
            return;
        }
        for mut stream in listener.incoming().flatten() {
            let _ = stream.read(&mut [0u8; 4096]);
            let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", bytes.len()).as_bytes());
            let _ = stream.write_all(&bytes);
        }
    });
    go
}

fn with_the_seam(desk: &Desk) -> Window {
    let program = std::env::var_os("LICO_SEAM_BIN").map(PathBuf::from).unwrap_or_else(|| build().join("../../system/release/lico"));
    assert!(program.exists(), "{} is not built: `cargo xtask system` builds it", program.display());
    desk.open_with(&program)
}

#[test]
#[ignore = "needs the program with the install seam: see the head of this file"]
fn install_is_told_while_it_runs_and_the_page_comes_after_it() {
    let desk = Desk::new();
    let go = release(&desk, true);
    let window = with_the_seam(&desk);
    let tab = window.open_page("https://pages.test/start", false);
    let said = header(&window, "installing the browser engine (about 46 MB from 127.0.0.1:");
    assert!(said.contains("SHA-256 starts") && !said.rsplit('|').next().unwrap().contains('?'), "{said}");
    picture(&window, "installing.png");
    go.send(()).unwrap();
    window.until_upto(Duration::from_secs(25), |u| u["browser"]["tabs"].as_array().is_some_and(|tabs| tabs.iter().any(|t| t["id"] == tab.as_str() && t["decoded"] == true && t["painted"].as_u64() >= Some(1))));
    let said = header(&window, "| ready");
    assert!(!said.contains("installing"), "{said}");
    picture(&window, "installed.png");
}

#[test]
#[ignore = "needs the program with the install seam: see the head of this file"]
fn install_of_a_wrong_archive_is_told_as_a_matter_of_security_with_the_way_by_hand() {
    let desk = Desk::new();
    let go = release(&desk, false);
    go.send(()).unwrap();
    let window = with_the_seam(&desk);
    window.open_page("https://pages.test/start", false);
    let said = header(&window, "SECURITY: the engine could not be installed");
    assert!(said.contains("by hand: download https://github.com/"), "{said}");
    picture(&window, "not_installed.png");
}

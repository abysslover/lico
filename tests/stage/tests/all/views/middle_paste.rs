//! M02-P04 S06 (XF-06): middle-button press over the input box pastes PRIMARY at the caret once (never on release), leaves CLIPBOARD and selected transcript lines untouched, ignores presses
//! outside the box, right-button presses, open menus, and start screens, and never creates a picture chip from CLIPBOARD when PRIMARY is empty or holds text.

use lico_stage::menus::SESSION;
use lico_stage::{claude_args, new_session, wait_until, Desk, Window};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

struct Owners {
    display: String,
    dir: PathBuf,
    seq: usize,
    made: Vec<(Child, String)>,
}

impl Owners {
    fn new(display: &str, dir: &Path) -> Self {
        Self { display: display.to_string(), dir: dir.to_path_buf(), seq: 0, made: Vec::new() }
    }

    fn own(&mut self, window: &Window, data: &[u8], selection: &str, target: Option<&str>) {
        let mut i = 0;
        while i < self.made.len() {
            if self.made[i].1 == selection {
                let (mut proc, _) = self.made.remove(i);
                let _ = proc.kill();
                let _ = proc.wait();
            } else {
                i += 1;
            }
        }
        let atom = selection.to_ascii_uppercase();
        let prev = window.display.selection_owner(&atom);
        let file = self.dir.join(format!("owned_{}", self.seq));
        self.seq += 1;
        std::fs::write(&file, data).unwrap();
        let mut cmd = Command::new("xclip");
        cmd.args(["-quiet", "-selection", selection]);
        if let Some(t) = target {
            cmd.args(["-t", t]);
        }
        let path = std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into());
        cmd.arg("-i").arg(&file).env_clear().env("DISPLAY", &self.display).env("PATH", path);
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let child = cmd.spawn().expect("xclip is installed");
        self.made.push((child, selection.to_string()));
        wait_until(|| {
            let cur = window.display.selection_owner(&atom);
            cur != 0 && cur != prev
        });
    }

    fn nothing(&mut self) {
        for (mut proc, _) in self.made.drain(..) {
            let _ = proc.kill();
            let _ = proc.wait();
        }
    }
}

impl Drop for Owners {
    fn drop(&mut self) {
        self.nothing();
    }
}

fn make_png(w: u32, h: u32) -> Vec<u8> {
    let mut enc = lico_png::PngEncoder::new(Vec::new(), w, h).unwrap();
    let row = vec![0x40u8; (w * 3) as usize];
    for _ in 0..h {
        enc.push_row(&row).unwrap();
    }
    enc.finish().unwrap()
}

fn rect(value: &Value) -> [f64; 4] {
    [0, 1, 2, 3].map(|i| value[i].as_f64().unwrap_or_else(|| panic!("no rect: {value}")))
}

fn editor(window: &Window) -> Value {
    window.ui()["editor"].take()
}

fn box_point(window: &Window) -> (f64, f64) {
    let r = rect(&window.when(|u| u["editor"]["rect"].is_array().then(|| u["editor"]["rect"].clone())));
    ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0)
}

fn press(window: &Window, at: (f64, f64), button: u8) {
    let (x, y, ..) = window.display.place(window.id());
    window.display.point(at.0.trunc() + f64::from(x), at.1.trunc() + f64::from(y));
    window.display.press(button, 1);
}

fn slow_middle(window: &Window, at: (f64, f64)) {
    let since = window.frames();
    let (x, y, ..) = window.display.place(window.id());
    window.display.point(at.0.trunc() + f64::from(x), at.1.trunc() + f64::from(y));
    window.display.button(2, true);
    std::thread::sleep(Duration::from_millis(200));
    window.display.button(2, false);
    window.settle(since, 400);
}

fn snap(window: &Window) -> (Value, Value, Value, Value) {
    let u = window.ui();
    (u["editor"]["text"].clone(), u["editor"]["cursor"].clone(), u["selection"].clone(), u["menu"]["open"].clone())
}

fn nothing_happens(window: &Window, before: &(Value, Value, Value, Value), what: &str) {
    std::thread::sleep(Duration::from_millis(80));
    let now = snap(window);
    assert_eq!(&now, before, "{what}: now={now:?} before={before:?}");
}

#[test]
fn a_middle_press_over_the_box_pastes_primary_once_at_caret_and_leaves_selection_and_clipboard_alone() {
    let desk = Desk::new();
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), desk.folder.join("log").into()]);
    desk.host(0, &args);

    let mut conn = desk.conn();
    let (sid_a, _) = new_session(&mut conn, "claude", json!({"name": "alpha"}));
    let (sid_b, _) = new_session(&mut conn, "claude", json!({"name": "beta"}));
    let (_sid_c, _) = new_session(&mut conn, "claude", json!({"name": "gamma"}));

    let window = desk.open();
    let mut owners = Owners::new(&window.display.name, desk.folder.path());
    window.until(|u| u["rows"].as_array().is_some_and(|r| r.len() == 3));
    window.click(window.tab_body(&sid_a));
    assert_eq!(window.ui()["selected"], sid_a);

    // (1) PRIMARY and CLIPBOARD hold different texts: middle press takes PRIMARY once at the caret; CLIPBOARD stays untouched.
    owners.own(&window, b"CLIP", "clipboard", None);
    owners.own(&window, b"MIDDLE", "primary", None);
    window.type_text("xz");
    window.key("Left");
    assert_eq!(editor(&window)["cursor"], 1);
    press(&window, box_point(&window), 2);
    let state = window.until(|u| u["editor"]["text"] == "xMIDDLEz")["editor"].take();
    assert_eq!(state["cursor"], 1 + "MIDDLE".len());
    std::thread::sleep(Duration::from_millis(100));
    assert!(editor(&window)["text"] == "xMIDDLEz" && editor(&window)["cursor"] == 7, "one press is one paste");
    assert_eq!(window.display.selection_text("CLIPBOARD").as_deref(), Some("CLIP"));

    // Release does nothing: holding the middle button 200 ms and releasing pastes once.
    window.key("ctrl+u");
    window.type_text("xz");
    window.key("Left");
    slow_middle(&window, box_point(&window));
    window.until(|u| u["editor"]["text"] == "xMIDDLEz");
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(editor(&window)["text"], "xMIDDLEz", "release did not paste again");

    // (2) Middle press does not disturb selected transcript lines.
    window.key("ctrl+u");
    for word in ["one", "two"] {
        window.type_text(word);
        window.until(|u| u["editor"]["text"] == word);
        window.key("Return");
        window.until(|u| u["editor"]["text"] == "");
    }
    let lines = window.when(|u| u["layout"]["lines"].as_array().filter(|l| l.len() >= 3).cloned());
    let y0 = (lines[0][0].as_f64().unwrap() + lines[0][1].as_f64().unwrap()) / 2.0;
    let y1 = (lines[1][0].as_f64().unwrap() + lines[1][1].as_f64().unwrap()) / 2.0;
    window.drag((500.0, y0), (500.0, y1), 2);
    let selection = window.when(|u| u["selection"].as_str().map(str::to_string));
    press(&window, box_point(&window), 2);
    window.until(|u| u["editor"]["text"] == "MIDDLE");
    assert_eq!(window.ui()["selection"], selection, "selected lines stay as they are");

    // (3) Outside the box (tab strip, output line, menu bar, margins) and right button over the box do nothing.
    let before = snap(&window);
    let r = rect(&editor(&window)["rect"]);
    let title = rect(&window.ui()["menu"]["titles"][0]["rect"]);
    let elsewhere = [
        ("list", window.tab_body(&sid_b)),
        ("output line", (500.0, y0)),
        ("menu bar", ((title[0] + title[2]) / 2.0, (title[1] + title[3]) / 2.0)),
        ("left of the box", (r[0] - 2.0, (r[1] + r[3]) / 2.0)),
        ("right of the box", (r[2] + 2.0, (r[1] + r[3]) / 2.0)),
        ("below the box", ((r[0] + r[2]) / 2.0, r[3] + 1.0)),
    ];
    for (what, pt) in elsewhere {
        press(&window, pt, 2);
        nothing_happens(&window, &before, what);
    }
    assert_eq!(window.ui()["selected"], sid_a, "middle press over another tab did not switch sessions");
    press(&window, box_point(&window), 3);
    nothing_happens(&window, &before, "right button over the box");

    // (5) Open menu: middle press is ignored and the menu stays open.
    window.click_menu_title(SESSION);
    window.until(|u| u["menu"]["open"] == SESSION);
    window.clicks(box_point(&window), 2, 1);
    std::thread::sleep(Duration::from_millis(250));
    assert!(window.ui()["menu"]["open"] == SESSION && editor(&window)["text"] == "MIDDLE");
    window.close_menu();

    // (4) PRIMARY empty while CLIPBOARD holds PNG: "Nothing to paste.", no picture/chip.
    let png = make_png(40, 30);
    owners.nothing();
    owners.own(&window, &png, "clipboard", Some("image/png"));
    window.key("ctrl+u");
    press(&window, box_point(&window), 2);
    window.until(|u| u["editor"]["note"] == "Nothing to paste.");
    let ed = editor(&window);
    assert!(ed["picture"].is_null() && ed["chip"].is_null() && ed["text"] == "", "{ed}");

    // PRIMARY holds text while CLIPBOARD holds PNG: text pastes, still no picture/chip.
    owners.own(&window, b"words", "primary", None);
    press(&window, box_point(&window), 2);
    window.until(|u| u["editor"]["text"] == "words");
    let ed = editor(&window);
    assert!(ed["picture"].is_null() && ed["chip"].is_null(), "{ed}");

    // Start screen has no box: middle press there does nothing.
    window.key("ctrl+u");
    for _ in 0..2 {
        if window.ui()["selected"] == sid_a {
            window.key("Escape");
        }
    }
    window.until(|u| u["selected"] != sid_a);
    let list_w = window.ui()["layout"]["list_w"].as_f64().unwrap_or(330.0);
    window.clicks((list_w + 200.0, 200.0), 2, 1);
    std::thread::sleep(Duration::from_millis(250));
    assert!(window.ui()["selected"] != sid_a && editor(&window)["text"] == "");
}

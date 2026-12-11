use super::*;
use std::os::unix::fs::PermissionsExt;

extern "C" {
    fn umask(mask: u32) -> u32;
}

fn req(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

#[test]
fn the_tabs_help_names_the_size_and_the_engine_of_the_pin() {
    // `lico-browser-view` does not know the pin; this is where the two meet (M20): the help says the size the install says, and names the engine the list names
    let help = lico_browser_view::Tab::new().help_lines().join("\n");
    assert!(help.contains(&format!("about {} MB", pack::size_mb())), "{help}");
    assert!(help.contains("Moli engine") && pack::label().starts_with("Moli "), "{help}");
}

#[test]
fn the_four_operations_accept_exactly_their_fields_and_refuse_unknown_ones() {
    assert!(valid("browser.open", &req(json!({"op": "browser.open", "url": "https://a.test/"}))));
    assert!(valid("browser.open", &req(json!({"op": "browser.open", "v": 1, "id": "x", "url": "https://a.test/", "local": true}))));
    assert!(valid("browser.list", &req(json!({"op": "browser.list"}))));
    assert!(valid("browser.close", &req(json!({"op": "browser.close", "tab": "b12"}))));
    assert!(valid("browser.shot", &req(json!({"op": "browser.shot", "tab": "b1", "path": "/tmp/a.png"}))));
    for (op, bad) in [
        ("browser.open", json!({"op": "browser.open"})),
        ("browser.open", json!({"op": "browser.open", "url": ""})),
        ("browser.open", json!({"op": "browser.open", "url": 5})),
        ("browser.open", json!({"op": "browser.open", "url": "https://a.test/", "local": "yes"})),
        ("browser.open", json!({"op": "browser.open", "url": "https://a.test/", "extra": 1})),
        ("browser.open", json!({"op": "browser.open", "url": "x".repeat(2049)})),
        ("browser.list", json!({"op": "browser.list", "tab": "b1"})),
        ("browser.close", json!({"op": "browser.close"})),
        ("browser.close", json!({"op": "browser.close", "tab": "b0"})),
        ("browser.shot", json!({"op": "browser.shot", "tab": "b1"})),
        ("browser.shot", json!({"op": "browser.shot", "path": "/tmp/a.png"})),
        ("browser.shot", json!({"op": "browser.shot", "tab": "b1", "path": "a.png"})),
        ("browser.nothing", json!({"op": "browser.nothing"})),
    ] {
        assert!(!valid(op, &req(bad.clone())), "{bad}");
    }
    assert!(!valid("browser.open", &req(json!({"op": "browser.open", "v": 2, "url": "https://a.test/"}))));
}

#[test]
fn a_tab_id_and_a_picture_path_have_one_shape() {
    for ok in ["b1", "b9", "b10", "b999999"] {
        assert!(valid_tab_id(&json!(ok)), "{ok}");
    }
    for bad in ["", "b", "b0", "b01", "B1", "b-1", "b1 ", "tab1", "b1234567", "../b1"] {
        assert!(!valid_tab_id(&json!(bad)), "{bad:?}");
    }
    assert!(!valid_tab_id(&json!(1)) && !valid_tab_id(&Value::Null));
    for ok in ["/tmp/a.png", "/a", "/u/pics/page one.png"] {
        assert!(valid_shot_path(&json!(ok)), "{ok}");
    }
    for bad in ["", "a.png", "./a.png", "/tmp/../etc/x", "/tmp/./x", "/tmp/", "/tmp/a\n.png", "/tmp/a\u{0}.png", &format!("/{}", "a".repeat(1024))] {
        assert!(!valid_shot_path(&json!(bad)), "{bad:?}");
    }
}

/// The version the tests give as the program's.
pub(crate) const VERSION: &str = "7.8.9";

/// The host's side for a test: the state directory is the folder of the test, whatever handle comes.
struct Folder(std::path::PathBuf);

impl Surface for Folder {
    fn state_dir(&self, _shared: &Opaque) -> Option<std::path::PathBuf> {
        Some(self.0.clone())
    }
}

pub(crate) fn world(name: &str) -> (std::path::PathBuf, Arc<Browser>, Opaque) {
    world_with(name, None)
}

/// A private home and state. With no `source` the self-install is switched off in the owner's setting file (so that no test downloads anything); with one, the browser installs from it.
pub(crate) fn world_with(name: &str, source: Option<Source>) -> (std::path::PathBuf, Arc<Browser>, Opaque) {
    let dir = std::env::temp_dir().join(format!("lico_browser_ops_{name}_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    let state = std::env::temp_dir().join(format!("{}_state", dir.file_name().unwrap().to_string_lossy()));
    std::fs::create_dir_all(&state).unwrap();
    let at = Where { home: dir.clone(), xdg_data: None, state_dir: state.clone() };
    let browser = match source {
        Some(src) => Browser::installing_from(at, src, Arc::new(Folder(state.clone())), VERSION),
        None => {
            std::fs::write(state.join("browser.json"), r#"{"auto_install": false}"#).unwrap();
            std::fs::set_permissions(state.join("browser.json"), std::fs::Permissions::from_mode(0o600)).unwrap();
            Browser::looking_in(at, Arc::new(Folder(state.clone())), VERSION)
        }
    };
    (dir, browser, Arc::new(0u8) as Opaque)
}

#[test]
fn an_engine_that_is_not_installed_is_a_tab_in_the_absent_phase_with_the_message_and_never_a_process() {
    let (home, browser, shared) = world("absent");
    let reply = browser.call(&shared, "browser.open", &req(json!({"op": "browser.open", "url": "https://a.test/"}))).unwrap();
    assert_eq!(reply["phase"], json!("absent"));
    assert_eq!((reply["release"].clone(), reply["download"].clone(), reply["archive_sha256"].clone(), reply["engine_sha256"].clone()), (json!("v1.1.25"), json!(ARCHIVE_URL), json!(ARCHIVE_SHA256), json!(ENGINE_SHA256)));
    assert_eq!(reply["directory"], json!(home.join(".local/share/lico/browser/moli-v1.1.25").to_string_lossy()), "where to put it");
    let listed = browser.call(&shared, "browser.list", &req(json!({"op": "browser.list"}))).unwrap();
    let tab = &listed["tabs"][0];
    assert_eq!((tab["phase"].clone(), tab["expected_sha256"].clone(), tab["download"].clone()), (json!("absent"), json!(ENGINE_SHA256), json!(ARCHIVE_URL)));
    assert!(listed["engines"].as_array().unwrap().iter().all(|e| e["running"] == json!(false)), "no engine was started");
    let asked = Instant::now();
    assert_eq!(browser.call(&shared, "browser.shot", &req(json!({"op": "browser.shot", "tab": "b1", "path": "/tmp/never.png"}))), Err("no_frame"));
    assert!(asked.elapsed() < SHOT_WAIT / 2, "a tab with no engine has no picture and says so at once, it does not wait for one");
    let closed = browser.call(&shared, "browser.close", &req(json!({"op": "browser.close", "tab": "b1"}))).unwrap();
    assert_eq!(closed["engine_stopped"], json!(false));
    assert_eq!(browser.call(&shared, "browser.close", &req(json!({"op": "browser.close", "tab": "b1"}))), Err("unknown_tab"));
}

#[test]
fn an_engine_that_is_unsafe_or_not_the_release_or_whose_setting_is_damaged_is_an_error_and_no_tab() {
    let (home, browser, shared) = world("refused");
    let open = |b: &Browser| b.call(&shared, "browser.open", &req(json!({"op": "browser.open", "url": "https://a.test/"})));
    // a file that is not the release: the hash does not match
    let dir = home.join(".local/share/lico/browser/moli-v1.1.25");
    std::fs::create_dir_all(&dir).unwrap();
    let mut at = home.clone();
    for part in dir.strip_prefix(&home).unwrap().components() {
        at.push(part);
        std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    std::fs::write(dir.join("moli"), b"not the release").unwrap();
    std::fs::set_permissions(dir.join("moli"), std::fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(open(&browser), Err("engine_not_pinned"));
    // a directory that others can write
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();
    assert_eq!(open(&browser), Err("engine_unsafe"));
    // a damaged setting is an error, not a fall back to the pinned engine
    let state = home.parent().unwrap().join(format!("{}_state", home.file_name().unwrap().to_string_lossy()));
    std::fs::write(state.join("browser.json"), "not json").unwrap();
    std::fs::set_permissions(state.join("browser.json"), std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(open(&browser), Err("engine_setting"));
    let listed = browser.call(&shared, "browser.list", &req(json!({"op": "browser.list"}))).unwrap();
    assert!(listed["tabs"].as_array().unwrap().is_empty(), "no tab is left behind by a refused open");
}

#[test]
fn an_address_the_model_refuses_is_a_bad_request_before_anything_starts() {
    let (_home, browser, shared) = world("badurl");
    for bad in ["ftp://x.test/", "javascript:alert(1)", "file:///etc/passwd", "http://user:pw@a.test/"] {
        assert_eq!(browser.call(&shared, "browser.open", &req(json!({"op": "browser.open", "url": bad}))), Err("bad_request"), "{bad}");
    }
}

fn open_absent(b: &Browser, shared: &Opaque) -> String {
    let r = b.call(shared, "browser.open", &req(json!({"op": "browser.open", "url": "https://a.test/"}))).unwrap();
    r["tab"].as_str().unwrap().to_string()
}

#[test]
fn the_window_operations_accept_exactly_their_fields() {
    let ok = |v: Value| valid(v["op"].as_str().unwrap(), &req(v.clone()));
    assert!(ok(json!({"op": "browser.show", "tab": "b1", "width": 800, "height": 600})));
    assert!(ok(json!({"op": "browser.resize", "tab": "b1", "width": 1, "height": 16384})));
    assert!(ok(json!({"op": "browser.hide", "tab": "b1"})));
    assert!(ok(json!({"op": "browser.go", "tab": "b1", "address": "a.test"})));
    assert!(ok(json!({"op": "browser.nav", "tab": "b1", "action": "reload"})));
    assert!(ok(json!({"op": "browser.watch", "tab": "b1", "seq": 0})));
    assert!(ok(json!({"op": "browser.watch", "tab": "b1", "seq": 5, "frame_seq": 3, "frame": true, "v": 1, "id": "x"})));
    for bad in [
        json!({"op": "browser.show", "tab": "b1", "width": 800}),
        json!({"op": "browser.show", "tab": "b1", "width": 0, "height": 600}),
        json!({"op": "browser.show", "tab": "b1", "width": 20000, "height": 600}),
        json!({"op": "browser.show", "tab": "b1", "width": "8", "height": 6}),
        json!({"op": "browser.hide"}),
        json!({"op": "browser.hide", "tab": "b1", "extra": 1}),
        json!({"op": "browser.go", "tab": "b1"}),
        json!({"op": "browser.go", "tab": "b1", "address": ""}),
        json!({"op": "browser.nav", "tab": "b1", "action": "stop"}),
        json!({"op": "browser.nav", "tab": "bx", "action": "back"}),
        json!({"op": "browser.watch", "tab": "b1"}),
        json!({"op": "browser.watch", "tab": "b1", "seq": -1}),
        json!({"op": "browser.watch", "tab": "b1", "seq": 1, "frame": 1}),
        json!({"op": "browser.watch", "tab": "b1", "seq": 1, "timeout": 5}),
    ] {
        assert!(!ok(bad.clone()), "{bad}");
    }
}

#[test]
fn show_resize_hide_and_nav_are_the_models_intents_and_the_viewport_is_capped_and_said() {
    let (_home, browser, shared) = world("window");
    let id = open_absent(&browser, &shared);
    let call = |op: &str, mut v: Value| {
        v["op"] = json!(op);
        v["tab"] = json!(id);
        browser.call(&shared, op, &req(v))
    };
    let r = call("browser.show", json!({"width": 3000, "height": 2000})).unwrap();
    assert_eq!((r["viewport"].clone(), r["viewport_capped"].clone()), (json!([1920, 1200]), json!(true)), "{r:?}");
    let r = call("browser.resize", json!({"width": 800, "height": 600})).unwrap();
    assert_eq!((r["viewport"].clone(), r["viewport_capped"].clone()), (json!([800, 600]), json!(false)));
    assert!(call("browser.hide", json!({})).is_ok());
    let row = &browser.call(&shared, "browser.list", &req(json!({"op": "browser.list"}))).unwrap()["tabs"][0];
    assert_eq!(row["viewport"], json!([800, 600]));
    assert!(call("browser.nav", json!({"action": "back"})).is_ok() && call("browser.nav", json!({"action": "reload"})).is_ok());
    assert_eq!(browser.call(&shared, "browser.hide", &req(json!({"op": "browser.hide", "tab": "b99"}))), Err("unknown_tab"));
    assert_eq!(browser.call(&shared, "browser.show", &req(json!({"op": "browser.show", "tab": "b99", "width": 9, "height": 9}))), Err("unknown_tab"));
}

#[test]
fn go_names_the_models_refusal_and_on_a_tab_without_an_engine_it_tries_the_engine_again() {
    let (_home, browser, shared) = world("go");
    let id = open_absent(&browser, &shared);
    let go = |address: &str| browser.call(&shared, "browser.go", &req(json!({"op": "browser.go", "tab": id, "address": address})));
    assert_eq!(go("   "), Err("address_empty"));
    assert_eq!(go("ftp://x.test/"), Err("address_scheme"));
    assert_eq!(go("http://user:pw@x.test/"), Err("address_credentials"));
    assert_eq!(go("http://a b/"), Err("address_invalid"));
    let r = go("https://b.test/").unwrap();
    assert_eq!((r["restarted"].clone(), r["phase"].clone(), r["url"].clone()), (json!(true), json!("absent"), json!("https://b.test/")), "the engine is still not installed: the message again, with the new address");
    let row = browser.call(&shared, "browser.list", &req(json!({"op": "browser.list"}))).unwrap()["tabs"][0].clone();
    assert_eq!((row["url"].clone(), row["phase"].clone()), (json!("https://b.test/"), json!("absent")));
}

#[test]
fn watch_through_the_operation_answers_hidden_gone_and_what_changed() {
    let (_home, browser, shared) = world("watchop");
    let id = open_absent(&browser, &shared);
    let watch = |seq: u64| browser.call(&shared, "browser.watch", &req(json!({"op": "browser.watch", "tab": id, "seq": seq, "frame": true}))).unwrap();
    let first = watch(0);
    assert!(first["seq"].as_u64().unwrap() >= 1 && first["tab"]["tab"] == json!(id) && first.get("png").is_none(), "{first:?}");
    browser.call(&shared, "browser.hide", &req(json!({"op": "browser.hide", "tab": id}))).unwrap();
    assert_eq!(watch(99)["hidden"], json!(true));
    browser.call(&shared, "browser.close", &req(json!({"op": "browser.close", "tab": id}))).unwrap();
    assert_eq!(watch(0)["gone"], json!(true));
}

#[test]
fn the_input_operation_accepts_exactly_what_a_kind_needs() {
    let ok = |v: Value| valid("browser.input", &req(v));
    assert!(ok(json!({"op": "browser.input", "tab": "b1", "kind": "move", "x": 10, "y": 20})));
    assert!(ok(json!({"op": "browser.input", "tab": "b1", "kind": "down", "x": 1, "y": 2, "button": "left", "clicks": 2})));
    assert!(ok(json!({"op": "browser.input", "tab": "b1", "kind": "up", "x": 1, "y": 2, "button": "right"})));
    assert!(ok(json!({"op": "browser.input", "tab": "b1", "kind": "wheel", "x": 1, "y": 2, "delta": -120.0})));
    assert!(ok(json!({"op": "browser.input", "tab": "b1", "kind": "key_down", "key": "Enter", "code": "Enter"})));
    assert!(ok(json!({"op": "browser.input", "tab": "b1", "kind": "key_down", "key": "a", "code": "KeyA", "text": "a"})));
    assert!(ok(json!({"op": "browser.input", "tab": "b1", "kind": "text", "text": "안녕"})));
    for bad in [
        json!({"op": "browser.input", "tab": "b1"}),
        json!({"op": "browser.input", "tab": "b1", "kind": "click", "x": 1, "y": 1}),
        json!({"op": "browser.input", "tab": "b1", "kind": "move", "x": 1}),
        json!({"op": "browser.input", "tab": "b1", "kind": "move", "x": 1, "y": 1, "text": "a"}),
        json!({"op": "browser.input", "tab": "b1", "kind": "down", "x": 1, "y": 1}),
        json!({"op": "browser.input", "tab": "b1", "kind": "down", "x": 1, "y": 1, "button": "left", "clicks": 4}),
        json!({"op": "browser.input", "tab": "b1", "kind": "wheel", "x": 1, "y": 1}),
        json!({"op": "browser.input", "tab": "b1", "kind": "wheel", "x": 1, "y": 1, "delta": 1e9}),
        json!({"op": "browser.input", "tab": "b1", "kind": "key_down"}),
        json!({"op": "browser.input", "tab": "b1", "kind": "key_down", "key": "a\nb"}),
        json!({"op": "browser.input", "tab": "b1", "kind": "key_down", "key": "a", "text": "123456789"}),
        json!({"op": "browser.input", "tab": "b1", "kind": "key_down", "key": "a", "x": 1}),
        json!({"op": "browser.input", "tab": "b1", "kind": "text"}),
        json!({"op": "browser.input", "tab": "b1", "kind": "text", "text": "a", "key": "a"}),
        json!({"op": "browser.input", "tab": "b1", "kind": "text", "text": "x".repeat(16_385)}),
        json!({"op": "browser.input", "tab": "b1", "kind": "move", "x": 1, "y": 1, "extra": 1}),
        json!({"op": "browser.input", "tab": "b1", "kind": "move", "x": 1_000_000, "y": 1}),
    ] {
        assert!(!ok(bad.clone()), "{bad}");
    }
}

#[test]
fn no_input_goes_to_a_tab_that_is_absent_hidden_or_not_there() {
    let (_home, browser, shared) = world("input");
    let id = open_absent(&browser, &shared);
    let input = |v: Value| browser.call(&shared, "browser.input", &req(v));
    let kinds = [json!({"kind": "move", "x": 5, "y": 5}), json!({"kind": "down", "x": 5, "y": 5, "button": "left"}), json!({"kind": "key_down", "key": "a"}), json!({"kind": "text", "text": "a"})];
    for mut k in kinds.clone() {
        k["op"] = json!("browser.input");
        k["tab"] = json!(id);
        assert_eq!(input(k.clone()).unwrap()["sent"], json!(false), "an absent engine takes no input: {k}");
    }
    assert_eq!(input(json!({"op": "browser.input", "tab": "b99", "kind": "text", "text": "a"})), Err("unknown_tab"));
}

#[test]
fn a_picture_is_written_to_a_new_owner_only_file_and_never_over_another() {
    let dir = std::env::temp_dir().join(format!("lico_browser_shot_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    let image = lico_frame::Image { width: 3, height: 2, pixels: vec![0xFF_10_20_30, 0xFF_40_50_60, 0xFF_70_80_90, 0xFF_00_00_00, 0xFF_FF_FF_FF, 0xFF_12_34_56] };
    let path = dir.join("a.png");
    // with a umask that would let others read a file made with a looser mode: the file's own mode is what makes it the owner's alone
    let before = unsafe { umask(0o022) };
    let written = write_png(path.to_str().unwrap(), &image);
    unsafe { umask(before) };
    assert_eq!(written, Ok((3, 2)));
    assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    let back = lico_frame::decode(&std::fs::read(&path).unwrap(), &lico_frame::Limits::default()).unwrap();
    assert_eq!(back.pixels, image.pixels, "the pixels come back as they went in (the order of the colours is right)");
    assert_eq!(write_png(path.to_str().unwrap(), &image), Err("exists"));
    assert_eq!(write_png(dir.join("no/such/dir/a.png").to_str().unwrap(), &image), Err("bad_request"));
}

//! The contract of `lico-browser` through its public names only: `Browser::new(surface, version)`, the driver port's `Ops`, and the port `Surface`. No engine is ever started: the home of
//! this process is a private folder with no engine in it and the state directory has the setting that switches the self-install off, so every tab is the `absent` tab.

use lico_browser::{Browser, Surface};
use lico_driver::{Opaque, Ops};
use serde_json::{json, Map, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Once};

static HOME: Once = Once::new();

fn private_home() {
    HOME.call_once(|| {
        let home = std::env::temp_dir().join(format!("lico_browser_contract_{}", lico_util::random::random_hex(8)));
        std::fs::create_dir_all(&home).unwrap();
        std::env::set_var("HOME", &home);
        std::env::remove_var("XDG_DATA_HOME");
    });
}

fn req(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

/// A host that answers with one folder and remembers every handle it was asked about.
struct Host {
    state: Option<PathBuf>,
    asked: Mutex<Vec<Opaque>>,
}

impl Surface for Host {
    fn state_dir(&self, shared: &Opaque) -> Option<PathBuf> {
        self.asked.lock().unwrap().push(shared.clone());
        self.state.clone()
    }
}

fn state(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lico_browser_contract_state_{name}_{}", lico_util::random::random_hex(8)));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("browser.json"), r#"{"auto_install": false}"#).unwrap();
    std::fs::set_permissions(dir.join("browser.json"), std::fs::Permissions::from_mode(0o600)).unwrap();
    dir
}

fn rig(name: &str) -> (Arc<Browser>, Arc<Host>, Opaque, PathBuf) {
    private_home();
    let dir = state(name);
    let host = Arc::new(Host { state: Some(dir.clone()), asked: Mutex::new(Vec::new()) });
    let browser = Browser::new(host.clone(), "7.8.9");
    (browser, host, Arc::new(0u8) as Opaque, dir)
}

fn open(b: &Browser, shared: &Opaque, url: &str) -> Result<Map<String, Value>, &'static str> {
    b.call(shared, "browser.open", &req(json!({"op": "browser.open", "url": url})))
}

#[test]
fn it_names_the_thirteen_operations_and_validates_exactly_their_fields() {
    let (b, _, _, _) = rig("names");
    let names = b.names();
    for op in ["browser.open", "browser.list", "browser.close", "browser.shot", "browser.show", "browser.resize", "browser.hide", "browser.go", "browser.nav", "browser.watch", "browser.input", "browser.reopen", "browser.forget"] {
        assert!(names.contains(&op), "{op}");
    }
    assert_eq!(names.len(), 13);
    assert!(b.valid("browser.open", &req(json!({"op": "browser.open", "url": "https://a.test/"}))));
    assert!(b.valid("browser.close", &req(json!({"op": "browser.close", "tab": "b3"}))));
    assert!(!b.valid("browser.open", &req(json!({"op": "browser.open"}))));
    assert!(!b.valid("browser.open", &req(json!({"op": "browser.open", "url": "https://a.test/", "extra": 1}))));
    assert!(!b.valid("browser.close", &req(json!({"op": "browser.close", "tab": "b0"}))));
    assert!(!b.valid("browser.reopen", &req(json!({"op": "browser.reopen", "url": "https://a.test/"}))));
    assert!(!b.valid("browser.nothing", &req(json!({"op": "browser.nothing"}))));
}

#[test]
fn an_engine_that_is_not_installed_is_an_absent_tab_with_what_to_do_and_no_process() {
    let (b, _, shared, _) = rig("absent");
    let opened = open(&b, &shared, "https://a.test/").unwrap();
    assert_eq!((opened["tab"].clone(), opened["phase"].clone()), (json!("b1"), json!("absent")));
    for key in ["release", "download", "archive_sha256", "engine_sha256", "directory", "put"] {
        assert!(opened.contains_key(key), "{key}: {opened:?}");
    }
    assert!(opened["directory"].as_str().unwrap().starts_with(&std::env::var("HOME").unwrap()), "the engine is looked for in the person's own data folder");
    let listed = b.call(&shared, "browser.list", &req(json!({"op": "browser.list"}))).unwrap();
    assert_eq!(listed["tabs"].as_array().unwrap().len(), 1);
    assert_eq!(listed["max_tabs"], json!(8));
    assert!(listed["engines"].as_array().unwrap().iter().all(|e| e["running"] == json!(false)));
    let closed = b.call(&shared, "browser.close", &req(json!({"op": "browser.close", "tab": "b1"}))).unwrap();
    assert_eq!(closed["engine_stopped"], json!(false));
}

#[test]
fn the_state_directory_is_asked_of_the_host_with_the_handle_of_the_call() {
    let (b, host, shared, _) = rig("handle");
    open(&b, &shared, "https://a.test/").unwrap();
    let asked = host.asked.lock().unwrap();
    assert!(!asked.is_empty(), "the host was never asked");
    assert!(asked.iter().all(|h| Arc::ptr_eq(h, &shared)), "the handle of the call goes to the host unchanged");
}

#[test]
fn a_host_that_has_no_state_directory_for_the_handle_starts_nothing_and_opens_no_tab() {
    private_home();
    let host = Arc::new(Host { state: None, asked: Mutex::new(Vec::new()) });
    let b = Browser::new(host, "7.8.9");
    let shared: Opaque = Arc::new(0u8);
    assert_eq!(open(&b, &shared, "https://a.test/"), Err("engine_failed"));
    let listed = b.call(&shared, "browser.list", &req(json!({"op": "browser.list"}))).unwrap();
    assert!(listed["tabs"].as_array().unwrap().is_empty());
    assert_eq!(b.call(&shared, "browser.forget", &req(json!({"op": "browser.forget"}))), Err("engine_failed"));
}

#[test]
fn at_most_eight_tabs_and_a_closed_tab_frees_its_place() {
    let (b, _, shared, _) = rig("limit");
    for n in 1..=8 {
        let opened = open(&b, &shared, &format!("https://a.test/{n}")).unwrap();
        assert_eq!(opened["tab"], json!(format!("b{n}")));
    }
    assert_eq!(open(&b, &shared, "https://a.test/9"), Err("tab_limit"));
    b.call(&shared, "browser.close", &req(json!({"op": "browser.close", "tab": "b4"}))).unwrap();
    assert_eq!(open(&b, &shared, "https://a.test/10").unwrap()["tab"], json!("b9"), "ids are never used twice");
}

#[test]
fn an_address_that_is_not_an_address_a_tab_that_is_not_there_and_an_operation_that_is_not_one_are_refused() {
    let (b, _, shared, _) = rig("refused");
    for bad in ["ftp://a.test/", "javascript:alert(1)", "file:///etc/passwd", "https://user:pw@a.test/"] {
        assert_eq!(open(&b, &shared, bad), Err("bad_request"), "{bad}");
    }
    assert_eq!(b.call(&shared, "browser.close", &req(json!({"op": "browser.close", "tab": "b7"}))), Err("unknown_tab"));
    assert_eq!(b.call(&shared, "browser.shot", &req(json!({"op": "browser.shot", "tab": "b7", "path": "/tmp/x.png"}))), Err("unknown_tab"));
    assert_eq!(b.call(&shared, "browser.nothing", &req(json!({"op": "browser.nothing"}))), Err("unknown_op"));
    let listed = b.call(&shared, "browser.list", &req(json!({"op": "browser.list"}))).unwrap();
    assert!(listed["tabs"].as_array().unwrap().is_empty(), "nothing was opened by a refusal");
}

#[test]
fn a_remembered_page_comes_into_a_tab_only_through_reopen_and_forget_empties_the_list() {
    let (b, _, shared, dir) = rig("pages");
    assert_eq!(b.call(&shared, "browser.reopen", &req(json!({"op": "browser.reopen"}))), Err("no_page"));
    lico_pages::remember(&dir, "https://old.test/page#part", "Old", 100).unwrap();
    lico_pages::remember(&dir, "https://new.test/page", "New", 200).unwrap();
    let reopened = b.call(&shared, "browser.reopen", &req(json!({"op": "browser.reopen"}))).unwrap();
    assert_eq!(reopened["url"], json!("https://new.test/page"), "the newest one");
    let second = b.call(&shared, "browser.reopen", &req(json!({"op": "browser.reopen"}))).unwrap();
    assert_eq!(second["url"], json!("https://old.test/page"), "the newest that no tab shows, without its fragment");
    let forgotten = b.call(&shared, "browser.forget", &req(json!({"op": "browser.forget"}))).unwrap();
    assert_eq!(forgotten["forgotten"], json!(2));
    assert!(!Path::new(&dir.join(lico_pages::FILE)).exists());
    assert_eq!(b.call(&shared, "browser.reopen", &req(json!({"op": "browser.reopen"}))), Err("no_page"));
}

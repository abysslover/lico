//! `M29-P19`: the word a tab is shown by (`workspace`): what it is for a folder, where it is said, and that the host keeps it beside a terminal or a browser tab.

use super::*;
use crate::test_shared::{world, World, ONE};
use std::sync::atomic::{AtomicUsize, Ordering};

fn line_of(w: &World, id: &str) -> Value {
    let status = crate::core::status(&w.shared).unwrap();
    status["sessions"].as_array().unwrap().iter().find(|line| line["session"] == json!(id)).cloned().unwrap()
}

fn map(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap()
}

/// A folder of a test, by its real path (the scratch folder may be reached through a link).
fn made(w: &World, name: &str) -> String {
    let dir = w.dir.0.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    lico_os::real_path(&dir).unwrap().to_str().unwrap().to_string()
}

#[test]
fn the_workspace_of_a_folder_is_the_root_of_its_project_and_a_folder_of_another_machine_is_that_machine() {
    let w = world(&[]);
    let plain = made(&w, "plain/inner");
    assert_eq!(of(None, &plain), plain, "a folder under no repository is its own workspace");
    assert_eq!(of(None, &format!("{plain}/")), plain, "and a slash after it changes nothing");
    let repo = made(&w, "repo");
    std::fs::create_dir_all(format!("{repo}/.git")).unwrap();
    let deep = made(&w, "repo/src/deep");
    assert_eq!(of(None, &deep), repo, "a folder below a repository is of the repository");
    assert_eq!(of(None, &repo), repo);
    assert_eq!(of(Some("box.example"), "/srv/work/"), "box.example:", "a folder of another machine is not looked at: the machine alone");
    assert_eq!(of(Some("box.example"), "~/work"), of(Some("box.example"), "/users/someone/work/inner"), "so a folder written from the home and the same folder as that machine resolved it agree");
    assert_eq!(of(Some("box.example"), ""), "", "no folder is no workspace, on any machine");
    assert_eq!(of(None, ""), "");
    let gone = format!("{plain}/never/made");
    assert_eq!(of(None, &gone), gone, "a folder that is not there is itself");
}

#[test]
fn a_repository_made_since_is_seen_when_the_folder_is_listed_again() {
    let w = world(&[]);
    let top = made(&w, "late");
    let below = made(&w, "late/below");
    assert_eq!(of(None, &below), below);
    std::fs::create_dir_all(format!("{top}/.git")).unwrap();
    assert_eq!(of(None, &below), below, "what is remembered of a folder is not read again for every status");
    let listed = told(Ok(map(json!({"cwd": below, "entries": []}))), None).unwrap();
    assert_eq!(listed["workspace"], json!(top), "the listing looks at the folder again");
    assert_eq!(of(None, &below), top, "and what it saw is what the sessions of the folder say from then on");
    let far = told(Ok(map(json!({"cwd": "/srv/work"}))), Some("box.example")).unwrap();
    assert_eq!(far["workspace"], json!("box.example:"));
    assert_eq!(told(Err("folder_unreadable"), None).err(), Some("folder_unreadable"), "a refusal stays a refusal");
}

#[test]
fn the_status_line_of_a_session_says_its_workspace() {
    let w = world(&[ONE]);
    w.with(ONE, |s| s.provider = "claude"); // a line says its folder when its session is a program's
    assert_eq!(line_of(&w, ONE)["workspace"], json!(""), "a session in no folder has no workspace");
    let repo = made(&w, "project");
    std::fs::create_dir_all(format!("{repo}/.git")).unwrap();
    let inner = made(&w, "project/inner");
    w.with(ONE, |s| s.settings.cwd = Some(inner.clone()));
    assert_eq!(line_of(&w, ONE)["workspace"], json!(repo), "a session started below a repository is shown among the tabs of the repository");
    assert_eq!(of_session(&w.shared, ONE), Some(repo.clone()), "and a tab the session opens goes there too");
    let elsewhere = made(&w, "elsewhere");
    w.with(ONE, |s| {
        s.settings.worktree_repo = Some(elsewhere.clone());
        s.settings.worktree_branch = Some("side".into());
    });
    assert_eq!(line_of(&w, ONE)["workspace"], json!(elsewhere), "a session in a worktree is of the repository the worktree was made from");
    assert_eq!(of_session(&w.shared, "nobody"), None);
    let none = crate::hooks::with_parts(Vec::new(), || line_of(&w, ONE));
    assert!(none.get("workspace").is_none(), "the part says it, and nothing else does");
}

/// Tabs that are a number each: an open makes one and says what it was asked, a list names them all, a close ends one.
struct Fake {
    asked: Mutex<Vec<Map<String, Value>>>,
    open: Mutex<Vec<String>>,
    next: AtomicUsize,
}

impl Ops for Fake {
    fn names(&self) -> &'static [&'static str] {
        &["terminal.open", "terminal.list", "terminal.close", "browser.watch"]
    }
    fn valid(&self, _: &str, request: &Map<String, Value>) -> bool {
        !request.contains_key("workspace") // the tabs themselves know no such field
    }
    fn call(&self, _: &Opaque, op: &str, request: &Map<String, Value>) -> Result<Map<String, Value>, &'static str> {
        self.asked.lock().unwrap().push(request.clone());
        let mut open = self.open.lock().unwrap();
        match op {
            "terminal.open" if request.contains_key("refuse") => Err("tab_limit"),
            "terminal.open" => {
                let id = format!("t{}", self.next.fetch_add(1, Ordering::SeqCst) + 1);
                open.push(id.clone());
                Ok(map(json!({"tab": id})))
            }
            "terminal.list" => Ok(map(json!({"terminals": open.iter().map(|id| json!({"tab": id})).collect::<Vec<_>>()}))),
            "terminal.close" => {
                open.retain(|id| Some(id.as_str()) != request["tab"].as_str());
                Ok(map(json!({"closed": true})))
            }
            _ => Ok(map(json!({"tab": {"tab": request["tab"], "url": "about:blank"}}))),
        }
    }
    fn stop(&self) {}
}

#[test]
fn the_host_keeps_the_workspace_of_a_tab_beside_it_and_says_it_on_every_line_of_the_tab() {
    let fake = Arc::new(Fake { asked: Mutex::new(Vec::new()), open: Mutex::new(Vec::new()), next: AtomicUsize::new(0) });
    let tabs = Tagged::around(fake.clone());
    let shared: Opaque = Arc::new(());
    assert_eq!(tabs.names(), fake.names());
    let open = map(json!({"op": "terminal.open", "workspace": "/work/one"}));
    assert!(tabs.valid("terminal.open", &open) && tabs.valid("terminal.open", &map(json!({"op": "terminal.open"}))) && tabs.valid("terminal.open", &map(json!({"op": "terminal.open", "workspace": ""}))));
    for bad in [json!(7), json!("a\u{7}b"), json!("x".repeat(MAX_WORD + 1))] {
        assert!(!tabs.valid("terminal.open", &map(json!({"op": "terminal.open", "workspace": bad.clone()}))), "{bad}");
    }
    assert!(!tabs.valid("terminal.list", &map(json!({"op": "terminal.list", "workspace": "/work/one"}))), "only an open says where the tab belongs");
    let first = tabs.call(&shared, "terminal.open", &open).unwrap();
    assert_eq!((first["tab"].clone(), first["workspace"].clone()), (json!("t1"), json!("/work/one")));
    assert!(fake.asked.lock().unwrap().iter().all(|asked| !asked.contains_key("workspace")), "the terminals are not told the word");
    let second = tabs.call(&shared, "terminal.open", &map(json!({"op": "terminal.open"}))).unwrap();
    assert_eq!(second["workspace"], json!(""), "a tab opened with no word is in no folder");
    assert_eq!(tabs.call(&shared, "terminal.open", &map(json!({"op": "terminal.open", "refuse": true, "workspace": "/w"}))).err(), Some("tab_limit"));
    let listed = tabs.call(&shared, "terminal.list", &map(json!({"op": "terminal.list"}))).unwrap();
    assert_eq!(listed["terminals"], json!([{"tab": "t1", "workspace": "/work/one"}, {"tab": "t2", "workspace": ""}]));
    let watched = tabs.call(&shared, "browser.watch", &map(json!({"op": "browser.watch", "tab": "t1"}))).unwrap();
    assert_eq!(watched["tab"]["workspace"], json!("/work/one"), "the line of one tab says it too");
    tabs.call(&shared, "terminal.close", &map(json!({"op": "terminal.close", "tab": "t1"}))).unwrap();
    tabs.call(&shared, "terminal.list", &map(json!({"op": "terminal.list"}))).unwrap();
    assert_eq!(tabs.kept.lock().unwrap().keys().collect::<Vec<_>>(), ["t2"], "a tab that is gone is forgotten at the next listing");
}

/// Fake terminal ops that echo `cwd` (defaulting to a given home dir) and optional `ssh_host` like real `Terminals::open`.
struct EchoTerm {
    home: String,
    next: AtomicUsize,
}

impl Ops for EchoTerm {
    fn names(&self) -> &'static [&'static str] {
        &["terminal.open", "terminal.list"]
    }
    fn valid(&self, _: &str, request: &Map<String, Value>) -> bool {
        !request.contains_key("workspace")
    }
    fn call(&self, _: &Opaque, op: &str, request: &Map<String, Value>) -> Result<Map<String, Value>, &'static str> {
        let id = format!("t{}", self.next.fetch_add(1, Ordering::SeqCst) + 1);
        match op {
            "terminal.open" => {
                let cwd = request.get("cwd").and_then(Value::as_str).unwrap_or(&self.home);
                let mut reply = map(json!({"tab": id, "cwd": cwd}));
                if let Some(host) = request.get("ssh_host").and_then(Value::as_str) {
                    reply.insert("ssh_host".into(), json!(host));
                }
                Ok(reply)
            }
            _ => Ok(map(json!({"terminals": []}))),
        }
    }
    fn stop(&self) {}
}

#[test]
fn terminal_open_derives_workspace_from_actual_cwd_not_empty_or_stale_sidebar() {
    let w = world(&[]);
    let home = made(&w, "home");
    let repo_a = made(&w, "repo_a");
    std::fs::create_dir_all(format!("{repo_a}/.git")).unwrap();
    let sub_a = made(&w, "repo_a/sub/deep");
    let repo_b = made(&w, "repo_b");
    let tabs = Tagged::around(Arc::new(EchoTerm { home: home.clone(), next: AtomicUsize::new(0) }));
    let shared: Opaque = Arc::new(());

    let no_ws = tabs.call(&shared, "terminal.open", &map(json!({"op": "terminal.open", "cwd": sub_a}))).unwrap();
    assert_eq!(no_ws["workspace"], json!(repo_a), "explicit cwd without workspace derives the repo root");

    let stale_ws = tabs.call(&shared, "terminal.open", &map(json!({"op": "terminal.open", "cwd": sub_a, "workspace": repo_b}))).unwrap();
    assert_eq!(stale_ws["workspace"], json!(repo_a), "explicit cwd overrides a stale unrelated sidebar workspace");

    let empty_ws = tabs.call(&shared, "terminal.open", &map(json!({"op": "terminal.open", "cwd": sub_a, "workspace": ""}))).unwrap();
    assert_eq!(empty_ws["workspace"], json!(repo_a), "empty workspace derives from cwd instead of leaking globally");

    let cli_default = tabs.call(&shared, "terminal.open", &map(json!({"op": "terminal.open"}))).unwrap();
    assert_eq!(cli_default["workspace"], json!(home), "omitted workspace and cwd still derive from reply cwd (never empty wildcard)");

    let ssh = tabs.call(&shared, "terminal.open", &map(json!({"op": "terminal.open", "ssh_host": "box.example", "cwd": "/srv/work", "workspace": repo_b}))).unwrap();
    assert_eq!(ssh["workspace"], json!("box.example:"), "ssh terminal derives its host workspace instead of a local sidebar workspace");
}

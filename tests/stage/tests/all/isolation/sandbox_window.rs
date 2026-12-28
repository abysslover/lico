//! The runner of the person in the window: a job is made, filled, looked at, emptied and opened in a terminal, and nothing goes in or out of it before the person has said yes a second time.

use lico_stage::menus::MORE;
use lico_stage::terminals::script;
use lico_stage::{centre, claude_args, Desk, Window};
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// It writes down what it was given, and lists the jobs that were made.
fn runner(calls: &Path, jobs: &Path) -> String {
    let (calls, jobs) = (calls.display(), jobs.display());
    format!(
        r#"printf '%s\n' "$*" >> {calls}
case "$1" in
  list)
    printf 'JOB_ID  TIER  NET  OUTBOX  PATH\n'
    while IFS= read -r job; do printf '%s  hdd  off  1  /tmp/%s\n' "$job" "$job"; done < {jobs}
    ;;
  new) printf '%s\n' "$2" >> {jobs}; printf 'ok new\n' ;;
  push|run|clean) printf 'ok %s\n' "$1" ;;
  inspect)
    printf '=== Job: %s (/tmp/%s) ===\n{{"id": "%s", "net": "off"}}\n' "$2" "$2" "$2"
    printf '=== inbox/ ===\nin.txt\n=== work/ ===\nrun.log\n=== outbox/ ===\nout.txt (verified SHA-256)\n'
    printf '=== outbox/SUMMARY.md (head) ===\nDone ok\n=== Egress Audit ===\ntotal=2 allow=1 deny=1\n'
    ;;
  pull) mkdir -p "$3"; printf 'pulled ok\n' > "$3/out.txt"; printf 'ok pull\n' ;;
  tui|shell) printf 'SANDBOX_TUI_LIVE_OK\n' ;;
  *) printf 'unknown %s\n' "$1" >&2; exit 1 ;;
esac"#
    )
}

/// What the window says of the runner once it is at rest in this mode.
#[track_caller]
fn at(window: &Window, mode: &str) -> Value {
    window.when(|u| Some(u["sandbox"].clone()).filter(|s| s["mode"] == mode && s["busy"] == false))
}

#[track_caller]
fn press(window: &Window, seen: &Value, name: &str) {
    window.click(centre(&seen["rects"][name]));
}

/// Presses `verb` and names `path`: the window then asks whether to do it. Only the way out has a place written already.
#[track_caller]
fn asks(window: &Window, verb: &str, path: &Path) -> Value {
    press(window, &at(window, "browse"), verb);
    let written = at(window, &format!("prompt:{verb}"))["draft"].as_str().unwrap().to_string();
    assert!(verb == "pull" || written.is_empty(), "{verb}: {written}");
    window.key("ctrl+u");
    window.type_text(path.to_str().unwrap());
    window.until(|u| u["sandbox"]["draft"] == path.to_str().unwrap());
    window.key("Return");
    at(window, &format!("confirm:{verb}"))
}

#[test]
fn a_job_is_made_filled_looked_at_emptied_and_opened_and_nothing_goes_in_or_out_without_a_yes() {
    let desk = Desk::new();
    let work = desk.folder.folder("work");
    let (source, pulled) = (work.join("input.txt"), work.join("pulled"));
    std::fs::write(&source, "hello sandbox").unwrap();
    let (calls, jobs, rc) = (desk.folder.join("calls.log"), desk.folder.join("jobs.txt"), desk.folder.join("shrc"));
    for (path, text) in [(&calls, ""), (&jobs, ""), (&rc, "PS1='lico$ '\n")] {
        std::fs::write(path, text).unwrap();
    }
    let runner = script(&desk.folder, "runner.sh", &runner(&calls, &jobs));
    let closed = |path: &Path, mode| std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    closed(&runner, 0o700);
    std::fs::create_dir_all(desk.state()).unwrap();
    closed(&desk.state(), 0o700);
    let settings = desk.state().join("sandboxes.json");
    let profile = json!({"id": "box", "label": "Test Sandbox", "runner": runner, "default_net": "off", "default_job": "demo-1"});
    std::fs::write(&settings, json!({"profiles": [profile]}).to_string()).unwrap();
    closed(&settings, 0o600);
    desk.set("SHELL", "/bin/sh").set("ENV", &rc);
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), desk.folder.join("logs").into()]);
    desk.host(0, &args);

    // every call of the runner that begins with this word
    let given = |verb: &str| -> Vec<String> {
        let all = std::fs::read_to_string(&calls).unwrap();
        all.lines().filter(|line| line.split(' ').next() == Some(verb)).map(str::to_string).collect()
    };
    let nothing: [String; 0] = [];
    let window = desk.open();
    window.until(|u| u["menu"]["shown"] == true && u["toolbar"]["shown"] == true);
    let entry = window.menu_entry(MORE, "Sandbox Runner...");
    let groups = window.ui()["menu"]["groups"].clone();
    let tools = groups.as_array().unwrap().iter().find(|g| g["label"] == "Tools").unwrap();
    assert!(tools["entries"].as_array().unwrap().iter().any(|label| label == "Sandbox Runner..."), "{groups}");
    window.click(centre(&entry["rect"]));
    let seen = at(&window, "browse");
    assert!(seen["open"] == true && seen["profile"] == "box", "{seen}");

    press(&window, &seen, "new");
    assert_eq!(at(&window, "prompt:new")["draft"], "demo-1", "the job the settings name");
    window.key("Return");
    window.until(|u| u["sandbox"]["busy"] == false && u["sandbox"]["selected_job"] == "demo-1");
    assert_eq!(given("new").len(), 1);

    let real = |path: &Path| path.canonicalize().unwrap().display().to_string();
    let asked = asks(&window, "push", &source);
    assert_eq!(given("push"), nothing, "it is asked first");
    press(&window, &asked, "cancel");
    at(&window, "browse");
    assert_eq!(given("push"), nothing, "the person said no");
    press(&window, &asks(&window, "push", &source), "confirm");
    at(&window, "browse");
    assert_eq!(given("push"), [format!("push demo-1 {}", real(&source))]);

    press(&window, &at(&window, "browse"), "inspect");
    let seen = window.when(|u| Some(u["sandbox"].clone()).filter(|s| s["busy"] == false && !s["inspect"].is_null()));
    assert_eq!((&seen["inspect"]["verified"], &seen["inspect"]["egress"]), (&json!(true), &json!({"total": 2, "allow": 1, "deny": 1})));

    let asked = asks(&window, "pull", &pulled);
    assert_eq!(given("pull"), nothing, "it is asked first");
    press(&window, &asked, "cancel");
    at(&window, "browse");
    assert!(given("pull") == nothing && !pulled.exists(), "the person said no");
    press(&window, &asks(&window, "pull", &pulled), "confirm");
    at(&window, "browse");
    assert_eq!(given("pull"), [format!("pull demo-1 {}", real(&pulled))]);
    assert_eq!(std::fs::read_to_string(pulled.join("out.txt")).unwrap().trim(), "pulled ok");

    press(&window, &at(&window, "browse"), "tui");
    let says = |u: &Value| u["terminal"]["lines"].as_array().is_some_and(|lines| lines.iter().any(|line| line.as_str().is_some_and(|line| line.contains("SANDBOX_TUI_LIVE_OK"))));
    window.until(|u| u["sandbox"].is_null() && u["terminal"]["shown"] == true && says(u));
}

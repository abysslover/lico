//! Pasting into panels (sign-in code and text rows) and opening the login URL via `xdg-open`:
//! silent code paste, newline/size refusals, PRIMARY via Shift+Insert, once-per-attempt browser open, Ctrl+O, and missing-opener notice.

use lico_stage::accounts::{account, home_of, login_args};
use lico_stage::{host, wait_until, wait_upto, Desk, Folder, Host, Programs, Start, Window};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const URL: &str = "https://login.example.invalid/authorize?state=CANARYURLSTATE7";

fn panel_host(folder: &Folder) -> Host {
    let codex = Programs::new().with(folder, "codex", &[]).args(folder);
    host(folder, Start::default().args(codex).args(login_args(&["login", "code"])))
}

fn window_with_xdg(host: &Host, folder: &Folder, path_override: Option<&str>) -> (Desk, Window, PathBuf) {
    let fake = folder.folder("fakebin");
    let script = fake.join("xdg-open");
    lico_testkit::stand_in(&script, "#!/bin/sh\necho \"$1\" >> \"$XDG_CALLS\"\n");
    let calls = folder.join("xdg_calls");
    let desk = Desk::beside(host);
    match path_override {
        Some(p) => {
            desk.set("PATH", p);
        }
        None => {
            desk.path_first(&fake);
        }
    }
    desk.set("XDG_CALLS", &calls);
    let client = desk.candidate(&["--ui"]);
    client.until(|u| u["frame"]["frames"].as_u64() >= Some(1));
    client.focus();
    client.quiet(Duration::from_millis(50));
    (desk, client, calls)
}

fn opened(calls: &Path) -> Vec<String> {
    std::fs::read_to_string(calls).map(|s| s.split_whitespace().map(str::to_string).collect()).unwrap_or_default()
}

fn sign_in_panel(client: &Window) {
    client.key("ctrl+a");
    client.until(|u| u["panel"]["title"] == "Accounts");
    client.key("1");
    client.until(|u| u["panel"]["body"].as_array().is_some_and(|b| b.iter().any(|l| l == "S  sign in")));
    client.key("s");
}

fn ui_recording(client: &Window, seen: &mut Vec<Value>) -> Value {
    client.send("ui");
    loop {
        let msg = client.event(Duration::from_secs(10)).expect("the window answers");
        seen.push(msg.clone());
        if msg["ev"] == "ui" {
            return msg;
        }
    }
}

#[test]
fn ctrl_v_pastes_a_sign_in_code_that_is_then_accepted_like_a_typed_one_and_never_echoed() {
    let folder = Folder::new();
    let host = panel_host(&folder);
    let work = account(&mut host.conn(), "codex", "Work");
    let (desk, client, calls) = window_with_xdg(&host, &folder, None);

    sign_in_panel(&client);
    client.until(|u| u["panel"]["text_entry"] == true);
    let mut seen = Vec::new();
    desk.put_on_clipboard("CANARYCODE9");
    client.display.keys(&["ctrl+v"], Duration::from_millis(12)); // avoid draining stdout events via Window::key
    wait_upto(Duration::from_secs(15), || {
        let u = ui_recording(&client, &mut seen);
        (u["panel"]["input_len"] == 11).then_some(())
    });
    assert!(
        !seen.iter().any(|m| m["ev"] == "ime" && m["text"].as_str().is_some_and(|t| !t.is_empty())),
        "a paste is not echoed to standard output: {seen:?}"
    );

    client.key("Return"); // accepted only by the person's own Enter
    let state = client.until(|u| u["panel"]["body"].as_array().is_some_and(|b| b.iter().any(|l| l == "Signed in.")));
    assert!(state["panel"]["input"] == "" && !state.to_string().contains("CANARYCODE9"), "{state}");
    assert_eq!(std::fs::read_to_string(home_of(&folder, &work).join("home/received_code")).unwrap(), "CANARYCODE9");
    assert!(opened(&calls).iter().all(|line| line == URL), "browser asked for URL only: {:?}", opened(&calls));
}

#[test]
fn the_other_paste_keys_and_the_refusals_leave_the_line_alone_and_never_submit() {
    let desk = Desk::new();
    let window = desk.open();
    let form = window.open_form();
    assert_eq!(form["text_entry"], true);

    let began = Instant::now();
    window.key("ctrl+v"); // nobody owns the clipboard: a notice, no hang
    let panel = window.when(|u| {
        let p = &u["panel"];
        p["body"].as_array()?.iter().any(|l| l == "Nothing to paste.").then(|| p.clone())
    });
    assert!(panel["input"] == "" && began.elapsed() < Duration::from_secs(4), "{panel}");

    desk.put_on_clipboard("hello\nworld");
    window.key("ctrl+shift+v");
    window.until(|u| u["panel"]["input"] == "hello"); // a newline in the middle ends the paste
    window.key("ctrl+u");
    window.until(|u| u["panel"]["input"] == "");

    desk.put_on_clipboard("trail\n");
    window.key("ctrl+v");
    let panel = window.until(|u| u["panel"]["input"] == "trail")["panel"].take();
    assert_eq!(panel["text_entry"], true, "a trailing newline does not submit");
    window.key("ctrl+u");
    window.until(|u| u["panel"]["input"] == "");

    desk.put_on("PRIMARY", "prim");
    window.key("shift+Insert");
    window.until(|u| u["panel"]["input"] == "prim"); // primary selection
    window.key("ctrl+u");
    window.until(|u| u["panel"]["input"] == "");

    desk.put_on_clipboard(&"x".repeat(9216));
    window.key("ctrl+v");
    let panel = window.when(|u| {
        let p = &u["panel"];
        p["body"].as_array()?.iter().any(|l| l == "Paste refused: more than 8 KiB.").then(|| p.clone())
    });
    assert_eq!(panel["input"], "", "refused, not cut");

    desk.put_on_clipboard("Work account");
    window.key("ctrl+v");
    window.until(|u| u["panel"]["input"] == "Work account"); // label line is not secret
    window.key("BackSpace");
    window.until(|u| u["panel"]["input"] == "Work accoun");
}

#[test]
fn the_browser_opens_by_itself_once_per_attempt_again_on_request_and_a_missing_opener_says_so() {
    let folder = Folder::new();
    let host = panel_host(&folder);
    account(&mut host.conn(), "codex", "Work");
    let (_desk, client, calls) = window_with_xdg(&host, &folder, None);

    sign_in_panel(&client);
    wait_until(|| opened(&calls).len() == 1);
    std::thread::sleep(Duration::from_millis(1200)); // polls and redraws continue: must not open again
    assert_eq!(opened(&calls), vec![URL]);
    let body = client.when(|u| u["panel"]["body"].as_array().filter(|b| b.iter().any(|l| l == URL)).cloned());
    assert!(body.iter().any(|l| l.as_str().is_some_and(|s| s.contains("Opening the browser"))), "{body:?}");

    client.key("ctrl+o"); // on request, once more
    wait_until(|| opened(&calls).len() == 2);
    client.key("Escape"); // ends the attempt
    client.until(|u| u["panel"].is_null());
    sign_in_panel(&client); // a new attempt opens it again
    wait_until(|| opened(&calls).len() == 3);
    assert!(opened(&calls).iter().all(|line| line == URL), "{:?}", opened(&calls));
    let raw = std::fs::read_to_string(&calls).unwrap();
    assert!(!raw.replace("CANARYURLSTATE7", "").contains("CANARY"), "{raw}");
    client.kill();

    let (_desk2, client2, _calls2) = window_with_xdg(&host, &folder, Some("/nonexistent"));
    sign_in_panel(&client2);
    let shown = client2.when(|u| {
        let b = u["panel"]["body"].as_array()?;
        let has_url = b.iter().any(|l| l == URL);
        let has_msg = b.iter().any(|l| l.as_str().is_some_and(|s| s.contains("xdg-open is not available")));
        (has_url && has_msg).then(|| b.clone())
    });
    assert!(shown.iter().any(|l| l == URL), "the address stays on screen to copy: {shown:?}");
}

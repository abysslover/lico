//! The menus as trees (M22-P04a, M24-P04): the four menus show only kept entries, `More` holds the rest in closed groups opened in place by click or keys,
//! New session offers three modes with on-demand Local LLM discovery, and the language line toggles English and Korean with host persistence (M33-P06).

use lico_stage::accounts::account;
use lico_stage::menus::{FILE, HELP, MORE, SESSION, VIEW};
use lico_stage::model_server::{openai_models, processes_at, ModelServer, Process, Socket};
use lico_stage::{centre, claude_args, wait_for, wait_until, Conn, Desk, Window};
use serde_json::{json, Value};
use std::time::Duration;

const MORE_GROUPS: [&str; 6] = ["Browser pages", "This session", "Tools", "Show", "Text size", "Settings"];
const SESSION_SHOWN: [&str; 7] = [
    "New browser tab",
    "Permission mode:",
    "Model and effort...",
    "Send to session...",
    "Hand over conversation...",
    "Continue in...",
    "Send again",
];
// Every hidden entry (M24-P04..M33-P75), by the start of its label.
const MORE_ENTRIES: [&str; 36] = [
    "New local browser tab",
    "Reopen closed tab",
    "Clear remembered pages",
    "Start screen",
    "Resume session",
    "Rebind account...",
    "Rename session",
    "Move to folder...",
    "Delete session",
    "Find Local LLM servers...",
    "Sandbox Runner...",
    "Migrate project...",
    "Virtual display:",
    "Pause all sessions",
    "Renew all sessions",
    "Continue stopped sessions",
    "Fleet status",
    "Cancel fleet job",
    "Group sessions:",
    "Chat view:",
    "Internal events:",
    "Text size: larger",
    "Text size: smaller",
    "Text size: 14 px",
    "Capture screen to input",
    "Agent clipboard write:",
    "Agent pane control:",
    "Desktop notifications:",
    "Start answers folded:",
    "Requests of sessions:",
    "agy may use my Chrome:",
    "Claude has my claude.ai skills and connectors:",
    "Language (",
    "Use existing Claude Code login",
    "Use existing Codex login",
    "About Lico",
];

fn rig() -> (Desk, Window) {
    let desk = Desk::new();
    let mut args = claude_args(&desk.folder);
    args.extend(["--log-dir".into(), desk.folder.join("logs").into()]);
    desk.host(0, &args);
    account(&mut desk.conn(), "claude", "ClaudeWork");
    let window = desk.open();
    (desk, window)
}

fn open(window: &Window, index: usize) -> Value {
    window.click_menu_title(index);
    wait_for(|| window.open_menu(index))
}

/// Clicks each closed heading of the open dropdown in turn (rows move under each click) and returns every entry label then shown.
fn open_every_group(window: &Window, index: usize) -> Vec<String> {
    loop {
        let m = wait_for(|| window.open_menu(index));
        let items = m["items"].as_array().unwrap();
        let closed = items.iter().find(|i| i["kind"] == "group" && i["open"] == false);
        let Some(closed) = closed else {
            return items.iter().filter(|i| i["kind"] == "entry").map(|i| i["label"].as_str().unwrap().to_string()).collect();
        };
        let label = closed["label"].as_str().unwrap().to_string();
        window.click(centre(&closed["rect"]));
        window.until(|u| {
            u["menu"]["items"]
                .as_array()
                .is_some_and(|rows| rows.iter().any(|i| i["kind"] == "group" && i["label"] == label.as_str() && i["open"] == true))
        });
    }
}

fn move_to_row(window: &Window, target: usize) {
    for _ in 0..32 {
        if window.ui()["menu"]["selected"] == target {
            return;
        }
        window.key("Down");
    }
    assert_eq!(window.ui()["menu"]["selected"], target);
}

#[test]
fn the_four_menus_show_a_few_entries_and_more_opens_with_closed_groups_and_a_heading_opens_in_place_and_no_hidden_entry_is_lost() {
    let (_desk, window) = rig();
    window.send("load");
    window.until(|u| u["toolbar"]["shown"] == true && u["sidebar"]["shown"] == true);

    // The four menus have no group: File, Session, View and Help show only what was kept on show.
    let file_menu = open(&window, FILE);
    let file_labels: Vec<_> = file_menu["items"].as_array().unwrap().iter().map(|i| i["label"].as_str().unwrap()).collect();
    assert!(file_labels == ["New session", "Accounts"] && file_menu["groups"] == json!([]), "{file_menu}");
    window.close_menu();

    let session = open(&window, SESSION);
    let session_items = session["items"].as_array().unwrap();
    let got_prefixes: Vec<_> = session_items.iter().map(|i| i["label"].as_str().unwrap().split(':').next().unwrap()).collect();
    let want_prefixes: Vec<_> = SESSION_SHOWN.iter().map(|p| p.split(':').next().unwrap()).collect();
    assert!(got_prefixes == want_prefixes && session["groups"] == json!([]), "{session_items:?}");
    assert!(session_items[0]["label"] == "New browser tab" && session["selected"] == 0, "{session}");
    window.close_menu();

    let view_labels: Vec<_> = open(&window, VIEW)["items"].as_array().unwrap().iter().map(|i| i["label"].as_str().unwrap().to_string()).collect();
    assert_eq!(view_labels, ["Working directory files"]);
    window.close_menu();

    let help_labels: Vec<_> = open(&window, HELP)["items"].as_array().unwrap().iter().map(|i| i["label"].as_str().unwrap().to_string()).collect();
    assert_eq!(help_labels, ["Keys"]);
    window.close_menu();

    // More opens with its groups closed and the entries that stay on the dropdown.
    let more = open(&window, MORE);
    let more_items = more["items"].as_array().unwrap();
    let heads: Vec<_> = more_items.iter().filter(|i| i["kind"] == "group").map(|i| i["label"].as_str().unwrap()).collect();
    let group_labels: Vec<_> = more["groups"].as_array().unwrap().iter().map(|g| g["label"].as_str().unwrap()).collect();
    assert!(heads == MORE_GROUPS && group_labels == MORE_GROUPS, "{heads:?}");
    assert!(more_items.iter().all(|i| i["depth"] == 0 && (i["kind"] != "group" || i["open"] == false)), "{more_items:?}");
    assert!(more_items.len() <= 12, "{more_items:?}");

    // A click on a heading opens it in place: its entries follow it, indented, and the menu stays open.
    let group = more_items.iter().find(|i| i["label"] == "This session").unwrap();
    window.click(centre(&group["rect"]));
    let opened = wait_for(|| {
        let m = window.open_menu(MORE)?;
        m["items"].as_array()?.iter().any(|i| i["label"] == "Rename session").then_some(m)
    });
    let opened_items = opened["items"].as_array().unwrap();
    let labels: Vec<_> = opened_items.iter().map(|i| i["label"].as_str().unwrap()).collect();
    let at = labels.iter().position(|l| *l == "This session").unwrap();
    assert_eq!(&labels[at + 1..at + 6], ["Resume session", "Rebind account...", "Rename session", "Move to folder...", "Delete session"]);
    let depths: Vec<_> = opened_items[at..at + 6].iter().map(|i| i["depth"].as_u64().unwrap()).collect();
    assert!(depths == [0, 1, 1, 1, 1, 1] && opened_items[at]["open"] == true, "{:?}", &opened_items[at..at + 6]);
    assert!(
        opened_items[at + 1]["group"] == "This session" && opened_items[at + 1]["rect"][0].as_f64().unwrap() >= opened_items[at]["rect"][0].as_f64().unwrap(),
        "{:?}",
        &opened_items[at..at + 3]
    );
    assert!(
        opened_items[at + 3]["enabled"] == false && opened_items[at + 3]["reason"].as_str().is_some_and(|r| !r.is_empty()),
        "with no session open the entry says why it is greyed: {}",
        opened_items[at + 3]
    );

    window.click(centre(&opened_items[at]["rect"]));
    window.until(|u| !u["menu"]["items"].as_array().unwrap().iter().any(|i| i["label"] == "Rename session"));
    assert_eq!(window.ui()["menu"]["open"], MORE);
    window.close_menu();

    // Nothing hidden is lost: with every group open each of its entries is there.
    open(&window, MORE);
    let shown = open_every_group(&window, MORE);
    let missing: Vec<_> = MORE_ENTRIES.iter().copied().filter(|p| !shown.iter().any(|label| label.starts_with(p))).collect();
    assert!(missing.is_empty(), "missing {missing:?} from {shown:?}");
    assert_eq!(shown.len(), 40, "{shown:?}"); // M33-P75: with Fleet controls in Tools
    window.close_menu();

    // The dropdown opens closed again.
    let again = open(&window, MORE);
    assert!(again["items"].as_array().unwrap().iter().filter(|i| i["kind"] == "group").all(|i| i["open"] == false), "{again}");
    window.close_menu();
}

#[test]
fn the_keys_open_and_close_a_group_and_run_an_entry_in_it() {
    let (_desk, window) = rig();
    window.send("load");
    window.until(|u| u["toolbar"]["shown"] == true && u["sidebar"]["shown"] == true);

    window.key("alt+m");
    let more = window.when(|u| {
        let m = &u["menu"];
        (m["open"] == MORE && m["items"].as_array().is_some_and(|i| !i.is_empty())).then(|| m.clone())
    });
    let tools = more["items"].as_array().unwrap().iter().position(|row| row["label"] == "Tools").unwrap();
    move_to_row(&window, tools);

    window.key("Right"); // Right on a closed heading opens it (it does not go to the next menu)
    let opened = window.when(|u| {
        let m = &u["menu"];
        (m["open"] == MORE && m["items"][tools]["open"] == true).then(|| m.clone())
    });
    assert!(opened["selected"] == tools && opened["items"][tools + 1]["label"] == "Find Local LLM servers...", "{opened}");

    window.key("Down");
    window.until(|u| u["menu"]["selected"] == tools + 1);
    window.key("Left"); // Left on an entry of an open group closes the group and returns to its heading
    let closed = window.when(|u| {
        let m = &u["menu"];
        (m["open"] == MORE && m["items"][tools]["open"] == false).then(|| m.clone())
    });
    assert_eq!(closed["selected"], tools);

    window.key("Left"); // Left on a closed heading goes to the menu before (Help)
    window.until(|u| u["menu"]["open"] == HELP);
    window.key("Right");
    window.until(|u| u["menu"]["open"] == MORE);
    move_to_row(&window, tools);

    window.key("Return"); // Enter on a heading opens it
    window.until(|u| u["menu"]["open"] == MORE && u["menu"]["items"][tools]["open"] == true);
    window.key("Down");
    window.until(|u| u["menu"]["selected"] == tools + 1);
    window.key("Return"); // Enter on an entry runs it: the dialog opens and the menu closes
    window.until(|u| u["menu"]["open"].is_null() && u["sidebar"]["llm_find"]["open"] == true);
}

#[test]
fn new_session_shows_three_modes_and_choosing_local_llm_looks_at_once_and_lists_the_servers() {
    let server = ModelServer::new(openai_models(&["tiny-llama", "qwen-small"]));
    let desk = Desk::new();
    let proc_root = desk.folder.join("fake_proc");
    processes_at(&proc_root, &[Socket::listens("127.0.0.1", server.port, 10)], &[Process { pid: 7, name: "server-process", sockets: vec![10], readable: true }]);
    let mut args = claude_args(&desk.folder);
    args.extend(["--llm-proc-root".into(), proc_root.into(), "--log-dir".into(), desk.folder.join("logs").into()]);
    desk.host(0, &args);
    account(&mut desk.conn(), "claude", "ClaudeWork");
    let window = desk.open();
    window.send("load");
    window.until(|u| u["toolbar"]["shown"] == true && u["sidebar"]["shown"] == true);

    let form = window.open_form();
    assert_eq!(form["title"], "New session");
    let row = form["body"][0].as_str().unwrap();
    assert!(row.contains("[Claude]") && row.contains("Codex") && row.contains("Local LLM") && !row.contains("[Codex]"), "{row}");
    std::thread::sleep(Duration::from_millis(800));
    assert_eq!(server.connections(), 0, "opening the form looks at nothing");

    // The Provider row is two rows above Folder, where the focus starts: Codex first (looks at nothing), then Local LLM.
    window.key("Up");
    window.key("Up");
    window.until(|u| u["panel"]["form"]["focus"] == "Provider");
    window.key("Right");
    let codex = window.until(|u| u["panel"]["form"]["provider"] == "codex");
    assert!(codex["panel"]["body"][0].as_str().unwrap().contains("[Codex]"), "{}", codex["panel"]["body"][0]);
    std::thread::sleep(Duration::from_millis(800));
    assert_eq!(server.connections(), 0, "choosing Codex looks at nothing");

    window.key("Right");
    let found = window.until(|u| u["panel"]["form"]["provider"] == "local" && u["panel"]["form"]["scanned"] == true);
    let f = &found["panel"]["form"];
    assert!(server.connections() > 0, "choosing Local LLM looked at this machine");
    let servers = f["servers"].as_array().unwrap();
    assert!(servers.len() == 1 && servers[0].as_str().is_some_and(|s| s.contains("openai")), "{servers:?}");
    assert!(f["local_model"] == "tiny-llama" && f["problem"].is_null(), "{f}");
    let body: Vec<_> = found["panel"]["body"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect();
    assert!(body[0].contains("[Local LLM]"), "{}", body[0]);
    let head = body.iter().position(|line| line.starts_with("Model servers on this machine")).unwrap();
    assert!(body[head + 1].starts_with("> 127.0.0.1:") && body[head + 1].contains("openai"), "{body:?}");
    assert!(body.iter().any(|line| line.contains("Found 1 server")), "{body:?}");
}

fn press_language(window: &Window) {
    open(window, MORE);
    open_every_group(window, MORE);
    let menu = window.ui()["menu"].take();
    let line = menu["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["label"].as_str().is_some_and(|l| l.contains("(Language)") || l.starts_with("Language (")))
        .expect("language line in More");
    window.click(centre(&line["rect"]));
    window.until(|u| u["menu"]["open"].is_null());
}

fn title_widths(u: &Value) -> Option<Vec<f64>> {
    let titles = u["menu"]["titles"].as_array()?;
    if titles.is_empty() || !titles.iter().all(|t| t["rect"].is_array()) {
        return None;
    }
    Some(titles.iter().map(|t| t["rect"][2].as_f64().unwrap() - t["rect"][0].as_f64().unwrap()).collect())
}

fn settings(conn: &mut Conn) -> Value {
    conn.ok(json!({"op": "status"}))["settings"].take()
}

/// M33-P06: a press goes from English to Korean and back; the words are drawn in it (title widths change), the host keeps the choice and takes two words only.
#[test]
fn the_language_line_changes_the_words_of_the_window_and_the_host_keeps_it() {
    let (desk, window) = rig();
    let mut conn = desk.conn();
    let english = window.when(title_widths);
    assert!(settings(&mut conn).get("language").is_none(), "English is what a window begins with: the host keeps no field for it");

    press_language(&window);
    wait_until(|| settings(&mut conn)["language"] == "ko");
    window.until(|u| title_widths(u).is_some_and(|ws| ws != english));
    open(&window, MORE);
    let labels = open_every_group(&window, MORE);
    assert!(labels.iter().any(|l| l == "\u{c5b8}\u{c5b4} (Language): \u{d55c}\u{ad6d}\u{c5b4}"), "the line is found by either word: {labels:?}");
    window.close_menu();
    assert!(conn.call(json!({"op": "settings.set", "language": "xx"}))["ok"] != 1 && settings(&mut conn)["language"] == "ko");

    press_language(&window);
    wait_until(|| settings(&mut conn).get("language").is_none());
    window.until(|u| title_widths(u).is_some_and(|ws| ws == english));
}

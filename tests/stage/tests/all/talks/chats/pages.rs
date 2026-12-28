//! The chats of a folder a page at a time: nothing is left out, whichever door is asked and wherever the chats are, and a click on a card brings the chat back.

use lico_stage::accounts::account;
use lico_stage::{argv, calls, centre, http, lines, new_session, seeds, wait_until, Desk, Folder, Programs, Window};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::Path;

use super::latest::{far_account, gpu_box};
use crate::talks::common::{chats, chats_with_http, home_of, ids, own, path, place, printed, text, valid};

const AT: u64 = 1_760_000_000;

fn codex_id(number: u64) -> String {
    format!("019a1111-2222-7000-8000-0000000000{number:02}")
}

/// A value in the address of a request.
fn in_address(at: &Path) -> String {
    path(at).replace('/', "%2F")
}

/// The record of a session that was opened on an earlier chat begins with that chat.
#[track_caller]
fn opens_with(record: &[String], id: &str, asked: &str, answered: &str) {
    for part in [format!("resumed {id}"), format!(">> {asked}"), answered.to_string()] {
        assert!(record.iter().any(|line| line.contains(&part)), "{part} in {record:?}");
    }
}

#[test]
fn every_chat_of_a_folder_is_on_one_of_its_pages_the_same_at_every_door_here_without_a_folder_and_on_another_computer() {
    let folder = Folder::new();
    let (alpha, other) = (place(&folder, "proj-alpha"), place(&folder, "proj-other"));
    let (computers, args) = gpu_box(&folder);
    let far = computers.home("gpu-box").join("projects/experiment");
    std::fs::create_dir_all(&far).unwrap();
    let far = far.canonicalize().unwrap();
    let (run, token) = chats_with_http(&folder, args);
    let mut conn = run.conn();
    let (claude, codex) = (account(&mut conn, "claude", "LocalClaude"), account(&mut conn, "codex", "LocalCodex"));
    let (_, far_claude) = far_account(&mut conn, &computers, "claude", "RemoteClaude");
    let (_, far_codex) = far_account(&mut conn, &computers, "codex", "RemoteCodex");
    let (home, codex_home) = (home_of(&folder, &claude, "claude"), home_of(&folder, &codex, "codex"));
    let mut expected = Vec::new();
    for n in 1..=20 {
        let id = own(&format!("cl-past-{n:02}"));
        seeds::claude(&home, "proj-alpha", &id, path(&alpha), &format!("Claude task {n:02} in alpha"), &format!("Claude answer {n:02}"), AT + n);
        expected.insert(0, id);
    }
    for n in 1..=15 {
        seeds::codex(&codex_home, &codex_id(n), path(&alpha), &format!("Codex needle {n:02} in alpha"), &format!("Codex answer {n:02}"), AT + 20 + n);
        expected.insert(0, codex_id(n));
    }
    seeds::claude(&home, "proj-other", "cl-other-99", path(&other), "Unrelated folder", "Skip", AT + 999);
    for n in 1..=3 {
        let at = folder.join(&format!("state/workspaces/sglob{n}"));
        seeds::private_folder(&at);
        seeds::claude(&home, "workspaces", &format!("cl-glob-{n:02}"), path(&at.canonicalize().unwrap()), &format!("Quick global question {n}"), "answer", AT + 100 + n);
    }
    seeds::claude(&far_claude, "exp", "cl-ssh-01", path(&far), "Remote GPU debug", "Fixed the build", AT + 201);
    seeds::codex(&far_codex, "019a9999-8888-7000-8000-000000000001", path(&far), "Remote benchmark run", "It is faster", AT + 202);

    let port = run.http_port.unwrap();
    let get = |address: String| http::api(port, &token, "GET", &format!("/v1/sessions/chats?{address}"), None);
    let request = json!({"op": "session.chats", "cwd": alpha, "offset": 0, "limit": 12});
    let page = valid(&mut conn, request.clone());
    assert_eq!(json!([page["total"], page["has_more"], ids(&page).len()]), json!([35, true, 12]));
    assert_eq!(printed(&run, &["chat", "list", "--cwd", path(&alpha), "--offset", "0", "--limit", "12"]), page);
    assert_eq!(get(format!("cwd={}&offset=0&limit=12", in_address(&alpha))), (200, page.clone()));
    assert_eq!(http::api(port, &token, "POST", "/v1", Some(request)), (200, page));

    let mut walked = Vec::new();
    for offset in [0, 12, 24] {
        let page = chats(&mut conn, json!({"cwd": alpha, "offset": offset, "limit": 12}));
        assert_eq!(json!([page["total"], page["has_more"]]), json!([35, offset < 24]));
        walked.extend(ids(&page).into_iter().map(str::to_string));
    }
    assert_eq!(walked, expected, "every one, the newest first");
    assert_eq!(ids(&chats(&mut conn, json!({"cwd": alpha, "query": "needle 07"}))), [codex_id(7)]);

    let none = chats(&mut conn, json!({"global": true}));
    assert_eq!((printed(&run, &["chat", "list", "--global"]), get("global=1".into())), (none.clone(), (200, none.clone())));
    assert_eq!(json!([none["scope"], none["total"]]), json!(["global", 3]));
    assert!(none["items"].as_array().unwrap().iter().all(|item| item["global"] == true && item["cwd"].is_null()), "{none}");

    let there = chats(&mut conn, json!({"ssh_host": "gpu-box", "cwd": far}));
    assert_eq!(printed(&run, &["chat", "list", "--ssh-host", "gpu-box", "--cwd", path(&far)]), there);
    assert_eq!(get(format!("ssh_host=gpu-box&cwd={}", in_address(&far))), (200, there.clone()));
    let kinds: HashSet<_> = there["items"].as_array().unwrap().iter().map(|item| text(&item["provider"])).collect();
    assert_eq!((&there["total"], kinds), (&json!(2), HashSet::from(["claude", "codex"])));
    assert!(there["items"].as_array().unwrap().iter().all(|item| item["cwd"] == path(&far) && item["global"] == false), "{there}");
    assert_eq!(conn.refused(json!({"op": "session.chats", "cwd": alpha, "global": true})), "bad_request");

    let resumed = |kind: &str, account: &str, id: &str| {
        let made = printed(&run, &["session", "create", "--kind", kind, "--account", account, "--cwd", path(&alpha), "--resume", id]);
        assert_eq!(made["ok"], 1, "{made}");
        lines(&run.log, text(&made["session"]))
    };
    let past = &own("cl-past-20")[..];
    opens_with(&resumed("claude", &claude, past), past, "Claude task 20 in alpha", "Claude answer 20");
    wait_until(|| argv(&folder, "claude").iter().any(|args| args.contains(&"--resume".into()) && args.contains(&past.into())));
    let last = codex_id(15);
    opens_with(&resumed("codex", &codex, &last), &last, "Codex needle 15 in alpha", "Codex answer 15");
    wait_until(|| calls(&folder, "codex", "thread/resume").iter().any(|params| params["threadId"] == last));
}

/// The list of Chats once it is read, when `check` holds for it.
#[track_caller]
fn read(window: &Window, mut check: impl FnMut(&Value) -> bool) -> Value {
    window.until(|u| u["sidebar"]["tab"] == "chats" && u["sidebar"]["chats_loading"] == false && check(&u["sidebar"]))["sidebar"].take()
}

fn shown(list: &Value) -> Vec<String> {
    list["chats_entries"].as_array().unwrap().iter().map(|card| text(&card["provider_session"]).to_string()).collect()
}

/// Clicks the card for which `key` is `value`.
#[track_caller]
fn click_card(window: &Window, key: &str, value: &str) -> Value {
    let of = |list: &Value| list["chats_entries"].as_array().unwrap().iter().find(|card| card[key] == value).cloned();
    let card = of(&read(window, |list| of(list).is_some())).unwrap();
    window.click(centre(&card["rect"]));
    card
}

#[test]
fn the_window_leads_through_all_pages_finds_a_chat_by_its_words_and_a_click_brings_back_an_open_a_closed_and_an_earlier_chat() {
    const TOP: &str = "019a2222-3333-7000-8000-000000000034";
    let desk = Desk::new();
    let project = place(&desk.folder, "proj-workbench");
    let mut args = Programs::new().with(&desk.folder, "claude", &[]).with(&desk.folder, "codex", &[]).args(&desk.folder);
    let log = desk.folder.join("log");
    args.extend(["--text".into(), "--log-dir".into(), log.clone().into()]);
    desk.host(0, &args);
    let mut conn = desk.conn();
    let (claude, codex) = (account(&mut conn, "claude", "ClaudeWork"), account(&mut conn, "codex", "CodexWork"));
    let state = desk.state();
    let (home, codex_home) = (state.join("accounts").join(&claude).join("claude"), state.join("accounts").join(&codex).join("codex"));
    let old = 1_700_000_000;
    for n in 1..20 {
        seeds::claude(&home, "proj-workbench", &format!("cl-hist-{n:02}"), path(&project), &format!("Historical Claude item {n:02}"), "Historical Claude reply", old + n);
    }
    for n in 1..15 {
        seeds::codex(&codex_home, &format!("019a2222-3333-7000-8000-0000000000{n:02}"), path(&project), &format!("CodexCard{n:02} refactor"), "done", old + 100 + n);
    }
    let late = 1_750_000_000;
    seeds::codex(&codex_home, TOP, path(&project), "Optimize sidebar pagination", "Pagination optimized cleanly.", late + 1);
    let outside = &own("cl-gui-ext-top")[..];
    seeds::claude(&home, "proj-workbench", outside, path(&project), "Fix telemetry layout", "Telemetry layout updated.", late + 2);
    let nowhere = state.join("workspaces/s_glob_hist");
    seeds::private_folder(&nowhere);
    for (n, asked) in [(1, "Global scratch math"), (2, "Global shell tip")] {
        seeds::claude(&home, "workspaces", &format!("cl-glob-hist-{n}"), path(&nowhere.canonicalize().unwrap()), asked, "42", late + 9 + n);
    }
    let mut open = |name: &str| new_session(&mut conn, "claude", json!({"account": claude, "mode": "auto", "cwd": project, "name": name}));
    let ((closed, generation), (running, _)) = (open("ClosedChat"), open("OpenChat"));
    conn.ok(json!({"op": "input", "session": closed, "generation": generation, "request_id": "c0", "text": "initial turn"}));
    wait_until(|| lines(&log, &closed).contains(&"[turn completed]".into()));
    valid(&mut conn, json!({"op": "session.close", "session": closed, "generation": generation}));
    wait_until(|| conn.session(&closed)["state"] == "disconnected");

    let window = desk.open();
    let tabs = |u: &Value| u["tabs"]["items"].as_array().unwrap().len();
    window.until(|u| tabs(u) == 2 && u["sidebar"]["shown"] == true);
    window.click(window.tab_body(&running));
    let front = window.until(|u| u["selected"] == running && u["sidebar"]["cwd"] == path(&project));
    window.click(centre(&front["sidebar"]["chats_tab_rect"]));

    // the 37 of the folder and the two without one, a page at a time and back again
    let mut list = read(&window, |list| list["chats_total"] == 39);
    let pages = list["chats_total_pages"].as_u64().unwrap();
    assert!(pages >= 2 && list["chats_page"] == 1, "{list}");
    let mut seen = shown(&list);
    for page in 2..=pages {
        window.click(centre(&list["next_rect"]));
        let last = shown(&list);
        list = read(&window, |list| list["chats_page"] == page && shown(list) != last); // (the number of the page is there before its cards)
        seen.extend(shown(&list));
    }
    let distinct: HashSet<_> = seen.iter().map(String::as_str).collect();
    assert_eq!((seen.len(), distinct.len()), (39, 39));
    assert!(distinct.contains("cl-glob-hist-1") && distinct.contains("cl-glob-hist-2"));
    for page in (1..pages).rev() {
        window.click(centre(&list["prev_rect"]));
        list = read(&window, |list| list["chats_page"] == page);
    }

    window.click(centre(&list["filter_rect"]));
    window.type_text("CodexCard07");
    let found = read(&window, |list| list["chats_total"] == 1 && shown(list).len() == 1);
    assert!(text(&found["chats_entries"][0]["title"]).contains("CodexCard07"), "{found}");
    window.click(centre(&found["filter_clear_rect"]));
    let list = read(&window, |list| list["chats_total"] == 39);
    assert!(list["global_rect"].is_null() && list["active_dir_rect"].is_null() && list["chats_scope"] == "all", "one list, whatever the folder: {list}");

    assert_eq!(click_card(&window, "open_session", &closed)["open_state"], "disconnected");
    window.until(|u| u["selected"] == closed && conn.session(&closed)["state"] == "running");
    assert_eq!(tabs(&window.ui()), 2, "it goes on in its own tab");
    click_card(&window, "open_session", &running);
    let front = window.until(|u| u["selected"] == running);
    assert_eq!(tabs(&front), 2);

    let mut known = vec![closed, running];
    for (id, asked, answered) in [(outside, "Fix telemetry layout", "Telemetry layout updated."), (TOP, "Optimize sidebar pagination", "Pagination optimized cleanly.")] {
        click_card(&window, "provider_session", id);
        let new = window.when(|u| u["selected"].as_str().filter(|session| tabs(u) == known.len() + 1 && !known.iter().any(|old| old == session)).map(str::to_string));
        opens_with(&lines(&log, &new), id, asked, answered);
        known.push(new);
    }
    wait_until(|| argv(&desk.folder, "claude").iter().any(|args| args.contains(&"--resume".into()) && args.contains(&outside.into())));
    wait_until(|| calls(&desk.folder, "codex", "thread/resume").iter().any(|params| params["threadId"] == TOP));
}

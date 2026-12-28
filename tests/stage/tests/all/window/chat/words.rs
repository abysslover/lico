//! M25-P28e in the real window: the toolbar magnifier opens the whole-machine word search; typing words and pressing Enter finds conversations by title, saying, or folder; Down/Up/Enter or
//! clicking a hit opens the conversation as a card of Chats does; Escape closes without opening anything.

use lico_stage::flows::three_programs;
use lico_stage::seeds;
use lico_stage::{centre, Desk, Window};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const IN_ID: &str = "7c1d2e3f-0000-4000-8000-0000000000a1";
const OUT_ID: &str = "7c1d2e3f-0000-4000-8000-0000000000b1";
const SECRET_ID: &str = "7c1d2e3f-0000-4000-8000-0000000000c1";
const PRIVATE_NOTE: &str = "hunter2-is-not-for-a-reader";

fn write_claude_record(home: &Path, folder: &Path, sid: &str, turns: &[(&str, &str)], at: u64) {
    let cwd = folder.canonicalize().unwrap().to_str().unwrap().to_string();
    let lines: Vec<Value> = turns
        .iter()
        .enumerate()
        .map(|(n, (role, text))| {
            let content = if *role == "user" { json!(text) } else { json!([{"type": "text", "text": text}]) };
            let mut doc = json!({
                "type": role,
                "version": "2.1.330",
                "timestamp": format!("2026-11-01T10:{:02}:{:02}Z", n / 12, (n % 12) * 5),
                "message": {"role": role, "content": content},
            });
            if n == 0 {
                doc["cwd"] = json!(cwd);
                doc["sessionId"] = json!(sid);
            }
            doc
        })
        .collect();
    let path = home.join(".claude/projects/-work-alpha").join(format!("{sid}.jsonl"));
    seeds::record(&path, &lines, at);
}

/// Seed two folders (`alpha`, `alphabet`) and three Claude conversations made two hours old so the host will resume them.
fn old_world(desk: &Desk) -> (PathBuf, PathBuf) {
    let a = desk.folder.join("work/alpha");
    let other = desk.folder.join("work/alphabet");
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    let home = desk.folder.join("home");
    let two_hours_ago = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs().saturating_sub(7200);
    write_claude_record(&home, &a, IN_ID, &[("user", "where is the ferry timetable kept"), ("assistant", "In the blue binder, as the plan says."), ("user", "thanks")], two_hours_ago);
    write_claude_record(&home, &other, OUT_ID, &[("user", "what does the ferry cost"), ("assistant", "Nine coins.")], two_hours_ago);
    write_claude_record(&home, &a, SECRET_ID, &[("user", &format!("my password: {PRIVATE_NOTE} and the ferry")), ("assistant", "I will not repeat it.")], two_hours_ago);
    (a, other)
}

fn open_screen(window: &Window) -> Value {
    let u = window.until(|x| x["toolbar"]["shown"] == true && x["toolbar"]["buttons"].as_array().is_some_and(|b| b.iter().any(|btn| btn["id"] == "words" && btn["rect"].is_array())));
    let words = u["toolbar"]["buttons"].as_array().unwrap().iter().find(|b| b["id"] == "words").unwrap();
    assert!(words["icon"] == "search" && words["label"] == "Search words", "{words}");
    window.click(centre(&words["rect"]));
    window.when(|u| (u["panel"]["title"] == "Search words" && u["panel"]["text_entry"] == true).then(|| u["panel"].clone()))
}

fn search(window: &Window, text: &str) -> Value {
    window.type_text(text);
    window.until(|u| u["panel"]["input"] == text);
    window.key("Return");
    window.when(|u| {
        let s = &u["panel"]["words"];
        (s["asked"] == text && s["pending"] == false).then(|| s.clone())
    })
}

fn handles(found: &Value) -> Vec<String> {
    found["hits"].as_array().unwrap().iter().map(|h| h["handle"].as_str().unwrap().to_string()).collect()
}

fn body_lines(window: &Window) -> Vec<String> {
    window.ui()["panel"]["body"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect()
}

#[test]
fn the_words_button_opens_the_screen_and_finds_title_saying_and_folder() {
    let desk = Desk::new();
    desk.host(0, &three_programs(&desk.folder, "yes"));
    let window = desk.open();
    let (a, other) = old_world(&desk);

    let opened = open_screen(&window);
    assert!(opened["body"].as_array().unwrap().iter().any(|l| l.as_str().is_some_and(|s| s.contains("Type the words you look for"))), "{opened}");

    let found = search(&window, "ferry");
    let got: BTreeSet<String> = handles(&found).into_iter().collect();
    let want: BTreeSet<String> = [format!("claude:{IN_ID}"), format!("claude:{OUT_ID}")].into_iter().collect();
    assert!(got == want && found["matched"] == 2, "{found}");
    let body = body_lines(&window);
    let a_real = a.canonicalize().unwrap().to_str().unwrap().to_string();
    assert!(body.iter().any(|l| l.contains("Claude") && l.to_ascii_lowercase().contains("ferry")) && body.iter().any(|l| l.contains(&a_real)), "{body:?}");

    let said = search(&window, "binder");
    assert_eq!(handles(&said), [format!("claude:{IN_ID}")]);
    assert!(said["hits"][0]["said"].as_str().is_some_and(|s| s.contains("binder")), "{said}");
    assert!(body_lines(&window).iter().any(|l| l.contains('"') && l.contains("binder")), "the saying is quoted under the folder");

    let path = search(&window, "alphabet");
    assert_eq!(handles(&path), [format!("claude:{OUT_ID}")]);
    assert!(path["hits"][0]["said"].is_null() && path["hits"][0]["folder"] == other.canonicalize().unwrap().to_str().unwrap(), "{path}");

    let nothing = search(&window, "ferry lighthouse");
    assert!(nothing["hits"].as_array().unwrap().is_empty() && body_lines(&window).iter().any(|l| l.contains("Nothing has all of")), "{nothing}");

    window.key("Escape");
    window.until(|u| u["panel"].is_null());
    assert!(window.ui()["rows"].as_array().unwrap().is_empty(), "closing the screen opened nothing");
}

#[test]
fn a_hit_opens_as_a_card_of_chats_does_by_the_arrows_and_enter_or_by_a_click() {
    // Part 1: Down/Up navigation and Enter on focused hit opens the conversation.
    {
        let desk = Desk::new();
        desk.host(0, &three_programs(&desk.folder, "yes"));
        let window = desk.open();
        old_world(&desk);
        open_screen(&window);
        search(&window, "ferry");
        assert!(window.ui()["panel"]["words"]["focus"].is_null(), "keys start on the input line");
        window.key("Down");
        window.until(|u| u["panel"]["words"]["focus"] == 0);
        window.key("Up");
        window.until(|u| u["panel"]["words"]["focus"].is_null());
        window.keys(&["Down", "Return"]);
        window.until(|u| u["panel"].is_null());
        let u = window.until(|u| u["rows"].as_array().is_some_and(|r| r.len() == 1));
        assert_eq!(u["rows"][0]["provider"], "claude");
    }

    // Part 2: clicking a hit line opens the conversation directly.
    {
        let desk = Desk::new();
        desk.host(0, &three_programs(&desk.folder, "yes"));
        let window = desk.open();
        old_world(&desk);
        open_screen(&window);
        let found = search(&window, "binder");
        assert_eq!(handles(&found), [format!("claude:{IN_ID}")]);
        let u = window.ui();
        let first = u["panel"]["body"].as_array().unwrap().iter().position(|t| t.as_str().is_some_and(|s| s.contains("Claude"))).unwrap() as u64;
        let line = u["layout"]["lines"].as_array().unwrap().iter().find(|l| l[2].as_u64() == Some(first)).unwrap();
        let y = (line[0].as_f64().unwrap() + line[1].as_f64().unwrap()) / 2.0;
        window.click((u["layout"]["list_w"].as_f64().unwrap() + 200.0, y));
        let u = window.until(|u| u["panel"].is_null() && u["rows"].as_array().is_some_and(|r| r.len() == 1));
        assert_eq!(u["rows"][0]["provider"], "claude");
    }
}

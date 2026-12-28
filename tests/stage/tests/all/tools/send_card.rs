//! The card of a message: what the person reads before the yes, page by page, in the protocol and on the command line; and that nothing the host keeps of it is open to others.

use super::{header, message_from, Session, World, CLEAN, DIRTY};
use lico_stage::http::{ask, Ask};
use lico_stage::{protocol, wait_until};
use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

const PAGE: usize = 16384;

fn asking() -> (World, Session, Session) {
    let w = World::new().that_asks();
    let (caller, target) = (w.named("writer"), w.named("docs"));
    (w, caller, target)
}

fn wants(w: &World, by: &Session, to: &Session, text: &str) -> i64 {
    w.wants(by, "send", json!({"to": to.id, "text": text}))
}

fn page_of(caller: &Session, card: i64, more: Value) -> Value {
    let mut request = json!({"op": "approval.text", "session": caller.id, "generation": caller.generation, "approval_id": card});
    request.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    request
}

/// The text behind a card, page by page as the window reads it.
#[track_caller]
fn pages(w: &World, caller: &Session, card: i64, limit: Option<usize>) -> Vec<Value> {
    let (mut got, mut at) = (Vec::new(), Some(0));
    while let Some(offset) = at {
        let request = page_of(caller, card, limit.map_or(json!({"offset": offset}), |limit| json!({"offset": offset, "limit": limit})));
        assert_eq!(protocol::request(&request), [""; 0]);
        let page = w.ok(request);
        assert!(protocol::reply("approval.text", &page).is_empty() && page["offset"] == offset, "{page}");
        at = page["next"].as_u64();
        got.push(page);
    }
    got
}

fn text(page: &Value) -> &str {
    page["text"].as_str().unwrap()
}

#[test]
fn send_takes_the_receiver_and_the_text_and_nothing_else() {
    let w = World::new();
    let list = w.door(&w.in_a_folder()).rpc("tools/list", Some(json!({})), Some(1), &[]).1;
    let send = list["result"]["tools"].as_array().unwrap().iter().find(|tool| tool["name"] == "send").unwrap().clone();
    let schema = &send["inputSchema"];
    let mut names: Vec<&String> = schema["properties"].as_object().unwrap().keys().collect();
    names.sort();
    assert!(schema["required"] == json!(["to", "text"]) && names == ["text", "to"], "`from` is never one: {schema}");
}

#[test]
fn the_card_its_pages_the_command_the_record_and_the_program_have_the_same_cleaned_text() {
    let (w, caller, target) = asking();
    let clean = format!("tag-1 {CLEAN}");
    let card = wants(&w, &caller, &target, &format!("tag-1 {DIRTY}"));
    assert_eq!(w.cards(&caller)[0]["prompt"], format!("send to 'docs' ({}) | {} B, 2 lines | 12 hidden characters removed | \"tag-1 redevil\"", target.short(), clean.len()));
    let page = w.ok(page_of(&caller, card, json!({"offset": 0})));
    assert!(text(&page) == clean && page["total"] == clean.len(), "{page}");
    let shown = w.cli(&["approval", "show", &caller.id, &card.to_string()]);
    let said: Value = serde_json::from_slice(&shown.stdout).unwrap();
    assert!(shown.status.success() && text(&said) == clean && said["total"] == clean.len(), "{said}");
    w.allow(&caller, card);
    w.when_handed("tag-1");
    let handed = w.handed("tag-1");
    let (head, body) = handed[0].split_once('\n').unwrap();
    let said = header(head).unwrap_or_else(|| panic!("{head}"));
    assert!(handed.len() == 1 && said == message_from("writer", &caller, &format!("{} B", clean.len()), None) && body == clean, "{handed:?}");
    w.until_line(&target, ">> second line");
    assert!(!w.lines(&target).join("").contains(['\x1b', '\u{202e}', '\u{200b}', '\r']));
}

#[test]
fn a_text_that_shows_nothing_is_refused_without_a_card_and_a_word_or_a_heart_gets_one() {
    let (w, caller, target) = asking();
    // empty once cleaned, or what is left draws nothing: a blank braille cell, a mark with nothing to sit on, a space, a line break
    for nothing in ["\u{200b}", "\x1b[0m\u{e0041}", "\x1b]0;title\x07", "\u{2800}", "\u{301}", " ", "\n", "\x1b[31m\u{2800}", "\x1b]0;t\x07\u{200b}\u{2800}"] {
        let said = w.call(&caller, "send", json!({"to": target.id, "text": nothing})).unwrap_err();
        assert!(said.starts_with("bad_request: ") && said.contains("draw nothing"), "{nothing:?}: {said}");
    }
    assert!(w.cards(&caller).is_null() && w.heads(&target).is_empty());
    for (something, first) in [("word", 'w'), ("\u{2764}\u{fe0f}", '\u{2764}')] {
        let card = wants(&w, &caller, &target, something);
        let cards = w.cards(&caller);
        assert!(cards.as_array().unwrap().len() == 1 && cards[0]["approval_id"] == card && cards[0]["prompt"].as_str().unwrap().contains(first), "{cards}");
        assert_eq!(w.decide(&caller, card, "deny")["ok"], 1);
    }
}

#[test]
fn a_text_over_the_limit_is_refused_with_the_way_out_and_one_under_it_is_kept_whole_in_a_file() {
    let w = World::new().that_asks();
    let (caller, target) = (w.named("writer"), w.named("reader"));
    let door = w.door(&caller);
    let big = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "send", "arguments": {"to": target.id, "text": "x".repeat(130 * 1024)}}});
    let answer = ask(door.port, Ask {
        headers: vec![("Authorization", door.authorization.clone()), ("Content-Type", "application/json".into())], body: big.to_string().into_bytes(), ..Ask::default() });
    let said = answer.json()["error"]["message"].as_str().unwrap().to_string();
    assert!(answer.status == 413 && said.starts_with("too_large: ") && ["128 KiB", "split", "file", "person"].iter().all(|word| said.contains(word)), "{} {said}", answer.status);
    assert!(w.heads(&target).is_empty() && w.cards(&caller).is_null());
    let text = "0123456789abcdef".repeat(7000);
    let card = wants(&w, &caller, &target, &text);
    let prompt = w.cards(&caller)[0]["prompt"].as_str().unwrap().to_string();
    assert!(prompt.chars().count() <= 200 && prompt.contains("109.4 KiB"), "{prompt}");
    w.allow(&caller, card);
    wait_until(|| !w.heads(&target).is_empty());
    let files = w.files(&target);
    assert!(files.len() == 1 && std::fs::read_to_string(&files[0]).unwrap().ends_with(&format!("\n\n{text}")), "{files:?}");
    // only the host's own words: the answer of the receiver comes back too, and the stand-in repeats all it was given, the place of the file with it
    let fits = |line: &str| line.starts_with(">> approved and done: ") && line.contains("(file)");
    w.when_line(&caller, fits);
    assert!(w.lines(&caller).iter().filter(|line| fits(line)).all(|line| !line.contains("handoff") && !line.contains("_message.md")), "the caller is not told where the file is");
}

#[test]
fn the_card_its_event_the_status_and_the_answers_follow_the_protocol() {
    let (w, caller, target) = asking();
    let mut watcher = w.host.conn();
    watcher.ok(json!({"op": "subscribe", "session": caller.id, "after": -1, "snapshot": false}));
    let card = wants(&w, &caller, &target, "for the protocol");
    let event = loop {
        let event = watcher.read();
        if event["ev"] == "approval" {
            break event;
        }
    };
    assert!(protocol::event(&event).is_empty() && event["approval_id"] == card && event["tool"] == "send", "{event}");
    assert_eq!(protocol::reply("status", &w.ok(json!({"op": "status"}))), [""; 0]);
    let mut request = json!({"op": "approval.answer", "session": caller.id, "generation": caller.generation, "approval_id": card, "answer": "allow", "keep": true});
    assert_eq!(protocol::request(&request), [""; 0]);
    let done = w.say(request.clone());
    assert!(protocol::reply("approval.answer", &done).is_empty() && done["outcome"] == "done", "{done}");
    let again = w.say(request.clone());
    assert!(protocol::refusal(&again).is_empty() && again["error"] == "unknown_approval", "{again}");
    request["keep"] = json!("yes");
    let bad = w.say(request);
    assert!(protocol::refusal(&bad).is_empty() && bad["error"] == "bad_request", "{bad}");
    assert!(protocol::errors().contains(&"expired"));
}

#[test]
fn the_whole_text_behind_a_card_is_read_in_pages_while_it_waits_and_only_then() {
    let (w, caller, target) = asking();
    let whole = "\u{e9}\u{d55c}\u{1f600} line\n".repeat(3000); // 15 bytes a time: three pages
    let card = wants(&w, &caller, &target, &whole);
    let got = pages(&w, &caller, card, None);
    assert!(got.len() == 3 && got.iter().map(text).collect::<String>() == whole);
    assert!(got.iter().all(|page| text(page).len() <= PAGE && page["total"] == whole.len()) && got[2]["next"].is_null());
    let small: Vec<usize> = pages(&w, &caller, card, Some(4)).iter().take(3).map(|page| text(page).len()).collect();
    assert_eq!(small, [2, 3, 4], "four bytes at most, and a character is never cut");
    for bad in [json!({"limit": 3}), json!({"limit": PAGE + 1}), json!({"offset": -1}), json!({"offset": 1_000_000}), json!({"offset": 1})] {
        assert_eq!(w.refused(page_of(&caller, card, bad.clone())), "bad_request", "{bad}");
    }
    let later = Session { id: caller.id.clone(), generation: caller.generation + 1 };
    assert_eq!(w.refused(page_of(&later, card, json!({}))), "stale_generation");
    assert_eq!(w.refused(page_of(&caller, card + 5, json!({}))), "unknown_approval");
    assert_eq!(w.refused(page_of(&target, card, json!({}))), "unknown_approval", "the card is the caller's");
    w.up_to_now(&target);
    assert_eq!(w.heads(&target), [""; 0], "to read is not to decide");
    assert_eq!(w.decide_for_good(&caller, card, "allow")["outcome"], "done");
    assert_eq!(w.refused(page_of(&caller, card, json!({}))), "unknown_approval");
    assert_eq!(protocol::reply("status", &w.ok(json!({"op": "status"}))), [""; 0]);
    let row = w.row(&caller);
    assert!(row["allowed"] == json!([{"tool": "send", "to": target.id}]) && row.get("approvals").is_none(), "{row}");
    assert!(w.ok(json!({"op": "hello"}))["ops"].as_array().unwrap().contains(&json!("approval.text")));
}

#[test]
fn the_command_shows_the_pages_of_a_card_and_answers_it_for_once_or_for_good() {
    let (w, caller, target) = asking();
    let whole = "word ".repeat(5000); // two pages
    let card = wants(&w, &caller, &target, &whole).to_string();
    let run = |args: &[&str]| {
        let done = w.cli(&[&["approval"], args].concat());
        (done.status.code().unwrap(), serde_json::from_slice::<Value>(&done.stdout).unwrap_or_default())
    };
    let (code, first) = run(&["show", &caller.id, &card]);
    assert!(code == 0 && first["offset"] == 0 && first["total"] == 25000 && first["next"] == PAGE && text(&first) == &whole[..PAGE], "{code} {first}");
    let (code, last) = run(&["show", &caller.id, &card, "16384"]);
    assert!(code == 0 && last["next"].is_null() && text(&last) == &whole[PAGE..], "{code} {last}");
    assert_eq!((run(&["show", &caller.id, &card, "x"]).0, run(&["show", &caller.id, "9999"]).0), (1, 2));
    let (code, done) = run(&["answer", &caller.id, &card, "allow", "--keep"]);
    assert!(code == 0 && done["outcome"] == "done", "{code} {done}");
    let said = w.call(&caller, "send", json!({"to": target.id, "text": "after the allowance"})).unwrap();
    assert!(said.starts_with(r#"{"delivery""#), "{said}");
    let second = wants(&w, &caller, &w.named("other"), "to another").to_string();
    assert_eq!(run(&["answer", &caller.id, &second, "deny", "--keep"]).0, 2, "a no cannot be kept");
    assert_eq!(run(&["answer", &caller.id, &second, "deny", "--forever"]).0, 1);
    assert_eq!(run(&["answer", &caller.id, &second, "deny"]).0, 0);
}

/// The kit starts the host under the usual umask, so the host has to see to it itself.
#[test]
fn nothing_the_host_made_is_open_to_the_group_or_to_others() {
    let w = World::new().that_asks();
    let (sender, receiver) = (w.named("writer"), w.session(json!({})));
    let sent = w.ok(json!({"op": "transfer.send", "from": sender.id, "to": receiver.id, "kind": "text", "text": "x".repeat(5000)}));
    assert_eq!(sent["delivery"], "file");
    let root = w.folder.path();
    let mut all: Vec<PathBuf> = vec![root.into(), w.host.socket.clone(), PathBuf::from(format!("{}.lock", w.host.socket.display()))];
    all.extend(["log", "registry", "handoff", "workspaces", "tools"].map(|name| root.join(name)));
    assert!(all.iter().all(|path| path.exists()), "{all:?}");
    for at in 3..8 {
        under(&all[at].clone(), &mut all);
    }
    // the host writes some files by a temporary name: one that was listed may be gone
    let open: Vec<_> = all.iter().filter(|path| path.symlink_metadata().is_ok_and(|m| !m.file_type().is_symlink() && m.permissions().mode() & 0o077 != 0)).collect();
    assert!(all.len() > 12 && open.is_empty(), "{} {open:?}", all.len());
}

fn under(at: &std::path::Path, all: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(at).into_iter().flatten().flatten() {
        all.push(entry.path());
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            under(&entry.path(), all);
        }
    }
}

//! `find.words` for another computer (M30-P03), with a stand-in for `ssh`: the far end runs here in a home of its own, and the computer `offline-box` does not answer.

use super::*;
use crate::test_shared::World;
use lico_calls::test_support::Scratch;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

const HOST: &str = "gpu-box";
const A: &str = "s00000000000000aa";
const B: &str = "s00000000000000bb";
const C: &str = "s00000000000000cc";

/// A host whose `ssh` is the stand-in, with the sessions `ids`, and the folder of the records of the other computer.
fn far(ids: &[&str]) -> (World, PathBuf) {
    let dir = Scratch::new("words_there");
    let (home, ssh) = (dir.0.join("far_home"), dir.0.join("ssh.sh"));
    let kept = home.join(".local/state/lico/kept/local");
    std::fs::create_dir_all(&kept).unwrap();
    for folder in [kept.clone(), kept.parent().unwrap().to_path_buf()] {
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    crate::ssh_port::stand_in(&ssh, &format!("#!/bin/sh\nfor last; do :; done\ncase \" $* \" in *\" offline-box \"*) exit 255 ;; esac\nexport HOME={}\nunset XDG_STATE_HOME\nexec sh -c \"$last\"\n", home.display()));
    let mut cfg = crate::test_shared::config(&dir.0.join("host"));
    cfg.ssh_bin = ssh;
    (World::attach(Arc::new(crate::test_shared::shared_with(cfg)), dir, ids), kept)
}

fn keep(kept: &std::path::Path, name: &str, sayings: &[(&str, &str)], about: Option<&str>, at: i64) {
    let record = kept.join(format!("{name}.jsonl"));
    let lines: String = sayings.iter().map(|(kind, text)| format!("{}\n", json!({"v": 1, "t": kind, "text": text, "at": at}))).collect();
    std::fs::write(&record, lines).unwrap();
    let mut files = vec![record.clone()];
    if let Some(about) = about {
        files.push(kept.join(format!("{name}.about")));
        std::fs::write(&files[1], about).unwrap();
    }
    for file in files {
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    assert!(std::process::Command::new("touch").arg("-d").arg(format!("@{at}")).arg(record).status().unwrap().success());
}

fn handles(reply: &serde_json::Map<String, Value>) -> Vec<String> {
    reply["hits"].as_array().unwrap().iter().map(|h| h["handle"].as_str().unwrap().to_string()).collect()
}

#[test]
fn a_word_said_in_a_chat_kept_there_is_a_hit_that_names_its_computer_and_the_session_of_this_host_that_holds_it() {
    let (w, kept) = far(&["s_holds_b"]);
    keep(&kept, A, &[("user", "remember the Kiwi number 42"), ("assistant", "I will.")], Some(r#"{"cwd":"/srv/work","title":"Numbers"}"#), 1_700_000_300);
    keep(&kept, B, &[("user", "what fruit is green"), ("assistant", "A kiwi is green inside.")], None, 1_700_000_200);
    keep(&kept, C, &[("user", "nothing of that fruit here")], None, 1_700_000_100);
    w.with("s_holds_b", |s| {
        s.provider = "local";
        s.codex_thread = Some(B.into());
        s.settings.target = Some(lico_driver::Target { ssh_host: Some(HOST.into()), ..lico_driver::Target::simple("127.0.0.1:8000".parse().unwrap(), lico_driver::Api::OpenAi, "m") });
    });
    let reply = sought(&w.shared, HOST, "kiwi", None, None).unwrap();
    assert_eq!(handles(&reply), vec![format!("local:{A}"), format!("local:{B}")], "the newest first");
    assert_eq!((reply["matched"].clone(), reply["looked"].clone(), reply["next"].clone(), reply["ssh_host"].clone(), reply["cut"].clone()), (json!(2), json!(3), Value::Null, json!(HOST), json!([])));
    let (a, b) = (&reply["hits"][0], &reply["hits"][1]);
    assert_eq!(*a, json!({"handle": format!("local:{A}"), "program": "local", "at": 1_700_000_300u64, "title": "Numbers", "folder": "/srv/work", "account": null, "session": null, "said": "person: remember the Kiwi number 42", "ssh_host": HOST}));
    assert_eq!((b["title"].clone(), b["folder"].clone(), b["session"].clone(), b["said"].clone()), (json!("what fruit is green"), json!("~"), json!("s_holds_b"), json!("agent: A kiwi is green inside.")), "no note: the first words, the home there, and the tab that holds it");
    let text = reply["text"].as_str().unwrap();
    assert!(text.starts_with(&format!("find: kiwi in the chats kept on {HOST}\nchats: 2 of 2 that hold every word (3 looked at)\n")) && text.contains(&format!("  local:{A} ")) && text.contains("\"Numbers\" (/srv/work) - person: remember the Kiwi number 42"), "{text}");
    // the title and the folder are judged as one line, and such a hit has no saying
    let by_title = sought(&w.shared, HOST, "numbers srv", None, None).unwrap();
    assert_eq!((handles(&by_title), by_title["hits"][0]["said"].clone()), (vec![format!("local:{A}")], Value::Null));
    let none = sought(&w.shared, HOST, "pineapple", None, None).unwrap();
    assert_eq!((handles(&none).len(), none["matched"].clone(), none["looked"].clone()), (0, json!(0), json!(3)));
    assert!(none["text"].as_str().unwrap().contains(&format!("no evidence: no chat kept on {HOST} holds every word")));
}

#[test]
fn a_word_that_is_only_in_a_hidden_value_finds_nothing_and_a_hit_shows_no_secret() {
    let (w, kept) = far(&[]);
    keep(&kept, A, &[("user", "the password = plum-7731-quince")], None, 1_700_000_300);
    keep(&kept, B, &[("user", "hello there"), ("user", "the fruit is a plum\napi_key: sk-0123456789")], None, 1_700_000_200);
    let hidden = sought(&w.shared, HOST, "plum-7731-quince", None, None).unwrap();
    assert_eq!((handles(&hidden).len(), hidden["matched"].clone(), hidden["looked"].clone()), (0, json!(0), json!(2)), "the far end named it, and it is no hit here: what cannot be shown is not matched");
    let shown = sought(&w.shared, HOST, "plum", None, None).unwrap();
    assert_eq!(handles(&shown), vec![format!("local:{B}")]);
    let all = shown.get("text").and_then(Value::as_str).unwrap().to_string() + &shown["hits"].to_string();
    assert!(all.contains("<hidden>") && !all.contains("sk-0123456789"), "{all}");
}

#[test]
fn the_page_that_follows_starts_after_the_last_hit_and_a_pointer_that_names_no_record_is_refused() {
    let (w, kept) = far(&[]);
    for (name, at) in [(A, 1_700_000_300), (B, 1_700_000_200), (C, 1_700_000_100)] {
        keep(&kept, name, &[("user", "an apple a day")], None, at);
    }
    let first = sought(&w.shared, HOST, "apple", Some(2), None).unwrap();
    assert_eq!((handles(&first), first["matched"].clone(), first["next"].clone()), (vec![format!("local:{A}"), format!("local:{B}")], json!(3), json!(format!("local:{B}"))));
    let second = sought(&w.shared, HOST, "apple", Some(2), first["next"].as_str()).unwrap();
    assert_eq!((handles(&second), second["matched"].clone(), second["next"].clone()), (vec![format!("local:{C}")], json!(1), Value::Null));
    assert_eq!(sought(&w.shared, HOST, "apple", None, Some("local:s0000000000000gone")).err(), Some("record_not_found"), "the page is gone");
    for bad in ["claude:abc", "local:../x", "local:", A] {
        assert_eq!(sought(&w.shared, HOST, "apple", None, Some(bad)).err(), Some("bad_request"), "{bad}: no name of a record of that kind");
    }
    for bad in ["", "a b c d e f g h i"] {
        assert_eq!(sought(&w.shared, HOST, bad, None, None).err(), Some("bad_request"), "{bad:?}");
    }
    assert_eq!(handles(&sought(&w.shared, HOST, "apple", Some(1000), None).unwrap()).len(), 3, "a limit over the most is the most");
}

#[test]
fn a_computer_that_does_not_answer_is_said_so_and_one_that_keeps_no_chat_has_no_hit() {
    let (w, kept) = far(&[]);
    assert_eq!(sought(&w.shared, "offline-box", "apple", None, None).err(), Some("ssh_unreachable"));
    let empty = sought(&w.shared, HOST, "apple", None, None).unwrap();
    assert_eq!((handles(&empty).len(), empty["looked"].clone(), empty["next"].clone()), (0, json!(0), Value::Null));
    std::fs::set_permissions(&kept, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(sought(&w.shared, HOST, "apple", None, None).err(), Some("record_refused"));
    // the call of the socket refuses what is no search before it takes a place among the searches or asks that computer anything
    assert_eq!(find(&w.shared, "offline-box", "bad\u{7}word", None, None).err(), Some("bad_request"));
}

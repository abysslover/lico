//! The word search of another computer in the conversations Claude Code and Codex wrote there themselves (M30-P09), with the stand-in for `ssh` of
//! `ssh_record`'s tests: the far end runs here, in a home of its own, under accounts made for the test.

use super::*;
use crate::ssh_record::tests::Far;
use std::path::{Path, PathBuf};

const CLAUDE: &str = "acc-claude-one";
const CODEX: &str = "acc-codex-one";
const TALK: &str = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";
const OTHER: &str = "ffffffff-bbbb-4ccc-8ddd-eeeeeeeeeeee";
const THREAD: &str = "abcdabcd-bbbb-7ccc-8ddd-eeeeeeeeeeee";
const KEPT: &str = "s00000000000000aa";

/// A far end whose clock goes by steps (`testing::STEPPED_CLOCK`): a call of three seconds ends at the 127th line of a record.
fn stepped() -> Far {
    let far = Far::new(crate::testing::STEPPED_FIRST);
    std::fs::create_dir_all(far.dir.join("bin")).unwrap();
    crate::testing::stand_in(&far.dir.join("bin/python3"), crate::testing::STEPPED_CLOCK);
    far
}

fn accounts(far: &Far) -> PathBuf {
    far.dir.join("home/.local/state/lico/accounts")
}

fn claude_at(far: &Far, account: &str, session: &str) -> PathBuf {
    accounts(far).join(account).join("claude/projects/-srv-work").join(format!("{session}.jsonl"))
}

fn codex_at(far: &Far, account: &str, id: &str) -> PathBuf {
    accounts(far).join(account).join("codex/sessions/2026/12").join(format!("rollout-of-a-day-{id}.jsonl"))
}

fn put(path: &Path, lines: &[Value], at: i64) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
    assert!(std::process::Command::new("touch").arg("-d").arg(format!("@{at}")).arg(path).status().unwrap().success());
}

fn person(text: &str) -> Value {
    json!({"type": "user", "cwd": "/srv/work", "message": {"role": "user", "content": text}})
}

fn agent(text: &str) -> Value {
    json!({"type": "assistant", "cwd": "/srv/work", "message": {"role": "assistant", "content": [{"type": "text", "text": text}, {"type": "tool_use", "name": "Bash", "input": {"command": "echo papaya"}}]}})
}

fn codex_line(role: &str, texts: &[&str]) -> Value {
    let kind = if role == "user" { "input_text" } else { "output_text" };
    json!({"type": "response_item", "payload": {"type": "message", "role": role, "content": texts.iter().map(|t| json!({"type": kind, "text": t})).collect::<Vec<_>>()}})
}

fn both() -> Vec<(String, String)> {
    vec![(CLAUDE.to_string(), "claude".to_string()), (CODEX.to_string(), "codex".to_string())]
}

fn asked(far: &Far, words: &[&str], accounts: &[(String, String)], limit: usize, after: Option<&str>) -> Result<Search, &'static str> {
    let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
    find(&far.shared, "far", "local", &Ask { words: &words, accounts, limit, after })
}

fn keys(search: &Search) -> Vec<&str> {
    search.found.iter().map(|f| f.key.as_str()).collect()
}

fn theirs(found: &Found) -> &Theirs {
    match &found.source {
        Source::Theirs(theirs) => theirs,
        Source::Kept(kept) => panic!("the kept record {} where a conversation of a program was expected", kept.name),
    }
}

#[test]
fn a_word_said_in_a_conversation_claude_or_codex_wrote_there_is_found_and_a_line_of_a_tool_or_of_a_helper_is_not() {
    let far = Far::new("");
    let tool = json!({"type": "user", "cwd": "/srv/work", "message": {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t1", "content": "papaya from a tool"}]}});
    let helper = json!({"type": "user", "isSidechain": true, "message": {"role": "user", "content": "guava for a helper"}});
    let meta = json!({"type": "assistant", "isMeta": true, "message": {"role": "assistant", "content": "guava in a line of the program"}});
    put(&claude_at(&far, CLAUDE, TALK), &[json!({"type": "summary", "summary": "guava"}), person("plan the Mango release"), agent("The mango is ripe."), tool, helper, meta], 1_700_000_300);
    let meta = json!({"type": "session_meta", "payload": {"id": THREAD, "cwd": "/srv/crate"}});
    let output = json!({"type": "response_item", "payload": {"type": "function_call_output", "output": "papaya from a tool"}});
    let event = json!({"type": "event_msg", "payload": {"type": "agent_message", "message": "papaya in an event"}});
    put(&codex_at(&far, CODEX, OTHER), &[meta, codex_line("user", &["<environment_context>\n  <cwd>/srv/crate</cwd>", "ship the mango crate"]), codex_line("assistant", &["Shipped."]), output, event], 1_700_000_200);
    let found = asked(&far, &["mango"], &both(), 5, None).unwrap();
    assert_eq!((keys(&found), found.looked, found.matched, found.cut, found.more, found.capped), (vec![&*format!("claude:{TALK}@{CLAUDE}"), &*format!("codex:{OTHER}@{CODEX}")], 2, 2, None, false, false));
    let (claude, codex) = (&found.found[0], &found.found[1]);
    let bytes = std::fs::metadata(claude_at(&far, CLAUDE, TALK)).unwrap().len();
    assert_eq!(theirs(claude), &Theirs { program: "claude".into(), account: CLAUDE.into(), session: TALK.into(), cwd: Some("/srv/work".into()), first: "plan the Mango release".into(), bytes, changed_at: 1_700_000_300 });
    assert_eq!((claude.by_head, claude.said.iter().map(|s| (s.user, s.text.as_str())).collect::<Vec<_>>()), (true, vec![(false, "The mango is ripe."), (true, "plan the Mango release")]), "the newest first");
    let theirs = theirs(codex);
    assert_eq!((theirs.program.as_str(), theirs.account.as_str(), theirs.session.as_str(), theirs.cwd.as_deref(), theirs.first.as_str()), ("codex", CODEX, THREAD, Some("/srv/crate"), "ship the mango crate"), "the id its first line gives, and the first words of the person, not what Codex wrote for itself");
    assert_eq!(codex.said, vec![Said { user: true, text: "ship the mango crate".into(), cut_before: false, whole: true, start: String::new() }]);
    for word in ["papaya", "guava"] {
        let none = asked(&far, &[word], &both(), 5, None).unwrap();
        assert_eq!((keys(&none), none.looked, none.matched), (Vec::<&str>::new(), 2, 0), "{word}: a tool, a helper, a line of the program and an event say nothing");
    }
    assert_eq!(keys(&asked(&far, &["crate", "srv"], &both(), 5, None).unwrap()), vec![&*format!("codex:{OTHER}@{CODEX}")], "the first words and the folder together");
}

#[test]
fn only_the_accounts_named_are_read_and_nothing_is_read_through_a_link() {
    let far = Far::new("");
    put(&claude_at(&far, CLAUDE, TALK), &[person("an apple of the account named")], 1_700_000_300);
    put(&claude_at(&far, "acc-claude-two", OTHER), &[person("an apple of another account")], 1_700_000_250);
    put(&claude_at(&far, CLAUDE, "agent-a1b2c3"), &[person("an apple of a helper")], 1_700_000_240);
    let outside = far.dir.join("outside");
    put(&outside.join("projects/-srv-work").join(format!("{OTHER}.jsonl")), &[person("an apple outside")], 1_700_000_230);
    let projects = accounts(&far).join(CLAUDE).join("claude/projects");
    std::os::unix::fs::symlink(outside.join("projects/-srv-work"), projects.join("-a-link-to-a-folder")).unwrap();
    std::os::unix::fs::symlink(outside.join("projects/-srv-work").join(format!("{OTHER}.jsonl")), projects.join("-srv-work").join(format!("{OTHER}.jsonl"))).unwrap();
    std::fs::create_dir_all(accounts(&far).join("acc-linked")).unwrap();
    std::os::unix::fs::symlink(&outside, accounts(&far).join("acc-linked/claude")).unwrap();
    let named = vec![(CLAUDE.to_string(), "claude".to_string()), ("acc-linked".to_string(), "claude".to_string()), ("acc-not-there".to_string(), "codex".to_string())];
    let found = asked(&far, &["apple"], &named, 5, None).unwrap();
    assert_eq!((keys(&found), found.looked, found.matched), (vec![&*format!("claude:{TALK}@{CLAUDE}")], 1, 1), "a record with the mode the program gave it is read; a link, a helper and another account are not");
    assert_eq!(asked(&far, &["apple"], &[], 5, None), Ok(Search::default()), "with no account named nothing of a program is read");
}

#[test]
fn the_three_kinds_of_record_are_one_list_the_newest_first_and_a_page_goes_on_across_them() {
    let far = Far::new("");
    far.with_record(KEPT, format!("{}\n", json!({"v": 1, "t": "user", "text": "an apple kept by Lico"})).as_bytes(), 0o600);
    assert!(std::process::Command::new("touch").arg("-d").arg("@1700000250").arg(far.record(KEPT)).status().unwrap().success());
    put(&claude_at(&far, CLAUDE, TALK), &[person("an apple with Claude")], 1_700_000_300);
    put(&codex_at(&far, CODEX, OTHER), &[codex_line("user", &["an apple with Codex"])], 1_700_000_200);
    let order = [format!("claude:{TALK}@{CLAUDE}"), format!("local:{KEPT}"), format!("codex:{OTHER}@{CODEX}")];
    let all = asked(&far, &["apple"], &both(), 5, None).unwrap();
    assert_eq!((keys(&all), all.looked, all.matched), (order.iter().map(String::as_str).collect(), 3, 3));
    assert!(matches!(&all.found[1].source, Source::Kept(kept) if kept.name == KEPT));
    let mut after = None;
    for (page, key) in order.iter().enumerate() {
        let one = asked(&far, &["apple"], &both(), 1, after.as_deref()).unwrap();
        assert_eq!((keys(&one), one.looked, one.matched, one.last.as_deref()), (vec![key.as_str()], 3 - page, 3 - page, Some(order[2].as_str())), "page {page}");
        after = Some(key.clone());
    }
    assert_eq!(asked(&far, &["apple"], &both(), 1, Some(&format!("claude:{OTHER}@{CLAUDE}"))), Err("record_not_found"), "the record a page starts after is gone");
}

#[test]
fn a_record_too_long_for_one_call_is_read_to_its_end_over_several_and_then_the_list_goes_on() {
    let far = stepped();
    let mut lines = vec![person("the start of a long talk")];
    lines.extend((1..300).map(|n| if n == 290 { person("the word is persimmon") } else { agent(&format!("filling {n}")) }));
    put(&claude_at(&far, CLAUDE, TALK), &lines, 1_700_000_300);
    put(&claude_at(&far, CLAUDE, OTHER), &[person("a persimmon of last year")], 1_700_000_100);
    let key = format!("claude:{TALK}@{CLAUDE}");
    let byte = |count: usize| lines[..count].iter().map(|l| l.to_string().len() + 1).sum::<usize>();
    let first = asked(&far, &["persimmon"], &both(), 5, None).unwrap();
    assert_eq!((keys(&first), first.looked, first.matched, first.cut, first.last.clone(), first.more), (Vec::<&str>::new(), 0, 0, Some("time"), Some(format!("{key}+{}", byte(127))), true), "the time ended inside the record: nothing held the words so far");
    let second = asked(&far, &["persimmon"], &both(), 5, first.last.as_deref()).unwrap();
    assert_eq!((keys(&second), second.looked, second.cut, second.last.clone(), second.more), (Vec::<&str>::new(), 0, Some("time"), Some(format!("{key}+{}", byte(254))), true), "it goes on from the byte named, not from the start");
    let third = asked(&far, &["persimmon"], &both(), 5, second.last.as_deref()).unwrap();
    let other = format!("claude:{OTHER}@{CLAUDE}");
    assert_eq!((keys(&third), third.looked, third.matched, third.cut, third.last.as_deref(), third.more), (vec![key.as_str(), other.as_str()], 2, 2, None, Some(other.as_str()), false), "the word near its end is found, and then the list goes on");
    assert_eq!((third.found[0].by_head, third.found[0].said.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), theirs(&third.found[0]).first.as_str()), (false, vec!["the word is persimmon"], "the start of a long talk"));
    let early = asked(&far, &["start", "talk"], &both(), 5, None).unwrap();
    assert_eq!((keys(&early), early.looked, early.matched, early.last.as_deref(), early.more), (vec![key.as_str()], 1, 1, Some(key.as_str()), true), "a record that holds the words in the part read is named once, and the page after starts behind it");
}

#[test]
fn the_beginning_of_a_long_saying_comes_back_with_the_part_that_holds_the_word() {
    let far = Far::new("");
    let long = format!("<local-command-stdout>{}kumquat at the end", "line of output\n".repeat(80));
    put(&claude_at(&far, CLAUDE, TALK), &[person("run it"), person(&long)], 1_700_000_300);
    let found = asked(&far, &["kumquat"], &both(), 5, None).unwrap();
    let said = &found.found[0].said[0];
    assert_eq!((said.user, said.cut_before, said.whole, said.start.chars().count()), (true, true, true, START_MAX));
    assert!(said.start.starts_with("<local-command-stdout>line of output") && said.text.ends_with("kumquat at the end"), "the caller judges whether the person said it");
}

#[test]
fn the_words_and_the_names_of_the_accounts_go_on_the_standard_input_and_what_is_asked_is_checked_here() {
    let far = Far::new("printf '%s' \"$last\" > \"$HOME/../started\"");
    put(&claude_at(&far, CLAUDE, TALK), &[person("the word is pomegranate-7731")], 1_700_000_300);
    assert_eq!(keys(&asked(&far, &["pomegranate-7731"], &both(), 5, None).unwrap()), vec![&*format!("claude:{TALK}@{CLAUDE}")]);
    let started = std::fs::read_to_string(far.dir.join("started")).unwrap();
    assert!(started.contains("python3 -I -c") && started.contains("LICO_KEPT"), "the command line of the far end was kept: {} bytes", started.len());
    assert!(!started.contains("pomegranate") && !started.contains(CLAUDE) && !started.contains(CODEX), "others on that computer can read a command line");
    std::fs::remove_file(far.dir.join("started")).unwrap();
    let many: Vec<(String, String)> = (0..=ACCOUNTS_MAX).map(|n| (format!("acc-{n}"), "claude".to_string())).collect();
    for accounts in [vec![("../up".to_string(), "claude".to_string())], vec![(CLAUDE.to_string(), "agy".to_string())], vec![(CLAUDE.to_string(), "projects/..".to_string())], many] {
        assert_eq!(asked(&far, &["a"], &accounts, 5, None), Err("bad_request"), "{} accounts, the first {:?}", accounts.len(), accounts[0]);
    }
    for place in ["claude:x", "claude:../x@acc", "claude:x@../acc", "agy:x@acc", "local:Not A Name", &format!("local:{KEPT}+"), &format!("local:{KEPT}+0"), &format!("local:{KEPT}+-4"), &format!("local:{KEPT}+4x"), &format!("local:{KEPT}++4")] {
        assert!(!valid_place("local", place), "{place}");
        assert_eq!(asked(&far, &["a"], &both(), 5, Some(place)), Err("bad_request"), "{place}");
    }
    assert!(!far.dir.join("started").exists(), "nothing was asked of that computer");
    for place in [format!("local:{KEPT}"), format!("local:{KEPT}+4096"), format!("claude:{TALK}@{CLAUDE}"), format!("codex:{OTHER}@{CODEX}+1")] {
        assert!(valid_place("local", &place), "{place}");
    }
    assert!(!valid_place("claude", &format!("claude:{KEPT}")), "a kind of kept record has no name of a program");
}

#[test]
fn a_line_of_the_far_end_that_names_an_account_not_asked_for_or_a_folder_of_no_shape_is_not_believed() {
    let asked = both();
    let line = |account: &str, session: &str, cwd: &str| json!({"key": format!("claude:{TALK}@{CLAUDE}"), "prov": "claude", "account": account, "session": session, "cwd": cwd, "bytes": 10, "at": 5, "first": "f", "head": true, "said": []}).to_string();
    assert_eq!(found_of("local", &line(CLAUDE, TALK, "/srv/work"), &asked).map(|f| theirs(&f).cwd.clone()), Some(Some("/srv/work".to_string())));
    assert_eq!(found_of("local", &line(CLAUDE, TALK, "relative/place"), &asked).map(|f| theirs(&f).cwd.clone()), Some(None), "a folder that is no path of that computer is no folder");
    assert_eq!(found_of("local", &line("acc-of-nobody", TALK, "/srv/work"), &asked), None);
    assert_eq!(found_of("local", &line(CODEX, TALK, "/srv/work"), &asked), None, "the account is of another program");
    assert_eq!(found_of("local", &line(CLAUDE, "../../etc", "/srv/work"), &asked), None);
}

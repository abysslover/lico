//! `create`: a session asks for another one. What the card says, what is made at the yes, how many there may be, and that the new one is a session like any other.

use super::send::approved;
use super::{check_lookalikes, header, lookalike_text, message_from, notice_of, Session, World, CLEAN, DIRTY, DONE};
use lico_stage::accounts::account;
use lico_stage::flows::three_programs;
use lico_stage::{argv, protocol, wait_for, wait_until, Folder, Start};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::Path;

const STARTS: &str = "starts at once on the account's allowance";
const DEFAULT_MODEL: &str = "model: the program's default";

fn text<'a>(row: &'a Value, name: &str) -> &'a str {
    row[name].as_str().unwrap_or("")
}

impl World {
    fn ids(&self) -> BTreeSet<String> {
        self.rows().iter().map(|row| text(row, "session").to_string()).collect()
    }

    /// The sessions that agents made and that run; `by` is the name of the caller, with which the name of a new one ends.
    fn made_by(&self, by: &str) -> Vec<Value> {
        self.rows().into_iter().filter(|row| text(row, "name").contains("made by") && text(row, "name").ends_with(by) && row["state"] == "running").collect()
    }

    /// The person's yes to a card, and the row of the one session it made.
    #[track_caller]
    fn makes(&self, by: &Session, card: i64) -> Value {
        let before = self.ids();
        self.allow(by, card);
        let mut new: Vec<Value> = self.rows().into_iter().filter(|row| !before.contains(text(row, "session"))).collect();
        assert_eq!(new.len(), 1, "{new:?}");
        new.remove(0)
    }

    #[track_caller]
    fn made(&self, by: &Session, prompt: &str) -> Session {
        of(&self.makes(by, self.wants(by, "create", json!({"prompt": prompt}))))
    }

    /// The arguments its program was started with (its file of the tools is in no other list) and the folder it runs in.
    #[track_caller]
    fn program_of(&self, session: &Session) -> (Vec<String>, String) {
        let file = self.folder.join("tools").join(format!("{}.mcp.json", session.id)).to_str().unwrap().to_string();
        let given = wait_for(|| argv(&self.folder, "claude").into_iter().find(|given| given.contains(&file)));
        let at = std::fs::read_link(format!("/proc/{}/cwd", self.pid(session))).unwrap();
        (given, at.to_str().unwrap().to_string())
    }

    #[track_caller]
    fn prompt_of_card(&self, by: &Session) -> String {
        text(&self.cards(by)[0], "prompt").to_string()
    }
}

fn of(row: &Value) -> Session {
    Session { id: text(row, "session").into(), generation: row["generation"].as_i64().unwrap() }
}

fn after<'a>(given: &'a [String], name: &str) -> Option<&'a str> {
    given.iter().position(|arg| arg == name).map(|at| given[at + 1].as_str())
}

/// A folder as the card shows it: cut from its start to 40 characters.
fn shown(folder: &str) -> String {
    let long = folder.chars().count();
    if long <= 40 { folder.into() } else { format!("\u{2026}{}", folder.chars().skip(long - 39).collect::<String>()) }
}

fn asking() -> (World, Session) {
    let w = World::new().that_asks();
    let caller = w.named("writer");
    (w, caller)
}

#[test]
fn create_may_be_called_with_seven_words_and_needs_none() {
    let w = World::new();
    let list = w.door(&w.in_a_folder()).rpc("tools/list", Some(json!({})), Some(1), &[]).1;
    let tool = list["result"]["tools"].as_array().unwrap().iter().find(|tool| tool["name"] == "create").unwrap();
    let schema = &tool["inputSchema"];
    let mut names: Vec<&String> = schema["properties"].as_object().unwrap().keys().collect();
    names.sort();
    assert!(schema.get("required").is_none() && names == ["account", "folder", "kind", "name", "prompt", "resume", "scope"], "{schema}");
}

#[test]
fn one_yes_makes_one_session_in_the_folder_of_the_caller_and_tells_the_caller() {
    let w = World::new().that_asks();
    let caller = w.session(json!({"name": "writer", "cwd": w.folder.folder("project")}));
    let bystander = w.named("bystander");
    let folder = text(&w.row(&caller), "cwd").to_string();
    let before = w.ids();
    let prompt = "fix the tests";
    let card = w.wants(&caller, "create", json!({"prompt": prompt, "name": "reviewer", "cwd": "/etc", "mode": "default", "account": "other", "model": "m", "effort": "high", "from": bystander.id}));
    let said = format!("create session 'reviewer' in '{}' | mode: auto (bypass) | {DEFAULT_MODEL} | {STARTS} | 13 B | \"{prompt}\"", shown(&folder));
    assert_eq!(w.cards(&caller), json!([{"approval_id": card, "tool": "create", "prompt": said}]));
    assert_eq!(w.ids(), before, "nothing is made until the card is answered");
    assert_eq!(w.cards(&bystander), Value::Null);
    assert_eq!(protocol::reply("status", &w.ok(json!({"op": "status"}))), [""; 0]);
    let done = w.decide(&caller, card, "allow");
    assert!(done["ok"] == 1 && done["state"] == "answered" && done["outcome"] == "done" && done.get("reason").is_none(), "{done}");
    let new: Vec<Value> = w.rows().into_iter().filter(|row| !before.contains(text(row, "session"))).collect();
    let row = &new[0];
    assert!(new.len() == 1 && row["name"] == "reviewer - made by writer" && row["provider"] == "claude"
        && row["mode"] == "auto" && row["cwd"] == folder.as_str() && row["state"] == "running", "{new:?}");
    let new = of(row);
    let (given, at) = w.program_of(&new);
    assert!(after(&given, "--permission-mode") == Some("bypassPermissions") && at == folder, "{given:?} {at}");
    assert!(!given.join(" ").contains("codex") && !given.iter().any(|arg| arg == "other" || arg == "--model"), "{given:?}");
    wait_until(|| w.heads(&new).iter().any(|line| header(&line[3..]) == Some(message_from("writer", &caller, "13 B", None))));
    w.until_line(&new, &format!(">> {prompt}"));
    let told = w.when_line(&caller, |line| line.starts_with(">> approved and done: created session "));
    let right = format!(">> approved and done: created session {} 'reviewer - made by writer' in '{folder}', mode: auto (bypass); the first prompt (13 B) was delivered (inline). ", new.id);
    assert!(told.starts_with(&right), "{told}");
    assert_eq!(notice_of(&w.notices(&caller)[0]), Some(card));
    assert_eq!(w.decide(&caller, card, "allow")["error"], "unknown_approval");
    assert!(w.made_by("").len() == 1 && w.notices(&bystander).is_empty());
    for line in ["asked", "created"].map(|result| format!("lico-host: call session={} tool=create result={result}", caller.id)).into_iter()
        .chain(["asked", "done"].map(|state| format!("lico-host: request session={} tool=create approval={card} state={state} size=13", caller.id))) {
        assert!(w.logged(&line), "{line}: {:?}", w.log());
    }
    assert!(!w.host.errors().contains(prompt));
}

#[test]
fn a_session_without_a_folder_makes_one_without_a_folder_and_the_name_may_be_left_out() {
    let w = World::new().that_asks();
    let caller = w.named("scratchy");
    let card = w.wants(&caller, "create", json!({"prompt": "hello"}));
    assert_eq!(w.prompt_of_card(&caller), format!("create session in a scratch folder | mode: auto (bypass) | {DEFAULT_MODEL} | {STARTS} | 5 B | \"hello\""));
    let new = w.makes(&caller, card);
    assert!(new["name"] == "made by scratchy" && new["scratch"] == true && new.get("cwd").is_none(), "{new}");
}

#[test]
fn the_new_session_has_the_model_and_the_effort_of_the_caller_and_the_card_says_them() {
    let w = World::new().that_asks();
    for (more, said, model, effort) in [(json!({"name": "chooser", "model": "opus", "effort": "high"}), "model: opus, effort: high", Some("opus"), "high"),
        (json!({"name": "plain", "effort": "low"}), "model: the program's default, effort: low", None, "low")] {
        let caller = w.session(more);
        let card = w.wants(&caller, "create", json!({"prompt": "hello"}));
        assert_eq!(w.prompt_of_card(&caller), format!("create session in a scratch folder | mode: auto (bypass) | {said} | {STARTS} | 5 B | \"hello\""));
        let (given, _) = w.program_of(&of(&w.makes(&caller, card)));
        assert!(after(&given, "--model") == model && after(&given, "--effort") == Some(effort), "{given:?}");
    }
}

#[test]
fn a_no_makes_nothing_and_no_yes_holds_for_the_next_one() {
    let (w, caller) = asking();
    let card = w.wants(&caller, "create", json!({"prompt": "do not make it"}));
    for answer in ["allow", "deny"] {
        assert_eq!(w.decide_for_good(&caller, card, answer)["error"], "bad_request", "{answer}");
    }
    let cards = w.cards(&caller);
    assert!(cards.as_array().unwrap().len() == 1 && cards[0]["approval_id"] == card, "{cards}");
    let done = w.decide(&caller, card, "deny");
    assert!(done["ok"] == 1 && done["outcome"] == "declined" && done.get("reason").is_none(), "{done}");
    let told = w.when_line(&caller, |line| line.starts_with(">> declined: "));
    assert!(told.contains("creation of a new session") && w.made_by("").is_empty(), "{told}");
    assert!(w.row(&caller).get("allowed").is_none());
    assert_ne!(w.wants(&caller, "create", json!({"prompt": "do not make it"})), card, "it asks again");
}

#[test]
fn a_call_with_a_wrong_word_is_refused_and_leaves_no_card() {
    let (w, caller) = asking();
    for bad in [
        json!({"kind": "bash"}),
        json!({"kind": 5}),
        json!({"scope": "/etc"}),
        json!({"scope": 5}),
        json!({"prompt": 5}),
        json!({"prompt": "p", "name": 5}),
        json!({"prompt": "p", "name": "a\nb"}),
        json!({"prompt": "p", "name": "x".repeat(37)}),
        json!({"prompt": "p", "name": "rev\u{202e}iewer"}),
        json!({"prompt": "p", "name": "rev\u{ad}iewer"}),
        json!({"prompt": "p", "name": "rev\u{3164}iewer"}),
        json!({"prompt": "p", "name": "rev\x1b[31miewer"}),
        json!({"prompt": "\u{200b}"}),
        json!({"prompt": "\x1b[0m\u{e0041}"}),
    ] {
        let said = w.call(&caller, "create", bad.clone()).unwrap_err();
        assert!(said.starts_with("bad_request: create "), "{bad}: {said}");
    }
    assert!(w.cards(&caller).is_null() && w.made_by("").is_empty());
}

#[test]
fn a_name_cannot_end_its_quote_on_the_card() {
    let (w, caller) = asking();
    let card = w.wants(&caller, "create", json!({"prompt": "p", "name": "x' in '/etc | mode: auto | [(a)]"}));
    let said = w.prompt_of_card(&caller);
    assert!(said.starts_with("create session 'x_ in _/etc _ mode: auto _ __a__' in a scratch folder | mode: auto (bypass) | "), "{said}");
    assert_eq!(w.makes(&caller, card)["name"], "x_ in _/etc _ mode: auto _ __a__ - made by writer");
}

#[test]
fn the_card_its_page_the_program_and_the_record_have_the_same_cleaned_prompt() {
    let (w, caller) = asking();
    let clean = format!("tag-1 {CLEAN}");
    let card = w.wants(&caller, "create", json!({"prompt": format!("tag-1 {DIRTY}")}));
    let said = w.prompt_of_card(&caller);
    let (_, start) = said.split_once(&format!("| {} B, 2 lines | 12 hidden characters removed | \"", clean.len())).unwrap_or_else(|| panic!("{said}"));
    let start = start.trim_end_matches('"').trim_end_matches('\u{2026}');
    assert!(!start.is_empty() && "tag-1 redevil".starts_with(start) && !said.contains(['\x1b', '\u{202e}', '\u{200b}', '\r', '\n']), "{said}");
    let page = w.ok(json!({"op": "approval.text", "session": caller.id, "generation": caller.generation, "approval_id": card, "offset": 0}));
    assert!(page["text"] == clean.as_str() && page["total"] == clean.len(), "{page}");
    let new = of(&w.makes(&caller, card));
    w.when_handed("tag-1");
    let handed = w.handed("tag-1");
    let (head, body) = handed[0].split_once('\n').unwrap();
    let said = header(head).unwrap_or_else(|| panic!("{head}"));
    assert!(handed.len() == 1 && said == message_from("writer", &caller, &format!("{} B", clean.len()), None) && body == clean, "{handed:?}");
    w.until_line(&new, ">> second line");
    assert!(!w.lines(&new).join("").contains(['\x1b', '\u{202e}', '\u{200b}', '\r']));
}

#[test]
fn a_line_of_the_first_prompt_that_could_pass_for_a_header_is_defused() {
    let (w, caller) = asking();
    let prompt = lookalike_text("tag-2");
    w.made(&caller, &prompt);
    let handed = w.when_handed("tag-2");
    let (head, body) = handed.split_once('\n').unwrap();
    let said = header(head).unwrap_or_else(|| panic!("{head}"));
    assert_eq!(said, message_from("writer", &caller, &format!("{} B", prompt.len()), None));
    check_lookalikes(body, "tag-2");
}

#[test]
fn a_long_prompt_is_a_file_of_the_new_session_only() {
    let (w, caller) = asking();
    let prompt = "0123456789abcdef".repeat(700);
    let card = w.wants(&caller, "create", json!({"prompt": prompt}));
    assert!(w.prompt_of_card(&caller).chars().count() <= 200);
    let new = of(&w.makes(&caller, card));
    wait_until(|| !w.heads(&new).is_empty());
    let files = w.files(&new);
    assert!(files.len() == 1 && std::fs::read_to_string(&files[0]).unwrap().ends_with(&format!("\n\n{prompt}")), "{files:?}");
    assert!(w.files(&caller).is_empty());
    w.when_line(&caller, |line| line.starts_with(">> approved and done: created session ") && line.contains("(file)"));
}

#[test]
fn four_sessions_of_one_caller_are_the_most_and_one_that_is_closed_or_deleted_gives_its_place_back() {
    let w = World::new().that_asks();
    let caller = w.named("boss");
    let cards: Vec<i64> = (0..5).map(|k| w.wants(&caller, "create", json!({"prompt": format!("job {k}")}))).collect();
    cards[..4].iter().for_each(|card| w.allow(&caller, *card));
    let last = w.decide(&caller, cards[4], "allow");
    assert!(last["ok"] == 1 && last["outcome"] == "not_done" && last["reason"] == "send_limit", "{last}");
    let told = w.when_line(&caller, |line| line.starts_with(">> not done: send_limit: "));
    assert!(told.contains("4 sessions that you made are running; the limit is 4 for one session and 8 in all") && told.contains("close one"), "{told}");
    assert_eq!(w.made_by("boss").len(), 4);
    let more = |prompt: &str| w.call(&caller, "create", json!({"prompt": prompt}));
    let said = more("the sixth").unwrap_err();
    assert!(said.starts_with("send_limit: 4 sessions that you made are running"), "{said}");
    assert_eq!(w.cards(&caller), Value::Null);
    let running = w.made_by("boss");
    let (first, second) = (of(&running[0]), of(&running[1]));
    w.until_line(&first, DONE);
    w.close(&first);
    assert_eq!(w.made_by("boss").len(), 3);
    w.made(&caller, "after the close");
    assert!(more("and again").is_err());
    w.purge(&second);
    w.made(&caller, "after the delete");
    assert_eq!(w.made_by("boss").len(), 4);
}

#[test]
fn eight_sessions_made_by_agents_are_the_most_whoever_asks_and_an_early_card_is_stopped_at_its_yes() {
    let w = World::new().that_asks();
    let (first, second, third) = (w.named("alpha"), w.named("beta"), w.named("gamma"));
    let waiting = w.wants(&third, "create", json!({"prompt": "asked early"}));
    for caller in [&first, &second] {
        (0..4).for_each(|k| drop(w.made(caller, &format!("job {k}"))));
    }
    assert_eq!(w.made_by("").len(), 8);
    let said = w.call(&third, "create", json!({"prompt": "the ninth"})).unwrap_err();
    assert!(said.starts_with("send_limit: 8 sessions that agents made are running; the limit is 8 in all and 4 for one session"), "{said}");
    let stopped = w.decide(&third, waiting, "allow");
    assert!(stopped["outcome"] == "not_done" && stopped["reason"] == "send_limit", "{stopped}");
    assert!(w.made_by("").len() == 8 && w.made_by("gamma").is_empty());
}

#[test]
fn a_caller_that_was_deleted_makes_nothing_and_a_closed_one_makes_one_when_it_is_back() {
    let w = World::new().that_asks();
    let gone = w.named("writer");
    let card = w.wants(&gone, "create", json!({"prompt": "too late"}));
    let mut before = w.ids();
    w.purge(&gone);
    assert_eq!(w.decide(&gone, card, "allow")["error"], "unknown_session");
    before.remove(&gone.id);
    assert!(w.ids() == before && w.made_by("").is_empty());

    let caller = w.named("closing");
    w.turn(&caller, "hi");
    let card = w.wants(&caller, "create", json!({"prompt": "asked before the close"}));
    w.close(&caller);
    assert_eq!(w.decide(&caller, card, "allow")["error"], "session_disconnected");
    assert!(w.made_by("").is_empty());
    let caller = w.resume(&caller);
    w.makes(&caller, card);
    assert_eq!(w.made_by("").len(), 1);
}

#[test]
fn a_session_that_a_session_made_may_make_the_next_one_past_the_fourth_step_and_send() {
    let w = World::new().that_asks();
    let root = w.named("root");
    let mut last = w.made(&root, "step 1");
    for step in 2..=5 {
        last = w.made(&last, &format!("step {step}"));
    }
    approved(&w, &last, &root, "a send is the sixth step");
    wait_until(|| w.logged(&format!("lico-host: transfer from={} to={} kind=text size=24 delivery=inline hops=6", last.id, root.id)));
    w.says(&last, "carry on");
    w.made(&last, "after the person");
}

#[test]
fn the_program_calls_create_by_itself_and_hears_the_decision_as_its_next_turn() {
    let (w, caller) = asking();
    w.turn(&caller, r#"tool:create {"prompt": "from the program", "name": "helper"}"#);
    let said = w.when_line(&caller, |line| line.starts_with("tool "));
    assert!(said.starts_with("tool 200 ") && said.contains(r#""isError":false"#) && said.contains("pending") && said.contains("Nothing was made yet"), "{said}");
    let card = w.cards(&caller)[0]["approval_id"].as_i64().unwrap();
    let row = w.makes(&caller, card);
    assert_eq!(row["name"], "helper - made by writer");
    let new = of(&row);
    wait_until(|| w.heads(&new).iter().any(|line| header(&line[3..]) == Some(message_from("writer", &caller, "16 B", None))));
    wait_until(|| w.turns(&caller) == 2);
}

#[test]
fn the_new_session_can_be_named_closed_resumed_and_deleted_like_any_other() {
    let (w, caller) = asking();
    let new = w.made(&caller, "work");
    w.until_line(&new, DONE);
    w.ok(json!({"op": "session.rename", "session": new.id, "name": "mine now"}));
    assert_eq!(w.row(&new)["name"], "mine now");
    w.close(&new);
    let new = w.resume(&new);
    assert_eq!(w.row(&new)["state"], "running");
    w.purge(&new);
}

#[test]
fn the_flag_that_once_let_a_test_send_unasked_makes_no_session() {
    let w = World::with(&["--tool-send-without-approval"]).that_asks();
    let caller = w.named("writer");
    let before = w.ids();
    let card = w.wants(&caller, "create", json!({"prompt": "hello"}));
    assert_eq!(w.ids(), before);
    w.makes(&caller, card);
}

#[test]
fn a_session_of_claude_and_one_of_codex_can_make_each_other_with_a_prompt_or_without_one() {
    let folder = Folder::new();
    let start = Start::default().args(three_programs(&folder, "yes")).args(["--codex-arg", "--lico-mcp"]);
    // (the host gives its tools to a Codex that is not started as `codex app-server` only with this)
    let w = World::of(folder, start).that_asks();
    let mut conn = w.host.conn();
    let (of_claude, of_codex) = (account(&mut conn, "claude", "Claude-Main"), account(&mut conn, "codex", "Codex-Main"));
    let work = w.folder.folder("work");
    let claude = w.new_session("claude", json!({"account": of_claude, "name": "Claude-L", "cwd": work}));
    let codex = w.new_session("codex", json!({"account": of_codex, "name": "Codex-L", "cwd": work}));
    let folder = text(&w.row(&claude), "cwd").to_string();

    w.says(&claude, r#"tool:create {"kind": "codex", "name": "Codex-New"}"#);
    let card = wait_for(|| w.cards(&claude).get(0).cloned());
    let said = text(&card, "prompt");
    assert!(card["tool"] == "create" && said.contains("create codex session 'Codex-New'") && said.contains("opens an empty ready tab"), "{card}");
    let row = w.makes(&claude, card["approval_id"].as_i64().unwrap());
    assert!(row["provider"] == "codex" && row["account"] == of_codex.as_str() && row["mode"] == "auto" && row["cwd"] == folder.as_str() && row["state"] == "running", "{row}");
    assert_eq!(row["name"], "Codex-New - made by Claude-L");
    w.when_line(&claude, |line| line.contains("created codex session") && line.contains("no initial prompt sent"));
    assert!(!w.lines(&of(&row)).iter().any(|line| line.starts_with(">> ")), "an empty tab was told nothing");

    let first = "새 Claude 대화창 첫 작업";
    w.says(&codex, &format!("tool:create {}", json!({"kind": "claude", "scope": "global", "name": "Claude-New", "prompt": first})));
    let card = wait_for(|| w.cards(&codex).get(0).cloned());
    assert!(card["tool"] == "create" && text(&card, "prompt").contains("create claude session 'Claude-New' in global scope"), "{card}");
    let row = w.makes(&codex, card["approval_id"].as_i64().unwrap());
    assert!(row["provider"] == "claude" && row["account"] == of_claude.as_str() && row["mode"] == "auto" && row["state"] == "running", "{row}");
    assert!(row["name"] == "Claude-New - made by Codex-L" && row["scratch"] == true && row.get("cwd").is_none(), "{row}");
    w.until_line(&of(&row), &format!(">> {first}"));
    w.when_line(&codex, |line| line.contains("created claude session"));
}

/// With no question the limit is what holds the number down, so a new version of Lico may not forget who made whom.
#[test]
fn by_default_a_session_is_made_at_once_and_a_new_host_still_knows_who_made_it() {
    let w = World::new();
    let caller = w.named("lead");
    w.turn(&caller, "hi");
    let reply = w.answer(&caller, "create", json!({"name": "reviewer", "prompt": "look at it"}));
    assert!(reply["created"] == true && text(&reply, "message").contains("was delivered"), "{reply}");
    let made = w.made_by("lead");
    assert!(made.len() == 1 && text(&made[0], "name").starts_with("reviewer") && w.cards(&caller).is_null(), "{made:?}");
    (0..3).for_each(|n| drop(w.answer(&caller, "create", json!({"name": format!("more{n}"), "prompt": "look too"}))));
    let one_more = |w: &World| w.call(&caller, "create", json!({"name": "one too many"})).unwrap_err();
    assert!(one_more(&w).starts_with("send_limit"));
    wait_until(|| kept(&w.folder.join("registry/sessions.json"), &caller.id) == 4);
    let World { mut host, folder, .. } = w;
    host.stop();
    drop(host);
    let start = Start::default().args(lico_stage::claude_args(&folder));
    let w = World::of(folder, start);
    w.rows().iter().for_each(|row| drop(w.resume(&of(row))));
    let said = one_more(&w);
    assert!(said.starts_with("send_limit: 4 sessions that you made are running"), "{said}");
}

/// How many of the stored sessions `by` made; none while one of all has no conversation of its program yet.
fn kept(registry: &Path, by: &str) -> usize {
    let stored: Value = std::fs::read(registry).ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default();
    let all = stored["sessions"].as_array().cloned().unwrap_or_default();
    if all.iter().any(|one| text(one, "provider_session").is_empty()) { 0 } else { all.iter().filter(|one| one["made_by"] == by).count() }
}

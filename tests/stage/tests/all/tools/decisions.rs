//! The tool `decision` (M27-P02): a session asks a card, the person answers it, and the host tells the session that asked in its own words, once.
//! What is answered while nobody is there waits, also over the end of the
//! host. The rules inside the board have their own tests beside it.

use super::board::{command, ok, ran};
use super::{Session, World};
use lico_stage::flows::project;
use lico_stage::{argv, claude_args, host, received, said_by_the_person, terminals, wait_for, wait_until, wait_upto, Host, Start};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How soon the person's word is with the session.
const SOON: Duration = Duration::from_secs(8);
/// Longer than the clock by which the host tells: what has not come by then does not come.
const A_TICK: Duration = Duration::from_millis(1200);

fn options() -> String {
    json!([{"id": "A", "text": "ship it", "pro": "fast", "con": "unreviewed"}, {"id": "B", "text": "wait", "pro": "safe", "con": "slow"}]).to_string()
}

fn get(host: &Host, work: &Path, card: i64) -> Value {
    ok(host, work, &["decision", "get", &card.to_string()])
}

/// A card made by a command for a session that is not there any more, with the options yes and no.
#[track_caller]
fn put_for_nobody(w: &World, work: &Path, title: &str) {
    ok(&w.host, work, &["board", "card", "put", title, "--options", r#"["yes","no"]"#, "--asker", "gone"]);
}

impl World {
    fn project(&self) -> PathBuf {
        project(self.folder.path(), "repo")
    }

    #[track_caller]
    fn at_work(&self, work: &Path) -> Session {
        self.session(json!({"cwd": work}))
    }

    #[track_caller]
    fn asks(&self, by: &Session, mut card: Value) -> i64 {
        card["action"] = json!("ask");
        self.answer(by, "decision", card)["card"].as_i64().unwrap()
    }

    /// The person's word on a card: `decision.answer` or `decision.change`.
    #[track_caller]
    fn person(&self, op: &str, work: &Path, card: i64, option: &str, more: Value) -> Value {
        let mut request = json!({"op": op, "dir": work, "card": card, "option": option});
        more.as_object().unwrap().iter().for_each(|(name, value)| request[name] = value.clone());
        self.ok(request)
    }

    /// The words of the host about `card` in the record of a session, each with the lines that belong to it.
    fn told(&self, session: &Session, card: i64) -> Vec<String> {
        let (mut all, mut open) = (Vec::<String>::new(), false);
        for line in self.lines(session) {
            if line.starts_with(">> [from lico") && line.contains(&format!("| decision {card}]")) {
                all.push(line);
                open = true;
            } else if open && line.starts_with(">> ") {
                let last = all.last_mut().unwrap();
                last.push('\n');
                last.push_str(&line);
            } else {
                open = false;
            }
        }
        all
    }

    #[track_caller]
    fn until_told(&self, session: &Session, card: i64, part: &str) -> String {
        wait_upto(SOON, || self.told(session, card).into_iter().find(|text| text.contains(part)))
    }

    #[track_caller]
    fn until_idle(&self, session: &Session) {
        wait_until(|| self.row(session)["activity"] == "idle");
    }
}

#[test]
fn an_answer_is_with_the_session_that_asked_in_seconds_and_what_it_did_with_it_stands_on_the_board() {
    let w = World::new();
    let work = w.project();
    let s = w.at_work(&work);
    let ask = |body: &str| w.asks(&s, json!({"title": "Ship the build?", "body": body, "options": options(), "recommend": "A, it is small", "request_id": "r1"}));
    let card = ask("tests are green");
    assert_eq!(ask(""), card, "a call made again is the same card");
    let open = get(&w.host, &work, card);
    assert!(open["state"] == "open" && open["asker"] == s.id.as_str(), "{open}");
    w.call(&s, "decision", json!({"action": "answer", "card": card.to_string(), "option": "A"})).unwrap_err();
    assert_eq!(get(&w.host, &work, card)["state"], "open", "no action of the tool answers a card");

    let began = Instant::now();
    assert_eq!(w.person("decision.answer", &work, card, "A", json!({"note": "after the 3rd"}))["state"], "answered");
    let told = w.until_told(&s, card, "");
    assert!(began.elapsed() < SOON);
    for part in ["chose A (ship it)", r#"Their note: "after the 3rd""#, &format!("card {card}, seen")] {
        assert!(told.contains(part), "{part}: {told}");
    }
    let delivery = get(&w.host, &work, card)["delivery"].take();
    assert!(delivery["state"] == "told" && delivery["told"] == 1 && delivery["ack_ms"].is_null(), "{delivery}");

    assert_eq!(w.answer(&s, "decision", json!({"action": "ack", "card": card.to_string()}))["delivery"], "seen");
    let delivery = get(&w.host, &work, card)["delivery"].take();
    assert!(delivery["state"] == "seen" && delivery["ack_ms"].as_i64() >= Some(0), "{delivery}");
    std::thread::sleep(A_TICK);
    assert!(w.told(&s, card).len() == 1 && get(&w.host, &work, card)["delivery"]["told"] == 1, "it was told again");
    assert_eq!(w.answer(&s, "decision", json!({"action": "ack", "card": card.to_string(), "kind": "done"}))["delivery"], "done");
    assert_eq!(get(&w.host, &work, card)["state"], "done");
}

#[test]
fn only_the_session_that_asked_can_take_a_card_back_is_told_the_answer_and_can_say_it_was_seen() {
    let w = World::new();
    let work = w.project();
    let (first, second) = (w.at_work(&work), w.at_work(&work));
    let card = w.asks(&first, json!({"title": "Which?", "options": options(), "recommend": "B"}));
    let by_another = |action: &str| w.call(&second, "decision", json!({"action": action, "card": card.to_string()})).unwrap_err();
    by_another("withdraw");
    by_another("ack");
    assert_eq!(get(&w.host, &work, card)["state"], "open");
    w.person("decision.answer", &work, card, "B", json!({}));
    w.until_told(&first, card, "");
    w.up_to_now(&second);
    assert!(w.told(&second, card).is_empty());
    by_another("ack");
}

#[test]
fn an_answer_nobody_is_there_for_waits_also_over_the_end_of_the_host() {
    let mut w = World::new();
    let work = w.project();
    put_for_nobody(&w, &work, "Nobody home?");
    w.person("decision.answer", &work, 1, "yes", json!({}));
    wait_upto(SOON, || (get(&w.host, &work, 1)["delivery"]["state"] == "waiting").then_some(()));
    w.host.stop();
    let again = host(&w.folder, Start::default().args(claude_args(&w.folder)));
    let card = get(&again, &work, 1);
    assert!(card["state"] == "answered" && card["answer"]["option"] == "yes" && card["delivery"]["state"] == "waiting" && card["delivery"]["told"] == 0, "{card}");
    std::thread::sleep(A_TICK);
    assert_eq!(get(&again, &work, 1)["delivery"]["told"], 0, "nobody was there to be told");
}

#[test]
fn a_command_answers_only_for_a_person_at_a_terminal_who_types_the_number_of_the_card_again() {
    let w = World::new();
    let work = w.project();
    put_for_nobody(&w, &work, "Which?");
    let (end, printed, said) = ran(&w.host, &work, &["decision", "answer", "1", "yes"]);
    assert!(end == 1 && printed.is_empty() && said.contains("terminal"), "{end} {printed}{said}");
    assert_eq!(get(&w.host, &work, 1)["state"], "open");

    let types = |args: &[&str], text: &str| {
        let done = terminals::typed(command(&w.host, &work, args), text);
        (done.status.code().unwrap(), String::from_utf8(done.stdout).unwrap())
    };
    assert_eq!(types(&["decision", "answer", "1", "yes"], "2\n"), (1, String::new()));
    assert_eq!(get(&w.host, &work, 1)["state"], "open", "another number was typed");
    let (end, printed) = types(&["decision", "answer", "1", "other"], "1\n");
    assert!(end == 2 && serde_json::from_str::<Value>(&printed).unwrap()["error"] == "note_needed", "{end} {printed}");
    let (end, printed) = types(&["decision", "answer", "1", "yes", "--note", "go"], "1\n");
    assert!(end == 0 && serde_json::from_str::<Value>(&printed).unwrap()["state"] == "answered", "{end} {printed}");
    let answer = get(&w.host, &work, 1)["answer"].take();
    assert!(answer["by"] == "terminal" && answer["note"] == "go", "{answer}");
    put_for_nobody(&w, &work, "Still open?");
    let answered = ok(&w.host, &work, &["decision", "list", "--state", "answered"]);
    assert_eq!(answered["cards"].as_array().unwrap().iter().map(|card| &card["card"]).collect::<Vec<_>>(), [1]);
}

#[test]
fn the_first_words_to_a_new_session_carry_the_answers_that_wait_and_the_next_ones_do_not() {
    let w = World::new();
    let work = w.project();
    put_for_nobody(&w, &work, "First?");
    put_for_nobody(&w, &work, "Second?");
    for card in [1, 2] {
        w.person("decision.answer", &work, card, "no", json!({}));
    }
    wait_upto(SOON, || [1, 2].iter().all(|card| get(&w.host, &work, *card)["delivery"]["state"] == "waiting").then_some(()));
    let s = w.at_work(&work);
    std::thread::sleep(A_TICK);
    assert!(!w.lines(&s).iter().any(|line| line.contains("| decisions]")), "a new session is told nothing by itself");
    for text in ["hello there", "and again"] {
        w.says(&s, text);
        w.when_handed(text);
    }
    let given: Vec<String> = said_by_the_person(&w.folder);
    let [first, second] = &given[..] else { panic!("{given:?}") };
    assert_eq!(first.matches("| decisions]").count(), 1, "{first}");
    assert!(first.contains(r#"card 1, "First?": no"#) && first.contains(r#"card 2, "Second?": no"#) && first.find("| decisions]") < first.find("hello there"), "{first}");
    assert!(second.contains("and again") && !second.contains("| decisions]"), "{second}");
}

#[test]
fn a_changed_answer_is_one_line_for_a_turn_that_runs_and_wakes_nobody() {
    let w = World::new();
    let work = w.project();
    let end = PathBuf::from(format!("{}.end", received(&w.folder, "claude").display()));
    let s = w.at_work(&work);
    let three = json!([{"id": "A", "text": "ship it", "pro": "fast", "con": "unreviewed"},
        {"id": "B", "text": "wait", "pro": "safe", "con": "late"}, {"id": "C", "text": "later", "pro": "calm", "con": "slow"}]);
    let card = w.asks(&s, json!({"title": "Ship the build?", "options": three.to_string(), "recommend": "A"}));
    let now = || get(&w.host, &work, card);
    let whole_cards = || w.told(&s, card).iter().filter(|text| text.contains("Your card")).count();

    assert_eq!(w.person("decision.answer", &work, card, "A", json!({"via": "window"}))["revision"], 1);
    assert_eq!(now()["answer"]["by"], "window");
    w.until_told(&s, card, "chose A (ship it)");
    let delivery = now()["delivery"].take();
    assert!(delivery["state"] == "told" && delivery["told"] == 1 && delivery["delivered"] == true && delivery["told_option"] == "A", "{delivery}");
    w.until_idle(&s);

    // a turn that runs is told a change
    w.says(&s, "stall");
    w.until_line(&s, "stalling");
    let changed = w.person("decision.change", &work, card, "B", json!({"note": "the tests were old", "via": "window"}));
    assert!(changed["revision"] == 2 && changed["answer"]["option"] == "B", "{changed}");
    let change = w.until_told(&s, card, &format!("Decision {card} changed by the owner: was A, now B. Note: the tests were old."));
    assert!(["Your card", "Act on it", "Ship the build?"].iter().all(|part| !change.contains(part)), "the line and not the card again: {change}");
    assert!(w.told(&s, card).len() == 2 && whole_cards() == 1, "{:?}", w.told(&s, card));
    let delivery = now()["delivery"].take();
    assert!(delivery["change_due"] == false && delivery["told"] == 2 && delivery["told_option"] == "B", "{delivery}");
    let after = now();
    assert!(after["revision"] == 2 && after["earlier"].as_array().unwrap().len() == 1 && after["earlier"][0]["option"] == "A", "the first answer can still be read: {after}");

    // a change the person wants told to nobody
    let quiet = w.person("decision.change", &work, card, "C", json!({"tell": false, "via": "window"}));
    assert!(quiet["changed_untold"] == true && quiet["delivery"]["change_due"] == false, "{quiet}");
    std::thread::sleep(A_TICK);
    assert!(w.told(&s, card).len() == 2 && now()["delivery"]["told"] == 2);

    // the session takes its card back, and the new answer waits for its next turn
    std::fs::write(&end, "").unwrap();
    w.until_idle(&s);
    assert_eq!(w.answer(&s, "decision", json!({"action": "amend", "card": card.to_string(), "note": "I read the old tests"}))["state"], "open");
    let after = now();
    assert!(after["state"] == "open" && after["answer"].is_null() && after["amend_note"] == "I read the old tests" && after["earlier"].as_array().unwrap().len() == 3, "{after}");
    w.person("decision.answer", &work, card, "A", json!({"note": "now with the right tests", "via": "window"}));
    assert_eq!(now()["delivery"]["change_due"], true);
    std::thread::sleep(A_TICK);
    let told = w.told(&s, card);
    assert!(told.len() == 2 && !told.iter().any(|text| text.to_lowercase().contains("amend")), "an idle session was woken: {told:?}");

    std::fs::remove_file(&end).unwrap();
    w.says(&s, "stall");
    w.until_told(&s, card, &format!("Decision {card} changed by the owner: was B, now A. Note: now with the right tests."));
    assert!(w.told(&s, card).len() == 3 && whole_cards() == 1, "what it was told last is what the change is from");
    std::fs::write(&end, "").unwrap();
    w.until_idle(&s);
}

#[test]
fn a_question_left_in_the_text_is_sent_to_the_dashboard_once_and_every_session_knows_the_dashboard_from_the_start() {
    let w = World::new();
    let work = w.project();
    let s = w.at_work(&work);
    let args = wait_for(|| argv(&w.folder, "claude").into_iter().rfind(|args| args.iter().any(|arg| arg == "stream-json")));
    let note = &args[args.iter().position(|arg| arg == "--append-system-prompt").unwrap() + 1];
    assert!(["Dashboard", "대시보드", "mcp__lico__decision"].iter().all(|word| note.contains(word)), "{note}");

    let reminders = || w.lines(&s).iter().filter(|line| line.starts_with(">> [from lico") && line.contains("| dashboard]")).count();
    let agent_says = |text: &str| {
        w.turn(&s, &format!("say:{}", json!([text])));
        w.until_idle(&s);
    };
    let is_reminded = |times: usize| {
        wait_until(|| reminders() == times);
        w.until_idle(&s);
    };
    agent_says("고쳤습니다. 검사가 모두 통과했습니다.");
    assert_eq!(reminders(), 0, "a report asks for nothing");
    agent_says("두 가지 방법이 있습니다.\nA. 지금\nB. 나중에\n어느 쪽으로 진행할까요?");
    is_reminded(1);
    // the answer to the reminder is a question again: it never goes round in a circle
    w.turn(&s, "insist:Should I push it now?");
    is_reminded(2);
    wait_until(|| w.lines(&s).iter().filter(|line| line.ends_with("Should I push it now?") && !line.contains("insist:")).count() == 2);
    w.up_to_now(&s);
    std::thread::sleep(A_TICK);
    assert_eq!(reminders(), 2, "told once, whatever it answers");
    w.asks(&s, json!({"title": "Push it?", "options": options(), "recommend": "A, it is ready"}));
    agent_says("The card is up. Should I push it now?");
    w.up_to_now(&s);
    assert_eq!(reminders(), 2, "a session whose card is open was told of the way it has taken");

    let hello = json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "0"}});
    let (status, answer) = w.door(&s).rpc("initialize", Some(hello), Some(1), &[]);
    let words = answer["result"]["instructions"].as_str().unwrap();
    assert!(status == 200 && words.starts_with("`decision` is the Dashboard (대시보드)"), "where the person decides comes first: {words:.80}");
}

/// How soon a card is decided once the switch was turned on: the time to turn it off again, and a tick.
const DECIDED: Duration = Duration::from_secs(12);

#[test]
fn while_the_person_is_away_a_card_is_answered_as_its_asker_recommends_and_says_so_and_a_correction_reaches_a_session_that_rests() {
    let w = World::new();
    let work = w.project();
    let s = w.at_work(&work);
    let asks = |title: &str, body: &str| w.asks(&s, json!({"title": title, "body": body, "options": options(), "recommend": "B, nobody is in a hurry", "not_approved": "a push"}));
    let now = |card: i64| get(&w.host, &work, card);
    let automatic = || w.ok(json!({"op": "status"}))["automatic"].take();
    assert_eq!(automatic(), json!({"on": false, "since": null, "decided_since": 0, "left": []}), "off until the person turns it on");
    w.call(&s, "decision", json!({"action": "auto", "on": "true"})).unwrap_err();

    // one that waited already, and one with no recommendation, which nobody can follow
    let first = asks("Ship the build?", "the tests are green");
    put_for_nobody(&w, &work, "Which way?");
    let on_reply = w.ok(json!({"op": "decision.auto", "on": true}));
    assert!(on_reply["on"] == true && on_reply["since"].is_i64() && on_reply["decided_since"] == 0, "{on_reply}");
    std::thread::sleep(A_TICK);
    assert_eq!(now(first)["state"], "open", "there is time to turn it off again");
    let told = wait_upto(DECIDED, || w.told(&s, first).pop());
    for part in ["decided automatically while the person is away: B (wait), the option you recommended.", "Not approved: a push", "Keep asking a card for each choice that is theirs"] {
        assert!(told.contains(part) && !told.contains("the person chose"), "{part}: {told}");
    }
    let card = now(first);
    assert!(card["answer"]["by"] == "auto" && card["answer"]["option"] == "B", "{card}");
    assert_eq!(now(2)["state"], "open", "a card that recommends nothing waits for the person");
    let read = w.answer(&s, "decision", json!({"action": "get", "card": first.to_string()}));
    assert_eq!(read["answer"]["automatic"], true, "{read}");

    // the next one is decided at once, and its asker closes it
    let second = asks("Rename the module?", "");
    w.until_told(&s, second, "decided automatically");
    w.answer(&s, "decision", json!({"action": "ack", "card": second.to_string(), "kind": "done"}));
    wait_until(|| {
        let a = automatic();
        a["on"] == true && a["since"].is_i64() && a["decided_since"] == 2 && a["left"] == json!([{"dir": work, "cards": 2}])
    });

    // the person is back: turning off resets `decided_since` to 0, and turning back on starts a fresh run at 0 even while earlier unreviewed cards remain in `left`
    let off_reply = w.ok(json!({"op": "decision.auto", "on": false}));
    assert_eq!((off_reply["on"].clone(), off_reply["since"].clone(), off_reply["decided_since"].clone()), (json!(false), Value::Null, json!(0)));
    let again_on = w.ok(json!({"op": "decision.auto", "on": true}));
    assert!(again_on["on"] == true && again_on["since"].is_i64() && again_on["decided_since"] == 0, "{again_on}");
    let reset_status = automatic();
    assert!(reset_status["on"] == true && reset_status["since"] == again_on["since"] && reset_status["decided_since"] == 0 && reset_status["left"] == json!([{"dir": work, "cards": 2}]), "{reset_status}");
    let off_again = w.ok(json!({"op": "decision.auto", "on": false}));
    assert_eq!((off_again["on"].clone(), off_again["since"].clone(), off_again["decided_since"].clone()), (json!(false), Value::Null, json!(0)));
    let third = asks("And this one?", "");
    let page = w.ok(json!({"op": "decision.list", "dir": work, "tab": "automatic"}));
    let rows: Vec<_> = page["rows"].as_array().unwrap().iter().map(|r| (r["card"].as_i64().unwrap(), r["by"].as_str().unwrap())).collect();
    assert!(rows.len() == 2 && rows.contains(&(first, "auto")) && rows.contains(&(second, "auto")), "{page}");
    w.until_idle(&s);
    w.person("decision.change", &work, first, "B", json!({"tell": false, "via": "window"}));
    w.person("decision.change", &work, second, "A", json!({"note": "we ship today", "via": "window"}));
    let change = w.until_told(&s, second, "changed by the owner");
    assert!(change.contains("was B, now A. Note: we ship today. It was decided automatically while they were away, and is not what they want: put right what you built on it"), "{change}");
    let card = now(second);
    assert!(card["earlier"][0]["by"] == "auto" && card["answer"]["by"] == "window", "who decided what can always be read: {card}");
    wait_until(|| automatic() == json!({"on": false, "since": null, "decided_since": 0, "left": []}));
    std::thread::sleep(A_TICK);
    assert_eq!((w.told(&s, first).len(), w.told(&s, second).len()), (1, 2), "one that is kept disturbs nobody, a correction is told once");
    assert!(now(third)["state"] == "open" && w.told(&s, third).is_empty(), "with the switch off a card waits for the person");
}

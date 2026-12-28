//! `find.words` (`M25-P28e`, S4): the words of a query in the conversations of this machine, a page at a time. The list is the Chats list in the host; here it is made by hand, so that no folder of the machine
//! is read. A saying is judged by the same code as a Bot's search (`bots_read_folder_tests.rs` tries that part on a record that is read); what is tried here is what is new: the folder is part of what a title is
//! judged on, a page starts where the last one ended, the answer names what the window opens a hit by, and no tool of a program reaches it.

use super::super::{bots_ops, bots_read};
use super::*;
use crate::mcp;
use crate::test_shared::world;

const T0: u64 = 1_795_000_000;

fn chat(id: &str, cwd: Option<&str>, title: &str, at: u64) -> ChatItem {
    ChatItem {
        provider: "claude".into(),
        provider_session: id.into(),
        account: None,
        account_label: None,
        ssh_host: None,
        cwd: cwd.map(str::to_string),
        global: false,
        title: title.into(),
        updated_at: at,
        open_session: None,
        open_state: None,
        file: None,
        turns: None,
        recorded: true,
        live: None,
        subagents: 0,
        deleted: false,
    }
}

fn later() -> Instant {
    Instant::now() + Duration::from_secs(30)
}

fn ask(items: &[ChatItem], query: &str, limit: Option<usize>, after: Option<&str>) -> Reply {
    find_in(&world(&[]).shared, items, &Terms::parse(query).unwrap(), limit, after, later())
}

fn handles(reply: &serde_json::Map<String, Value>) -> Vec<&str> {
    reply["hits"].as_array().unwrap().iter().map(|hit| hit["handle"].as_str().unwrap()).collect()
}

fn five() -> Vec<ChatItem> {
    (0..5).map(|n| chat(&format!("c{n}"), Some("/work/p"), &format!("note {n} needle"), T0 - n as u64)).collect()
}

#[test]
fn a_word_of_the_folder_finds_a_conversation_and_the_hit_names_what_the_window_opens_it_by() {
    let mut mine = chat("a", Some("/work/17_lico/notes"), "chat", T0);
    mine.account = Some("acct1".into());
    mine.open_session = Some("s7".into());
    let items = [mine, chat("b", Some("/work/other"), "chat", T0 - 1)];
    let reply = ask(&items, "17_lico", None, None).unwrap();
    let hit = &reply["hits"][0];
    assert_eq!(reply["hits"].as_array().unwrap().len(), 1);
    assert_eq!(hit["handle"], json!(handle_of(&items[0])));
    assert_eq!((hit["program"].clone(), hit["at"].clone(), hit["title"].clone()), (json!("claude"), json!(T0), json!("chat")));
    assert_eq!((hit["folder"].clone(), hit["account"].clone(), hit["session"].clone(), hit["said"].clone()), (json!("/work/17_lico/notes"), json!("acct1"), json!("s7"), Value::Null));
    assert_eq!((reply["matched"].clone(), reply["looked"].clone(), reply["unreadable"].clone(), reply["next"].clone()), (json!(1), json!(2), json!(1), Value::Null));
    assert!(reply["history"].is_object(), "the state of the index is said as `bot.find` says it");
    let text = reply["text"].as_str().unwrap();
    assert!(text.starts_with("find: 17_lico\n") && text.contains("(/work/17_lico/notes)"), "{text}");
}

#[test]
fn a_page_starts_where_the_page_before_ended_and_the_last_page_has_no_next() {
    let items = five();
    let first = ask(&items, "needle", Some(2), None).unwrap();
    assert_eq!((handles(&first), first["matched"].clone(), first["next"].clone()), (vec!["claude:c0", "claude:c1"], json!(5), json!("claude:c1")));
    let second = ask(&items, "needle", Some(2), first["next"].as_str()).unwrap();
    assert_eq!((handles(&second), second["matched"].clone(), second["next"].clone()), (vec!["claude:c2", "claude:c3"], json!(3), json!("claude:c3")), "matched counts what is left of the list from the place the page starts");
    let third = ask(&items, "needle", Some(2), second["next"].as_str()).unwrap();
    assert_eq!((handles(&third), third["matched"].clone(), third["next"].clone()), (vec!["claude:c4"], json!(1), Value::Null));
}

#[test]
fn a_name_that_is_not_in_the_list_is_refused_and_the_name_of_the_last_one_gives_an_empty_page_that_says_no_evidence() {
    let items = five();
    assert_eq!(ask(&items, "needle", None, Some("claude:gone")).err(), Some("record_not_found"));
    let end = ask(&items, "needle", None, Some("claude:c4")).unwrap();
    assert_eq!((handles(&end), end["matched"].clone(), end["looked"].clone(), end["next"].clone()), (vec![], json!(0), json!(0), Value::Null));
    assert!(end["text"].as_str().unwrap().contains("no evidence"), "{}", end["text"]);
}

#[test]
fn a_page_holds_one_to_thirty_hits_and_a_query_that_is_no_search_is_refused_before_anything_is_listed() {
    let many: Vec<ChatItem> = (0..40).map(|n| chat(&format!("c{n}"), None, "needle", T0 - n as u64)).collect();
    assert_eq!(handles(&ask(&many, "needle", Some(0), None).unwrap()).len(), 1, "a limit under one is one");
    let big = ask(&many, "needle", Some(1000), None).unwrap();
    assert_eq!((handles(&big).len(), big["matched"].clone()), (lico_search::bot_find::MAX_LIMIT, json!(40)), "a limit over the most is the most");
    let shared = world(&[]).shared;
    for bad in ["", "   ", "a b c d e f g h i", "bad\u{7}word"] {
        assert_eq!(find(&shared, bad, None, None).err(), Some("bad_request"), "{bad:?}");
    }
}

#[test]
fn a_search_that_ran_out_of_time_says_so_and_a_page_that_follows_starts_after_the_last_conversation_it_looked_at() {
    let items = five();
    let reply = find_in(&world(&[]).shared, &items, &Terms::parse("needle").unwrap(), None, None, Instant::now()).unwrap();
    assert_eq!((reply["cut"].clone(), reply["looked"].clone(), reply["next"].clone()), (json!(["chats: time"]), json!(0), Value::Null), "a call that looked at nothing names no place to go on from");
    assert!(reply["text"].as_str().unwrap().contains("limits: chats: time") && !reply["text"].as_str().unwrap().contains("next page"), "{}", reply["text"]);
    let (mut text, terms) = (String::new(), Terms::parse("needle").unwrap());
    next_line(&mut text, None);
    assert_eq!(text, "", "no line when no page follows");
    let mut ended = Chats::default();
    ended.cut = Some("time");
    let said = answer(&terms, &ended, Some("claude:c3".into())).unwrap();
    assert!(said["text"].as_str().unwrap().ends_with("limits: chats: time\nnext page: --after claude:c3\n"), "the command line prints the text, so the text names the place the page that follows starts after: {}", said["text"]);
    let cut = |matched, looked, hits: usize| {
        let hit = |n: usize| bots_read::ChatHit { handle: handle_of(&items[n]), at: T0, title: String::new(), folder: None, account: None, open: None, said: None };
        let mut out = Chats::default();
        (out.cut, out.matched, out.looked, out.hits) = (Some("time"), matched, looked, (0..hits).map(hit).collect());
        out
    };
    assert_eq!(next_after(&cut(0, 3, 0), &items, 1), Some("claude:c3".into()), "the page began at the second conversation and looked at three: the next begins after the fourth");
    assert_eq!(next_after(&cut(0, 4, 0), &items, 1), None, "it reached the end of the list");
    assert_eq!(next_after(&cut(3, 4, 2), &items, 0), Some("claude:c1".into()), "more held every word than were kept: the next begins after the last one shown");
}

#[test]
fn no_action_of_the_tool_bot_runs_it_so_a_program_in_a_bots_place_cannot_ask_it() {
    let w = world(&["s1"]);
    for action in ["words", "find.words", "find_words", "search"] {
        let arguments = json!({"action": action, "query": "needle"});
        let refused = bots_ops::tool(&w.shared, "s1", arguments.as_object().unwrap()).err().unwrap_or_default();
        assert!(refused.starts_with("bad_request"), "{action}: {refused}");
    }
    let tool = mcp::TOOLS.iter().find(|t| t.name == mcp::BOT_TOOL).unwrap();
    let actions = tool.args.iter().find(|(name, _)| *name == "action").unwrap().1;
    assert_eq!(actions.split('|').collect::<Vec<_>>(), ["status", "pin", "unpin", "find", "chat", "memory", "remember"], "the actions the tool offers: a new one is a decision of its own, and this search is not among them");
}

/// A reply that says which work it is, so that a test sees whose answer it got.
fn marked(mark: &str) -> Reply {
    Ok(obj(json!({"mark": mark})))
}

/// A place that takes a while to be given back, as on a computer with much to do.
struct SlowPlace(Arc<std::sync::atomic::AtomicBool>);

impl Drop for SlowPlace {
    fn drop(&mut self) {
        std::thread::sleep(Duration::from_millis(100));
        self.0.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

#[test]
fn work_that_is_back_in_time_is_answered_as_it_is_and_its_place_is_free_before_the_reply_is_there() {
    let free = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let reply = within(Duration::from_secs(20), SlowPlace(free.clone()), || marked("work"), || marked("late")).unwrap();
    assert!(free.load(std::sync::atomic::Ordering::SeqCst), "a search that follows at once finds the place among the readers free");
    assert_eq!(reply["mark"], json!("work"), "a thread that is back in time gives its own reply");
}

#[test]
fn work_that_is_not_back_is_left_to_end_alone_while_the_call_answers_late_and_the_place_stays_taken_until_it_ends() {
    let (place, release) = (Arc::new(()), Arc::new(std::sync::atomic::AtomicBool::new(false)));
    let held = release.clone();
    let began = Instant::now();
    let reply = within(
        Duration::from_millis(100),
        place.clone(),
        move || {
            while !held.load(std::sync::atomic::Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            marked("work")
        },
        || marked("late"),
    )
    .unwrap();
    assert_eq!(reply["mark"], json!("late"), "the call answers for itself when the thread is not back");
    assert!(began.elapsed() < Duration::from_secs(5), "and it does not wait for the thread: {:?}", began.elapsed());
    assert_eq!(Arc::strong_count(&place), 2, "the thread still holds its place while it reads");
    release.store(true, std::sync::atomic::Ordering::SeqCst);
    let ended = Instant::now() + Duration::from_secs(5);
    while Arc::strong_count(&place) > 1 && Instant::now() < ended {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(Arc::strong_count(&place), 1, "it gives the place back when it ends");
}

#[test]
fn a_late_answer_says_time_has_found_nothing_looked_at_nothing_and_names_no_page_and_does_not_say_the_list_was_read() {
    let reply = too_late(&Terms::parse("Needle  17_lico").unwrap()).unwrap();
    assert_eq!(reply["words"], json!(["needle", "17_lico"]));
    assert_eq!((reply["cut"].clone(), reply["hits"].clone(), reply["matched"].clone(), reply["looked"].clone(), reply["unreadable"].clone()), (json!(["chats: time"]), json!([]), json!(0), json!(0), json!(0)));
    assert_eq!((reply["next"].clone(), reply["history"].clone()), (Value::Null, Value::Null), "no page to go on from and nothing is known of the index");
    let text = reply["text"].as_str().unwrap();
    assert!(text.starts_with("find: needle 17_lico\n") && text.contains("limits: chats: time"), "{text}");
    assert!(text.contains("no evidence yet") && !text.contains("holds every word"), "a search that did not end does not say that no conversation holds the words: {text}");
}

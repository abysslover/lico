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
    find_in(&world(&[]).shared, items, &Terms::parse(query).unwrap(), limit, after, later(), Wanted::ALL)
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
        assert_eq!(find(&shared, bad, None, None, Sorts::ALL).err(), Some("bad_request"), "{bad:?}");
    }
}

#[test]
fn a_search_that_ran_out_of_time_says_so_and_a_page_that_follows_starts_after_the_last_conversation_it_looked_at() {
    let items = five();
    let reply = find_in(&world(&[]).shared, &items, &Terms::parse("needle").unwrap(), None, None, Instant::now(), Wanted::ALL).unwrap();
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
        let hit = |n: usize| bots_read::ChatHit { handle: handle_of(&items[n]), at: T0, title: String::new(), folder: None, account: None, open: None, said: None, sort: Sort::Main, gone: false, parent: None, parent_gone: false, context: None };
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

#[test]
fn a_search_names_the_sorts_it_wants_and_anything_else_is_no_request() {
    let of = |named: Value| sorts_of(Some(&named)).map(|s| (s.main, s.between, s.sub));
    assert_eq!(sorts_of(None), Some(Sorts::ALL));
    assert_eq!((of(json!(["main"])), of(json!(["sub", "between"]))), (Some((true, false, false)), Some((false, true, true))));
    for wrong in [json!([]), json!(["main", "main"]), json!(["other"]), json!("main"), json!([1]), Value::Null] {
        assert_eq!(of(wrong.clone()), None, "{wrong}");
    }
}

#[test]
fn the_sub_agents_come_after_all_others_and_only_the_sorts_that_are_wanted_are_looked_at() {
    let listed = vec![chat("a", None, "needle", T0 + 9), chat("b", None, "needle", T0)];
    let other = |id: &str, at: u64, sub: bool| (ChatItem { recorded: false, ..chat(id, None, "needle", at) }, About { sub, gone: !sub, parent: if sub { "claude:a".into() } else { String::new() }, ..About::default() });
    let others = vec![other("a/agent-1", T0 + 20, true), other("g", T0 + 5, false), other("a/agent-2", T0 + 30, true)];
    let order = |sorts: Sorts| in_order(listed.clone(), others.clone(), sorts).items.iter().map(|item| item.provider_session.clone()).collect::<Vec<_>>();
    assert_eq!(order(Sorts::ALL), ["a", "g", "b", "a/agent-2", "a/agent-1"]);
    let started = |cwd: &str| in_order(vec![ChatItem { cwd: Some(cwd.into()), ..chat("a", None, "needle", T0) }], others.clone(), Sorts::ALL).items.pop().unwrap().cwd;
    assert_eq!(started("/work/parent").as_deref(), Some("/work/parent"), "a sub-agent is opened where the conversation that started it was held");
    let none = Sorts { main: false, between: false, sub: false };
    assert_eq!((order(Sorts { sub: true, ..none }), order(Sorts { main: true, ..none }), order(Sorts { between: true, ..none })), (vec!["a/agent-2".into(), "a/agent-1".into()], vec!["a".into(), "g".into(), "b".into()], vec!["a".into(), "g".into(), "b".into()]));
    // no list has a record of these here, and no store is asked: the titles are judged, those of sub-agents for a search of sub-agents
    let hits = |sorts: Sorts, limit, after| {
        let found = in_order(listed.clone(), others.clone(), sorts);
        let wanted = Wanted { sorts, others: Some(&found.abouts), begun: Some(&HashSet::from(["claude:b".to_string()])), orphans: Some(&found.orphans) };
        let reply = find_in(&world(&[]).shared, &found.items, &Terms::parse("needle").unwrap(), Some(limit), after, later(), wanted).unwrap();
        reply["hits"].as_array().unwrap().iter().map(|hit| (hit["handle"].as_str().unwrap().to_string(), hit["sort"].as_str().unwrap().to_string(), hit["gone"] == json!(true), hit["parent"].as_str().map(str::to_string))).collect::<Vec<_>>()
    };
    let of = |id: &str, sort: &str, gone: bool, parent: Option<&str>| (format!("claude:{id}"), sort.to_string(), gone, parent.map(str::to_string));
    let (agent_2, agent_1) = (of("a/agent-2", "sub", false, Some("claude:a")), of("a/agent-1", "sub", false, Some("claude:a")));
    assert_eq!(hits(Sorts::ALL, 9, None), [of("a", "main", false, None), of("g", "main", true, None), of("b", "between", false, None), agent_2.clone(), agent_1.clone()]);
    assert_eq!(hits(Sorts::ALL, 9, Some("claude:a/agent-2")), [agent_1.clone()], "a page goes on after a sub-agent too");
    assert_eq!(hits(Sorts { sub: true, ..none }, 9, None), [agent_2, agent_1]);
    assert_eq!(hits(Sorts { between: true, ..none }, 9, None), [of("b", "between", false, None)], "a title is of the sort of the one that began the conversation");
    assert_eq!(hits(Sorts { main: true, ..none }, 9, None), [of("a", "main", false, None), of("g", "main", true, None)]);
}

#[test]
fn a_sub_agent_names_the_conversation_at_its_root_and_says_when_that_one_is_gone() {
    let other = |id: &str, parent: &str, gone: bool| {
        let parent = if parent.is_empty() { String::new() } else { format!("claude:{parent}") };
        (ChatItem { recorded: false, ..chat(id, None, "needle", T0) }, About { sub: id.starts_with("agent"), parent, gone, ..About::default() })
    };
    let listed = vec![ChatItem { cwd: Some("/work/a".into()), ..chat("a", None, "needle", T0) }];
    let others = vec![
        other("agent-1", "a", false),
        other("agent-2", "agent-1", false), // started by the first
        other("agent-3", "agent-2", true),
        other("agent-4", "", false),
        other("agent-5", "agent-4", false),
        other("agent-6", "agent-7", false), // a ring
        other("agent-7", "agent-6", false),
        other("agent-8", "g", false),
        other("agent-9", "nobody", false),
        other("g", "", true),
    ];
    let found = in_order(listed.clone(), others, Sorts::ALL);
    let of = |id: &str| (found.abouts[&format!("claude:{id}")].parent.clone(), found.orphans.contains(&format!("claude:{id}")));
    for id in ["agent-1", "agent-2", "agent-3"] {
        assert_eq!(of(id), ("claude:a".to_string(), false), "{id}");
        assert_eq!(found.items.iter().find(|item| item.provider_session == id).unwrap().cwd.as_deref(), Some("/work/a"), "{id}");
    }
    for id in ["agent-4", "agent-5", "agent-6", "agent-7"] {
        assert_eq!(of(id), (String::new(), false), "{id}: nobody knows whose it is");
    }
    assert_eq!((of("agent-8"), of("agent-9")), (("claude:g".to_string(), true), ("claude:nobody".to_string(), true)));
    let wanted = Wanted { sorts: Sorts::ALL, others: Some(&found.abouts), begun: None, orphans: Some(&found.orphans) };
    let reply = find_in(&world(&[]).shared, &found.items, &Terms::parse("needle").unwrap(), Some(20), None, later(), wanted).unwrap();
    let hit = |id: &str| reply["hits"].as_array().unwrap().iter().find(|hit| hit["handle"] == json!(format!("claude:{id}"))).cloned().unwrap();
    assert_eq!((hit("agent-2")["parent"].clone(), hit("agent-2")["parent_gone"].clone()), (json!("claude:a"), json!(false)));
    assert_eq!((hit("agent-8")["parent"].clone(), hit("agent-8")["parent_gone"].clone()), (json!("claude:g"), json!(true)));
}

#[test]
fn a_conversation_that_the_list_still_names_and_whose_record_is_gone_is_there_once() {
    let listed = vec![ChatItem { cwd: Some("/work/a".into()), ..chat("a", None, "The needle", T0) }];
    let gone = (ChatItem { recorded: false, ..chat("a", None, "older", T0) }, About { gone: true, ..About::default() });
    let found = in_order(listed, vec![gone], Sorts::ALL);
    assert_eq!(found.items.len(), 1);
    assert_eq!((found.items[0].recorded, found.items[0].title.as_str(), found.items[0].cwd.as_deref()), (false, "The needle", Some("/work/a")), "what the list says of it stays");
    let wanted = Wanted { sorts: Sorts::ALL, others: Some(&found.abouts), begun: None, orphans: None };
    let reply = find_in(&world(&[]).shared, &found.items, &Terms::parse("needle").unwrap(), None, None, later(), wanted).unwrap();
    assert_eq!((reply["matched"].clone(), reply["hits"][0]["gone"].clone()), (json!(1), json!(true)));
}

#[test]
fn a_sub_agent_that_the_list_names_as_a_conversation_is_looked_at_as_a_sub_agent() {
    let listed = vec![chat("agent-1", None, "needle", T0 + 9), ChatItem { cwd: Some("/work/a".into()), ..chat("a", None, "needle", T0) }];
    let others = vec![(ChatItem { recorded: false, ..chat("agent-1", None, "older", T0) }, About { sub: true, parent: "claude:a".into(), ..About::default() })];
    let order = |sorts: Sorts| in_order(listed.clone(), others.clone(), sorts).items.iter().map(|item| (item.provider_session.clone(), item.recorded)).collect::<Vec<_>>();
    let (a, agent) = (("a".to_string(), true), ("agent-1".to_string(), true));
    let none = Sorts { main: false, between: false, sub: false };
    assert_eq!((order(Sorts::ALL), order(Sorts { main: true, ..none }), order(Sorts { sub: true, ..none })), (vec![a.clone(), agent.clone()], vec![a], vec![agent]));
    let found = in_order(listed, others, Sorts::ALL);
    let wanted = Wanted { sorts: Sorts::ALL, others: Some(&found.abouts), begun: None, orphans: Some(&found.orphans) };
    let reply = find_in(&world(&[]).shared, &found.items, &Terms::parse("needle").unwrap(), None, None, later(), wanted).unwrap();
    let hit = &reply["hits"][1];
    assert_eq!((&hit["sort"], &hit["parent"], &hit["gone"], &hit["folder"]), (&json!("sub"), &json!("claude:a"), &json!(false), &json!("/work/a")));
}

#[test]
fn a_conversation_without_a_record_names_the_session_that_holds_it() {
    let (one, two) = ("s00000000000000b1", "s00000000000000b2");
    let w = world(&[one, two]);
    w.with(one, |s| (s.provider, s.codex_thread, s.state) = ("agy", Some("x".into()), State::Disconnected));
    w.with(two, |s| (s.provider, s.codex_thread, s.state, s.purged) = ("agy", Some("y".into()), State::Disconnected, true));
    let item = |id: &str, recorded: bool| ChatItem { provider: "agy".into(), account: Some("removed".into()), recorded, ..chat(id, None, "needle", T0) };
    let mut items = vec![item("x", false), item("y", false), item("x", true)];
    held_by_sessions(&w.shared, &mut items);
    assert_eq!(items.iter().map(|item| (item.open_session.as_deref(), item.open_state)).collect::<Vec<_>>(), [(Some(one), Some("disconnected")), (None, None), (None, None)]);
    // a session that went on in another program names the open one, not the closed one that ended, whichever comes first
    for order in [[one, two], [two, one]] {
        let w = world(&order);
        w.with(one, |s| {
            (s.provider, s.codex_thread, s.state, s.tab_closed) = ("claude", Some("c1".into()), State::Disconnected, true);
            s.earlier = vec![crate::kept::Earlier { provider: "claude".into(), account: None, conversation: "c0".into() }];
        });
        w.with(two, |s| {
            (s.provider, s.codex_thread, s.state, s.tab_closed) = ("agy", Some("a0".into()), State::Running, false);
            s.earlier = ["c0", "c1"].map(|c| crate::kept::Earlier { provider: "claude".into(), account: None, conversation: c.into() }).to_vec();
        });
        let mut items = vec![ChatItem { recorded: false, ..chat("c0", None, "needle", T0) }, ChatItem { recorded: false, ..chat("c1", None, "needle", T0) }];
        held_by_sessions(&w.shared, &mut items);
        assert_eq!(items.iter().map(|item| (item.open_session.as_deref(), item.open_state)).collect::<Vec<_>>(), [(Some(two), Some("running")), (Some(two), Some("running"))]);
    }
}

/// M33-P59: which context of its session a hit is, and which agent answered in it.
#[test]
fn a_hit_says_the_number_of_the_context_and_the_agent_that_answered_in_it_and_nothing_where_it_is_not_known() {
    let w = world(&["s1"]);
    w.with("s1", |s| {
        (s.provider, s.state) = ("claude", State::Running);
        s.holds("a");
        s.answered_by("claude-one");
        s.begins_context(crate::contexts::Begins::HandedOver);
        s.holds("b");
        s.answered_by("claude-two");
    });
    let items = [chat("b", None, "needle", T0), chat("a", None, "needle", T0 - 1), chat("other", None, "needle", T0 - 2)];
    let reply = find_in(&w.shared, &items, &Terms::parse("needle").unwrap(), None, None, later(), Wanted::ALL).unwrap();
    let said: Vec<Value> = reply["hits"].as_array().unwrap().iter().map(|hit| hit["context"].clone()).collect();
    assert_eq!(said, [json!({"number": 1, "program": "claude", "models": ["claude-two"]}), json!({"number": 0, "program": "claude", "models": ["claude-one"]}), Value::Null]);
    let text = reply["text"].as_str().unwrap();
    assert!(text.contains("[context #1, Claude, claude-two] \"needle\"") && text.contains("[context #0, Claude, claude-one] \"needle\"") && text.matches("[context").count() == 2, "{text}");
}

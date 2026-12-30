//! `M33-P52`: the sorts of the word search (all, main, between agents, sub-agents): what is asked, where the keys are, what a hit says of itself and what opens it, and how all of it is drawn.

use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use lico_os::unix::net::UnixListener;

use lico_host::handoff::Scratch;
use serde_json::{json, Value};
use winit::keyboard::{Key, NamedKey};

use super::super::panel::sendto::tests::fake_host;
use super::super::scroll_oracle::app;
use super::tests::*;
use super::*;

/// A test host like `fake_host`, but stoppable once synchronous GUI calls have finished so tests that supply spare replies to catch spurious extra requests do not wait out a 3 s accept timeout.
pub(super) struct StopHost {
    stop: Arc<AtomicBool>,
    handle: std::thread::JoinHandle<Vec<Value>>,
}

impl StopHost {
    pub(super) fn finish(self) -> Vec<Value> {
        self.stop.store(true, Ordering::Release);
        self.handle.join().unwrap()
    }
}

pub(super) fn stoppable_host(dir: &Scratch, replies: Vec<Value>) -> (String, StopHost) {
    let path = dir.0.join("h.sock");
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = stop.clone();
    let handle = std::thread::spawn(move || {
        let mut asked = Vec::new();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(3);
        for reply in replies {
            let stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(_) if stop_flag.load(Ordering::Acquire) => return asked,
                    Err(_) if std::time::Instant::now() < end => std::thread::sleep(std::time::Duration::from_millis(1)),
                    Err(_) => return asked,
                }
            };
            stream.set_nonblocking(false).unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            asked.push(serde_json::from_str(&line).unwrap());
            (&stream).write_all(format!("{reply}\n").as_bytes()).unwrap();
        }
        asked
    });
    (path.to_string_lossy().into_owned(), StopHost { stop, handle })
}

// the sorts (M33-P52)

/// The text of the first line, which says what is chosen without a colour.
fn sorts_line(a: &App) -> String {
    body(a).remove(0)
}

#[test]
fn the_sort_that_is_chosen_is_asked_for_from_the_first_page_and_on_every_page_after_it() {
    let dir = Scratch::new("words-sorts");
    let first = page(vec![hit_json("claude:a", "One", None, None)], 2, Some("claude:a"));
    let (socket, host) = fake_host(&dir, vec![first.clone(), first.clone(), first.clone(), first.clone(), first]);
    let mut a = open_window(&socket);
    a.words_ask("alpha");
    a.words_press(&Key::Named(NamedKey::PageDown), false);
    a.words_sort(Some(Sort::Sub), false);
    assert_eq!((words(&a).trail.len(), sorts_line(&a).as_str()), (1, "  All  Main  Between agents  [ Sub-agents ]"));
    a.words_sort(Some(Sort::Sub), false); // chosen already: nothing is asked
    a.words_press(&Key::Named(NamedKey::PageDown), false);
    a.words_ask("beta");
    let asked = host.join().unwrap();
    assert_eq!(asked[2..], [
        json!({"op": "find.words", "query": "alpha", "limit": 6, "sorts": ["sub"]}),
        json!({"op": "find.words", "query": "alpha", "limit": 6, "sorts": ["sub"], "after": "claude:a"}),
        json!({"op": "find.words", "query": "beta", "limit": 6, "sorts": ["sub"]}),
    ]);
}

/// The window that asked for `alpha` and has no answer yet: the answer is given to request 42 by the test.
fn asking(socket: &str) -> App {
    let mut a = open_window(socket);
    let w = a.words_mut().unwrap();
    (w.asked, w.trail, w.pending) = ("alpha".into(), vec![None], 42);
    a
}

#[test]
fn sorts_chosen_while_the_host_is_asked_are_one_question_for_the_last_of_them_when_the_answer_came() {
    let answers = [page(vec![hit_json("claude:a", "One", None, None)], 1, None), json!({"ok": 0, "error": "busy"})];
    for (first, keys) in answers.into_iter().flat_map(|first| [(first.clone(), true), (first, false)]) {
        let dir = Scratch::new("words-sorts-quick");
        let of_last = page(vec![of_sort("claude:z", "sub", false, Some("claude:a"))], 1, None);
        let (socket, host) = stoppable_host(&dir, vec![of_last.clone(), of_last]);
        let mut a = asking(&socket);
        a.words_mut().unwrap().on_sorts = keys;
        for sort in [Sort::Main, Sort::Between, Sort::Sub] {
            if keys {
                assert!(a.words_press(&Key::Named(NamedKey::ArrowRight), false));
            } else {
                a.words_sort(Some(sort), false);
            }
            assert_eq!((words(&a).sort, words(&a).pending, words(&a).on_sorts), (Some(sort), 42, keys), "nothing more is asked while the host is asked");
        }
        assert!(body(&a).iter().any(|l| l == "Looking..."));
        a.on_words_async(42, first);
        let w = words(&a);
        assert_eq!((w.hits.iter().map(|h| h.handle.as_str()).collect::<Vec<_>>(), w.failure.as_deref(), w.pending), (vec!["claude:z"], None, 0), "the hits are those of the sort the person stopped at");
        assert_eq!((w.on_sorts, w.focus), (keys, None), "the keys stay where they were");
        assert_eq!(host.finish(), [json!({"op": "find.words", "query": "alpha", "limit": 6, "sorts": ["sub"]})]);
    }
}

#[test]
fn a_sort_chosen_while_the_host_is_asked_is_asked_for_behind_a_closed_screen_too_and_new_words_take_it_with_them() {
    let dir = Scratch::new("words-sorts-closed");
    let (socket, host) = fake_host(&dir, vec![page(vec![of_sort("claude:z", "sub", false, None)], 1, None)]);
    let mut a = asking(&socket);
    a.words_sort(Some(Sort::Sub), false);
    a.words_toggle();
    a.on_words_async(42, page(vec![], 0, None));
    a.words_toggle();
    assert_eq!(words(&a).hits[0].handle, "claude:z");
    assert_eq!(host.join().unwrap().len(), 1);

    let dir = Scratch::new("words-sorts-new-words");
    let found = page(vec![hit_json("claude:b", "Two", None, None)], 1, None);
    let (socket, host) = stoppable_host(&dir, vec![found.clone(), found]);
    let mut a = asking(&socket);
    a.words_sort(Some(Sort::Main), false);
    a.words_ask("beta");
    a.on_words_async(42, page(vec![], 0, None)); // of the words before: too late
    assert_eq!((words(&a).asked.as_str(), words(&a).hits.len()), ("beta", 1));
    assert_eq!(host.finish(), [json!({"op": "find.words", "query": "beta", "limit": 6, "sorts": ["main"]})]);
}

#[test]
fn the_line_of_the_sorts_is_said_in_korean_whichever_is_chosen() {
    let _ko = lico_gui_primitives::lang::scoped(lico_gui_primitives::lang::Lang::Korean);
    for (at, (sort, _)) in CHOICES.iter().enumerate() {
        for on_sorts in [false, true] {
            let line = Words { sort: *sort, on_sorts, ..Default::default() }.rows(NOW).remove(0).0;
            let said = lico_gui_primitives::lang::say(&line);
            assert!(!said.contains(|c: char| c.is_ascii_alphabetic()), "{line} => {said}");
            let chosen = ["전체", "사람과의 대화", "에이전트끼리", "하위 에이전트"][at];
            assert!(said.contains(&format!("[ {chosen} ]")) && said.starts_with(if on_sorts { "> " } else { "  " }), "{line} => {said}");
        }
    }
}

#[test]
fn a_sort_chosen_before_there_are_words_asks_nothing_and_holds_for_the_first_search() {
    let dir = Scratch::new("words-sort-first");
    let (socket, host) = fake_host(&dir, vec![page(vec![], 0, None)]);
    let mut a = open_window(&socket);
    a.ed.set("al".into());
    a.words_sort(Some(Sort::Between), false);
    assert_eq!((words(&a).pending, a.ed.text()), (0, "al"), "what is being typed stays");
    a.words_ask("alpha");
    assert_eq!(host.join().unwrap(), [json!({"op": "find.words", "query": "alpha", "limit": 6, "sorts": ["between"]})]);
}

#[test]
fn left_and_right_choose_the_sort_from_a_hit_and_go_on_from_the_line_of_the_sorts_and_stop_at_its_ends() {
    let dir = Scratch::new("words-sort-keys");
    let found = page(vec![hit_json("claude:a", "One", None, None)], 1, None);
    let (socket, host) = fake_host(&dir, vec![found.clone(), found.clone(), found.clone(), found.clone(), found]);
    let mut a = open_window(&socket);
    a.words_ask("alpha");
    a.words_press(&Key::Named(NamedKey::ArrowDown), false);
    assert!(a.words_press(&Key::Named(NamedKey::ArrowLeft), false), "at the first there is no other: the key is taken and nothing is asked");
    assert_eq!((words(&a).focus, words(&a).sort), (Some(0), None));
    for (press, repeat, sort) in [(NamedKey::ArrowRight, false, Some(Sort::Main)), (NamedKey::ArrowRight, true, Some(Sort::Main)), (NamedKey::ArrowRight, false, Some(Sort::Between)), (NamedKey::ArrowRight, false, Some(Sort::Sub)), (NamedKey::ArrowRight, false, Some(Sort::Sub)), (NamedKey::ArrowLeft, false, Some(Sort::Between))] {
        assert!(a.words_press(&Key::Named(press), repeat));
        assert_eq!((words(&a).sort, words(&a).focus, words(&a).on_sorts), (sort, None, true));
    }
    assert_eq!(sorts_line(&a), "> All  Main  [ Between agents ]  Sub-agents");
    let sorts: Vec<Value> = host.join().unwrap().iter().map(|r| r["sorts"].clone()).collect();
    assert_eq!(sorts, [Value::Null, json!(["main"]), json!(["between"]), json!(["sub"]), json!(["between"])]);
    // from the line of the sorts Down goes to the first hit, and Up and a letter to the input line
    a.words_press(&Key::Named(NamedKey::ArrowDown), false);
    assert_eq!((words(&a).focus, words(&a).on_sorts), (Some(0), false));
    a.words_mut().unwrap().on_sorts = true;
    a.words_mut().unwrap().focus = None;
    assert!(a.words_press(&Key::Named(NamedKey::ArrowUp), false));
    assert!(!words(&a).on_sorts);
    a.words_mut().unwrap().on_sorts = true;
    assert!(!a.words_press(&Key::Character("x".into()), false) && !words(&a).on_sorts, "the letter goes into the words");
}

#[test]
fn on_the_input_line_left_and_right_move_in_the_words_and_never_change_the_sort() {
    let mut a = app(1.0, false);
    shown_hits(&mut a, 2);
    for key in [NamedKey::ArrowLeft, NamedKey::ArrowRight] {
        assert!(!a.words_press(&Key::Named(key), false), "{key:?} is for the input line");
    }
    assert_eq!((words(&a).sort, words(&a).on_sorts), (None, false));
}

#[test]
fn when_a_sort_has_nothing_down_reaches_the_line_of_the_sorts_so_that_the_keys_can_choose_another() {
    let dir = Scratch::new("words-sort-none");
    let (socket, host) = fake_host(&dir, vec![page(vec![], 0, None), page(vec![], 0, None)]);
    let mut a = open_window(&socket);
    a.words_ask("alpha");
    assert!(a.words_press(&Key::Named(NamedKey::ArrowDown), false) && words(&a).on_sorts);
    assert!(!a.words_press(&Key::Named(NamedKey::Enter), false), "Enter is the input line's there: it searches");
    a.words_press(&Key::Named(NamedKey::ArrowRight), false);
    assert_eq!(host.join().unwrap()[1]["sorts"], json!(["main"]));
}

#[test]
fn another_computer_shows_no_line_of_sorts_and_is_sent_none() {
    let dir = Scratch::new("words-sort-there");
    let (socket, host) = fake_host(&dir, vec![page(vec![kept_hit()], 1, None)]);
    let mut a = open_window(&socket);
    a.words_sort(Some(Sort::Sub), false);
    a.words_toggle();
    a.ui.sidebar.ssh_host = Some("gpu-box".into());
    a.words_toggle();
    a.words_ask("kiwi");
    assert!(words(&a).rows(NOW).iter().all(|r| r.1 != Row::Sorts) && words(&a).looks(NOW).iter().all(|l| !matches!(l, Look::Tabs(_))));
    a.words_press(&Key::Named(NamedKey::ArrowDown), false);
    assert!(!a.words_press(&Key::Named(NamedKey::ArrowRight), false), "there is no other sort there");
    assert_eq!(host.join().unwrap(), [json!({"op": "find.words", "query": "kiwi", "limit": 6, "ssh_host": "gpu-box"})]);
}

#[test]
fn a_hit_says_in_words_what_it_is_and_an_older_host_names_main_ones_only() {
    let hits: Vec<Hit> = [hit_json("claude:a", "A title", None, None), of_sort("claude:b", "main", false, None), of_sort("codex:c", "between", false, None), of_sort("claude:d", "sub", true, Some("claude:a")), of_sort("agy:e", "main", true, None)].iter().filter_map(Hit::from_json).collect();
    let what: Vec<String> = hits.iter().map(Hit::what).collect();
    assert_eq!(what, ["", "", "agents", "sub-agent, record gone", "record gone"]);
    assert_eq!((hits[0].sort, hits[0].gone, hits[0].parent.as_deref()), (Sort::Main, false, None));
    let w = Words { trail: vec![None], hits, ..Default::default() };
    let first: Vec<String> = w.rows(NOW).into_iter().map(|r| r.0).filter(|l| l.contains("A title")).collect();
    assert_eq!(first, ["    2h  Claude  A title", "    2h  Claude  A title", "    2h  Codex  agents  A title", "    2h  Claude  sub-agent, record gone  A title", "    2h  agy  record gone  A title"]);
    let tails: Vec<String> = w.looks(NOW).into_iter().filter_map(|l| if let Look::Row { tail, .. } = l { Some(tail) } else { None }).collect();
    assert_eq!(tails, what);
}

#[test]
fn a_hit_of_a_session_that_another_asked_opens_as_itself_and_a_sub_agent_as_the_conversation_that_started_it() {
    let card = |found: Value| {
        let e = Hit::from_json(&found).unwrap().entry();
        (e.provider, e.provider_session, e.account, e.cwd)
    };
    let own = |account: Option<&str>| account.map(str::to_string);
    assert_eq!(card(of_sort("codex:c", "between", false, Some("claude:x"))), ("codex".into(), "c".into(), None, own(Some("/work/proj"))));
    assert_eq!(card(of_sort("codex:d", "sub", false, Some("claude:abc@claude_work"))), ("claude".into(), "abc".into(), own(Some("claude_work")), own(Some("/work/proj"))));
    let mut held = of_sort("claude:d@claude_work", "sub", false, Some("claude:abc"));
    held["account"] = json!("claude_work");
    assert_eq!(card(held).2, own(Some("claude_work")), "a parent that names no account is of the account of its sub-agent");
}

#[test]
fn enter_on_a_sub_agent_resumes_the_conversation_that_started_it_also_when_its_own_record_is_gone() {
    for gone in [false, true] {
        let dir = Scratch::new("words-open-parent");
        let refused = json!({"ok": 0, "error": "unknown"});
        let (socket, host) = stoppable_host(&dir, vec![page(vec![of_sort("claude:d", "sub", gone, Some("claude:abc@claude_work"))], 1, None), refused.clone(), refused.clone(), refused]);
        let mut a = open_window(&socket);
        a.words_ask("alpha");
        a.words_press(&Key::Named(NamedKey::ArrowDown), false);
        a.words_press(&Key::Named(NamedKey::Enter), false);
        assert!(a.ui.panel.is_none(), "{gone}");
        let asked = host.finish();
        let create = asked.iter().find(|r| r["op"] == "session.create").unwrap_or_else(|| panic!("no session.create in {asked:?}"));
        assert_eq!((create["resume_id"].as_str(), create["account"].as_str()), (Some("abc"), Some("claude_work")));
    }
}

#[test]
fn a_hit_that_cannot_be_opened_stays_on_the_screen_with_the_reason_under_it() {
    let dir = Scratch::new("words-stuck");
    let hits = vec![of_sort("claude:a", "main", true, None), of_sort("claude:b", "sub", false, None), of_sort("claude:c", "between", true, Some("claude:x")), of_sort("claude:d", "sub", false, Some("claude:"))];
    let (socket, host) = fake_host(&dir, vec![page(hits, 4, None)]);
    let mut a = open_window(&socket);
    a.words_ask("alpha");
    for (i, why) in [RECORD_GONE, STARTER_UNKNOWN, RECORD_GONE, STARTER_UNKNOWN].into_iter().enumerate() {
        a.words_press(&Key::Named(NamedKey::ArrowDown), false);
        assert!(a.words_press(&Key::Named(NamedKey::Enter), false));
        let rows = words(&a).rows(NOW);
        let said: Vec<usize> = rows.iter().enumerate().filter(|(_, r)| [RECORD_GONE, STARTER_UNKNOWN].contains(&r.0.as_str())).map(|(at, _)| at).collect();
        assert_eq!((said.len(), rows[said[0]].0.as_str(), rows[said[0] - 1].1), (1, why, Row::Hit(i)), "one line, under the hit it is about");
        assert!(a.ui.panel.is_some() && words(&a).looks(NOW).len() == rows.len());
    }
    assert_eq!(host.join().unwrap().len(), 1, "the host is asked for nothing");
    a.words_press(&Key::Named(NamedKey::ArrowUp), false);
    assert!(words(&a).rows(NOW).iter().all(|r| r.0 != STARTER_UNKNOWN), "it goes with the next key");
    let line = words(&a).rows(NOW).iter().position(|r| r.1 == Row::Hit(0)).unwrap();
    assert!(a.words_click(line) && body(&a).iter().any(|l| l == RECORD_GONE), "a click says it too");
}

#[test]
fn a_sub_agent_whose_starter_has_no_record_any_more_is_not_opened_and_the_screen_says_that() {
    let dir = Scratch::new("words-starter-gone");
    let of_starter = |handle: &str, sort: &str, gone: bool, starter_gone: Option<bool>| {
        let mut found = of_sort(handle, sort, gone, Some("codex:root"));
        if let Some(starter_gone) = starter_gone {
            found["parent_gone"] = json!(starter_gone);
        }
        found
    };
    let hits = vec![of_starter("codex:a", "sub", false, Some(true)), of_starter("codex:b", "sub", true, Some(true)), of_sort("codex:c", "sub", true, None)];
    let (socket, host) = fake_host(&dir, vec![page(hits, 3, None)]);
    let mut a = open_window(&socket);
    a.words_ask("alpha");
    for (i, why) in [STARTER_GONE, STARTER_GONE, STARTER_UNKNOWN].into_iter().enumerate() {
        a.words_press(&Key::Named(NamedKey::ArrowDown), false);
        assert!(a.words_press(&Key::Named(NamedKey::Enter), false));
        let rows = words(&a).rows(NOW);
        let at = rows.iter().position(|r| r.0 == why).unwrap_or_else(|| panic!("{i}: {rows:?}"));
        assert!(a.ui.panel.is_some() && rows[at - 1].1 == Row::Hit(i));
    }
    assert_eq!(host.join().unwrap().len(), 1, "no session is asked for");
    assert_eq!((a.words_json()["hits"][0]["parent_gone"].clone(), a.words_json()["hits"][0]["parent"].clone()), (json!(true), json!("codex:root")));
    // a host from before the word, and one that says no: the starter is opened, also when the record of the sub-agent is gone; of what is no sub-agent the word says nothing
    for found in [of_starter("codex:c", "sub", true, Some(false)), of_starter("codex:c", "sub", true, None), of_starter("codex:a", "sub", false, None), of_starter("codex:a", "sub", false, Some(false)), of_starter("codex:a", "between", false, Some(true))] {
        assert_eq!(Hit::from_json(&found).unwrap().stuck(), None, "{found}");
    }
}

#[test]
fn why_a_hit_cannot_be_opened_does_not_say_who_removed_the_record_and_is_said_in_korean_too() {
    assert!(!RECORD_GONE.contains("program") && !RECORD_GONE.contains("delete"), "the person may have removed it with the account: {RECORD_GONE}");
    let _ko = lico_gui_primitives::lang::scoped(lico_gui_primitives::lang::Lang::Korean);
    for why in [RECORD_GONE, STARTER_GONE, STARTER_UNKNOWN, SORTS_UNKNOWN] {
        let said = lico_gui_primitives::lang::say(why);
        assert!(said.ends_with("다.") || said.ends_with("세요."), "{said}");
        assert!(!said.contains("프로그램이"), "{said}");
    }
}

// what the input method writes comes as no key

#[test]
fn korean_text_takes_the_keys_from_the_sorts_or_a_hit_back_to_the_input_line() {
    for on_sorts in [true, false] {
        let mut a = app(1.0, false);
        shown_hits(&mut a, 2);
        a.ed.set("al".into());
        let place = |a: &mut App| { let w = a.words_mut().unwrap(); (w.on_sorts, w.focus, w.stuck) = (on_sorts, (!on_sorts).then_some(1), (!on_sorts).then_some(1)); };
        let at = |a: &App| (words(a).on_sorts, words(a).focus, words(a).stuck);
        // the syllable that is being composed moves the mark already, in the frame that shows it; an empty composition is no typing
        place(&mut a);
        a.prompt_view(80, 30);
        assert_eq!(at(&a), (on_sorts, (!on_sorts).then_some(1), (!on_sorts).then_some(1)));
        a.preedit = "하".into();
        a.prompt_view(80, 30);
        assert_eq!(at(&a), (false, None, None));
        // and so does a text that is committed without one
        a.preedit.clear();
        place(&mut a);
        a.ime_commit_text("한글");
        assert_eq!((a.ed.text(), at(&a)), ("al한글", (false, None, None)));
        assert!(!a.words_press(&Key::Named(NamedKey::ArrowLeft), false), "Left moves in the words");
        assert!(!a.words_press(&Key::Named(NamedKey::Enter), false), "Enter searches, and opens no hit");
        assert_eq!(words(&a).sort, None);
    }
}

// a host of another build

#[test]
fn a_host_that_refuses_the_sorts_is_told_as_one_of_another_build_and_not_as_wrong_words() {
    let refused = || json!({"ok": 0, "error": "bad_request"});
    let nine = "a b c d e f g h i";
    for (sort, query, said) in [(Some(Sort::Sub), "alpha", SORTS_UNKNOWN.to_string()), (None, "alpha", refusal("bad_request")), (Some(Sort::Sub), nine, refusal("bad_request"))] {
        let dir = Scratch::new("words-old-host");
        let (socket, host) = fake_host(&dir, vec![refused()]);
        let mut a = open_window(&socket);
        a.words_sort(sort, false);
        a.words_ask(query);
        assert_eq!(host.join().unwrap()[0].get("sorts").is_some(), sort.is_some());
        assert_eq!(words(&a).failure.as_deref(), Some(said.as_str()), "{sort:?} {query}");
    }
}

// the removal of an account (`panel.rs`), which leaves what was said to this search

#[test]
fn removing_an_account_says_first_that_what_was_said_in_it_stays_searchable_and_the_words_fit() {
    const KEPT: &str = "What was said stays searchable.";
    let dir = Scratch::new("words-remove");
    let affected = json!({"ok": 1, "sessions": ["s000001", "s000002", "s000003"]});
    let (socket, host) = fake_host(&dir, vec![affected.clone(), affected.clone(), affected]);
    let mut a = app(1.0, false);
    a.socket = socket;
    a.panel_open(Step::Actions);
    a.ui.panel.as_mut().unwrap().account = "a1".into();
    for key in ['d', 'e'] {
        assert!(a.account_click(&lico_gui_primitives::controls::Action::AccountAct(key)));
        let notice = a.ui.panel.as_ref().unwrap().notice.clone();
        assert!(notice.starts_with("Sessions bound to it: s000001") && notice.ends_with(KEPT), "{notice}");
        for lang in [lico_gui_primitives::lang::Lang::English, lico_gui_primitives::lang::Lang::Korean] {
            a.ui.language = lang;
            for (scale, width) in [(1.0, 560), (1.0, 1000), (2.0, 1120)] {
                let height = (500.0 * scale) as usize;
                a.ui.scale = scale;
                let mut buf = vec![GROUND; width * height];
                assert!(a.compose(&mut buf, width, height, 0).is_some());
                let line = body(&a).len() - 1;
                let (_, y1) = a.line_range(line).unwrap_or_else(|| panic!("{lang:?} {scale} {width}: the sentence is not on the screen"));
                assert!(y1 < height as f32, "{lang:?} {scale} {width}: {y1}");
            }
        }
        let _ko = lico_gui_primitives::lang::scoped(lico_gui_primitives::lang::Lang::Korean);
        let said = lico_gui_primitives::lang::say(&notice);
        assert!(said.contains("제거") && said.ends_with("계속 찾을 수 있습니다.") && !said.contains("stays") && !said.contains("Press"), "{said}");
    }
    a.ui.ssh_hosts.insert("a1".into(), "gpu-box".into());
    assert!(a.account_click(&lico_gui_primitives::controls::Action::AccountAct('d')));
    let notice = &a.ui.panel.as_ref().unwrap().notice;
    assert!(notice.contains("Press D again") && !notice.contains("searchable"), "what was said on another computer is not kept here: {notice}");
    host.join().unwrap();
}

#[test]
fn a_hit_that_left_the_screen_while_the_host_is_asked_is_not_opened() {
    let mut a = app(1.0, false);
    shown_hits(&mut a, 2);
    a.words_press(&Key::Named(NamedKey::ArrowDown), false);
    a.words_mut().unwrap().pending = 7;
    assert!(a.words_press(&Key::Named(NamedKey::Enter), false));
    assert!(a.ui.panel.is_some());
}

#[test]
fn the_dump_of_the_window_tells_the_sort_that_is_chosen_and_what_each_hit_is() {
    let mut a = app(1.0, false);
    a.words_toggle();
    assert_eq!(a.words_json()["sort"], "all");
    a.on_words_async(0, page(vec![of_sort("claude:a", "between", false, None), of_sort("claude:b", "sub", true, None), hit_json("claude:c", "One", None, None)], 3, None));
    a.words_sort(Some(Sort::Between), false);
    let j = a.words_json();
    let hits: Vec<(&str, bool)> = j["hits"].as_array().unwrap().iter().map(|h| (h["sort"].as_str().unwrap(), h["gone"].as_bool().unwrap())).collect();
    assert_eq!((j["sort"].as_str(), hits), (Some("between"), vec![("between", false), ("sub", true), ("main", false)]));
}

// the pixels

/// The window drawn `width` wide with a hit of each sort, a long title among them; the frame and where the line of the sorts was drawn.
fn drawn(scale: f32, width: usize, height: usize) -> (App, Vec<u32>) {
    let mut a = app(scale, false);
    a.ui.fixed_now = Some(NOW);
    a.words_toggle();
    let mut long = of_sort("claude:b", "sub", true, Some("claude:a"));
    long["title"] = json!("a long title of many words ".repeat(5));
    a.on_words_async(0, page(vec![of_sort("claude:a", "between", false, None), long, hit_json("codex:c", "One", None, None)], 3, None));
    a.words_mut().unwrap().trail = vec![None];
    let mut buf = vec![GROUND; width * height];
    assert!(a.compose(&mut buf, width, height, 0).is_some(), "nothing was drawn");
    (a, buf)
}

#[test]
fn the_sorts_are_four_boxes_side_by_side_in_their_own_line_at_every_scale_or_the_line_of_text_when_there_is_no_room() {
    let mut texts = 0;
    for (scale, widths) in [(1.0, [420, 560, 700, 1000]), (1.5, [630, 840, 1050, 1500]), (2.0, [840, 1120, 1400, 2000])] {
        for width in widths {
            let (mut a, _) = drawn(scale, width, (500.0 * scale) as usize);
            let boxes = a.words_sort_boxes();
            if boxes.is_empty() {
                texts += 1;
                assert_ne!(width, widths[3], "a common window has room for them");
                assert!(a.words_click(0) && words(&a).sort == Some(Sort::Main), "the line shows as text, and a press chooses the next");
                continue;
            }
            let (y0, y1) = a.line_range(0).expect("the first line is on the screen");
            assert_eq!(boxes.iter().map(|b| b.0).collect::<Vec<_>>(), [0, 1, 2, 3]);
            assert!(boxes.iter().all(|(_, r)| r[0] >= a.effective_list_w(scale) as f32 && r[2] <= width as f32 && r[1] >= y0 && r[3] <= y1 && r[2] > r[0]), "{scale} {width}: {boxes:?} in {y0}..{y1}");
            assert!(boxes.windows(2).all(|w| w[0].1[2] < w[1].1[0]), "{scale} {width}: {boxes:?}");
            assert_eq!(a.words_json()["sorts"][3]["sort"], "sub");
            for (at, r) in boxes {
                a.ui.mouse = (((r[0] + r[2]) * 0.5) as f64, ((r[1] + r[3]) * 0.5) as f64);
                assert!(a.words_click(0) && words(&a).sort == CHOICES[at].0, "a press on a box chooses it");
                a.ui.mouse.0 = r[2] as f64 + 1.0;
                assert!(a.words_click(0) && words(&a).sort == CHOICES[at].0, "a press between two boxes chooses nothing");
            }
        }
    }
    assert!(texts > 0, "a window with no room for the boxes was drawn too");
}

#[test]
fn a_long_title_ends_before_the_words_that_say_what_the_hit_is_and_no_letter_leaves_the_list() {
    for (scale, width) in [(1.0, 700), (1.0, 1000), (1.5, 1500), (2.0, 2000)] {
        let height = (500.0 * scale) as usize;
        let frame = |letter: &str| {
            let (mut a, _) = drawn(scale, width, height);
            a.words_mut().unwrap().hits[1].title = letter.repeat(60);
            let mut buf = vec![GROUND; width * height];
            assert!(a.compose(&mut buf, width, height, 0).is_some());
            (a, buf)
        };
        let ((a, one), (_, other)) = (frame("m"), frame("w"));
        let line = words(&a).rows(NOW).iter().position(|r| r.1 == Row::Hit(1)).unwrap();
        let (y0, y1) = a.line_range(line).expect("the hit is on the screen");
        let xs: Vec<usize> = one.iter().zip(&other).enumerate().filter(|(_, (a, b))| a != b).map(|(at, _)| at).inspect(|at| assert!((at / width) as f32 >= y0 && ((at / width) as f32) < y1, "only its own line changes")).map(|at| at % width).collect();
        let (first, last, cw) = (*xs.iter().min().unwrap(), *xs.iter().max().unwrap(), (a.char_w() * scale) as usize);
        assert!(first > a.effective_list_w(scale), "{scale} {width}");
        let inside = |from: usize, to: usize| (y0 as usize + 4..y1 as usize - 4).flat_map(move |y| (from..to).map(move |x| y * width + x)).map(|at| one[at]).collect::<std::collections::BTreeSet<u32>>();
        assert_eq!(inside(last + 1, last + 1 + cw).len(), 1, "{scale} {width}: an empty cell after the title");
        assert!(inside(last + cw, last + 9 * cw).len() > 1, "{scale} {width}: then the words");
    }
}

// which context of its session a hit is (M33-P59)

#[test]
fn a_hit_says_the_number_of_the_context_and_who_answered_in_it() {
    let of = |sort: &str, gone: bool, context: Value| {
        let mut found = of_sort("claude:a", sort, gone, Some("claude:b"));
        found["context"] = context;
        Hit::from_json(&found).unwrap()
    };
    let context = json!({"number": 23, "program": "claude", "models": ["claude-opus-5-6"]});
    assert_eq!(of("main", false, context.clone()).what(), "#23, claude-opus-5-6");
    assert_eq!(of("between", true, context.clone()).what(), "agents, record gone | #23, claude-opus-5-6");
    assert_eq!(of("sub", false, context.clone()).what(), "sub-agent of #23", "the models are those of the one it worked for");
    assert_eq!(of("main", false, json!({"number": 4, "first": 3, "program": "agy", "models": []})).what(), "#3-#4");
    assert_eq!((of("main", false, Value::Null).what(), of("sub", false, Value::Null).what()), (String::new(), "sub-agent".to_string()), "what the host does not know is not said");
    let _ko = lico_gui_primitives::lang::scoped(lico_gui_primitives::lang::Lang::Korean);
    let ko = |hit: Hit| lico_gui_primitives::lang::say(&hit.what()).into_owned();
    assert_eq!(ko(of("sub", false, context.clone())), "#23의 하위 에이전트");
    assert_eq!(ko(of("sub", true, context.clone())), "기록 삭제됨 | #23의 하위 에이전트");
    assert_eq!(ko(of("between", true, context)), "에이전트끼리, 기록 삭제됨 | #23, claude-opus-5-6");
}

#[test]
fn the_number_stands_on_the_line_of_the_hit_and_on_its_picture() {
    let dir = Scratch::new("words-context");
    let mut found = hit_json("claude:a", "One", None, None);
    found["context"] = json!({"number": 23, "program": "claude", "models": ["claude-opus-5-6"]});
    let (socket, host) = fake_host(&dir, vec![page(vec![found], 1, None)]);
    let mut a = open_window(&socket);
    a.words_ask("alpha");
    host.join().unwrap();
    let line = words(&a).rows(NOW).into_iter().find(|r| r.1 == Row::Hit(0)).unwrap().0;
    assert!(line.ends_with("Claude  #23, claude-opus-5-6  One"), "{line}");
    assert!(words(&a).looks(NOW).iter().any(|look| matches!(look, Look::Row { tail, .. } if tail == "#23, claude-opus-5-6")));
    assert_eq!((a.words_json()["hits"][0]["context"].clone(), a.words_json()["hits"][0]["models"].clone()), (json!("#23"), json!("claude-opus-5-6")));
}

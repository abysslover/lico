//! The follower of the records (M33-P52): what is said is found from the next look on, by all three programs, of every sort, and nothing that was said is lost with a record. The threads themselves are in the stage tests.

use super::super::bots_chats::Tuning;
use super::super::bots_read::{search_in_folder, Ask, Wanted};
use super::*;
use crate::test_shared::{world, World};
use lico_agy_store::testing::RUNNING;
use lico_records::testing::{claude, event, message, meta, put, Scratch};
use serde_json::json;
use std::io::Write;

const AT: &str = "2026-11-20T10:00:00.000Z";
const MAIN: Sorts = Sorts { main: true, between: false, sub: false };
const BETWEEN: Sorts = Sorts { main: false, between: true, sub: false };
const SUB: Sorts = Sorts { main: false, between: false, sub: true };

fn soon() -> Instant {
    Instant::now() + Duration::from_secs(20)
}

fn terms(query: &str) -> Terms {
    Terms::parse(query).unwrap()
}

fn now_ns() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as i64
}

struct Place {
    dir: Scratch,
    world: World,
    live: Live,
}

fn live_in(dir: &Path) -> Live {
    let live = Live::new(Store::open(dir).unwrap()).unwrap();
    live.filled.store(true, Ordering::Relaxed);
    live
}

fn place(tag: &str) -> Place {
    let dir = Scratch::new(tag);
    let live = live_in(&dir.0.join("said"));
    Place { dir, world: world(&[]), live }
}

/// Makes a record as old as `ago` says.
fn aged(file: &Path, ago: Duration) {
    std::fs::File::options().write(true).open(file).unwrap().set_modified(std::time::SystemTime::now() - ago).unwrap();
}

/// A record as a list gives it that has a title for it.
fn source(program: &str, id: &str, path: &Path) -> Source {
    let about = About { title: "a chat".into(), folder: "/work/proj".into(), at: 1, ..About::default() };
    Source { handle: format!("{program}:{id}"), program: program.into(), id: id.into(), path: path.into(), stamp: super::super::bots_chats::stamp_at(program, path).unwrap_or_default(), about, unnamed: false }
}

/// The same as an item of the Chats list.
fn item(source: &Source) -> ChatItem {
    let (id, account) = source.id.split_once('@').map_or((source.id.as_str(), None), |(id, account)| (id, Some(account)));
    ChatItem {
        provider: source.program.clone(), provider_session: id.into(), account: account.map(str::to_string), account_label: None, ssh_host: None, cwd: Some(source.about.folder.clone()), global: false,
        title: source.about.title.clone(), updated_at: 1, open_session: None, open_state: None, file: Some(source.path.clone()), turns: None, recorded: true, live: None, subagents: 0, deleted: false,
    }
}

fn append(file: &Path, text: &str) {
    std::fs::OpenOptions::new().append(true).open(file).unwrap().write_all(text.as_bytes()).unwrap();
}

fn typed(text: &str) -> String {
    claude("user", "2.1.0", AT, json!(text)) + "\n"
}

fn told(text: &str) -> String {
    claude("assistant", "2.1.0", AT, json!([{"type": "text", "text": text}])) + "\n"
}

impl Place {
    fn file(&self, name: &str, text: &str) -> PathBuf {
        put(&self.dir.0, name, text.as_bytes())
    }

    /// A record of Claude in the list, as `text`.
    fn claude(&self, id: &str, text: &str) -> Source {
        source("claude", id, &self.file(&format!("{id}.jsonl"), text))
    }

    fn look(&self, source: &Source) {
        assert!(self.live.look(source), "its record is there");
    }

    fn found(&self, source: &Source, query: &str, sorts: Sorts) -> Option<(String, Sort)> {
        let kept = self.live.ask(&terms(query), sorts, soon()).unwrap();
        assert!(kept.found.whole);
        let item = item(source);
        kept.read(&item).ok().map(|found| (found.said[0].text.clone(), kept.sort(&item).unwrap()))
    }

    fn said(&self, source: &Source, query: &str) -> Option<String> {
        self.found(source, query, Sorts::ALL).map(|(text, _)| text)
    }

    fn knows(&self, source: &Source) -> bool {
        self.live.ask(&terms("anything"), Sorts::ALL, soon()).unwrap().knows(&item(source), || source.now())
    }

    fn lines(&self) -> u64 {
        self.live.store.size().unwrap().lines
    }

    fn about(&self, source: &Source) -> About {
        let about = self.live.store.known().unwrap().remove(&source.handle).unwrap();
        assert_eq!(locked(&self.live.abouts).get(&source.handle), Some(&about), "what is known here is what the store has");
        about
    }

    fn waiting(&self) -> Vec<String> {
        locked(&self.live.old).iter().map(|source| source.id.clone()).collect()
    }

    /// What `said-past` does with what waits for it.
    fn read_what_waits(&self) {
        while let Some(source) = { let next = locked(&self.live.old).pop_front(); next } {
            self.live.read_one_of_the_past(&source);
        }
    }

    fn list(&self, list: &[&Source]) {
        self.live.take_the_list(&Arc::new(list.iter().map(|source| (*source).clone()).collect()), Instant::now());
    }
}

#[test]
fn what_is_typed_and_answered_is_found_at_the_next_look_and_a_line_that_is_not_ended_is_not_lost() {
    let p = place("live-claude");
    let a = p.claude("a", &typed("기차표를 찾아줘"));
    assert!(!p.knows(&a), "a conversation nobody has read is left to the search of the records");
    p.look(&a);
    assert!(p.knows(&a));
    assert_eq!(p.said(&a, "차표").as_deref(), Some("기차표를 찾아줘"), "a part of a Korean word");
    assert_eq!(p.said(&a, "표").as_deref(), Some("기차표를 찾아줘"), "one letter");
    let answer = told("first line\n\nthe second holds a marble");
    let (half, rest) = answer.split_at(answer.len() / 2);
    append(&a.path, half);
    p.look(&a);
    assert!(p.said(&a, "marble").is_none() && !p.knows(&a), "the line is still being written, and the store does not say that it has all");
    append(&a.path, rest);
    p.look(&a);
    assert_eq!(p.said(&a, "first marble").as_deref(), Some("first line\nthe second holds a marble"), "words of two lines of one saying");
    assert_eq!(p.said(&a, "차표 marble"), None, "words of two sayings are not one saying");
    assert!(p.knows(&a));
}

#[test]
fn a_last_line_that_never_got_its_end_is_taken_after_a_while_and_read_anew_when_the_record_goes_on() {
    let p = place("live-unended");
    let a = p.claude("a", &(typed("plums") + told("a heron").trim_end()));
    p.look(&a);
    assert!(p.said(&a, "heron").is_none() && !p.knows(&a));
    aged(&a.path, WAIT * 2);
    p.look(&a);
    assert!(p.said(&a, "heron").is_some() && p.knows(&a));
    append(&a.path, &format!("\n{}", typed("more plums")));
    p.look(&a);
    assert_eq!((p.lines(), p.said(&a, "heron").as_deref(), p.said(&a, "more").as_deref()), (3, Some("a heron"), Some("more plums")), "all of it once");
}

#[test]
fn a_record_that_did_not_change_is_not_read_again_and_a_new_host_goes_on_where_the_last_one_was() {
    let p = place("live-again");
    let a = p.claude("a", &typed("one apple"));
    p.look(&a);
    p.look(&a);
    assert_eq!(p.lines(), 1);
    let Place { dir, world, live } = p;
    drop(live);
    let live = live_in(&dir.0.join("said"));
    let p = Place { dir, world, live };
    assert_eq!(p.about(&a), a.about, "and it knows what each conversation is");
    assert!(!p.live.take(&a, a.now().unwrap(), Instant::now()), "nothing is left to read, and it is known");
    assert!(p.knows(&a));
    append(&a.path, &told("two pears"));
    p.look(&a);
    assert_eq!(p.lines(), 2);
    assert!(p.said(&a, "apple").is_some() && p.said(&a, "pears").is_some());
}

#[test]
fn a_record_that_was_written_anew_is_read_from_its_start_and_what_it_has_no_more_is_found_all_the_same() {
    let p = place("live-anew");
    let a = p.claude("a", &(typed("the old words of the record") + &told("an answer that stays")));
    p.look(&a);
    std::fs::write(&a.path, told("an answer that stays") + &typed("new")).unwrap();
    p.look(&a);
    assert_eq!((p.said(&a, "old").as_deref(), p.said(&a, "new").as_deref()), (Some("the old words of the record"), Some("new")));
    assert!(p.said(&a, "stays").is_some());
    assert_eq!(p.lines(), 3, "and nothing twice");
}

#[test]
fn what_is_still_to_be_compared_with_a_former_record_is_compared_by_the_next_host() {
    let p = place("live-unsettled");
    let a = p.claude("a", &(typed("the old words of the record") + &told("an answer that stays")));
    p.look(&a);
    let end = typed("the last words");
    let (half, rest) = end.split_at(end.len() / 2);
    std::fs::write(&a.path, told("an answer that stays") + half).unwrap();
    p.look(&a);
    let note = |p: &Place| Note::parse(&p.live.store.reached(&a.handle).unwrap().unwrap().note);
    assert!(note(&p).unsettled && !p.knows(&a), "the record was not read to its end yet");
    let Place { dir, world, live } = p;
    drop(live);
    let live = live_in(&dir.0.join("said"));
    let p = Place { dir, world, live };
    append(&a.path, rest);
    p.look(&a);
    assert!(!note(&p).unsettled && p.knows(&a));
    assert!(["old", "stays", "last"].iter().all(|word| p.said(&a, word).is_some()));
    assert_eq!(p.lines(), 3, "and nothing twice");
}

#[test]
fn a_conversation_is_known_by_its_first_words_also_when_they_come_pages_after_its_beginning() {
    let p = place("live-late-words");
    let filler = told(&"many words of no use ".repeat(3000));
    let mut text = String::new();
    while text.len() < PAGE + (1 << 20) {
        text.push_str(&filler);
    }
    text.push_str(&typed("[from session 'Two' (s000002) | 10:00 | message | 9 B]\nsend a marble"));
    let mut a = p.claude("a", &text);
    (a.about.title, a.about.gone, a.about.at) = (String::new(), true, 5_000_000_000);
    p.look(&a);
    let first = p.about(&a);
    assert_eq!((first.begun, first.title.as_str(), first.at), (false, "", 1_795_168_800), "the time is that of what was read so far");
    p.read_what_waits();
    let known = p.about(&a);
    assert!(known.begun && !known.title.is_empty(), "{known:?}");
}

#[test]
fn a_conversation_that_waits_for_the_past_and_is_in_use_now_is_the_next_one() {
    let p = place("live-hurry");
    let list: Vec<Source> = ["a", "b", "c", "d"].iter().map(|id| p.claude(id, &typed("plums"))).collect();
    locked(&p.live.old).extend(list.iter().cloned());
    p.live.hurry(&[]);
    assert_eq!(p.waiting(), ["a", "b", "c", "d"]);
    p.live.hurry(&[&list[3], &list[2]]);
    assert_eq!(p.waiting(), ["c", "d", "a", "b"]);
}

#[test]
fn a_conversation_that_is_gone_is_given_also_when_a_list_still_names_it() {
    let p = place("live-named");
    let (a, b) = (p.claude("a", &typed("a heron")), p.claude("b", &typed("plums")));
    p.look(&a);
    p.look(&b);
    p.list(&[&b]);
    let others = p.live.others(&[item(&a), item(&b)]);
    assert_eq!(others.iter().map(|(item, about)| (handle_of(item), item.recorded, about.gone)).collect::<Vec<_>>(), [("claude:a".to_string(), false, true)]);
}

#[test]
fn a_host_puts_only_so_many_damaged_stores_aside() {
    let p = place("live-mended");
    let folder = p.dir.0.join("said");
    drop(p.live);
    let damage = || std::fs::write(folder.join("said.sqlite"), "this is no store ".repeat(600)).unwrap();
    let mut mended = 0;
    for count in 1..=MENDED {
        damage();
        drop(open_at_last(&folder, &mut mended).unwrap());
        assert_eq!(mended, count);
    }
    damage();
    let there = || std::fs::read_dir(&p.dir.0).unwrap().count();
    let before = there();
    assert!(open_at_last(&folder, &mut mended).is_none());
    assert_eq!((there(), mended), (before, MENDED), "and what is there stays");
}

#[test]
fn the_list_takes_nothing_back_that_the_record_said_of_a_conversation() {
    let p = place("live-both");
    let sources: Vec<Source> = (0..40).map(|n| {
        let mut source = p.claude(&format!("c{n}"), &told("a word of the program"));
        source.about.title.clear();
        p.look(&source);
        append(&source.path, &typed("[from session 'Two' (s000002) | 10:00 | message | 9 B]\nsend a marble"));
        source
    }).collect();
    let live = &p.live;
    std::thread::scope(|scope| {
        scope.spawn(|| sources.iter().for_each(|source| assert!(live.look(source))));
        for at in 2..200 {
            p.live.tell_of(&sources.iter().map(|source| Source { about: About { at, ..source.about.clone() }, ..source.clone() }).collect::<Vec<_>>());
        }
    });
    for source in &sources {
        let about = p.about(source);
        assert!(about.begun && !about.title.is_empty(), "{about:?}");
    }
}

#[test]
fn what_a_damaged_store_had_of_records_that_are_gone_is_in_the_new_one() {
    let p = place("live-damaged");
    let (a, b) = (p.claude("a", &(typed("a heron") + &told("two herons"))), p.claude("b", &(typed("plums") + &told("more plums"))));
    p.look(&a);
    p.look(&b);
    std::fs::remove_file(&a.path).unwrap();
    p.list(&[&b]);
    let folder = p.dir.0.join("said");
    let Place { dir, world, live } = p;
    drop(live);
    Store::put_aside(&folder).unwrap();
    let live = live_in(&folder);
    assert_eq!(live.store.size().unwrap().talks, 0);
    live.take_back(&folder);
    let p = Place { dir, world, live };
    assert!(p.about(&a).gone);
    assert_eq!(p.said(&a, "heron").as_deref(), Some("two herons"));
    p.look(&b);
    assert!(p.knows(&b) && p.said(&b, "plums").as_deref() == Some("more plums"));
    assert_eq!(p.lines(), 4, "what the record of the other still has is there once");
    p.live.take_back(&folder);
    assert_eq!(p.lines(), 4, "and a second time brings nothing");
}

#[test]
fn who_began_a_turn_says_whether_it_is_one_between_agents_also_over_two_looks() {
    let p = place("live-between");
    let a = p.claude("a", &(typed("a walnut for me") + &told("here is the walnut")));
    p.look(&a);
    append(&a.path, &typed("[from session 'Two' (s000002) | 10:00 | message | 9 B]\nsend a marble"));
    p.look(&a);
    append(&a.path, &told("the marble is sent"));
    p.look(&a);
    append(&a.path, &(typed("[peer reply from 'Two' (s000002) | 10:02 | 9 B]\na thimble came") + &told("the thimble is here") + &typed("[lico call 'A / B' (c012345) | from 'A' (s012345) | 10:03 | round 1]\na button") + &typed("thanks for the ribbon")));
    p.look(&a);
    let of = |word: &str| (p.found(&a, word, MAIN).is_some(), p.found(&a, word, BETWEEN).is_some());
    assert_eq!((of("walnut"), of("marble")), ((true, false), (false, true)));
    assert_eq!(p.said(&a, "marble").as_deref(), Some("the marble is sent"), "the answer belongs to the turn that another session began");
    assert_eq!(of("thimble"), (true, true), "an answer that came back, and what is said to the person of it");
    assert_eq!((of("button"), of("ribbon")), ((false, true), (true, false)));
    assert_eq!(p.found(&a, "ribbon", SUB), None);
    assert!(!p.about(&a).begun);
    let b = p.claude("b", &(told("a word of the program") + &typed("[from session 'Two' (s000002) | 10:00 | message | 9 B]\nsend a marble") + &typed("thanks")));
    p.look(&b);
    p.list(&[&a, &b]);
    assert!(p.about(&b).begun, "and a list, which does not say it, changes nothing");
}

#[test]
fn a_sub_agent_has_its_name_from_the_beginning_of_its_record_and_what_it_says_is_of_its_own_sort() {
    let p = place("live-sub");
    let path = p.file("7c1d2e3f-0000-4000-8000-0000000000a1/subagents/agent-1.jsonl", &(typed("count the plums password=hunter2") + &told("[from session 'X'] is how it begins")));
    let handle = "claude:7c1d2e3f-0000-4000-8000-0000000000a1/agent-1@acct";
    let about = About { sub: true, parent: "claude:7c1d2e3f-0000-4000-8000-0000000000a1@acct".into(), at: 77, ..About::default() };
    let s = Source { handle: handle.into(), about: about.clone(), unnamed: true, ..source("claude", "7c1d2e3f-0000-4000-8000-0000000000a1/agent-1", &path) };
    p.look(&s);
    let known = p.about(&s);
    assert!(known.title.starts_with("count the plums") && !known.title.contains("hunter2"), "{known:?}");
    assert_eq!((known.sub, known.parent.as_str(), known.at), (true, about.parent.as_str(), 77));
    let others = p.live.others(&[]);
    assert_eq!(others.len(), 1);
    let (item, of) = &others[0];
    assert_eq!((handle_of(item).as_str(), item.recorded, item.updated_at, of), (handle, false, 77, &known));
    assert_eq!(p.live.others(std::slice::from_ref(item)).len(), 1, "also when a list has it: that takes it for a conversation");
    let kept = |sorts| p.live.ask(&terms("plums"), sorts, soon()).unwrap();
    assert!(kept(SUB).read(item).is_ok() && kept(MAIN).read(item).is_err() && kept(BETWEEN).read(item).is_err());
    assert!(kept(MAIN).knows(item, || panic!("nothing but the store has it")));
    // the next list has no name for it either, and a later time: the name stays
    p.list(&[&Source { about: About { at: 99, ..about }, ..s.clone() }]);
    assert_eq!(p.about(&s), About { at: 99, ..known });
}

#[test]
fn codex_says_in_messages_what_it_tells_as_events_and_each_is_kept_once() {
    let p = place("live-codex");
    let c = source("codex", "c", &p.file("c.jsonl", &format!("{}\n{}\n", meta("0.140.0"), event("user_message", "look for walnuts", AT))));
    p.look(&c);
    assert!(!p.knows(&c) && p.said(&c, "walnuts").is_none(), "the messages may still come");
    append(&c.path, &format!("{}\n{}\n", message("user", "input_text", "look for walnuts", AT), message("assistant", "output_text", "no walnuts here", AT)));
    p.look(&c);
    assert!(p.knows(&c));
    assert_eq!((p.said(&c, "walnuts").as_deref(), p.lines()), (Some("no walnuts here"), 2), "the newest saying, and nothing twice");
}

#[test]
fn an_old_codex_record_that_has_only_events_is_read_from_them() {
    let p = place("live-events");
    let c = source("codex", "c", &p.file("c.jsonl", &format!("{}\n{}\n", meta("0.140.0"), event("user_message", "look for walnuts", AT))));
    aged(&c.path, SETTLED * 2);
    p.look(&c);
    assert_eq!(p.said(&c, "walnuts").as_deref(), Some("look for walnuts"));
}

#[test]
fn a_record_of_more_than_a_page_goes_to_the_thread_of_the_past_and_is_not_known_until_it_is_read_to_its_end() {
    let p = place("live-long");
    let filler = told(&"many words of no use ".repeat(3000));
    let mut text = typed("the first saying has a walrus");
    while text.len() < PAGE + (1 << 20) {
        text.push_str(&filler);
    }
    text.push_str(&told("the last saying has a heron"));
    let a = p.claude("a", &text);
    p.look(&a);
    assert!(!p.knows(&a), "half a conversation is not one that is known");
    assert_eq!(p.waiting(), ["a"]);
    p.look(&a);
    assert_eq!(p.waiting(), ["a"], "it waits once");
    p.read_what_waits();
    assert!(p.knows(&a));
    assert!(p.said(&a, "walrus").is_some() && p.said(&a, "heron").is_some());
}

#[test]
fn old_conversations_wait_for_the_past_the_newest_first_and_the_sub_agents_after_all_others() {
    let p = place("live-order");
    let mut list: Vec<Source> = (0..IN_USE + 4).map(|n| p.claude(&format!("c{n}"), &typed(&format!("saying number {n} of plums")))).collect();
    list[IN_USE].about.sub = true;
    p.live.take_the_list(&Arc::new(list.clone()), Instant::now());
    let name = |n: usize| format!("c{}", IN_USE + n);
    assert_eq!(p.waiting(), [name(1), name(2), name(3), name(0)], "those in use are looked at anyway");
    assert!(!p.live.has_read(&list));
    p.read_what_waits();
    list[..IN_USE].iter().for_each(|source| p.look(source));
    assert!(p.live.has_read(&list) && p.said(&list[IN_USE], "plums").is_some());
    assert_eq!(p.live.total.load(Ordering::Relaxed), IN_USE + 4);
    // the list that follows asks for nothing
    p.live.take_the_list(&Arc::new(list), Instant::now());
    assert!(p.waiting().is_empty());
}

#[test]
fn a_conversation_whose_record_was_deleted_is_marked_and_what_was_said_in_it_stays_and_its_copy_in_the_archive_brings_nothing_twice() {
    let p = place("live-gone");
    let (a, b) = (p.claude("a", &(typed("a heron") + &told("two herons"))), p.claude("b", &typed("plums")));
    p.look(&a);
    p.look(&b);
    let copy = p.file("archive/a.jsonl", &std::fs::read_to_string(&a.path).unwrap());
    std::fs::remove_file(&a.path).unwrap();
    assert!(!p.live.look(&a), "a reason for a new list");
    p.list(&[&b]);
    assert_eq!((p.about(&a).gone, p.about(&b).gone), (true, false));
    assert_eq!(p.about(&a), About { gone: true, ..a.about.clone() });
    assert_eq!(p.said(&a, "heron").as_deref(), Some("two herons"));
    let (gone, of) = p.live.others(&[item(&b)]).remove(0);
    assert!(handle_of(&gone) == "claude:a" && gone.title == "a chat" && of.gone);
    // the archive has a copy of it, which was made at another time
    let kept = Source { about: About { gone: true, at: 5_000_000_000, ..About::default() }, unnamed: true, ..source("claude", "a", &copy) };
    p.list(&[&b, &kept]);
    p.look(&kept);
    assert_eq!((p.lines(), p.said(&a, "heron").as_deref()), (3, Some("two herons")));
    let about = p.about(&a);
    assert!(about.gone && about.title == "a chat" && about.at < 5_000_000_000, "{about:?}");
    // and it may come back
    std::fs::write(&a.path, std::fs::read(&copy).unwrap()).unwrap();
    p.list(&[&a, &b]);
    assert!(!p.about(&a).gone);
}

#[test]
fn a_conversation_that_only_the_archive_has_is_read_from_there_with_the_time_of_its_last_saying() {
    let p = place("live-archive");
    let kept = Source { about: About { gone: true, at: 5_000_000_000, ..About::default() }, unnamed: true, ..p.claude("a", &(typed("find the lighthouse") + &told("it is there"))) };
    p.look(&kept);
    let about = p.about(&kept);
    assert_eq!((about.gone, about.title.as_str(), about.at), (true, "find the lighthouse", 1_795_168_800));
    p.list(&[&kept]);
    assert_eq!(p.about(&kept), about, "a list does not give it the time the copy was made at");
}

#[test]
fn a_search_does_not_pass_over_what_was_said_since_the_last_look_at_a_record() {
    let p = place("live-since");
    let a = p.claude("a", &typed("plums"));
    p.look(&a);
    assert!(p.knows(&a));
    append(&a.path, &told("a heron"));
    locked(&p.live.talks).get_mut("claude:a").unwrap().looked = None; // the look was a while ago
    assert!(!p.knows(&a), "the store has not got all of it: its record is read");
    let kept = p.live.ask(&terms("plums"), Sorts::ALL, soon()).unwrap();
    assert!(kept.knows(&item(&a), || panic!("a word that was found asks no disk")));
    p.look(&a);
    p.look(&a);
    let kept = p.live.ask(&terms("a word nobody said"), Sorts::ALL, soon()).unwrap();
    assert!(kept.knows(&item(&a), || panic!("it was looked at a moment ago")));
    // a search that ran out of time rules nothing out, and says so
    let short = Kept { found: Found { whole: false, ..kept.found }, ..kept };
    assert!(!short.knows(&item(&a), || a.now()));
    let mut plan = super::super::bots_chats::plan(&p.dir.0.join("state"), &[None], &[0], &terms("heron"), soon(), &Tuning::host(), 0);
    short.join(&mut plan, &[item(&a)], &[false]);
    assert_eq!((plan.ways, plan.note.late), (vec![Way::Plain], 1));
    // of a conversation that nothing else has it cannot say that the words are not there: the answer is no "nowhere", and there is no page to go on with
    let gone = ChatItem { recorded: false, ..item(&a) };
    let search = |kept: &Kept, word: &str| {
        let read = |item: &ChatItem, way: Way| if way == Way::Kept { kept.read(item) } else { panic!("no record is read") };
        super::super::bots_read::search_sorts_in(std::slice::from_ref(&gone), &terms(word), 10, soon(), &[Way::Kept], &read, true, None, Wanted::ALL, Some(kept))
    };
    let out = search(&short, "heron");
    assert_eq!((out.cut, out.ruled_out, out.looked, out.matched), (Some("time"), 0, 1, 0));
    assert_eq!(super::super::find_words::next_after(&out, std::slice::from_ref(&gone), 0), None);
    let mut plan = super::super::bots_chats::plan(&p.dir.0.join("state"), &[], &[], &terms("heron"), soon(), &Tuning::host(), 0);
    short.join(&mut plan, std::slice::from_ref(&gone), &[true]);
    assert_eq!((plan.note.unread, plan.note.late), (0, 1));
    assert_eq!(search(&short, "chat").cut, None, "its title was enough");
    let whole = Kept { found: Found { whole: true, ..short.found }, ..short };
    let out = search(&whole, "heron");
    assert_eq!((out.cut, out.ruled_out), (None, 1));
}

#[test]
fn a_record_is_as_new_as_the_look_at_it_and_not_as_the_end_of_its_reading() {
    let p = place("live-taken");
    let a = p.claude("a", &typed("plums"));
    let at = Instant::now().checked_sub(LATELY * 2).unwrap();
    let stamp = a.now().unwrap();
    assert!(p.live.take(&a, stamp, at));
    p.live.give_back(&a, stamp, &Ok(End::Read));
    assert_eq!(locked(&p.live.talks).get("claude:a").unwrap().looked, Some(at), "a reading may take long, and the record may have grown in it");
    assert!(!p.live.take(&a, stamp, at) && !p.live.take(&a, stamp, at.checked_sub(LATELY).unwrap()));
    assert_eq!(locked(&p.live.talks).get("claude:a").unwrap().looked, Some(at), "an older look says nothing new");
}

#[test]
fn a_saying_agy_is_still_writing_is_waited_for_and_then_taken_as_it_is_and_read_anew_when_it_is_written_again() {
    let p = place("live-running");
    let homes = p.dir.0.join("home");
    let r = source("agy", "r", &put(&homes, "r.db", RUNNING));
    let read = |stamp: Stamp| {
        assert!(p.live.take(&r, stamp, Instant::now()));
        let done = p.live.read_on(&r, stamp, true);
        p.live.give_back(&r, stamp, &done);
        done.unwrap()
    };
    let known = || locked(&p.live.talks).get("agy:r").unwrap().read;
    let mut unnamed = r.clone();
    unnamed.about.title.clear();
    let (now, old) = (now_ns(), now_ns() - WAIT.as_nanos() as i64);
    assert_eq!(read((1, now)), End::Later);
    assert!(p.said(&r, "second question").is_some() && p.said(&r, "second answer").is_none());
    assert_eq!(known(), None, "it is not known while something of it is missing");
    assert!(!p.live.take(&r, (1, now), Instant::now()), "and it is not read at every look");
    let lines = p.lines();
    assert_eq!(read((1, old)), End::Read, "nobody has written it for so long");
    assert!(p.said(&r, "second answer").is_some() && known().is_some());
    assert!(Note::parse(&p.live.store.reached("agy:r").unwrap().unwrap().note).running);
    let all = p.lines();
    assert!(all > lines);
    // the program goes on after all: the saying may be another one now, so the record is read from its start
    assert_eq!(read((2, old + 1)), End::Read);
    assert_eq!(p.lines(), all, "and nothing is there twice");
    // agy has no name for many of its conversations: the first words are one
    let other = Source { handle: "agy:s".into(), ..unnamed };
    p.look(&other);
    let title = p.about(&other).title;
    assert!(title.contains("first question"), "{title}");
    p.list(&[&r, &other]);
    assert_eq!(p.about(&other).title, title);
}

#[test]
fn every_conversation_of_agy_that_a_session_of_lico_holds_is_in_the_list_and_followed() {
    let (one, two) = ("s00000000000000a1", "s00000000000000a2");
    let (w, id) = (world(&[one, two]), "7c1d2e3f-0000-4000-8000-0000000000e1");
    let (account, home) = {
        let mut accounts = crate::accounts::of(&w.shared).lock().unwrap();
        let account = accounts.create("agy", "Work").unwrap().id;
        let home = accounts.homes(&account).unwrap().provider_home;
        (account, home)
    };
    w.with(two, |s| (s.provider, s.codex_thread) = ("agy", Some("7c1d2e3f-0000-4000-8000-0000000000e2".into())));
    let held = super::super::bots_chats::agy_sessions(&w.shared);
    assert_eq!(held.iter().map(handle_of).collect::<Vec<_>>(), ["agy:7c1d2e3f-0000-4000-8000-0000000000e2"], "one with no account too: agy's own list need not have it");
    w.with(two, |s| s.purged = true);
    let listed = || super::super::bots_chats::agy_sessions(&w.shared).iter().filter_map(|item| super::super::said_sources::of_item(&w.shared, item)).collect::<Vec<_>>();
    w.with(one, |s| {
        s.provider = "agy";
        s.account = Some(account.clone());
        s.codex_thread = Some(id.into());
        s.settings.name = Some("Harbour".into());
    });
    assert!(listed().is_empty(), "it has no record yet");
    let store = lico_agy_store::store_path(&home, id).unwrap();
    put(store.parent().unwrap(), &format!("{id}.db"), RUNNING);
    let list = listed();
    assert_eq!(list.iter().map(|s| (s.handle.clone(), s.about.title.as_str(), s.unnamed)).collect::<Vec<_>>(), [(format!("agy:{id}@{account}"), "Harbour", false)]);
    assert_eq!(in_sessions(&w.shared, &[]).0, HashSet::from([id.to_string()]));
    let live = live_in(&w.dir.0.join("said"));
    assert!(live.look(&list[0]));
    let item = super::super::bots_chats::agy_sessions(&w.shared).remove(0);
    let kept = live.ask(&terms("first answer"), Sorts::ALL, soon()).unwrap();
    assert!(kept.knows(&item, || None) && kept.read(&item).is_ok());
    assert_eq!(locked(&live.open).len(), 1, "the store is kept open for the next look");
    w.with(one, |s| s.purged = true);
    assert!(listed().is_empty());
}

#[test]
fn a_store_of_agy_that_was_read_within_a_tick_of_its_change_is_read_once_more() {
    let p = place("live-tick");
    let r = source("agy", "r", Path::new("none"));
    let again = |stamp: Stamp| {
        locked(&p.live.talks).insert(r.handle.clone(), Talk::default());
        p.live.give_back(&r, stamp, &Ok(End::Read));
        locked(&p.live.talks).get("agy:r").unwrap().again.is_some()
    };
    let now = now_ns();
    assert!(again((1, now)) && !again((1, now - 2 * TICK.as_nanos() as i64)));
    let c = p.claude("c", &typed("plums"));
    p.look(&c);
    assert!(locked(&p.live.talks).get("claude:c").unwrap().again.is_none(), "a record of lines grows with each");
}

#[test]
fn a_store_that_takes_nothing_makes_no_conversation_known_and_a_record_that_cannot_be_read_does_not_hold_the_others_up() {
    let p = place("live-full");
    let a = p.claude("a", &typed("plums"));
    p.look(&a);
    let all = std::slice::from_ref(&a);
    assert!(p.live.has_read(all));
    append(&a.path, &told("more plums"));
    let give_back = |trouble: Trouble| {
        locked(&p.live.talks).get_mut("claude:a").unwrap().failed = None;
        let stamp = a.now().unwrap();
        assert!(p.live.take(&a, stamp, Instant::now()));
        p.live.give_back(&a, stamp, &Err(trouble));
    };
    give_back(Trouble::Store("full".into()));
    assert!(locked(&p.live.talks).get("claude:a").unwrap().read.is_none() && p.live.trouble.load(Ordering::Relaxed));
    assert!(!p.live.has_read(all), "the index of the records is not taken away now");
    assert!(!p.live.take(&a, a.now().unwrap(), Instant::now()), "it is tried again after a while");
    p.live.trouble.store(false, Ordering::Relaxed); // another conversation was taken since
    assert!(!p.live.has_read(all), "this one was not");
    give_back(Trouble::Record("unreadable".into()));
    assert!(p.live.has_read(all), "nothing more comes of it");
}

#[test]
fn a_record_that_stays_unreadable_is_tried_less_and_less_often_until_it_changes() {
    let p = place("live-worse");
    let a = p.claude("a", &typed("plums"));
    let failed = |trouble: Trouble| {
        let stamp = a.now().unwrap();
        p.live.give_back(&a, stamp, &Err(trouble));
    };
    let taken_after = |wait: Duration| {
        let stamp = a.now().unwrap();
        if let Some(talk) = locked(&p.live.talks).get_mut("claude:a") {
            talk.failed = talk.failed.map(|(then, _)| (then, Instant::now().checked_sub(wait).unwrap()));
        }
        p.live.take(&a, stamp, Instant::now())
    };
    let unreadable = || Trouble::Record("unreadable".into());
    assert!(taken_after(Duration::ZERO));
    for k in [1, 2, 4, 8] {
        failed(unreadable());
        assert!(!taken_after(AGAIN * k - Duration::from_secs(1)), "{k}");
        assert!(taken_after(AGAIN * k), "{k}");
    }
    append(&a.path, &told("more plums"));
    failed(unreadable()); // it is another one now
    assert!(taken_after(AGAIN));
    failed(unreadable());
    assert!(!taken_after(AGAIN));
    locked(&p.live.talks).get_mut("claude:a").unwrap().held = true;
    failed(Trouble::Store("full".into()));
    assert!(taken_after(AGAIN), "that was not the record");
    locked(&p.live.talks).get_mut("claude:a").unwrap().tries = 1_000;
    failed(unreadable());
    assert!(taken_after(AGAIN * 256), "and never longer than that");
}

#[test]
fn a_conversation_that_never_comes_makes_the_lists_quicker_only_for_a_while() {
    let (new, second) = (HashSet::from(["far".to_string()]), Duration::from_secs(1));
    let rest = |new: &HashSet<String>, tries: u32| rest_of_the_list(second, new, &HashMap::from([("far".to_string(), tries)]));
    assert_eq!([0, NEW_TRIES - 1, NEW_TRIES].map(|tries| rest(&new, tries)), [second, second, second * LIST_SHARE]);
    assert_eq!(rest(&HashSet::from(["far".to_string(), "new".to_string()]), NEW_TRIES), second);
    assert_eq!((rest(&HashSet::new(), 0), rest_of_the_list(LIST_REST, &HashSet::new(), &HashMap::new())), (second * LIST_SHARE, LIST_REST));
}

#[test]
fn a_conversation_that_never_comes_into_a_list_is_asked_for_less_and_less_often() {
    let new = HashSet::from(["far".to_string()]);
    let mut tries = HashMap::new();
    let mut waits = Vec::new();
    for _ in 0..6 {
        waits.push(soonest(&new, &mut tries).as_secs());
        *tries.entry("far".to_string()).or_insert(0) += 1;
    }
    assert_eq!(waits, [1, 2, 4, 8, 15, 15]);
    let both = HashSet::from(["far".to_string(), "new".to_string()]);
    assert_eq!(soonest(&both, &mut tries), LIST_SOON, "one that is new is not made to wait for it");
    assert_eq!((soonest(&HashSet::new(), &mut tries), tries.len()), (LIST, 0));
}

#[test]
fn a_secret_is_not_kept() {
    let p = place("live-secret");
    let mut a = p.claude("a", &typed("for the door use password=hunter2"));
    a.about.title = "for the door use password=hunter2".into();
    p.look(&a);
    assert!(p.said(&a, "hunter2").is_none() && p.said(&a, "door").is_some_and(|said| !said.contains("hunter2")));
    let title = p.about(&a).title;
    assert!(title.starts_with("for the door") && !title.contains("hunter2"), "{title}");
    p.list(&[&a]);
    assert_eq!(p.about(&a).title, title);
}

#[test]
fn a_record_that_cannot_be_read_is_left_to_the_search_of_the_records_and_tried_again_when_it_changes() {
    let p = place("live-refused");
    let c = source("codex", "c", &p.file("a.jsonl.zst", "not a compressed record"));
    p.look(&c);
    assert!(!p.knows(&c));
    assert!(!p.live.take(&c, c.now().unwrap(), Instant::now()), "not at every look");
    append(&c.path, "more");
    assert!(p.live.take(&c, c.now().unwrap(), Instant::now()));
}

#[test]
fn the_plan_of_a_search_has_the_known_ones_from_the_store_and_the_others_as_they_were() {
    let p = place("live-plan");
    let sources = ["a", "b", "c"].map(|id| p.claude(id, &typed(&format!("plums of {id}"))));
    p.look(&sources[0]);
    p.look(&sources[2]);
    let items: Vec<ChatItem> = sources.iter().map(item).collect();
    let kept = p.live.ask(&terms("plums c"), Sorts::ALL, soon()).unwrap();
    let known: Vec<bool> = sources.iter().map(|source| kept.knows(&item(source), || source.now())).collect();
    assert_eq!(known, [true, false, true]);
    let state = p.dir.0.join("state");
    let mut plan = super::super::bots_chats::plan(&state, &[None, None, None], &[1], &terms("plums c"), soon(), &Tuning::host(), 0);
    kept.join(&mut plan, &items, &known);
    assert_eq!((plan.ways, plan.piece_masks), (vec![Way::Kept, Way::Plain, Way::Kept], vec![0, 0, 0]));
    let note = plan.note;
    assert_eq!((note.state, note.ready, note.covered, note.uncovered, note.unread), ("partial", true, 2, 1, 1));
    // a host that has no store searches as it did
    let out = search_in_folder(&p.world.shared, &items, &Ask { dir: None, former: &[], from: 0, terms: &terms("nothing-like-it"), limit: 10, deadline: soon(), wanted: Wanted::ALL }, &Tuning::host(), 0);
    assert_eq!(out.looked, 3);
}

#[test]
fn the_note_is_read_as_it_was_written() {
    for k in 0..64 {
        let note = Note { read: (k & 1 == 1).then_some((12, -5)), sayings: k, own: k & 2 == 2, running: k & 4 == 4, between: k & 8 == 8, person: k & 16 == 16, unsettled: k & 32 == 32, mark: k as u64 * 1_000_003 };
        assert_eq!(Note::parse(&note.text()), note);
    }
    assert_eq!(Note::parse("what is this"), Note::default());
}

/// Fills a store from the records under the folders `LICO_MEASURE_FROM` (`program=folder`, colons between them, each arranged as the folder of the program is) in the folder `LICO_MEASURE_AT`, searches it for the
/// words of `LICO_MEASURE_WORDS` (commas between them) and prints counts and times, never a text or a path. `cargo test --release -p lico-host --lib measure_a_real_archive -- --ignored --nocapture`.
#[test]
#[ignore = "measures the archive it is given"]
fn measure_a_real_archive() {
    let (from, at) = (std::env::var("LICO_MEASURE_FROM").unwrap(), PathBuf::from(std::env::var_os("LICO_MEASURE_AT").unwrap()));
    let words = std::env::var("LICO_MEASURE_WORDS").unwrap();
    let began = Instant::now();
    let list = super::super::said_sources::in_folders(&from);
    println!("{} records, {} of them named as sub-agents, {} MiB, listed in {} ms", list.len(), list.iter().filter(|s| s.about.sub).count(), list.iter().map(|s| s.stamp.0 >> 10).sum::<u64>() >> 10, began.elapsed().as_millis());
    let live: &'static Live = Box::leak(Box::new(Live::new(Store::open(&at).unwrap()).unwrap()));
    std::thread::spawn(move || live.make_units());
    let (began, mut slowest, mut done) = (Instant::now(), Duration::ZERO, 0);
    for (n, source) in list.iter().enumerate() {
        let one = Instant::now();
        if live.take(source, source.stamp, one) {
            live.read_one_of_the_past(source);
            live.brake().unwrap();
            done += 1;
        }
        slowest = slowest.max(one.elapsed());
        if n % 500 == 499 {
            println!("  {} looked at, {:.0} s", n + 1, began.elapsed().as_secs_f32());
        }
    }
    println!("{done} read in {:.1} s, the slowest {:.1} s", began.elapsed().as_secs_f32(), slowest.as_secs_f32());
    live.tidy_up();
    while live.store.tail() >= TAIL {
        std::thread::sleep(Duration::from_millis(200));
    }
    let known = live.store.known().unwrap();
    println!("{:?} after {:.1} s; {} known to their end, {} sub-agents, {} without a title", live.store.size().unwrap(), began.elapsed().as_secs_f32(), locked(&live.talks).values().filter(|t| t.read.is_some()).count(), known.values().filter(|a| a.sub).count(), known.values().filter(|a| a.title.is_empty()).count());
    println!("{} MiB on the disk", std::fs::read_dir(&at).unwrap().flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum::<u64>() >> 20);
    let again = Instant::now();
    live.take_the_list(&Arc::new(list), again);
    println!("a list that brings nothing new: {} ms", again.elapsed().as_millis());
    for round in ["cold", "warm"] {
        for (query, sorts) in words.split(',').flat_map(|query| [(query, Sorts::ALL), (query, MAIN), (query, SUB)]) {
            let began = Instant::now();
            let kept = live.ask(&terms(query), sorts, Instant::now() + Duration::from_secs(30)).unwrap();
            println!("{round}: {} letters, {sorts:?}, {} conversations, whole {}, {} ms", query.chars().count(), kept.found.hits.len(), kept.found.whole, began.elapsed().as_millis());
        }
    }
}

//! One conversation is one session (M33-P34): what a session remembers, what the look back takes from what is written, and what the Chats list makes of it.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use super::*;
use crate::kept::MOST_EARLIER;
use crate::registry::earlier_read;
use serde_json::{json, Value};
use crate::session::Session;
use crate::test_shared::{shared, Scratch};

const FIRST: &str = "11111111-aaaa-4aaa-8aaa-000000000001";
const SECOND: &str = "11111111-aaaa-4aaa-8aaa-000000000002";
const THIRD: &str = "11111111-aaaa-4aaa-8aaa-000000000003";
const ONE: &str = "s00000000000000a1";
const TWO: &str = "s00000000000000b2";

struct Place {
    dir: Scratch,
    shared: Arc<Shared>,
    account: String,
    home: PathBuf,
    work: String,
}

fn place(tag: &str) -> Place {
    let dir = Scratch::new(tag);
    let shared = shared(&dir.0);
    // the programs' own homes are off: the test reads its own records and never those of the person who runs it
    let mut settings = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(dir.0.join("settings.json")).unwrap(); // one that the group can write is not read
    settings.write_all(br#"{"native_claude": "off", "native_codex": "off"}"#).unwrap();
    assert!(["claude", "codex"].iter().all(|p| !crate::native::enabled(&shared, p)));
    let (account, home) = {
        let mut accounts = crate::accounts::of(&shared).lock().unwrap();
        let id = accounts.create("claude", "Main").unwrap().id;
        let home = accounts.homes(&id).unwrap().provider_home;
        (id, home)
    };
    let work = dir.0.join("proj");
    std::fs::create_dir_all(&work).unwrap();
    let work = std::fs::canonicalize(&work).unwrap().to_string_lossy().into_owned();
    Place { dir, shared, account, home, work }
}

impl Place {
    /// A record of Claude Code: the person's first words, an answer at `time` and what the program wrote for itself afterwards.
    fn record(&self, conversation: &str, words: &str, time: &str) {
        let folder = self.home.join("projects").join("-proj");
        std::fs::create_dir_all(&folder).unwrap();
        let line = |kind: &str, text: &str| json!({"type": kind, "cwd": self.work, "sessionId": conversation, "timestamp": time, "message": {"role": kind, "content": text}}).to_string();
        std::fs::write(folder.join(format!("{conversation}.jsonl")), format!("{}\n{}\n{{\"type\":\"cost-state\",\"cost\":1}}\n", line("user", words), line("assistant", "done"))).unwrap();
    }

    fn session(&self, id: &str, conversation: &str) -> Arc<Mutex<Session>> {
        let mut s = Session::new(id.into(), false, &self.shared.cfg.log_dir, 0, 100);
        (s.provider, s.account, s.codex_thread, s.text_mode, s.state) = ("claude", Some(self.account.clone()), Some(conversation.into()), true, State::Disconnected);
        s.settings.cwd = Some(self.work.clone());
        let s = Arc::new(Mutex::new(s));
        self.shared.sessions.write().unwrap().push(s.clone());
        s
    }

    fn earlier(&self, conversation: &str) -> Earlier {
        Earlier { provider: "claude".into(), account: Some(self.account.clone()), conversation: conversation.into() }
    }

    /// The cards of the folder, newest first: the conversation and the session it opens.
    fn cards(&self) -> Vec<(String, Option<String>)> {
        let request = json!({"cwd": self.work});
        let reply = crate::chats::session_chats(&self.shared, request.as_object().unwrap(), &crate::chats_port::HostAccountsPort).unwrap();
        reply["items"].as_array().unwrap().iter().map(|i| (i["provider_session"].as_str().unwrap().to_string(), i["open_session"].as_str().map(str::to_string))).collect()
    }
}

fn hand_over(begins: &str, path: &str) -> String {
    format!("[from lico | 09:05 | new context]\n{begins} What follows is the end of the earlier conversation.\n\nThe last turns:\nThe person:\n  go on\n\nThe whole record is in {path}. Do not read it whole; search it when something is missing.\n")
}

#[test]
fn a_session_remembers_each_conversation_it_went_on_from_once_and_never_the_one_it_holds() {
    let p = place("earlier-holds");
    let s = p.session(ONE, FIRST);
    let mut s = s.lock().unwrap();
    s.holds(FIRST);
    assert!(s.earlier.is_empty(), "the program names the same conversation again and again");
    s.holds(SECOND);
    s.holds(THIRD);
    assert_eq!((s.codex_thread.as_deref(), s.earlier.clone()), (Some(THIRD), vec![p.earlier(FIRST), p.earlier(SECOND)]));
    s.went_on(Some(FIRST.into()));
    s.went_on(None);
    assert_eq!(s.earlier, [p.earlier(SECOND), p.earlier(FIRST)]);
    s.holds(FIRST);
    assert_eq!(s.earlier, [p.earlier(SECOND), p.earlier(THIRD)], "one that is taken up again is the one it holds");
    s.went_on_from_all((0..2 * MOST_EARLIER).map(|n| p.earlier(&format!("c{n}"))).collect());
    assert_eq!((s.earlier.len(), s.earlier.last().unwrap().conversation.clone()), (MOST_EARLIER, format!("c{}", 2 * MOST_EARLIER - 1)));
}

#[test]
fn the_registry_keeps_them_over_a_restart_and_leaves_out_what_cannot_be_right() {
    let p = place("earlier-kept");
    p.session(ONE, SECOND).lock().unwrap().earlier = vec![p.earlier(FIRST)];
    crate::registry::save(&p.shared);
    let again = shared(&p.dir.0);
    assert_eq!(crate::registry::recover(&again), Ok(1));
    assert_eq!(crate::core::find(&again, ONE).unwrap().lock().unwrap().earlier, [p.earlier(FIRST)]);
    let odd = json!([{"provider": "claude", "conversation": "--resume"}, {"provider": "", "conversation": FIRST}, {"conversation": FIRST}, 7, {"provider": "codex", "account": null, "conversation": FIRST}]);
    assert_eq!(earlier_read(&odd), [Earlier { provider: "codex".into(), account: None, conversation: FIRST.into() }]);
    assert!(earlier_read(&Value::Null).is_empty(), "a registry of before");
}

#[test]
fn the_list_has_one_card_for_a_session_and_an_earlier_conversation_opens_that_session() {
    let p = place("earlier-list");
    p.record(FIRST, "build it", "2026-12-27T10:00:00Z");
    p.record(SECOND, "hand-over", "2026-12-28T10:00:00Z");
    let s = p.session(ONE, SECOND);
    assert_eq!(p.cards().len(), 2, "as it was: two cards of one conversation");
    s.lock().unwrap().earlier = vec![p.earlier(FIRST)];
    assert_eq!(p.cards(), [(SECOND.to_string(), Some(ONE.to_string()))]);
    let request = json!({"cwd": p.work});
    let all = crate::chats::collect(&p.shared, request.as_object().unwrap(), &crate::chats_port::HostAccountsPort).unwrap();
    let found = all.items.iter().find(|i| i.provider_session == FIRST).expect("a search still finds its words");
    assert_eq!((found.open_session.as_deref(), all.went_on.is_earlier(found)), (Some(ONE), true));

    // a second session that was opened on it: seen while its tab is there, and no card of its own when the tab is closed
    let second = p.session(TWO, FIRST);
    assert_eq!(p.cards().len(), 2);
    second.lock().unwrap().tab_closed = true;
    assert_eq!(p.cards(), [(SECOND.to_string(), Some(ONE.to_string()))]);
    // what is asked for it is for the session that went on from it
    assert_eq!(crate::chats::went_on_in(&p.shared, "claude", FIRST), Some((ONE.to_string(), "disconnected")));
    assert_eq!(crate::chats::went_on_in(&p.shared, "codex", FIRST), None);
    s.lock().unwrap().purged = true;
    assert_eq!(p.cards(), [(SECOND.to_string(), None), (FIRST.to_string(), Some(TWO.to_string()))], "the session is gone: its conversations are chats again");
}

#[test]
fn a_chat_stands_at_the_time_of_its_last_word_and_not_where_opening_and_closing_it_would_put_it() {
    let p = place("earlier-order");
    p.record(FIRST, "the old one", "2026-12-20T10:00:00Z");
    p.record(SECOND, "the new one", "2026-12-28T10:00:00Z");
    let folder = p.home.join("projects").join("-proj");
    std::fs::File::options().append(true).open(folder.join(format!("{FIRST}.jsonl"))).unwrap().write_all(b"{\"type\":\"cost-state\",\"cost\":2}\n").unwrap(); // the program was started and ended: the file is the newest now
    let old = p.session(ONE, FIRST);
    old.lock().unwrap().set_state(State::Running);
    old.lock().unwrap().set_state(State::Disconnected);
    let order = || p.cards().into_iter().map(|c| c.0).collect::<Vec<_>>();
    assert_eq!(order(), [SECOND, FIRST]);
    old.lock().unwrap().set_state(State::Running);
    assert_eq!(order(), [SECOND, FIRST], "an open program that says nothing");
    old.lock().unwrap().set_busy(true);
    assert_eq!(order(), [FIRST, SECOND], "a turn runs: it is spoken in now");
}

#[test]
fn the_words_of_a_hand_over_name_the_session_by_the_folder_or_by_the_head_of_the_record() {
    let dir = Scratch::new("earlier-told");
    let record = dir.0.join("record.md");
    std::fs::write(&record, format!("# Lico session record\nsession: s000000 \"A (b) name\" (id {ONE})\nprogram: Claude\n")).unwrap();
    let old = format!("/x/.local/state/lico/handoff/{TWO}/20261228/090552_record.md");
    let same = "This session, \"Work\" (Claude), goes on here in an empty context, as the person chose.";
    let moved = "The work of \"Work\" goes on here, in agy, as the person chose. It ran in Claude until now, and that session was ended.";
    assert_eq!(told(&hand_over(same, &old)), Some(Told::Of(TWO.into())));
    assert_eq!(told(&hand_over(same, record.to_str().unwrap())), Some(Told::Of(ONE.into())));
    assert_eq!(told(&hand_over(moved, &old)), Some(Told::After(TWO.into())));
    assert_eq!(told(&hand_over(same, "/nowhere/record.md")), None, "a file that is gone names nobody");
    assert_eq!(told(&hand_over("A person wrote this.", &old)), None);
    assert_eq!(told(&hand_over(same, &old).replace("| new context]", "| decision 3]")), None);
    assert_eq!(told(&format!("look at this:\n{}", hand_over(same, &old))), None, "words that only quote one");
}

#[test]
fn the_look_back_joins_what_is_written_and_leaves_the_rest_alone() {
    let p = place("earlier-back");
    let record = format!("/x/handoff/{ONE}/20261228/record.md");
    let same = "This session, \"Work\" (Claude), goes on here in an empty context, as the person chose.";
    p.record(FIRST, "build it", "2026-12-26T10:00:00Z");
    p.record(SECOND, &hand_over(same, &record), "2026-12-27T10:00:00Z");
    p.record(THIRD, &hand_over(same, &record), "2026-12-28T10:00:00Z");
    p.record("other", "nothing to do with it", "2026-12-25T10:00:00Z");
    let one = p.session(ONE, THIRD);
    one.lock().unwrap().append(format!("[provider reconnected] resumed {FIRST}").into_bytes());
    let two = p.session(TWO, "agy-1");
    {
        let mut s = two.lock().unwrap();
        (s.provider, s.account) = ("agy", None);
        for line in hand_over("The work of \"Work\" goes on here, in agy, as the person chose.", &record).lines() {
            s.append(format!(">> {line}").into_bytes());
        }
    }
    assert_eq!(look_back(&p.shared), 2);
    let set = |s: &Arc<Mutex<Session>>| { let mut all: Vec<String> = s.lock().unwrap().earlier.iter().map(|e| e.conversation.clone()).collect(); all.sort(); all };
    assert_eq!((set(&one), set(&two)), (vec![FIRST.to_string(), SECOND.to_string()], vec![]), "the first is on a tab: it is a session of its own");
    one.lock().unwrap().tab_closed = true;
    look_back(&p.shared);
    assert_eq!(set(&two), [FIRST, SECOND, THIRD], "the program was changed: the session has all that came before");
    let cards: Vec<String> = p.cards().into_iter().map(|c| c.0).collect();
    assert!(cards.contains(&"other".to_string()) && cards.contains(&"agy-1".to_string()) && cards.len() == 2, "{cards:?}");
}

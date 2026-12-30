//! What the look back takes from the record of a session and from the records of the programs (M33-P59).

use super::*;
use lico_os::unix::fs::OpenOptionsExt;
use std::io::Write;

const OLD: &str = "[new context] The conversation goes on from here with an empty context; its last turns were handed over.";

fn read(lines: &[&str]) -> Vec<Seen> {
    let mut reader = Reader::new(true, false);
    for (seq, line) in lines.iter().enumerate() { reader.takes(seq as i64, line.as_bytes()); }
    reader.all
}

fn numbers(seen: &[Seen]) -> Vec<(u64, i64)> { seen.iter().map(|one| (one.number, one.seq)).collect() }

fn holder(provider: &str, held: Option<&str>) -> Holder {
    Holder { provider: provider.into(), account: Some("a1".into()), held: held.map(str::to_string) }
}

fn record(conversation: &str, began: u64, handed_over: bool, models: &[&str]) -> Record {
    Record { provider: "claude", account: Some("a1".into()), conversation: conversation.into(), began, handed_over, models: models.iter().map(|m| m.to_string()).collect() }
}

fn named(all: &[Context]) -> Vec<(u64, Option<&str>)> { all.iter().map(|c| (c.number, c.conversation.as_deref())).collect() }

/// The lines stand ten seconds apart, from 1000 on.
fn at(seq: i64) -> Option<u64> { Some(1000 + 10 * seq as u64) }

#[test]
fn the_lines_of_the_record_give_the_order_and_the_models_that_ended_a_turn() {
    let seen = read(&["[session started] model=m1", "[turn completed]", "[session started] model=m2", "[turn failed] x", OLD, "[turn completed]", "[session started] model=m2", "[turn completed]", "[agent] [new context] #9 / no line of the host", OLD]);
    assert_eq!(numbers(&seen), [(0, 0), (1, 4), (2, 9)]);
    assert_eq!(seen.iter().map(|one| one.models.iter().map(|(model, _)| model.as_str()).collect::<Vec<_>>().join(",")).collect::<Vec<_>>(), ["m1", "m2", ""], "a model that answered nothing, or of which the context says nothing, is not named");
}

#[test]
fn a_line_with_a_number_is_right_and_the_ones_after_it_go_on_from_it() {
    assert_eq!(numbers(&read(&["x", "[new context] #7 / Claude / y", OLD])), [(0, 0), (7, 1), (8, 2)]);
    // a record that does not reach back to the beginning says no number until a line does
    let mut reader = Reader::new(false, false);
    for (seq, line) in [OLD, "[account changed]", OLD].iter().enumerate() { reader.takes(50 + seq as i64, line.as_bytes()); }
    assert!(reader.all.is_empty());
    reader.takes(60, b"[new context] #3 / Codex / y");
    assert_eq!(numbers(&reader.all), [(3, 60)]);
    assert!(read(&["x", OLD, "[log recovered: 0 byte(s) of a damaged tail and 1 segment(s) set aside]"]).is_empty(), "a part of the record is gone");
    assert_eq!(read(&["x", OLD, "[log recovered: 9 byte(s) of a damaged tail and 0 segment(s) set aside]"]).len(), 2);
}

#[test]
fn another_account_counts_when_something_was_answered_and_is_one_step_with_its_own_line() {
    let moved = |lines: &[&str]| read(lines).iter().map(|one| (one.number, one.seq, one.moved)).collect::<Vec<_>>();
    assert_eq!(moved(&["[turn completed]", "[account changed]", "x"]), [(0, 0, false), (1, 1, true)]);
    assert_eq!(moved(&["[turn completed]", "[account changed]", "[new context] #1 / Claude / y", "x", OLD]), [(0, 0, false), (1, 2, true), (2, 4, false)]);
    assert_eq!(moved(&["[turn completed]", OLD, "[account changed]", "x"]), [(0, 0, false), (1, 1, false)], "the session stood at the beginning of a context: it is the same one");
    // an emptied context and another account written with their own lines are matched against conversations without a hand-over
    let emptied = crate::contexts::line(Some(1), "claude", &crate::contexts::Begins::Emptied);
    let other = crate::contexts::line(Some(2), "claude", &crate::contexts::Begins::OtherAccount(None));
    let seen = read(&["x", &emptied, "[account changed]", &other]);
    let records = [record("c0", 1001, false, &[]), record("c1", 1011, false, &[]), record("c2", 1031, false, &[])];
    let all = made(&seen, &holder("claude", None), &records, &at);
    assert_eq!(named(&all), [(0, Some("c0")), (1, Some("c1")), (2, Some("c2"))]);
    assert_eq!(all.iter().map(|c| c.account.is_some()).collect::<Vec<_>>(), [true, true, true]);
    let no_records = made(&seen, &holder("claude", None), &[], &at);
    assert_eq!(no_records.iter().map(|c| c.account.is_some()).collect::<Vec<_>>(), [false, false, true], "the account changed at #2, not at #1");
}

#[test]
fn a_conversation_is_one_of_a_context_only_when_its_time_and_its_first_words_say_so() {
    // contexts from 1000, 1010 (seq 1), 1020, 1030 and 1040 on
    let seen = read(&["x", OLD, OLD, OLD, OLD]);
    let records = [
        record("c0", 1001, false, &["m0"]),
        record("c1", 1008, true, &["m1", "m1b"]), // (the program took the time two seconds before the host)
        record("c3a", 1031, true, &[]),
        record("c3b", 1033, true, &[]),
        record("by-hand", 1022, false, &["m9"]), // (in the time of 2, but not begun by Lico: the person emptied it there)
        record("elsewhere", 500, true, &[]),
    ];
    let all = made(&seen, &holder("claude", Some("c4")), &records, &at);
    assert_eq!(named(&all), [(0, Some("c0")), (1, Some("c1")), (2, None), (3, None), (4, Some("c4"))], "a gap stays one, and two that could be it are none");
    assert_eq!(all[1].models, ["m1", "m1b"]);
    assert!(all[2].models.is_empty() && all[1].ended == Some(1020) && all[4].ended.is_none() && all[4].began == 1040);
    assert!(all.iter().all(|c| c.account.as_deref() == Some("a1")));
    let all = made(&seen, &holder("claude", Some("c1")), &records, &at);
    assert_eq!(all[4].conversation, None, "the session stands on the one before still");
    let older = made(&seen, &holder("claude", Some("late")), &[record("late", 1025, false, &[])], &at);
    assert_eq!((older[3].conversation.as_deref(), older[4].conversation.as_deref()), (Some("late"), None), "it was there before the last context began, so it is the one before");
    let all = made(&seen, &holder("claude", None), &records, &|_| None);
    assert!(all.iter().all(|c| c.conversation.is_none() && c.began == 0), "no time was recorded: {all:?}");
}

#[test]
fn a_change_of_the_program_and_a_conversation_that_was_brought_back_are_read_from_the_record() {
    let (first, second, codex) = ("11111111-aaaa-4aaa-8aaa-000000000001", "11111111-aaaa-4aaa-8aaa-000000000002", "11111111-aaaa-4aaa-8aaa-000000000003");
    let back = format!("[provider reconnected] resumed {first}");
    let seen = read(&["x", &back, "[turn completed]", OLD, "[host notice]", ">> [from lico | 10:00 | new context]", ">> The work of \"A\" goes on here, in Codex, as the person chose. It ran in Claude until now, and that session was ended.", "[turn completed]", OLD]);
    assert_eq!(seen.iter().map(|one| one.before).collect::<Vec<_>>(), [None, Some("claude"), None]);
    let records = [record(first, 10, false, &["m1"]), record(second, 1005, false, &[]), Record { provider: "codex", ..record(codex, 1033, true, &["g1"]) }];
    let all = made(&seen, &holder("codex", Some("t9")), &records, &at);
    assert_eq!(all.iter().map(|c| (c.provider.as_str(), c.conversation.as_deref())).collect::<Vec<_>>(), [("claude", Some(first)), ("codex", Some(codex)), ("codex", Some("t9"))]);
    assert_eq!((all[0].models.clone(), all[1].models.clone()), (vec!["m1".to_string()], vec!["g1".to_string()]));
    assert_eq!(ran_in("The work of \"A\" is a word of the person"), None);
}

/// The whole of it on a host: a session of a build before is counted from its record, a line that comes meanwhile is counted with it, and the registry keeps it. One whose lines are not on this computer is left.
#[test]
fn a_session_of_a_build_before_is_counted_once() {
    use crate::test_shared::{world, ONE, TWO};
    let w = world(&[ONE, TWO]);
    let mut settings = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(w.shared.cfg.registry_dir.parent().unwrap().join("settings.json")).unwrap();
    settings.write_all(br#"{"native_claude": "off", "native_codex": "off"}"#).unwrap(); // (the homes of the person who runs the test are never read)
    for id in [ONE, TWO] {
        w.with(id, |s| {
            (s.provider, s.codex_thread) = ("claude", Some("11111111-aaaa-4aaa-8aaa-000000000009".into()));
            s.counts_on_from(Vec::new());
            s.append(b">> hello".to_vec());
            s.append(OLD.as_bytes().to_vec());
        });
    }
    w.with(TWO, |s| s.lines_in_memory());
    let mut reader = Reader::new(true, false);
    w.with(ONE, |s| read_on(&mut reader, &s.log_view()));
    w.with(ONE, |s| s.begins_context(crate::contexts::Begins::HandedOver));
    assert!(w.with(ONE, |s| s.window_after(-1).last().unwrap().1 == OLD.as_bytes()), "without a number while it is not known");
    assert!(fixed(&crate::core::find(&w.shared, ONE).unwrap(), reader.clone(), &[]));
    assert_eq!(w.with(ONE, |s| s.contexts().iter().map(|c| c.number).collect::<Vec<_>>()), [0, 1, 2]);
    w.with(ONE, |s| s.counts_on_from(Vec::new()));
    assert_eq!((count(&w.shared), count(&w.shared)), (1, 0));
    crate::registry::save(&w.shared);
    let accounts = crate::accounts::Accounts::load(&w.shared.cfg.accounts_dir).unwrap();
    let kept = crate::registry::load(&w.shared.cfg.registry_dir, &accounts).unwrap();
    assert_eq!(kept.iter().map(|e| (e.session.as_str(), e.contexts.len())).collect::<Vec<_>>(), [(ONE, 3), (TWO, 0)]);
    assert_eq!(w.with(ONE, |s| s.contexts()), kept[0].contexts);
}

/// The lines that a session has in its record when it went on from `of`: what the new program said first, the copy, the line and the words of the hand-over.
fn hop<'a>(copied: &[&'a str], words: &'a str) -> Vec<&'a str> {
    [&["[session started] model=of-the-new-one"], copied, &[OLD, "[host notice]", ">> [from lico | 10:00 | new context]", words, "[turn completed]"]].concat()
}

const FROM_CODEX: &str = ">> The work of \"A\" goes on here, in agy, as the person chose. It ran in Codex until now, and that session was ended.";

#[test]
fn a_copy_of_another_record_that_can_lack_its_beginning_gives_no_number() {
    let copied = [">> hello", "[turn completed]", OLD, "[turn completed]"];
    assert_eq!(numbers(&read(&hop(&copied, FROM_CODEX))).iter().map(|n| n.0).collect::<Vec<_>>(), [0, 1, 2], "the whole of it");
    // only the newest part of a long record goes over, and nothing of one that could not be read
    let long = "x".repeat(RAW_CAP - LEFT_OUT);
    let cut = [&copied[..], &[&long]].concat();
    assert!(read(&hop(&cut, FROM_CODEX)).is_empty() && read(&hop(&[], FROM_CODEX)).is_empty());
    let mut reader = Reader::new(true, true);
    for (seq, line) in hop(&copied, FROM_CODEX).iter().enumerate() { reader.takes(seq as i64, line.as_bytes()); }
    assert!(reader.all.is_empty(), "the host lets the oldest lines go");
    // a long record of the session itself is whole
    assert_eq!(numbers(&read(&[&long, ">> hello", "[turn completed]", OLD])).len(), 2);
    // what a line numbered is right, and so is all after it
    let named = [&cut[..], &["[new context] #7 / Codex / y", "[turn completed]"]].concat();
    assert_eq!(numbers(&read(&hop(&named, FROM_CODEX))).iter().map(|n| n.0).collect::<Vec<_>>(), [7, 8]);
}

#[test]
fn a_session_whose_record_does_not_say_where_it_came_from_is_not_counted() {
    use crate::test_shared::{world, ONE};
    let w = world(&[ONE]);
    let counted = |lines: &[&str]| {
        w.with(ONE, |s| {
            (s.provider, s.earlier) = ("agy", vec![crate::kept::Earlier { provider: "codex".into(), account: None, conversation: "t1".into() }]);
            s.counts_on_from(Vec::new());
            for line in lines { s.append(line.as_bytes().to_vec()); }
        });
        let mut reader = Reader::new(true, false);
        for (seq, line) in lines.iter().enumerate() { reader.takes(seq as i64, line.as_bytes()); }
        reader.last = w.with(ONE, |s| s.last_seq());
        fixed(&crate::core::find(&w.shared, ONE).unwrap(), reader, &[])
    };
    assert!(!counted(&[">> hello", "[turn completed]", OLD]));
    assert!(counted(&hop(&[">> hello", "[turn completed]"], FROM_CODEX)));
}

#[test]
fn the_model_of_a_later_program_is_not_one_of_the_context_before_and_one_that_was_said_first_is_kept() {
    let seen = read(&hop(&[">> hello", "[turn completed]", OLD, "[model: gpt-b]", "[turn completed]"], FROM_CODEX));
    let models = |seen: &[Seen], provider: &str| made(seen, &holder(provider, None), &[], &at).into_iter().map(|c| c.models.join(",")).collect::<Vec<_>>();
    assert_eq!(models(&seen, "agy"), ["", "gpt-b", ""], "Codex says no model as it begins");
    // agy says its model as a conversation begins, before the line of the context
    let seen = read(&["[session started] model=m1", ">> hello", "[turn completed]", "[session started] model=m2", OLD, ">> hello", "[turn completed]", OLD, "[turn completed]"]);
    assert_eq!(models(&seen, "agy"), ["m1", "m2", ""]);
}

#[test]
fn the_account_of_now_is_the_one_of_a_context_only_when_nothing_changed_since() {
    let accounts = |lines: &[&str]| made(&read(lines), &holder("claude", None), &[], &at).into_iter().map(|c| c.account.is_some()).collect::<Vec<_>>();
    let from = |program: &str, now: &str| format!(">> The work of \"A\" goes on here, in {now}, as the person chose. It ran in {program} until now, and that session was ended.");
    let (first, second) = (from("Claude", "Codex"), from("Codex", "Claude"));
    let way = [">> hello", "[turn completed]", OLD, ">> [from lico | 10:00 | new context]", &first, "[turn completed]", OLD, ">> [from lico | 11:00 | new context]", &second, "[turn completed]", OLD];
    assert_eq!(accounts(&way), [false, false, true, true], "another program was between them, and Claude can have come back with another account");
    assert_eq!(accounts(&["[turn completed]", "[account changed]", "[turn completed]", OLD]), [false, true, true]);
    assert_eq!(accounts(&["[turn completed]", OLD, "[account changed]", "[turn completed]", OLD]), [false, true, true], "it was changed at the beginning of a context");
}

#[test]
fn words_that_stand_just_before_the_next_line_are_of_no_context() {
    let seen = [Seen::default(), Seen { number: 1, seq: 100, ..Seen::default() }, Seen { number: 2, seq: 200, ..Seen::default() }];
    let found = |began: u64| named(&made(&seen, &holder("claude", None), &[record("c", began, true, &[])], &at)).iter().map(|c| c.1.is_some()).collect::<Vec<_>>();
    // the contexts begin at 2000 and at 3000
    assert_eq!((found(2_001), found(2_998)), (vec![false, true, false], vec![false, false, true]));
    assert_eq!(found(2_995), [false; 3], "a busy computer wrote the line late, or the hand-over was read late");
    assert_eq!(found(2_900), [false, true, false]);
    // the same for the one that the session holds: what goes on in it is said by the session itself
    let held = |began: u64| named(&made(&seen, &holder("claude", Some("c")), &[record("c", began, true, &[])], &at)).iter().map(|c| c.1.is_some()).collect::<Vec<_>>();
    assert_eq!((held(2_995), held(2_500), held(3_001)), (vec![false; 3], vec![false, true, false], vec![false, false, true]));
}

/// The input, the output and every list of a session wait for its lock: no file is read with it.
#[test]
fn what_was_said_meanwhile_is_taken_from_the_memory_and_no_file_is_read_with_the_session_held() {
    use crate::test_shared::{world, ONE};
    let w = world(&[ONE]);
    let session = crate::core::find(&w.shared, ONE).unwrap();
    let says = |line: &str| w.with(ONE, |s| s.append(line.as_bytes().to_vec()));
    w.with(ONE, |s| { s.provider = "claude"; s.counts_on_from(Vec::new()); });
    for line in [">> hello", "[turn completed]", OLD] { says(line); }
    let read_first = || { let mut reader = Reader::new(true, false); read_on(&mut reader, &session.lock().unwrap().log_view()); reader };
    let reader = read_first();
    // more came than the memory holds (100 lines; the files hold up to 125): it is read on, and nothing is left out or read twice
    let before = read_first();
    says(OLD);
    for n in 0..105 { says(&format!("line {n}")); }
    assert!(w.with(ONE, |s| s.mem_start()) > before.last + 1);
    assert!(fixed(&session, before, &[]));
    assert_eq!(w.with(ONE, |s| s.contexts().len()), 3);
    // all that came is in the memory: the files are not asked for
    w.with(ONE, |s| s.counts_on_from(Vec::new()));
    let reader = Reader { last: w.with(ONE, |s| s.last_seq()), ..reader };
    says(OLD);
    for file in std::fs::read_dir(&w.shared.cfg.log_dir).unwrap().flatten().filter(|f| f.path().is_file()) { std::fs::remove_file(file.path()).unwrap(); }
    assert!(fixed(&session, reader, &[]));
    assert_eq!(w.with(ONE, |s| s.contexts().len()), 3);
}

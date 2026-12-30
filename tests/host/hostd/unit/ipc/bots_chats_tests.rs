//! Tests of the glue of the index of the conversations (`bots_chats.rs`): the stamps of records, what a read gives the index, the rules of a build and what a build leaves on disk. The plan of a search, the state of the
//! index, when a build is wanted and the threads are in `bots_chats_plan_tests.rs`, a child module of this one that uses its helpers.
//!
//! The conversations are in-memory ones (a table of stamps and sayings, read through closures), so that no record of this machine is read; the units and the manifest are real files of a temporary state
//! folder, made by the real `Fm`.

use super::*;
use lico_records::Said;
use std::cell::{Cell, RefCell};
use lico_os::unix::fs::symlink;
use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};
use std::time::Duration;

static N: AtomicUsize = AtomicUsize::new(0);

/// A state folder of its own under the temporary directory, removed with the value (the index in it is let go of first).
struct State(PathBuf);

impl State {
    fn new() -> State {
        let dir = std::env::temp_dir().join(format!("lico-chats-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        State(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for State {
    fn drop(&mut self) {
        lico_search::hist_corpus::forget(&self.0);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn far() -> Instant {
    Instant::now() + Duration::from_secs(60)
}

fn terms(query: &str) -> Terms {
    Terms::parse(query).unwrap()
}

/// Wait for what a thread of the host does: at most twenty seconds, looking every few milliseconds.
fn wait_until(done: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(Instant::now() < end, "the thread did not end in time");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The time the builds of these tests are made at: records written a few seconds after the epoch are old by it.
const NOW_NS: i64 = 1_000_000_000_000;

/// How a conversation answers a read: fine, with no text (big, or too long for the programs to open), busy, or written again while it was read (the answer said it was too long, or it was fine).
#[derive(Clone, Copy, PartialEq, Debug)]
enum How {
    Fine,
    Big,
    BigThenWritten,
    Long,
    Busy,
    WrittenWhileRead,
    LongThenWritten,
    /// A record over the bound of a search that was read as a stream cut into pieces: one piece for each thing said in it.
    Cut,
    CutThenWritten,
}

/// A conversation of the tests: its handle, the size and the time of its record, the time it was last written to, and what was said in it.
#[derive(Clone)]
struct Conv {
    handle: String,
    size: u64,
    mtime_ns: i64,
    at: u64,
    said: Vec<String>,
    how: How,
}

/// The conversation `k`: its record is old, and it was written to later than the ones below it.
fn conv(k: usize, said: &[&str]) -> Conv {
    Conv { handle: format!("claude:c{k}"), size: 100 + k as u64, mtime_ns: (k as i64 + 1) * 1_000_000_000, at: k as u64, said: said.iter().map(|s| s.to_string()).collect(), how: How::Fine }
}

fn stamp_of_conv(c: &Conv) -> Stamp {
    Stamp { handle: c.handle.clone(), size: c.size, mtime_ns: c.mtime_ns }
}

fn text_of(c: &Conv) -> Vec<u8> {
    lico_search::hist_corpus::doc_text(c.said.iter().map(String::as_str)).unwrap()
}

/// The text of each piece of a record that was cut: a piece for each thing said.
fn pieces_of(c: &Conv) -> Vec<Option<Vec<u8>>> {
    c.said.iter().map(|s| lico_search::hist_corpus::doc_text([s.as_str()])).collect()
}

/// The candidates of a build for the conversations, newest first as the Chats list has them.
fn candidates_of(convs: &[Conv]) -> Vec<Candidate<usize>> {
    convs.iter().enumerate().rev().map(|(k, c)| Candidate { stamp: stamp_of_conv(c), at: c.at, item: k }).collect()
}

/// Seven conversations of two sayings each: `word<k> common` and `tail<k>`.
fn seven() -> Vec<Conv> {
    (0..7).map(|k| conv(k, &[&format!("word{k} common"), &format!("tail{k}")])).collect()
}

/// The rules of a build for the tests: a unit is full at 50 bytes (three of the conversations above), a record is young for two seconds, and nothing waits.
fn tune() -> Tuning {
    Tuning { unit_bytes: 50, young_ns: 2_000_000_000, spacing_ms: 0, min_new: 2, age_secs: 100, huge_bytes: HUGE_BYTES }
}

/// A build of `convs` at `now_ns`, with the conversations read from the table; what was read, in the order it was read, is given back with the answer. `cancelled` is asked as `build_now` asks it.
fn build_with(state: &Path, tune: &Tuning, now_ns: i64, convs: &[Conv], cancelled: &dyn Fn() -> bool) -> (Result<Manifest, &'static str>, Vec<usize>) {
    let log = RefCell::new(Vec::new());
    let read = |k: &usize| {
        log.borrow_mut().push(*k);
        match convs[*k].how {
            How::Big | How::BigThenWritten => Read::Big,
            How::Long | How::LongThenWritten => Read::Long,
            How::Busy => Read::Retry,
            How::Cut | How::CutThenWritten => Read::Pieces(pieces_of(&convs[*k])),
            _ => Read::Text(text_of(&convs[*k])),
        }
    };
    let restamp = |k: &usize| {
        let mut stamp = stamp_of_conv(&convs[*k]);
        if matches!(convs[*k].how, How::WrittenWhileRead | How::LongThenWritten | How::BigThenWritten | How::CutThenWritten) {
            stamp.size += 1;
        }
        Some(stamp)
    };
    let result = build_now(state, tune, now_ns, candidates_of(convs), &read, &restamp, cancelled);
    (result, log.into_inner())
}

fn build(state: &Path, now_ns: i64, convs: &[Conv]) -> (Manifest, Vec<usize>) {
    let (result, read) = build_with(state, &tune(), now_ns, convs, &|| false);
    (result.expect("the build ended"), read)
}

fn handles(unit: &Unit) -> Vec<&str> {
    unit.docs.iter().map(|d| d.stamp.handle.as_str()).collect()
}

fn names_in(state: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(lico_search::hist_corpus::dir(state)).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

/// The nice value of the calling thread, as the kernel says it in the table of the thread (the 19th field, counted after the name in brackets, which may hold spaces). A thread made by another keeps the value of
/// the maker until it asks for another, so these tests say something when the test thread is not already at 19, as it is not under `pri-heavy` (10) or the suite (0).
fn nice_of_this_thread() -> i32 {
    let stat = std::fs::read_to_string("/proc/thread-self/stat").unwrap();
    let after = &stat[stat.rfind(')').unwrap() + 2..];
    after.split(' ').nth(16).unwrap().parse().unwrap()
}

fn set_time(path: &Path, secs: u64) {
    let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(secs)).unwrap();
}

fn item(provider: &str, id: &str, account: Option<&str>) -> ChatItem {
    ChatItem {
        provider: provider.into(),
        provider_session: id.into(),
        account: account.map(str::to_string),
        account_label: None,
        ssh_host: None,
        cwd: Some("/w".into()),
        global: false,
        title: id.into(),
        updated_at: 10,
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

fn found(texts: &[&str]) -> Found {
    Found {
        program: "claude",
        id: "x".into(),
        versions: Vec::new(),
        folder: None,
        title: None,
        said: texts.iter().map(|t| Said { user: true, text: t.to_string(), at: None }).collect(),
        left_out: 0,
        skipped: 0,
    }
}

#[test]
fn the_environment_can_make_the_rules_of_a_build_shorter_and_never_longer() {
    let env = |pairs: &'static [(&'static str, &'static str)]| Tuning::from_env(move |name| pairs.iter().find(|(k, _)| *k == name).map(|(_, v)| v.to_string()));
    let default = Tuning::default();
    assert_eq!((default.unit_bytes, default.young_ns, default.spacing_ms, default.min_new, default.age_secs), (32 << 20, 2_000_000_000, 300_000, 32, 3_600));
    assert_eq!(env(&[]), default);
    let shorter = env(&[("LICO_HIST_INDEX_UNIT_BYTES", "4096"), ("LICO_HIST_INDEX_YOUNG_MS", "0"), ("LICO_HIST_INDEX_SPACING_MS", "50"), ("LICO_HIST_INDEX_MIN_NEW", "1"), ("LICO_HIST_INDEX_AGE_SECS", "0")]);
    assert_eq!(shorter, Tuning { unit_bytes: 4096, young_ns: 0, spacing_ms: 50, min_new: 1, age_secs: 0, huge_bytes: HUGE_BYTES });
    let refused = env(&[("LICO_HIST_INDEX_UNIT_BYTES", "999999999999"), ("LICO_HIST_INDEX_YOUNG_MS", "x"), ("LICO_HIST_INDEX_SPACING_MS", "-1"), ("LICO_HIST_INDEX_MIN_NEW", "0"), ("LICO_HIST_INDEX_AGE_SECS", "99999")]);
    assert_eq!(refused, default, "a value that is longer than the default, not a number, or under the least is not used");
    assert_eq!(env(&[("LICO_HIST_INDEX_UNIT_BYTES", "1023")]).unit_bytes, default.unit_bytes, "a unit under a kibibyte is refused");
    assert_eq!(env(&[("LICO_HIST_INDEX_UNIT_BYTES", "1024")]).unit_bytes, 1024);
    assert_eq!(env(&[("LICO_HIST_INDEX_YOUNG_MS", "2001")]).young_ns, default.young_ns, "two seconds are the longest a record is young");
    assert_eq!(default.huge_bytes, 256 << 20);
    assert_eq!((env(&[("LICO_HIST_HUGE_BYTES", "1048576")]).huge_bytes, env(&[("LICO_HIST_HUGE_BYTES", "0")]).huge_bytes), (1 << 20, 0), "the budget of long records may be made shorter, or none");
    assert_eq!(env(&[("LICO_HIST_HUGE_BYTES", "268435457")]).huge_bytes, default.huge_bytes, "and never longer");
}

#[test]
fn a_note_says_in_one_line_how_the_index_stood() {
    let note = |covered, uncovered, unread| Note { state: "fresh", ready: true, covered, uncovered, unread, unusable: 0, late: 0, failed: None };
    assert_eq!(Note { state: "none", ready: false, ..note(0, 3, 0) }.words(), "none (no conversation of this folder is in it)");
    assert_eq!(note(120, 0, 117).words(), "fresh (120 conversations in it, 117 of them not read, 0 not in it)");
    assert_eq!(Note { state: "partial", ..note(5, 2, 1) }.words(), "partial (5 conversations in it, 1 of them not read, 2 not in it)");
    let worst = Note { unusable: 2, late: 1, failed: Some("settings_failed"), ..note(5, 0, 0) };
    assert_eq!(worst.words(), "fresh (5 conversations in it, 0 of them not read, 0 not in it); 2 of its parts could not be used; 1 of its parts were not reached in time; the last build ended with settings_failed");
}

#[test]
fn a_conversation_is_named_by_its_program_and_id_and_by_its_account_when_an_account_of_lico_holds_it() {
    assert_eq!(handle_of(&item("claude", "abc", None)), "claude:abc");
    assert_eq!(handle_of(&item("claude", "abc", Some("acc-1"))), "claude:abc@acc-1");
    assert_eq!(handle_of(&item("claude", "abc", Some(crate::native::CLAUDE_ID))), "claude:abc", "the program's own home is no account");
    assert_eq!(handle_of(&item("codex", "x1", Some(crate::native::CODEX_ID))), "codex:x1");
}

#[test]
fn a_conversation_of_another_machine_or_a_deleted_card_is_not_one_a_bot_reads() {
    let here = item("claude", "a", None);
    assert!(readable(&here));
    assert!(!readable(&ChatItem { ssh_host: Some("box".into()), ..here.clone() }), "reached over ssh: it is of another machine");
    assert!(!readable(&ChatItem { deleted: true, ..here.clone() }), "a deleted card has no record of its own to read");
}

#[test]
fn the_stamp_of_a_record_is_the_size_and_time_of_its_file_and_of_an_agy_store_its_log_too() {
    let state = State::new();
    let dir = state.path();
    let file = dir.join("a.jsonl");
    std::fs::write(&file, b"12345").unwrap();
    set_time(&file, 1_700_000_000);
    assert_eq!(file_pair(&file), Some((5, 1_700_000_000_000_000_000)));
    assert_eq!(file_pair(&dir.join("missing")), None);
    assert_eq!(file_pair(dir), None, "a folder is no record");
    symlink(&file, dir.join("link")).unwrap();
    assert_eq!(file_pair(&dir.join("link")), None, "a link is no record");

    let store = dir.join("s.db");
    assert_eq!(store_pair(&store), None, "no store, no stamp");
    std::fs::write(&store, b"abcd").unwrap();
    set_time(&store, 1_700_000_100);
    assert_eq!(store_pair(&store), Some((4, 1_700_000_100_000_000_000)), "a store with no log is the store alone");
    let log = dir.join("s.db-wal");
    std::fs::write(&log, b"xyz").unwrap();
    set_time(&log, 1_700_000_200);
    assert_eq!(store_pair(&store), Some((7, 1_700_000_200_000_000_000)), "the sizes are added and the later time is the time");
    set_time(&log, 1_699_999_999);
    assert_eq!(store_pair(&store), Some((7, 1_700_000_100_000_000_000)), "the later time is the store's when the log is older");
    std::fs::remove_file(&store).unwrap();
    assert_eq!(store_pair(&store), None, "a log with no store is no record");
}

#[test]
fn a_conversation_has_a_stamp_only_when_it_is_held_in_a_folder_has_a_record_here_and_a_handle_a_manifest_can_hold() {
    let world = crate::test_shared::world(&[]);
    let state = State::new();
    let file = state.path().join("r.jsonl");
    std::fs::write(&file, b"{}").unwrap();
    let held = ChatItem { file: Some(file), ..item("claude", "abc", None) };
    let got = stamp_of(&world.shared, &held).expect("a record, a folder and a plain handle");
    assert_eq!((got.handle.as_str(), got.size), ("claude:abc", 2));
    assert!(stamp_of(&world.shared, &ChatItem { cwd: None, ..held.clone() }).is_none(), "held in no folder: no Bot reads it");
    assert!(stamp_of(&world.shared, &ChatItem { file: None, ..held.clone() }).is_none(), "no record on this machine");
    assert!(stamp_of(&world.shared, &ChatItem { provider_session: "a b".into(), ..held.clone() }).is_none(), "a handle with a blank is not one a manifest holds");
    let agy = ChatItem { provider: "agy".into(), provider_session: "no-such-conversation-in-this-test".into(), file: None, ..held };
    assert!(stamp_of(&world.shared, &agy).is_none(), "an agy conversation whose store is not there");
}

#[test]
fn what_a_read_gives_the_index_is_the_text_none_or_a_retry() {
    assert_eq!(index_read(Ok(found(&["Alpha BETA", "gamma"]))), Read::Text(b"alpha beta\ngamma\n".to_vec()), "folded, one saying to a line");
    assert_eq!(index_read(Ok(found(&[]))), Read::Text(Vec::new()));
    let long = "x".repeat(lico_search::hist_corpus::DOC_BYTES + 1);
    assert_eq!(index_read(Ok(found(&[long.as_str()]))), Read::Big, "a text over the bound of a document has none");
    assert_eq!(index_read(Err(Refusal::Empty)), Read::Text(Vec::new()), "nothing was said: no word can be in it");
    assert_eq!(index_read(Err(Refusal::Busy)), Read::Retry);
    assert_eq!(index_read(Err(Refusal::TooLarge)), Read::Long, "the program refuses a record that long: a search is told so, and does not try it");
    let refused = [
        Refusal::NotFound,
        Refusal::Ambiguous,
        Refusal::Unreadable,
        Refusal::Compressed,
        Refusal::UnknownVersion { program: "claude", version: "9".into() },
        Refusal::Layout { program: "agy", what: "steps" },
    ];
    for why in refused {
        assert_eq!(index_read(Err(why.clone())), Read::Big, "{why:?}: never ruled out");
    }
}

#[test]
fn a_first_build_puts_the_conversations_in_units_oldest_first_and_the_last_unit_stays_open() {
    let state = State::new();
    let convs = seven();
    let (manifest, read) = build(state.path(), NOW_NS, &convs);
    assert_eq!(read, [0, 1, 2, 3, 4, 5, 6], "each conversation is read once, oldest first");
    assert_eq!(manifest.units.iter().map(|u| u.sealed).collect::<Vec<_>>(), [true, true, false]);
    assert_eq!(handles(&manifest.units[0]), ["claude:c0", "claude:c1", "claude:c2"]);
    assert_eq!(handles(&manifest.units[1]), ["claude:c3", "claude:c4", "claude:c5"]);
    assert_eq!(handles(&manifest.units[2]), ["claude:c6"]);
    assert_eq!((manifest.left, manifest.built), (0, NOW_NS as u64 / 1_000_000_000));
    assert_eq!(manifest.units.iter().map(|u| u.name.clone()).collect::<Vec<_>>(), [format!("u{:x}k0.fm", NOW_NS), format!("u{:x}k1.fm", NOW_NS), format!("u{:x}k2.fm", NOW_NS)]);
    assert_eq!(lico_search::hist_corpus::load(state.path()), Some(manifest.clone()), "what is on disk is what the build gave");
    let mut expected: Vec<String> = manifest.units.iter().map(|u| u.name.clone()).collect();
    expected.extend(["manifest".to_string(), "open.txt".to_string()]);
    expected.sort();
    assert_eq!(names_in(state.path()), expected);
    let stamps: Vec<Stamp> = convs.iter().map(stamp_of_conv).collect();
    assert!(lico_search::hist_corpus::cover(&manifest, &stamps).iter().all(Option::is_some), "every conversation is held");
}

#[test]
fn a_second_build_with_nothing_new_changes_no_unit_and_reads_nothing() {
    let state = State::new();
    let convs = seven();
    let (first, _) = build(state.path(), NOW_NS, &convs);
    let (second, read) = build(state.path(), NOW_NS + 7_200_000_000_000, &convs);
    assert!(read.is_empty(), "nothing is read: {read:?}");
    assert_eq!(second.units, first.units, "the units are the ones there were");
    assert_eq!((second.left, second.built), (0, NOW_NS as u64 / 1_000_000_000 + 7_200));
    assert_eq!(lico_search::hist_corpus::load(state.path()), Some(second));
}

#[test]
fn a_new_conversation_is_read_once_and_the_open_unit_is_made_again_from_its_side_file() {
    let state = State::new();
    let mut convs = seven();
    let (first, _) = build(state.path(), NOW_NS, &convs);
    convs.push(conv(7, &["word7 common", "tail7"]));
    let later = NOW_NS + 1_000_000_000;
    let (second, read) = build(state.path(), later, &convs);
    assert_eq!(read, [7], "the one that is new; the open unit's own conversation is not read again");
    assert_eq!(second.units[..2], first.units[..2], "a sealed unit never changes");
    assert_eq!(handles(&second.units[2]), ["claude:c6", "claude:c7"]);
    assert!(!second.units[2].sealed);
    assert_eq!(second.units[2].name, format!("u{:x}k0.fm", later));
    assert!(lico_search::hist_corpus::dir(state.path()).join(&first.units[2].name).exists(), "the open unit of the manifest before stays until the next build begins: a search may be using it");
    let (third, read) = build(state.path(), later + 1_000_000_000, &convs);
    assert!(read.is_empty());
    assert_eq!(third.units, second.units);
    assert!(!lico_search::hist_corpus::dir(state.path()).join(&first.units[2].name).exists(), "the next build sweeps it");
}

#[test]
fn a_conversation_that_was_written_again_is_entered_again_and_its_old_entry_is_never_the_one_asked_for() {
    let state = State::new();
    let mut convs = seven();
    let (first, _) = build(state.path(), NOW_NS, &convs);
    let old = stamp_of_conv(&convs[1]);
    convs[1].size += 1;
    convs[1].mtime_ns += 5_000_000_000;
    convs[1].said = vec!["fresh words".into()];
    let (second, read) = build(state.path(), NOW_NS + 10_000_000_000, &convs);
    assert_eq!(read, [1], "only the one that was written");
    assert_eq!(second.units[..2], first.units[..2], "the sealed unit that holds its old entry is not touched");
    assert_eq!(handles(&second.units[2]), ["claude:c1", "claude:c6"], "the new entry is in the open unit with the one that was there");
    let now = stamp_of_conv(&convs[1]);
    assert_eq!(lico_search::hist_corpus::cover(&second, &[now.clone(), old.clone()]), [Some((2, 0)), Some((0, 1))], "each stamp finds its own entry");

    let mine: Vec<usize> = (0..7).collect();
    let all: Vec<Option<Stamp>> = convs.iter().map(|c| Some(stamp_of_conv(c))).collect();
    let by_old_words = plan(state.path(), &all, &mine, &terms("word1"), far(), &tune(), 0);
    assert_eq!(by_old_words.ways[1], Way::Skip, "the words it had are not in the entry it has now");
    let by_new_words = plan(state.path(), &all, &mine, &terms("fresh words"), far(), &tune(), 0);
    assert_eq!(by_new_words.ways[1], Way::Deep);
}

#[test]
fn a_record_that_is_young_busy_or_written_while_it_was_read_is_left_for_the_next_build_and_counted() {
    let state = State::new();
    let mut convs: Vec<Conv> = (0..7).map(|k| conv(k, &[&format!("word{k}")])).collect();
    convs[1].mtime_ns = NOW_NS - 1_000_000_000;
    convs[2].how = How::Busy;
    convs[3].how = How::WrittenWhileRead;
    convs[5].how = How::BigThenWritten;
    convs[6].mtime_ns = NOW_NS - 2_000_000_000; // exactly as old as a record must be to be read
    let (first, read) = build(state.path(), NOW_NS, &convs);
    assert_eq!(read, [0, 2, 3, 4, 5, 6], "the young one is not read at all, and the one that is exactly as old as a record must be is");
    assert_eq!(first.units.iter().flat_map(handles).collect::<Vec<_>>(), ["claude:c0", "claude:c4", "claude:c6"], "whatever a record answered, one that was written while it was read is not put in");
    assert_eq!(first.left, 4);

    convs[2].how = How::Fine;
    convs[3].how = How::Fine;
    convs[5].how = How::Fine;
    let (second, read) = build(state.path(), NOW_NS + 10_000_000_000, &convs);
    assert_eq!(read, [1, 2, 3, 5], "the ones that were left out are read now, and the others are not");
    assert_eq!(second.units.iter().map(|u| u.docs.len()).sum::<usize>(), 7);
    assert_eq!(second.left, 0);
}

#[test]
fn conversations_written_at_the_same_time_are_put_in_the_units_in_the_order_of_their_names() {
    let state = State::new();
    let mut convs: Vec<Conv> = (0..3).map(|k| conv(k, &[&format!("word{k}")])).collect();
    for c in &mut convs {
        c.at = 7;
    }
    let (manifest, read) = build(state.path(), NOW_NS, &convs);
    assert_eq!(read, [0, 1, 2], "the list gives the newest first and these are of one time: the order of the build is not the order of the list");
    assert_eq!(manifest.units.iter().flat_map(handles).collect::<Vec<_>>(), ["claude:c0", "claude:c1", "claude:c2"]);
}

#[test]
fn a_conversation_with_no_text_is_in_the_table_and_is_never_ruled_out() {
    let state = State::new();
    let mut convs = vec![conv(0, &["alpha"]), conv(1, &["whatever"]), conv(2, &["beta"])];
    convs[1].how = How::Big;
    let (manifest, _) = build(state.path(), NOW_NS, &convs);
    assert_eq!(manifest.units[0].docs.iter().map(|d| d.kind).collect::<Vec<_>>(), [Kind::Text, Kind::Big, Kind::Text]);
    let all: Vec<Option<Stamp>> = convs.iter().map(|c| Some(stamp_of_conv(c))).collect();
    let mine = [0, 1, 2];
    assert_eq!(plan(state.path(), &all, &mine, &terms("alpha"), far(), &tune(), 0).ways, [Way::Deep, Way::Plain, Way::Skip]);
    assert_eq!(plan(state.path(), &all, &mine, &terms("nowhere"), far(), &tune(), 0).ways, [Way::Skip, Way::Plain, Way::Skip], "a word that is in no text leaves only the one with none");
}

#[test]
fn a_record_the_programs_refuse_as_too_long_is_in_the_table_as_long_and_the_plan_says_so_until_it_is_written_again() {
    let state = State::new();
    let mut convs = vec![conv(0, &["alpha"]), conv(1, &["whatever"]), conv(2, &["beta"]), conv(3, &["gamma"]), conv(4, &["delta"])];
    convs[1].how = How::Long;
    convs[3].how = How::LongThenWritten;
    let (manifest, _) = build(state.path(), NOW_NS, &convs);
    let kinds: Vec<Kind> = manifest.units.iter().flat_map(|u| u.docs.iter().map(|d| d.kind)).collect();
    assert_eq!((kinds, manifest.left), (vec![Kind::Text, Kind::Long, Kind::Text, Kind::Text], 1), "a record written while it was read is left for the next build, whatever it answered");
    let mut all: Vec<Option<Stamp>> = convs.iter().map(|c| Some(stamp_of_conv(c))).collect();
    let mine = [0, 1, 2, 3, 4];
    assert_eq!(plan(state.path(), &all, &mine, &terms("alpha"), far(), &tune(), 0).ways, [Way::Deep, Way::Long, Way::Skip, Way::Plain, Way::Skip]);
    assert_eq!(plan(state.path(), &all, &mine, &terms("nowhere"), far(), &tune(), 0).ways, [Way::Skip, Way::Long, Way::Skip, Way::Plain, Way::Skip], "a long one is not ruled out, and it is not read");
    all[1].as_mut().unwrap().size += 1; // the record was written again: what the index knows of it is old, and it may be short now
    assert_eq!(plan(state.path(), &all, &mine, &terms("alpha"), far(), &tune(), 0).ways[1], Way::Plain);
}

#[test]
fn a_record_over_the_bound_is_read_by_the_index_as_pieces_once_and_by_nothing_else_is_it_cut() {
    let asked = RefCell::new(Vec::new());
    let cut = Cell::new(0);
    let by = |first: Result<Found, Refusal>, pieces: Result<Vec<Option<Vec<u8>>>, Refusal>| {
        asked.borrow_mut().clear();
        cut.set(0);
        let got = read_in_two_stages(
            |file_max| {
                asked.borrow_mut().push(file_max);
                first.clone()
            },
            || {
                cut.set(cut.get() + 1);
                pieces.clone()
            },
        );
        (got, asked.borrow().clone(), cut.get())
    };
    let two = || Ok(vec![Some(b"beta gamma\n".to_vec()), None, Some(Vec::new())]);
    assert_eq!(by(Ok(found(&["Alpha"])), Err(Refusal::NotFound)), (Read::Text(b"alpha\n".to_vec()), vec![SEARCH_FILE], 0), "a record a search opens is read once, as before, and is not cut");
    assert_eq!(by(Err(Refusal::Busy), two()), (Read::Retry, vec![SEARCH_FILE], 0));
    assert_eq!(by(Err(Refusal::NotFound), two()), (Read::Big, vec![SEARCH_FILE], 0), "a refusal that is not the size is not cut");
    assert_eq!(by(Err(Refusal::TooLarge), two()), (Read::Pieces(vec![Some(b"beta gamma\n".to_vec()), None, Some(Vec::new())]), vec![SEARCH_FILE], 1), "the text of each piece as the stream gave it: one with none, and one that said nothing");
    assert_eq!(by(Err(Refusal::TooLarge), Err(Refusal::Busy)), (Read::Retry, vec![SEARCH_FILE], 1), "a record that is being written is left for the next build");
    for why in [Refusal::TooLarge, Refusal::NotFound, Refusal::Unreadable, Refusal::Compressed] {
        assert_eq!(by(Err(Refusal::TooLarge), Err(why.clone())).0, Read::Long, "{why:?}: no search tries a record that the stream could not read");
    }
    assert!(BIG_FILE > SEARCH_FILE && BIG_FILE == lico_records::MAX_RECORD, "the stream is bound by the programs' own readers");
}

#[test]
fn a_record_cut_in_pieces_is_in_the_table_with_the_text_of_each_piece_is_carried_by_the_open_unit_and_is_left_when_written_while_it_was_read() {
    let state = State::new();
    let mut convs = vec![conv(0, &["alpha"]), conv(1, &["beta gamma", "zeta"]), conv(2, &["delta"]), conv(3, &["epsilon"])];
    convs[1].how = How::Cut;
    convs[3].how = How::CutThenWritten;
    let (manifest, read) = build(state.path(), NOW_NS, &convs);
    let kinds: Vec<Kind> = manifest.units.iter().flat_map(|u| u.docs.iter().map(|d| d.kind)).collect();
    let piece = |k, of| Kind::Piece { k, of, text: true };
    assert_eq!((kinds, manifest.left, read.len()), (vec![Kind::Text, piece(0, 2), piece(1, 2), Kind::Text], 1, 4), "a record written while it was read is left for the next build, whatever it answered");
    let (again, read) = build(state.path(), NOW_NS + 1_000_000_000, &convs[..3]);
    assert!(read.is_empty(), "nothing is read again: the text of each piece is in the side file of the open unit, as the text of any other is");
    assert_eq!(again.units.iter().flat_map(|u| u.docs.iter().map(|d| d.kind)).collect::<Vec<_>>(), [Kind::Text, piece(0, 2), piece(1, 2), Kind::Text]);
    let texts = lico_search::hist_corpus::read_open_text(&lico_search::hist_corpus::dir(state.path()), again.units.last().unwrap()).unwrap();
    assert!(texts.iter().any(|t| t.as_slice() == b"beta gamma\n") && texts.iter().any(|t| t.as_slice() == b"zeta\n"), "{texts:?}");
    let all: Vec<Option<Stamp>> = convs[..3].iter().map(|c| Some(stamp_of_conv(c))).collect();
    let mine = [0, 1, 2];
    let ways = |query: &str| plan(state.path(), &all, &mine, &terms(query), far(), &tune(), 0).ways;
    assert_eq!(ways("alpha"), [Way::Deep, Way::Skip, Way::Skip], "the words are not in a piece of the cut record: it is ruled out as any other is");
    assert_eq!(ways("beta"), [Way::Skip, Way::Huge { pieces: 0b01, left: 0 }, Way::Skip], "named by the words: a search reads the piece that holds them, as a stream");
    assert_eq!(ways("zeta"), [Way::Skip, Way::Huge { pieces: 0b10, left: 0 }, Way::Skip], "and the other piece for the other word");
    assert_eq!(ways("beta zeta"), [Way::Skip; 3], "no one piece holds both, so no one saying does: the record is ruled out, as the judge would find");
}

#[test]
fn a_sealed_unit_that_was_damaged_is_made_again_by_reading_its_conversations() {
    let state = State::new();
    let convs = seven();
    let (first, _) = build(state.path(), NOW_NS, &convs);
    std::fs::write(lico_search::hist_corpus::dir(state.path()).join(&first.units[0].name), b"garbage").unwrap();
    let (second, read) = build(state.path(), NOW_NS + 10_000_000_000, &convs);
    assert_eq!(read, [0, 1, 2], "the conversations of the damaged unit are read again, no others");
    assert_eq!(second.units[0], first.units[1], "the unit that was whole is kept");
    assert_eq!(second.units.iter().map(|u| u.sealed).collect::<Vec<_>>(), [true, true, false]);
    let stamps: Vec<Stamp> = convs.iter().map(stamp_of_conv).collect();
    assert!(lico_search::hist_corpus::cover(&second, &stamps).iter().all(Option::is_some));
    assert!(second.units.iter().all(|u| lico_search::hist_corpus::usable(state.path(), u)), "and every unit of it is whole");
}

#[test]
fn an_open_unit_whose_side_file_is_lost_is_made_again_by_reading_its_conversations() {
    let state = State::new();
    let convs = seven();
    let (first, _) = build(state.path(), NOW_NS, &convs);
    std::fs::remove_file(lico_search::hist_corpus::dir(state.path()).join("open.txt")).unwrap();
    let (second, read) = build(state.path(), NOW_NS + 10_000_000_000, &convs);
    assert_eq!(read, [6], "the conversation of the open unit is read again, no others");
    assert_eq!(second.units[..2], first.units[..2], "the sealed units are kept");
    assert_eq!(handles(&second.units[2]), ["claude:c6"]);
    assert!(second.units.iter().all(|u| lico_search::hist_corpus::usable(state.path(), u)));
}

#[test]
fn a_conversation_that_is_gone_from_the_list_is_not_kept_in_the_open_unit_when_it_is_made_again() {
    let state = State::new();
    let mut convs: Vec<Conv> = (0..8).map(|k| conv(k, &[&format!("word{k} common"), &format!("tail{k}")])).collect();
    let (first, _) = build(state.path(), NOW_NS, &convs);
    assert_eq!(first.units.len(), 3, "two sealed units and the open one");
    assert_eq!(handles(&first.units[2]), ["claude:c6", "claude:c7"]);
    convs.remove(6); // gone from the list, and nothing is new
    let (second, read) = build(state.path(), NOW_NS + 1_000_000_000, &convs);
    assert!(read.is_empty(), "nothing is new, and the text of the one that stays is in the side file");
    assert_eq!(second.units[..2], first.units[..2], "the sealed units are kept");
    assert_eq!(handles(&second.units[2]), ["claude:c7"], "the open unit is made again without the one that is gone");
    convs.remove(6); // and the other one
    let (third, read) = build(state.path(), NOW_NS + 2_000_000_000, &convs);
    assert!(read.is_empty());
    assert_eq!(third.units, first.units[..2], "no conversation is left for the open unit: there is none, and a unit of no conversation is not made");
}

#[test]
fn a_conversation_with_no_text_keeps_its_kind_when_the_open_unit_is_made_again() {
    let state = State::new();
    let mut convs = vec![conv(0, &["alpha"]), conv(1, &["whatever"]), conv(2, &["other"]), conv(3, &["beta"])];
    convs[1].how = How::Big;
    convs[2].how = How::Long;
    let (first, _) = build(state.path(), NOW_NS, &convs);
    assert_eq!((first.units.len(), first.units[0].sealed), (1, false), "the four are in the open unit");
    convs.push(conv(4, &["gamma"]));
    let (second, read) = build(state.path(), NOW_NS + 1_000_000_000, &convs);
    assert_eq!(read, [4], "only the new one is read: the others come from the side file of the open unit");
    assert_eq!(second.units[0].docs.iter().map(|d| d.kind).collect::<Vec<_>>(), [Kind::Text, Kind::Big, Kind::Long, Kind::Text, Kind::Text]);
}

#[test]
fn a_build_that_is_cancelled_changes_nothing_a_search_sees() {
    let mut convs = seven();
    let state = State::new();
    let calls = Cell::new(0usize);
    let (result, _) = build_with(state.path(), &tune(), NOW_NS, &convs, &|| {
        calls.set(calls.get() + 1);
        calls.get() == 4
    });
    assert_eq!(result, Err("cancelled"), "asked before the fourth conversation");
    assert_eq!(lico_search::hist_corpus::load(state.path()), None, "no manifest was written: what the units hold is not there for a search");

    // How often a second build asks (before each unit of the manifest, each conversation and the manifest), counted on a folder of its own.
    let counted = State::new();
    build(counted.path(), NOW_NS, &convs);
    convs.push(conv(7, &["word7"]));
    let asks = Cell::new(0usize);
    let (result, _) = build_with(counted.path(), &tune(), NOW_NS + 1_000_000_000, &convs, &|| {
        asks.set(asks.get() + 1);
        false
    });
    assert!(result.is_ok());
    assert_eq!(asks.get(), 6, "asked before each of the 3 units of the manifest, before each of the 2 conversations to put in (the new one and the one of the open unit, which is made again) and before the manifest is written");

    // The same build cancelled at its last ask, which is before the manifest is written: the manifest of before stays.
    let (before, _) = build(state.path(), NOW_NS, &seven());
    let calls = Cell::new(0usize);
    let (result, _) = build_with(state.path(), &tune(), NOW_NS + 1_000_000_000, &convs, &|| {
        calls.set(calls.get() + 1);
        calls.get() == asks.get()
    });
    assert_eq!(result, Err("cancelled"));
    assert_eq!(lico_search::hist_corpus::load(state.path()), Some(before));
}

#[test]
fn a_state_folder_that_cannot_hold_the_index_ends_the_build_with_a_code() {
    let state = State::new();
    std::fs::write(lico_search::hist_corpus::dir(state.path()), b"a file where the folder of the index should be").unwrap();
    let (result, read) = build_with(state.path(), &tune(), NOW_NS, &seven(), &|| false);
    assert_eq!(result, Err("settings_failed"));
    assert!(read.is_empty());
}

#[test]
fn the_candidates_of_a_build_are_the_conversations_that_have_a_stamp_in_the_order_of_the_list() {
    let items = vec![ChatItem { updated_at: 30, ..item("claude", "a", None) }, item("claude", "b", None), ChatItem { updated_at: 10, ..item("codex", "c", Some("acc")) }];
    let stamps = vec![Some(Stamp { handle: "claude:a".into(), size: 1, mtime_ns: 2 }), None, Some(Stamp { handle: "codex:c@acc".into(), size: 3, mtime_ns: 4 })];
    let got = candidates(&items, &stamps);
    let seen: Vec<(&str, u64, &str)> = got.iter().map(|c| (c.stamp.handle.as_str(), c.at, c.item.provider_session.as_str())).collect();
    assert_eq!(seen, [("claude:a", 30, "a"), ("codex:c@acc", 10, "c")]);
}

#[test]
fn a_legacy_v3_index_reuses_clean_sealed_units_and_rereads_cached_big_and_long_entries() {
    let state = State::new();
    let mut convs = vec![
        conv(0, &["word0 common", "tail0"]),
        conv(1, &["word1 common", "tail1"]),
        conv(2, &["word2 common", "tail2"]),
        conv(3, &["word3 common", "tail3"]),
        conv(4, &["word4 common", "tail4"]),
    ];
    convs[3].how = How::Big;
    convs[4].how = How::Long;
    let (first, _) = build(state.path(), NOW_NS, &convs);
    assert_eq!(first.units.len(), 2, "one sealed unit (0..=2) and one open unit (3..=4)");
    assert!(first.units[0].sealed && !first.units[1].sealed);
    // Downgrade the manifest header on disk to legacy v3 to simulate an upgrade from the old allow-list build.
    let mpath = lico_search::hist_corpus::dir(state.path()).join("manifest");
    let v3 = std::fs::read_to_string(&mpath).unwrap().replace("lico-hist-index 4", "lico-hist-index 3");
    std::fs::write(&mpath, v3).unwrap();
    // Under the new rules, convs[3] and convs[4] are now readable!
    convs[3].how = How::Fine;
    convs[4].how = How::Cut;
    let all: Vec<Option<Stamp>> = convs.iter().map(|c| Some(stamp_of_conv(c))).collect();
    let p = plan(state.path(), &all, &[0, 1, 2, 3, 4], &terms("word0"), far(), &tune(), NOW_NS as u64 / 1_000_000);
    assert!(p.build && p.note.ready && p.note.covered == 3 && p.note.uncovered == 2, "v3 t entries stay usable while b/l are uncovered and trigger rebuild: {:?}", p.note);

    let (upgraded, read) = build(state.path(), NOW_NS + 1_000_000_000, &convs);
    assert_eq!(read, [3, 4], "clean sealed unit 0..=2 was reused without re-reading; only old b/l entries were re-read");
    assert_eq!(upgraded.units[0], first.units[0]);
    let kinds: Vec<Kind> = upgraded.units[1].docs.iter().map(|d| d.kind).collect();
    assert!(kinds.iter().all(|k| !matches!(k, Kind::Big | Kind::Long)), "b/l entries are now indexed: {kinds:?}");
    assert_eq!(lico_search::hist_corpus::load(state.path()), Some(upgraded), "upgraded manifest is written in v4 format");
}

#[path = "bots_chats_plan_tests.rs"]
mod plan;

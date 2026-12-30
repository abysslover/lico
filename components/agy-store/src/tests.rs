//! The tests of the reader of `agy`'s store (`M25-P26`). The fixtures are made with the real SQLite library by `make-agy-fixtures` (a file of small pages, so that the table is a
//! tree of several levels and some steps overflow, and what was said in it, written down when it was made): the reader, which has no SQLite library of its own, is held to what the real
//! one wrote. The damaged files are that file with a byte changed.

use lico_os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::proto;
use super::sqlite::{record, varint, Db, MAX_PAYLOAD};
use super::testing::{OTHER, PAGED, PAGED_SAID};
use super::*;

/// A folder under the temporary directory that goes with the test, removed when it is dropped.
pub(super) struct Scratch(pub PathBuf);

impl Scratch {
    pub(super) fn new(tag: &str) -> Scratch {
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!("lico-agy-store-{tag}-{}-{}", std::process::id(), COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::create_dir_all(&path).unwrap();
        Scratch(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(super) const BIG: Limits = Limits { said: 10_000, bytes: usize::MAX, rows: 100_000 };

pub(super) fn put(scratch: &Scratch, name: &str, bytes: &[u8]) -> PathBuf {
    let path = scratch.0.join(name);
    std::fs::write(&path, bytes).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    path
}

/// What was said in the fixture, oldest first, as the maker of the fixtures (`make-agy-fixtures`) wrote it down.
pub(super) fn expected() -> Vec<Said> {
    let v: serde_json::Value = serde_json::from_str(PAGED_SAID).unwrap();
    v["said"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| Said { idx: s["idx"].as_i64().unwrap(), user: s["user"].as_bool().unwrap(), at: s["at"].as_i64().unwrap(), text: s["text"].as_str().unwrap().to_string(), cut: false })
        .collect()
}

#[test]
fn everything_said_in_the_store_is_read_in_order_and_what_a_tool_or_the_thinking_said_is_not() {
    let scratch = Scratch::new("agy-store-all");
    let page = read_page(&put(&scratch, "a.db", PAGED), None, BIG).unwrap();
    let want = expected();
    assert_eq!(want.len(), 120);
    assert_eq!(page.said, want); // the words of the person, the answer as the program renders it where it does, the time, the number of the step
    assert_eq!(page.next_before, None);
    assert!(page.said.iter().all(|s| !s.text.contains("THINKING") && !s.text.contains("TOOL-")));
    assert!(page.said.iter().any(|s| !s.user && s.text.starts_with("rendered ")) && page.said.iter().all(|s| !s.user || s.text.starts_with("질문")));
}

#[test]
fn the_pages_from_the_newest_down_give_every_saying_once_and_in_order_and_the_last_says_nothing_is_above() {
    let scratch = Scratch::new("agy-store-pages");
    let path = put(&scratch, "a.db", PAGED);
    let want = expected();
    let (mut got, mut before, mut pages) = (Vec::new(), None, 0);
    loop {
        let page = read_page(&path, before, Limits { said: 7, bytes: usize::MAX, rows: 100_000 }).unwrap();
        assert!(page.said.len() <= 7);
        got.splice(0..0, page.said.clone()); // a page above goes before what was read
        pages += 1;
        match page.next_before {
            Some(b) => {
                assert!(before.map_or(true, |p| b < p), "a page above must start below the one under it");
                before = Some(b);
            }
            None => break,
        }
    }
    assert_eq!(got, want);
    assert_eq!(pages, 120_usize.div_ceil(7));
}

#[test]
fn a_page_stops_at_its_number_of_sayings_its_bytes_or_its_steps_and_says_where_the_page_above_starts() {
    let scratch = Scratch::new("agy-store-limits");
    let path = put(&scratch, "a.db", PAGED);
    let want = expected();
    let by_count = read_page(&path, None, Limits { said: 3, ..BIG }).unwrap();
    assert_eq!(by_count.said, want[117..]);
    let above = read_page(&path, by_count.next_before, Limits { said: 3, ..BIG }).unwrap();
    assert_eq!(above.said, want[114..117]); // the page above starts exactly where the one under it stopped
    let by_bytes = read_page(&path, None, Limits { bytes: 1, ..BIG }).unwrap();
    assert_eq!(by_bytes.said.len(), 1); // one saying is always taken: a page of nothing would never move
    assert!(by_bytes.next_before.is_some());
    let by_rows = read_page(&path, None, Limits { rows: 2, ..BIG }).unwrap();
    assert!(by_rows.said.len() <= 2 && by_rows.next_before.is_some());
    // a page that starts below the first step is empty, and a number below any step reads nothing
    let none = read_page(&path, Some(0), BIG).unwrap();
    assert_eq!((none.said.len(), none.next_before), (0, None));
}

#[test]
fn a_step_with_no_time_says_zero_and_an_answer_with_no_text_says_nothing() {
    let scratch = Scratch::new("agy-store-edge");
    let page = read_page(&put(&scratch, "a.db", PAGED), None, Limits { said: 1, ..BIG }).unwrap();
    assert_eq!((page.said[0].text.as_str(), page.said[0].at, page.said[0].user), ("no time here", 0, false)); // the last step of all has no text and the one before has no time
}

#[test]
fn the_newest_page_reads_a_few_pages_of_the_file_and_not_the_file() {
    let scratch = Scratch::new("agy-store-cost");
    let path = put(&scratch, "a.db", PAGED);
    let total = (std::fs::metadata(&path).unwrap().len() / 512) as usize;
    let db = Db::open(open(&path, true).unwrap().file).unwrap();
    let page = page_of(&db, None, Limits { said: 5, ..BIG }).unwrap();
    assert_eq!(page.said.len(), 5);
    assert!(db.reads.get() * 8 < total, "read {} of {} pages", db.reads.get(), total);
    // and the page above reads about as much, from wherever the page ends
    let before = db.reads.get();
    let above = page_of(&db, page.next_before, Limits { said: 5, ..BIG }).unwrap();
    assert_eq!(above.said.len(), 5);
    assert!(db.reads.get() - before < before + 20);
}

#[test]
fn a_row_longer_than_the_bound_is_not_read_in_full_and_a_row_that_overflows_is_put_together() {
    let scratch = Scratch::new("agy-store-overflow");
    let db = Db::open(open(&put(&scratch, "a.db", PAGED), true).unwrap().file).unwrap();
    let (root, _) = db.table("steps").unwrap();
    let mut longest = None;
    db.rows_before(root, i64::MAX, &mut |row| {
        if longest.as_ref().map_or(true, |l: &sqlite::Row| row.total > l.total) {
            longest = Some(row);
        }
        Ok(true)
    })
    .unwrap();
    let row = longest.unwrap();
    assert!(row.total > 1000 && row.local.len() < row.total, "the fixture holds a step that overflows"); // 512-byte pages
    assert_eq!(db.payload(&row, 100).unwrap(), None);
    let whole = db.payload(&row, MAX_PAYLOAD).unwrap().unwrap();
    assert_eq!(whole.len(), row.total);
    assert!(record(&whole).is_some_and(|r| r.columns() == 11 && r.is_null(0))); // the number of the step is the rowid, the column holds NULL
}

#[test]
fn a_file_that_is_not_sqlite_or_not_utf8_or_of_a_page_size_that_cannot_be_is_refused_by_name() {
    let scratch = Scratch::new("agy-store-refused");
    let try_with = |name: &str, change: &dyn Fn(&mut Vec<u8>)| {
        let mut bytes = PAGED.to_vec();
        change(&mut bytes);
        read_page(&put(&scratch, name, &bytes), None, BIG).unwrap_err()
    };
    assert_eq!(try_with("magic.db", &|b| b[0] = b'X'), Refused("not_sqlite"));
    assert_eq!(try_with("enc.db", &|b| b[59] = 2), Refused("encoding")); // UTF-16: its text is not read
    assert_eq!(try_with("size.db", &|b| (b[16], b[17]) = (3, 0xE8)), Refused("page_size")); // 1000 is no power of two
    assert_eq!(try_with("empty.db", &|b| b.clear()), Refused("header"));
    assert_eq!(try_with("short.db", &|b| b.truncate(512)), Refused("page_range")); // the schema's pages are not there: the file was cut
}

#[test]
fn a_file_cut_in_the_middle_of_the_tree_or_a_tree_that_points_back_is_refused_and_ends() {
    let scratch = Scratch::new("agy-store-damaged");
    let root = Db::open(open(&put(&scratch, "ok.db", PAGED), true).unwrap().file).unwrap().table("steps").unwrap().0 as usize;
    let mut cut = PAGED.to_vec();
    cut.truncate(512 * (root + 4)); // the tree's pages beyond the first few are gone
    assert!(read_page(&put(&scratch, "cut.db", &cut), None, BIG).is_err());
    let mut looped = PAGED.to_vec();
    let at = (root - 1) * 512;
    assert_eq!(looped[at], 0x05, "the fixture's steps are a tree of more than one level");
    looped[at + 8..at + 12].copy_from_slice(&(root as u32).to_be_bytes()); // its right-most child is itself
    assert_eq!(read_page(&put(&scratch, "loop.db", &looped), None, BIG).unwrap_err(), Refused("tree"));
}

#[test]
fn a_store_of_another_shape_is_refused_and_a_missing_table_too() {
    let scratch = Scratch::new("agy-store-shape");
    assert_eq!(read_page(&put(&scratch, "other.db", OTHER), None, BIG).unwrap_err(), Refused("columns"));
    let mut named = PAGED.to_vec();
    // the schema says `table`, the name, the name again: another name is no table of steps
    let at = named.windows(15).position(|w| w == b"tablestepssteps").unwrap();
    named[at + 5..at + 10].copy_from_slice(b"stoop");
    assert_eq!(read_page(&put(&scratch, "name.db", &named), None, BIG).unwrap_err(), Refused("no_table"));
    // the step's number is the rowid, which the table keeps in its first column: a table whose first column is another is not read (its columns would be off by one)
    let mut first = PAGED.to_vec();
    let at = first.windows(12).position(|w| w == b"(`idx` integ").unwrap();
    first[at + 2..at + 5].copy_from_slice(b"xdx");
    assert_eq!(read_page(&put(&scratch, "first.db", &first), None, BIG).unwrap_err(), Refused("columns"));
}

#[test]
fn a_journal_with_something_in_it_or_a_log_that_is_not_one_is_not_read_and_an_empty_log_is() {
    let scratch = Scratch::new("agy-store-wal");
    let path = put(&scratch, "a.db", PAGED);
    put(&scratch, "a.db-wal", b"");
    assert!(read_page(&path, None, BIG).is_ok(), "an empty log is what a program that left cleanly leaves");
    put(&scratch, "a.db-wal", b"frames");
    assert_eq!(read_page(&path, None, BIG).unwrap_err(), Refused("wal_header")); // a log has a header of 32 bytes or nothing (the log with frames in it is read: `wal_tests.rs`)
    std::fs::set_permissions(scratch.0.join("a.db-wal"), std::fs::Permissions::from_mode(0o640)).unwrap();
    assert_eq!(read_page(&path, None, BIG).unwrap_err(), Refused("not_private")); // the log is held to what the file is held to
    std::fs::remove_file(scratch.0.join("a.db-wal")).unwrap();
    std::fs::write(scratch.0.join("a.db-journal"), b"hot").unwrap();
    assert_eq!(read_page(&path, None, BIG).unwrap_err(), Refused("being_written"));
}

#[test]
fn only_a_regular_private_file_of_the_asking_user_is_opened() {
    let scratch = Scratch::new("agy-store-open");
    let path = put(&scratch, "a.db", PAGED);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
    assert_eq!(read_page(&path, None, BIG).unwrap_err(), Refused("not_private"));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let link = scratch.0.join("link.db");
    lico_os::unix::fs::symlink(&path, &link).unwrap();
    assert_eq!(read_page(&link, None, BIG).unwrap_err(), Refused("not_a_file"));
    assert_eq!(read_page(&scratch.0, None, BIG).unwrap_err(), Refused("not_a_file"));
    assert_eq!(read_page(&scratch.0.join("missing.db"), None, BIG).unwrap_err(), Refused("not_a_file"));
}

#[test]
fn the_file_of_a_conversation_is_under_the_home_for_a_plain_id_and_never_for_a_path() {
    let home = Path::new("/h");
    assert_eq!(store_path(home, "f5968056-23b3-4cdb-bca2-f8d1d72621d7").unwrap(), Path::new("/h/.gemini/antigravity-cli/conversations/f5968056-23b3-4cdb-bca2-f8d1d72621d7.db"));
    for bad in ["", "../x", "a/b", "a b", ".."] {
        assert!(store_path(home, bad).is_none() && transcript_path(home, bad).is_none(), "{bad:?}");
    }
    assert_eq!(transcript_path(home, "f5968056").unwrap(), Path::new("/h/.gemini/antigravity-cli/brain/f5968056/.system_generated/logs/transcript.jsonl"));
}

#[test]
fn the_columns_are_the_names_the_table_text_gives_in_order_with_a_table_constraint_after_them() {
    let sql = "CREATE TABLE `steps` (`idx` integer,`step_type` integer NOT NULL DEFAULT 0,`blob` blob,PRIMARY KEY (`idx`, `step_type`))";
    assert_eq!(columns(sql)[..3], ["idx", "step_type", "blob"]);
    assert_eq!(columns("CREATE TABLE t (a integer PRIMARY KEY, \"b c\" text, [d] blob)")[..3], ["a", "b", "d"]);
    assert!(columns("nonsense").is_empty() && columns(") (").is_empty());
}

#[test]
fn the_varints_and_the_integers_of_a_record_are_as_the_format_says() {
    let v = |b: &[u8]| varint(b, &mut 0);
    assert_eq!((v(&[0x00]), v(&[0x7F]), v(&[0x81, 0x00]), v(&[0xFF; 9])), (Some(0), Some(127), Some(128), Some(u64::MAX)));
    assert_eq!((v(&[0x80]), v(&[])), (None, None)); // a varint that stops short is nothing
    // a record of (NULL, -1 in one byte, 300 in two bytes, the text "ab", the blob 01 02)
    let rec = [6u8, 0, 1, 2, 17, 16, 0xFF, 0x01, 0x2C, b'a', b'b', 1, 2];
    let r = record(&rec).unwrap();
    assert_eq!((r.int(1), r.int(2), r.text(3), r.blob(4), r.is_null(0)), (Some(-1), Some(300), Some("ab"), Some(&[1u8, 2][..]), true));
    assert_eq!((r.int(3), r.text(1), r.blob(3), r.int(9)), (None, None, None, None)); // a column of another kind, or none, is None
    // a float is eight bytes wide: the integer after it is found where it is (serials: 7 = float, 1 = one byte)
    let with_float = [3u8, 7, 1, 0, 0, 0, 0, 0, 0, 0, 0, 42];
    assert_eq!(record(&with_float).unwrap().int(1), Some(42));
    assert!(record(&[9, 1]).is_none() && record(&[]).is_none() && record(&[0]).is_none()); // a header longer than the data, none, an empty header
}

#[test]
fn a_field_is_found_by_its_path_and_a_wire_that_is_damaged_or_old_says_nothing() {
    let text = b"hello";
    let inner = [&[0x0A, 5][..], text].concat(); // field 1, 5 bytes
    let mid = [&[0x1A, inner.len() as u8][..], &inner].concat(); // field 3
    let outer = [&[0x08, 14][..], &[0x9A, 0x01, mid.len() as u8][..], &mid].concat(); // field 1 = 14, field 19 = mid
    assert_eq!(proto::bytes_at(&outer, &[19, 3, 1]), Some(&text[..]));
    // the first byte of a protobuf varint holds the low bits: 300 is AC 02 (SQLite writes its varints the other way round)
    assert_eq!(proto::number_at(&[0x08, 0xAC, 0x02], &[1]), Some(300));
    assert_eq!(proto::number_at(&[0x08, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x01], &[1]), Some(u64::MAX));
    assert_eq!(proto::number_at(&[0x08, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x02], &[1]), None); // over 64 bits
    assert_eq!((proto::number_at(&outer, &[1]), proto::bytes_at(&outer, &[19, 3, 2]), proto::bytes_at(&outer, &[1]), proto::number_at(&outer, &[19])), (Some(14), None, None, None));
    assert_eq!(proto::bytes_at(&outer, &[]), None);
    assert_eq!(proto::bytes_at(&outer, &[1, 1, 1, 1, 1, 1, 1]), None); // a path deeper than any step is not followed
    assert_eq!(proto::bytes_at(&[0x0A, 50, 1, 2], &[1]), None); // a length that runs past the data
    assert_eq!(proto::bytes_at(&[0x0B, 0x0A, 1, b'x'], &[1]), None); // a group, which no step uses (what follows its start is not taken for a field of the message)
    let mut nested = b"hi".to_vec();
    for _ in 0..7 {
        nested = [&[0x0A, nested.len() as u8][..], &nested].concat(); // field 1 holding the message below it
    }
    assert!(proto::bytes_at(&nested, &[1; 6]).is_some() && proto::bytes_at(&nested, &[1; 7]).is_none(), "six levels are followed, a seventh is not, though it is there");
    assert_eq!(proto::bytes_at(&[0x00, 1], &[1]), None); // field number 0
    assert_eq!(proto::said(14, &outer), Some((true, 0, "hello")));
    assert_eq!(proto::said(132, &outer), None); // the step of a tool says nothing, whatever it holds
    assert_eq!(proto::said(14, &[0x08, 14, 0x9A, 0x01, 2, 0x1A, 0]), None);
}

/// A protobuf varint: seven bits at a time, the low bits first, the high bit of a byte saying that another follows.
fn varint_bytes(mut n: u32) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let low = (n & 0x7F) as u8;
        n >>= 7;
        out.push(if n == 0 { low } else { low | 0x80 });
        if n == 0 {
            return out;
        }
    }
}

/// A field of a protobuf message that holds bytes: the key (a varint: field 19 needs two bytes), the length as a varint, the bytes.
fn len_field(number: u32, bytes: &[u8]) -> Vec<u8> {
    [varint_bytes((number << 3) | 2), varint_bytes(bytes.len() as u32), bytes.to_vec()].concat()
}

/// A step of the person as the real program writes it (measured, 1.5.21): field 19 holds the whole text as field 2 and a part for each block of the prompt as field 3 (the text in its field 1).
fn user_step(joined: Option<&str>, parts: &[&str]) -> Vec<u8> {
    let mut inside = joined.map(|j| len_field(2, j.as_bytes())).unwrap_or_default();
    for part in parts {
        inside.extend(len_field(3, &len_field(1, part.as_bytes())));
    }
    [vec![0x08, 14], len_field(19, &inside)].concat()
}

#[test]
fn what_the_person_said_is_all_of_the_text_and_not_the_first_block_of_the_prompt() {
    let whole = "first block\nsecond block";
    assert_eq!(proto::said(14, &user_step(Some(whole), &["first block\n", "second block"])), Some((true, 0, whole)), "a prompt of two blocks has two parts; the whole text is what was said");
    assert_eq!(proto::said(14, &user_step(None, &["only part", "ignored"])), Some((true, 0, "only part")), "a step with no whole text (the fixtures) is read by its first part, as before");
    assert_eq!(proto::said(14, &user_step(Some("  \n"), &["the part"])), Some((true, 0, "the part")), "an empty whole text falls back to the first part");
}

#[test]
fn the_note_of_the_host_is_cut_out_of_the_words_of_the_person_and_nothing_else_is() {
    let header = NOTE_HEADER;
    assert_eq!(header, format!("Content of {NOTE_URI}:\n"), "the header the reader cuts is the one agy writes in front of the block of the note");
    let note = "Lico note (it replaces any earlier Lico note): this session is in the Bots place.\n";
    let words = "Where are you?\nAnswer in one line.";
    let step = user_step(Some(&format!("{header}{note}{words}")), &[&format!("{header}{note}"), words]);
    assert_eq!(proto::said(14, &step), Some((true, 0, words)), "the words that follow the one line of the note are what was said, line breaks and all");
    let only = user_step(Some(&format!("{header}{note}")), &[&format!("{header}{note}")]);
    assert_eq!(proto::said(14, &only), None, "a note and no words says nothing");
    let quoted = format!("I wrote this: {header}{note}{words}");
    assert_eq!(proto::said(14, &user_step(Some(&quoted), &[])), Some((true, 0, quoted.as_str())), "only a note at the very start is the host's");
    let plain = user_step(Some("Content of another thing:\nhello"), &[]);
    assert_eq!(proto::said(14, &plain), Some((true, 0, "Content of another thing:\nhello")), "another block of embedded context is the person's own");
    let agent = [vec![0x08, 15], len_field(20, &len_field(1, format!("{header}{note}{words}").as_bytes()))].concat();
    assert_eq!(proto::said(15, &agent), Some((false, 0, format!("{header}{note}{words}").as_str())), "what the program says is never cut");
}

#[test]
fn a_text_over_the_bound_is_cut_at_a_character_and_says_it_was_cut() {
    let long = "가".repeat(MAX_TEXT); // three bytes each
    let (cut, was) = clip(&long, MAX_TEXT);
    assert!(was && cut.len() <= MAX_TEXT && cut.len() > MAX_TEXT - 3 && cut.chars().all(|c| c == '가'));
    assert_eq!(clip("short", MAX_TEXT), ("short".to_string(), false));
    let (plain, was) = clip(&"a".repeat(MAX_TEXT + 10), MAX_TEXT);
    assert!(was && plain.len() == MAX_TEXT);
}

#[test]
fn a_line_of_the_store_has_a_number_below_zero_near_the_log_that_keeps_the_order_and_names_its_step_again() {
    let cursor = 5000;
    let mut last = i64::MIN;
    for idx in [0, 1, 2, 999, 1000, 4998, 4999] {
        for line in [0usize, 1, 14, 15] {
            let seq = seq_of(idx, line, cursor).unwrap();
            assert!(seq < 0 && seq > last, "step {idx} line {line}: {seq} after {last}"); // below every line of a log, and in the order of the conversation
            assert_eq!(idx_of(seq, cursor), Some(idx));
            last = seq;
        }
    }
    assert_eq!((seq_of(4999, 0, cursor), seq_of(4999, 15, cursor)), (Some(-16), Some(-1))); // the newest step below the cursor ends just under the first line of the log
    assert_eq!(seq_of(7, 99, cursor), seq_of(7, LINES - 1, cursor)); // a line past the last is the last: the number never spills into the next step
    assert_eq!((seq_of(cursor, 0, cursor), seq_of(-1, 0, cursor), seq_of(0, 0, 0)), (None, None, None)); // only a step below the cursor has a line
    assert_eq!((idx_of(0, cursor), idx_of(1, cursor), idx_of(1234, cursor)), (None, None, None)); // a line of a log is not a line of the store
    assert_eq!((seq_of(1, 0, i64::MAX), idx_of(i64::MIN, i64::MAX)), (None, Some(i64::MAX - (i64::MAX / 16 + 1)))); // nothing overflows
}

#[test]
fn where_the_tail_began_is_kept_in_a_file_beside_the_log_and_anything_else_reads_as_nothing() {
    let scratch = Scratch::new("agy-cursor");
    let log = scratch.0.join("log");
    std::fs::create_dir_all(&log).unwrap();
    let dir = cursor::dir_for(&log);
    assert_eq!(dir, scratch.0.join("log.agy"));
    assert_eq!(cursor::read(&log, "s1"), None);
    cursor::write(&log, "s1", Some(4321));
    assert_eq!(cursor::read(&log, "s1"), Some(4321));
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&dir), mode(&dir.join("s1.agybefore"))), (0o700, 0o600));
    cursor::write(&log, "s1", Some(77)); // a new number replaces the old one and leaves nothing of its own
    assert_eq!(cursor::read(&log, "s1"), Some(77));
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    cursor::write(&log, "s1", None); // nothing above: the file goes
    assert_eq!((cursor::read(&log, "s1"), std::fs::read_dir(&dir).unwrap().count()), (None, 0));
    cursor::write(&log, "s1", Some(9));
    cursor::forget(&log, "s1");
    assert_eq!(cursor::read(&log, "s1"), None);
    for bad in ["", "../x", "a/b", "a.b", &"x".repeat(129)] {
        cursor::write(&log, bad, Some(5)); // an id that is no file name is never a file
        assert_eq!(cursor::read(&log, bad), None, "{bad:?}");
    }
    assert_eq!((std::fs::read_dir(&dir).unwrap().count(), std::fs::read_dir(&scratch.0).unwrap().count()), (0, 2));
}

#[test]
fn a_file_of_the_cursor_that_holds_anything_but_a_positive_number_or_is_a_link_reads_as_nothing_and_a_sweep_keeps_only_the_sessions_it_is_told() {
    let scratch = Scratch::new("agy-cursor-bad");
    let log = scratch.0.join("log");
    std::fs::create_dir_all(&log).unwrap();
    cursor::write(&log, "s1", Some(5));
    let dir = cursor::dir_for(&log);
    for (name, text, want) in [("t1", "abc", None), ("t2", "0", None), ("t3", "-5", None), ("t4", "9223372036854775808", None), ("t5", "12 ", None), ("t6", "", None), ("t7", "31", Some(31))] {
        std::fs::write(dir.join(format!("{name}.agybefore")), text).unwrap();
        assert_eq!(cursor::read(&log, name), want, "{text:?}");
    }
    std::fs::write(dir.join("real"), "55").unwrap();
    lico_os::unix::fs::symlink(dir.join("real"), dir.join("link.agybefore")).unwrap();
    assert_eq!(cursor::read(&log, "link"), None); // a link is not followed
    std::fs::write(dir.join("s2.agybefore.tmp"), "1").unwrap();
    std::fs::write(dir.join("notes.txt"), "keep").unwrap();
    cursor::sweep(&log, &["s1".to_string(), "t7".to_string()].into_iter().collect());
    let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    left.sort();
    assert_eq!(left, ["notes.txt", "real", "s1.agybefore", "t7.agybefore"]); // the files of sessions nobody knows are gone, a file that is not one of these is not touched
}

#[test]
fn the_times_of_the_steps_asked_for_are_the_times_the_store_holds_and_only_from_the_steps_between() {
    let scratch = Scratch::new("agy-store-times");
    let path = put(&scratch, "a.db", PAGED);
    let want: Vec<(i64, i64)> = expected().iter().filter(|s| s.at > 0).map(|s| (s.idx, s.at)).collect();
    assert!(want.len() > 100 && want.len() < 120, "the fixture has a step with no time"); // 119 of 120: one says nothing of its time and gives no entry
    assert_eq!(times(&path, 0, i64::MAX).unwrap(), want);
    let said = expected();
    let (lo, hi) = (said[40].idx, said[60].idx);
    let inside: Vec<(i64, i64)> = want.iter().copied().filter(|(idx, _)| *idx >= lo && *idx < hi).collect();
    assert_eq!(times(&path, lo, hi).unwrap(), inside); // the first step is in, the last is not
    assert_eq!(inside.first().map(|t| t.0), Some(lo));
    assert_eq!(times(&path, lo, lo).unwrap(), []);
    assert_eq!(times(&put(&scratch, "b.db", &[b'x'; 200]), 0, 9), Err(Refused("not_sqlite"))); // what the page reader refuses, this refuses
}

/// Counts of the list of this computer, no word of it: `LICO_AGY_FOLDER=<the program's own folder> cargo test -p lico-agy-store -- --ignored --nocapture measure`.
#[test]
#[ignore = "reads the list of the program on this computer"]
fn measure_the_summaries_of_a_folder() {
    let folder = PathBuf::from(std::env::var("LICO_AGY_FOLDER").expect("LICO_AGY_FOLDER"));
    let begun = std::time::Instant::now();
    let found = summaries(&folder).unwrap();
    let count = |is: &dyn Fn(&Summary) -> bool| found.values().filter(|s| is(s)).count();
    let known = count(&|s| s.parent.as_ref().is_some_and(|p| found.contains_key(p)));
    println!("rows {}, sub {}, parent {} (in the list {known}), title {}, folder {}, {:?}", found.len(), count(&|s| s.sub), count(&|s| s.parent.is_some()), count(&|s| !s.title.is_empty()), count(&|s| s.folder.is_some()), begun.elapsed());
}

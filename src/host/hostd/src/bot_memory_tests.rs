//! Tests of the memory note of a pinned Bot (`bot_memory.rs`): the address that makes a file name, the bounds, what is refused, the version before, the owner-only modes and the failures that leave the
//! note as it was. The state folders are made under the temporary directory; nothing here names a folder of the owner.

use super::*;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::sync::atomic::{AtomicUsize, Ordering};

static N: AtomicUsize = AtomicUsize::new(0);

const A: &str = "0123456789ab";
const B: &str = "ba9876543210";

extern "C" {
    fn umask(mask: u32) -> u32;
}

/// The test binary runs with the umask most people have, whatever the shell it was started from: under 077 a folder or a file made with a mode that is too wide would come out private all the same and a
/// test of its mode could not fail (the mutation check of this phase found it: 0755 and 0644 survived). Own function rather than `handoff::usual_umask`: this module names no other module of the host,
/// and the test selection reads `crate::` to decide which tests a change needs.
fn usual_umask() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        unsafe { umask(0o022) };
    });
}

/// A state folder of its own under the temporary directory, removed with the value.
struct State(PathBuf);

impl State {
    fn new() -> State {
        usual_umask();
        let dir = std::env::temp_dir().join(format!("lico-memory-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        State(dir)
    }

    fn dir(&self) -> PathBuf {
        self.0.join(DIR)
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.dir()).map(|d| d.map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
        names.sort();
        names
    }
}

impl Drop for State {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

#[test]
fn an_id_is_twelve_lowercase_hex_digits_and_no_path_is_made_from_anything_else() {
    let state = State::new();
    for id in ["", "../x", "..", "ABCDEF012345", "0123456789a", "0123456789abc", "0123456789ag", "0123456789ab/", "lico://bot/0123456789ab", "0123456789a\u{0}", "/etc/passwd", "a/../b0123456789"] {
        assert_eq!(read(&state.0, id, false), Err("bad_request"), "{id:?}");
        assert_eq!(read(&state.0, id, true), Err("bad_request"), "{id:?}");
        assert_eq!(write(&state.0, id, "text"), Err("bad_request"), "{id:?}");
        assert_eq!(meta(&state.0, id), None, "{id:?}");
    }
    assert!(!state.dir().exists(), "a refused address made nothing");
    assert!(read(&state.0, A, false).unwrap().is_none() && meta(&state.0, A).is_none(), "a good address with no note has none");
}

#[test]
fn the_first_write_makes_the_folder_and_the_note_owner_only_and_the_note_reads_back_whole() {
    let state = State::new();
    let text = "2026-12-02 decided: the Bot only reads.\n2026-12-02 done: P28c-1.\n";
    let saved = write(&state.0, A, text).unwrap();
    assert!(saved.changed);
    assert_eq!(saved.meta.bytes, text.len());
    assert!(saved.meta.at.abs_diff(now()) <= 5, "the time is the time of the write");
    assert_eq!(read(&state.0, A, false).unwrap(), Some(Note { text: text.to_string(), meta: saved.meta }));
    assert_eq!(meta(&state.0, A), Some(saved.meta));
    assert_eq!(std::fs::metadata(state.dir()).unwrap().permissions().mode() & 0o777, 0o700, "the folder of the notes is the owner's alone");
    assert_eq!(std::fs::metadata(state.dir().join(format!("{A}.txt"))).unwrap().permissions().mode() & 0o777, 0o600, "the note is the owner's alone");
    assert_eq!(state.names(), [format!("{A}.txt")], "no temporary file is left and there is no version before the first note");
    assert_eq!(read(&state.0, A, true), Ok(None));
}

#[test]
fn a_second_write_keeps_the_first_as_the_version_before_and_a_third_keeps_only_the_second() {
    let state = State::new();
    write(&state.0, A, "one\n").unwrap();
    write(&state.0, A, "two\n").unwrap();
    assert_eq!(read(&state.0, A, false).unwrap().unwrap().text, "two\n");
    assert_eq!(read(&state.0, A, true).unwrap().unwrap().text, "one\n");
    write(&state.0, A, "three, a longer one\n").unwrap();
    assert_eq!(read(&state.0, A, false).unwrap().unwrap().text, "three, a longer one\n");
    assert_eq!(read(&state.0, A, true).unwrap().unwrap().text, "two\n", "one version is kept, the one just before");
    assert_eq!(state.names(), [format!("{A}.before.txt"), format!("{A}.txt")]);
    assert_eq!(std::fs::metadata(state.dir().join(format!("{A}.before.txt"))).unwrap().permissions().mode() & 0o777, 0o600, "the version before is the owner's alone too");
}

#[test]
fn a_write_of_the_text_the_note_has_changes_nothing_and_the_version_before_stays_the_one_that_was_before() {
    let state = State::new();
    write(&state.0, A, "one\n").unwrap();
    let second = write(&state.0, A, "two\n").unwrap();
    let again = write(&state.0, A, "two\n").unwrap();
    assert_eq!((again.changed, again.meta), (false, second.meta));
    assert_eq!(read(&state.0, A, true).unwrap().unwrap().text, "one\n", "the same text twice did not push the real version before out");
    let crlf = write(&state.0, A, "two\r\n").unwrap();
    assert!(!crlf.changed, "the same text with the line ends of a screen is the same text");
}

#[test]
fn a_note_is_at_most_sixty_four_kib_counted_in_bytes_and_the_hint_to_condense_is_at_forty_eight() {
    let state = State::new();
    assert_eq!((MAX_BYTES, CONDENSE_BYTES), (65_536, 49_152));
    assert!(write(&state.0, A, &"a".repeat(MAX_BYTES)).unwrap().changed, "exactly the bound is kept");
    assert_eq!(read(&state.0, A, false).unwrap().unwrap().meta.bytes, MAX_BYTES);
    assert_eq!(write(&state.0, A, &"a".repeat(MAX_BYTES + 1)), Err("too_long"));
    let hangul = "한"; // three bytes
    assert_eq!(write(&state.0, B, &hangul.repeat(21_846)), Err("too_long"), "65,538 bytes in 21,846 characters");
    assert!(write(&state.0, B, &hangul.repeat(21_845)).is_ok(), "65,535 bytes");
    assert_eq!(check(&"b".repeat(MAX_BYTES + 1)), Err("too_long"));
}

#[test]
fn a_text_of_blanks_or_with_a_control_character_is_refused_and_a_crlf_becomes_a_newline() {
    let state = State::new();
    for blank in ["", " ", "\n\n", " \t\r\n ", "\u{a0}\u{3000}"] {
        assert_eq!(write(&state.0, A, blank), Err("empty"), "{blank:?}");
    }
    for bad in ["a\u{0}b", "a\rb", "a\u{1b}[0mb", "\u{7}", "a\u{7f}", "a\u{85}b", "line\u{b}tab"] {
        assert_eq!(write(&state.0, A, bad), Err("bad_text"), "{bad:?}");
    }
    assert!(!state.dir().exists(), "nothing was made for a refused text");
    assert_eq!(check("a\r\nb\tc\nd"), Ok("a\nb\tc\nd".to_string()));
    write(&state.0, A, "a\r\nb\r\n").unwrap();
    assert_eq!(read(&state.0, A, false).unwrap().unwrap().text, "a\nb\n");
}

#[test]
fn a_refused_write_leaves_the_note_and_the_version_before_as_they_were() {
    let state = State::new();
    write(&state.0, A, "one\n").unwrap();
    write(&state.0, A, "two\n").unwrap();
    for (text, why) in [("", "empty"), ("x\u{0}", "bad_text")] {
        assert_eq!(write(&state.0, A, text), Err(why));
    }
    assert_eq!(write(&state.0, A, &"x".repeat(MAX_BYTES + 1)), Err("too_long"));
    assert_eq!(read(&state.0, A, false).unwrap().unwrap().text, "two\n");
    assert_eq!(read(&state.0, A, true).unwrap().unwrap().text, "one\n");
}

#[test]
fn a_write_that_cannot_be_made_says_settings_failed_and_leaves_the_note_as_it_was() {
    let state = State::new();
    write(&state.0, A, "one\n").unwrap();
    write(&state.0, A, "two\n").unwrap();
    // the temporary file cannot be made: its place is a folder
    std::fs::create_dir(state.dir().join(format!("{A}.tmp"))).unwrap();
    assert_eq!(write(&state.0, A, "three\n"), Err("settings_failed"));
    assert_eq!(read(&state.0, A, false).unwrap().unwrap().text, "two\n");
    assert_eq!(read(&state.0, A, true).unwrap().unwrap().text, "one\n");
    std::fs::remove_dir(state.dir().join(format!("{A}.tmp"))).unwrap();
    // the version before cannot be replaced: its place holds a folder that is not empty
    std::fs::remove_file(state.dir().join(format!("{A}.before.txt"))).unwrap();
    std::fs::create_dir(state.dir().join(format!("{A}.before.txt"))).unwrap();
    std::fs::write(state.dir().join(format!("{A}.before.txt")).join("x"), "x").unwrap();
    assert_eq!(write(&state.0, A, "four\n"), Err("settings_failed"));
    assert_eq!(read(&state.0, A, false).unwrap().unwrap().text, "two\n", "the note is never written when the version before cannot be kept");
    // the state folder is a file: no folder can be made in it
    let file = State::new();
    std::fs::write(file.0.join(DIR), "not a folder").unwrap();
    assert_eq!(write(&file.0, A, "x"), Err("settings_failed"));
}

#[test]
fn a_temporary_file_left_by_a_crash_does_not_leak_into_the_next_note() {
    let state = State::new();
    std::fs::create_dir_all(state.dir()).unwrap();
    std::fs::write(state.dir().join(format!("{A}.tmp")), "half of an older note that was much longer than the next one, ".repeat(20)).unwrap();
    write(&state.0, A, "short\n").unwrap();
    assert_eq!(read(&state.0, A, false).unwrap().unwrap().text, "short\n", "the new note is the new text and nothing of the old file");
    assert_eq!(state.names(), [format!("{A}.txt")], "the temporary file became the note");
}

#[test]
fn a_note_that_is_a_link_a_folder_longer_than_the_bound_or_not_text_is_not_served() {
    let state = State::new();
    std::fs::create_dir_all(state.dir()).unwrap();
    let path = |name: &str| state.dir().join(format!("{name}.txt"));
    // a link, even to a good file, is no note
    std::fs::write(state.0.join("elsewhere"), "secret\n").unwrap();
    symlink(state.0.join("elsewhere"), path(A)).unwrap();
    assert_eq!((read(&state.0, A, false), meta(&state.0, A)), (Ok(None), None));
    // a folder is no note
    std::fs::create_dir(path(B)).unwrap();
    assert_eq!((read(&state.0, B, false), meta(&state.0, B)), (Ok(None), None));
    // one longer than the bound (made by hand) is not served in part, and so is one that is not text
    let c = "cccccccccccc";
    std::fs::write(path(c), "c".repeat(MAX_BYTES + 1)).unwrap();
    assert_eq!(read(&state.0, c, false), Err("settings_failed"));
    let d = "dddddddddddd";
    std::fs::write(path(d), [0xff, 0xfe, b'x']).unwrap();
    assert_eq!(read(&state.0, d, false), Err("settings_failed"));
    // a good note that was made by hand is read
    let e = "eeeeeeeeeeee";
    std::fs::write(path(e), "by hand\n").unwrap();
    assert_eq!(read(&state.0, e, false).unwrap().unwrap().text, "by hand\n");
}

#[test]
fn two_bots_have_two_notes_that_do_not_meet() {
    let state = State::new();
    write(&state.0, A, "the note of a\n").unwrap();
    write(&state.0, B, "the note of b\n").unwrap();
    assert_eq!(read(&state.0, A, false).unwrap().unwrap().text, "the note of a\n");
    assert_eq!(read(&state.0, B, false).unwrap().unwrap().text, "the note of b\n");
    assert_eq!(read(&state.0, A, true), Ok(None));
    assert_eq!(state.names(), [format!("{A}.txt"), format!("{B}.txt")]);
}

#[test]
fn writes_from_many_threads_leave_a_whole_note_a_whole_version_before_and_no_temporary_file() {
    let state = State::new();
    let texts: Vec<String> = (0..8).map(|n| format!("thread {n}: {}\n", "x".repeat(1000 * (n + 1)))).collect();
    std::thread::scope(|scope| {
        for text in &texts {
            scope.spawn(|| {
                for _ in 0..3 {
                    write(&state.0, A, text).unwrap();
                }
            });
        }
    });
    let current = read(&state.0, A, false).unwrap().unwrap().text;
    let before = read(&state.0, A, true).unwrap().unwrap().text;
    assert!(texts.contains(&current) && texts.contains(&before), "each is one whole text of one thread");
    assert_ne!(current, before, "a version before is never the note itself");
    assert_eq!(state.names(), [format!("{A}.before.txt"), format!("{A}.txt")]);
}

#[test]
fn how_long_ago_is_said_in_the_largest_whole_unit() {
    for (secs, words) in [
        (0, "just now"),
        (59, "just now"),
        (60, "1 minute ago"),
        (119, "1 minute ago"),
        (120, "2 minutes ago"),
        (3_599, "59 minutes ago"),
        (3_600, "1 hour ago"),
        (7_200, "2 hours ago"),
        (86_399, "23 hours ago"),
        (86_400, "1 day ago"),
        (172_800, "2 days ago"),
        (86_400 * 400, "400 days ago"),
    ] {
        assert_eq!(ago(1_000, 1_000 + secs), words, "{secs}");
    }
    assert_eq!(ago(5_000, 1_000), "just now", "a clock that was set back does not make a negative time");
}

#[test]
fn a_start_note_says_that_there_is_no_note_or_how_big_it_is_and_how_old() {
    assert_eq!(words(None, 5), "there is no note yet");
    assert_eq!(words(Some(Meta { bytes: 2_311, at: 1_000 }), 1_000 + 7_200), "the note is 2311 bytes, written 2 hours ago");
    assert_eq!(words(Some(Meta { bytes: 1, at: 1_000 }), 1_000), "the note is 1 bytes, written just now");
}

//! Tests of the index of the conversations (`hist_corpus.rs`): the manifest and what refuses it, which conversations a unit covers, the text a conversation is indexed as, how a unit is packed and written and the side
//! file of the open unit. What a unit must be to be used, the opening of the units and the narrowing are in `hist_corpus_narrow_tests.rs`, a child module of this one that uses its helpers.
//!
//! The units are real files of a temporary state folder, made by the real `Fm`.

use super::*;
use lico_os::unix::fs::{symlink, PermissionsExt};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Once;
use std::time::Duration;

static N: AtomicUsize = AtomicUsize::new(0);

extern "C" {
    fn umask(mask: u32) -> u32;
}

/// The test binary runs with the umask most people have, whatever the shell it was started from: under 077 a file made with a mode that is too wide could not be told from one that is right.
fn usual_umask() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // SAFETY: `umask` only sets the mask of new files of this process and cannot fail.
        unsafe { umask(0o022) };
    });
}

/// A state folder of its own under the temporary directory, removed with the value.
struct State(PathBuf);

impl State {
    fn new() -> State {
        usual_umask();
        let dir = std::env::temp_dir().join(format!("lico-hist-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        State(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn dir(&self) -> PathBuf {
        make_dir(&self.0).unwrap()
    }
}

impl Drop for State {
    fn drop(&mut self) {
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

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn stamp(handle: &str, size: u64, mtime_ns: i64) -> Stamp {
    Stamp { handle: handle.to_string(), size, mtime_ns }
}

fn doc(handle: &str, size: u64, mtime_ns: i64, kind: Kind) -> Doc {
    Doc { stamp: stamp(handle, size, mtime_ns), kind }
}

/// A manifest of two sealed units and an open one, with every kind of conversation (a record cut in two pieces, one with its text and one with none), a time before the epoch and a handle with an account.
fn sample() -> Manifest {
    Manifest {
        built: 1_764_000_000,
        left: 2,
        units: vec![
            Unit { name: "u1k0.fm".into(), bytes: 4096, sum: 0xdead_beef_0123_4567, sealed: true, docs: vec![doc("claude:aaa@work", 10, -5, Kind::Text), doc("codex:bbb", 20, 1_700_000_000_123_456_789, Kind::Big)] },
            Unit { name: "u2k1.fm".into(), bytes: 100, sum: 7, sealed: true, docs: vec![doc("agy:ccc", 0, 0, Kind::Text), doc("claude:ooo", 7, 8, Kind::Piece { k: 0, of: 2, text: true }), doc("claude:ooo", 7, 8, Kind::Piece { k: 1, of: 2, text: false })] },
            Unit { name: "u2k2.fm".into(), bytes: 200, sum: 8, sealed: false, docs: vec![doc("codex:ddd", 1, 2, Kind::Text), doc("claude:eee", 3, 4, Kind::Text)] },
        ],
    }
}

/// A unit packed from `docs` (handle, text; `None` is a `Big` one) and written as `u<no>k<n>.fm`; the conversations have the sizes 1, 2, 3 and the times 1, 2, 3.
fn packed(dir: &Path, no: u64, n: usize, sealed: bool, docs: &[(&str, Option<&str>)]) -> Unit {
    let mut packer = Packer::new(UNIT_BYTES);
    for (k, (handle, text)) in docs.iter().enumerate() {
        packer.push(stamp(handle, k as u64 + 1, k as i64 + 1), text.map(|t| t.as_bytes().to_vec()));
    }
    packer.flush(dir, no, n, sealed).unwrap()
}

#[test]
fn a_manifest_is_written_and_read_back_as_it_was() {
    let manifest = sample();
    let text = manifest.render().unwrap();
    assert!(text.starts_with("lico-hist-index 4\nbuilt 1764000000\nleft 2\nunit u1k0.fm 4096 deadbeef01234567 sealed 2\nd t 10 -5 claude:aaa@work\nd b 20 1700000000123456789 codex:bbb\n"), "{text}");
    assert!(text.ends_with("unit u2k2.fm 200 0000000000000008 open 2\nd t 1 2 codex:ddd\nd t 3 4 claude:eee\nend 3 7\n"), "{text}");
    assert_eq!(Manifest::parse(&text), Some(manifest.clone()));
    assert!(text.contains("unit u2k1.fm 100 0000000000000007 sealed 3\nd t 0 0 agy:ccc\nd p0/2 7 8 claude:ooo\nd P1/2 7 8 claude:ooo\n"), "{text}");
    assert_eq!(manifest.docs(), 7);
    let nothing = Manifest { built: 0, left: 0, units: Vec::new() };
    assert_eq!(Manifest::parse(&nothing.render().unwrap()), Some(nothing));
    let unit = |n: usize| Unit { name: format!("u{n}.fm"), bytes: 1, sum: 1, sealed: true, docs: Vec::new() };
    let many = |count: usize| Manifest { built: 1, left: 0, units: (0..count).map(unit).collect() };
    assert!(Manifest::parse(&many(1024).render().unwrap()).is_some(), "1024 units are the most there may be");
    assert_eq!(Manifest::parse(&many(1025).render().unwrap()), None);
}

#[test]
fn a_manifest_that_is_not_whole_or_not_as_it_is_written_is_refused() {
    let good = sample().render().unwrap();
    assert!(Manifest::parse(&good).is_some());
    let by_hand = |body: &str| format!("lico-hist-index 4\nbuilt 1\nleft 0\n{body}");
    let moved = |edit: fn(&mut Manifest)| {
        let mut manifest = sample();
        edit(&mut manifest);
        manifest.render().unwrap()
    };
    let cases: Vec<(&str, String)> = vec![
        ("nothing", String::new()),
        ("no newline at the end", good.trim_end().to_string()),
        ("the version of the index of 0.9.31, which holds a record over the bound as a long one with no text", good.replace("lico-hist-index 4", "lico-hist-index 1")),
        ("the version of the index of 0.9.32, which holds the newest text of a record over the bound and no pieces", good.replace("lico-hist-index 4", "lico-hist-index 2")),
        ("the version of the index of 0.9.33, which cached newer-version records as b/l under the old version allow-list", good.replace("lico-hist-index 4", "lico-hist-index 3")),
        ("a later version", good.replace("lico-hist-index 4", "lico-hist-index 5")),
        ("the magic of the other index", good.replace("lico-hist-index 4", "lico-bot-index 1")),
        ("a time that is no number", good.replace("built 1764000000", "built soon")),
        ("a negative count", good.replace("left 2", "left -2")),
        ("a unit that has more conversations than it says", good.replacen("sealed 2\n", "sealed 3\n", 1)),
        ("a unit that has fewer conversations than it says", good.replacen("sealed 2\n", "sealed 1\n", 1)),
        ("the end that counts too few units", good.replace("end 3 7", "end 2 7")),
        ("the end that counts too many conversations", good.replace("end 3 7", "end 3 8")),
        ("no end", good.replace("end 3 7\n", "")),
        ("a line after the end", format!("{good}unit u9.fm 1 1 sealed 0\n")),
        ("a blank line", good.replace("left 2\n", "left 2\n\n")),
        ("a kind that is not known", good.replacen("d t ", "d x ", 1)),
        ("a unit that is neither sealed nor open", good.replace("sealed 2\n", "closed 2\n")),
        ("a sum that is not hexadecimal", good.replace("deadbeef01234567", "zzzzzzzzzzzzzzzz")),
        ("a size that is no number", good.replace("d t 10 ", "d t ten ")),
        ("a size with a sign", good.replace("d t 10 ", "d t -10 ")),
        ("a name of a unit with a path in it", good.replace("u2k1.fm", "../x.fm")),
        ("a name in capitals", good.replace("u2k1.fm", "U2K1.fm")),
        ("a name with a folder in it", good.replace("u2k1.fm", "u2/k1.fm")),
        ("a name of 41 characters", good.replace("u2k1.fm", &format!("u{}.fm", "1".repeat(37)))),
        ("a name that does not end in .fm", good.replace("u2k1.fm", "u2k1")),
        ("a name that does not begin with u", good.replace("u2k1.fm", "s2k1.fm")),
        ("two units of one name", moved(|m| m.units[1].name = "u1k0.fm".into())),
        ("a unit after the open one", moved(|m| m.units.swap(1, 2))),
        ("two open units", moved(|m| m.units[1].sealed = false)),
        ("a conversation before any unit", by_hand("d t 1 1 a:1\nend 0 0\n")),
        ("a conversation with a blank in its handle", by_hand("unit u1.fm 1 1 sealed 1\nd t 1 1 a b\nend 1 1\n")),
        ("a conversation with no handle", by_hand("unit u1.fm 1 1 sealed 1\nd t 1 1\nend 1 1\n")),
        ("a unit line with a word too many", by_hand("unit u1.fm 1 1 sealed 0 more\nend 1 0\n")),
        ("a unit that says more conversations than a manifest may have", by_hand("unit u1.fm 1 1 sealed 2000001\nend 1 2000001\n")),
        ("a conversation after the count of its unit", by_hand("unit u1.fm 1 1 sealed 0\nd t 1 1 a:1\nend 1 0\n")),
        ("an end before the conversations a unit says it has", by_hand("unit u1.fm 1 1 sealed 2\nd t 1 1 a:1\nend 1 2\n")),
        ("a unit that begins before the conversations of the one before are told", by_hand("unit u1.fm 1 1 sealed 2\nd t 1 1 a:1\nunit u2.fm 1 1 sealed 0\nend 2 2\n")),
        ("a unit that says as many conversations as a number can", by_hand("unit u1.fm 1 1 sealed 18446744073709551615\nend 1 18446744073709551615\n")),
        ("a run of pieces that ends with its unit before its last piece", by_hand("unit u1.fm 1 1 sealed 1\nd p0/2 1 1 a:1\nend 1 1\n")),
        ("a run of pieces that does not begin at its first piece", by_hand("unit u1.fm 1 1 sealed 1\nd p1/2 1 1 a:1\nend 1 1\n")),
        ("a run of pieces with the piece of another record in it", by_hand("unit u1.fm 1 1 sealed 2\nd p0/2 1 1 a:1\nd p1/2 2 1 a:1\nend 1 2\n")),
        ("a run of pieces cut by a conversation of another kind", by_hand("unit u1.fm 1 1 sealed 3\nd p0/2 1 1 a:1\nd t 1 1 a:1\nd p1/2 1 1 a:1\nend 1 3\n")),
        ("a run of pieces that goes on past its last piece", by_hand("unit u1.fm 1 1 sealed 3\nd p0/2 1 1 a:1\nd p1/2 1 1 a:1\nd p1/2 1 1 a:1\nend 1 3\n")),
        ("a piece that says a number in another way than the manifest writes it", by_hand("unit u1.fm 1 1 sealed 2\nd p00/2 1 1 a:1\nd p1/2 1 1 a:1\nend 1 2\n")),
        ("a piece past the last of its record", by_hand("unit u1.fm 1 1 sealed 1\nd p2/2 1 1 a:1\nend 1 1\n")),
        ("a second unit whose count passes the end of a number", by_hand("unit u1.fm 1 1 sealed 1\nd t 1 1 a:1\nunit u2.fm 1 1 sealed 18446744073709551615\nend 2 0\n")),
    ];
    for (what, text) in &cases {
        assert_eq!(Manifest::parse(text), None, "{what} must be refused");
    }
    let named = |name: &str| good.replace("u2k1.fm", name);
    assert!(Manifest::parse(&named(&format!("u{}.fm", "1".repeat(36)))).is_some(), "a name of 40 characters is the longest there may be");
    assert!(Manifest::parse(&named("u2k1.fm")).is_some());
}

#[test]
fn a_blank_or_a_control_character_in_a_handle_is_not_written() {
    let with = |handle: &str| Manifest { built: 1, left: 0, units: vec![Unit { name: "u1.fm".into(), bytes: 1, sum: 1, sealed: true, docs: vec![doc(handle, 1, 1, Kind::Text)] }] };
    for bad in ["a b", "a\tb", "a\nb", "a\u{7}b", "a\u{3000}b", "", &"x".repeat(201)] {
        assert_eq!(with(bad).render(), None, "{bad:?}");
    }
    for good in ["claude:한글@계정", "codex:0123456789abcdef", &"x".repeat(200)] {
        let manifest = with(good);
        assert_eq!(Manifest::parse(&manifest.render().unwrap()), Some(manifest), "{good:?}");
    }
    let state = State::new();
    assert_eq!(store(&state.dir(), &with("a b")), Err("handle_not_plain"));
    assert!(!state.dir().join("manifest").exists(), "nothing is written for a manifest that cannot be read back");
}

#[test]
fn the_manifest_is_loaded_only_when_it_is_a_plain_whole_file_of_this_folder() {
    let state = State::new();
    assert_eq!(load(state.path()), None, "no folder");
    let dir = state.dir();
    assert_eq!(load(state.path()), None, "no manifest");
    store(&dir, &sample()).unwrap();
    assert_eq!(load(state.path()), Some(sample()));
    assert_eq!((mode(&dir), mode(&dir.join("manifest"))), (0o700, 0o600));

    std::fs::rename(dir.join("manifest"), dir.join("real.bin")).unwrap();
    symlink(dir.join("real.bin"), dir.join("manifest")).unwrap();
    assert_eq!(load(state.path()), None, "a link is not followed");
    std::fs::remove_file(dir.join("manifest")).unwrap();
    std::fs::create_dir(dir.join("manifest")).unwrap();
    assert_eq!(load(state.path()), None, "a folder");
    std::fs::remove_dir(dir.join("manifest")).unwrap();
    let text = sample().render().unwrap();
    std::fs::write(dir.join("manifest"), &text[..text.len() / 2]).unwrap();
    assert_eq!(load(state.path()), None, "cut");
    std::fs::write(dir.join("manifest"), [0xff, 0xfe, 0x00]).unwrap();
    assert_eq!(load(state.path()), None, "not text");

    store(&dir, &sample()).unwrap();
    let size = std::fs::metadata(dir.join("manifest")).unwrap().len();
    assert_eq!(load_within(state.path(), size), Some(sample()), "a manifest of exactly the bound is read");
    assert_eq!(load_within(state.path(), size - 1), None, "one byte over the bound is not");
}

#[test]
fn a_conversation_is_covered_by_the_same_handle_size_and_time_and_by_nothing_else() {
    let manifest = sample();
    let wanted = vec![
        stamp("claude:aaa@work", 10, -5),
        stamp("codex:bbb", 20, 1_700_000_000_123_456_789),
        stamp("agy:ccc", 0, 0),
        stamp("claude:eee", 3, 4),
        stamp("claude:aaa@work", 11, -5),
        stamp("claude:aaa@work", 10, -4),
        stamp("codex:zzz", 1, 2),
        stamp("codex:ddd", 3, 4),
        stamp("codex:ddd", 1, 2),
    ];
    assert_eq!(cover(&manifest, &wanted), vec![Some((0, 0)), Some((0, 1)), Some((1, 0)), Some((2, 1)), None, None, None, None, Some((2, 0))]);
    assert_eq!(cover(&manifest, &[]), Vec::new());

    // a conversation that was written again is entered again in the open unit: its old entry stays where it was and is never asked for
    let mut again = sample();
    again.units[2].docs.push(doc("claude:aaa@work", 12, -3, Kind::Text));
    assert_eq!(cover(&again, &[stamp("claude:aaa@work", 12, -3), stamp("claude:aaa@work", 10, -5)]), vec![Some((2, 2)), Some((0, 0))]);
}

#[test]
fn a_conversation_that_was_written_again_is_judged_by_its_new_text_and_never_by_its_old_entry() {
    let state = State::new();
    let dir = state.dir();
    let sealed = packed(&dir, 1, 0, true, &[("a:1", Some("the old words\n")), ("a:2", Some("other\n"))]);
    let mut open = Packer::new(UNIT_BYTES);
    open.push(stamp("a:1", 7, 7), Some(b"the new words\n".to_vec()));
    let open = open.flush(&dir, 1, 1, false).unwrap();
    let manifest = Manifest { built: 1, left: 0, units: vec![sealed, open] };
    let wanted = [stamp("a:1", 7, 7), stamp("a:2", 2, 2)];
    let covered = cover(&manifest, &wanted);
    assert_eq!(covered, vec![Some((1, 0)), Some((0, 1))]);
    for (query, expected) in [("new", [true, false]), ("old", [false, false]), ("words", [true, false]), ("other", [false, true])] {
        let narrowed = narrow(state.path(), &manifest, &covered, &terms(query), far());
        assert_eq!(narrowed.keep, expected, "{query}");
    }
}

#[test]
fn a_conversation_is_indexed_as_its_sayings_redacted_and_folded_one_to_a_line() {
    let text = doc_text(["Hello WORLD", "한글 Query\u{0}after", "my Password: Hunter2 here"]).unwrap();
    let text = String::from_utf8(text).unwrap();
    assert!(text.starts_with("hello world\n한글 query\nafter\nmy password"), "{text:?}");
    assert!(text.contains("<hidden>") && !text.contains("hunter2"), "a secret is not indexed, and so cannot be asked for: {text:?}");
    assert!(text.ends_with('\n') && !text.bytes().any(|b| b == 0 || b == 0xFF));
    assert_eq!(doc_text(std::iter::empty()), Some(Vec::new()));
    assert_eq!(doc_text([""]), Some(vec![b'\n']));

    let letters = |n: usize| "a".repeat(n);
    assert!(doc_text([letters(DOC_BYTES - 1).as_str()]).is_some(), "a text of exactly DOC_BYTES is indexed");
    assert_eq!(doc_text([letters(DOC_BYTES).as_str()]), None);
    assert_eq!(doc_text([letters(DOC_BYTES / 2).as_str(), letters(DOC_BYTES / 2).as_str()]), None, "the sum counts, not one saying");
}

#[test]
fn the_text_of_a_conversation_holds_every_word_of_any_saying_that_the_judge_takes() {
    const STOCK: [&str; 13] = ["Alpha", "BETA", "gamma", "Delta", "한글", "색인", "Ta", "x", "Alphabet", "key", "Password:", "token=", "HUNTER2"];
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let (mut judged, mut asked) = (0, 0);
    for _ in 0..300 {
        let sayings: Vec<String> = (0..rng.below(5)).map(|_| (0..1 + rng.below(6)).map(|_| STOCK[rng.below(STOCK.len())]).collect::<Vec<_>>().join(if rng.below(5) == 0 { "\n" } else { " " })).collect();
        let text = String::from_utf8(doc_text(sayings.iter().map(String::as_str)).unwrap()).unwrap();
        for _ in 0..5 {
            let query: Vec<&str> = (0..1 + rng.below(3)).map(|_| STOCK[rng.below(STOCK.len())]).collect();
            let query = terms(&query.join(" "));
            let taken = sayings.iter().any(|s| query.in_all(&bot_find::redact(s)));
            asked += 1;
            if taken {
                judged += 1;
                assert!(query.words().iter().all(|w| text.contains(w.as_str())), "{query:?} is in a saying of {sayings:?} but not in {text:?}");
            }
        }
    }
    assert!(judged * 10 > asked, "the judge took only {judged} of {asked} queries, so the check is thin");
    assert!(!String::from_utf8(doc_text(["alpha", "beta"]).unwrap()).unwrap().contains("alphabeta"), "a word is never found across two sayings");
}

#[test]
fn a_unit_is_full_at_its_size_and_is_written_as_the_manifest_will_say() {
    let state = State::new();
    let dir = state.dir();
    let mut packer = Packer::new(40);
    assert!(packer.is_empty() && !packer.full());
    packer.push(stamp("a:1", 1, 1), Some(b"alpha beta\n".to_vec()));
    assert!(!packer.is_empty() && !packer.full(), "12 of 40 bytes");
    packer.push(stamp("a:2", 2, 2), None);
    packer.push(stamp("a:3", 3, 3), Some(vec![b'x'; 30]));
    assert!(packer.full());
    assert_eq!(packer.docs().iter().map(|d| d.kind).collect::<Vec<_>>(), [Kind::Text, Kind::Big, Kind::Text]);

    // every text counts its newline, a record too long for a search counts one byte as well, and a unit is full at exactly its size and not a byte before
    let mut edge = Packer::new(10);
    edge.push(stamp("e:1", 1, 1), Some(vec![b'x'; 8]));
    assert!(!edge.full(), "8 bytes and a newline are 9 of 10");
    edge.push_long(stamp("e:2", 2, 2));
    assert!(edge.full(), "the byte of a long one makes 10 of 10");

    let unit = packer.flush(&dir, 0x5a, 3, true).unwrap();
    assert_eq!(unit.name, "u5ak3.fm");
    assert!(unit.sealed && packer.is_empty() && !packer.full(), "the packer is empty for the next unit");
    assert_eq!(unit.docs.len(), 3);
    let bytes = std::fs::read(dir.join(&unit.name)).unwrap();
    assert_eq!(unit.bytes, bytes.len() as u64);
    assert_eq!(unit.sum, u64::from_le_bytes(bytes[bytes.len() - 8..].try_into().unwrap()));
    assert_eq!(unit.sum, lico_fmindex::checksum(&bytes[..bytes.len() - 8]));
    assert_eq!(mode(&dir.join(&unit.name)), 0o600);
    assert!(!dir.join("open.txt").exists(), "a sealed unit has no side file");
    let fm = open_unit(&dir, &unit).unwrap();
    assert_eq!((fm.docs(), fm.count(b"alpha"), fm.count(b"x")), (3, 1, 30));

    // the next unit starts empty, and a text that is too long is only in the table
    packer.push(stamp("a:4", 4, 4), Some(vec![b'y'; DOC_BYTES + 1]));
    assert_eq!(packer.docs()[0].kind, Kind::Big);
    assert!(!packer.full(), "its text is not counted: it is not kept");
    let unit = packer.flush(&dir, 0x5a, 4, false).unwrap();
    assert!(!unit.sealed);
    assert_eq!(open_unit(&dir, &unit).unwrap().count(b"y"), 0);
    assert_eq!(read_open_text(&dir, &unit), Some(vec![Vec::new()]));
}

/// The side file of the open unit as the module writes it, made here from the format: the magic, the name of the unit and the number of texts, each text as its length and a newline and its bytes, and the sum.
fn side_file(unit: &str, texts: &[&[u8]]) -> Vec<u8> {
    let mut out = format!("lico-hist-text 1\nunit {unit} {}\n", texts.len()).into_bytes();
    for text in texts {
        out.extend_from_slice(format!("{}\n", text.len()).as_bytes());
        out.extend_from_slice(text);
    }
    let sum = lico_fmindex::checksum(&out);
    out.extend_from_slice(format!("sum {sum:016x}\n").as_bytes());
    out
}

#[test]
fn the_side_file_of_the_open_unit_is_used_only_when_it_is_the_units_and_whole() {
    let state = State::new();
    let dir = state.dir();
    let docs: [(&str, Option<&str>); 3] = [("a:1", Some("alpha\nbeta\n")), ("a:2", None), ("a:3", Some("한글\n\n0\n"))];
    let unit = packed(&dir, 3, 0, false, &docs);
    let texts: [&[u8]; 3] = [b"alpha\nbeta\n", b"", "한글\n\n0\n".as_bytes()];
    assert_eq!(std::fs::read(dir.join("open.txt")).unwrap(), side_file(&unit.name, &texts), "the format of the side file");
    assert_eq!(read_open_text(&dir, &unit), Some(texts.iter().map(|t| t.to_vec()).collect()));
    assert_eq!(mode(&dir.join("open.txt")), 0o600);

    let good = std::fs::read(dir.join("open.txt")).unwrap();
    let put = |bytes: &[u8]| std::fs::write(dir.join("open.txt"), bytes).unwrap();
    let mut flipped = good.clone();
    flipped[good.len() / 2] ^= 1;
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("empty", Vec::new()),
        ("cut by a byte", good[..good.len() - 1].to_vec()),
        ("grown by a byte", [good.clone(), b"x".to_vec()].concat()),
        ("a byte changed", flipped),
        ("the side file of another unit", side_file("u9k9.fm", &texts)),
        ("fewer texts than the unit has conversations", side_file(&unit.name, &texts[..2])),
        ("more texts than the unit has conversations", side_file(&unit.name, &[texts[0], texts[1], texts[2], b"x"])),
        ("a text where a big conversation is", side_file(&unit.name, &[texts[0], b"text", texts[2]])),
        ("a length that is longer than the file", side_file(&unit.name, &[texts[0], texts[1]]).iter().copied().chain(*b"99\n").collect()),
        ("bytes after the last text under a sum that is right for them", {
            let mut body = good[..good.len() - TRAILER].to_vec();
            body.extend_from_slice(b"tail\n");
            let sum = lico_fmindex::checksum(&body);
            body.extend_from_slice(format!("sum {sum:016x}\n").as_bytes());
            body
        }),
    ];
    for (what, bytes) in &cases {
        put(bytes);
        assert_eq!(read_open_text(&dir, &unit), None, "{what}");
    }
    put(&good);
    assert!(read_open_text(&dir, &unit).is_some());
    assert!(read_open_text_within(&dir, &unit, good.len() as u64).is_some(), "a side file of exactly the bound is read");
    assert_eq!(read_open_text_within(&dir, &unit, good.len() as u64 - 1), None, "one byte over the bound is not");
    std::fs::rename(dir.join("open.txt"), dir.join("real.bin")).unwrap();
    symlink(dir.join("real.bin"), dir.join("open.txt")).unwrap();
    assert_eq!(read_open_text(&dir, &unit), None, "a link is not followed");
    std::fs::remove_file(dir.join("open.txt")).unwrap();
    assert_eq!(read_open_text(&dir, &unit), None, "missing");
}

#[test]
fn a_conversation_that_is_too_long_is_a_kind_of_its_own_in_the_packer_the_table_and_the_side_file() {
    let state = State::new();
    let dir = state.dir();
    let mut packer = Packer::new(40);
    packer.push(stamp("a:1", 1, 1), Some(b"alpha\n".to_vec()));
    packer.push_long(stamp("a:2", 2, 2));
    packer.push(stamp("a:3", 3, 3), None);
    assert_eq!(packer.docs().iter().map(|d| d.kind).collect::<Vec<_>>(), [Kind::Text, Kind::Long, Kind::Big]);
    assert!(!packer.full(), "a long one and a big one count one byte each: no text of theirs is kept");
    let unit = packer.flush(&dir, 4, 0, false).unwrap();
    let manifest = Manifest { built: 1, left: 0, units: vec![unit.clone()] };
    let text = manifest.render().unwrap();
    assert!(text.contains("d t 1 1 a:1\nd l 2 2 a:2\nd b 3 3 a:3\nend 1 3\n"), "{text}");
    assert_eq!(Manifest::parse(&text), Some(manifest));
    assert_eq!(Manifest::parse(&text.replace("d l 2 2", "d L 2 2")), None, "t, b and l are the only kinds");
    assert_eq!(read_open_text(&dir, &unit), Some(vec![b"alpha\n".to_vec(), Vec::new(), Vec::new()]));
    std::fs::write(dir.join("open.txt"), side_file(&unit.name, &[b"alpha\n", b"text", b""])).unwrap();
    assert_eq!(read_open_text(&dir, &unit), None, "a text where a long conversation is");
}

#[test]
fn a_long_conversation_is_kept_whatever_the_words_and_is_marked_only_when_its_unit_was_opened() {
    let state = State::new();
    let mut packer = Packer::new(UNIT_BYTES);
    packer.push(stamp("c:one", 1, 1), Some(b"alpha\n".to_vec()));
    packer.push_long(stamp("c:long", 2, 2));
    let unit = packer.flush(&state.dir(), 7, 0, true).unwrap();
    let manifest = Manifest { built: 1, left: 0, units: vec![unit] };
    let covered = cover(&manifest, &[stamp("c:one", 1, 1), stamp("c:long", 2, 2), stamp("c:new", 9, 9)]);
    let n = narrow(state.path(), &manifest, &covered, &terms("nowhere"), far());
    assert_eq!((n.keep, n.likely, n.long, n.ruled_out), (vec![false, true, true], vec![false, false, false], vec![false, true, false], 1), "no text holds the word: the long one is kept, as the index cannot speak of it, and it is marked; the new one is not in a unit");
    let n = narrow(state.path(), &manifest, &covered, &terms("alpha"), far());
    assert_eq!((n.keep, n.likely, n.long), (vec![true, true, true], vec![true, false, false], vec![false, true, false]), "the one that holds the word is named, the long one is left to be marked as long");
    // a unit whose file is not there says nothing of its conversations, the long one included: it is not marked
    let other = State::new();
    other.dir();
    let n = narrow(other.path(), &manifest, &covered, &terms("nowhere"), far());
    assert_eq!((n.keep, n.long, n.unusable), (vec![true, true, true], vec![false, false, false], 1));
}

#[test]
fn a_record_cut_in_pieces_is_a_run_of_documents_in_the_packer_the_table_and_the_side_file() {
    let state = State::new();
    let dir = state.dir();
    let mut packer = Packer::new(22);
    packer.push(stamp("a:1", 1, 1), Some(b"alpha\n".to_vec()));
    assert!(!packer.full());
    packer.push_pieces(stamp("a:2", 2, 2), vec![Some(b"first piece\n".to_vec()), None, Some(Vec::new())]);
    assert!(packer.full(), "the text of the pieces is counted as the text of any other conversation is (7 and 15 bytes are 22)");
    packer.push_pieces(stamp("a:3", 3, 3), Vec::new());
    packer.push_pieces(stamp("a:4", 4, 4), vec![Some(vec![b'x'; 5]); hist_pieces::MAX_PIECES + 1]);
    let piece = |k, text| Kind::Piece { k, of: 3, text };
    assert_eq!(packer.docs().iter().map(|d| d.kind).collect::<Vec<_>>(), [Kind::Text, piece(0, true), piece(1, false), piece(2, true), Kind::Long, Kind::Long], "a record of no piece, or of more than a record has, is `Long`; a piece with no text is one with none");
    let unit = packer.flush(&dir, 4, 0, false).unwrap();
    let manifest = Manifest { built: 1, left: 0, units: vec![unit.clone()] };
    let text = manifest.render().unwrap();
    assert!(text.contains("d t 1 1 a:1\nd p0/3 2 2 a:2\nd P1/3 2 2 a:2\nd p2/3 2 2 a:2\nd l 3 3 a:3\nd l 4 4 a:4\nend 1 6\n"), "{text}");
    assert_eq!(Manifest::parse(&text), Some(manifest));
    assert_eq!(read_open_text(&dir, &unit), Some(vec![b"alpha\n".to_vec(), b"first piece\n".to_vec(), Vec::new(), Vec::new(), Vec::new(), Vec::new()]), "the text of a piece is kept in the side file, as that of any other document is");
    let wrong: [&[u8]; 6] = [b"alpha\n", b"first piece\n", b"text", b"", b"", b""];
    std::fs::write(dir.join("open.txt"), side_file(&unit.name, &wrong)).unwrap();
    assert_eq!(read_open_text(&dir, &unit), None, "a text where a piece that has none is");
    assert!(Kind::Piece { k: 0, of: 2, text: true }.has_text() && Kind::Text.has_text() && !Kind::Piece { k: 1, of: 2, text: false }.has_text() && !Kind::Big.has_text() && !Kind::Long.has_text());
}

#[test]
fn a_conversation_is_covered_at_its_first_piece_and_one_whose_record_was_written_since_is_not_covered() {
    let manifest = sample();
    let (cut, plain) = (stamp("claude:ooo", 7, 8), stamp("agy:ccc", 0, 0));
    assert_eq!(cover(&manifest, &[cut.clone(), plain, stamp("claude:ooo", 7, 9), stamp("claude:ooo", 8, 8)]), [Some((1, 1)), Some((1, 0)), None, None], "the record is where its first piece is; a record that was written since is no longer the one the pieces were read from");
}

#[test]
fn a_record_cut_in_pieces_is_ruled_out_by_its_words_named_piece_by_piece_and_marked_only_when_its_unit_was_opened() {
    let state = State::new();
    let mut packer = Packer::new(UNIT_BYTES);
    packer.push(stamp("c:one", 1, 1), Some(b"alpha\n".to_vec()));
    packer.push_pieces(stamp("c:cut", 2, 2), vec![Some(b"beta gamma\n".to_vec()), Some(b"beta\nalpha\n".to_vec()), Some(b"delta\n".to_vec())]);
    packer.push_long(stamp("c:long", 3, 3));
    let unit = packer.flush(&state.dir(), 7, 0, true).unwrap();
    let manifest = Manifest { built: 1, left: 0, units: vec![unit] };
    let all = [stamp("c:one", 1, 1), stamp("c:cut", 2, 2), stamp("c:long", 3, 3)];
    let covered = cover(&manifest, &all);
    let ask = |query: &str| {
        let n = narrow(state.path(), &manifest, &covered, &terms(query), far());
        (n.keep, n.pieces, n.long, n.ruled_out)
    };
    assert_eq!(ask("nowhere"), (vec![false, false, true], vec![Pieces::No, Pieces::Unknown, Pieces::No], vec![false, false, true], 2), "no text holds the word: the record is ruled out as any other with a text is");
    assert_eq!(ask("beta"), (vec![false, true, true], vec![Pieces::No, Pieces::Named(0b011), Pieces::No], vec![false, false, true], 1), "two pieces hold the word: they are the ones named");
    assert_eq!(ask("beta alpha").0, [false, true, true], "the second piece holds both words");
    assert_eq!(ask("beta alpha").1[1], Pieces::Named(0b010), "and it is the only one named");
    assert_eq!(ask("gamma delta").0, [false, false, true], "each word is in a piece of its own and no single piece holds both: the record is ruled out, though it holds them both");
    // a unit whose file is not there says nothing of its conversations, the cut one included: it is not marked, and it is kept
    let other = State::new();
    other.dir();
    let n = narrow(other.path(), &manifest, &covered, &terms("nowhere"), far());
    assert_eq!((n.keep, n.pieces, n.unusable), (vec![true, true, true], vec![Pieces::No; 3], 1));
}

#[test]
fn a_legacy_v3_manifest_is_loaded_as_legacy_and_its_big_and_long_entries_are_excluded_from_cover() {
    let state = State::new();
    let dir = state.dir();
    let v4 = sample().render().unwrap();
    let v3 = v4.replace("lico-hist-index 4", "lico-hist-index 3");
    std::fs::write(dir.join("manifest"), &v3).unwrap();
    assert_eq!(load(state.path()), None, "strict load rejects v3");
    let (loaded, legacy) = load_any(state.path()).expect("load_any accepts v3 for migration");
    assert!(legacy && loaded == sample());
    let wanted = vec![
        stamp("claude:aaa@work", 10, -5),              // Kind::Text
        stamp("codex:bbb", 20, 1_700_000_000_123_456_789), // Kind::Big
        stamp("claude:ooo", 7, 8),                     // Kind::Piece
    ];
    assert_eq!(cover_usable(&loaded, &wanted, false), vec![Some((0, 0)), Some((0, 1)), Some((1, 1))]);
    assert_eq!(cover_usable(&loaded, &wanted, true), vec![Some((0, 0)), None, Some((1, 1))], "Big/Long entries are excluded on legacy upgrade");
    store(&dir, &sample()).unwrap();
    assert_eq!(load_any(state.path()), Some((sample(), false)), "v4 is not legacy");
}

#[path = "hist_corpus_narrow_tests.rs"]
mod narrow;

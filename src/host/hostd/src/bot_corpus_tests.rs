//! Tests of the corpus of a pinned Bot's folder (`bot_corpus.rs`): the manifest and what refuses it, which files an index covers, what a segment must be to be used, and which files the narrowing leaves out.
//!
//! The segments are real files of a temporary state folder, made by the real `Fm`. The model of the narrowing is written here, from the rule of the module (the rarest word, the files that hold it in
//! their text or their path), on plain strings; the answer of `narrow` must be the model's, file for file.

use super::*;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Once;
use std::time::Duration;

static N: AtomicUsize = AtomicUsize::new(0);
const ID: &str = "0123456789ab";

extern "C" {
    fn umask(mask: u32) -> u32;
}

/// The test binary runs with the umask most people have, whatever the shell it was started from: under 077 a file made with a mode that is too wide could not be told from one that is right.
fn usual_umask() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        unsafe { umask(0o022) };
    });
}

/// A state folder of its own under the temporary directory, removed with the value.
struct State(PathBuf);

impl State {
    fn new() -> State {
        usual_umask();
        let dir = std::env::temp_dir().join(format!("lico-corpus-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        State(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn dir(&self) -> PathBuf {
        make_dir(&self.0, ID).unwrap()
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

/// A segment of `docs` (path, text that is folded already) written under `name`; the documents have the sizes of their texts and the times 1, 2, 3.
fn segment(state: &Path, name: &str, docs: &[(&str, &str)]) -> Segment {
    let texts: Vec<&[u8]> = docs.iter().map(|(_, t)| t.as_bytes()).collect();
    segment_of(state, name, docs, &Fm::build(&texts).unwrap())
}

/// The same for an index that the caller made.
fn segment_of(state: &Path, name: &str, docs: &[(&str, &str)], fm: &Fm) -> Segment {
    let bytes = fm.to_bytes();
    write_private(&make_dir(state, ID).unwrap(), name, &bytes).unwrap();
    let sum = u64::from_le_bytes(bytes[bytes.len() - 8..].try_into().unwrap());
    let docs = docs.iter().enumerate().map(|(k, (rel, t))| Doc { rel: rel.to_string(), size: t.len() as u64, mtime_ns: k as i64 + 1 }).collect();
    Segment { name: name.to_string(), bytes: bytes.len() as u64, sum, docs }
}

fn manifest_of(segments: Vec<Segment>) -> Manifest {
    Manifest { root: "/work/tree".to_string(), built: 1_700_000_000, left: 3, segments }
}

/// Every document of the manifest as a candidate the search has listed, as it is.
fn candidates_of(manifest: &Manifest) -> Vec<Candidate> {
    manifest.segments.iter().flat_map(|s| s.docs.iter()).map(|d| Candidate { rel: d.rel.clone(), size: d.size, mtime_ns: d.mtime_ns }).collect()
}

fn sample() -> Manifest {
    let doc = |rel: &str, size: u64, mtime_ns: i64| Doc { rel: rel.to_string(), size, mtime_ns };
    manifest_of(vec![
        Segment { name: "s1k0.fm".to_string(), bytes: 4096, sum: 0xdead_beef_0123_4567, docs: vec![doc("src/main.rs", 120, 1_700_000_000_123_456_789), doc("검색/문서 하나.md", 0, -5), doc("a.txt", 7, 0)] },
        Segment { name: "s1k1.fm".to_string(), bytes: 8, sum: 1, docs: vec![doc("b.txt", 1, 1), doc("z/y/x.rs", 99, 2)] },
    ])
}

#[test]
fn a_manifest_is_written_and_read_back_as_it_was() {
    let manifest = sample();
    let text = manifest.render().unwrap();
    assert!(text.starts_with("lico-bot-index 1\nroot /work/tree\nbuilt 1700000000\nleft 3\nsegment s1k0.fm 4096 deadbeef01234567 3\nd 120 1700000000123456789 src/main.rs\n"), "{text}");
    assert!(text.ends_with("d 99 2 z/y/x.rs\nend 2 5\n"), "{text}");
    assert_eq!(Manifest::parse(&text), Some(manifest.clone()));
    assert_eq!(manifest.docs(), 5);
    let none = Manifest { segments: Vec::new(), ..manifest };
    assert_eq!(Manifest::parse(&none.render().unwrap()), Some(none), "a folder with nothing to cover is a manifest too");
}

#[test]
fn a_manifest_that_is_not_whole_or_not_as_it_is_written_is_refused() {
    let good = sample().render().unwrap();
    let lines: Vec<&str> = good.lines().collect();
    for k in 0..lines.len() {
        assert!(Manifest::parse(&format!("{}\n", lines[..k].join("\n"))).is_none(), "cut after {k} lines");
    }
    assert!(Manifest::parse(good.trim_end_matches('\n')).is_none(), "no newline at the end");
    for k in 1..lines.len() {
        let mut less = lines.clone();
        less.remove(k);
        assert!(Manifest::parse(&format!("{}\n", less.join("\n"))).is_none(), "line {k} left out: {}", lines[k]);
        let mut more = lines.clone();
        more.insert(k, lines[k]);
        assert!(Manifest::parse(&format!("{}\n", more.join("\n"))).is_none(), "line {k} twice: {}", lines[k]);
    }
    let edits: [(&str, &str); 22] = [
        ("end 2 5", "end 2 6"),
        ("end 2 5", "end 1 5"),
        ("lico-bot-index 1", "lico-bot-index 2"),
        ("segment s1k0.fm 4096 deadbeef01234567 3", "segment s1k0.fm 4096 deadbeef01234567 2"),
        ("segment s1k0.fm 4096 deadbeef01234567 3", "segment s1k0.fm 4096 deadbeef01234567 0"),
        ("segment s1k0.fm 4096 deadbeef01234567 3", "segment s1k0.fm 4096 deadbeef01234567 3 x"),
        ("segment s1k0.fm 4096 deadbeef01234567 3", "segment s1k0.fm 4096 nothex 3"),
        ("segment s1k0.fm 4096 deadbeef01234567 3", "segment s1k0.fm 4096 deadbeef01234567 200000"),
        ("segment s1k1.fm", "segment s1k0.fm"),
        ("segment s1k0.fm", "segment ../s1k0.fm"),
        ("segment s1k0.fm", "segment S1k0.fm"),
        ("segment s1k0.fm", "segment s1k0.fm.fm"),
        ("segment s1k0.fm", "segment x1k0.fm"),
        ("segment s1k0.fm", "segment s1 k0.fm"),
        ("d 120 1700000000123456789 src/main.rs", "d 120 1700000000123456789 ../main.rs"),
        ("d 120 1700000000123456789 src/main.rs", "d 120 1700000000123456789 /src/main.rs"),
        ("d 120 1700000000123456789 src/main.rs", "d 120 1700000000123456789 src//main.rs"),
        ("d 120 1700000000123456789 src/main.rs", "d 120 1700000000123456789 ./main.rs"),
        ("d 120 1700000000123456789 src/main.rs", "d x 1700000000123456789 src/main.rs"),
        ("d 99 2 z/y/x.rs", "d 99 2 a.txt"),
        ("left 3", "left x"),
        ("root /work/tree", "root"),
    ];
    for (from, to) in edits {
        assert!(good.contains(from), "{from}");
        assert!(Manifest::parse(&good.replacen(from, to, 1)).is_none(), "{from} -> {to}");
    }
    for control in ["\t", "\r", "\x01", "\x7f"] {
        let to = format!("d 120 1700000000123456789 src/ma{control}in.rs");
        assert!(Manifest::parse(&good.replacen("d 120 1700000000123456789 src/main.rs", &to, 1)).is_none(), "a control character in a path: {control:?}");
    }
    let many = |count: usize| {
        let mut text = String::from("lico-bot-index 1
root /work/tree
built 1
left 0
");
        for k in 0..count {
            text.push_str(&format!("segment s{k}.fm 1 {k:016x} 1
d 1 1 f{k}.txt
"));
        }
        text.push_str(&format!("end {count} {count}
"));
        text
    };
    assert!(Manifest::parse(&many(MAX_SEGMENTS)).is_some(), "as many segments as the bound is a manifest");
    assert!(Manifest::parse(&many(MAX_SEGMENTS + 1)).is_none(), "one more is not");
    let long = format!("segment s{}.fm", "1".repeat(40));
    assert!(Manifest::parse(&good.replacen("segment s1k0.fm", &long, 1)).is_none(), "a name of 44 characters");
    let exact = format!("segment s{}.fm", "1".repeat(36));
    assert!(Manifest::parse(&good.replacen("segment s1k0.fm", &exact, 1)).is_some(), "a name of exactly 40 characters is a name");
    let empty = good.replacen("end 2 5", "segment s1k9.fm 10 0123456789abcdef 0\nend 3 5", 1);
    assert!(empty.contains("s1k9.fm") && Manifest::parse(&empty).is_none(), "a segment of no files");
    assert!(Manifest::parse("").is_none() && Manifest::parse("\n").is_none());
}

#[test]
fn a_control_character_in_the_folder_or_a_path_is_not_written() {
    let mut manifest = sample();
    manifest.segments[0].docs[0].rel = "two\nlines.txt".to_string();
    assert!(manifest.render().is_none());
    let mut manifest = sample();
    manifest.segments[1].docs[1].rel = "tab\there.txt".to_string();
    assert!(manifest.render().is_none());
    let mut manifest = sample();
    manifest.root = "/work/a\nb".to_string();
    assert!(manifest.render().is_none());
    assert!(store(&State::new().dir(), &manifest).is_err(), "the manifest is not written either");
}

#[test]
fn the_manifest_is_loaded_only_when_it_is_a_plain_whole_file_of_this_folder() {
    let state = State::new();
    assert!(load(state.path(), ID, "/work/tree").is_none(), "nothing there");
    let dir = state.dir();
    store(&dir, &sample()).unwrap();
    assert_eq!(load(state.path(), ID, "/work/tree"), Some(sample()));
    assert!(load(state.path(), ID, "/work/other").is_none(), "made for another folder");
    for bad in ["", "0123456789A", "0123456789abc", "../../etc", "0123456789a/"] {
        assert!(load(state.path(), bad, "/work/tree").is_none(), "{bad:?}");
        assert!(dir_of(state.path(), bad).is_none(), "{bad:?}");
    }
    std::fs::write(dir.join("manifest"), sample().render().unwrap().replace("end 2 5", "end 2 4")).unwrap();
    assert!(load(state.path(), ID, "/work/tree").is_none(), "not whole");
    std::fs::write(dir.join("manifest"), [0xff, 0xfe, b'\n']).unwrap();
    assert!(load(state.path(), ID, "/work/tree").is_none(), "not text");
    std::fs::remove_file(dir.join("manifest")).unwrap();
    store(&dir, &sample()).unwrap();
    std::fs::rename(dir.join("manifest"), dir.join("real")).unwrap();
    symlink(dir.join("real"), dir.join("manifest")).unwrap();
    assert!(load(state.path(), ID, "/work/tree").is_none(), "a link is not followed");
}

fn dir_of(state: &Path, id: &str) -> Option<PathBuf> {
    dir(state, id)
}

#[test]
fn a_file_is_covered_by_the_same_path_size_and_time_and_by_nothing_else() {
    let manifest = sample();
    let same = |rel: &str, size: u64, mtime_ns: i64| Candidate { rel: rel.to_string(), size, mtime_ns };
    let listed = vec![
        same("src/main.rs", 120, 1_700_000_000_123_456_789), // covered, segment 0 document 0
        same("src/main.rs", 121, 1_700_000_000_123_456_789), // another size
        same("src/main.rs", 120, 1_700_000_000_123_456_790), // one nanosecond later
        same("src/new.rs", 120, 1_700_000_000_123_456_789),  // not in the index
        same("z/y/x.rs", 99, 2),                             // covered, segment 1 document 1
        same("검색/문서 하나.md", 0, -5),                    // covered, an empty file
        same("SRC/MAIN.RS", 120, 1_700_000_000_123_456_789), // a path is not folded
    ];
    assert_eq!(cover(&manifest, &listed), vec![Some((0, 0)), None, None, None, Some((1, 1)), Some((0, 1)), None]);
    assert_eq!(cover(&manifest, &[]), Vec::<Option<(usize, usize)>>::new());
}

/// A good segment of three documents, the manifest that names it, and the candidates; a query for a word that only the second document holds.
fn one_segment(state: &Path) -> (Manifest, Vec<Candidate>) {
    let seg = segment(state, "s9k0.fm", &[("one.txt", "alpha beta\n"), ("two.txt", "gamma rarely\n"), ("three.txt", "beta delta\n")]);
    let manifest = manifest_of(vec![seg]);
    let listed = candidates_of(&manifest);
    (manifest, listed)
}

#[test]
fn a_segment_is_used_only_when_it_is_the_file_the_manifest_says() {
    let query = terms("rarely");
    let check = |what: &str, state: &Path, manifest: &Manifest, listed: &[Candidate], used: bool| {
        let narrowed = narrow(state, ID, manifest, &cover(manifest, listed), &query, far());
        if used {
            assert_eq!((narrowed.keep.as_slice(), narrowed.dropped, narrowed.unusable), (&[false, true, false][..], 2, 0), "{what}");
        } else {
            assert!(narrowed.keep.iter().all(|k| *k), "{what}: every file stays in");
            assert_eq!((narrowed.dropped, narrowed.unusable), (0, 1), "{what}");
        }
    };
    let state = State::new();
    let (manifest, listed) = one_segment(state.path());
    check("a good segment", state.path(), &manifest, &listed, true);
    let path = state.dir().join("s9k0.fm");
    let good = std::fs::read(&path).unwrap();

    let damaged = |what: &str, bytes: Vec<u8>| {
        let state = State::new();
        let (manifest, listed) = one_segment(state.path());
        std::fs::write(state.dir().join("s9k0.fm"), bytes).unwrap();
        check(what, state.path(), &manifest, &listed, false);
    };
    damaged("cut by one byte", good[..good.len() - 1].to_vec());
    damaged("longer by one byte", [good.clone(), vec![0]].concat());
    let mut flipped = good.clone();
    flipped[good.len() / 2] ^= 1;
    damaged("one byte changed", flipped);
    let other = Fm::build(&["gamma rarely\n", "alpha beta\n", "beta delta\n"]).unwrap().to_bytes();
    assert_eq!(other.len(), good.len(), "the same length, made of other texts");
    damaged("another index of the same length", other);
    damaged("nothing in it", Vec::new());

    let state = State::new();
    let (manifest, listed) = one_segment(state.path());
    std::fs::remove_file(state.dir().join("s9k0.fm")).unwrap();
    check("missing", state.path(), &manifest, &listed, false);
    std::fs::create_dir(state.dir().join("s9k0.fm")).unwrap();
    check("a folder", state.path(), &manifest, &listed, false);

    let state = State::new();
    let (manifest, listed) = one_segment(state.path());
    std::fs::rename(state.dir().join("s9k0.fm"), state.dir().join("real.bin")).unwrap();
    symlink(state.dir().join("real.bin"), state.dir().join("s9k0.fm")).unwrap();
    check("a link is not followed", state.path(), &manifest, &listed, false);

    let state = State::new();
    let (mut manifest, listed) = one_segment(state.path());
    manifest.segments[0].docs.pop();
    check("the manifest lists fewer documents than the segment has", state.path(), &manifest, &listed[..2], false);
}

/// The text of a document made of words of a small stock (lines of one to six words, and now and then a word glued to another).
fn random_text(rng: &mut Rng) -> String {
    const STOCK: [&str; 10] = ["alpha", "beta", "gamma", "delta", "한글", "색인", "ta", "x", "alphabet", "key"];
    let mut text = String::new();
    for _ in 0..rng.below(5) {
        let words: Vec<String> = (0..1 + rng.below(6))
            .map(|_| {
                let word = STOCK[rng.below(STOCK.len())];
                if rng.below(6) == 0 { format!("{word}{}", STOCK[rng.below(STOCK.len())]) } else { word.to_string() }
            })
            .collect();
        text.push_str(&words.join(" "));
        text.push('\n');
    }
    text
}

/// How many times `needle` is in `haystack`, overlapping places counted.
fn places_of(haystack: &[u8], needle: &[u8]) -> usize {
    (0..haystack.len()).filter(|&at| haystack[at..].starts_with(needle)).count()
}

/// What `narrow` must keep, written from the rule: in each segment the rarest word (the fewest places in the text plus paths that hold it; the first of equals), the files that hold it in their text or path.
fn model(manifest: &Manifest, texts: &[Vec<String>], query: &Terms) -> Vec<bool> {
    let mut keep = Vec::new();
    for (seg, texts) in manifest.segments.iter().zip(texts) {
        let joined: Vec<u8> = texts.iter().flat_map(|t| t.bytes().chain([0xFF])).collect();
        let paths: Vec<String> = seg.docs.iter().map(|d| bot_find::fold(&d.rel).into_owned()).collect();
        let mut pivot: Option<(usize, &str, usize)> = None;
        for word in query.words() {
            let places = places_of(&joined, word.as_bytes());
            let cost = places + paths.iter().filter(|p| p.contains(word.as_str())).count();
            if pivot.is_none_or(|(best, _, _)| cost < best) {
                pivot = Some((cost, word, places));
            }
        }
        let (_, word, places) = pivot.unwrap();
        for (text, path) in texts.iter().zip(&paths) {
            keep.push(places > MAX_ROWS || text.contains(word) || path.contains(word));
        }
    }
    keep
}

#[test]
fn narrowing_keeps_exactly_the_files_that_hold_the_rarest_word_in_their_text_or_path() {
    let mut rng = Rng(0x1234_5678_9abc_def1);
    let (mut narrowed_some, mut asked) = (0, 0);
    for round in 0..8 {
        let state = State::new();
        let mut texts: Vec<Vec<String>> = Vec::new();
        let mut segments = Vec::new();
        for s in 0..1 + rng.below(3) {
            let docs: Vec<(String, String)> = (0..1 + rng.below(9)).map(|k| (format!("{}/f{k}-{}.txt", ["alpha", "dir", "한글", "Beta"][rng.below(4)], round + s), random_text(&mut rng))).collect();
            let docs_ref: Vec<(&str, &str)> = docs.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
            segments.push(segment(state.path(), &format!("s{round}k{s}.fm"), &docs_ref));
            texts.push(docs.into_iter().map(|(_, t)| t).collect());
        }
        let manifest = manifest_of(segments);
        let listed = candidates_of(&manifest);
        let covered = cover(&manifest, &listed);
        assert!(covered.iter().all(Option::is_some));
        for _ in 0..60 {
            let words = ["alpha", "beta", "gamma", "delta", "한글", "색인", "ta", "x", "alphabet", "key", "zzz", "dir", "ALPHA", "f1", "txt"];
            let query: Vec<&str> = (0..1 + rng.below(3)).map(|_| words[rng.below(words.len())]).collect();
            let query = terms(&query.join(" "));
            let narrowed = narrow(state.path(), ID, &manifest, &covered, &query, far());
            assert_eq!(narrowed.unusable, 0);
            let expected = model(&manifest, &texts, &query);
            assert_eq!(narrowed.keep, expected, "{:?}", query.words());
            assert_eq!(narrowed.dropped, expected.iter().filter(|k| !**k).count());
            // what matters most: a file that holds every word (in its text or its path) is never left out
            let flat: Vec<(&Doc, &String)> = manifest.segments.iter().zip(&texts).flat_map(|(s, t)| s.docs.iter().zip(t)).collect();
            for (c, (doc, text)) in flat.iter().enumerate() {
                let path = bot_find::fold(&doc.rel);
                if query.words().iter().all(|w| text.contains(w.as_str()) || path.contains(w.as_str())) {
                    assert!(narrowed.keep[c], "{:?} must stay in for {}", query.words(), doc.rel);
                }
            }
            asked += 1;
            narrowed_some += usize::from(narrowed.dropped > 0);
        }
    }
    assert!(narrowed_some * 3 > asked, "the narrowing did something in only {narrowed_some} of {asked} queries");
}

#[test]
fn a_file_that_is_not_covered_is_always_kept_and_a_word_that_is_too_common_narrows_nothing() {
    let state = State::new();
    let common = "a ".repeat(MAX_ROWS + 4);
    let seg = segment(state.path(), "s7k0.fm", &[("many.txt", common.as_str()), ("few.txt", "b rare\n"), ("none.txt", "c\n")]);
    let manifest = manifest_of(vec![seg]);
    let mut listed = candidates_of(&manifest);
    listed.push(Candidate { rel: "new.txt".to_string(), size: 1, mtime_ns: 1 }); // not in the manifest
    let covered = cover(&manifest, &listed);
    assert_eq!(covered.iter().filter(|c| c.is_some()).count(), 3);

    let narrowed = narrow(state.path(), ID, &manifest, &covered, &terms("a"), far());
    assert_eq!((narrowed.keep.as_slice(), narrowed.dropped), (&[true; 4][..], 0), "{} places of `a` are too many to tell the files apart", MAX_ROWS + 4);
    let narrowed = narrow(state.path(), ID, &manifest, &covered, &terms("a rare"), far());
    assert_eq!((narrowed.keep.as_slice(), narrowed.dropped), (&[false, true, false, true][..], 2), "the rarest word takes over, and the new file stays in");
    let narrowed = narrow(state.path(), ID, &manifest, &covered, &terms("zq"), far());
    assert_eq!((narrowed.keep.as_slice(), narrowed.dropped), (&[false, false, false, true][..], 3), "no file holds it: the covered files are all left out, the new one is not");
    let nothing = narrow(state.path(), ID, &manifest, &[None; 4], &terms("rare"), far());
    assert_eq!((nothing.keep.as_slice(), nothing.dropped, nothing.unusable), (&[true; 4][..], 0, 0), "files that nothing covers are read, and no segment is opened for them");
}

#[test]
fn an_index_that_is_not_whole_narrows_nothing() {
    let state = State::new();
    let docs: Vec<(String, String)> = (0..40).map(|k| (format!("f{k:02}.txt"), if k % 2 == 0 { format!("shared words of file {k}\n") } else { format!("something else in file {k}\n") })).collect();
    let refs: Vec<(&str, &str)> = docs.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    let texts: Vec<&[u8]> = refs.iter().map(|(_, t)| t.as_bytes()).collect();
    let whole = Fm::build(&texts).unwrap();
    assert!(whole.documents(b"shared", MAX_ROWS).complete);
    let broken = Fm::build(&texts).unwrap().with_the_kept_rows_moved();
    assert!(!broken.documents(b"shared", MAX_ROWS).complete, "an index with its kept rows moved is a valid file whose answer is not whole");
    let manifest = manifest_of(vec![segment_of(state.path(), "s1k0.fm", &refs, &broken)]);
    let covered = cover(&manifest, &candidates_of(&manifest));
    let narrowed = narrow(state.path(), ID, &manifest, &covered, &terms("shared"), far());
    assert_eq!((narrowed.dropped, narrowed.unusable, narrowed.keep.iter().filter(|k| **k).count()), (0, 0, 40), "an answer that is not whole leaves every file in");
    let manifest = manifest_of(vec![segment_of(state.path(), "s2k0.fm", &refs, &whole)]);
    let covered = cover(&manifest, &candidates_of(&manifest));
    let narrowed = narrow(state.path(), ID, &manifest, &covered, &terms("shared"), far());
    assert_eq!((narrowed.dropped, narrowed.keep.iter().filter(|k| **k).count()), (20, 20), "the same words through a whole index leave out the files that cannot hold them");
}

#[test]
fn a_segment_that_holds_none_of_the_files_of_a_search_is_not_opened() {
    let state = State::new();
    let seg = segment(state.path(), "s8k0.fm", &[("a.txt", "x\n")]);
    std::fs::remove_file(state.dir().join("s8k0.fm")).unwrap();
    let manifest = manifest_of(vec![seg]);
    let none = narrow(state.path(), ID, &manifest, &[None], &terms("x"), far());
    assert_eq!((none.keep.as_slice(), none.dropped, none.unusable), (&[true][..], 0, 0), "no file of the search is in the segment: it is not asked for, and a missing one counts for nothing");
    let some = narrow(state.path(), ID, &manifest, &[Some((0, 0))], &terms("x"), far());
    assert_eq!((some.keep.as_slice(), some.dropped, some.unusable), (&[true][..], 0, 1), "a file of the search is in it: the missing segment is counted and the file is read");
}

#[test]
fn the_deadline_leaves_the_rest_of_the_files_in() {
    let state = State::new();
    let (manifest, listed) = one_segment(state.path());
    let covered = cover(&manifest, &listed);
    let late = narrow(state.path(), ID, &manifest, &covered, &terms("rarely"), Instant::now());
    assert_eq!((late.keep.as_slice(), late.dropped, late.unusable), (&[true, true, true][..], 0, 0));
    let in_time = narrow(state.path(), ID, &manifest, &covered, &terms("rarely"), far());
    assert_eq!(in_time.dropped, 2);
    let bad_id = narrow(state.path(), "not-an-id", &manifest, &covered, &terms("rarely"), far());
    assert_eq!((bad_id.keep.as_slice(), bad_id.dropped), (&[true, true, true][..], 0), "no folder, no narrowing");
}

#[test]
fn the_files_of_a_bot_are_private_and_a_sweep_removes_only_what_the_manifest_does_not_name() {
    let state = State::new();
    let dir = state.dir();
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&dir), 0o700);
    let manifest = manifest_of(vec![segment(state.path(), "s1k0.fm", &[("a.txt", "x\n")])]);
    store(&dir, &manifest).unwrap();
    assert_eq!(mode(&dir.join("manifest")), 0o600);
    assert_eq!(mode(&dir.join("s1k0.fm")), 0o600);
    assert!(!dir.join("manifest.tmp").exists(), "the temporary file was renamed");
    for name in ["s2k0.fm", "s2k1.fm", "manifest.tmp", "s3k0.fm.tmp", "notes.txt", "S4.fm", "x.fm"] {
        std::fs::write(dir.join(name), b"x").unwrap();
    }
    sweep(&dir, Some(&manifest));
    let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    left.sort_unstable();
    assert_eq!(left, ["S4.fm", "manifest", "notes.txt", "s1k0.fm", "x.fm"], "the segments of other builds and the temporary files are gone, a name that is no segment's is left alone");
    sweep(&dir, None);
    let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    left.sort_unstable();
    assert_eq!(left, ["S4.fm", "manifest", "notes.txt", "x.fm"], "with no manifest every segment is garbage");
    sweep(&dir.join("missing"), None); // a folder that is not there is no error
}

#[test]
fn forgetting_removes_the_folder_and_a_name_that_is_no_id_makes_no_path() {
    let state = State::new();
    let dir = state.dir();
    store(&dir, &sample()).unwrap();
    forget(state.path(), ID);
    assert!(!dir.exists() && state.path().join("bot_index").exists(), "the folder of this Bot only");
    forget(state.path(), ID); // twice is no error
    forget(state.path(), "../..");
    assert!(state.path().exists());
    assert!(make_dir(state.path(), "../x").is_err() && make_dir(state.path(), "").is_err());
    assert!(id_ok("0123456789ab") && id_ok("ffffffffffff") && id_ok("000000000000"));
    for bad in ["", "0123456789a", "0123456789abc", "0123456789AB", "0123456789ag", "0123456789a/", " 123456789ab"] {
        assert!(!id_ok(bad), "{bad:?}");
    }
}

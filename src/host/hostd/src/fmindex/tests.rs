//! The tests of the FM-index (`M25-P28c-4`): the suffix array against a naive sort, the index against a naive scan (every place of every pattern, for small and for usual block sizes), the cuts, and the
//! file (round trip, every kind of damage), and the same file read through a map. The scan is the oracle: an index whose answers were never compared with a plain scan proves nothing (a lesson of the CBOT critiques).

use super::sais::{build_sa, validate_sa_len};
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A small deterministic generator (xorshift), so that a failure can be run again.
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

fn naive_sa(text: &[u8]) -> Vec<i32> {
    let mut v: Vec<i32> = (0..text.len() as i32).collect();
    v.sort_by(|&a, &b| text[a as usize..].cmp(&text[b as usize..]));
    v
}

/// Every place of `pattern` in the documents, overlapping ones too, as (document, offset), in order.
fn naive_places(docs: &[Vec<u8>], pattern: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    if pattern.is_empty() {
        return out;
    }
    for (d, doc) in docs.iter().enumerate() {
        for at in 0..doc.len() {
            if doc[at..].starts_with(pattern) {
                out.push((d, at));
            }
        }
    }
    out
}

/// Documents of random bytes (none is 0x00 or 0xFF) over an alphabet of `alpha` bytes.
fn random_docs(rng: &mut Rng, count: usize, longest: usize, alpha: usize) -> Vec<Vec<u8>> {
    (0..count).map(|_| (0..rng.below(longest + 1)).map(|_| 1 + rng.below(alpha) as u8).collect()).collect()
}

/// Patterns to ask: every part of the documents of 1 to 4 bytes (a sample of them), and some that are in none.
fn patterns_for(docs: &[Vec<u8>], rng: &mut Rng) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = vec![vec![0xFE], vec![1, 2, 3, 4, 5, 6, 7, 8, 9]];
    for doc in docs.iter().filter(|d| !d.is_empty()) {
        for _ in 0..4 {
            let at = rng.below(doc.len());
            let len = 1 + rng.below(4.min(doc.len() - at));
            out.push(doc[at..at + len].to_vec());
        }
    }
    out
}

#[test]
fn the_suffix_array_of_nothing_and_of_one_byte() {
    assert_eq!(build_sa(&[]).unwrap(), Vec::<i32>::new());
    assert_eq!(build_sa(&[0]).unwrap(), vec![0]);
}

#[test]
fn a_text_without_one_terminator_at_its_end_is_refused() {
    for bad in [&b"abc"[..], b"ab\x00c\x00", b"\x00a", b"a\x00b"] {
        assert_eq!(build_sa(bad), Err("terminator_not_unique_last"), "{bad:?}");
    }
}

#[test]
fn a_text_must_be_shorter_than_two_to_the_31_minus_one() {
    assert!(validate_sa_len(0).is_ok());
    assert!(validate_sa_len((1usize << 31) - 2).is_ok());
    for bad in [(1usize << 31) - 1, 1usize << 31, usize::MAX] {
        assert_eq!(validate_sa_len(bad), Err("text_too_long"), "n={bad}");
    }
}

#[test]
fn the_suffix_array_equals_a_naive_sort_on_small_and_tricky_texts() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for round in 0..2000usize {
        let n = 1 + rng.below(90);
        let alpha = [2usize, 3, 4, 254, 255][round % 5];
        let mut text: Vec<u8> = (0..n - 1).map(|_| 1 + rng.below(alpha) as u8).collect();
        if round % 11 == 0 {
            text.fill(0xFF);
        }
        text.push(0x00);
        assert_eq!(build_sa(&text).unwrap(), naive_sa(&text), "round={round} len={n}");
    }
}

#[test]
fn long_runs_and_periodic_texts_have_the_right_suffix_array() {
    for text in [vec![b'a'; 3000], b"ab".repeat(1500), b"abcabcabd".repeat(200)] {
        let mut text = text;
        text.push(0);
        assert_eq!(build_sa(&text).unwrap(), naive_sa(&text));
    }
}

#[test]
fn every_place_of_every_pattern_equals_a_naive_scan_for_small_and_usual_blocks() {
    let mut rng = Rng(0x1234_5678_9ABC_DEF1);
    for (round, (checkpoint, sample)) in [(1usize, 1usize), (2, 3), (4, 1), (8, 5), (16, 32), (64, 7), (1024, 32)].into_iter().enumerate() {
        for alpha in [2usize, 4, 40, 250] {
            let docs = random_docs(&mut rng, 3 + round, 60, alpha);
            let fm = Fm::build_with(&docs, checkpoint, sample).unwrap();
            assert_eq!(fm.docs(), docs.len());
            for pattern in patterns_for(&docs, &mut rng) {
                let truth = naive_places(&docs, &pattern);
                assert_eq!(fm.places(&pattern), truth, "checkpoint {checkpoint} sample {sample} alpha {alpha} pattern {pattern:?}");
                assert_eq!(fm.count(&pattern), truth.len());
            }
        }
    }
}

#[test]
fn a_word_is_never_found_across_two_documents_nor_by_its_separator() {
    let docs = vec![b"ab".to_vec(), b"cd".to_vec(), b"bc".to_vec()];
    let fm = Fm::build_with(&docs, 2, 2).unwrap();
    assert_eq!(fm.places(b"bc"), vec![(2, 0)]); // not (0, 1): the "b" of the first and the "c" of the second are two documents
    assert_eq!(fm.count(b"abcd"), 0);
    assert_eq!(fm.count(&[b'b', SEPARATOR, b'c']), 0);
    assert_eq!(fm.count(&[b'a', b'b', SEPARATOR]), 0);
    assert_eq!(fm.count(&[TERMINATOR]), 0);
    assert_eq!(fm.count(b""), 0);
}

#[test]
fn korean_words_are_found_where_they_are_and_in_longer_words() {
    let docs: Vec<Vec<u8>> = ["회의록 2026 결정 사항", "작업 디렉토리의 결정", "unrelated text", "결정결정"].iter().map(|s| s.as_bytes().to_vec()).collect();
    let fm = Fm::build_with(&docs, 4, 3).unwrap();
    for word in ["결정", "디렉토리", "회의", "사항", "정사", "결정결정", "없는말"] {
        assert_eq!(fm.places(word.as_bytes()), naive_places(&docs, word.as_bytes()), "{word}");
    }
    assert_eq!(fm.documents("결정".as_bytes(), 100).docs, vec![0, 1, 3]);
}

#[test]
fn no_documents_and_empty_documents() {
    let none: Vec<Vec<u8>> = Vec::new();
    let fm = Fm::build(&none).unwrap();
    assert_eq!((fm.len(), fm.docs(), fm.count(b"a")), (1, 0, 0));
    assert!(Fm::from_bytes(&fm.to_bytes()).unwrap() == fm);

    let docs = vec![Vec::new(), Vec::new(), b"x".to_vec(), Vec::new(), b"xy".to_vec()];
    let fm = Fm::build_with(&docs, 2, 2).unwrap();
    assert_eq!(fm.places(b"x"), vec![(2, 0), (4, 0)]);
    assert_eq!(fm.places(b"y"), vec![(4, 1)]);
    assert_eq!(fm.documents(b"x", 10).docs, vec![2, 4]);
}

#[test]
fn the_documents_are_distinct_in_order_and_a_cut_is_said() {
    let docs: Vec<Vec<u8>> = (0..30).map(|k| if k % 3 == 0 { b"ab ab ab".to_vec() } else { b"zz".to_vec() }).collect();
    let fm = Fm::build_with(&docs, 4, 4).unwrap();
    let all = fm.documents(b"ab", 1000);
    assert!(all.complete);
    assert_eq!((all.rows, all.docs.clone()), (30, (0..30).step_by(3).collect::<Vec<_>>()));
    let cut = fm.documents(b"ab", 5);
    assert!(!cut.complete, "5 of 30 places looked at");
    assert_eq!(cut.rows, 30);
    assert!(cut.docs.len() <= 5 && cut.docs.iter().all(|d| all.docs.contains(d)));
    let exact = fm.documents(b"ab", 30);
    assert!(exact.complete, "as many places as the pattern has is every place");
    assert_eq!(fm.documents(b"qq", 5), Found { docs: Vec::new(), rows: 0, complete: true });
}

#[test]
fn a_reserved_byte_and_a_bad_parameter_are_refused() {
    assert_eq!(Fm::build(&[vec![b'a', SEPARATOR]]).err(), Some("reserved_byte"));
    assert_eq!(Fm::build(&[vec![TERMINATOR]]).err(), Some("reserved_byte"));
    assert_eq!(Fm::build_with(&[b"a".to_vec()], 3, 4).err(), Some("checkpoint_not_power_of_two"));
    assert_eq!(Fm::build_with(&[b"a".to_vec()], 0, 4).err(), Some("checkpoint_not_power_of_two"));
    assert_eq!(Fm::build_with(&[b"a".to_vec()], 1 << 31, 4).err(), Some("checkpoint_not_power_of_two"));
    assert_eq!(Fm::build_with(&[b"a".to_vec()], 4, 0).err(), Some("sample_must_be_positive"));
}

#[test]
fn a_file_round_trips_and_answers_the_same_and_is_not_big() {
    let mut rng = Rng(77);
    let docs = random_docs(&mut rng, 40, 400, 60);
    let fm = Fm::build(&docs).unwrap();
    let bytes = fm.to_bytes();
    let back = Fm::from_bytes(&bytes).unwrap();
    assert!(back == fm);
    for pattern in patterns_for(&docs, &mut rng) {
        assert_eq!(back.places(&pattern), naive_places(&docs, &pattern));
    }
    assert!(bytes.len() < fm.len() * 3, "{} bytes for a text of {}", bytes.len(), fm.len());
}

/// The checksum of a file made again after it was edited by hand, so that only the structure is what refuses it.
fn reseal(mut bytes: Vec<u8>) -> Vec<u8> {
    bytes.truncate(bytes.len() - 8);
    let sum = checksum(&bytes);
    bytes.extend_from_slice(&sum.to_le_bytes());
    bytes
}

#[test]
fn the_checksum_sees_a_change_of_any_bit_at_any_length_and_a_cut_a_growth_or_two_words_that_traded_places() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    // lengths on both sides of the blocks of 32 bytes it takes eight bytes at a time, and the tail it takes a byte at a time
    for len in (0..=100usize).chain([255, 256, 257, 1000]) {
        let bytes: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        let sum = checksum(&bytes);
        assert_eq!(sum, checksum(&bytes.clone()), "the same bytes have the same sum ({len})");
        for at in 0..len {
            for bit in [0x01u8, 0x10, 0x80] {
                let mut changed = bytes.clone();
                changed[at] ^= bit;
                assert_ne!(checksum(&changed), sum, "bit {bit:#x} of byte {at} of {len}");
            }
        }
        if len > 0 {
            assert_ne!(checksum(&bytes[..len - 1]), sum, "a file cut by a byte ({len})");
        }
        let mut longer = bytes.clone();
        longer.push(0);
        assert_ne!(checksum(&longer), sum, "a file that grew by a zero ({len})");
    }
    assert_ne!(checksum(&[0u8; 32]), checksum(&[0u8; 64]), "zeros of two lengths");
    let words: Vec<u8> = (0..12 * 8).map(|_| rng.next() as u8).collect();
    let sum = checksum(&words);
    for i in 0..12 {
        for j in i + 1..12 {
            let mut swapped = words.clone();
            for k in 0..8 {
                swapped.swap(i * 8 + k, j * 8 + k);
            }
            assert_ne!(checksum(&swapped), sum, "words {i} and {j} traded places");
        }
    }
}

#[test]
fn a_file_that_was_cut_or_changed_is_refused() {
    let docs = vec![b"hello world".to_vec(), b"another one".to_vec()];
    let bytes = Fm::build_with(&docs, 4, 3).unwrap().to_bytes();
    assert!(Fm::from_bytes(&bytes).is_ok());
    for cut in 0..bytes.len() {
        assert_eq!(Fm::from_bytes(&bytes[..cut]).err(), Some("corrupt"), "cut to {cut} bytes");
    }
    for at in 0..bytes.len() {
        let mut changed = bytes.clone();
        changed[at] ^= 0x40;
        assert!(Fm::from_bytes(&changed).is_err(), "byte {at} changed");
    }
    let mut longer = bytes.clone();
    longer.push(0);
    assert!(Fm::from_bytes(&longer).is_err());
}

#[test]
fn a_file_made_by_hand_with_a_good_checksum_is_refused_by_its_structure() {
    let docs = vec![b"hello world".to_vec(), b"another one".to_vec()];
    let bytes = Fm::build_with(&docs, 4, 3).unwrap().to_bytes();
    let set = |at: usize, value: u32| {
        let mut b = bytes.clone();
        b[at..at + 4].copy_from_slice(&value.to_le_bytes());
        reseal(b)
    };
    let field = |k: usize| 8 + 4 * k;
    assert_eq!(Fm::from_bytes(&set(field(0), 2)).err(), Some("version"));
    for (name, at, value) in [("n is zero", field(1), 0), ("n is too long", field(1), u32::MAX), ("shift", field(2), 31), ("sample", field(3), 0), ("sigma zero", field(4), 0), ("sigma over 256", field(4), 257), ("no kept places", field(6), 0), ("more kept places than text", field(6), 100_000)] {
        assert_eq!(Fm::from_bytes(&set(at, value)).err(), Some("corrupt"), "{name}");
    }
    // a symbol list that is not in order, a table of counts that does not end at n, a transform with a byte that is not a symbol
    let sym_at = HEAD;
    let mut b = bytes.clone();
    b.swap(sym_at, sym_at + 1);
    assert_eq!(Fm::from_bytes(&reseal(b)).err(), Some("corrupt"), "symbols out of order");
    let sigma = take_u32(&bytes, field(4)) as usize;
    let c_at = HEAD + sigma;
    assert_eq!(Fm::from_bytes(&set(c_at + 256 * 4, 3)).err(), Some("corrupt"), "C does not end at n");
    assert_eq!(Fm::from_bytes(&set(c_at, 1)).err(), Some("corrupt"), "C does not begin at 0");
    let n = take_u32(&bytes, field(1)) as usize;
    let bwt_at = c_at + 257 * 4;
    let missing = (0..=255u8).find(|b| !bytes[HEAD..HEAD + sigma].contains(b)).unwrap();
    let mut b = bytes.clone();
    b[bwt_at + n - 1] = missing;
    assert_eq!(Fm::from_bytes(&reseal(b)).err(), Some("corrupt"), "a byte of the transform that is no symbol");
    // the counts may not fall; no kept row, kept position or beginning of a document may lie past the text; nothing may follow the last array
    assert_eq!(Fm::from_bytes(&set(c_at + 4, n as u32)).err(), Some("corrupt"), "the counts fall");
    let (marked, ndocs) = (take_u32(&bytes, field(6)) as usize, take_u32(&bytes, field(5)) as usize);
    let rows_at = bwt_at + n + (n.div_ceil(4) + 1) * sigma * 4 + n.div_ceil(8);
    let (vals_at, starts_at) = (rows_at + marked * 4, rows_at + marked * 8);
    assert_eq!(Fm::from_bytes(&set(rows_at + (marked - 1) * 4, n as u32)).err(), Some("corrupt"), "a kept row past the text");
    assert_eq!(Fm::from_bytes(&set(vals_at, n as u32)).err(), Some("corrupt"), "a kept position past the text");
    assert_eq!(Fm::from_bytes(&set(starts_at + (ndocs - 1) * 4, n as u32)).err(), Some("corrupt"), "a document that begins past the text");
    let mut longer = bytes.clone();
    longer.splice(bytes.len() - 8..bytes.len() - 8, [0u8; 4]);
    assert_eq!(Fm::from_bytes(&reseal(longer)).err(), Some("corrupt"), "bytes after the last array");
}

#[test]
fn an_index_that_is_not_whole_says_so_and_never_panics() {
    let mut rng = Rng(5);
    let docs = random_docs(&mut rng, 12, 80, 6);
    let bytes = Fm::build_with(&docs, 4, 3).unwrap().to_bytes();
    let (n, sigma, marked, ndocs) = (take_u32(&bytes, 12) as usize, take_u32(&bytes, 24) as usize, take_u32(&bytes, 32) as usize, take_u32(&bytes, 28) as usize);
    let ckpt_len = (n.div_ceil(4) + 1) * sigma;
    let rows_at = HEAD + sigma + 257 * 4 + n + ckpt_len * 4 + n.div_ceil(8);
    let rows: Vec<u32> = take_u32s(&bytes[rows_at..rows_at + marked * 4]);
    assert_eq!(rows.len(), marked);
    assert!(take_u32s(&bytes[rows_at + marked * 8..rows_at + marked * 8 + ndocs * 4]).len() == ndocs);
    // move one kept row to another row that is free: the bit of the old row stays set, so the walk that ends there finds no position
    let k = (0..marked).find(|&k| rows[k] + 1 < rows.get(k + 1).copied().unwrap_or(n as u32)).expect("a row that can move");
    let mut b = bytes.clone();
    b[rows_at + k * 4..rows_at + k * 4 + 4].copy_from_slice(&(rows[k] + 1).to_le_bytes());
    let broken = Fm::from_bytes(&reseal(b)).expect("a structure that is still valid");
    let mut unknown = 0;
    for b in 1..=254u8 {
        let found = broken.documents(&[b], 100_000);
        unknown += usize::from(!found.complete && found.rows > 0);
    }
    assert!(unknown > 0, "a walk that ends in the moved row must say that the index is not whole");
}

static FILES: AtomicUsize = AtomicUsize::new(0);

/// A file of its own under the temporary directory, removed with the value.
struct TempFile(std::path::PathBuf);

impl TempFile {
    fn new(bytes: &[u8]) -> TempFile {
        let path = std::env::temp_dir().join(format!("lico-fm-{}-{}", std::process::id(), FILES.fetch_add(1, Ordering::Relaxed)));
        std::fs::write(&path, bytes).unwrap();
        TempFile(path)
    }

    fn mapped(&self) -> Result<Fm<Mapped>> {
        Fm::open(Mapped::open(&std::fs::File::open(&self.0).unwrap())?)
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn a_mapped_file_answers_what_the_index_in_memory_answers_and_after_its_pages_were_let_go() {
    let mut rng = Rng(0xfeed_beef_0001);
    for (checkpoint, sample) in [(4usize, 3usize), (1024, 32)] {
        let docs = random_docs(&mut rng, 25, 300, 40);
        let fm = Fm::build_with(&docs, checkpoint, sample).unwrap();
        let file = TempFile::new(fm.as_bytes());
        let mapped = file.mapped().unwrap();
        assert_eq!((mapped.docs(), mapped.as_bytes()), (fm.docs(), fm.as_bytes()));
        let patterns = patterns_for(&docs, &mut rng);
        for round in 0..2 {
            for pattern in &patterns {
                let truth = naive_places(&docs, pattern);
                assert_eq!(mapped.places(pattern), truth, "round {round} pattern {pattern:?}");
                assert_eq!(mapped.documents(pattern, 7), fm.documents(pattern, 7));
            }
            mapped.image().release(); // the second round reads the same file again, from the page cache
        }
    }
}

#[test]
fn a_file_that_is_empty_cut_or_changed_is_refused_through_a_map_too() {
    let empty = TempFile::new(b"");
    assert_eq!(empty.mapped().err(), Some("empty"));
    let bytes = Fm::build_with(&[b"hello world".to_vec(), b"another one".to_vec()], 4, 3).unwrap().to_bytes();
    for cut in [1, 8, HEAD, HEAD + 8, bytes.len() / 2, bytes.len() - 1] {
        assert_eq!(TempFile::new(&bytes[..cut]).mapped().err(), Some("corrupt"), "cut to {cut} bytes");
    }
    for at in [0, 9, HEAD, bytes.len() / 2, bytes.len() - 9] {
        let mut changed = bytes.clone();
        changed[at] ^= 0x40;
        assert_eq!(TempFile::new(&changed).mapped().err(), Some("corrupt"), "byte {at} changed");
    }
    assert!(TempFile::new(&bytes).mapped().is_ok());
}

#[test]
fn a_mapped_index_is_asked_by_threads_at_once_and_shows_no_bytes_in_a_failed_test() {
    let mut rng = Rng(0xfeed_beef_0002);
    let docs = random_docs(&mut rng, 60, 500, 30);
    let file = TempFile::new(Fm::build(&docs).unwrap().as_bytes());
    let mapped = std::sync::Arc::new(file.mapped().unwrap());
    let patterns = patterns_for(&docs, &mut rng);
    std::thread::scope(|scope| {
        for lane in 0..4 {
            let (mapped, docs, patterns) = (&mapped, &docs, &patterns);
            scope.spawn(move || {
                for pattern in patterns.iter().skip(lane) {
                    assert_eq!(mapped.count(pattern), naive_places(docs, pattern).len());
                }
            });
        }
    });
    let shown = format!("{mapped:?}");
    assert!(shown.starts_with("Fm {") && shown.len() < 100, "{shown}");
}


/// What `/proc/self/smaps` says of the mapping that holds the address `at`: the kilobytes of it that this process has now, and the flags of it (`rr` is the advice for reads in no order).
pub(crate) fn mapping_of(at: usize) -> (usize, String) {
    let smaps = std::fs::read_to_string("/proc/self/smaps").unwrap();
    let (mut inside, mut resident, mut flags) = (false, None, String::new());
    for line in smaps.lines() {
        let range = line.split_whitespace().next().and_then(|word| word.split_once('-'));
        if let Some((lo, hi)) = range.and_then(|(lo, hi)| Some((usize::from_str_radix(lo, 16).ok()?, usize::from_str_radix(hi, 16).ok()?))) {
            inside = lo <= at && at < hi;
        } else if inside {
            if let Some(kib) = line.strip_prefix("Rss:") {
                resident = kib.trim().trim_end_matches("kB").trim().parse().ok();
            }
            if let Some(list) = line.strip_prefix("VmFlags:") {
                flags = list.trim().to_string();
            }
        }
    }
    (resident.expect("the address is in a mapping of this process"), flags)
}

#[test]
fn a_mapped_file_is_advised_for_reads_in_no_order_and_gives_its_pages_back_when_let_go_of() {
    let bytes: Vec<u8> = (0..8usize << 20).map(|k| (k % 251) as u8 + 1).collect();
    let file = TempFile::new(&bytes);
    let mapped = Mapped::open(&std::fs::File::open(&file.0).unwrap()).unwrap();
    let at = mapped.as_ref().as_ptr() as usize;
    let touch = |m: &Mapped| m.as_ref().iter().step_by(4096).map(|&b| u64::from(b)).sum::<u64>();
    let (before, flags) = mapping_of(at);
    let has = |name: &str| flags.split_whitespace().any(|f| f == name);
    assert!(has("rr"), "the system was told that the file is read in no order: {flags}");
    assert!(has("rd") && !has("wr") && !has("ms"), "the map is readable, not writable and not shared: {flags}");
    assert!(before < 8192, "a file nobody read is not in the process: {before} kB");
    let first = touch(&mapped);
    assert!(mapping_of(at).0 >= 8192, "every page of the 8 MiB was read: {} kB", mapping_of(at).0);
    mapped.release();
    assert_eq!(mapping_of(at).0, 0, "the process has none of its pages after they were let go of");
    assert_eq!(touch(&mapped), first, "the same bytes come again from the file");
    assert!(mapping_of(at).0 >= 8192);
    assert_eq!(mapped.as_ref(), &bytes[..]);
}

/// What `pub` says in a source: the head of each line that begins an item or a field with `pub ` (not `pub(crate)`), up to the first of `(<:;={`.
fn public_heads(source: &str) -> Vec<String> {
    let mut heads: Vec<String> = source
        .lines()
        .map(str::trim_start)
        .filter(|line| line.starts_with("pub "))
        .map(|line| line.split(['(', '<', ':', ';', '=', '{']).next().unwrap_or(line).trim_end().to_string())
        .collect();
    heads.sort();
    heads
}

/// The error words a source can give: each literal after `Err(` and after `map_err(|_| `.
fn error_words(source: &str) -> Vec<String> {
    let mut words = Vec::new();
    for lead in ["Err(\"", "map_err(|_| \""] {
        let mut rest = source;
        while let Some(at) = rest.find(lead) {
            rest = &rest[at + lead.len()..];
            words.push(rest[..rest.find('"').unwrap()].to_string());
        }
    }
    words.sort();
    words.dedup();
    words
}

#[test]
fn the_public_names_are_exactly_these() {
    // the names and the signatures: a name that goes, or a signature that changes, stops this from compiling
    let _: (u8, u8, usize, usize) = (SEPARATOR, TERMINATOR, CHECKPOINT, SAMPLE);
    let _: fn(&[u8]) -> u64 = checksum;
    type Built = std::result::Result<Fm, &'static str>;
    let _: fn(&[Vec<u8>]) -> Built = Fm::build::<Vec<u8>>;
    let _: fn(&[Vec<u8>], usize, usize) -> Built = Fm::build_with::<Vec<u8>>;
    let _: fn(&[u8]) -> Built = Fm::from_bytes;
    let _: fn(Vec<u8>) -> Built = Fm::open;
    let _: fn(&Fm) -> &[u8] = Fm::as_bytes;
    let _: fn(&Fm) -> Vec<u8> = Fm::to_bytes;
    let _: fn(&Fm) -> &Vec<u8> = Fm::image;
    let _: fn(&Fm) -> usize = Fm::len;
    let _: fn(&Fm) -> usize = Fm::docs;
    let _: fn(&Fm, &[u8]) -> (usize, usize) = Fm::range;
    let _: fn(&Fm, &[u8]) -> usize = Fm::count;
    let _: fn(&Fm, usize) -> Option<usize> = Fm::position;
    let _: fn(&Fm, usize) -> Option<(usize, usize)> = Fm::doc_of;
    let _: fn(&Fm, &[u8], usize) -> Found = Fm::documents;
    let _: fn(&Fm, &[u8]) -> Vec<(usize, usize)> = Fm::places;
    let _: fn(&std::fs::File) -> std::result::Result<Mapped, &'static str> = Mapped::open;
    let _: fn(&Mapped) = Mapped::release;
    let _: fn(&Mapped) -> Option<u32> = Mapped::resident_permille;
    fn send_sync<T: Send + Sync + AsRef<[u8]>>() {}
    send_sync::<Mapped>();
    // `Found` has these three fields and no other (a literal that names them all)
    let found = Found { docs: vec![1], rows: 2, complete: true };
    assert_eq!((found.docs, found.rows, found.complete), (vec![1], 2, true));
    // and no `pub` item that this list does not name
    let mut heads = public_heads(include_str!("mod.rs"));
    heads.extend(public_heads(include_str!("mapped.rs")));
    heads.sort();
    let expected = [
        "pub complete", "pub const CHECKPOINT", "pub const SAMPLE", "pub const SEPARATOR", "pub const TERMINATOR", "pub docs", "pub fn as_bytes", "pub fn build", "pub fn build_with", "pub fn checksum",
        "pub fn count", "pub fn doc_of", "pub fn docs", "pub fn documents", "pub fn from_bytes", "pub fn image", "pub fn len", "pub fn open", "pub fn open", "pub fn places", "pub fn position",
        "pub fn range", "pub fn release", "pub fn resident_permille", "pub fn to_bytes", "pub rows", "pub struct Fm", "pub struct Found", "pub struct Mapped", "pub use mapped",
    ];
    assert_eq!(heads, expected, "the public surface of the index changed: this is a change of its contract");
}

#[test]
fn the_error_words_are_these() {
    let mut words = error_words(include_str!("mod.rs"));
    words.extend(error_words(include_str!("mapped.rs")));
    words.extend(error_words(include_str!("sais.rs")));
    words.sort();
    words.dedup();
    let expected = [
        "alloc_failed", "checkpoint_not_power_of_two", "corrupt", "empty", "map_failed", "reserved_byte", "sample_must_be_positive", "terminator_not_unique_last", "text_too_long", "unreadable", "version",
    ];
    assert_eq!(words, expected, "the error words are part of the contract: a word that is added, renamed or dropped is a change of it");
    // the words a caller can make happen are said as they are (the others need a failed allocation, a failed system call or a text of 2 GiB)
    let docs = vec![b"hello world".to_vec()];
    assert_eq!(Fm::build_with(&docs, 3, 3).err(), Some("checkpoint_not_power_of_two"));
    assert_eq!(Fm::build_with(&docs, 4, 0).err(), Some("sample_must_be_positive"));
    assert_eq!(Fm::build(&[vec![b'a', SEPARATOR]]).err(), Some("reserved_byte"));
    assert_eq!(Fm::build(&[vec![b'a', TERMINATOR]]).err(), Some("reserved_byte"));
    assert_eq!(Fm::from_bytes(&[]).err(), Some("corrupt"));
    let bytes = Fm::build_with(&docs, 4, 3).unwrap().to_bytes();
    let mut other = bytes.clone();
    other[8..12].copy_from_slice(&2u32.to_le_bytes());
    assert_eq!(Fm::from_bytes(&reseal(other)).err(), Some("version"));
    assert_eq!(TempFile::new(b"").mapped().err(), Some("empty"));
    let folder = std::fs::File::open(std::env::temp_dir()).unwrap();
    assert_eq!(Mapped::open(&folder).err(), Some("map_failed"));
}

#[test]
fn a_cut_or_flipped_image_is_an_error_and_never_a_panic() {
    use std::panic::{catch_unwind, AssertUnwindSafe};
    let mut rng = Rng(0x00c0_ffee_5eed);
    let docs = random_docs(&mut rng, 10, 60, 5);
    let bytes = Fm::build_with(&docs, 4, 3).unwrap().to_bytes();
    // what is asked of an index that was accepted: nothing may panic, whatever its answers are
    let ask = |fm: &Fm| {
        for pattern in [&b"a"[..], b"ab", b"abc", b"\x01", b"zz"] {
            let _ = (fm.range(pattern), fm.count(pattern), fm.places(pattern), fm.documents(pattern, 1000), fm.documents(pattern, 1));
        }
        for at in (0..fm.len() + 3).step_by(7) {
            let _ = (fm.position(at), fm.doc_of(at));
        }
    };
    let mut accepted = 0usize;
    // every cut, whether it is sealed again or not
    for cut in 0..bytes.len() {
        let result = catch_unwind(AssertUnwindSafe(|| {
            assert!(Fm::from_bytes(&bytes[..cut]).is_err(), "a cut");
            if cut > 8 {
                if let Ok(fm) = Fm::from_bytes(&reseal(bytes[..cut].to_vec())) {
                    ask(&fm);
                }
            }
        }));
        assert!(result.is_ok(), "cut to {cut} bytes: a panic or an index that was accepted");
    }
    // every byte flipped, with the checksum sealed again so that only the structure can refuse it
    for at in 0..bytes.len() - 8 {
        for bit in [0x01u8, 0x08, 0x80] {
            let mut flipped = bytes.clone();
            flipped[at] ^= bit;
            let outcome = catch_unwind(AssertUnwindSafe(|| {
                assert!(Fm::from_bytes(&flipped).is_err(), "the checksum must see byte {at}");
                Fm::from_bytes(&reseal(flipped.clone())).map(|fm| ask(&fm)).is_ok()
            }));
            match outcome {
                Ok(was_accepted) => accepted += usize::from(was_accepted),
                Err(_) => panic!("byte {at} flipped by {bit:#x}: a panic"),
            }
        }
    }
    // some flips leave a valid structure (a byte of the transform that is another symbol): those answer, wrongly perhaps, and never panic
    assert!(accepted > 0, "the test must reach the questions as well as the refusals");
}

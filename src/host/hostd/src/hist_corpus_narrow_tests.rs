//! The second file of the tests of the index of the conversations (`hist_corpus.rs`): which conversations the narrowing leaves out, what a unit must be to be used, and how a unit is opened, let go of and swept. It is a child
//! module of `hist_corpus_tests.rs` and uses its helpers.
//!
//! The model of the narrowing is written here from the rule of the module (the three rarest words that can be told apart, the conversations that hold all of them, every `Big` one) on plain strings; the answer of
//! `narrow` must be the model's, conversation for conversation. A unit that a test damages is damaged BEFORE it is first used: a unit is mapped once in the life of the process, and in real life a unit is never changed
//! in place.

use super::*;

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

/// The conversations of a unit as a model holds them: the kind and the text (empty for a big one).
type Shape = Vec<(Kind, String)>;

/// What `narrow` must keep in one unit, written from the rule: of the words of the query, the three with the fewest places in the unit (ties by the word) that have at most `MAX_ROWS` places, the
/// conversations that hold all of them, and every one without a text (a big one, a long one). None when not one word can be told apart.
fn model_unit(unit: &Shape, query: &Terms) -> Option<Vec<bool>> {
    let joined: Vec<u8> = unit.iter().flat_map(|(_, t)| t.bytes().chain([0xFF])).collect();
    let mut counted: Vec<(usize, &str)> = query.words().iter().map(|w| (places_of(&joined, w.as_bytes()), w.as_str())).collect();
    counted.sort();
    let (mut chosen, mut used): (Option<Vec<bool>>, usize) = (None, 0);
    for (places, word) in counted {
        if places > MAX_ROWS || used == NARROW_WORDS {
            break;
        }
        let holds: Vec<bool> = unit.iter().map(|(_, t)| t.contains(word)).collect();
        let now: Vec<bool> = match &chosen {
            None => holds,
            Some(before) => before.iter().zip(&holds).map(|(a, b)| *a && *b).collect(),
        };
        let empty = now.iter().all(|k| !k);
        chosen = Some(now);
        used += 1;
        if empty {
            break;
        }
    }
    chosen.map(|c| c.iter().zip(unit).map(|(c, (kind, _))| *c || !kind.has_text()).collect())
}

/// A unit of the model: conversations of one document each, and now and then a record cut in pieces (a run of documents of the kind `Piece`; the text of a piece that has none is empty).
fn random_unit(rng: &mut Rng) -> Shape {
    let mut unit: Shape = Vec::new();
    for _ in 0..1 + rng.below(9) {
        match rng.below(9) {
            0 => unit.push((Kind::Big, String::new())),
            1 => unit.push((Kind::Long, String::new())),
            2 => {
                let of = 1 + rng.below(4) as u8;
                for k in 0..of {
                    let text = rng.below(4) != 0;
                    unit.push((Kind::Piece { k, of, text }, if text { random_text(rng) } else { String::new() }));
                }
            }
            _ => unit.push((Kind::Text, random_text(rng))),
        }
    }
    unit
}

/// The conversations of a unit of the model as (the first document, how many documents): a record cut in pieces is one.
fn conversations(unit: &Shape) -> Vec<(usize, usize)> {
    let (mut out, mut at) = (Vec::new(), 0);
    while at < unit.len() {
        let len = match unit[at].0 {
            Kind::Piece { of, .. } => usize::from(of),
            _ => 1,
        };
        out.push((at, len));
        at += len;
    }
    out
}

/// The units of `shape` written into `dir` (the last one open when `open_last`), with the stamps `(handle, n + 1, n + 1)` of their conversations (the pieces of a record have one).
fn pack_all(dir: &Path, round: u64, shape: &[Shape], open_last: bool) -> Manifest {
    let mut units = Vec::new();
    for (u, unit) in shape.iter().enumerate() {
        let mut packer = Packer::new(UNIT_BYTES);
        for (n, (first, len)) in conversations(unit).into_iter().enumerate() {
            let at = stamp(&format!("codex:{round}-{u}-{n}"), n as u64 + 1, n as i64 + 1);
            let (kind, text) = &unit[first];
            match kind {
                Kind::Text => packer.push(at, Some(text.as_bytes().to_vec())),
                Kind::Big => packer.push(at, None),
                Kind::Long => packer.push_long(at),
                Kind::Piece { .. } => packer.push_pieces(at, unit[first..first + len].iter().map(|(k, t)| k.has_text().then(|| t.as_bytes().to_vec())).collect()),
            }
        }
        units.push(packer.flush(dir, round, u, !(open_last && u + 1 == shape.len())).unwrap());
    }
    Manifest { built: 1, left: 0, units }
}

#[test]
fn narrowing_keeps_exactly_the_conversations_that_hold_the_rarest_words_and_every_big_one_and_names_the_pieces_that_may() {
    const WORDS: [&str; 15] = ["alpha", "beta", "gamma", "delta", "한글", "색인", "ta", "x", "alphabet", "key", "zzz", "ALPHA", "betagamma", "ta", "한글색인"];
    let mut rng = Rng(0x1234_5678_9abc_def1);
    let (mut asked, mut narrowed_some, mut told_apart, mut pieces_named) = (0, 0, 0, 0);
    for round in 0..8u64 {
        let state = State::new();
        let dir = state.dir();
        let shape: Vec<Shape> = (0..1 + rng.below(3)).map(|_| random_unit(&mut rng)).collect();
        let manifest = pack_all(&dir, round, &shape, round % 2 == 0);
        let mut wanted: Vec<Stamp> = manifest.units.iter().flat_map(|u| u.docs.iter().map(|d| d.stamp.clone())).collect();
        wanted.dedup(); // the pieces of a record have one stamp, and the conversation is one of the list
        wanted.push(stamp("codex:new", 1, 1)); // a conversation that no unit holds
        let covered = cover(&manifest, &wanted);
        assert_eq!(covered.iter().filter(|c| c.is_some()).count(), wanted.len() - 1);
        for _ in 0..60 {
            let query: Vec<&str> = (0..1 + rng.below(4)).map(|_| WORDS[rng.below(WORDS.len())]).collect();
            let query = terms(&query.join(" "));
            let narrowed = narrow(state.path(), &manifest, &covered, &query, far());

            let (mut keep, mut likely, mut long, mut pieces) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            let (mut narrowed_units, mut common_units) = (0, 0);
            for unit in &shape {
                let told = model_unit(unit, &query);
                if told.is_some() {
                    narrowed_units += 1;
                } else {
                    common_units += 1;
                }
                for (first, len) in conversations(unit) {
                    let kind = unit[first].0;
                    let docs: Vec<bool> = (first..first + len).map(|d| told.as_ref().is_none_or(|k| k[d])).collect();
                    long.push(kind == Kind::Long);
                    if matches!(kind, Kind::Piece { .. }) {
                        let mask = docs.iter().enumerate().filter(|(_, k)| **k).fold(0u64, |m, (k, _)| m | 1 << k);
                        keep.push(mask != 0);
                        likely.push(false);
                        pieces.push(if told.is_some() && mask != 0 { Pieces::Named(mask) } else { Pieces::Unknown });
                    } else {
                        keep.push(docs[0]);
                        likely.push(told.is_some() && docs[0] && kind.has_text());
                        pieces.push(Pieces::No);
                    }
                }
            }
            keep.push(true);
            likely.push(false);
            long.push(false);
            pieces.push(Pieces::No);
            let ruled_out = keep.iter().filter(|k| !**k).count();
            let expected = Narrowed { keep, likely, long, pieces, ruled_out, narrowed: narrowed_units, common: common_units, unusable: 0, late: 0 };
            assert_eq!(narrowed, expected, "{:?}", query.words());
            // what matters most: a document that holds every word, and one without a text, is never left out, and a piece of the same kind is among the pieces named
            let mut c = 0;
            for unit in &shape {
                for (first, len) in conversations(unit) {
                    let held = |d: usize| !unit[d].0.has_text() || query.words().iter().all(|w| unit[d].1.contains(w.as_str()));
                    assert!(narrowed.keep[c] || !(first..first + len).any(held), "{:?} must stay in for conversation {c}", query.words());
                    if let Pieces::Named(mask) = narrowed.pieces[c] {
                        pieces_named += 1;
                        assert!((first..first + len).all(|d| !held(d) || mask >> (d - first) & 1 == 1), "{:?}: a piece that may hold the words is named in conversation {c}", query.words());
                    }
                    c += 1;
                }
            }
            asked += 1;
            narrowed_some += usize::from(narrowed.ruled_out > 0);
            told_apart += usize::from(narrowed.narrowed > 0);
        }
    }
    assert!(narrowed_some * 3 > asked, "the narrowing left something out in only {narrowed_some} of {asked} queries");
    assert!(told_apart * 3 > asked * 2, "words were told apart in only {told_apart} of {asked} queries");
    assert!(pieces_named > asked / 4, "pieces were named in only {pieces_named} of {asked} queries");
}

#[test]
fn a_word_that_is_too_common_narrows_nothing_a_word_that_is_absent_leaves_only_the_big_ones() {
    let state = State::new();
    let dir = state.dir();
    let common = "a ".repeat(MAX_ROWS + 4);
    let unit = packed(&dir, 7, 0, true, &[("c:many", Some(common.as_str())), ("c:few", Some("b rare\n")), ("c:none", Some("c\n")), ("c:big", None)]);
    let manifest = Manifest { built: 1, left: 0, units: vec![unit] };
    let mut wanted: Vec<Stamp> = manifest.units[0].docs.iter().map(|d| d.stamp.clone()).collect();
    wanted.push(stamp("c:new", 9, 9));
    let covered = cover(&manifest, &wanted);
    assert_eq!(covered.iter().filter(|c| c.is_some()).count(), 4);

    let ask = |query: &str| {
        let n = narrow(state.path(), &manifest, &covered, &terms(query), far());
        (n.keep, n.ruled_out, n.narrowed, n.common)
    };
    assert_eq!(ask("a"), (vec![true; 5], 0, 0, 1), "{} places of `a` are too many to tell the conversations apart", MAX_ROWS + 5);
    assert_eq!(ask("a rare"), (vec![false, true, false, true, true], 2, 1, 0), "the rarest word takes over; the big one and the new one stay in");
    assert_eq!(ask("zq"), (vec![false, false, false, true, true], 3, 1, 0), "no text holds it: only the big one and the new one are left");
    assert_eq!(ask("ZQ rare"), ([false; 5].iter().enumerate().map(|(k, _)| k >= 3).collect::<Vec<_>>(), 3, 1, 0), "two words: the sets are cut across");
    let likely = |query: &str| narrow(state.path(), &manifest, &covered, &terms(query), far()).likely;
    assert_eq!(likely("a"), vec![false; 5], "a word too common to tell the conversations apart names none of them");
    assert_eq!(likely("a rare"), vec![false, true, false, false, false], "the one text the rarest word names is likely; the big one and the new one are kept, not likely");
    assert_eq!(likely("zq"), vec![false; 5], "a word no text holds names none");
    let nothing = narrow(state.path(), &manifest, &[None; 5], &terms("rare"), far());
    assert_eq!((nothing.keep, nothing.ruled_out, nothing.narrowed, nothing.unusable), (vec![true; 5], 0, 0, 0), "conversations that no unit covers are read, and no unit is opened for them");
}

#[test]
fn a_unit_that_is_missing_cut_changed_or_not_the_one_the_manifest_says_narrows_nothing_and_is_counted() {
    let docs: [(&str, Option<&str>); 2] = [("a:1", Some("alpha beta\n")), ("a:2", Some("gamma\n"))];
    let control = State::new();
    let unit = packed(&control.dir(), 1, 0, true, &docs);
    let manifest = Manifest { built: 1, left: 0, units: vec![unit] };
    let covered = cover(&manifest, &[stamp("a:1", 1, 1), stamp("a:2", 2, 2)]);
    let narrowed = narrow(control.path(), &manifest, &covered, &terms("alpha"), far());
    assert_eq!((narrowed.keep, narrowed.unusable, narrowed.narrowed), (vec![true, false], 0, 1), "the intact unit narrows");

    type Damage = fn(&Path, &Unit);
    let read = |dir: &Path, unit: &Unit| std::fs::read(dir.join(&unit.name)).unwrap();
    let cases: Vec<(&str, Damage)> = vec![
        ("missing", |dir: &Path, unit: &Unit| std::fs::remove_file(dir.join(&unit.name)).unwrap()),
        ("cut by a byte", |dir: &Path, unit: &Unit| {
            let bytes = std::fs::read(dir.join(&unit.name)).unwrap();
            std::fs::write(dir.join(&unit.name), &bytes[..bytes.len() - 1]).unwrap();
        }),
        ("grown by a byte", |dir: &Path, unit: &Unit| {
            let bytes = std::fs::read(dir.join(&unit.name)).unwrap();
            std::fs::write(dir.join(&unit.name), [bytes, vec![0]].concat()).unwrap();
        }),
        ("a byte changed", |dir: &Path, unit: &Unit| {
            let mut bytes = std::fs::read(dir.join(&unit.name)).unwrap();
            let middle = bytes.len() / 2;
            bytes[middle] ^= 1;
            std::fs::write(dir.join(&unit.name), bytes).unwrap();
        }),
        ("empty", |dir: &Path, unit: &Unit| std::fs::write(dir.join(&unit.name), b"").unwrap()),
        ("a link", |dir: &Path, unit: &Unit| {
            std::fs::rename(dir.join(&unit.name), dir.join("real.bin")).unwrap();
            symlink(dir.join("real.bin"), dir.join(&unit.name)).unwrap();
        }),
        ("a folder", |dir: &Path, unit: &Unit| {
            std::fs::remove_file(dir.join(&unit.name)).unwrap();
            std::fs::create_dir(dir.join(&unit.name)).unwrap();
        }),
        ("the file of another unit under its name", |dir: &Path, unit: &Unit| {
            let other = packed(dir, 99, 99, true, &[("z:1", Some("zzzz zzzz\n")), ("z:2", Some("q\n"))]);
            std::fs::rename(dir.join(&other.name), dir.join(&unit.name)).unwrap();
        }),
    ];
    for (what, damage) in cases {
        let state = State::new();
        let dir = state.dir();
        let unit = packed(&dir, 1, 0, true, &docs);
        assert!(!read(&dir, &unit).is_empty());
        damage(&dir, &unit);
        let manifest = Manifest { built: 1, left: 0, units: vec![unit] };
        let narrowed = narrow(state.path(), &manifest, &covered, &terms("alpha"), far());
        assert_eq!((narrowed.keep.as_slice(), narrowed.ruled_out, narrowed.narrowed, narrowed.unusable), (&[true, true][..], 0, 0, 1), "{what}");
    }

    let state = State::new();
    let mut unit = packed(&state.dir(), 1, 0, true, &docs);
    unit.docs.push(doc("a:3", 3, 3, Kind::Text));
    let manifest = Manifest { built: 1, left: 0, units: vec![unit] };
    let covered = cover(&manifest, &[stamp("a:1", 1, 1), stamp("a:3", 3, 3)]);
    let narrowed = narrow(state.path(), &manifest, &covered, &terms("alpha"), far());
    assert_eq!((narrowed.keep, narrowed.unusable), (vec![true, true], 1), "the manifest lists more conversations than the unit has");
}

#[test]
fn a_unit_that_holds_none_of_the_conversations_of_a_search_is_not_opened_and_the_deadline_leaves_the_rest_in() {
    let state = State::new();
    let dir = state.dir();
    let first = packed(&dir, 1, 0, true, &[("a:1", Some("alpha\n")), ("a:2", Some("beta\n"))]);
    let second = packed(&dir, 1, 1, true, &[("b:1", Some("gamma\n"))]);
    let third = packed(&dir, 1, 2, true, &[("c:1", Some("delta\n"))]);
    std::fs::write(dir.join(&second.name), b"garbage").unwrap();
    let manifest = Manifest { built: 1, left: 0, units: vec![first, second, third] };
    let covered = cover(&manifest, &[stamp("a:1", 1, 1), stamp("a:2", 2, 2), stamp("c:1", 1, 1)]);
    assert_eq!(covered, vec![Some((0, 0)), Some((0, 1)), Some((2, 0))]);

    let narrowed = narrow(state.path(), &manifest, &covered, &terms("alpha"), far());
    assert_eq!((narrowed.keep.as_slice(), narrowed.ruled_out, narrowed.narrowed, narrowed.unusable), (&[true, false, false][..], 2, 2, 0), "the damaged unit is not asked: nothing of it is wanted");

    let late = narrow(state.path(), &manifest, &covered, &terms("alpha"), Instant::now());
    assert_eq!((late.keep.as_slice(), late.ruled_out, late.narrowed, late.late), (&[true; 3][..], 0, 0, 2), "the deadline had passed: every unit that is asked about is left in whole");
}

#[test]
fn a_unit_is_opened_once_in_the_life_of_the_process_and_let_go_of_when_the_manifest_stops_naming_it() {
    fn cached(dir: &Path) -> usize {
        locked().iter().filter(|(key, _)| key.0 == dir).count()
    }
    let state = State::new();
    let dir = state.dir();
    let first = packed(&dir, 1, 0, true, &[("a:1", Some("alpha\n"))]);
    let second = packed(&dir, 1, 1, true, &[("b:1", Some("beta\n"))]);
    let manifest = Manifest { built: 1, left: 0, units: vec![first, second] };
    let covered = cover(&manifest, &[stamp("a:1", 1, 1), stamp("b:1", 1, 1)]);
    assert_eq!(cached(&dir), 0);
    for _ in 0..3 {
        let narrowed = narrow(state.path(), &manifest, &covered, &terms("alpha"), far());
        assert_eq!((narrowed.keep.as_slice(), narrowed.narrowed), (&[true, false][..], 2));
        assert_eq!(cached(&dir), 2, "two units, each opened once");
    }
    let elsewhere = State::new();
    let stranger = packed(&elsewhere.dir(), 1, 0, true, &[("z:1", Some("zeta\n"))]);
    assert!(usable(elsewhere.path(), &stranger));
    assert_eq!(cached(&elsewhere.dir()), 1);
    let smaller = Manifest { units: vec![manifest.units[0].clone()], ..manifest.clone() };
    let covered_smaller = cover(&smaller, &[stamp("a:1", 1, 1)]);
    narrow(state.path(), &smaller, &covered_smaller, &terms("alpha"), far());
    assert_eq!(cached(&dir), 1, "a unit that the manifest does not name is let go of");
    assert_eq!(cached(&elsewhere.dir()), 1, "and the units of another folder are not touched by it");
    let replaced = packed(&dir, 1, 0, true, &[("a:1", Some("alpha again\n"))]);
    assert_eq!(replaced.name, smaller.units[0].name, "the same name, other bytes");
    let swapped = Manifest { units: vec![replaced], ..manifest.clone() };
    narrow(state.path(), &swapped, &cover(&swapped, &[stamp("a:1", 1, 1)]), &terms("alpha"), far());
    assert_eq!(cached(&dir), 1, "a unit that was replaced under its name is let go of, not kept beside the new one");

    forget(state.path());
    assert_eq!(cached(&dir), 0);
    assert!(!dir.exists(), "the folder is gone");
    forget(state.path()); // an index that is not there is no error
}

#[test]
fn the_files_are_private_and_a_sweep_removes_only_what_the_manifest_does_not_name() {
    let state = State::new();
    let dir = state.dir();
    assert_eq!(mode(&dir), 0o700);
    let sealed = packed(&dir, 1, 0, true, &[("a:1", Some("alpha\n"))]);
    let open = packed(&dir, 1, 1, false, &[("a:2", Some("beta\n"))]);
    let manifest = Manifest { built: 1, left: 0, units: vec![sealed.clone(), open.clone()] };
    store(&dir, &manifest).unwrap();
    for name in [&sealed.name, &open.name, "open.txt", "manifest"] {
        assert_eq!(mode(&dir.join(name)), 0o600, "{name}");
    }
    for stranger in ["u9k9.fm", "manifest.tmp", "u1k2.fm.tmp", "notes.txt", "S1.fm"] {
        std::fs::write(dir.join(stranger), b"x").unwrap();
    }
    let names = || {
        let mut names: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    };

    sweep(&dir, Some(&manifest));
    let mut expected = vec!["S1.fm".to_string(), "manifest".into(), "notes.txt".into(), "open.txt".into(), open.name.clone(), sealed.name.clone()];
    expected.sort();
    assert_eq!(names(), expected, "the unlisted unit and the temporary files go; the strangers stay");

    let closed = Manifest { units: vec![sealed.clone()], ..manifest.clone() };
    sweep(&dir, Some(&closed));
    let mut expected = vec!["S1.fm".to_string(), "manifest".into(), "notes.txt".into(), sealed.name.clone()];
    expected.sort();
    assert_eq!(names(), expected, "with no open unit the open unit and the side file go");

    sweep(&dir, None);
    assert_eq!(names(), ["S1.fm", "manifest", "notes.txt"], "with no manifest no unit is named");
    sweep(&dir.join("not-there"), None); // a folder that is not there is no error
}

#[test]
fn a_unit_is_usable_when_it_is_the_one_the_manifest_says_and_not_otherwise() {
    let state = State::new();
    let dir = state.dir();
    let unit = packed(&dir, 3, 0, true, &[("c:one", Some("alpha\n")), ("c:two", Some("beta\n"))]);
    assert!(usable(state.path(), &unit));
    assert!(usable(state.path(), &unit), "asked again it is the one that was opened before");
    let wrong_sum = Unit { sum: unit.sum ^ 1, ..unit.clone() };
    assert!(!usable(state.path(), &wrong_sum), "the checksum is not the one the manifest says");
    let wrong_length = Unit { bytes: unit.bytes + 1, ..unit.clone() };
    assert!(!usable(state.path(), &wrong_length), "the length is not the one the manifest says, though the file is whole and its checksum is the one it says");
    let wrong_count = Unit { docs: unit.docs[..1].to_vec(), ..unit.clone() };
    assert!(!usable(state.path(), &wrong_count), "the manifest lists fewer conversations than the unit has");
    let missing = Unit { name: "u9k9.fm".into(), ..unit.clone() };
    assert!(!usable(state.path(), &missing), "no such file");
}

#[test]
fn a_unit_is_let_go_of_by_this_process_when_it_was_opened_and_after_each_search() {
    let state = State::new();
    let dir = state.dir();
    let handles: Vec<String> = (0..30).map(|k| format!("c:{k}")).collect();
    let texts: Vec<String> = (0..30).map(|k| format!("conversation {k} {}\n", "words said about the pages of an index ".repeat(200))).collect();
    let docs: Vec<(&str, Option<&str>)> = handles.iter().zip(&texts).map(|(h, t)| (h.as_str(), Some(t.as_str()))).collect();
    let unit = packed(&dir, 5, 0, true, &docs);
    let image = unit.bytes as usize;
    let resident = |fm: &Fm<Mapped>| lico_fmindex::testing::mapping_of(fm.image().as_ref().as_ptr() as usize).0;

    let fm = opened(&dir, &unit).unwrap();
    assert!(image > 256 << 10, "a unit of {image} bytes is more than a few pages");
    assert_eq!(resident(&fm), 0, "the checks of opening read the whole file, and its pages are let go of");
    let manifest = Manifest { built: 1, left: 0, units: vec![unit.clone()] };
    let covered = cover(&manifest, &(0..30).map(|k| stamp(&format!("c:{k}"), k as u64 + 1, k as i64 + 1)).collect::<Vec<_>>());
    let narrowed = narrow(state.path(), &manifest, &covered, &terms("conversation words"), far());
    assert_eq!(narrowed.narrowed, 1);
    assert_eq!(resident(&fm), 0, "a search touches the pages that it needs, and they are let go of when it is done");
    assert!(usable(state.path(), &unit));
    assert_eq!(resident(&fm), 0);
}

#[test]
fn an_index_whose_walk_is_not_whole_tells_no_conversations_apart() {
    let docs: Vec<String> = (0..40).map(|k| if k % 2 == 0 { format!("shared words of conversation {k}\n") } else { format!("something else in conversation {k}\n") }).collect();
    let texts: Vec<&[u8]> = docs.iter().map(|t| t.as_bytes()).collect();
    let unit = Unit { name: "u1.fm".into(), bytes: 1, sum: 1, sealed: true, docs: (0..40).map(|k| doc(&format!("a:{k}"), 1, 1, Kind::Text)).collect() };
    let group: Vec<usize> = (0..40).collect();
    let whole = Fm::build(&texts).unwrap();
    assert_eq!(wanted(&whole, &unit, &group, &terms("shared")).map(|set| set.len()), Some(20), "a whole index names the 20 conversations that hold the word");
    let broken = Fm::build(&texts).unwrap().with_the_kept_rows_moved();
    assert!(!broken.documents(b"shared", MAX_ROWS).complete, "an index with its kept rows moved is a valid file whose answer is not whole");
    assert_eq!(wanted(&broken, &unit, &group, &terms("shared")), None, "an answer that is not whole tells nothing apart, so no conversation of the group may be left out");
}

#[test]
fn a_unit_that_is_not_in_memory_is_not_touched_and_keeps_its_conversations_and_the_warm_up_reads_it_in_order_and_opens_it() {
    let state = State::new();
    let dir = state.dir();
    let first = packed(&dir, 1, 0, true, &[("a:1", Some("alpha\n")), ("a:2", Some("beta\n"))]);
    let second = packed(&dir, 1, 1, true, &[("b:1", Some("alpha gamma\n"))]);
    let manifest = Manifest { built: 1, left: 0, units: vec![first.clone(), second.clone()] };
    let covered = cover(&manifest, &[stamp("a:1", 1, 1), stamp("a:2", 2, 2), stamp("b:1", 1, 1)]);
    let asked = std::cell::RefCell::new(Vec::new());
    let cold = |_: &Path, unit: &Unit| {
        asked.borrow_mut().push(unit.name.clone());
        unit.name != second.name
    };

    let narrowed = narrow_with(state.path(), &manifest, &covered, &terms("alpha"), far(), &cold);
    assert_eq!(
        (narrowed.keep.as_slice(), narrowed.ruled_out, narrowed.narrowed, narrowed.late, narrowed.unusable),
        (&[true, false, true][..], 1, 1, 1, 0),
        "the unit in memory narrows as it did; the one that is not is left in whole and counted as not reached, and nothing in it is ruled out"
    );
    assert_eq!(*asked.borrow(), vec![first.name.clone(), second.name.clone()], "each unit that holds a conversation of the search is asked, in order");
    assert_eq!(opened_in(&dir), 1, "the unit that is not in memory is not opened: opening it would read the pages one by one");

    assert_eq!(read_in(&dir, &second), Some(second.bytes), "the warm-up reads the whole file");
    assert!(warm(state.path(), &second));
    assert_eq!(opened_in(&dir), 2, "and opens the unit");
    let wrong_length = Unit { bytes: second.bytes + 1, ..second.clone() };
    assert_eq!(read_in(&dir, &wrong_length), None, "a file that is not of the length the manifest says is not read");
    assert!(!warm(state.path(), &wrong_length));
    std::os::unix::fs::symlink(dir.join(&second.name), dir.join("u9k9.fm")).unwrap();
    assert_eq!(read_in(&dir, &Unit { name: "u9k9.fm".into(), ..second.clone() }), None, "a link is not followed");
}

#[test]
fn a_unit_just_written_is_in_memory_and_a_unit_that_cannot_be_told_is_left_to_the_open_that_judges_it() {
    let state = State::new();
    let dir = state.dir();
    let unit = packed(&dir, 1, 0, true, &[("a:1", Some("alpha beta gamma\n"))]);
    assert!(in_memory(&dir, &unit), "the pages of a file that was just written are in the page cache");
    let file = std::fs::File::open(dir.join(&unit.name)).unwrap();
    let map = Mapped::open(&file).unwrap();
    assert!(map.resident_permille().is_some_and(|permille| permille >= WARM_PERMILLE), "the system says so too: {:?}", map.resident_permille());
    assert!(in_memory(&dir, &Unit { name: "u7k7.fm".into(), ..unit.clone() }), "a file that is not there: true, `opened` refuses it");
    assert!(in_memory(&dir, &Unit { bytes: unit.bytes + 1, ..unit.clone() }), "a length that is not the manifest's: true, `opened` refuses it");
}

#[test]
fn a_unit_is_in_memory_from_nine_tenths_of_its_pages_and_not_below() {
    assert!(!warm_enough(0) && !warm_enough(1) && !warm_enough(500) && !warm_enough(899), "a unit with less than nine tenths of its pages in the cache is left to the warm-up");
    assert!(warm_enough(900) && warm_enough(901) && warm_enough(1000), "from nine tenths on, a search may touch it");
}

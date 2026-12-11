//! The specification of the index (`spec/bot-index.md`) read together with the code: the constants of its section 11, the defaults of its section 4.5 and its `Version` line (`M25-P28e` moved this out of
//! `bots_read_tests.rs`, which had no room left for the constants the pieces and the search of the whole machine added).

use super::*;

/// A count the way the specification of the index writes it: the thousands told apart by commas.
fn spec_count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (k, c) in digits.chars().enumerate() {
        if k > 0 && (digits.len() - k).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A size in bytes the way the specification writes it: a whole number of GiB, MiB or KiB says so (GiB only from 1 GiB up, MiB from 1 MiB up), any other number is a count.
fn spec_bytes(n: u64) -> String {
    if n >= 1 << 30 && n.is_multiple_of(1 << 30) {
        format!("{} GiB", n >> 30)
    } else if n >= 1 << 20 && n.is_multiple_of(1 << 20) {
        format!("{} MiB", n >> 20)
    } else if n >= 1 << 10 && n.is_multiple_of(1 << 10) {
        format!("{} KiB", n >> 10)
    } else {
        spec_count(n)
    }
}

/// A time in milliseconds the way the specification writes it, in seconds.
fn spec_seconds(ms: u64) -> String {
    let (whole, part) = (ms / 1000, ms % 1000);
    if part == 0 {
        format!("{} s", spec_count(whole))
    } else {
        format!("{whole}.{} s", format!("{part:03}").trim_end_matches('0'))
    }
}

/// The rows of the first table under `heading` in the specification, each as its cells without the bars and the blanks (the header and the ruler are not rows).
fn spec_rows(spec: &str, heading: &str) -> Vec<Vec<String>> {
    let after = spec.split_once(heading).unwrap_or_else(|| panic!("the specification has no `{heading}`")).1;
    after
        .lines()
        .skip_while(|line| !line.starts_with('|'))
        .take_while(|line| line.starts_with('|'))
        .skip(2)
        .map(|line| line.trim().trim_matches('|').split('|').map(|cell| cell.trim().to_string()).collect())
        .collect()
}

/// The names between backticks outside the code blocks of the specification that are written like a constant (capitals and underscores).
fn spec_constants(spec: &str) -> std::collections::BTreeSet<String> {
    let mut in_block = false;
    let mut names = std::collections::BTreeSet::new();
    for line in spec.lines() {
        if line.starts_with("```") {
            in_block = !in_block;
        } else if !in_block {
            let spans = line.split('`').skip(1).step_by(2);
            names.extend(spans.filter(|s| s.len() >= 4 && s.bytes().all(|b| b.is_ascii_uppercase() || b == b'_')).map(str::to_string));
        }
    }
    names
}

/// The specification of the index (`spec/bot-index.md`) names its constants and says what each is; this is the one place where the document and the code are read together, so that a number that moves in the code
/// is not left in the document as it was. The numbers of section 5 are a measure of one day and are not tested.
#[test]
fn the_specification_of_the_index_states_the_constants_the_code_has() {
    let spec = include_str!("../../../../../spec/bot-index.md");
    let (files, chats) = (lico_search::bot_index::Tuning::default(), HistTuning::default());
    assert_eq!(
        (files.young_ns, files.spacing_ms, files.min_new, files.age_secs),
        (chats.young_ns, chats.spacing_ms, chats.min_new, chats.age_secs),
        "the two indexes are built by the same rules and the specification says it once"
    );
    let bytes = |n: usize| spec_bytes(n as u64);
    let count = |n: usize| spec_count(n as u64);
    let mut want: Vec<(String, String, String)> = vec![
        ("MAX_QUERY", "bot_find.rs", count(lico_search::bot_find::MAX_QUERY)),
        ("MAX_TERMS", "bot_find.rs", count(lico_search::bot_find::MAX_TERMS)),
        ("MAX_TERM", "bot_find.rs", count(lico_search::bot_find::MAX_TERM)),
        ("DEFAULT_LIMIT", "bot_find.rs", count(lico_search::bot_find::DEFAULT_LIMIT)),
        ("MAX_LIMIT", "bot_find.rs", count(lico_search::bot_find::MAX_LIMIT)),
        ("TIME", "bot_find.rs", spec_seconds(lico_search::bot_find::TIME.as_millis() as u64)),
        ("MAX_FILES", "bot_find.rs", count(lico_search::bot_find::MAX_FILES)),
        ("FILE_BYTES", "bot_find.rs", spec_bytes(lico_search::bot_find::FILE_BYTES)),
        ("READ_BUDGET", "bot_find.rs", spec_bytes(lico_search::bot_find::READ_BUDGET)),
        ("WALK_DEPTH", "bot_find.rs", count(lico_search::bot_find::WALK_DEPTH)),
        ("LIST_BYTES", "bot_find.rs", bytes(lico_search::bot_find::LIST_BYTES)),
        ("LOG_BYTES", "bot_find.rs", bytes(lico_search::bot_find::LOG_BYTES)),
        ("GIT_WAIT", "bot_find.rs", spec_seconds(lico_search::bot_find::GIT_WAIT.as_millis() as u64)),
        ("LINE_CHARS", "bot_find.rs", count(lico_search::bot_find::LINE_CHARS)),
        ("LINES_PER_FILE", "bot_find.rs", count(lico_search::bot_find::LINES_PER_FILE)),
        ("SEGMENT_BYTES", "bot_corpus.rs", bytes(lico_search::bot_corpus::SEGMENT_BYTES)),
        ("CORPUS_BYTES", "bot_corpus.rs", bytes(lico_search::bot_corpus::CORPUS_BYTES)),
        ("MAX_ROWS", "bot_corpus.rs", count(lico_search::bot_corpus::MAX_ROWS)),
        ("MAX_DOCS", "bot_corpus.rs", count(lico_search::bot_corpus::MAX_DOCS)),
        ("MAX_SEGMENTS", "bot_corpus.rs", count(lico_search::bot_corpus::MAX_SEGMENTS)),
        ("MANIFEST_BYTES", "bot_corpus.rs", spec_bytes(lico_search::bot_corpus::MANIFEST_BYTES)),
        ("UNIT_BYTES", "hist_corpus.rs", bytes(lico_search::hist_corpus::UNIT_BYTES)),
        ("DOC_BYTES", "hist_corpus.rs", bytes(lico_search::hist_corpus::DOC_BYTES)),
        ("READ_BYTES", "hist_corpus.rs", bytes(lico_search::hist_corpus::READ_BYTES)),
        ("NARROW_WORDS", "hist_corpus.rs", count(lico_search::hist_corpus::NARROW_WORDS)),
        ("MAX_PIECES", "hist_pieces.rs", count(lico_search::hist_pieces::MAX_PIECES)),
        ("PIECES_TEXT", "hist_pieces.rs", bytes(lico_search::hist_pieces::PIECES_TEXT)),
        ("MAX_UNITS", "hist_corpus.rs", count(lico_search::hist_corpus::MAX_UNITS)),
        ("MAX_DOCS", "hist_corpus.rs", count(lico_search::hist_corpus::MAX_DOCS)),
        ("MANIFEST_BYTES", "hist_corpus.rs", spec_bytes(lico_search::hist_corpus::MANIFEST_BYTES)),
        ("OPEN_TEXT_BYTES", "hist_corpus.rs", spec_bytes(lico_search::hist_corpus::OPEN_TEXT_BYTES)),
        ("PIECE_BYTES", "components/records/src/window.rs", spec_bytes(lico_records::PIECE_BYTES)),
        ("SEARCH_CAP", "ipc/bots_chats.rs", bytes(SEARCH_CAP)),
        ("SEARCH_FILE", "ipc/bots_chats.rs", spec_bytes(SEARCH_FILE)),
        ("BIG_FILE", "ipc/bots_chats.rs", spec_bytes(bots_chats::BIG_FILE)),
        ("HUGE_BYTES", "ipc/bots_chats.rs", spec_bytes(bots_chats::HUGE_BYTES)),
        ("CODEX_WEIGHT", "ipc/bots_chats.rs", spec_count(bots_chats::CODEX_WEIGHT)),
        ("CHATS_READ", "ipc/bots_read.rs", count(CHATS_READ)),
        ("FINDERS", "ipc/bots_read.rs", count(FINDERS)),
        ("READERS", "ipc/bots_read.rs", count(READERS)),
        ("TEXT_MAX", "ipc/bots_read.rs", bytes(TEXT_MAX)),
        ("SAID_CHARS", "ipc/bots_read.rs", count(SAID_CHARS)),
        ("TIME", "ipc/find_words.rs", spec_seconds(super::super::find_words::TIME.as_millis() as u64)),
        ("CHECKPOINT", "components/fmindex/src/lib.rs", count(lico_fmindex::CHECKPOINT)),
        ("SAMPLE", "components/fmindex/src/lib.rs", count(lico_fmindex::SAMPLE)),
        ("build.young", "both Tuning", spec_seconds((files.young_ns / 1_000_000) as u64)),
        ("build.spacing", "both Tuning", spec_seconds(files.spacing_ms)),
        ("build.min_new", "both Tuning", count(files.min_new)),
        ("build.age", "both Tuning", spec_seconds(files.age_secs * 1000)),
    ]
    .into_iter()
    .map(|(name, file, value)| (name.to_string(), file.to_string(), value))
    .collect();
    let mut said: Vec<(String, String, String)> = spec_rows(spec, "## 11. Constants")
        .into_iter()
        .map(|row| (row[0].replace('`', ""), row[2].replace('`', ""), row[1].clone()))
        .collect();
    want.sort();
    said.sort();
    let (missing, extra): (Vec<_>, Vec<_>) = (want.iter().filter(|r| !said.contains(r)).collect(), said.iter().filter(|r| !want.contains(r)).collect());
    assert!(missing.is_empty() && extra.is_empty(), "section 11 of the specification is not the code's: the code has {missing:?}, the document has {extra:?}");

    let env = [
        ("LICO_BOT_INDEX_YOUNG_MS", count((files.young_ns / 1_000_000) as usize)),
        ("LICO_BOT_INDEX_SPACING_MS", spec_count(files.spacing_ms)),
        ("LICO_BOT_INDEX_MIN_NEW", count(files.min_new)),
        ("LICO_BOT_INDEX_AGE_SECS", spec_count(files.age_secs)),
        ("LICO_HIST_INDEX_UNIT_BYTES", count(chats.unit_bytes)),
        ("LICO_HIST_INDEX_YOUNG_MS", count((chats.young_ns / 1_000_000) as usize)),
        ("LICO_HIST_INDEX_SPACING_MS", spec_count(chats.spacing_ms)),
        ("LICO_HIST_INDEX_MIN_NEW", count(chats.min_new)),
        ("LICO_HIST_INDEX_AGE_SECS", spec_count(chats.age_secs)),
        ("LICO_HIST_HUGE_BYTES", spec_count(chats.huge_bytes)),
    ];
    let rows = spec_rows(spec, "### 4.5 What the environment may change");
    let listed: Vec<(String, String)> = rows.iter().map(|row| (row[0].replace('`', ""), row[2].clone())).collect();
    let wanted: Vec<(String, String)> = env.iter().map(|(name, default)| (name.to_string(), default.clone())).collect();
    assert_eq!(listed, wanted, "the defaults of section 4.5 are the ones of the two `Tuning`s");

    let table: std::collections::BTreeSet<String> = said.iter().map(|row| row.0.clone()).collect();
    let os = ["PROT_READ", "MAP_PRIVATE", "MADV_RANDOM", "MADV_DONTNEED"];
    let unlisted: Vec<String> = spec_constants(spec).into_iter().filter(|name| !table.contains(name) && !os.contains(&name.as_str()) && !name.starts_with("LICO_")).collect();
    assert!(unlisted.is_empty(), "the specification names constants that its section 11 does not state: {unlisted:?}");

    let version = spec.lines().find_map(|line| line.strip_prefix("Version: ")).expect("the specification has a Version line");
    let parts: Vec<&str> = version.split('.').collect();
    assert!(parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())), "the Version line is major.minor.patch, not `{version}`");
}

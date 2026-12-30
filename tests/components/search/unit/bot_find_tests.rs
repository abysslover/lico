//! Tests of query terms, folding, snippet extraction, and secret redaction (`bot_find.rs`).

use super::*;
use std::time::{Duration, SystemTime};

fn terms(query: &str) -> Terms {
    Terms::parse(query).unwrap()
}

#[test]
fn a_query_is_one_to_eight_distinct_words_in_lower_case_and_nothing_else() {
    assert_eq!(Terms::parse("  Alpha\tbeta\nALPHA  ").unwrap().words(), ["alpha", "beta"]);
    assert_eq!(Terms::parse("한글 Éa").unwrap().words(), ["한글", "éa"]);
    assert_eq!(Terms::parse("a a a a a a a a a").unwrap().words(), ["a"], "nine words that are one word are one word");
    assert_eq!(Terms::parse("a b c d e f g h").unwrap().words().len(), 8);
    assert!(Terms::parse(&"x".repeat(64)).is_ok());
    let too_long_in_all = ["a", "b", "c", "d"].map(|c| c.repeat(60)).join(" "); // four words of 60, 243 characters
    let bad = ["".to_string(), "   \n".to_string(), "a b c d e f g h i".to_string(), "x".repeat(65), too_long_in_all, "bell\u{7}".to_string(), "esc\u{1b}[0m".to_string()];
    for query in bad {
        assert_eq!(Terms::parse(&query), Err("bad_request"), "{query:?}");
    }
}

#[test]
fn folding_keeps_one_character_for_one_so_the_place_of_a_word_is_the_place_in_the_real_text() {
    assert!(matches!(fold("abc 123"), Cow::Borrowed(_)), "text that has no capital is not copied");
    assert_eq!(fold("AbC"), "abc");
    let real = "İstanbul ẞ ÉCOLE 한글"; // the first capital has a lower case of two characters
    let folded = fold(real);
    assert_eq!(folded.chars().count(), real.chars().count());
    assert!(folded.starts_with('i') && folded.contains("école") && folded.contains("한글"), "{folded}");
}

#[test]
fn a_text_holds_the_words_by_a_mask_and_all_means_every_word() {
    let t = terms("alpha beta gamma");
    assert_eq!(t.all(), 0b111);
    assert_eq!(t.mask("beta and alpha"), 0b011);
    assert_eq!(t.mask("nothing"), 0);
    assert!(t.in_all("GAMMA Beta alpha") && !t.in_all("alpha beta"));
    assert_eq!(terms("a b c d e f g h").all(), 0xff);
    assert_eq!(terms("a").all(), 1);
}

#[test]
fn a_line_is_shown_on_one_line_with_no_control_character_and_a_cut_is_marked() {
    assert_eq!(clean("a\n\tb \u{1b}[31m  c", 100), "a b [31m c");
    assert_eq!(clean("abcdef", 3), "abc...");
    assert_eq!(clean("abc", 3), "abc");
    assert_eq!(clean("가나다라마", 3), "가나다...");
    assert_eq!(clean("", 5), "");
}

#[test]
fn a_snippet_is_cut_around_the_first_word_in_the_real_case_and_keeps_its_place_after_a_longer_character() {
    let one = terms("needle");
    let text = format!("{} NEEDLE here {}", "x".repeat(50), "y".repeat(300));
    let found = snippet(&text, &one, 60);
    assert!(found.starts_with("...") && found.contains("NEEDLE here") && found.chars().count() <= 60 + 6, "{found}");
    assert!(snippet("needle at the start", &one, 60).starts_with("needle"));
    let wide = format!("{} needle", "İ".repeat(40)); // each of these is two bytes and folds to one byte
    assert!(snippet(&wide, &one, 20).contains("needle"), "{}", snippet(&wide, &one, 20));
    assert_eq!(snippet("no word here", &terms("zzz"), 60), "no word here");
}

#[test]
fn the_value_after_a_word_that_names_a_secret_is_hidden_and_cannot_be_asked_for() {
    assert_eq!(redact("API_TOKEN=abc123"), "API_TOKEN= <hidden>");
    assert_eq!(redact("  \"password\": \"hunter2\","), "  \"password\": <hidden>");
    assert_eq!(redact("db_passwd = 'x y z'"), "db_passwd = <hidden>");
    assert_eq!(redact("secret_key: value # comment"), "secret_key: <hidden>");
    assert_eq!(redact("let token = parse(x);"), "let token = <hidden>");
    assert_eq!(redact("a\npassword=1\nb\n"), "a\npassword= <hidden>\nb\n", "only the line that has a place for a value is changed");
    for plain in ["fn token(&self) -> u32 {", "tokens.len() > 0", "the secret of the chat", "nothing here", ""] {
        assert!(matches!(redact(plain), Cow::Borrowed(_)), "{plain}");
    }
    assert_eq!(snippet("the password = hunter2 is here", &terms("hunter2"), 60), "the password = <hidden>", "a snippet of a saying hides it too");
}

#[test]
fn a_private_key_is_told_by_its_first_line() {
    let begin = |kind: &str| format!("{}BEGIN {kind}{}", "-----", "-----");
    for line in [begin("RSA PRIVATE KEY"), begin("OPENSSH PRIVATE KEY"), begin("PRIVATE KEY"), begin("ENCRYPTED PRIVATE KEY"), begin("PGP PRIVATE KEY BLOCK"), format!("  {}  ", begin("EC PRIVATE KEY"))] {
        assert!(key_line(&line), "{line}");
    }
    for line in ["-----BEGIN CERTIFICATE-----", "-----BEGIN PUBLIC KEY-----", "-----BEGIN PGP PUBLIC KEY BLOCK-----", "a private key is a secret", "BEGIN"] {
        assert!(!key_line(line), "{line}");
    }
}

#[test]
fn a_private_key_block_inside_a_text_is_one_line_and_the_lines_around_it_stay() {
    let (begin, end) = (|kind: &str| format!("{}BEGIN {kind}{}", "-----", "-----"), |kind: &str| format!("{}END {kind}{}", "-----", "-----"));
    let text = format!("before\n{}\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASC\nabcdef\n{}\nafter\n", begin("RSA PRIVATE KEY"), end("RSA PRIVATE KEY"));
    assert_eq!(redact(&text), "before\n<private key hidden>\nafter\n", "the block is one line and the lines around it stay");
    assert!(!snippet(&text, &terms("miie"), 80).contains("MIIE"), "a word of the key cannot be shown, so it cannot be asked for");
    let open = format!("a\n{}\n{}b\n", begin("OPENSSH PRIVATE KEY"), "x\n".repeat(KEY_LINES + 5));
    assert_eq!(redact(&open), format!("a\n<private key hidden>\n{}b\n", "x\n".repeat(5)));
    assert!(matches!(redact("a private key is kept in a safe place"), Cow::Borrowed(_)));
}

#[test]
fn changed_at_returns_mtime_in_nanoseconds() {
    let p = std::env::temp_dir().join(format!("lico-find-stamp-{}", std::process::id()));
    std::fs::write(&p, "x").unwrap();
    let stamped = SystemTime::UNIX_EPOCH + Duration::new(1_700_000_000, 123_456_789);
    std::fs::OpenOptions::new().write(true).open(&p).unwrap().set_modified(stamped).unwrap();
    let meta = std::fs::symlink_metadata(&p).unwrap();
    assert_eq!(changed_at(&meta), 1_700_000_000_123_456_789);
    let _ = std::fs::remove_file(&p);
}

use super::*;
use lico_os::unix::fs::MetadataExt;

/// A private folder that is gone when the test ends, whether it passes or not.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Folder {
        crate::handoff::usual_umask();
        let path = std::env::temp_dir().join(format!("lico-tools-test-{}", lico_util::random::random_hex(6)));
        std::fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        Folder(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn header_of(grant: &Grant, table: &Table) -> String {
    let key = table.keys.get(&grant.key).unwrap();
    format!("Bearer {}.{}", grant.key, key.secret)
}

/// The same header with another secret, by construction: the last hex digit is changed (a secret that already ended in `0000` was a run of 1 in 65536).
fn another_secret(header: &str) -> String {
    let (head, last) = header.split_at(header.len() - 1);
    format!("{head}{}", if last == "0" { "1" } else { "0" })
}

#[test]
fn another_secret_differs_from_the_header_in_its_last_digit_and_in_nothing_else_for_every_digit() {
    for digit in "0123456789abcdef".chars() {
        let header = format!("Bearer {}.{}{digit}", "k".repeat(32), "5".repeat(63));
        let other = another_secret(&header);
        assert_ne!(other, header, "{digit}");
        assert_eq!(other.len(), header.len(), "{digit}");
        assert_eq!(other[..other.len() - 1], header[..header.len() - 1], "{digit}");
    }
}

fn config_of(grant: &Grant) -> Value {
    serde_json::from_str(&std::fs::read_to_string(&grant.path).unwrap()).unwrap()
}

#[test]
fn a_key_comes_with_a_private_config_file_of_the_shape_the_program_reads() {
    let folder = Folder::new();
    let mut table = Table::default();
    let grant = table.issue(&folder.0, 4242, "abc-1_x", 3).unwrap();
    assert_eq!(grant.path, folder.0.join("abc-1_x.mcp.json"));
    assert_eq!(std::fs::metadata(&grant.path).unwrap().mode() & 0o777, 0o600);
    let header = header_of(&grant, &table);
    assert_eq!(config_of(&grant), json!({"mcpServers": {"lico": {"type": "http", "url": "http://127.0.0.1:4242/mcp", "headers": {"Authorization": header}}}}));
    assert_eq!(header.len(), "Bearer ".len() + 32 + 1 + 64);
    assert_eq!(table.lookup(&header), Some(("abc-1_x".to_string(), 3)));
}

#[test]
fn a_credential_is_known_only_whole_and_exactly() {
    let folder = Folder::new();
    let mut table = Table::default();
    let grant = table.issue(&folder.0, 1, "s1", 1).unwrap();
    let good = header_of(&grant, &table);
    let wrong_secret = another_secret(&good);
    let key = &grant.key;
    for bad in [String::new(), "Bearer".into(), good.replacen("Bearer", "bearer", 1), good[7..].to_string(), wrong_secret, format!("Bearer {key}"), format!("Bearer {key}."), format!("Bearer {key}.{}", "0".repeat(64)),
                format!("Bearer {}.{}", "0".repeat(32), &good[7 + 33..]), format!("{good} "), format!("{good}0")] {
        assert_eq!(table.lookup(&bad), None, "{bad}");
    }
    assert!(table.lookup(&good).is_some());
}

#[test]
fn a_session_has_one_key_and_a_new_one_takes_the_place_of_the_old_with_its_file() {
    let folder = Folder::new();
    let mut table = Table::default();
    let first = table.issue(&folder.0, 1, "s1", 1).unwrap();
    let other = table.issue(&folder.0, 1, "s2", 1).unwrap();
    let before = header_of(&first, &table);
    let second = table.issue(&folder.0, 1, "s1", 2).unwrap();
    assert_eq!(first.path, second.path);
    assert_eq!(table.lookup(&before), None);
    assert_eq!(table.lookup(&header_of(&second, &table)), Some(("s1".to_string(), 2)));
    assert_eq!(table.keys.len(), 2);
    assert_eq!(config_of(&second)["mcpServers"]["lico"]["headers"]["Authorization"], header_of(&second, &table));
    assert!(other.path.exists());
}

#[test]
fn the_end_of_an_old_process_leaves_what_a_newer_one_made() {
    // F10: a closed process's reader ends after the resume has made its key and its file
    let folder = Folder::new();
    let mut table = Table::default();
    let old = table.issue(&folder.0, 1, "s1", 1).unwrap();
    let new = table.issue(&folder.0, 1, "s1", 2).unwrap();
    table.release(&folder.0, &old.key);
    assert!(new.path.exists() && table.lookup(&header_of(&new, &table)).is_some());
    table.release(&folder.0, &new.key);
    assert!(!new.path.exists() && table.keys.is_empty());
    table.release(&folder.0, &new.key); // twice is nothing
}

#[test]
fn forget_takes_the_keys_and_the_file_of_a_session_and_clear_takes_all_config_files_and_nothing_else() {
    let folder = Folder::new();
    let mut table = Table::default();
    let one = table.issue(&folder.0, 1, "s1", 1).unwrap();
    let two = table.issue(&folder.0, 1, "s2", 1).unwrap();
    std::fs::write(folder.0.join("notes.txt"), "not a config").unwrap();
    table.forget(&folder.0, "s1");
    assert!(!one.path.exists() && two.path.exists() && table.keys.len() == 1);
    table.forget(&folder.0, "never-had-one");
    table.clear(&folder.0);
    assert!(!two.path.exists() && table.keys.is_empty() && folder.0.join("notes.txt").exists());
}

#[test]
fn the_first_initialize_of_a_key_takes_its_config_file_and_the_key_stays_valid() {
    let folder = Folder::new();
    let mut table = Table::default();
    let one = table.issue(&folder.0, 1, "s1", 1).unwrap();
    let two = table.issue(&folder.0, 1, "s2", 1).unwrap();
    let header = header_of(&one, &table);
    for bad in [another_secret(&header), "Bearer nope".to_string(), String::new(), format!("Bearer {}.{}", "0".repeat(32), "0".repeat(64))] {
        table.begin(&folder.0, &bad);
        assert!(one.path.exists() && two.path.exists(), "{bad}: a credential that is not whole and exact takes nothing");
    }
    table.begin(&folder.0, &header);
    assert!(!one.path.exists() && two.path.exists(), "its own file, and no other");
    assert_eq!(table.lookup(&header), Some(("s1".to_string(), 1)), "the program goes on with the credential it read");
    table.begin(&folder.0, &header); // again is nothing
    table.release(&folder.0, &one.key);
    assert!(table.keys.len() == 1 && two.path.exists());
}

#[test]
fn a_session_is_on_the_tool_connection_after_its_program_said_initialize_and_until_its_key_ends() {
    let folder = Folder::new();
    let mut table = Table::default();
    let one = table.issue(&folder.0, 1, "s1", 1).unwrap();
    table.issue(&folder.0, 1, "s2", 1).unwrap();
    assert!(!table.joined("s1") && !table.joined("s2") && !table.joined("never-had-one"), "a key whose program has not spoken is not a connection");
    table.begin(&folder.0, &header_of(&one, &table));
    assert!(table.joined("s1") && !table.joined("s2"), "its own session only");
    let again = table.issue(&folder.0, 1, "s1", 2).unwrap();
    assert!(!table.joined("s1"), "a new process has not said initialize yet");
    table.begin(&folder.0, &header_of(&again, &table));
    assert!(table.joined("s1"));
    table.release(&folder.0, &again.key);
    assert!(!table.joined("s1"));
}

#[test]
fn a_key_that_a_newer_one_replaced_cannot_take_the_file_of_the_newer() {
    let folder = Folder::new();
    let mut table = Table::default();
    let old = table.issue(&folder.0, 1, "s1", 1).unwrap();
    let old_header = header_of(&old, &table);
    let new = table.issue(&folder.0, 1, "s1", 2).unwrap();
    table.begin(&folder.0, &old_header);
    assert!(new.path.exists(), "the file belongs to the process that is running");
    table.begin(&folder.0, &header_of(&new, &table));
    assert!(!new.path.exists());
    let third = table.issue(&folder.0, 1, "s1", 3).unwrap();
    assert!(third.path.exists(), "a resume is given a file again, to be taken at its own first initialize");
}

#[test]
fn a_limited_key_is_known_as_limited_keeps_its_file_for_the_program_to_start_again_and_is_never_on_the_connection() {
    let folder = Folder::new();
    let mut table = Table::default();
    let whole = table.issue(&folder.0, 1, "s1", 1).unwrap();
    let alone = table.issue_limited(&folder.0, 1, "s2", 1).unwrap();
    let (whole_header, alone_header) = (header_of(&whole, &table), header_of(&alone, &table));
    assert!(!table.limited(&whole_header) && table.limited(&alone_header));
    assert!(table.limited("Bearer nope") && table.limited("") && table.limited(&format!("Bearer {}.{}", "0".repeat(32), "0".repeat(64))), "a credential that is not known is limited, never widened");
    assert_eq!(config_of(&alone)["mcpServers"]["lico"]["headers"]["Authorization"], alone_header, "the file of the relay is the one a Claude session gets");
    assert_eq!(std::fs::metadata(&alone.path).unwrap().mode() & 0o777, 0o600);
    table.begin(&folder.0, &alone_header);
    table.begin(&folder.0, &alone_header);
    assert!(alone.path.exists(), "the program starts its relay again when it likes: the file stays at the first initialize and at the next");
    assert!(!table.joined("s2"), "the tool bot alone is not the connection that a notice may point to");
    table.begin(&folder.0, &whole_header);
    assert!(!whole.path.exists() && table.joined("s1"), "a whole key is as before");
    assert_eq!(table.lookup(&alone_header), Some(("s2".to_string(), 1)), "and it is a key like the others: the session and the generation it was made for");
}

#[test]
fn the_end_of_the_process_or_of_the_session_takes_the_key_and_the_file_of_a_limited_key_and_a_newer_key_takes_its_place() {
    let folder = Folder::new();
    let mut table = Table::default();
    let first = table.issue_limited(&folder.0, 1, "s1", 1).unwrap();
    let first_header = header_of(&first, &table);
    let second = table.issue_limited(&folder.0, 1, "s1", 2).unwrap();
    assert!(table.lookup(&first_header).is_none() && second.path.exists(), "a start that came after takes the place of the one before");
    table.release(&folder.0, &first.key);
    assert!(second.path.exists() && table.limited(&header_of(&second, &table)), "the end of the old process leaves what the new one made");
    table.release(&folder.0, &second.key);
    assert!(!second.path.exists() && table.keys.is_empty());
    let (third, fourth) = (table.issue_limited(&folder.0, 1, "s3", 1).unwrap(), table.issue_limited(&folder.0, 1, "s4", 1).unwrap());
    table.forget(&folder.0, "s3");
    assert!(!third.path.exists() && fourth.path.exists(), "a session closed or deleted");
    table.clear(&folder.0);
    assert!(!fourth.path.exists() && table.keys.is_empty(), "the host stops");
    let whole = table.issue(&folder.0, 1, "s5", 1).unwrap();
    let alone = table.issue_limited(&folder.0, 1, "s5", 2).unwrap();
    assert!(table.lookup(&header_of(&alone, &table)).is_some() && table.keys.len() == 1 && alone.path == whole.path, "a session has one key, whatever its reach");
}

#[test]
fn a_session_id_that_is_not_plain_is_refused_and_writes_nothing() {
    let folder = Folder::new();
    let mut table = Table::default();
    for bad in ["", "../x", "a/b", "a b", ".hidden", "x\0y", &"a".repeat(65), "한글"] {
        assert!(table.issue(&folder.0, 1, bad, 1).is_err(), "{bad:?}");
    }
    assert!(table.keys.is_empty() && std::fs::read_dir(&folder.0).unwrap().next().is_none());
}

#[test]
fn reset_makes_the_folder_owner_only_and_empties_the_config_files_of_an_earlier_host() {
    let folder = Folder::new();
    let dir = folder.0.join("tools");
    std::fs::DirBuilder::new().mode(0o755).create(&dir).unwrap();
    std::fs::write(dir.join("old.mcp.json"), "{}").unwrap();
    std::fs::write(dir.join("keep.txt"), "mine").unwrap();
    reset(dir.clone()).unwrap();
    assert_eq!(std::fs::metadata(&dir).unwrap().mode() & 0o777, 0o700);
    assert!(!dir.join("old.mcp.json").exists() && dir.join("keep.txt").exists());
}

#[test]
fn a_credential_that_is_not_accepted_says_why_in_a_word_and_never_shows_the_credential() {
    let folder = Folder::new();
    let mut table = Table::default();
    let old = table.issue(&folder.0, 1, "s1", 1).unwrap();
    let old_header = header_of(&old, &table);
    let new = table.issue(&folder.0, 1, "s1", 2).unwrap();
    let good = header_of(&new, &table);
    let wrong_secret = another_secret(&good);
    assert_eq!(table.check(&good), Ok(("s1".to_string(), 2)));
    assert_eq!(table.check("Bearer nope"), Err(Refusal::Malformed));
    assert_eq!(table.check(""), Err(Refusal::Malformed));
    assert_eq!(table.check(&format!("Bearer {}.{}", "0".repeat(32), "0".repeat(64))), Err(Refusal::UnknownKey));
    assert_eq!(table.check(&old_header), Err(Refusal::UnknownKey), "a key that a resume replaced is unknown, not wrong");
    assert_eq!(table.check(&wrong_secret), Err(Refusal::WrongSecret("s1".to_string())));
    let words: Vec<String> = [Refusal::Malformed, Refusal::UnknownKey, Refusal::WrongSecret("s1".into()), Refusal::SessionGone("s1".into()),
                              Refusal::StaleGeneration { session: "s1".into(), made_for: 1, now: 2 }].iter().map(Refusal::describe).collect();
    assert_eq!(words, ["malformed", "unknown_key", "wrong_secret session=s1", "session_gone session=s1", "stale_generation session=s1 key_generation=1 generation=2"]);
    for word in &words {
        assert!(!word.contains(&new.key) && !word.contains("Bearer"), "{word}");
    }
}

#[test]
fn a_key_of_a_session_that_is_gone_or_has_moved_on_is_refused_with_the_word_for_it() {
    use crate::test_shared::{world, ONE, TWO};
    let w = world(&[ONE, TWO]);
    assert_eq!(live(&w.shared, (ONE.to_string(), 1)), Ok(ONE.to_string()));
    assert_eq!(live(&w.shared, ("no-such-session".to_string(), 1)), Err(Refusal::SessionGone("no-such-session".to_string())));
    w.with(TWO, |s| s.purged = true);
    assert_eq!(live(&w.shared, (TWO.to_string(), 1)), Err(Refusal::SessionGone(TWO.to_string())));
    w.with(ONE, |s| s.generation = 3);
    assert_eq!(live(&w.shared, (ONE.to_string(), 1)), Err(Refusal::StaleGeneration { session: ONE.to_string(), made_for: 1, now: 3 }));
}

#[test]
fn the_refusal_line_is_logged_with_a_word_and_a_budget_of_its_own() {
    let limits = Limits {
        rate: Mutex::new(Bucket { tokens: BURST, at: Instant::now() }),
        failed: Mutex::new(Bucket { tokens: FAILED_PER_SECOND, at: Instant::now() }),
        noted: Mutex::new(Bucket { tokens: NOTED_BURST, at: Instant::now() }),
    };
    assert_eq!(refusal_line(401, &Refusal::UnknownKey), "lico-host: tool refused 401 reason=unknown_key");
    assert_eq!(refusal_line(429, &Refusal::WrongSecret("s1".into())), "lico-host: tool refused 429 reason=wrong_secret session=s1");
    assert_eq!(noted(&limits, 401, &Refusal::Malformed).as_deref(), Some("lico-host: tool refused 401 reason=malformed"), "the first refusal is written");
    assert_eq!(noted(&limits, 429, &Refusal::UnknownKey).as_deref(), Some("lico-host: tool refused 429 reason=unknown_key"), "the status written is the status answered");
    let said = (0..1000).filter(|_| noted(&limits, 401, &Refusal::Malformed).is_some()).count();
    assert!(said as f64 <= NOTED_BURST + 2.0, "a guesser cannot fill the log: {said} lines in an instant");
}

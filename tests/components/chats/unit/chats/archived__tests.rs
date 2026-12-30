use super::*;

#[test]
fn what_is_archived_is_written_read_back_and_taken_out_and_a_damaged_file_is_left_alone() {
    let state = std::env::temp_dir().join(format!("lico_archived_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&state).unwrap();
    let file = state.join(FILE);
    open(&state);
    assert!(!is("claude", "c-put-away") && !file.exists());
    set(&state, "claude", "c-put-away", true).unwrap();
    assert!(is("claude", "c-put-away") && !is("codex", "c-put-away"), "the name of a conversation counts with its provider");
    open(&state);
    assert!(is("claude", "c-put-away"), "read back at the next start");
    assert_eq!(settled("claude", "c-another", &|| 5), None, "a conversation that is not archived has the time of its record");
    assert_eq!(settled("claude", "c-put-away", &|| 70), Some(70), "settled when it is first listed");
    assert_eq!(settled("claude", "c-put-away", &|| 90), Some(70), "and what is written into its record later does not move it");
    open(&state);
    assert_eq!(settled("claude", "c-put-away", &|| 90), Some(70), "nor does a restart of the host");
    set(&state, "claude", "c-put-away", true).unwrap();
    assert_eq!(settled("claude", "c-put-away", &|| 90), Some(70), "nor archiving it once more");
    set(&state, "claude", "c-put-away", false).unwrap();
    assert!(!is("claude", "c-put-away"));
    set(&state, "claude", "c-put-away", true).unwrap();
    assert_eq!(settled("claude", "c-put-away", &|| 90), Some(90), "taken out and put away again, it is settled anew");
    set(&state, "claude", "c-put-away", false).unwrap();
    std::fs::write(&file, r#"{"version":1,"archived":[{"provider":"claude","conversation":"c-of-before"}]}"#).unwrap();
    open(&state);
    assert_eq!(settled("claude", "c-of-before", &|| 40), Some(40), "a file of an earlier version names no time");
    assert_eq!(set(&state, "claude", "../x", true), Err("bad_request"));
    std::fs::write(&file, "{ this is not json").unwrap();
    open(&state);
    assert_eq!(set(&state, "claude", "c-put-away", true), Err("archive_unreadable"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ this is not json");
    std::fs::remove_dir_all(&state).unwrap();
    open(&state);
}

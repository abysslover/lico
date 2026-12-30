use super::*;

#[test]
fn the_table_knows_capture_clipboard_read_and_computer() {
    assert!(lookup("capture").is_some());
    assert!(lookup("clipboard_read").is_some());
    assert!(lookup("computer").is_some());
    assert!(lookup("unknown").is_none());
}

use super::*;

#[test]
fn the_table_knows_capture_and_the_clipboard_read_and_nothing_else() {
    assert!(lookup("capture").is_some());
    assert!(lookup("clipboard_read").is_some());
    for name in ["", "Capture", "capture ", "Clipboard_read", "clipboard_read ", "clipboard", "clipboard_write", "Computer", "xjob", "--screen"] {
        assert!(lookup(name).is_none(), "{name:?}");
    }
    fn dummy(_: &[String]) -> ! {
        std::process::exit(0)
    }
    assert!(lookup_with("computer", &[("computer", dummy)]).is_some());
    let mut names: Vec<&str> = JOBS.iter().map(|(n, _)| *n).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), JOBS.len(), "a job name is listed once");
}

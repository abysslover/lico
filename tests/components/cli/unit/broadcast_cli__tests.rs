use super::*;
use std::path::PathBuf;

#[test]
fn parses_plain_text_flags_and_stdin_cleanly() {
    let cwd = PathBuf::from("/work/repo");
    assert_eq!(
        parse_broadcast(&["hello\r\nall"], &cwd, || unreachable!()).unwrap(),
        json!({"op": "transfer.broadcast", "text": "hello\nall"})
    );
    assert_eq!(
        parse_broadcast(&["--folder-prefix", "/proj/a", "--include-disconnected", "go"], &cwd, || unreachable!()).unwrap(),
        json!({"op": "transfer.broadcast", "text": "go", "folder_prefix": "/proj/a", "include_disconnected": true})
    );
    assert_eq!(
        parse_broadcast(&["-", "--folder-prefix", "sub/dir"], &cwd, || "from stdin".into()).unwrap(),
        json!({"op": "transfer.broadcast", "text": "from stdin", "folder_prefix": "/work/repo/sub/dir"})
    );
}

#[test]
fn rejects_missing_text_duplicate_flags_and_unknown_options() {
    let cwd = PathBuf::from("/work");
    for bad in [
        &[][..],
        &["--include-disconnected"][..],
        &["hi", "extra"][..],
        &["hi", "--unknown"][..],
        &["hi", "--folder-prefix"][..],
        &["hi", "--from", "s1"][..],
        &["hi", "--include-disconnected", "--include-disconnected"][..],
        &["--help"][..],
    ] {
        assert_eq!(parse_broadcast(bad, &cwd, || "x".into()), Err("usage"), "{bad:?}");
    }
    assert_eq!(parse_broadcast(&["-"], &cwd, String::new), Err("usage"));
}

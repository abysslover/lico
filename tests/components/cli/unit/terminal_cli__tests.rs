use super::*;
use serde_json::Map;

fn map(v: &Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

#[test]
fn each_command_builds_the_request_the_operation_accepts() {
    let cwd = Path::new("/work/here");
    for (args, want) in [
        (vec!["open"], json!({"op": "terminal.open", "cwd": "/work/here"})),
        (vec!["open", "--cwd", "/srv/x"], json!({"op": "terminal.open", "cwd": "/srv/x"})),
        (vec!["open", "--cwd", "sub"], json!({"op": "terminal.open", "cwd": "/work/here/sub"})),
        (vec!["open", "--shell", "/bin/zsh", "--size", "100x30"], json!({"op": "terminal.open", "cwd": "/work/here", "shell": "/bin/zsh", "cols": 100, "rows": 30})),
        (vec!["open", "--ssh-host", "gpu-box"], json!({"op": "terminal.open", "ssh_host": "gpu-box"})),
        (vec!["open", "--ssh-host", "gpu-box", "--cwd", "/srv/app"], json!({"op": "terminal.open", "ssh_host": "gpu-box", "cwd": "/srv/app"})),
        (vec!["list"], json!({"op": "terminal.list"})),
        (vec!["close", "t3"], json!({"op": "terminal.close", "tab": "t3"})),
        (vec!["send", "t1", "ls"], json!({"op": "terminal.input", "tab": "t1", "text": "ls"})),
        (vec!["send", "t1", "ls", "--enter"], json!({"op": "terminal.input", "tab": "t1", "text": "ls\r"})),
        (vec!["show", "t1"], json!({"op": "terminal.watch", "tab": "t1", "seq": 0})),
        (vec!["show", "t1", "--scroll", "40"], json!({"op": "terminal.watch", "tab": "t1", "seq": 0, "scroll": 40})),
        (vec!["show", "t1", "--text"], json!({"op": "terminal.watch", "tab": "t1", "seq": 0})),
        (vec!["resize", "t1", "120x40"], json!({"op": "terminal.resize", "tab": "t1", "cols": 120, "rows": 40})),
    ] {
        let got = request(&args, cwd).unwrap();
        assert_eq!(got, want, "{args:?}");
        assert!(lico_terminal::valid(got["op"].as_str().unwrap(), &map(&got)), "{args:?}: the host accepts what the command builds");
    }
}

#[test]
fn a_usage_error_is_refused_before_anything_is_sent() {
    let cwd = Path::new("/w");
    for args in [
        vec![],
        vec!["open", "--bogus"],
        vec!["open", "--cwd"],
        vec!["open", "--cwd", "/a", "--cwd", "/b"],
        vec!["open", "--size", "80"],
        vec!["open", "--size", "0x24"],
        vec!["open", "--size", "axb"],
        vec!["open", "--ssh-host", "gpu-box", "--shell", "/bin/sh"],
        vec!["open", "--ssh-host", "gpu-box", "--cwd", "rel"],
        vec!["list", "extra"],
        vec!["close"],
        vec!["send", "t1"],
        vec!["send", "t1", "x", "--nope"],
        vec!["show"],
        vec!["show", "t1", "--scroll"],
        vec!["show", "t1", "--scroll", "-1"],
        vec!["show", "t1", "--other"],
        vec!["resize", "t1"],
        vec!["resize", "t1", "wide"],
        vec!["nothing"],
    ] {
        assert!(request(&args, cwd).is_err(), "{args:?}");
    }
}

#[test]
fn show_text_prints_the_runs_joined_and_drops_the_blank_bottom() {
    let reply = json!({"ok": 1, "lines": [[["he", -1, -1, 0], ["llo", 1, -1, 1]], [], [["x", -1, -1, 0]], [], []]});
    assert_eq!(plain_text(&["show", "t1", "--text"], &reply).unwrap(), "hello\n\nx\n");
    assert_eq!(plain_text(&["show", "t1"], &reply), None, "without --text the reply is printed as it is");
    assert_eq!(plain_text(&["list"], &reply), None);
    assert_eq!(plain_text(&["show", "t1", "--text"], &json!({"ok": 0, "error": "unknown_tab"})), None);
}

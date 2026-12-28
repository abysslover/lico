//! The terminals as the next build of the host gets them (M31-P12). The gate of the pipes is of the whole process, so this is a test program of its own; the shell that goes on is seen in
//! `tests/stage/tests/all/host/host_replacement.rs`, where the process really becomes another one.

use lico_terminal::{Host, Terminals};
use serde_json::{json, Map, Value};
use std::time::{Duration, Instant};

#[test]
fn a_terminal_is_handed_over_with_its_screen_its_shell_and_its_number() {
    lico_procs::init_spawner();
    let folder = |path: &str| Ok(path.to_string());
    let vars = vec![("PATH".to_string(), std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".into()))];
    let run = |on: &Terminals, v: Value| -> Result<Map<String, Value>, &'static str> {
        let request = v.as_object().unwrap().clone();
        on.run(request["op"].as_str().unwrap(), &request, &Host { folder: &folder, ssh_open: None, vars: vars.clone() })
    };
    let one = Terminals::new();
    for _ in 0..2 {
        run(&one, json!({"op": "terminal.open", "cwd": "/", "shell": "/bin/sh", "cols": 50, "rows": 5})).unwrap();
    }
    run(&one, json!({"op": "terminal.close", "tab": "t1"})).unwrap();
    run(&one, json!({"op": "terminal.input", "tab": "t2", "text": "echo $((40 + 2))한글\n"})).unwrap();
    let text = |on: &Terminals| run(on, json!({"op": "terminal.text", "tab": "t2", "from": [0, 0], "to": [100, 50]})).unwrap()["text"].as_str().unwrap().to_string();
    let end = Instant::now() + Duration::from_secs(20);
    while !text(&one).contains("42한글") {
        assert!(Instant::now() < end, "the shell never answered: {}", text(&one));
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(200)); // the prompt after it
    let (list, seen) = (run(&one, json!({"op": "terminal.list"})).unwrap(), text(&one));

    assert!(lico_procs::PIPES.shut());
    let (said, open) = one.hand_over(Instant::now() + Duration::from_secs(5));
    assert_eq!(open.len(), 1);
    assert_eq!(run(&one, json!({"op": "terminal.list"})).unwrap()["terminals"], json!([]), "it is the other's now");
    let two = Terminals::new();
    two.take_over(&said);
    assert_eq!((run(&two, json!({"op": "terminal.list"})).unwrap(), text(&two)), (list, seen));
    assert!(run(&two, json!({"op": "terminal.watch", "tab": "t2", "seq": said["tabs"][0]["change"]})).is_ok(), "a window that saw the last state of the build before is shown the first of this one");
    let next = run(&two, json!({"op": "terminal.open", "cwd": "/", "shell": "/bin/sh"})).unwrap();
    assert_eq!(next["tab"], "t3", "no number is given twice");

    // a screen that this build cannot read: the shell goes on, with an empty one
    let mut other = said.clone();
    other["tabs"][0]["screen"] = json!("AAAA");
    let three = Terminals::new();
    three.take_over(&other);
    assert_eq!(text(&three).trim(), "");
    two.close_all();
}

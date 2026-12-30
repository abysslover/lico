use super::*;

#[test]
fn cli_subcommands_build_valid_sandbox_requests() {
    let cwd = Path::new("/work/here");
    for (args, want) in [
        (vec!["profiles"], json!({"op": "sandbox.profiles"})),
        (vec!["list", "--profile", "p1"], json!({"op": "sandbox.list", "profile": "p1"})),
        (vec!["new", "--profile", "p1", "--job", "j1", "--net", "off", "--ssd"], json!({"op": "sandbox.new", "profile": "p1", "job": "j1", "net": "off", "ssd": true})),
        (vec!["put", "--profile", "p1", "--job", "j1", "--src", "a.txt"], json!({"op": "sandbox.put", "profile": "p1", "job": "j1", "src": "/work/here/a.txt"})),
        (vec!["run", "--profile", "p1", "--job", "j1", "--timeout", "15", "--thinking", "solve it"], json!({"op": "sandbox.run", "profile": "p1", "job": "j1", "timeout_secs": 15, "thinking": true, "prompt": "solve it"})),
        (vec!["run", "--profile", "p1", "--job", "j1", "-"], json!({"op": "sandbox.run", "profile": "p1", "job": "j1", "prompt": "from-stdin"})),
        (vec!["inspect", "--profile", "p1", "--job", "j1"], json!({"op": "sandbox.inspect", "profile": "p1", "job": "j1"})),
        (vec!["pull", "--profile", "p1", "--job", "j1", "--dest", "out", "--file", "SUMMARY.md", "--force"], json!({"op": "sandbox.pull", "profile": "p1", "job": "j1", "dest": "/work/here/out", "file": "SUMMARY.md", "force": true})),
        (vec!["clean", "--profile", "p1", "--job", "j1", "--all"], json!({"op": "sandbox.clean", "profile": "p1", "job": "j1", "all": true})),
        (vec!["tui-cmd", "--profile", "p1", "--job", "j1", "--mode", "shell", "--net", "allowlist"], json!({"op": "sandbox.tui_cmd", "profile": "p1", "job": "j1", "mode": "shell", "net": "allowlist"})),
    ] {
        let got = request_with_stdin(&args, cwd, || "from-stdin".to_string()).unwrap();
        assert_eq!(got, want, "{args:?}");
    }
    assert!(request_with_stdin(&[], cwd, String::new).is_err());
    assert!(request_with_stdin(&["list"], cwd, String::new).is_err());
    assert!(request_with_stdin(&["run", "--profile", "p1", "--job", "j1", "--bogus", "hi"], cwd, String::new).is_err());
}

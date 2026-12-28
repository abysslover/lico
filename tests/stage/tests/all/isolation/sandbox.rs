//! `lico sandbox …`: a runner of the person that a file of settings names, what the command hands it, and the edges: a file of settings or a runner others could change, the folder of the host's
//! state, and the HTTP door.

use crate::cli::{ok, only_over_the_socket, refused};
use lico_stage::terminals::script;
use lico_stage::{host, Folder, Host, Start};
use serde_json::{json, Value};
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};

/// It writes down what it was given and answers as the runner of the person does.
const RUNNER: &str = r#"cmd="${1:-}"
case "$cmd" in
  list)
    printf 'JOB_ID  TIER  NET  OUTBOX  PATH\n'
    printf 'j1  hdd  off  1  /tmp/j1\n'
    ;;
  inspect)
    printf '=== Job: %s (/tmp/%s) ===\n{"id": "%s", "net": "off"}\n' "$2" "$2" "$2"
    printf '=== inbox/ ===\nin.txt\n'
    printf '=== work/ ===\nrun.log\n'
    printf '=== outbox/ ===\nout.txt (verified SHA-256)\n'
    printf '=== outbox/SUMMARY.md (head) ===\nDone ok\n'
    printf '=== Egress Audit ===\ntotal=2 allow=1 deny=1\n'
    ;;
  new|push|run|pull|clean) printf 'ok %s\n' "$cmd" ;;
  *) printf 'unknown %s\n' "$cmd" >&2; exit 1 ;;
esac"#;

struct Runner {
    host: Host,
    token: String,
    state: PathBuf,
    settings: PathBuf,
    runner: PathBuf,
    calls: PathBuf,
    work: PathBuf,
    folder: Folder,
}

fn close(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

impl Runner {
    fn new() -> Runner {
        let folder = Folder::new();
        let (state, token, calls) = (folder.folder("state"), folder.join("http.token"), folder.join("calls.log"));
        close(&state, 0o700);
        let host = host(&folder, Start::default().arg("--state-dir").arg(&state).args(["--http-port", "auto", "--http-token-file"]).arg(&token));
        let runner = script(&folder, "runner.sh", &format!("printf '%s\\n' \"$*\" >> {}\n{RUNNER}", calls.display()));
        close(&runner, 0o700);
        let token = std::fs::read_to_string(token).unwrap().trim().into();
        Runner { host, token, settings: state.join("sandboxes.json"), state, runner, calls, work: folder.folder("work"), folder }
    }

    fn write(&self, text: &str, mode: u32) {
        std::fs::write(&self.settings, text).unwrap();
        close(&self.settings, mode);
    }

    fn profile(&self) -> String {
        json!({"profiles": [{"id": "box", "label": "Sandbox Box", "runner": self.runner, "default_net": "off", "default_job": "j1"}]}).to_string()
    }

    /// `lico sandbox VERB --profile box --job j1 …`
    #[track_caller]
    fn job(&self, verb: &str, more: &[&str]) -> Value {
        ok(&self.host, &self.work, &[&["sandbox", verb, "--profile", "box", "--job", "j1"], more].concat())
    }

    #[track_caller]
    fn job_refused(&self, verb: &str, more: &[&str]) -> String {
        refused(&self.host, &self.work, &[&["sandbox", verb, "--profile", "box", "--job", "j1"], more].concat())
    }
}

#[test]
fn a_file_of_settings_or_a_runner_that_others_could_change_is_not_used() {
    let b = Runner::new();
    let profiles = ["sandbox", "profiles"];
    assert_eq!(ok(&b.host, &b.work, &profiles)["profiles"], json!([]), "without a file there is none");
    let refused = || refused(&b.host, &b.work, &profiles);
    b.write(&b.profile(), 0o644);
    assert_eq!(refused(), "config_insecure");
    std::fs::remove_file(&b.settings).unwrap();
    let outside = b.folder.join("outside.json");
    std::fs::write(&outside, b.profile()).unwrap();
    close(&outside, 0o600);
    symlink(&outside, &b.settings).unwrap();
    assert_eq!(refused(), "config_insecure", "a link to a good file");
    std::fs::remove_file(&b.settings).unwrap();
    b.write("{bad-json", 0o600);
    assert_eq!(refused(), "config_invalid");
    b.write(&b.profile(), 0o600);
    close(&b.runner, 0o720);
    assert_eq!(refused(), "runner_invalid");
    close(&b.runner, 0o700);
    assert_eq!(ok(&b.host, &b.work, &profiles)["profiles"][0]["id"], "box", "and as it was before, it is used");
}

#[test]
fn a_job_is_made_filled_run_looked_at_emptied_and_cleaned_by_the_runner_of_the_person() {
    let b = Runner::new();
    b.write(&b.profile(), 0o600);
    let (source, pulled) = (b.work.join("input.txt"), b.work.join("pulled"));
    std::fs::write(&source, "hello").unwrap();
    let (from, to) = (source.to_str().unwrap(), pulled.to_str().unwrap());
    assert_eq!(b.job("new", &["--net", "off"])["exit_code"], 0);
    assert_eq!(ok(&b.host, &b.work, &["sandbox", "list", "--profile", "box"])["jobs"][0]["job_id"], "j1");
    assert_eq!(b.job("put", &["--src", from])["exit_code"], 0);
    assert_eq!(b.job("run", &["--timeout", "10", "--thinking", "check input"])["exit_code"], 0);
    let seen = b.job("inspect", &[]);
    assert_eq!((&seen["inspect"]["egress"], &seen["inspect"]["verified"]), (&json!({"total": 2, "allow": 1, "deny": 1}), &json!(true)));
    assert_eq!(b.job("pull", &["--dest", to, "--file", "out.txt", "--force"])["exit_code"], 0);
    assert_eq!(b.job("tui-cmd", &["--mode", "tui", "--net", "off"])["command"], format!("'{}' 'tui' 'j1' --net 'off'", b.runner.display()));
    assert_eq!(b.job("clean", &["--all"])["exit_code"], 0);
    let real = |path: &Path| path.canonicalize().unwrap_or(path.into()).display().to_string();
    let expected = [
        "new j1 --net off".to_string(),
        "list".into(),
        format!("push j1 {}", real(&source)),
        "run j1 --net off --timeout 10 --thinking check input".into(),
        "inspect j1".into(),
        format!("pull j1 {} --file out.txt --force", real(&pulled)),
        "clean j1 --all".into(),
    ];
    assert_eq!(std::fs::read_to_string(&b.calls).unwrap().lines().collect::<Vec<_>>(), expected);
}

#[test]
fn nothing_goes_into_a_job_from_the_state_of_the_host_nor_out_of_one_into_it() {
    let b = Runner::new();
    b.write(&b.profile(), 0o600);
    let secret = b.state.join("secret.txt");
    std::fs::write(&secret, "topsecret").unwrap();
    let link = b.work.join("link_in_state");
    symlink(&secret, &link).unwrap();
    for path in [&secret, &link] {
        assert_eq!(b.job_refused("put", &["--src", path.to_str().unwrap()]), "path_forbidden", "{path:?}");
    }
    assert_eq!(b.job_refused("pull", &["--dest", b.state.join("out_sub").to_str().unwrap()]), "path_forbidden");
    assert!(!b.calls.exists(), "the runner was not asked");
}

#[test]
fn the_http_door_takes_nothing_of_a_sandbox() {
    let b = Runner::new();
    b.write(&b.profile(), 0o600);
    let source = b.work.join("input.txt");
    std::fs::write(&source, "hello").unwrap();
    let requests = [
        json!({"op": "sandbox.profiles"}),
        json!({"op": "sandbox.list", "profile": "box"}),
        json!({"op": "sandbox.new", "profile": "box", "job": "j1"}),
        json!({"op": "sandbox.put", "profile": "box", "job": "j1", "src": source}),
        json!({"op": "sandbox.run", "profile": "box", "job": "j1", "prompt": "hi"}),
        json!({"op": "sandbox.inspect", "profile": "box", "job": "j1"}),
        json!({"op": "sandbox.pull", "profile": "box", "job": "j1", "dest": b.work.join("pulled")}),
        json!({"op": "sandbox.clean", "profile": "box", "job": "j1"}),
        json!({"op": "sandbox.tui_cmd", "profile": "box", "job": "j1"}),
    ];
    only_over_the_socket(&b.host, &b.token, requests);
    assert!(!b.calls.exists(), "the runner was not asked");
}

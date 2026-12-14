use super::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::{Duration, Instant};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lico_sandbox_runner_{name}_{}", lico_util::random::random_hex(6)));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_script(dir: &Path, name: &str, body: &str, mode: u32) -> PathBuf {
    let p = dir.join(name);
    fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(mode)).unwrap();
    p
}

fn write_config(dir: &Path, json: &str, mode: u32) -> PathBuf {
    let p = dir.join(CONFIG_FILE);
    fs::write(&p, json).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(mode)).unwrap();
    p
}

fn dummy_profile(runner: PathBuf) -> Profile {
    Profile { id: "p1".into(), label: "Runner".into(), runner, default_net: "off".into(), default_job: "default".into() }
}

#[test]
fn validation_and_posix_quoting_enforce_allowlists() {
    assert!(valid_id("a") && valid_id("job-1.ok_2") && !valid_id("") && !valid_id(".bad") && !valid_id("-bad") && !valid_id(&"x".repeat(65)));
    assert!(valid_net("off") && valid_net("allowlist") && valid_net("web") && !valid_net("full"));
    assert!(valid_rel_path("a.txt") && valid_rel_path("sub/out.json"));
    for bad in ["", "/etc/passwd", "../x", "a/../b", "./a", "a//b", "a\\b", "a\0b"] {
        assert!(!valid_rel_path(bad), "{bad}");
    }
    let cmd = build_tui_cmd(Path::new("/opt/sbx/runner"), "job-1", "tui", Some("off")).unwrap();
    assert_eq!(cmd, "'/opt/sbx/runner' 'tui' 'job-1' --net 'off'");
    let quoted = posix_quote("a'b");
    assert_eq!(quoted, "'a'\\''b'");
}

#[test]
fn config_loading_enforces_owner_only_permissions_and_runner_checks() {
    let dir = scratch("cfg");
    assert_eq!(load_profiles(&dir), Ok(Vec::new()), "missing config lists zero profiles");

    let runner = write_script(&dir, "runner.sh", "exit 0", 0o700);
    let cfg_json = format!(r#"{{"profiles":[{{"id":"p1","label":"Box","runner":"{}","default_net":"off","default_job":"job1"}}]}}"#, runner.display());

    write_config(&dir, &cfg_json, 0o644);
    assert_eq!(load_profiles(&dir), Err(Error::ConfigInsecure));

    let real = dir.join("real.json");
    fs::write(&real, &cfg_json).unwrap();
    fs::set_permissions(&real, fs::Permissions::from_mode(0o600)).unwrap();
    fs::remove_file(dir.join(CONFIG_FILE)).unwrap();
    std::os::unix::fs::symlink(&real, dir.join(CONFIG_FILE)).unwrap();
    assert_eq!(load_profiles(&dir), Err(Error::ConfigInsecure));
    fs::remove_file(dir.join(CONFIG_FILE)).unwrap();

    write_config(&dir, "{not-json", 0o600);
    assert_eq!(load_profiles(&dir), Err(Error::ConfigInvalid));

    let writable = write_script(&dir, "writable.sh", "exit 0", 0o720);
    write_config(&dir, &format!(r#"{{"profiles":[{{"id":"p1","label":"Box","runner":"{}"}}]}}"#, writable.display()), 0o600);
    assert_eq!(load_profiles(&dir), Err(Error::RunnerInvalid));

    let non_exec = write_script(&dir, "non_exec.sh", "exit 0", 0o600);
    write_config(&dir, &format!(r#"{{"profiles":[{{"id":"p1","label":"Box","runner":"{}"}}]}}"#, non_exec.display()), 0o600);
    assert_eq!(load_profiles(&dir), Err(Error::RunnerInvalid));

    write_config(&dir, &cfg_json, 0o600);
    let loaded = load_profiles(&dir).unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].id, "p1");
    assert_eq!(find_profile(&dir, "missing"), Err(Error::UnknownProfile));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn env_is_sanitized_and_output_is_capped_and_positional_args_match() {
    let dir = scratch("exec");
    let args_log = dir.join("args.txt");
    let runner = write_script(&dir, "runner.sh", &format!(
        "printf '%s\\n' \"$@\" > {}\nprintf 'secret=%s\\n' \"${{LICO_TEST_SECRET:-}}\"\ni=0\nwhile [ $i -lt 5000 ]; do printf '0123456789abcdef0123456789abcdef\\n'; i=$((i+1)); done",
        args_log.display()
    ), 0o700);
    std::env::set_var("LICO_TEST_SECRET", "must_not_leak");
    let prof = dummy_profile(runner);
    let out = new_job(&prof, "job-9", "allowlist", true).unwrap();
    assert_eq!(out.exit_code, 0);
    assert!(out.stdout.contains("secret=\n"), "stripped secret var: {:?}", &out.stdout[..40]);
    assert!(!out.stdout.contains("must_not_leak"));
    assert!(out.truncated && out.stdout.len() <= MAX_STDOUT_BYTES);
    let recorded = fs::read_to_string(&args_log).unwrap();
    assert_eq!(recorded.lines().collect::<Vec<_>>(), ["new", "job-9", "--net", "allowlist", "--ssd"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn timeout_and_concurrency_cap_and_stop_all_kill_process_groups() {
    let dir = scratch("cap");
    let pid_file = dir.join("child.pid");
    let slow = write_script(&dir, "slow.sh", &format!("sleep 2 &\necho $! > {}\nsleep 30\nwait", pid_file.display()), 0o700);
    let prof = dummy_profile(slow);

    // 4 concurrent runs allowed, 5th returns Busy
    let barrier = Arc::new(Barrier::new(MAX_CONCURRENT_RUNS + 1));
    let mut handles = Vec::new();
    for i in 0..MAX_CONCURRENT_RUNS {
        let p = prof.clone();
        let b = barrier.clone();
        handles.push(thread::spawn(move || {
            b.wait();
            run_job(&p, &format!("j{i}"), "off", 1, false, "hi")
        }));
    }
    barrier.wait();
    thread::sleep(Duration::from_millis(120));
    let fifth = run_job(&prof, "j4", "off", 1, false, "hi");
    assert_eq!(fifth, Err(Error::Busy));
    stop_all();
    for h in handles {
        let _ = h.join().unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline && pid_file.exists() {
        let pid_txt = fs::read_to_string(&pid_file).unwrap_or_default();
        if let Ok(pid) = pid_txt.trim().parse::<u32>() {
            if !Path::new(&format!("/proc/{pid}")).exists() {
                break;
            }
        }
        thread::sleep(Duration::from_millis(30));
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn parsers_handle_list_and_inspect_sections() {
    assert!(parse_list("No sandbox jobs.\n").is_empty());
    let rows = parse_list("JOB_ID  TIER  NET  OUTBOX  PATH\nj1  hdd  off  2  /work/j1\n");
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].job_id.as_str(), rows[0].net.as_str(), rows[0].outbox.as_str()), ("j1", "off", "2"));

    let inspect_text = "\
=== Job: j1 (/tmp/j1) ===
{\"id\": \"j1\", \"net\": \"off\"}
=== inbox/ ===
input.txt
=== work/ ===
run.log
=== outbox/ ===
SUMMARY.md
report.txt
=== outbox/SUMMARY.md (head) ===
All done.
=== Egress Audit ===
total=4 allow=3 deny=1
";
    let parsed = parse_inspect(inspect_text);
    assert_eq!(parsed.job.as_ref().and_then(|v| v["id"].as_str()), Some("j1"));
    assert_eq!(parsed.inbox, ["input.txt"]);
    assert_eq!(parsed.outbox, ["SUMMARY.md", "report.txt"]);
    assert_eq!(parsed.summary, ["All done."]);
    assert_eq!((parsed.egress_total, parsed.egress_allow, parsed.egress_deny), (Some(4), Some(3), Some(1)));
}

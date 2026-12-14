use lico_sandbox_runner::{build_tui_cmd, clean, find_profile, inspect, list, load_profiles, new_job, parse_inspect, parse_list, pull, push, run_job, valid_id, valid_net, valid_rel_path, Error, CONFIG_FILE};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lico_sandbox_contract_{name}_{}", lico_util::random::random_hex(6)));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn public_contract_loads_config_and_executes_positional_subcommands() {
    let dir = scratch("e2e");
    let log = dir.join("calls.log");
    let runner = dir.join("fake-runner");
    fs::write(&runner, format!(
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >> {}\ncase \"$1\" in\n  list) printf 'JOB_ID TIER NET OUTBOX PATH\\nj1 hdd off 1 /tmp/j1\\n' ;;\n  inspect) printf '=== Job: j1 (/tmp/j1) ===\\n{{\"id\":\"j1\"}}\\n=== outbox/ ===\\na.txt\\n=== Egress Audit ===\\ntotal=2 allow=2 deny=0\\n' ;;\n  *) printf 'ok %s\\n' \"$1\" ;;\nesac\n",
        log.display()
    )).unwrap();
    fs::set_permissions(&runner, fs::Permissions::from_mode(0o700)).unwrap();
    let cfg = dir.join(CONFIG_FILE);
    fs::write(&cfg, format!(r#"{{"profiles":[{{"id":"main","label":"Sandbox","runner":"{}","default_net":"off","default_job":"j1"}}]}}"#, runner.display())).unwrap();
    fs::set_permissions(&cfg, fs::Permissions::from_mode(0o600)).unwrap();

    assert_eq!(load_profiles(&dir).unwrap().len(), 1);
    let prof = find_profile(&dir, "main").unwrap();
    assert_eq!(find_profile(&dir, "nope"), Err(Error::UnknownProfile));
    assert!(valid_id(&prof.id) && valid_net(&prof.default_net) && valid_rel_path("sub/a.txt"));

    let listed = list(&prof).unwrap();
    assert_eq!(parse_list(&listed.stdout)[0].job_id, "j1");
    assert_eq!(new_job(&prof, "j1", "off", false).unwrap().exit_code, 0);
    assert_eq!(push(&prof, "j1", Path::new("/tmp/src")).unwrap().exit_code, 0);
    assert_eq!(run_job(&prof, "j1", "off", 5, false, "hello").unwrap().exit_code, 0);
    let ins = inspect(&prof, "j1").unwrap();
    let parsed = parse_inspect(&ins.stdout);
    assert_eq!((parsed.egress_total, parsed.egress_allow, parsed.egress_deny), (Some(2), Some(2), Some(0)));
    assert_eq!(pull(&prof, "j1", Path::new("/tmp/out"), Some("a.txt"), true).unwrap().exit_code, 0);
    assert_eq!(clean(&prof, "j1", true).unwrap().exit_code, 0);
    assert!(build_tui_cmd(&prof.runner, "j1", "tui", Some("off")).unwrap().contains("'tui' 'j1' --net 'off'"));

    let calls = fs::read_to_string(&log).unwrap();
    assert!(calls.contains("push j1 /tmp/src"));
    assert!(calls.contains("pull j1 /tmp/out --file a.txt --force"));
    assert!(calls.contains("clean j1 --all"));
    let _ = fs::remove_dir_all(&dir);
}

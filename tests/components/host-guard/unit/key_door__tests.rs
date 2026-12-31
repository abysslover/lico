use super::*;
use std::io::{Read, Write};
use std::time::Duration;

/// A folder, and a stand-in for the credential command that says its words to the client and then waits for it to go.
fn place(tag: &str) -> (crate::handoff::Scratch, Credential) {
    let scratch = crate::handoff::Scratch::new(tag);
    let script = scratch.0.join("cred.sh");
    std::fs::write(&script, "echo \"$*\" >&0\ncat >/dev/null\n").unwrap();
    let credential = Credential { program: "/bin/sh".into(), args: vec![script.to_string_lossy().into_owned()], dir: "/d".into() };
    (scratch, credential)
}

fn said(client: &mut UnixStream) -> String {
    client.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let (mut line, mut byte) = (Vec::new(), [0u8; 1]);
    while client.read(&mut byte).is_ok_and(|n| n == 1) && byte[0] != b'\n' {
        line.push(byte[0]);
    }
    String::from_utf8(line).unwrap()
}

#[test]
fn each_client_gets_a_gate_with_the_names_of_now_and_a_change_ends_the_ones_before() {
    let (scratch, credential) = place("door");
    let path = scratch.0.join("keys.sock");
    let names = Arc::new(Mutex::new(vec!["one".to_string(), "two words".to_string()]));
    let asked = names.clone();
    let door = Door::open(&path, credential, move || asked.lock().unwrap().clone()).unwrap();
    assert_eq!(crate::handoff::mode_of(&path), 0o600);
    let mut first = UnixStream::connect(&path).unwrap();
    assert_eq!(said(&mut first), "--data-dir /d gate --service one --service two words");
    names.lock().unwrap().truncate(1);
    door.cut();
    assert_eq!(first.read(&mut [0u8; 1]).unwrap(), 0, "the client that began before is let go");
    let mut second = UnixStream::connect(&path).unwrap();
    assert_eq!(said(&mut second), "--data-dir /d gate --service one");
    second.write_all(b"x").unwrap();
    drop(second);
    let began = std::time::Instant::now();
    while !door.clients.lock().unwrap().is_empty() {
        assert!(began.elapsed() < Duration::from_secs(10), "a client that went is forgotten");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_door_that_is_closed_leaves_nothing_and_one_of_a_host_that_is_gone_is_replaced() {
    let (scratch, credential) = place("door_end");
    let path = scratch.0.join("keys.sock");
    drop(UnixListener::bind(&path).unwrap()); // the file stays
    let door = Door::open(&path, credential.clone(), Vec::new).unwrap();
    let mut client = UnixStream::connect(&path).unwrap();
    assert_eq!(said(&mut client), "--data-dir /d gate");
    drop(door);
    assert_eq!(client.read(&mut [0u8; 1]).unwrap(), 0);
    assert!(!path.exists() && UnixStream::connect(&path).is_err());
    std::fs::write(&path, "mine").unwrap();
    assert!(Door::open(&path, credential, Vec::new).is_err(), "a file that is no socket is not removed");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "mine");
}

#[test]
fn an_address_is_written_with_the_signs_a_bus_address_may_have() {
    let door = Door { path: "/tmp/회 a,b;c=d/keys.sock".into(), clients: Clients::default(), closed: Arc::default() };
    assert_eq!(door.address(), "unix:path=/tmp/%ed%9a%8c%20a%2cb%3bc%3dd/keys.sock");
    std::mem::forget(door); // there is no such file
}

#[test]
fn gate_command_forwards_owner_gh_and_proxy_env_while_command_stays_bare() {
    let cred = Credential { program: "/bin/true".into(), args: vec![], dir: "/d".into() };
    let plain_cmd = cred.command(&["status"]);
    let gate_cmd = cred.gate_command(&["gate"]);
    let env_map = |cmd: &Command| -> std::collections::HashMap<String, String> {
        cmd.get_envs()
            .filter_map(|(k, v)| Some((k.to_string_lossy().into_owned(), v?.to_string_lossy().into_owned())))
            .collect()
    };
    let plain_env = env_map(&plain_cmd);
    let gate_env = env_map(&gate_cmd);
    for key in [
        "HOME",
        "GH_CONFIG_DIR",
        "XDG_CONFIG_HOME",
        "XDG_STATE_HOME",
        "HTTPS_PROXY",
        "HTTP_PROXY",
        "NO_PROXY",
        "SSL_CERT_FILE",
        "SSL_CERT_DIR",
    ] {
        assert!(!plain_env.contains_key(key), "command() must not forward {key}");
        if let Some(expected) = std::env::var_os(key) {
            assert_eq!(gate_env.get(key).map(String::as_str), expected.to_str(), "gate_command() mismatch for {key}");
        }
    }
    // GATE_ENV itself explicitly enumerates the required keys.
    for key in [
        "HOME",
        "GH_CONFIG_DIR",
        "XDG_CONFIG_HOME",
        "XDG_STATE_HOME",
        "HTTPS_PROXY",
        "HTTP_PROXY",
        "NO_PROXY",
        "SSL_CERT_FILE",
        "SSL_CERT_DIR",
    ] {
        assert!(GATE_ENV.contains(&key), "missing {key} in GATE_ENV");
    }
}

//! The tests of the command. It ends the process it runs in, so each test starts the test program again for the one test that runs the command and
//! judges what that process wrote and how it ended. The environment of that process names a bus in the folder of the test and nothing else: a
//! stand-in service (`test_support.rs`) or a place where there is none. No test reaches a bus or a keyring of the machine; every secret is made up.

use super::*;
use crate::test_support::{folder, serve, service, Bytes, Seen, WELCOME};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const ARGUMENTS: &str = "LICO_CREDS_TEST_COMMAND";
const BEGAN: &str = "\n-- the command begins --\n";

/// The command itself. Alone it does nothing: `command` below starts it in a process of its own, with what follows the name of the program.
#[test]
fn the_command_in_a_process_of_its_own() {
    let Ok(arguments) = std::env::var(ARGUMENTS) else { return };
    print!("{BEGAN}");
    run(arguments.split('\u{1f}').map(str::to_string).collect());
    std::process::exit(0);
}

/// How a command ended: its code, what it wrote to standard output after it began, and what it wrote to standard error.
struct Done {
    code: i32,
    out: Vec<u8>,
    err: String,
}

fn holds(all: &[u8], part: &[u8]) -> bool {
    all.windows(part.len()).any(|window| window == part)
}

/// The command with `arguments` after the name of the program and `input` on its standard input. Its bus is the socket `bus`, in the folder of the test.
fn command(bus: &Path, arguments: &[&str], input: &[u8]) -> Done {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "credcmd::tests::the_command_in_a_process_of_its_own", "--nocapture", "--test-threads=1"])
        .env(ARGUMENTS, [&["lico-cred"][..], arguments].concat().join("\u{1f}"))
        .env("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={}", bus.display()))
        .env("XDG_RUNTIME_DIR", bus.parent().unwrap().join("no-runtime-folder"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let input = input.to_vec();
    let writing = std::thread::spawn(move || {
        let _ = stdin.write_all(&input); // a command that ends before it reads leaves a closed pipe
    });
    let done = child.wait_with_output().unwrap();
    writing.join().unwrap();
    let err = String::from_utf8_lossy(&done.stderr).to_string();
    let began = done.stdout.windows(BEGAN.len()).position(|window| window == BEGAN.as_bytes()).unwrap_or_else(|| panic!("the command did not begin: {err}"));
    Done { code: done.status.code().unwrap_or(-1), out: done.stdout[began + BEGAN.len()..].to_vec(), err }
}

/// A Secret Service at the socket `bus` of `dir`, for one command, whose one item holds `secret`. The closure gives what the service saw; it is called
/// once the command ended, and a command that never came is not waited for.
fn service_at(dir: &Path, secret: &'static [u8]) -> (PathBuf, impl FnOnce() -> Seen) {
    let path = dir.join("bus");
    let listener = UnixListener::bind(&path).unwrap();
    let serving = std::thread::spawn(move || serve(listener.accept().unwrap().0, WELCOME, |call| service(call, secret)));
    let door = path.clone();
    let seen = move || {
        let _ = UnixStream::connect(door); // if no command came, this is who the service lets in: someone who says nothing
        serving.join().unwrap()
    };
    (path, seen)
}

#[test]
fn a_plain_name_is_one_to_sixty_four_letters_digits_or_one_of_four_signs() {
    assert!(plain("a") && plain("claude-3.5_x:1") && plain(&"a".repeat(64)));
    assert!(!plain("") && !plain(&"a".repeat(65)) && !plain("a b") && !plain("a/b") && !plain("\u{e9}"));
}

#[test]
fn a_command_that_is_not_whole_is_refused_with_the_usage_and_asks_nothing_of_the_keyring() {
    let dir = folder("u");
    let cases: [(&[&str], &str); 6] = [
        (&["--data-dir", "d"], "--data-dir DIR and a command are required"),
        (&["--folder", "d", "list"], "--data-dir DIR and a command are required"),
        (&["--data-dir", "d", "list", "--ref", "r"], "an option does not belong to this command"),
        (&["--data-dir", "d", "add", "--secret", "made-up-value"], "unknown or incomplete option"),
        (&["--data-dir", "d", "forget"], "unknown command"),
        (&["--data-dir", "d", "remove"], "--ref is required"),
    ];
    for (arguments, why) in cases {
        let done = command(&dir.join("none"), arguments, b"");
        assert_eq!((done.code, done.out.len()), (2, 0), "{arguments:?}: {}", done.err);
        assert!(done.err.starts_with(&format!("lico-cred: {why}\nusage: lico-cred --data-dir DIR (status | list | add ")), "{arguments:?}: {}", done.err);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_gate_is_given_plain_names_up_to_its_most_and_the_socket_of_a_client() {
    let dir = folder("g");
    let refused = |command_name: &str, names: &[&str]| {
        let words: Vec<&str> = ["--data-dir", "d", command_name].into_iter().chain(names.iter().flat_map(|name| ["--service", *name])).collect();
        let done = command(&dir.join("none"), &words, b"");
        assert_eq!((done.code, done.out.len()), (2, 0), "{words:?}: {}", done.err);
        done.err.lines().next().unwrap().to_string()
    };
    let (option, client) = ("lico-cred: unknown or incomplete option", "lico-cred: standard input is not the socket of a client");
    let most = crate::gate::MAX_NAMES;
    assert_eq!(refused("gate", &vec!["a-service"; most]), client, "the names are taken, and a pipe is no client");
    assert_eq!(refused("gate", &vec!["a-service"; most + 1]), option);
    assert_eq!(refused("gate", &["a\nb"]), option);
    assert_eq!(refused("services", &["a-service"]), option, "a name is for the gate alone");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_key_of_a_service_comes_in_on_standard_input_and_is_made_or_refused_before_anything_is_read() {
    let dir = folder("p");
    let words = ["--data-dir", "d", "put", "--service", "a-service", "--user", "me"];
    let (bus, seen) = service_at(&dir, b"");
    let done = command(&bus, &words, b"made-up-value\n");
    assert_eq!(done.code, 0, "{}", done.err);
    let seen = seen();
    let last = seen.calls.last().unwrap();
    assert_eq!((last.member.as_str(), done.out.as_slice()), ("SetSecret", &b"{\"new\":false}\n"[..]));
    assert!(holds(&last.body, b"made-up-value") && !holds(&last.body, b"made-up-value\n"));
    for (words, why) in [
        (&words[..5], "--user is required"),
        (&["--data-dir", "d", "put", "--user", "me"][..], "--service is required"),
        (&["--data-dir", "d", "entries"][..], "--service is required"),
        (&["--data-dir", "d", "put", "--service", "a-service", "--user", "a\nb"][..], "unknown or incomplete option"),
        (&["--data-dir", "d", "entries", "--service", "a", "--service", "b"][..], "unknown or incomplete option"),
    ] {
        let done = command(&dir.join("none"), words, b"made-up-value");
        assert!(done.code == 2 && done.err.starts_with(&format!("lico-cred: {why}\n")), "{words:?}: {}", done.err);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_list_is_the_metadata_and_asks_nothing_of_the_keyring() {
    let dir = folder("l");
    let data = dir.join("credentials");
    let list = || command(&dir.join("none"), &["--data-dir", data.to_str().unwrap(), "list"], b"");
    let done = list();
    assert_eq!((done.code, done.out.as_slice()), (0, &b"[]\n"[..]), "{}", done.err);
    creds::add(&data, "r1", "claude", "a1", "api_key", "key ending 0001").unwrap();
    let listed: serde_json::Value = serde_json::from_slice(&list().out).unwrap();
    assert_eq!((listed.as_array().map(Vec::len), listed[0]["ref"].as_str(), listed[0]["masked_label"].as_str()), (Some(1), Some("r1"), Some("key ending 0001")));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn what_is_stored_is_named_plainly_and_its_label_is_short_before_the_keyring_is_asked() {
    let dir = folder("v");
    let add = |provider: &str, account: &str, kind: &str, label: &str| {
        command(&dir.join("none"), &["--data-dir", "d", "add", "--provider", provider, "--account", account, "--kind", kind, "--label", label], b"made-up-value\n")
    };
    let (long, longest) = ("x".repeat(41), "x".repeat(40));
    for (provider, account, kind, label) in [
        ("cl aude", "a1", "api_key", "key"),
        ("claude", "a/1", "api_key", "key"),
        ("claude", "a1", "", "key"),
        ("claude", "a1", "api_key", ""),
        ("claude", "a1", "api_key", long.as_str()),
        ("claude", "a1", "api_key", "key\tending"),
    ] {
        let done = add(provider, account, kind, label);
        assert_eq!(done.code, 2, "{provider} {account} {kind} {label}: {}", done.err);
        assert!(done.err.starts_with("lico-cred: provider, account and kind are 1 to 64 letters, digits or . _ : -; the masked label is 1 to 40 printable characters\n"), "{}", done.err);
    }
    let done = add("claude", "a1", "api_key", &longest);
    assert_eq!((done.code, done.err.as_str()), (3, format!("lico-cred: {}\n", keyring::Error::NoBus.action()).as_str()), "all of it right: the keyring is asked, and here is none");
    std::fs::remove_dir_all(&dir).unwrap();
}

fn add_to(bus: &Path, data: &Path, label: &str, secret: &[u8]) -> Done {
    command(bus, &["--data-dir", data.to_str().unwrap(), "add", "--provider", "claude", "--account", "a1", "--kind", "api_key", "--label", label], secret)
}

#[test]
fn a_secret_comes_in_on_standard_input_without_the_end_of_its_line_and_is_stored_with_its_metadata() {
    let dir = folder("s");
    let data = dir.join("credentials");
    let (bus, seen) = service_at(&dir, b"");
    let done = add_to(&bus, &data, "key ending 0001", b"made-up-value\n");
    assert_eq!(done.code, 0, "{}", done.err);
    let said: serde_json::Value = serde_json::from_slice(&done.out).unwrap();
    let reference = said["ref"].as_str().unwrap();
    assert!(reference.len() == 32 && reference.bytes().all(|b| b.is_ascii_hexdigit()), "{reference}");
    let seen = seen();
    let create = seen.calls.last().unwrap();
    assert_eq!(create.member, "CreateItem");
    assert!(holds(&create.body, &Bytes::new().u32(13).raw(b"made-up-value").u32(10).raw(b"text/plain").0), "the secret, without the end of its line");
    assert!(holds(&create.body, b"Lico claude key ending 0001") && holds(&create.body, reference.as_bytes()), "its label in the keyring, and its reference");
    let kept = creds::find(&data, reference).unwrap().unwrap();
    assert_eq!(
        (kept["provider"].as_str(), kept["account"].as_str(), kept["kind"].as_str(), kept["masked_label"].as_str()),
        (Some("claude"), Some("a1"), Some("api_key"), Some("key ending 0001"))
    );
    assert!(!holds(&std::fs::read(creds::file(&data)).unwrap(), b"made-up-value"), "the metadata never holds the secret");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_secret_that_is_too_long_or_not_there_or_shown_by_its_label_is_refused_and_nothing_is_stored() {
    let cases: [(&[u8], &str, &str); 4] = [
        (&[b'k'; 8193], "key", "the secret is longer than 8192 bytes"),
        (b"", "key", "no secret on standard input"),
        (b"\n", "key", "no secret on standard input"),
        (b"made-up-value\n", "ends made-up-value", "the masked label must not contain the secret"),
    ];
    for (secret, label, why) in cases {
        let dir = folder("r");
        let data = dir.join("credentials");
        let (bus, seen) = service_at(&dir, b"");
        let done = add_to(&bus, &data, label, secret);
        assert_eq!(done.code, 2, "{why}: {}", done.err);
        assert!(done.err.starts_with(&format!("lico-cred: {why}\n")), "{why}: {}", done.err);
        assert!(seen().calls.iter().all(|call| call.member != "CreateItem") && creds::list(&data).unwrap().is_empty(), "{why}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
    let dir = folder("r");
    let (bus, seen) = service_at(&dir, b"");
    let done = add_to(&bus, &dir.join("credentials"), "key", &[b'k'; 8192]);
    assert_eq!(done.code, 0, "8192 bytes are a secret: {}", done.err);
    assert!(holds(&seen().calls.last().unwrap().body, &Bytes::new().u32(8192).raw(&[b'k'; 8192]).u32(10).0));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_key_of_a_broker_goes_to_standard_output_and_a_broker_that_gives_none_or_too_much_gives_no_key() {
    let dir = folder("b");
    let asked = |n: usize, given: Option<Vec<u8>>| {
        let name = format!("lico-creds-test-broker-{}-{n}", std::process::id());
        let address = SocketAddr::from_abstract_name(name.as_bytes()).unwrap();
        let giving = given.map(|key| {
            let listener = UnixListener::bind_addr(&address).unwrap();
            std::thread::spawn(move || {
                if let Ok((mut stream, _)) = listener.accept() {
                    let _ = stream.write_all(&key);
                }
            })
        });
        let done = command(&dir.join("none"), &["--data-dir", "d", "broker", "--name", &name], b"");
        if let Some(giving) = giving {
            let _ = UnixStream::connect_addr(&address); // if no command came, the broker gives its key to someone who is gone
            giving.join().unwrap();
        }
        done
    };
    let done = asked(1, Some(b"made-up-key".to_vec()));
    assert_eq!((done.code, done.out.as_slice()), (0, &b"made-up-key"[..]), "{}", done.err);
    let done = asked(2, Some(vec![b'k'; 8192]));
    assert_eq!((done.code, done.out.len()), (0, 8192), "{}", done.err);
    for (n, given) in [(3, Vec::new()), (4, vec![b'k'; 8193])] {
        let done = asked(n, Some(given));
        assert_eq!((done.code, done.out.len(), done.err.as_str()), (3, 0, "lico-cred: the broker gave no key\n"));
    }
    let done = asked(5, None);
    assert_eq!((done.code, done.out.len(), done.err.as_str()), (3, 0, "lico-cred: no broker answers: the session of this provider is over\n"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_secret_leaves_only_for_a_reference_the_metadata_knows() {
    let dir = folder("h");
    let data = dir.join("credentials");
    creds::add(&data, "r1", "claude", "a1", "api_key", "key ending 0001").unwrap();
    let (bus, seen) = service_at(&dir, b"made-up-value");
    let helper = |reference: &str| command(&bus, &["--data-dir", data.to_str().unwrap(), "helper", "--ref", reference], b"");
    let done = helper("r2");
    assert_eq!((done.code, done.out.len(), done.err.as_str()), (4, 0, "lico-cred: no such credential\n"));
    let done = helper("r1");
    assert_eq!((done.code, done.out.as_slice()), (0, &b"made-up-value\n"[..]), "{}", done.err);
    let seen = seen();
    let search = seen.calls.iter().find(|call| call.member == "SearchItems").unwrap();
    assert!(holds(&search.body, &Bytes::new().text("ref").text("r1").0), "the keyring is asked for that reference");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_removal_takes_the_secret_out_of_the_keyring_and_its_line_out_of_the_metadata() {
    let dir = folder("d");
    let data = dir.join("credentials");
    creds::add(&data, "r1", "claude", "a1", "api_key", "key ending 0001").unwrap();
    creds::add(&data, "r2", "codex", "a2", "api_key", "key ending 0002").unwrap();
    let (bus, seen) = service_at(&dir, b"");
    let done = command(&bus, &["--data-dir", data.to_str().unwrap(), "remove", "--ref", "r1"], b"");
    assert_eq!((done.code, done.out.len()), (0, 0), "{}", done.err);
    assert_eq!(seen().calls.last().unwrap().member, "Delete");
    let left = creds::list(&data).unwrap();
    assert_eq!((left.len(), left[0]["ref"].as_str()), (1, Some("r2")));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_state_of_the_keyring_is_one_line_and_the_end_of_the_command_says_whether_it_is_ready() {
    let dir = folder("t");
    let done = command(&dir.join("none"), &["--data-dir", "d", "status"], b"");
    let said: serde_json::Value = serde_json::from_slice(&done.out).unwrap();
    assert_eq!((done.code, said["keyring"].as_str(), said["action"].as_str()), (3, Some("unavailable"), Some(keyring::Error::NoBus.action().as_str())));
    let (bus, seen) = service_at(&dir, b"");
    let done = command(&bus, &["--data-dir", "d", "status"], b"");
    assert_eq!((done.code, done.out.as_slice()), (0, &b"{\"keyring\":\"ready\"}\n"[..]), "{}", done.err);
    assert_eq!(seen().calls.last().unwrap().member, "Get", "the last thing asked: whether the default keyring is locked");
    std::fs::remove_dir_all(&dir).unwrap();
}

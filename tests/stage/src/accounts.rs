//! Accounts of a host, the command that keeps their keys (`lico-cred`), and the stand-ins of the sign-ins.

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use crate::{build, programs, Conn, Folder, Keyring, Start};

/// Runs `lico-cred` with the keyring; `given` is what is typed into it.
#[track_caller]
pub fn cred(keyring: &Keyring, data: &Path, args: &[&str], given: Option<&str>) -> Output {
    cred_in(&keyring.env(), data, args, given)
}

/// The same in an environment that is not the one of a keyring.
#[track_caller]
pub fn cred_in(env: &[(String, OsString)], data: &Path, args: &[&str], given: Option<&str>) -> Output {
    let mut command = Command::new(build().join("lico-cred"));
    command.arg("--data-dir").arg(data).args(args).env_clear().envs(env.iter().cloned()).envs(std::env::var_os("LICO_FAULT").map(|name| ("LICO_FAULT", name)));
    command.stdin(if given.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    if let (Some(mut stdin), Some(text)) = (child.stdin.take(), given) {
        let _ = stdin.write_all(text.as_bytes()); // one that refuses early does not read it
    }
    crate::proc::finished(child, crate::COMMAND)
}

/// A new account of a provider: its id.
#[track_caller]
pub fn account(conn: &mut Conn, provider: &str, label: &str) -> String {
    let made = conn.ok(json!({"op": "account.create", "provider": provider, "label": label}));
    let id = made["account"].as_str().unwrap().to_string();
    assert!(id.len() == 13 && id.starts_with('a') && id[1..].bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')), "{id}");
    id
}

/// Keeps `secret` as the key of an account of Claude in the keyring and gives it to the account: its reference.
#[track_caller]
pub fn give_key(conn: &mut Conn, keyring: &Keyring, folder: &Folder, account: &str, secret: &str) -> String {
    let label = format!("key ending {}", &secret[secret.len() - 4..]);
    let args = ["add", "--provider", "claude", "--account", account, "--kind", "api_key", "--label", &label];
    let done = cred(keyring, &folder.join("credentials"), &args, Some(&format!("{secret}\n")));
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let reference = serde_json::from_slice::<Value>(&done.stdout).unwrap()["ref"].as_str().unwrap().to_string();
    conn.ok(json!({"op": "account.credential", "account": account, "credential_ref": reference}));
    reference
}

/// A host that reaches this keyring; its home stays the one of the test.
pub fn reaching(keyring: &Keyring, start: Start) -> Start {
    let names = ["DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR"];
    keyring.env().into_iter().filter(|(name, _)| names.contains(&name.as_str())).fold(start, |start, (name, value)| start.env(&name, value))
}

/// Every account the host lists, by its id.
#[track_caller]
pub fn accounts(conn: &mut Conn) -> BTreeMap<String, Value> {
    let said = conn.ok(json!({"op": "account.list"}));
    said["accounts"].as_array().unwrap().iter().map(|a| (a["account"].as_str().unwrap().to_string(), a.clone())).collect()
}

/// The arguments that make a sign-in run a stand-in: `login`, `login-agy` or `login-claude`, and for the first two `code` or `hang`.
pub fn login_args(words: &[&str]) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["--login-bin".into(), programs::stand_in().into()];
    words.iter().for_each(|word| args.extend(["--login-arg".into(), word.into()]));
    args
}

/// The folder of an account of a host that keeps its state in `folder`.
pub fn home_of(folder: &Folder, account: &str) -> PathBuf {
    folder.join("accounts").join(account)
}

/// Every file under `at` with what it holds; one that goes away meanwhile is left out.
pub fn files_under(at: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(at).into_iter().flatten().flatten() {
        let path = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => out.extend(files_under(&path)),
            Ok(kind) if kind.is_file() => out.extend(std::fs::read(&path).ok().map(|data| (path, data))),
            _ => {}
        }
    }
    out
}

/// The files under these folders that hold `secret`.
pub fn that_hold(secret: &str, folders: &[&Path]) -> Vec<PathBuf> {
    let holds = |data: &[u8]| data.windows(secret.len()).any(|part| part == secret.as_bytes());
    folders.iter().flat_map(|at| files_under(at)).filter(|(_, data)| holds(data)).map(|(path, _)| path).collect()
}

/// Signs an account in, by the stand-in `login code` or `login-agy code`.
#[track_caller]
pub fn sign_in(conn: &mut Conn, who: &str) {
    conn.ok(json!({"op": "account.login.start", "account": who}));
    give_code(conn, who);
}

/// Gives the sign-in that waits for a code the right one, and returns when it has ended well.
#[track_caller]
pub fn give_code(conn: &mut Conn, who: &str) {
    let status = |conn: &mut Conn| conn.ok(json!({"op": "account.login.status", "account": who}));
    crate::wait_until(|| status(conn)["needs_code"] == true);
    conn.ok(json!({"op": "account.login.input", "account": who, "code": "CANARYCODE9"}));
    crate::wait_until(|| status(conn)["state"] == "succeeded");
}

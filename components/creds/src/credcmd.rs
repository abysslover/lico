//! `lico-cred`: the credential command line. Secrets come in on standard input and leave only
//! through `helper`, to the caller that asked for one reference; they are never an argument.
//!
//!   lico-cred --data-dir DIR status
//!   lico-cred --data-dir DIR add --provider P --account A --kind K --label MASKED   (secret on stdin)
//!   lico-cred --data-dir DIR list
//!   lico-cred --data-dir DIR remove --ref R
//!   lico-cred --data-dir DIR helper --ref R                                           (secret on stdout)
//!   lico-cred --data-dir DIR services                                                 (the names of the entries of the keyring, no secret)
//!   lico-cred --data-dir DIR entries --service NAME                                    (whose entries the service has and when each was changed, no secret)
//!   lico-cred --data-dir DIR put --service NAME --user USER                           (secret on stdin: the entry is renewed, or made)
//!   lico-cred --data-dir DIR gate --service NAME...                                   (standard input is the socket of one client: see `gate`)
//!
//! Exit codes: 0 done, 2 usage, 3 the keyring is missing or locked (nothing was stored anywhere
//! else), 4 no such credential, 5 the Secret Service failed.

use crate::{creds, keyring};

use serde_json::json;
use std::io::{IsTerminal, Read, Write};
use std::path::PathBuf;

fn usage(why: &str) -> ! {
    eprintln!("lico-cred: {why}\nusage: lico-cred --data-dir DIR (status | list | add --provider P --account A --kind K --label MASKED | remove --ref R | helper --ref R | services | entries --service NAME | put --service NAME --user USER)");
    std::process::exit(2);
}

fn plain(text: &str) -> bool {
    !text.is_empty() && text.len() <= 64 && text.bytes().all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
}

fn fail(error: &keyring::Error) -> ! {
    eprintln!("lico-cred: {}", error.action());
    std::process::exit(error.exit_code());
}

/// The secret on standard input, without the end of its line: 1 to 8192 bytes, or the command ends.
fn secret_from_input() -> Vec<u8> {
    if std::io::stdin().is_terminal() {
        usage("the secret is read from standard input: pipe it in");
    }
    let mut secret = Vec::new();
    let _ = std::io::stdin().lock().take(8193).read_to_end(&mut secret);
    if secret.len() > 8192 {
        keyring::wipe_secret(&mut secret);
        usage("the secret is longer than 8192 bytes");
    }
    if secret.last() == Some(&b'\n') {
        secret.pop();
        #[cfg(windows)]
        if let Some(b'\r') = secret.last() {
            secret.pop();
        }
    }
    if secret.is_empty() {
        usage("no secret on standard input");
    }
    secret
}

extern "C" {
    fn prctl(option: i32, arg2: u64, arg3: u64, arg4: u64, arg5: u64) -> i32;
}

pub fn run(args: Vec<String>) {
    unsafe { prctl(4, 0, 0, 0, 0) }; // PR_SET_DUMPABLE 0: no core dump or ptrace read of a secret in memory
    let args: Vec<String> = args.into_iter().skip(1).collect();
    if args.len() < 3 || args[0] != "--data-dir" {
        usage("--data-dir DIR and a command are required");
    }
    let dir = PathBuf::from(&args[1]);
    let command = args[2].as_str();
    let mut options = std::collections::HashMap::new();
    let mut services = Vec::new();
    let most = match command {
        "gate" => crate::gate::MAX_NAMES,
        "entries" | "put" => 1,
        _ => 0,
    };
    let mut rest = args[3..].iter();
    while let Some(flag) = rest.next() {
        match (flag.as_str(), rest.next()) {
            ("--service", Some(name)) if crate::gate::valid_name(name) && services.len() < most => services.push(name.clone()),
            ("--user", Some(name)) if crate::gate::valid_name(name) => {
                options.insert(flag.clone(), name.clone());
            }
            ("--provider" | "--account" | "--kind" | "--label" | "--ref" | "--name", Some(value)) => {
                options.insert(flag.clone(), value.clone());
            }
            _ => usage("unknown or incomplete option"), // for example --secret: a secret is never an argument
        }
    }
    let option = |name: &str| options.get(name).map(String::as_str).unwrap_or_else(|| usage(&format!("{name} is required")));
    let allowed: &[&str] = match command {
        "status" | "list" | "services" | "gate" | "entries" => &[],
        "put" => &["--user"],
        "add" => &["--provider", "--account", "--kind", "--label"],
        "remove" | "helper" => &["--ref"],
        "broker" => &["--name"],
        _ => usage("unknown command"),
    };
    if options.keys().any(|k| !allowed.contains(&k.as_str())) {
        usage("an option does not belong to this command");
    }
    let service = || services.first().map(String::as_str).unwrap_or_else(|| usage("--service is required"));
    match command {
        "entries" => {
            let service = service();
            match keyring::Store::open().and_then(|mut store| store.entries(service)) {
                Ok(found) => println!("{}", json!(found.iter().map(|entry| json!({"user": entry.user, "changed": entry.changed})).collect::<Vec<_>>())),
                Err(error) => fail(&error),
            }
        }
        "put" => {
            let (service, user) = (service(), option("--user"));
            let mut store = keyring::Store::open().unwrap_or_else(|e| fail(&e)); // fail closed before anything is read
            let mut secret = secret_from_input();
            let kept = store.put(service, user, &secret);
            keyring::wipe_secret(&mut secret);
            match kept {
                Ok(new) => println!("{}", json!({"new": new})),
                Err(error) => fail(&error),
            }
        }
        "status" => match keyring::Store::open() {
            Ok(_) => println!("{}", json!({"keyring": "ready"})),
            Err(error) => {
                let state = match error {
                    keyring::Error::NoBus | keyring::Error::NoService => "unavailable",
                    keyring::Error::NoDefault => "no_default_keyring",
                    keyring::Error::Locked => "locked",
                    _ => "failed",
                };
                println!("{}", json!({"keyring": state, "action": error.action()}));
                std::process::exit(error.exit_code());
            }
        },
        "services" => match keyring::Store::open().and_then(|mut store| store.services()) {
            Ok(found) => println!("{}", json!(found.iter().map(|(name, entries)| json!({"name": name, "entries": entries})).collect::<Vec<_>>())),
            Err(error) => fail(&error),
        },
        "gate" => {
            #[cfg(windows)]
            {
                eprintln!("lico-cred: D-Bus keyring gate is unavailable on Windows");
                std::process::exit(3);
            }
            #[cfg(not(windows))]
            {
                use lico_os::fd::FromRawFd;
                let client = unsafe { lico_os::unix::net::UnixStream::from_raw_fd(0) };
                if client.peer_addr().is_err() {
                    usage("standard input is not the socket of a client");
                }
                if let Ok(bus) = crate::dbus::Conn::session() {
                    let mut refresher = crate::gh_refresh::HostGhRefresher::new(&dir);
                    let _ = crate::gate::serve_with_refresh(client, bus, &services, Some(&mut refresher)); // it ends when the client goes
                }
            }
        }
        "list" => match creds::list(&dir) {
            Ok(entries) => println!("{}", serde_json::to_string(&entries).unwrap()),
            Err(e) => {
                eprintln!("lico-cred: cannot read the metadata: {e}");
                std::process::exit(5);
            }
        },
        "add" => {
            let (provider, account, kind, label) = (option("--provider"), option("--account"), option("--kind"), option("--label"));
            if !plain(provider) || !plain(account) || !plain(kind) || label.is_empty() || label.chars().count() > 40 || label.chars().any(char::is_control) {
                usage("provider, account and kind are 1 to 64 letters, digits or . _ : -; the masked label is 1 to 40 printable characters");
            }
            let mut store = keyring::Store::open().unwrap_or_else(|e| fail(&e)); // fail closed before anything is read
            let mut secret = secret_from_input();
            if String::from_utf8_lossy(label.as_bytes()).contains(&*String::from_utf8_lossy(&secret)) {
                keyring::wipe_secret(&mut secret);
                usage("the masked label must not contain the secret");
            }
            let reference = creds::random_ref().unwrap_or_else(|_| {
                eprintln!("lico-cred: no random source");
                std::process::exit(5)
            });
            let attrs = [("application", "lico"), ("provider", provider), ("account", account), ("kind", kind), ("ref", reference.as_str())];
            let stored = store.set(&attrs, &format!("Lico {provider} {label}"), &secret);
            keyring::wipe_secret(&mut secret);
            if let Err(error) = stored {
                fail(&error);
            }
            if let Err(e) = creds::add(&dir, &reference, provider, account, kind, label) {
                let _ = store.delete(&[("application", "lico"), ("ref", reference.as_str())]); // no secret without its metadata
                eprintln!("lico-cred: cannot write the metadata: {e}");
                std::process::exit(5);
            }
            println!("{}", json!({"ref": reference}));
        }
        "remove" => {
            let reference = option("--ref");
            let mut store = keyring::Store::open().unwrap_or_else(|e| fail(&e));
            match store.delete(&[("application", "lico"), ("ref", reference)]) {
                Ok(()) | Err(keyring::Error::NotFound) => {}
                Err(error) => fail(&error),
            }
            if let Err(e) = creds::remove(&dir, reference) {
                eprintln!("lico-cred: cannot write the metadata: {e}");
                std::process::exit(5);
            }
        }
        "broker" => {
            // ask the host's broker for the key of the session this provider belongs to (the provider has no keyring bus)
            use lico_os::linux::net::SocketAddrExt;
            use lico_os::unix::net::{SocketAddr, UnixStream};
            if std::io::stdout().is_terminal() {
                usage("the secret goes to standard output for a program that asked for it, not to a terminal");
            }
            let name = option("--name");
            let Ok(addr) = SocketAddr::from_abstract_name(name.as_bytes()) else { usage("not a broker name") };
            let Ok(stream) = UnixStream::connect_addr(&addr) else {
                eprintln!("lico-cred: no broker answers: the session of this provider is over");
                std::process::exit(3);
            };
            let mut secret = Vec::new();
            let _ = stream.take(8193).read_to_end(&mut secret);
            if secret.is_empty() || secret.len() > 8192 {
                keyring::wipe_secret(&mut secret);
                eprintln!("lico-cred: the broker gave no key");
                std::process::exit(3);
            }
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(&secret);
            let _ = out.flush();
            keyring::wipe_secret(&mut secret);
        }
        "helper" => {
            let reference = option("--ref");
            if std::io::stdout().is_terminal() {
                usage("the secret goes to standard output for a program that asked for it, not to a terminal");
            }
            if !matches!(creds::find(&dir, reference), Ok(Some(_))) {
                eprintln!("lico-cred: no such credential");
                std::process::exit(4);
            }
            let mut store = keyring::Store::open().unwrap_or_else(|e| fail(&e));
            match store.get(&[("application", "lico"), ("ref", reference)]) {
                Ok(mut secret) => {
                    let mut out = std::io::stdout().lock();
                    let _ = out.write_all(&secret);
                    let _ = out.write_all(b"\n");
                    let _ = out.flush();
                    keyring::wipe_secret(&mut secret);
                }
                Err(error) => fail(&error),
            }
        }
        _ => unreachable!(),
    }
}

#[cfg(test)]
#[path = "../../../tests/components/creds/unit/credcmd_tests.rs"]
mod tests;

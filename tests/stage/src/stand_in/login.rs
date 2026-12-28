//! The sign-in of the programs, never the real one. Each notes what it was started with in its home (`seen.json`: the NAMES of its environment) and the code it was given.
//!
//! `login code|hang`: a provider's command as the first tests of Lico took it. `login-agy code|hang`: `agy acp --login`, whose prompt has no newline after it and whose state is a folder of its
//! home. `login-claude`: the bytes of the real `claude auth login` (measured on 2026-10-25): a link of OSC 8 whose text repeats the address, and a prompt without a newline. All addresses are made up.

use serde_json::json;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

const CODE: &str = "CANARYCODE9";

fn home() -> PathBuf {
    std::env::var_os("HOME").expect("HOME").into()
}

/// The folder of the account.
fn config() -> PathBuf {
    std::env::var_os("CODEX_HOME").or_else(|| std::env::var_os("CLAUDE_CONFIG_DIR")).expect("the folder of the account").into()
}

fn say(text: &str) {
    let mut out = std::io::stdout();
    out.write_all(text.as_bytes()).and_then(|()| out.flush()).unwrap();
}

fn seen(words: &[String]) {
    let mut names: Vec<_> = std::env::vars_os().map(|(name, _)| name.to_string_lossy().into_owned()).collect();
    names.sort();
    let said = json!({"env": names, "cwd": std::env::current_dir().unwrap(), "words": words, "pid": std::process::id(), "browser": std::env::var("BROWSER").ok()});
    std::fs::write(home().join("seen.json"), said.to_string()).unwrap();
    std::fs::write(home().join("pid"), std::process::id().to_string()).unwrap();
}

/// The command that says whether the account is signed in: it is when its folder holds the file a sign-in writes. It leaves no trace and reads nothing.
fn status() -> ! {
    let signed = config().join("auth.json").exists();
    if std::env::var_os("CODEX_HOME").is_some() {
        std::process::exit(i32::from(!signed));
    }
    let said = json!({"loggedIn": signed, "authMethod": if signed { "claude.ai" } else { "none" }, "apiProvider": "firstParty", "loginExpiresAt": null});
    say(&format!("{said}\n"));
    std::process::exit(0);
}

/// The line it is given, as it came.
fn given() -> Vec<u8> {
    let mut line = Vec::new();
    std::io::stdin().lock().read_until(b'\n', &mut line).unwrap();
    line
}

fn ends(code: &[u8]) -> ! {
    std::process::exit(if code.trim_ascii() == CODE.as_bytes() { 0 } else { 3 });
}

fn hang() -> ! {
    std::thread::sleep(Duration::from_secs(120));
    std::process::exit(1);
}

fn write(at: &Path, text: &[u8]) {
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, text).unwrap();
}

pub fn provider(args: &[String]) {
    let (mode, words) = args.split_first().expect("code or hang");
    if words.iter().any(|word| word == "status") {
        status();
    }
    seen(words);
    say("\x1b[1mOpen https://login.example.invalid/authorize?state=CANARYURLSTATE7 to sign in.\x1b[0m\n");
    if mode == "hang" {
        hang();
    }
    say("Paste code here if prompted >\n");
    let code = given();
    write(&home().join("received_code"), code.trim_ascii());
    write(&config().join("auth.json"), b"{}");
    ends(&code);
}

pub fn agy(args: &[String]) {
    let (mode, words) = args.split_first().expect("code or hang");
    seen(words);
    say("Open this link in a browser to log in with Google:\nhttps://accounts.example.invalid/o/oauth2/auth?state=CANARYURLSTATE7\n");
    if mode == "hang" {
        hang();
    }
    say("Then paste the authorization code, or the full URL of the page you land on, and press Enter: ");
    let code = given();
    write(&home().join("received_code"), code.trim_ascii());
    write(&home().join(".gemini/antigravity-cli/signed_in"), b"{}");
    ends(&code);
}

pub fn claude(args: &[String]) {
    const URL: &str = "https://claude.example.invalid/oauth/authorize?code=true&client_id=FAKECLIENT&state=FAKESTATE1&code_challenge=FAKECHALLENGE2";
    if args.iter().any(|word| word == "status") {
        status();
    }
    seen(args);
    say(&format!("Opening browser to sign in…\nIf the browser didn't open, visit: \x1b]8;;{URL}\x07{URL}\x1b]8;;\x07\nPaste code here if prompted > "));
    let raw = given();
    write(&home().join("received_raw"), &raw);
    write(&config().join("auth.json"), b"{}");
    std::process::exit(if raw == format!("{CODE}\n").as_bytes() { 0 } else { 3 });
}

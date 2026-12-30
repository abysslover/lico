//! What a session in the home of an account has of the person: the sign-in of `gh` when they allowed it, their name for `git`, and their skills to be read. Nothing else, and nothing of it can be changed.

use lico_stage::accounts::{account, home_of, reaching};
use lico_stage::agy::{agy_host_with, idle, knows};
use lico_stage::{new_session, proc, Folder, Host, Keyring, Keys, Start};
use serde_json::json;
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const TOKEN: &str = "made-up-gh-token-for-a-test";
const HOSTS: &str = "github.com:\n    git_protocol: https\n    oauth_token: made-up-plaintext-never-copied\n    users:\n        someone:\n    user: someone\nother.invalid:\n    git_protocol: ssh\n    user: corp\n";
const GIT: &str = "[user]\n\tname = Owner Person\n\temail = owner@example.invalid\n\tsigningkey = NEVERCOPIED\n[credential]\n\thelper = store --file=/secret\n";

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|cause| panic!("{}: {cause}", path.display()))
}

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// The environment of the program of a session.
fn environ_of(host: &Host, session: &str) -> BTreeMap<String, String> {
    let theirs = |env: &BTreeMap<String, String>| env.get("LICO_SESSION").is_some_and(|name| name == session);
    lico_stage::wait_for(|| proc::tree(host.pid).into_iter().map(proc::environ).find(theirs))
}

/// Runs a program with these names only; `given` is what it reads.
fn run(env: &[(&str, &str)], program: &str, args: &[&str], given: &str) -> Output {
    let mut command = Command::new(program);
    command.args(args).env_clear().env("PATH", std::env::var_os("PATH").unwrap()).envs(env.iter().copied());
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let _ = std::io::Write::write_all(&mut child.stdin.take().unwrap(), given.as_bytes()); // one that ends early does not read it
    proc::finished(child, std::time::Duration::from_secs(15))
}

fn said(done: &Output) -> String {
    String::from_utf8_lossy(&done.stdout).trim().to_string()
}

#[test]
fn the_sign_in_of_gh_is_there_only_for_an_account_that_was_allowed_it_and_goes_at_once_when_it_is_taken_back() {
    let (folder, keyring) = (Folder::new(), Keyring::new(Keys::Open));
    let own = folder.join("home");
    put(&own.join(".config/gh/hosts.yml"), HOSTS);
    put(&own.join(".gitconfig"), GIT);
    for user in ["", "someone"] {
        keyring.keep("gh:github.com", user, TOKEN);
    }
    keyring.keep("bank", "me", "made-up-bank-secret");
    knows(&folder, &[]);
    let host = agy_host_with(&folder, &[], reaching(&keyring, Start::default()).env("XDG_CONFIG_HOME", own.join(".config")));
    let mut conn = host.conn();
    let work = folder.folder("work");
    let (allowed, plain) = (account(&mut conn, "agy", "Allowed"), account(&mut conn, "agy", "Plain"));
    conn.ok(json!({"op": "account.keys.set", "account": allowed, "name": "gh:github.com", "on": true}));

    let (sid, _) = new_session(&mut conn, "agy", json!({"cwd": work, "account": plain}));
    let env = environ_of(&host, &sid);
    assert!(!env.contains_key("DBUS_SESSION_BUS_ADDRESS") && !env.contains_key("GH_CONFIG_DIR"), "{env:?}");
    let git = read(&home_of(&folder, &plain).join("home/.gitconfig"));
    assert!(git.contains("Owner Person") && git.contains("owner@example.invalid"), "the name for a commit: {git}");
    assert!(!git.contains("NEVERCOPIED") && !git.contains("credential") && !git.contains("store"), "and nothing that signs or signs in: {git}");

    let (sid, _) = new_session(&mut conn, "agy", json!({"cwd": work, "account": allowed}));
    let env = environ_of(&host, &sid);
    let (home, bus, gh) = (env["HOME"].as_str(), env["DBUS_SESSION_BUS_ADDRESS"].as_str(), env["GH_CONFIG_DIR"].as_str());
    assert_eq!(env.get("AGY_CLI_FORCE_FILE_TOKEN_STORAGE").map(String::as_str), Some("1"), "account session with key_door still keeps agy tokens in isolated file storage");
    assert!(bus.starts_with("unix:path=") && bus.ends_with("/keys.sock") && bus.contains(&allowed), "a door of the account's own, not the bus of the person: {bus}");
    assert_eq!(Path::new(gh), home_of(&folder, &allowed).join("gh"));
    let hosts = Path::new(gh).join("hosts.yml");
    let written = read(&hosts);
    assert_eq!(mode(&hosts), 0o400);
    assert!(written.contains("github.com") && !written.contains("never-copied") && !written.contains("oauth_token") && !written.contains("other.invalid"), "{written}");

    let repo = folder.folder("repo");
    let git = |args: &[&str]| {
        let args = [&["-C", repo.to_str().unwrap()], args].concat();
        said(&run(&[("HOME", home), ("GIT_CONFIG_NOSYSTEM", "1")], "git", &args, ""))
    };
    git(&["init"]);
    assert_eq!([git(&["config", "user.name"]), git(&["config", "user.email"])], ["Owner Person", "owner@example.invalid"]);
    git(&["config", "user.name", "Local Name"]);
    assert_eq!(git(&["config", "user.name"]), "Local Name", "what a repository says goes before");

    // the real `gh`, as the session would run it; no way leads out of this computer
    let nowhere = "http://127.0.0.1:9";
    let env = [("HOME", home), ("DBUS_SESSION_BUS_ADDRESS", bus), ("GH_CONFIG_DIR", gh), ("GH_NO_UPDATE_NOTIFIER", "1"), ("HTTPS_PROXY", nowhere), ("HTTP_PROXY", nowhere)];
    let other = run(&env, "secret-tool", &["lookup", "service", "bank", "username", "me"], "");
    assert!(!other.status.success() && other.stdout.is_empty(), "no other entry of the keyring is seen: {other:?}");
    let with_gh = proc::has("gh");
    if with_gh {
        let token = run(&env, "gh", &["auth", "token"], "");
        assert!(token.status.success() && said(&token) == TOKEN, "{token:?}");
        let given = run(&env, "gh", &["auth", "git-credential", "get"], "protocol=https\nhost=github.com\n\n");
        assert!(given.status.success() && said(&given).contains(&format!("password={TOKEN}")), "{given:?}");
        let out = run(&env, "gh", &["auth", "logout", "-h", "github.com", "-u", "someone"], "");
        assert!(!out.status.success(), "a session cannot sign the person out: {out:?}");
    }
    assert_eq!((read(&own.join(".config/gh/hosts.yml")).as_str(), read(&hosts)), (HOSTS, written));
    assert_eq!(keyring.kept("gh:github.com", "someone").as_deref(), Some(TOKEN));

    conn.ok(json!({"op": "account.keys.set", "account": allowed, "name": "gh:github.com", "on": false}));
    assert!(!hosts.exists());
    let after = run(&env, "secret-tool", &["lookup", "service", "gh:github.com", "username", "someone"], "");
    assert!(!after.status.success() && after.stdout.is_empty(), "the session that runs has it no more: {after:?}");
    if with_gh {
        let after = run(&env, "gh", &["auth", "token"], "");
        assert!(!after.status.success() && !said(&after).contains(TOKEN), "{after:?}");
    }
}

fn skill(at: &Path, name: &str, words: &str) {
    put(&at.join("SKILL.md"), &format!("---\nname: {name}\ndescription: of a test\n---\n{words}\n"));
}

#[test]
fn the_skills_of_the_person_can_be_read_in_the_home_of_an_account_and_are_as_new_as_its_last_session() {
    let folder = Folder::new();
    let own = folder.join("home");
    let (demo, other) = (own.join(".agents/skills/demo-skill"), own.join(".gemini/config/skills/other-skill"));
    skill(&demo, "demo-skill", "first");
    put(&demo.join(".env"), "SECRET=never-copied\n");
    let script = demo.join("scripts/hello.sh");
    put(&script, "#!/bin/sh\nprintf 'HOME=%s' \"$HOME\"\n");
    std::fs::set_permissions(&script, PermissionsExt::from_mode(0o700)).unwrap();
    skill(&other, "other-skill", "other");
    knows(&folder, &[]);
    let host = agy_host_with(&folder, &[], Start::default());
    let mut conn = host.conn();
    let who = account(&mut conn, "agy", "Skills");
    let home = home_of(&folder, &who).join("home");
    let (mirrored, mirrored_other) = (home.join(".agents/skills/demo-skill"), home.join(".gemini/config/skills/other-skill"));
    assert!(read(&mirrored.join("SKILL.md")).ends_with("first\n") && mirrored.join(".lico-managed").is_file() && mirrored_other.join("SKILL.md").is_file());
    assert!(!mirrored.join(".env").exists(), "what may be a secret is not copied");
    let hello = mirrored.join("scripts/hello.sh");
    assert_eq!([mode(&mirrored), mode(&mirrored.join("SKILL.md")), mode(&hello)], [0o500, 0o400, 0o500]);
    assert_eq!(std::fs::write(mirrored.join("SKILL.md"), "changed").unwrap_err().kind(), std::io::ErrorKind::PermissionDenied);
    let ran = run(&[("HOME", home.to_str().unwrap())], hello.to_str().unwrap(), &[], "");
    assert!(ran.status.success() && said(&ran) == format!("HOME={}", home.display()), "{ran:?}");

    let local = home.join(".agents/skills/local");
    put(&local.join("SKILL.md"), "of the account\n");
    skill(&demo, "demo-skill", "second");
    std::fs::remove_dir_all(&other).unwrap();
    skill(&own.join(".agents/skills/added"), "added", "new");
    let (sid, _) = new_session(&mut conn, "agy", json!({"cwd": folder.folder("work"), "account": who}));
    idle(&mut conn, &sid);
    assert!(read(&mirrored.join("SKILL.md")).ends_with("second\n") && home.join(".agents/skills/added/SKILL.md").is_file() && !mirrored_other.exists());
    assert!(read(&local.join("SKILL.md")) == "of the account\n" && !local.join(".lico-managed").exists(), "a skill the account has of its own stays as it is");

    conn.ok(json!({"op": "account.remove", "account": who, "sessions": "end"}));
    assert!(!home.exists(), "with the folders that cannot be written");
    assert!(read(&demo.join("SKILL.md")).ends_with("second\n"), "and the skills of the person are where they were");
}

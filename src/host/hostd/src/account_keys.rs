//! The entries of the person's keyring that the sessions of an account may read (`M33-P28`). A session of an account has no bus of the person, so a tool it runs finds no keyring. The person
//! names the services it may read (`account.keys.set`); the session is then given the address of a door (`key_door`) behind which only those entries are, for reading. Lico keeps the names, in
//! the record of the account, and no value.
//!
//! - `account.keys` says which services the keyring has entries of and which of them the account may read; `account.keys.entries` whose entries one service has and when each was changed
//!   (`M33-P29`). All of them are of the socket alone. A value is not among them: the window gives one to the credential command itself.
//! - A session is given the address when it starts, and only if its account may read something. From then on a change of the names acts at once, without a new start.
//! - When an account is allowed a `gh:<host>` entry (`M33-P33`), Lico synthesizes a read-only, token-free `GH_CONFIG_DIR` inside the account folder (only the allowed hosts' metadata, never
//!   any token and never pointing at the owner's `~/.config/gh`) and syncs safe git `user.name`/`user.email` (plus `gh auth git-credential` for allowed `gh:<host>` hosts only) into the
//!   account's private `$HOME/.gitconfig`.

use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use lico_os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, OnceLock};

use lico_driver::{Opaque, Ops};

use crate::core::Shared;
use crate::key_door::{Credential, Door};

const NAMES: [&str; 4] = ["account.keys", "account.keys.set", "account.keys.entries", "account.keys.verify"];
const MANAGED_GITCONFIG: &str = "# managed by lico\n";
pub(crate) const GH_REFRESHABLE_PREFIX: &str = "gh:_refreshable:";

/// Extracts the normalized lowercase host from `gh:<host>` or `gh:_refreshable:<host>` (`gh` 2.108+).
pub(crate) fn gh_host_of_service(name: &str) -> Option<String> {
    let raw = name.strip_prefix(GH_REFRESHABLE_PREFIX).or_else(|| name.strip_prefix("gh:"))?;
    valid_gh_host(raw).then(|| raw.to_ascii_lowercase())
}

/// Expands allowed services for the keyring door so `gh:<host>` and `gh:_refreshable:<host>` stay paired.
pub(crate) fn expand_door_services(names: &[String]) -> Vec<String> {
    let cap = lico_creds::gate::MAX_NAMES;
    let mut out = Vec::new();
    let push = |out: &mut Vec<String>, s: String| {
        if out.len() < cap && lico_creds::gate::valid_name(&s) && !out.contains(&s) {
            out.push(s);
        }
    };
    for name in names {
        push(&mut out, name.clone());
    }
    for name in names {
        if let Some(host) = gh_host_of_service(name) {
            push(&mut out, format!("gh:{host}"));
            push(&mut out, format!("{GH_REFRESHABLE_PREFIX}{host}"));
        }
    }
    out
}

/// Queries OS keyring entries for both legacy `gh:<host>` and refreshable `gh:_refreshable:<host>`.
pub(crate) fn gh_keyring_entries(shared: &Shared, host: &str) -> Vec<(String, u64)> {
    let lower = host.to_ascii_lowercase();
    let legacy = format!("gh:{lower}");
    let refreshable = format!("{GH_REFRESHABLE_PREFIX}{lower}");
    let mut all = in_the_keyring(shared, &["entries", "--service", &legacy], "user", "changed").0;
    all.extend(in_the_keyring(shared, &["entries", "--service", &refreshable], "user", "changed").0);
    all
}

/// The doors that are open, by the folder of their account.
fn doors() -> &'static Mutex<HashMap<PathBuf, Door>> {
    static DOORS: OnceLock<Mutex<HashMap<PathBuf, Door>>> = OnceLock::new();
    DOORS.get_or_init(Default::default)
}

fn credential(shared: &Shared) -> Credential {
    Credential { program: shared.cfg.cred_bin.clone(), args: shared.cfg.cred_args.clone(), dir: shared.cfg.cred_dir.clone() }
}

/// The services an account may read (none for one that is not there), its private folder, and its account `HOME`.
pub(crate) fn allowed(shared: &Shared, account: &str) -> (Vec<String>, PathBuf, Option<PathBuf>) {
    let accounts = crate::accounts::of(shared).lock().unwrap_or_else(|p| p.into_inner());
    let services = accounts.get(account).map(|a| a.services.clone()).unwrap_or_default();
    let folder = accounts.folder(account);
    let home = accounts.homes(account).map(|h| h.home);
    (services, folder, home)
}

fn sync_account_skills(shared: &Shared, account: &str) {
    let target = {
        let accounts = crate::accounts::of(shared).lock().unwrap_or_else(|p| p.into_inner());
        let Some(entry) = accounts.get(account).filter(|e| e.ssh_host.is_none()) else { return };
        let Some(homes) = accounts.homes(account) else { return };
        (homes.home, homes.provider_home, entry.provider.clone())
    };
    let settings = crate::host_settings::settings_path(&shared.cfg.handoff_dir);
    crate::account_skills::sync_account(&target.0, &target.1, &target.2);
    crate::account_rules::sync(crate::host_settings::global_rules(&settings), &target.2, &target.0, &target.1);
    if target.2 == "agy" {
        crate::account_chrome::sync(crate::host_settings::agy_chrome(&settings), &target.0);
    }
}

/// Immediately synchronizes `DevToolsActivePort` regular-file mirrors for all local `agy` accounts
/// so toggling `agy_chrome` or Chrome restarts take effect live without restarting running `agy` sessions (`M33-P68`).
pub(crate) fn sync_agy_chrome_all(shared: &Shared) {
    let enabled = crate::host_settings::agy_chrome(&crate::host_settings::settings_path(&shared.cfg.handoff_dir));
    let homes: Vec<PathBuf> = {
        let accounts = crate::accounts::of(shared).lock().unwrap_or_else(|p| p.into_inner());
        accounts
            .list_snapshot()
            .into_iter()
            .filter(|a| a.provider == "agy" && a.ssh_host.is_none())
            .filter_map(|a| accounts.homes(&a.id).map(|h| h.home))
            .collect()
    };
    for home in homes {
        crate::account_chrome::sync(enabled, &home);
    }
}

/// Ensures a live `keys.sock` door exists for `account` (reopening if missing or unlinked) and returns its D-Bus address.
#[cfg(not(windows))]
pub(crate) fn ensure_door_for(shared: &Arc<Shared>, account: &str) -> Option<String> {
    let (names, folder, _) = allowed(shared, account);
    if names.is_empty() {
        return None;
    }
    let sock = folder.join("keys.sock");
    let mut doors = doors().lock().unwrap_or_else(|p| p.into_inner());
    let needs_open = match doors.get(&folder) {
        Some(_) => !sock.exists(),
        None => true,
    };
    if needs_open {
        doors.remove(&folder);
        let (of, id) = (Arc::downgrade(shared), account.to_string());
        let names = move || of.upgrade().map(|shared| expand_door_services(&allowed(&shared, &id).0)).unwrap_or_default();
        match Door::open(&sock, credential(shared), names) {
            Ok(door) => drop(doors.insert(folder.clone(), door)),
            Err(error) => {
                eprintln!("lico-host: no door to the keyring for account={account}: {error}");
                return None;
            }
        }
    }
    doors.get(&folder).map(Door::address)
}

/// Reopens `keys.sock` doors for every local account with allowed keyring services (e.g. after live `hostd` handover, `M33-P79`).
pub(crate) fn ensure_doors_all(shared: &Arc<Shared>) {
    #[cfg(not(windows))]
    {
        let ids: Vec<String> = {
            let accounts = crate::accounts::of(shared).lock().unwrap_or_else(|p| p.into_inner());
            accounts
                .list_snapshot()
                .into_iter()
                .filter(|a| a.ssh_host.is_none())
                .map(|a| a.id)
                .filter(|id| !accounts.get(id).map(|a| a.services.is_empty()).unwrap_or(true))
                .collect()
        };
        for id in ids {
            let _ = ensure_door_for(shared, &id);
        }
    }
    #[cfg(windows)]
    {
        let _ = shared;
    }
}

/// Re-synthesizes token-free `gh/hosts.yml` and managed `.gitconfig` for every local account with allowed `gh:*` services (`M33-P79`).
pub(crate) fn sync_gh_all(shared: &Shared) {
    #[cfg(not(windows))]
    {
        let targets: Vec<(Vec<String>, PathBuf, Option<PathBuf>)> = {
            let accounts = crate::accounts::of(shared).lock().unwrap_or_else(|p| p.into_inner());
            accounts
                .list_snapshot()
                .into_iter()
                .filter(|a| a.ssh_host.is_none())
                .filter_map(|a| {
                    let entry = accounts.get(&a.id)?;
                    if !entry.services.iter().any(|s| gh_host_of_service(s).is_some()) {
                        return None;
                    }
                    Some((entry.services.clone(), accounts.folder(&a.id), accounts.homes(&a.id).map(|h| h.home)))
                })
                .collect()
        };
        let owner_hosts = owner_gh_hosts_path();
        let owner_cfgs = owner_git_config_paths();
        for (names, folder, home) in targets {
            let (_, gh_hosts) = sync_gh_dir_from(&folder, &names, owner_hosts.as_deref());
            if let Some(home) = home.as_deref() {
                sync_gitconfig_from(home, &owner_cfgs, &gh_hosts);
            }
        }
    }
    #[cfg(windows)]
    {
        let _ = shared;
    }
}

/// What a session of `account` is given when it starts: refreshes the account's read-only global skills mirror (`M34-P10`), and on Unix gives the address of the account's door in place of
/// the bus of the person (when allowed any service), a private read-only `GH_CONFIG_DIR` (when allowed a `gh:<host>` service), and safe git identity (`user.name`/`user.email` only).
pub(crate) fn given(shared: &Arc<Shared>, account: &str) -> Vec<(&'static str, String)> {
    sync_account_skills(shared, account);
    #[cfg(windows)]
    {
        return Vec::new(); // Windows has no D-Bus session bus; credentials use Windows Credential Manager
    }
    #[cfg(not(windows))]
    {
        let (names, folder, home) = allowed(shared, account);
        let owner_hosts = owner_gh_hosts_path();
        let (gh_dir, gh_hosts) = sync_gh_dir_from(&folder, &names, owner_hosts.as_deref());
        if let Some(home) = home.as_deref() {
            sync_gitconfig_from(home, &owner_git_config_paths(), &gh_hosts);
        }
        if names.is_empty() {
            return Vec::new();
        }
        let Some(addr) = ensure_door_for(shared, account) else { return Vec::new() };
        let mut env = vec![("DBUS_SESSION_BUS_ADDRESS", addr)];
        if let Some(dir) = gh_dir {
            env.push(("GH_CONFIG_DIR", dir.to_string_lossy().into_owned()));
        }
        env
    }
}

/// After a change of what an account may read, or the end of the account: the connections that began before end, and the account's synthesized `gh`/git config is updated immediately.
pub(crate) fn changed(shared: &Shared, account: &str) {
    let (names, folder, home) = allowed(shared, account);
    let gone = home.is_none();
    let mut doors = doors().lock().unwrap_or_else(|p| p.into_inner());
    if gone {
        doors.remove(&folder);
    } else if let Some(door) = doors.get(&folder) {
        door.cut();
    }
    drop(doors);
    if let Some(home) = home.as_deref() {
        let owner_hosts = owner_gh_hosts_path();
        let (_, gh_hosts) = sync_gh_dir_from(&folder, &names, owner_hosts.as_deref());
        sync_gitconfig_from(home, &owner_git_config_paths(), &gh_hosts);
    }
}

/// Non-secret metadata for one host in `gh`'s `hosts.yml`. Tokens (`oauth_token`) are never stored or written.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct GhHost {
    git_protocol: Option<String>,
    user: Option<String>,
    users: Vec<String>,
    pub has_plaintext_token: bool,
}

pub(crate) fn valid_gh_host(host: &str) -> bool {
    !host.is_empty()
        && host.len() <= 128
        && !host.starts_with('-')
        && !host.starts_with('.')
        && !host.contains("..")
        && host.bytes().all(|b| b.is_ascii_alphanumeric() || b".-:".contains(&b))
}

pub(crate) fn owner_gh_hosts_path() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("GH_CONFIG_DIR").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir).join("hosts.yml"));
    }
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("gh").join("hosts.yml"));
    }
    std::env::var_os("HOME").filter(|v| !v.is_empty()).map(|home| PathBuf::from(home).join(".config").join("gh").join("hosts.yml"))
}

fn strip_yaml_scalar(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "{}" || trimmed == "~" || trimmed == "null" {
        return None;
    }
    let val = if let Some(inner) = trimmed.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        inner.replace("''", "'")
    } else if let Some(inner) = trimmed.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                match chars.next()? {
                    '\\' => out.push('\\'),
                    '"' => out.push('"'),
                    other => out.push(other),
                }
            } else {
                out.push(ch);
            }
        }
        out
    } else {
        let cut = trimmed.find(" #").map_or(trimmed, |i| &trimmed[..i]).trim_end();
        cut.to_string()
    };
    (!val.is_empty() && !val.chars().any(char::is_control)).then_some(val)
}

pub(crate) fn parse_gh_hosts(text: &str) -> BTreeMap<String, GhHost> {
    let mut hosts = BTreeMap::<String, GhHost>::new();
    let mut current: Option<String> = None;
    let mut host_indent: Option<usize> = None;
    let mut users_indent: Option<usize> = None;
    let mut user_entry_indent: Option<usize> = None;

    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = line.bytes().take_while(|&b| b == b' ').count();
        if line.as_bytes().get(indent) == Some(&b'\t') {
            continue;
        }
        if indent == 0 {
            users_indent = None;
            user_entry_indent = None;
            host_indent = None;
            let head = trimmed.split_once(" #").map_or(trimmed, |(h, _)| h.trim_end());
            current = head.strip_suffix(':').and_then(strip_yaml_scalar).filter(|h| valid_gh_host(h)).map(|h| h.to_ascii_lowercase());
            if let Some(ref host) = current {
                hosts.entry(host.clone()).or_default();
            }
            continue;
        }
        let Some(ref host) = current else { continue };
        if let Some(ui) = users_indent {
            if indent > ui {
                let entry_indent = *user_entry_indent.get_or_insert(indent);
                if indent == entry_indent {
                    if let Some((key, _)) = trimmed.split_once(':') {
                        if let Some(user) = strip_yaml_scalar(key) {
                            let entry = hosts.entry(host.clone()).or_default();
                            if !entry.users.contains(&user) {
                                entry.users.push(user);
                            }
                        }
                    }
                } else if let Some((key, _)) = trimmed.split_once(':') {
                    if key.trim() == "oauth_token" {
                        hosts.entry(host.clone()).or_default().has_plaintext_token = true;
                    }
                }
                continue; // deeper keys under a user (e.g. oauth_token value) are always ignored
            }
            users_indent = None;
            user_entry_indent = None;
        }
        let key_indent = *host_indent.get_or_insert(indent);
        if indent != key_indent {
            continue;
        }
        let Some((key, rest)) = trimmed.split_once(':') else { continue };
        match key.trim() {
            "git_protocol" => {
                if let Some(proto) = strip_yaml_scalar(rest).filter(|p| matches!(p.as_str(), "https" | "ssh")) {
                    hosts.entry(host.clone()).or_default().git_protocol = Some(proto);
                }
            }
            "user" => {
                if let Some(user) = strip_yaml_scalar(rest) {
                    hosts.entry(host.clone()).or_default().user = Some(user);
                }
            }
            "users" => {
                users_indent = Some(indent);
                user_entry_indent = None;
            }
            "oauth_token" => {
                hosts.entry(host.clone()).or_default().has_plaintext_token = true;
            }
            _ => {} // all other keys are intentionally ignored
        }
    }
    hosts
}

fn yaml_scalar(value: &str) -> String {
    let plain = !value.is_empty() && value.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
    if plain {
        value.to_string()
    } else {
        format!("'{}'", value.replace('\'', "''"))
    }
}

fn render_gh_hosts(hosts: &[(String, &GhHost)]) -> String {
    let mut out = String::new();
    for (host, entry) in hosts {
        out.push_str(&format!("{host}:\n"));
        if let Some(proto) = &entry.git_protocol {
            out.push_str(&format!("    git_protocol: {proto}\n"));
        }
        let mut users = entry.users.clone();
        if let Some(user) = &entry.user {
            if !users.contains(user) {
                users.push(user.clone());
            }
        }
        if !users.is_empty() {
            out.push_str("    users:\n");
            for user in &users {
                out.push_str(&format!("        {}:\n", yaml_scalar(user)));
            }
        }
        if let Some(user) = entry.user.as_deref().or_else(|| users.first().map(String::as_str)) {
            out.push_str(&format!("    user: {}\n", yaml_scalar(user)));
        }
    }
    out
}

fn write_private_file(path: &Path, content: &str, mode: u32) -> std::io::Result<()> {
    let parent = path.parent().ok_or_else(|| std::io::Error::other("no parent"))?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = parent.join(format!(".{name}.{}.{}.tmp", std::process::id(), lico_util::random::random_hex(4)));
    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        drop(file);
        if mode != 0o600 {
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode))?;
        }
        lico_os::restrict_private(&tmp);
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

fn clear_gh_dir(gh_dir: &Path) {
    let _ = std::fs::remove_file(gh_dir.join("hosts.yml"));
    let _ = std::fs::remove_file(gh_dir.join("config.yml"));
    let _ = std::fs::remove_dir(gh_dir);
}

/// Synthesizes `<folder>/gh` with read-only (`0o400`) token-free `hosts.yml` and `config.yml` for the allowed `gh:<host>` services only.
pub(crate) fn sync_gh_dir_from(folder: &Path, names: &[String], owner_hosts: Option<&Path>) -> (Option<PathBuf>, Vec<String>) {
    let gh_dir = folder.join("gh");
    let mut wanted = Vec::new();
    for name in names {
        if let Some(lower) = gh_host_of_service(name) {
            if !wanted.contains(&lower) {
                wanted.push(lower);
            }
        }
    }
    if wanted.is_empty() {
        clear_gh_dir(&gh_dir);
        return (None, Vec::new());
    }
    let Some(text) = owner_hosts.and_then(|p| std::fs::read_to_string(p).ok()) else {
        clear_gh_dir(&gh_dir);
        return (None, Vec::new());
    };
    let parsed = parse_gh_hosts(&text);
    let matched: Vec<(String, &GhHost)> = wanted.into_iter().filter_map(|host| parsed.get(&host).map(|entry| (host, entry))).collect();
    if matched.is_empty() {
        clear_gh_dir(&gh_dir);
        return (None, Vec::new());
    }
    if std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&gh_dir).is_err() {
        return (None, Vec::new());
    }
    let _ = std::fs::set_permissions(&gh_dir, std::fs::Permissions::from_mode(0o700));
    lico_os::restrict_private(&gh_dir);
    let hosts_yml = render_gh_hosts(&matched);
    if write_private_file(&gh_dir.join("hosts.yml"), &hosts_yml, 0o400).is_err()
        || write_private_file(&gh_dir.join("config.yml"), "version: \"1\"\n", 0o400).is_err()
    {
        clear_gh_dir(&gh_dir);
        return (None, Vec::new());
    }
    let hosts = matched.into_iter().map(|(host, _)| host).collect();
    (Some(gh_dir), hosts)
}

pub(crate) fn owner_git_config_paths() -> Vec<PathBuf> {
    if let Some(global) = std::env::var_os("GIT_CONFIG_GLOBAL").filter(|v| !v.is_empty()) {
        return vec![PathBuf::from(global)];
    }
    let mut paths = Vec::new();
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        paths.push(PathBuf::from(xdg).join("git").join("config"));
    } else if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        paths.push(PathBuf::from(home).join(".config").join("git").join("config"));
    }
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        paths.push(PathBuf::from(home).join(".gitconfig"));
    }
    paths
}

fn parse_git_value(raw: &str) -> Option<String> {
    let mut out = String::new();
    let mut in_quotes = false;
    let mut pending_ws = String::new();
    let mut chars = raw.trim_start().chars();
    while let Some(ch) = chars.next() {
        if !in_quotes && matches!(ch, '#' | ';') {
            break;
        }
        if ch == '"' {
            if !pending_ws.is_empty() && !out.is_empty() {
                out.push_str(&pending_ws);
            }
            pending_ws.clear();
            in_quotes = !in_quotes;
            continue;
        }
        if ch == '\\' {
            let next = chars.next()?;
            let decoded = match next {
                '\\' => '\\',
                '"' => '"',
                't' => '\t',
                other if !other.is_control() => other,
                _ => return None,
            };
            if !pending_ws.is_empty() && !out.is_empty() {
                out.push_str(&pending_ws);
            }
            pending_ws.clear();
            out.push(decoded);
            continue;
        }
        if !in_quotes && ch.is_whitespace() {
            pending_ws.push(ch);
            continue;
        }
        if ch.is_control() {
            return None;
        }
        if !pending_ws.is_empty() && !out.is_empty() {
            out.push_str(&pending_ws);
        }
        pending_ws.clear();
        out.push(ch);
    }
    if in_quotes || out.is_empty() || out.chars().any(char::is_control) {
        return None;
    }
    Some(out)
}

/// Extracts only `[user]` `name` and `email` from a gitconfig file; never reads credentials, helpers, includes, or signing keys.
fn parse_git_identity(text: &str) -> (Option<String>, Option<String>) {
    let (mut name, mut email) = (None, None);
    let mut in_user = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            let header = rest.split(']').next().unwrap_or("").trim();
            in_user = header.eq_ignore_ascii_case("user");
            continue;
        }
        if !in_user {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        match key.trim().to_ascii_lowercase().as_str() {
            "name" => {
                if let Some(v) = parse_git_value(value) {
                    name = Some(v);
                }
            }
            "email" => {
                if let Some(v) = parse_git_value(value) {
                    email = Some(v);
                }
            }
            _ => {}
        }
    }
    (name, email)
}

fn git_quote(value: &str) -> String {
    let needs = value.starts_with(char::is_whitespace) || value.ends_with(char::is_whitespace) || value.contains(['"', '\\', '#', ';']);
    if !needs {
        return value.to_string();
    }
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// Writes a safe, managed `.gitconfig` into the account's private `HOME` (never touching a user-authored `.gitconfig` and never leaking host credentials/helpers).
pub(crate) fn sync_gitconfig_from(home: &Path, owner_configs: &[PathBuf], gh_hosts: &[String]) {
    if !home.is_dir() {
        return;
    }
    let target = home.join(".gitconfig");
    if let Ok(meta) = std::fs::symlink_metadata(&target) {
        if !meta.file_type().is_file() {
            return; // never follow symlinks
        }
        let Ok(existing) = std::fs::read_to_string(&target) else { return };
        if !existing.starts_with(MANAGED_GITCONFIG) && !existing.starts_with("# managed by lico\r\n") {
            return; // respect custom per-account .gitconfig written by the owner
        }
    }
    let (mut name, mut email) = (None, None);
    for path in owner_configs {
        if let Ok(text) = std::fs::read_to_string(path) {
            let (n, e) = parse_git_identity(&text);
            if n.is_some() {
                name = n;
            }
            if e.is_some() {
                email = e;
            }
        }
    }
    if name.is_none() && email.is_none() && gh_hosts.is_empty() {
        let _ = std::fs::remove_file(&target);
        return;
    }
    let mut out = String::from(MANAGED_GITCONFIG);
    if name.is_some() || email.is_some() {
        out.push_str("[user]\n");
        if let Some(n) = name {
            out.push_str(&format!("\tname = {}\n", git_quote(&n)));
        }
        if let Some(e) = email {
            out.push_str(&format!("\temail = {}\n", git_quote(&e)));
        }
    }
    for host in gh_hosts {
        out.push_str(&format!("[credential \"https://{host}\"]\n\thelper =\n\thelper = !gh auth git-credential\n"));
    }
    let _ = write_private_file(&target, &out, 0o600);
}

/// What the credential command answers to `words`, each thing as a name and a number, and in what state the keyring is: `ready`, `closed` (locked, or none there), or `unknown`.
pub(crate) fn in_the_keyring(shared: &Shared, words: &[&str], name: &str, number: &str) -> (Vec<(String, u64)>, &'static str) {
    let Ok(output) = credential(shared).command(words).stdout(Stdio::piped()).output() else { return (Vec::new(), "unknown") };
    match (output.status.code(), serde_json::from_slice::<Value>(&output.stdout)) {
        (Some(0), Ok(Value::Array(list))) => (list.iter().filter_map(|e| Some((e[name].as_str()?.to_string(), e[number].as_u64()?))).collect(), "ready"),
        (Some(3), _) => (Vec::new(), "closed"),
        _ => (Vec::new(), "unknown"),
    }
}

/// The two lists as one: what is allowed comes first, also a name the keyring has no entry of.
fn together(found: Vec<(String, u64)>, allowed: &[String]) -> Vec<Value> {
    let entries = |name: &String| found.iter().find(|(n, _)| n == name).map_or(0, |(_, entries)| *entries);
    let on = allowed.iter().map(|name| json!({"name": name, "entries": entries(name), "on": true}));
    on.chain(found.iter().filter(|(name, _)| !allowed.contains(name)).map(|(name, entries)| json!({"name": name, "entries": entries, "on": false}))).collect()
}

pub(crate) struct Keys;

impl Ops for Keys {
    fn names(&self) -> &'static [&'static str] {
        &NAMES
    }

    fn valid(&self, op: &str, request: &Map<String, Value>) -> bool {
        if op == "account.keys.verify" {
            return verify::valid_request(request);
        }
        let own: &[&str] = match op {
            "account.keys" => &["account"],
            "account.keys.entries" => &["account", "name"],
            _ => &["account", "name", "on"],
        };
        let text = |key: &str| request.get(key).and_then(Value::as_str);
        request.keys().all(|key| ["op", "v", "id"].contains(&key.as_str()) || own.contains(&key.as_str()))
            && text("account").is_some_and(|id| !id.is_empty() && id.len() <= 64)
            && (own.len() < 2 || text("name").is_some_and(lico_creds::gate::valid_name))
            && (own.len() < 3 || request.get("on").is_some_and(Value::is_boolean))
    }

    fn call(&self, shared: &Opaque, op: &str, request: &Map<String, Value>) -> Result<Map<String, Value>, &'static str> {
        #[cfg(windows)]
        {
            let _ = (shared, op, request);
            return Err("option_unavailable");
        }
        #[cfg(not(windows))]
        {
        let shared = shared.clone().downcast::<Shared>().map_err(|_| "bad_request")?;
        let text = |key: &str| request.get(key).and_then(Value::as_str).ok_or("bad_request");
        let account = text("account")?;
        let far = crate::accounts::of(&shared).lock().unwrap_or_else(|p| p.into_inner()).get(account).ok_or("unknown_account")?.ssh_host.is_some();
        if far {
            return Err("option_unavailable"); // its sessions run on another computer, where this keyring is not
        }
        if op == "account.keys.verify" {
            return verify::handle(&shared, account, request);
        }
        if op == "account.keys.set" {
            let (name, on) = (text("name")?, request.get("on").and_then(Value::as_bool).ok_or("bad_request")?);
            if on {
                if let Some(lower) = gh_host_of_service(name) {
                    let has_plain = owner_gh_hosts_path()
                        .and_then(|p| std::fs::read_to_string(p).ok())
                        .is_some_and(|t| parse_gh_hosts(&t).get(&lower).is_some_and(|h| h.has_plaintext_token));
                    if has_plain && gh_keyring_entries(&shared, &lower).is_empty() {
                        return Err("plaintext_disallowed");
                    }
                }
            }
            crate::accounts::of(&shared).lock().unwrap_or_else(|p| p.into_inner()).set_service(account, name, on)?;
            changed(&shared, account);
            eprintln!("lico-host: audit account.keys.set account={account} {}", if on { "allowed" } else { "refused" });
            return Ok(json!({"account": account, "name": name, "on": on}).as_object().cloned().unwrap_or_default());
        }
        if op == "account.keys.entries" {
            let name = text("name")?;
            let (found, state) = in_the_keyring(&shared, &["entries", "--service", name], "user", "changed");
            let entries: Vec<Value> = found.iter().map(|(user, changed)| json!({"user": user, "changed": changed})).collect();
            return Ok(json!({"account": account, "name": name, "keyring": state, "entries": entries}).as_object().cloned().unwrap_or_default());
        }
        let (found, state) = in_the_keyring(&shared, &["services"], "name", "entries");
        let names = together(found, &allowed(&shared, account).0);
        Ok(json!({"account": account, "keyring": state, "names": names}).as_object().cloned().unwrap_or_default())
        }
    }

    fn stop(&self) {
        doors().lock().unwrap_or_else(|p| p.into_inner()).clear();
    }
}

pub fn register() {
    lico_driver::register_ops(Arc::new(Keys));
}

#[path = "account_keys_verify.rs"]
pub(crate) mod verify;

#[cfg(test)]
#[path = "../../../../tests/host/hostd/unit/account_keys_tests.rs"]
mod tests;

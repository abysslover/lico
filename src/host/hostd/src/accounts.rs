//! Accounts: stable local ids, editable labels, a default per provider, and one private home per
//! account so that two accounts of one provider never share a login file, a settings directory or
//! a process environment. Nothing here is a secret: a provider keeps its own login inside its
//! account home (the owner signs in there with the provider's own command) and Lico never reads it.

use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use lico_os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

pub const MAX_ACCOUNTS: usize = 64;

/// The accounts of the shared state of the host (its slot `accounts`; M28-P07c): the host puts them in when it starts, a test that built its state without them gets the ones in the
/// accounts folder of its configuration.
pub fn of(shared: &crate::core::Shared) -> &std::sync::Mutex<Accounts> {
    shared.accounts.get_or_init(|| std::sync::Mutex::new(Accounts::load(&shared.cfg.accounts_dir).unwrap_or_else(|why| panic!("the accounts folder of the configuration is read: {why}"))))
}

#[derive(Clone)]
pub struct Account {
    pub id: String,
    pub provider: String,
    pub label: String,
    pub ssh_host: Option<String>,
    pub credential_generation: u64,
    pub credential_ref: Option<String>, // an opaque reference into the credential store, never a secret
    pub services: Vec<String>, // the names of the entries of the keyring its sessions may read (`M33-P28`), never a secret
}

pub struct Homes {
    pub home: PathBuf,
    pub provider_home: PathBuf,
    pub variable: &'static str,
}

pub struct Accounts {
    dir: PathBuf,
    list: Vec<Account>,
    defaults: HashMap<String, String>,
    managed: HashSet<String>, // providers that have had an account: they never run unbound again, even after the last removal
}

pub fn provider_variable(provider: &str) -> Option<&'static str> {
    match provider {
        "codex" => Some("CODEX_HOME"),
        "claude" => Some("CLAUDE_CONFIG_DIR"),
        "agy" => Some("HOME"), // the program has no variable of its own: it keeps its sign-in and settings under the home it runs in (`M25-P11`)
        _ => None,
    }
}

impl Accounts {
    /// A missing file is no accounts; a file that cannot be read or parsed is an error, never "no accounts"
    /// (which would let sessions run in the host's own provider home).
    pub fn load(dir: &Path) -> Result<Accounts, String> {
        let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir);
        let mut accounts = Accounts { dir: dir.to_path_buf(), list: Vec::new(), defaults: HashMap::new(), managed: HashSet::new() };
        match std::fs::read_to_string(dir.join("accounts.json")) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("cannot read accounts.json: {e}")),
            Ok(text) => {
                let value = serde_json::from_str::<Value>(&text).map_err(|e| format!("accounts.json is not valid: {e}"))?;
                for entry in value["accounts"].as_array().into_iter().flatten() {
                    if let (Some(id), Some(provider), Some(label)) = (entry["account"].as_str(), entry["provider"].as_str(), entry["label"].as_str()) {
                        let ssh_host = entry["ssh_host"]
                            .as_str()
                            .map(str::trim)
                            .filter(|s| !s.is_empty() && crate::ssh::valid_ssh_host(s))
                            .map(str::to_string);
                        accounts.list.push(Account {
                            id: id.into(),
                            provider: provider.into(),
                            label: label.into(),
                            ssh_host,
                            credential_generation: entry["credential_generation"].as_u64().unwrap_or(1),
                            credential_ref: entry["credential_ref"].as_str().map(str::to_string),
                            services: entry["services"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|name| lico_creds::gate::valid_name(name)).take(lico_creds::gate::MAX_NAMES).map(str::to_string).collect(),
                        });
                    }
                }
                for (provider, id) in value["defaults"].as_object().into_iter().flatten() {
                    if let Some(id) = id.as_str() {
                        accounts.defaults.insert(provider.clone(), id.into());
                    }
                }
                for provider in value["managed"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                    accounts.managed.insert(provider.to_string());
                }
                for account in &accounts.list {
                    accounts.managed.insert(account.provider.clone());
                }
            }
        }
        Ok(accounts)
    }

    fn save(&self) -> std::io::Result<()> {
        let value = json!({
            "accounts": self.list.iter().map(|a| json!({"account": a.id, "provider": a.provider, "label": a.label, "ssh_host": a.ssh_host, "credential_generation": a.credential_generation, "credential_ref": a.credential_ref, "services": a.services})).collect::<Vec<_>>(),
            "defaults": self.defaults,
            "managed": self.managed,
        });
        let temporary = self.dir.join(format!(".accounts.{}.tmp", std::process::id()));
        let mut out = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&temporary)?;
        lico_os::restrict_private(&temporary);
        out.write_all(serde_json::to_string_pretty(&value).map_err(std::io::Error::other)?.as_bytes())?;
        out.sync_all()?;
        let target = self.dir.join("accounts.json");
        std::fs::rename(&temporary, &target)?;
        lico_os::restrict_private(&target);
        Ok(())
    }

    #[cfg(test)]
    pub fn create(&mut self, provider: &str, label: &str) -> Result<Account, &'static str> {
        self.create_with(provider, label, None)
    }

    pub fn create_with(&mut self, provider: &str, label: &str, ssh_host: Option<&str>) -> Result<Account, &'static str> {
        provider_variable(provider).ok_or("bad_request")?;
        let ssh_host = match ssh_host.map(str::trim).filter(|s| !s.is_empty()) {
            Some(h) if crate::ssh::valid_ssh_host(h) => Some(h.to_string()),
            Some(_) => return Err("bad_request"),
            None => None,
        };
        if provider == "agy" && ssh_host.is_some() {
            return Err("bad_request"); // the program is local, as an agy session is (`M25-P11`)
        }
        if self.list.len() >= MAX_ACCOUNTS {
            return Err("busy");
        }
        let id = format!("a{}", lico_util::random::random_hex(6));
        let homes = self.homes_of(&id, provider).ok_or("bad_request")?;
        for dir in [&self.dir.join(&id), &homes.home, &homes.provider_home] {
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir).map_err(|_| "busy")?;
            lico_os::restrict_private(dir);
        }
        let account = Account {
            id: id.clone(),
            provider: provider.into(),
            label: label.into(),
            ssh_host,
            credential_generation: 1,
            credential_ref: None,
            services: Vec::new(),
        };
        self.list.push(account.clone());
        self.managed.insert(provider.to_string());
        self.defaults.entry(provider.to_string()).or_insert_with(|| id.clone()); // a provider's first account is its default
        if self.save().is_err() {
            self.list.pop();
            return Err("busy");
        }
        if account.ssh_host.is_none() {
            crate::account_skills::sync_account(&homes.home, &homes.provider_home, provider);
        }
        Ok(account)
    }

    pub fn ssh_host(&self, id: &str) -> Option<String> {
        self.get(id).and_then(|a| a.ssh_host.clone())
    }

    /// Returns `Some(ssh_host)` when a `session.create` target (`requested` or provider default) resolves to an SSH remote account.
    pub fn target_ssh_host(&self, kind: &str, requested: Option<&str>) -> Option<String> {
        if !matches!(kind, "claude" | "codex") {
            return None;
        }
        match requested {
            Some(id) => self.get(id).filter(|a| a.provider == kind).and_then(|a| a.ssh_host.clone()),
            None => self.default_for(kind).and_then(|a| a.ssh_host.clone()),
        }
    }

    pub fn get(&self, id: &str) -> Option<&Account> {
        self.list.iter().find(|a| a.id == id)
    }

    pub fn list_snapshot(&self) -> Vec<Account> {
        self.list.clone()
    }

    pub fn default_for(&self, provider: &str) -> Option<&Account> {
        self.defaults.get(provider).and_then(|id| self.get(id))
    }

    pub fn set_default(&mut self, id: &str) -> Result<(), &'static str> {
        let provider = self.get(id).ok_or("unknown_account")?.provider.clone();
        self.defaults.insert(provider, id.to_string());
        self.save().map_err(|_| "busy")
    }

    pub fn rename(&mut self, id: &str, label: &str) -> Result<Account, &'static str> {
        let idx = self.list.iter().position(|a| a.id == id).ok_or("unknown_account")?;
        let previous = self.list[idx].label.clone();
        self.list[idx].label = label.to_string();
        if self.save().is_err() {
            self.list[idx].label = previous;
            return Err("busy");
        }
        Ok(self.list[idx].clone())
    }

    /// True when the provider has accounts: a session of that provider then never runs unbound.
    pub fn any_for(&self, provider: &str) -> bool {
        self.managed.contains(provider) || self.list.iter().any(|a| a.provider == provider)
    }

    /// Remove an account; its home is removed too unless `keep_home`. A default that pointed at it is
    /// cleared, never handed to another account.
    pub fn remove(&mut self, id: &str, keep_home: bool) -> Result<(), &'static str> {
        let position = self.list.iter().position(|a| a.id == id).ok_or("unknown_account")?;
        let account = self.list.remove(position);
        if self.defaults.get(&account.provider) == Some(&account.id) {
            self.defaults.remove(&account.provider);
        }
        if self.save().is_err() {
            self.list.insert(position, account);
            return Err("busy");
        }
        if !keep_home {
            let folder = self.dir.join(id);
            crate::account_skills::make_removable(&folder);
            let _ = std::fs::remove_dir_all(folder);
        }
        crate::quota::forget(id);
        Ok(())
    }

    pub fn credential_ref(&self, id: &str) -> Option<String> {
        self.get(id).and_then(|a| a.credential_ref.clone())
    }

    /// Attach (or replace) the credential of an account; its credential generation rises.
    pub fn set_credential(&mut self, id: &str, reference: &str) -> Result<(), &'static str> {
        let account = self.list.iter_mut().find(|a| a.id == id).ok_or("unknown_account")?;
        account.credential_ref = Some(reference.to_string());
        account.credential_generation += 1;
        self.save().map_err(|_| "busy")
    }

    /// Allows (`on`) or refuses the sessions of an account the entries of the keyring whose service is `name`.
    pub fn set_service(&mut self, id: &str, name: &str, on: bool) -> Result<(), &'static str> {
        let account = self.list.iter_mut().find(|a| a.id == id).ok_or("unknown_account")?;
        let before = account.services.clone();
        account.services.retain(|n| n != name);
        if on {
            if account.services.len() >= lico_creds::gate::MAX_NAMES {
                account.services = before;
                return Err("busy");
            }
            account.services.push(name.to_string());
            account.services.sort();
        }
        if self.save().is_err() {
            if let Some(account) = self.list.iter_mut().find(|a| a.id == id) {
                account.services = before;
            }
            return Err("busy");
        }
        Ok(())
    }

    /// The private folder of an account.
    pub fn folder(&self, id: &str) -> PathBuf {
        self.dir.join(id)
    }

    pub fn entries(&self) -> Vec<Value> {
        self.list
            .iter()
            .map(|a| json!({"account": a.id, "provider": a.provider, "label": a.label, "ssh_host": a.ssh_host, "default": self.defaults.get(&a.provider) == Some(&a.id), "credential_generation": a.credential_generation, "has_credential": a.credential_ref.is_some()}))
            .collect()
    }

    fn homes_of(&self, id: &str, provider: &str) -> Option<Homes> {
        let variable = provider_variable(provider)?;
        let root = self.dir.join(id);
        let home = root.join("home");
        // the home of an account of agy is its provider's home: the program's own folder (`.gemini`) is made under it by the program
        let provider_home = if provider == "agy" { home.clone() } else { root.join(provider) };
        Some(Homes { home, provider_home, variable })
    }

    pub fn homes(&self, id: &str) -> Option<Homes> {
        let account = self.get(id)?;
        self.homes_of(id, &account.provider)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handoff::{mode_of, Scratch};

    #[test]
    fn the_accounts_folder_the_accounts_file_and_the_folders_of_an_account_are_private_when_the_host_makes_them() {
        let scratch = Scratch::new("accounts");
        let dir = scratch.0.join("fresh").join("accounts");
        let mut accounts = Accounts::load(&dir).unwrap();
        assert_eq!(mode_of(&dir), 0o700);
        let made = accounts.create("claude", "Work").unwrap();
        assert_eq!(mode_of(&dir.join("accounts.json")), 0o600);
        assert_eq!(mode_of(&dir.join(&made.id)), 0o700);
        let homes = accounts.homes(&made.id).unwrap();
        assert_eq!((mode_of(&homes.home), mode_of(&homes.provider_home)), (0o700, 0o700));
        assert_eq!(made.ssh_host, None);

        let remote = accounts.create_with("codex", "Cluster", Some("gpu-box")).unwrap();
        assert_eq!(remote.ssh_host.as_deref(), Some("gpu-box"));
        assert_eq!(accounts.create_with("claude", "Bad", Some("-oProxyCommand=id")).err(), Some("bad_request"));

        let reloaded = Accounts::load(&dir).unwrap();
        assert_eq!(reloaded.ssh_host(&made.id), None);
        assert_eq!(reloaded.ssh_host(&remote.id).as_deref(), Some("gpu-box"));
    }
    #[test]
    fn an_account_of_agy_has_one_private_home_that_is_the_programs_home_and_never_an_ssh_host() {
        let scratch = Scratch::new("accounts_agy");
        let dir = scratch.0.join("accounts");
        let mut accounts = Accounts::load(&dir).unwrap();
        let made = accounts.create("agy", "Google").unwrap();
        assert_eq!(made.provider, "agy");
        let homes = accounts.homes(&made.id).unwrap();
        assert_eq!(homes.variable, "HOME", "the program looks for its sign-in under the home, there is no variable of its own");
        assert_eq!(homes.provider_home, homes.home, "the provider's home is the home: its `.gemini` lands in the account");
        assert_eq!((mode_of(&homes.home), mode_of(&dir.join(&made.id))), (0o700, 0o700));
        assert_eq!(accounts.create_with("agy", "Far", Some("gpu-box")).err(), Some("bad_request"), "the program is local, as an agy session is");
        assert_eq!(accounts.target_ssh_host("agy", Some(&made.id)), None);
        assert!(accounts.any_for("agy") && accounts.default_for("agy").map(|a| a.id.as_str()) == Some(made.id.as_str()), "the first account of agy is its default, as for the others");
        let reloaded = Accounts::load(&dir).unwrap();
        assert_eq!(reloaded.get(&made.id).map(|a| a.provider.as_str()), Some("agy"));
        assert!(reloaded.any_for("agy"));
        assert_eq!(accounts.create("other", "No").err(), Some("bad_request"), "a provider the host does not know is still refused");
    }
}

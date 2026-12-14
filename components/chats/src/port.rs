//! Port trait for account lookup and home resolution, keeping `lico-chats` independent of `lico-host`.

use std::path::PathBuf;

use lico_core::core::Shared;

/// Minimal account metadata needed for chat discovery, seeding, and following.
#[derive(Clone, Debug)]
pub struct AccountInfo {
    pub id: String,
    pub provider: String,
    pub label: String,
    pub ssh_host: Option<String>,
    pub provider_home: Option<PathBuf>,
}

/// Supplies host-managed account lookups and provider home resolution without importing `hostd`.
pub trait AccountsPort: Send + Sync {
    fn account_exists(&self, shared: &Shared, id: &str) -> bool;
    fn provider_home(&self, shared: &Shared, id: &str) -> Option<PathBuf>;
    fn ssh_host(&self, shared: &Shared, id: &str) -> Option<String>;
    fn snapshot(&self, shared: &Shared) -> Vec<AccountInfo>;
}

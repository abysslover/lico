//! Host-owned `lico_chats::AccountsPort` adapter backed by `crate::accounts`.

use std::path::PathBuf;

use lico_chats::{AccountInfo, AccountsPort};

use crate::core::Shared;

pub(crate) struct HostAccountsPort;

impl AccountsPort for HostAccountsPort {
    fn account_exists(&self, shared: &Shared, id: &str) -> bool {
        crate::accounts::of(shared).lock().unwrap().get(id).is_some()
    }

    fn provider_home(&self, shared: &Shared, id: &str) -> Option<PathBuf> {
        crate::accounts::of(shared).lock().unwrap().homes(id).map(|h| h.provider_home)
    }

    fn ssh_host(&self, shared: &Shared, id: &str) -> Option<String> {
        crate::accounts::of(shared).lock().unwrap().ssh_host(id)
    }

    fn snapshot(&self, shared: &Shared) -> Vec<AccountInfo> {
        let accounts = crate::accounts::of(shared).lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        accounts
            .list_snapshot()
            .into_iter()
            .map(|a| {
                let provider_home = if a.ssh_host.is_none() {
                    accounts.homes(&a.id).map(|h| h.provider_home)
                } else {
                    None
                };
                AccountInfo {
                    id: a.id,
                    provider: a.provider,
                    label: a.label,
                    ssh_host: a.ssh_host,
                    provider_home,
                }
            })
            .collect()
    }
}

//! The home of the Claude Code program that the host gives a session. The reader of the program's record (`lico_claude_record`) is handed a home and knows nothing of accounts;
//! which home is a question for the accounts of the host, so it is answered here.

use std::path::PathBuf;

use lico_core::core::Shared;

use crate::port::AccountsPort;

/// The host's own default Claude home (`CLAUDE_CONFIG_DIR`, else `$HOME/.claude`), when absolute.
pub fn default_home() -> Option<PathBuf> {
    host_home(std::env::var_os("CLAUDE_CONFIG_DIR"), std::env::var_os("HOME"))
}

/// The home the host gives a Claude program for a session: the private one of the account the session is bound to, else the host's own (`CLAUDE_CONFIG_DIR`, else `$HOME/.claude`),
/// as `claude.rs` starts the program. None when the account is gone or the host has no absolute home to name.
pub fn home_of(shared: &Shared, account: Option<&str>, port: &dyn AccountsPort) -> Option<PathBuf> {
    match account {
        Some(account) => absolute(port.provider_home(shared, account)?),
        None => default_home(),
    }
}

/// The host's own home for the program, given the two variables it is made from.
fn host_home(config_dir: Option<std::ffi::OsString>, home: Option<std::ffi::OsString>) -> Option<PathBuf> {
    absolute(config_dir.map(PathBuf::from).or_else(|| home.map(|home| PathBuf::from(home).join(".claude")))?)
}

fn absolute(home: PathBuf) -> Option<PathBuf> {
    home.is_absolute().then_some(home) // a relative home would be read from wherever the host happens to stand
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hosts_own_home_is_the_config_dir_else_dot_claude_in_the_home_and_never_a_relative_path() {
        use std::ffi::OsString;
        let var = |text: &str| Some(OsString::from(text));
        assert_eq!(host_home(var("/cfg"), var("/users/p")), Some(PathBuf::from("/cfg")), "the program's own variable first");
        assert_eq!(host_home(None, var("/users/p")), Some(PathBuf::from("/users/p/.claude")));
        assert_eq!(host_home(var("cfg"), var("/users/p")), None, "a relative CLAUDE_CONFIG_DIR is no home, and the other variable is not tried instead");
        assert_eq!(host_home(None, var("home/p")), None);
        assert_eq!(host_home(None, None), None);
    }
}

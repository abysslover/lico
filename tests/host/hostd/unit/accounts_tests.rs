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

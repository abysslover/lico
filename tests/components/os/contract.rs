use lico_os::{path_is_mine, real_path, replace_exe, restrict_private, rooted, Bare};
use std::path::Path;
use std::process::Command;

#[test]
fn contract_rooted_and_real_path() {
    let tmp = std::env::temp_dir();
    let canon = real_path(&tmp).unwrap();
    assert!(rooted(canon.to_string_lossy()));
    assert!(!rooted("relative/path"));
}

#[test]
fn contract_env_home_replace_and_ownership() {
    let dir = std::env::temp_dir().join(format!("lico-os-contract-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    restrict_private(&dir);
    assert!(path_is_mine(&dir));

    let mut cmd = Command::new("echo");
    cmd.env_bare().env_home(&dir);
    let has_home = cmd.get_envs().any(|(k, v)| k == "HOME" && v == Some(dir.as_os_str()));
    assert!(has_home);

    let target = dir.join("app.bin");
    let next = dir.join("app.next");
    std::fs::write(&target, b"v1").unwrap();
    std::fs::write(&next, b"v2").unwrap();
    replace_exe(&target, &next).unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"v2");
    assert!(!Path::new(&next).exists());

    let _ = std::fs::remove_dir_all(&dir);
}

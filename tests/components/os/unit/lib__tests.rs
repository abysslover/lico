use super::*;

#[test]
fn rooted_matches_platform_paths() {
    if cfg!(windows) {
        assert!(rooted(r"C:\Users\me"));
        assert!(rooted("D:/work"));
        assert!(rooted(r"\\server\share"));
        assert!(!rooted("/usr/bin"));
        assert!(!rooted("relative"));
    } else {
        assert!(rooted("/usr/bin"));
        assert!(!rooted("relative"));
        assert!(!rooted(r"C:\Users\me"));
    }
}

#[test]
fn the_rust_programs_of_the_person_are_found_from_the_home_of_an_account_and_only_where_there_are_some() {
    let dir = std::env::temp_dir().join(format!("lico-os-rust-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (home, other) = (dir.join("me"), dir.join("tools"));
    let of = |named: Option<PathBuf>| {
        let home = home.clone();
        rust_tools(&move |name| match name {
            "RUSTUP_HOME" => named.clone().map(Into::into),
            "HOME" | "USERPROFILE" => Some(home.clone().into()),
            _ => None,
        })
    };
    assert_eq!(of(None), None, "no Rust there: nothing is named");
    std::fs::create_dir_all(home.join(".rustup/toolchains")).unwrap();
    std::fs::create_dir_all(other.join("toolchains")).unwrap();
    assert_eq!(of(None), Some(home.join(".rustup")));
    assert_eq!(of(Some(other.clone())), Some(other), "a place the person named goes first");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn env_home_sets_profile_vars_and_replace_exe_swaps_files() {
    let dir = std::env::temp_dir().join(format!("lico-os-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut cmd = std::process::Command::new("echo");
    cmd.env_bare().env_home(&dir);
    let envs: std::collections::BTreeMap<_, _> = cmd.get_envs().map(|(k, v)| (k.to_string_lossy().into_owned(), v.map(|x| x.to_string_lossy().into_owned()))).collect();
    assert_eq!(envs.get("HOME").and_then(|v| v.as_deref()), Some(dir.to_string_lossy().as_ref()));
    #[cfg(windows)]
    {
        assert_eq!(envs.get("USERPROFILE").and_then(|v| v.as_deref()), Some(dir.to_string_lossy().as_ref()));
        assert!(envs.get("APPDATA").and_then(|v| v.as_deref()).is_some());
        assert!(envs.get("LOCALAPPDATA").and_then(|v| v.as_deref()).is_some());
    }
    let target = dir.join("prog.bin");
    let next = dir.join("prog.new");
    std::fs::write(&target, b"old").unwrap();
    std::fs::write(&next, b"new").unwrap();
    replace_exe(&target, &next).unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"new");
    assert!(path_is_mine(&target));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn resolve_program_finds_cmd_shims_and_prefers_exe() {
    let dir = std::env::temp_dir().join(format!("lico-os-resolve-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let bin = dir.join("bin");
    let npm = dir.join("npm");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&npm).unwrap();
    std::fs::write(npm.join("codex.cmd"), b"@echo off\r\n").unwrap();
    std::fs::write(bin.join("claude.cmd"), b"@echo off\r\n").unwrap();
    std::fs::write(bin.join("claude.exe"), b"MZ").unwrap();
    let path_env = std::env::join_paths([&bin]).unwrap();
    assert_eq!(resolve_program_with(Path::new("claude"), Some(&path_env), Some(OsStr::new(".CMD;.EXE")), &[npm.clone()]), bin.join("claude.exe"), ".exe wins over .cmd in same dir");
    assert_eq!(resolve_program_with(Path::new("codex"), Some(&path_env), Some(OsStr::new(".EXE;.CMD;.BAT")), &[npm.clone()]), npm.join("codex.cmd"), "finds npm .cmd shim");
    assert_eq!(resolve_program_with(Path::new("missing_tool"), Some(&path_env), None, &[npm]), PathBuf::from("missing_tool"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn find_program_discovers_user_bin_and_windows_provider_dirs() {
    let dir = std::env::temp_dir().join(format!("lico-os-find-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let local_bin = dir.join(".local").join("bin");
    let agy_bin = dir.join("Local").join("agy").join("bin");
    let codex_bin = dir.join("Local").join("Programs").join("OpenAI").join("Codex").join("bin");
    std::fs::create_dir_all(&local_bin).unwrap();
    std::fs::create_dir_all(&agy_bin).unwrap();
    std::fs::create_dir_all(&codex_bin).unwrap();
    std::fs::write(agy_bin.join("agy.exe"), b"MZ").unwrap();
    std::fs::write(codex_bin.join("codex.exe"), b"MZ").unwrap();
    assert_eq!(find_program_mode(Path::new("agy"), None, None, &[agy_bin.clone(), codex_bin.clone()], true), Some(agy_bin.join("agy.exe")));
    assert_eq!(find_program_mode(Path::new("codex"), None, None, &[agy_bin, codex_bin.clone()], true), Some(codex_bin.join("codex.exe")));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let extras = default_program_dirs(Some(&dir), None, None);
        let non_exec = local_bin.join("claude");
        std::fs::write(&non_exec, b"not-runnable\n").unwrap();
        std::fs::set_permissions(&non_exec, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(find_program_with(Path::new("claude"), None, None, &extras), None, "non-executable file ignored on unix");
        let _ = std::fs::remove_file(&non_exec);
        let bin_file = local_bin.join("claude");
        let status = std::process::Command::new("sh")
            .args(["-c", "printf '#!/bin/sh\\n' > \"$1\" && chmod 755 \"$1\"", "_"])
            .arg(&bin_file)
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(find_program_with(Path::new("claude"), None, None, &extras), Some(bin_file));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

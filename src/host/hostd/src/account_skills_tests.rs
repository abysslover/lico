//! Unit tests for read-only global skills mirroring into account-isolated homes (`M34-P10`).

use super::*;
use std::process::Command;

struct SkillScratch(PathBuf);

impl SkillScratch {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("lico-acct-skills-{tag}-{}-{}", std::process::id(), lico_util::random::random_hex(6)));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for SkillScratch {
    fn drop(&mut self) {
        make_removable(&self.0);
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn write_skill(root: &Path, name: &str, body: &str) -> PathBuf {
    let dir = root.join(name);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("SKILL.md"), body).unwrap();
    dir
}

#[cfg(unix)]
fn mode_of(path: &Path) -> u32 {
    fs::symlink_metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn mirrors_global_skills_read_only_for_agy_claude_and_codex() {
    let scratch = SkillScratch::new("providers");
    let owner = scratch.0.join("owner_home");
    let agy_home = scratch.0.join("agy_home");
    let claude_home = scratch.0.join("claude_home");
    let claude_cfg = scratch.0.join("claude_cfg");
    let codex_home = scratch.0.join("codex_home");
    let codex_cfg = scratch.0.join("codex_cfg");
    for d in [&owner, &agy_home, &claude_home, &claude_cfg, &codex_home, &codex_cfg] {
        fs::create_dir_all(d).unwrap();
    }

    let ag_skill = write_skill(&owner.join(".agents/skills"), "shared-skill", "---\nname: shared-skill\ndescription: shared\n---\n# Shared\n");
    fs::create_dir_all(ag_skill.join("references")).unwrap();
    fs::write(ag_skill.join("references/guide.md"), "reference text\n").unwrap();
    fs::create_dir_all(ag_skill.join("scripts")).unwrap();
    lico_testkit::stand_in(&ag_skill.join("scripts/helper.sh"), "#!/bin/sh\necho ok\n");

    write_skill(&owner.join(".gemini/config/skills"), "gconf-skill", "---\nname: gconf-skill\ndescription: gconf\n---\n");
    write_skill(&owner.join(".gemini/antigravity-cli/skills"), "agcli-skill", "---\nname: agcli-skill\ndescription: agcli\n---\n");
    write_skill(&owner.join(".gemini/skills"), "gemini-skill", "---\nname: gemini-skill\ndescription: gemini\n---\n");
    write_skill(&owner.join(".claude/skills"), "claude-skill", "---\nname: claude-skill\ndescription: claude\n---\n");
    write_skill(&owner.join(".codex/skills"), "codex-skill", "---\nname: codex-skill\ndescription: codex\n---\n");

    // Pre-existing Codex system skill must stay untouched
    let codex_sys = codex_cfg.join("skills/.system/builtin-one");
    fs::create_dir_all(&codex_sys).unwrap();
    fs::write(codex_sys.join("SKILL.md"), "system skill").unwrap();

    sync_account_from(&owner, None, None, &agy_home, &agy_home, "agy");
    sync_account_from(&owner, None, None, &claude_home, &claude_cfg, "claude");
    sync_account_from(&owner, None, None, &codex_home, &codex_cfg, "codex");

    // agy gets all empirically discovered roots
    for rel in [
        ".agents/skills/shared-skill",
        ".gemini/config/skills/gconf-skill",
        ".gemini/antigravity-cli/skills/agcli-skill",
        ".gemini/skills/gemini-skill",
    ] {
        let dir = agy_home.join(rel);
        assert!(dir.join("SKILL.md").is_file(), "missing {rel}/SKILL.md");
        assert!(dir.join(MANAGED_MARKER).is_file(), "missing {rel}/{MANAGED_MARKER}");
        #[cfg(unix)]
        {
            assert_eq!(mode_of(&dir), 0o500, "{rel} dir mode");
            assert_eq!(mode_of(&dir.join("SKILL.md")), 0o400, "{rel}/SKILL.md mode");
            assert_eq!(mode_of(&dir.join(MANAGED_MARKER)), 0o400, "{rel}/{MANAGED_MARKER} mode");
        }
    }
    #[cfg(unix)]
    {
        let shared = agy_home.join(".agents/skills/shared-skill");
        assert_eq!(mode_of(&shared.join("references")), 0o500);
        assert_eq!(mode_of(&shared.join("references/guide.md")), 0o400);
        assert_eq!(mode_of(&shared.join("scripts")), 0o500);
        assert_eq!(mode_of(&shared.join("scripts/helper.sh")), 0o500);
    }

    // claude gets provider_home/skills (CLAUDE_CONFIG_DIR/skills) and tilde parity roots
    assert!(claude_cfg.join("skills/claude-skill/SKILL.md").is_file());
    assert!(claude_cfg.join("skills/claude-skill").join(MANAGED_MARKER).is_file());
    assert!(claude_home.join(".claude/skills/claude-skill/SKILL.md").is_file());
    assert!(claude_home.join(".agents/skills/shared-skill/SKILL.md").is_file());

    // codex gets $HOME/.agents/skills AND $CODEX_HOME/skills, preserving .system
    assert!(codex_home.join(".agents/skills/shared-skill/SKILL.md").is_file());
    assert!(codex_cfg.join("skills/codex-skill/SKILL.md").is_file());
    assert_eq!(fs::read_to_string(codex_sys.join("SKILL.md")).unwrap(), "system skill");
}

#[test]
fn mirrored_skill_is_truly_read_only_and_real_home_is_untouched() {
    let scratch = SkillScratch::new("readonly");
    let owner = scratch.0.join("owner");
    let acct = scratch.0.join("acct");
    fs::create_dir_all(&owner).unwrap();
    fs::create_dir_all(&acct).unwrap();

    let original_text = "---\nname: locked\ndescription: immutable\n---\noriginal content\n";
    let src_dir = write_skill(&owner.join(".agents/skills"), "locked", original_text);

    sync_account_from(&owner, None, None, &acct, &acct, "agy");

    let dst_dir = acct.join(".agents/skills/locked");
    let dst_md = dst_dir.join("SKILL.md");
    assert_eq!(fs::read_to_string(&dst_md).unwrap(), original_text);

    // Modifying mirrored SKILL.md must fail with permission error
    let write_err = OpenOptions::new().write(true).open(&dst_md).unwrap_err();
    assert_eq!(write_err.kind(), io::ErrorKind::PermissionDenied, "expected PermissionDenied, got {write_err:?}");

    #[cfg(unix)]
    {
        // Creating a new file or deleting SKILL.md inside the 0o500 skill directory must also fail
        let create_err = fs::write(dst_dir.join("tamper.txt"), b"nope").unwrap_err();
        assert_eq!(create_err.kind(), io::ErrorKind::PermissionDenied);
        let remove_err = fs::remove_file(&dst_md).unwrap_err();
        assert_eq!(remove_err.kind(), io::ErrorKind::PermissionDenied);
    }

    // Real owner home skill is completely untouched
    assert_eq!(fs::read_to_string(src_dir.join("SKILL.md")).unwrap(), original_text);
    assert!(!src_dir.join(MANAGED_MARKER).exists());
}

#[cfg(unix)]
#[test]
fn mirrored_executable_script_runs_and_tilde_expands_to_isolated_home() {
    let scratch = SkillScratch::new("exec_tilde");
    let owner = scratch.0.join("owner");
    let acct = scratch.0.join("acct");
    fs::create_dir_all(&owner).unwrap();
    fs::create_dir_all(&acct).unwrap();

    let src_dir = write_skill(&owner.join(".agents/skills"), "runner", "---\nname: runner\ndescription: runs script\n---\n");
    fs::create_dir_all(src_dir.join("references")).unwrap();
    fs::write(src_dir.join("references/note.txt"), "hello-ref").unwrap();
    fs::create_dir_all(src_dir.join("scripts")).unwrap();
    lico_testkit::stand_in(
        &src_dir.join("scripts/run.sh"),
        "#!/bin/sh\nset -eu\nprintf 'HOME=%s|REF=%s' \"$HOME\" \"$(cat ~/.agents/skills/runner/references/note.txt)\"\nif (printf 'bad' >> ~/.agents/skills/runner/SKILL.md) 2>/dev/null; then\n  echo '|MUTATED'\n  exit 9\nfi\nprintf '|RO_OK'\n",
    );

    sync_account_from(&owner, None, None, &acct, &acct, "agy");

    let mirrored_script = acct.join(".agents/skills/runner/scripts/run.sh");
    assert_eq!(mode_of(&mirrored_script), 0o500);

    // Execute directly AND via shell tilde expansion with isolated HOME
    let direct = Command::new(&mirrored_script).env("HOME", &acct).output().unwrap();
    assert!(direct.status.success(), "direct stderr: {}", String::from_utf8_lossy(&direct.stderr));
    let expected = format!("HOME={}|REF=hello-ref|RO_OK", acct.display());
    assert_eq!(String::from_utf8_lossy(&direct.stdout), expected);

    let via_tilde = Command::new("/bin/sh")
        .args(["-c", "~/.agents/skills/runner/scripts/run.sh"])
        .env("HOME", &acct)
        .output()
        .unwrap();
    assert!(via_tilde.status.success(), "tilde stderr: {}", String::from_utf8_lossy(&via_tilde.stderr));
    assert_eq!(String::from_utf8_lossy(&via_tilde.stdout), expected);
}

#[test]
fn preserves_existing_non_managed_user_skill_in_account_home() {
    let scratch = SkillScratch::new("user_authored");
    let owner = scratch.0.join("owner");
    let acct = scratch.0.join("acct");
    fs::create_dir_all(&owner).unwrap();
    fs::create_dir_all(&acct).unwrap();

    write_skill(&owner.join(".agents/skills"), "custom", "owner version\n");
    write_skill(&owner.join(".agents/skills"), "global-only", "global version\n");

    // Pre-existing user-authored skill in account home (no .lico-managed marker)
    let acct_custom = write_skill(&acct.join(".agents/skills"), "custom", "account local custom\n");

    sync_account_from(&owner, None, None, &acct, &acct, "agy");

    assert_eq!(fs::read_to_string(acct_custom.join("SKILL.md")).unwrap(), "account local custom\n");
    assert!(!acct_custom.join(MANAGED_MARKER).exists());
    assert_eq!(fs::read_to_string(acct.join(".agents/skills/global-only/SKILL.md")).unwrap(), "global version\n");

    // Deleting owner's skill of the same name must NOT delete the non-managed account skill
    fs::remove_dir_all(owner.join(".agents/skills/custom")).unwrap();
    sync_account_from(&owner, None, None, &acct, &acct, "agy");
    assert_eq!(fs::read_to_string(acct_custom.join("SKILL.md")).unwrap(), "account local custom\n");
}

#[test]
fn refresh_picks_up_updates_additions_and_removes_deleted_managed_skills() {
    let scratch = SkillScratch::new("refresh");
    let owner = scratch.0.join("owner");
    let acct = scratch.0.join("acct");
    fs::create_dir_all(&owner).unwrap();
    fs::create_dir_all(&acct).unwrap();

    write_skill(&owner.join(".agents/skills"), "alpha", "v1\n");
    write_skill(&owner.join(".agents/skills"), "beta", "will be removed\n");
    let local_only = write_skill(&acct.join(".agents/skills"), "local-only", "stay forever\n");

    sync_account_from(&owner, None, None, &acct, &acct, "agy");
    assert_eq!(fs::read_to_string(acct.join(".agents/skills/alpha/SKILL.md")).unwrap(), "v1\n");
    assert!(acct.join(".agents/skills/beta/SKILL.md").is_file());

    // Mutate owner skills: update alpha, delete beta, add gamma
    fs::write(owner.join(".agents/skills/alpha/SKILL.md"), "v2-updated\n").unwrap();
    fs::remove_dir_all(owner.join(".agents/skills/beta")).unwrap();
    write_skill(&owner.join(".agents/skills"), "gamma", "brand new\n");

    sync_account_from(&owner, None, None, &acct, &acct, "agy");

    assert_eq!(fs::read_to_string(acct.join(".agents/skills/alpha/SKILL.md")).unwrap(), "v2-updated\n");
    assert!(!acct.join(".agents/skills/beta").exists(), "deleted owner skill must be pruned");
    assert_eq!(fs::read_to_string(acct.join(".agents/skills/gamma/SKILL.md")).unwrap(), "brand new\n");
    assert_eq!(fs::read_to_string(local_only.join("SKILL.md")).unwrap(), "stay forever\n");

    // Removing the entire owner skills directory prunes remaining managed copies cleanly
    fs::remove_dir_all(owner.join(".agents/skills")).unwrap();
    sync_account_from(&owner, None, None, &acct, &acct, "agy");
    assert!(!acct.join(".agents/skills/alpha").exists());
    assert!(!acct.join(".agents/skills/gamma").exists());
    assert!(local_only.join("SKILL.md").is_file());
}

#[test]
fn skips_symlinks_oversized_and_secret_shaped_files_and_refuses_target_symlink_escape() {
    let scratch = SkillScratch::new("filtering");
    let owner = scratch.0.join("owner");
    let acct = scratch.0.join("acct");
    let outside = scratch.0.join("outside");
    let victim = scratch.0.join("victim");
    for d in [&owner, &acct, &outside, &victim] {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(outside.join("secret.txt"), "top-secret").unwrap();

    let src = write_skill(&owner.join(".agents/skills"), "filtered", "---\nname: filtered\ndescription: test\n---\n");
    fs::create_dir_all(src.join("scripts")).unwrap();
    fs::write(src.join("scripts/tokenize.py"), "print('safe')\n").unwrap();
    // Secret-shaped files that must be skipped
    for bad in [".env", ".env.local", "server.key", "cert.pem", "credentials.json", "tokens.yaml", "client_secret.json", "auth.json", "id_ed25519"] {
        fs::write(src.join(bad), "sensitive").unwrap();
    }
    // Oversized file exceeding MAX_FILE_BYTES
    fs::write(src.join("giant.bin"), vec![b'x'; (MAX_FILE_BYTES as usize) + 64]).unwrap();
    // Ignored VCS dir
    fs::create_dir_all(src.join(".git")).unwrap();
    fs::write(src.join(".git/config"), "git-config").unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(outside.join("secret.txt"), src.join("link.md")).unwrap();
        symlink(&outside, src.join("linkdir")).unwrap();
        let linked_target = scratch.0.join("external_skill");
        fs::create_dir_all(&linked_target).unwrap();
        fs::write(linked_target.join("SKILL.md"), "linked skill").unwrap();
        symlink(&linked_target, owner.join(".agents/skills/linked-skill")).unwrap();

        // Plant a symlink inside account home targeting victim dir
        write_skill(&owner.join(".gemini/config/skills"), "gconf", "gconf body\n");
        fs::create_dir_all(acct.join(".gemini")).unwrap();
        symlink(&victim, acct.join(".gemini/config")).unwrap();
    }

    sync_account_from(&owner, None, None, &acct, &acct, "agy");

    let dst = acct.join(".agents/skills/filtered");
    assert!(dst.join("SKILL.md").is_file());
    assert!(dst.join("scripts/tokenize.py").is_file(), "non-secret tokenize.py must be copied");
    assert!(!dst.join("giant.bin").exists(), "oversized file must be skipped");
    assert!(!dst.join(".git").exists(), ".git directory must be skipped");
    for bad in [".env", ".env.local", "server.key", "cert.pem", "credentials.json", "tokens.yaml", "client_secret.json", "auth.json", "id_ed25519"] {
        assert!(!dst.join(bad).exists(), "secret-shaped file {bad} must be skipped");
    }

    #[cfg(unix)]
    {
        assert!(!dst.join("link.md").exists(), "symlinked file must be skipped");
        assert!(!dst.join("linkdir").exists(), "symlinked dir must be skipped");
        assert!(!acct.join(".agents/skills/linked-skill").exists(), "symlinked skill dir must be skipped");
        assert!(!victim.join("skills").exists(), "symlinked target ancestor must never be followed");
    }
}

#[test]
fn does_not_create_empty_skill_dirs_when_owner_has_no_skills_and_accounts_remove_cleans_readonly_mirrors() {
    let scratch = SkillScratch::new("empty_and_remove");
    let owner = scratch.0.join("empty_owner");
    let accounts_dir = scratch.0.join("accounts");
    fs::create_dir_all(&owner).unwrap();

    let mut accounts = crate::accounts::Accounts::load(&accounts_dir).unwrap();
    let made = accounts.create("agy", "Clean").unwrap();
    let homes = accounts.homes(&made.id).unwrap();

    // Syncing from an empty owner home creates no empty skill directories
    sync_account_from(&owner, None, None, &homes.home, &homes.provider_home, "agy");
    assert!(!homes.home.join(".gemini/config/skills").exists());

    // Now mirror a real read-only skill into the account home and remove the account
    write_skill(&owner.join(".agents/skills"), "to-delete", "---\nname: to-delete\ndescription: x\n---\n");
    sync_account_from(&owner, None, None, &homes.home, &homes.provider_home, "agy");
    assert!(homes.home.join(".agents/skills/to-delete/SKILL.md").is_file());

    accounts.remove(&made.id, false).unwrap();
    assert!(!accounts_dir.join(&made.id).exists(), "account removal must delete read-only mirrored skills cleanly");
}

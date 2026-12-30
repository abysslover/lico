use super::*;

#[test]
fn budget_resolves_per_target_threads_and_job_limits_with_package_fallback() {
    let budget = Budget::parse(
        "default_s = 15\ncold_run_s = 180\npeak_rss_mib = 4096\nbuild_peak_rss_mib = 3072\njob_s = 300\nbuild_jobs = 4\n[jobs]\nlico-stage = 900\nstage_window = 450\n[threads]\nlico-stage = 16\nstage_fast = 16\nstage_talks = 12\nstage_window = 8\n",
    )
    .unwrap();
    assert_eq!(budget.threads_for("lico-stage", "stage_window"), Some(8));
    assert_eq!(budget.threads_for("lico-stage", "stage_talks"), Some(12));
    assert_eq!(budget.threads_for("lico-stage", "stage_fast"), Some(16));
    assert_eq!(budget.threads_for("lico-stage", "other"), Some(16));
    assert_eq!(budget.threads_for("lico-other", "other"), None);
    assert_eq!(budget.job_limit_for("lico-stage", "stage_window"), 450);
    assert_eq!(budget.job_limit_for("lico-stage", "stage_fast"), 900);
    assert_eq!(budget.job_limit_for("lico-other", "other"), 300);
}

#[test]
fn a_warning_is_seen_and_the_line_that_counts_them_is_not_one() {
    let said = "   Compiling a\nwarning: unused variable: `x`\n  --> a.rs:1\nwarning: `a` (lib) generated 1 warning\n";
    assert_eq!(warnings(said), ["warning: unused variable: `x`"]);
    assert!(warnings("    Finished `gate` profile\n").is_empty());
}

#[test]
fn the_linker_is_named_only_where_it_is_and_only_once() {
    let folder = runner::JobTmpDir::create(&std::env::temp_dir()).unwrap();
    let place = folder.path().join("lib/rustlib/x/bin/gcc-ld");
    std::fs::create_dir_all(&place).unwrap();
    let (says, root) = ("rustc 1\nhost: x\n", folder.path().to_str().unwrap());
    assert_eq!(linker(says, root, "-g"), "-g", "no lld in the toolchain");
    std::fs::write(place.join("ld.lld"), "").unwrap();
    let named = linker(says, root, "");
    assert_eq!(named, format!("-C link-arg=-B{} -C link-arg=-fuse-ld=lld", place.display()));
    assert_eq!(linker(says, root, &named), named);
    assert_eq!(linker("", root, ""), "");
}

#[test]
fn home_of_its_own_prefers_private_cargo_home_over_env_and_home() {
    let folder = runner::JobTmpDir::create(&std::env::temp_dir()).unwrap();
    let home = folder.path().join("h");
    let private_cargo = folder.path().join("private/cargo-home");
    std::fs::create_dir_all(&private_cargo).unwrap();
    let mut cmd = Command::new("true");
    home_of_its_own(folder.path(), &mut cmd, &home).unwrap();
    let envs: BTreeMap<_, _> = cmd.get_envs().filter_map(|(k, v)| Some((k.to_str()?.to_string(), v?.to_str()?.to_string()))).collect();
    assert_eq!(envs.get("CARGO_HOME").map(String::as_str), private_cargo.to_str());
    assert_eq!(envs.get("HOME").map(String::as_str), home.to_str());
}

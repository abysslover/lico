use super::*;

fn real_pkgs() -> Vec<String> {
    ["lico-host", "lico-gui", "lico-xtask", "lico-stage"].into_iter().map(str::to_string).collect()
}

#[test]
fn plan_changed_narrows_xtask_gui_hostd_stage_and_falls_back_on_shared() {
    let pkgs = real_pkgs();

    let xtask = plan_changed(&pkgs, &["tools/xtask/src/gate.rs".into()]);
    assert_eq!(xtask.packages, ["lico-xtask", "lico-stage"]);
    assert_eq!(xtask.stage_words, ["tree::"]);
    assert!(!xtask.need_program && !xtask.full_fallback);

    let gui = plan_changed(&pkgs, &["src/host/gui/src/gui/words_ui/sorts.rs".into()]);
    assert_eq!(gui.packages, ["lico-gui", "lico-stage"]);
    assert_eq!(gui.stage_words, ["tree::", "window::"]);
    assert!(gui.need_program && !gui.full_fallback);

    let hostd_talks = plan_changed(&pkgs, &["src/host/hostd/src/claude.rs".into()]);
    assert_eq!(hostd_talks.packages, ["lico-host", "lico-stage"]);
    assert_eq!(hostd_talks.stage_words, ["host::", "talks::", "tree::"]);
    assert!(hostd_talks.need_program && !hostd_talks.full_fallback);

    let stage_win = plan_changed(&pkgs, &["tests/stage/tests/all/window/chat.rs".into()]);
    assert_eq!(stage_win.packages, ["lico-stage"]);
    assert_eq!(stage_win.stage_words, ["tree::", "window::"]);
    assert!(stage_win.need_program && !stage_win.full_fallback);

    let manifest = plan_changed(&pkgs, &["Cargo.toml".into()]);
    assert_eq!(manifest.packages, pkgs);
    assert!(manifest.stage_words.is_empty() && manifest.need_program && manifest.full_fallback);

    let unmapped = plan_changed(&pkgs, &["components/core/src/lib.rs".into()]);
    assert_eq!(unmapped.packages, pkgs);
    assert!(unmapped.stage_words.is_empty() && unmapped.full_fallback);

    let chrome = plan_changed(&pkgs, &["src/host/hostd/src/account_chrome.rs".into()]);
    assert_eq!(chrome.packages, ["lico-host", "lico-stage"]);
    assert_eq!(chrome.stage_words, ["accounts::", "agy::", "host::", "tree::"]);
    assert!(chrome.need_program && !chrome.full_fallback);

    let chrome_watch = plan_changed(&pkgs, &["src/host/hostd/src/account_chrome_watch.rs".into()]);
    assert_eq!(chrome_watch.stage_words, ["accounts::", "agy::", "host::", "tree::"]);

    let account = plan_changed(&pkgs, &["src/host/hostd/src/account_rules.rs".into()]);
    assert_eq!(account.stage_words, ["accounts::", "host::", "tree::"]);

    let broadcast = plan_changed(&pkgs, &["src/host/hostd/src/broadcast.rs".into()]);
    assert_eq!(broadcast.packages, ["lico-host", "lico-stage"]);
    assert_eq!(broadcast.stage_words, ["host::broadcast", "tree::"]);
    assert!(broadcast.need_program && !broadcast.full_fallback);

    let fleet_quota = plan_changed(&pkgs, &["src/host/hostd/src/fleet_quota.rs".into()]);
    assert_eq!(fleet_quota.stage_words, ["host::fleet", "tools::", "tree::"]);

    let ipc_fleet = plan_changed(&pkgs, &["src/host/hostd/src/ipc/fleet.rs".into()]);
    assert_eq!(ipc_fleet.stage_words, ["host::fleet", "tools::", "tree::"]);

    let unmapped_hostd = plan_changed(&pkgs, &["src/host/hostd/src/something_new.rs".into()]);
    assert_eq!(unmapped_hostd.packages, ["lico-host", "lico-stage"]);
    assert!(unmapped_hostd.stage_words.is_empty() && unmapped_hostd.need_program && !unmapped_hostd.full_fallback);

    // Phase B target layout paths map identically to their source counterparts.
    let ext_xtask = plan_changed(&pkgs, &["tests/tools/xtask/unit/gate_tests.rs".into()]);
    assert_eq!(ext_xtask, xtask);

    let ext_gui = plan_changed(&pkgs, &["tests/host/gui/unit/words_ui/sorts.rs".into()]);
    assert_eq!(ext_gui, gui);

    let ext_hostd_talks = plan_changed(&pkgs, &["tests/host/hostd/unit/claude_tests.rs".into()]);
    assert_eq!(ext_hostd_talks, hostd_talks);

    let ext_hostd_broadcast = plan_changed(&pkgs, &["tests/host/hostd/unit/broadcast_tests.rs".into()]);
    assert_eq!(ext_hostd_broadcast, broadcast);

    let ext_hostd_fleet = plan_changed(&pkgs, &["tests/host/hostd/unit/ipc/fleet.rs".into()]);
    assert_eq!(ext_hostd_fleet, ipc_fleet);

    let ext_hostd_other = plan_changed(&pkgs, &["tests/host/hostd/integration.rs".into()]);
    assert_eq!(ext_hostd_other, unmapped_hostd);

    for (src, ext) in [
        ("components/gui-chat/src/lib.rs", "tests/components/gui-chat/contract.rs"),
        ("components/markdown/src/lib.rs", "tests/components/markdown/unit/parse_tests.rs"),
        ("components/cli/src/lib.rs", "tests/components/cli/contract.rs"),
        ("components/far/src/lib.rs", "tests/components/far/contract.rs"),
        ("components/ssh/src/lib.rs", "tests/components/ssh/contract.rs"),
        ("components/agy/src/lib.rs", "tests/components/agy/contract.rs"),
        ("components/agy-store/src/lib.rs", "tests/components/agy-store/contract.rs"),
        ("components/screen/src/lib.rs", "tests/components/screen/contract.rs"),
        ("components/screen-tools/src/lib.rs", "tests/components/screen-tools/contract.rs"),
        ("components/core/src/lib.rs", "tests/components/core/contract.rs"),
    ] {
        assert_eq!(plan_changed(&pkgs, &[ext.into()]), plan_changed(&pkgs, &[src.into()]), "{ext} vs {src}");
    }
}

//! Which build a person looks at: the title of the window, More > About Lico and the command say the same.

use lico_stage::{body, menus::MORE, Desk};
use serde_json::json;

fn hex(text: &str) -> bool {
    text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[test]
fn the_title_the_panel_about_lico_and_the_command_name_the_same_version_commit_and_build() {
    let desk = Desk::new();
    let window = desk.open();
    let title = window.title();
    let (version, commit) = title.strip_prefix("Lico ").and_then(|t| t.strip_suffix(')')).and_then(|t| t.split_once(" (commit ")).unwrap_or_else(|| panic!("{title:?}"));
    let short = commit.strip_suffix("-dirty").unwrap_or(commit);
    assert!(!version.is_empty() && !version.contains(' ') && (commit == "unknown" || short.len() >= 7 && hex(short)), "{title:?}");
    // the host this window started is the build of the window
    let build = desk.conn().ok(json!({"op": "status"}))["build"].as_str().unwrap().to_string();
    assert!(build.len() == 16 && hex(&build), "{build}");
    let same = format!("{version} (commit {commit}, build {build})");
    window.key("alt+m");
    window.until(|u| u["menu"]["open"] == MORE);
    window.close_menu();
    window.menu_click(MORE, "About Lico");
    let about = window.titled("About Lico");
    assert!(body(&about).lines().any(|line| line == format!("Lico {same}")), "{about}");
    for form in ["version", "--version"] {
        let said = lico_stage::proc::run(&mut desk.command(&[form]), lico_stage::COMMAND);
        assert_eq!(String::from_utf8(said.stdout).unwrap().trim(), format!("lico {same}"));
    }
}

//! `M33-P54`: a tab whose name is longer than its place says the whole of it when the pointer is on it, and a press takes the box away.

use lico_stage::accounts::account;
use lico_stage::{centre, new_session, Desk, Programs};
use serde_json::{json, Value};

const NAME: &str = "Pri-Lico-Critique 대화 검색을 거의 실시간으로 만드는 일과 탭의 전체 이름을 보이는 일";

#[test]
fn the_pointer_on_a_tab_shows_its_whole_name_and_a_press_takes_it_away() {
    let desk = Desk::new();
    desk.host(0, &Programs::new().with(&desk.folder, "claude", &[]).args(&desk.folder));
    let mut conn = desk.conn();
    let own = account(&mut conn, "claude", "Main");
    let (long, _) = new_session(&mut conn, "claude", json!({"account": own, "mode": "auto", "name": NAME}));
    let (short, _) = new_session(&mut conn, "claude", json!({"account": own, "mode": "auto", "name": "Short"}));
    let w = desk.open();
    w.until(|u| u["tabs"]["items"].as_array().is_some_and(|tabs| tabs.len() == 2));
    let said = |u: &Value| u["tip"]["lines"].as_array().map(|lines| lines.iter().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>()).unwrap_or_default();

    let tab = w.tab(&long);
    assert!(!tab["label"].as_str().unwrap().contains("이름"), "the strip has no room for all of it: {tab}");
    w.point(centre(&tab["rect"]));
    let u = w.until(|u| u["tip"]["rect"].is_array());
    let lines = said(&u);
    let program = lines.iter().position(|l| l.starts_with("Context #0, Claude, Main")).unwrap_or_else(|| panic!("{lines:?}"));
    assert_eq!(lines[..program].join(" "), NAME);
    assert!(u["tip"]["rect"][1].as_f64().unwrap() >= tab["rect"][3].as_f64().unwrap(), "under the tab: {}", u["tip"]);
    if let Some(dir) = std::env::var_os("LICO_M25_SCREENS").filter(|v| !v.is_empty()).map(std::path::PathBuf::from) {
        std::fs::create_dir_all(&dir).unwrap();
        w.shot().png(&dir.join("tab_name.png"));
    }

    w.click(centre(&tab["rect"]));
    w.until(|u| u["selected"] == long && u["tip"]["rect"].is_null());
    w.point(centre(&w.tab(&short)["rect"]));
    w.until(|u| said(u).first().is_some_and(|l| l == "Short"));
}

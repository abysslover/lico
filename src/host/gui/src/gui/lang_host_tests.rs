use lico_gui_primitives::lang::Lang;
use serde_json::json;

use super::super::menu::{group_of, Cmd};
use super::super::scroll_oracle::app;
use super::label;

#[test]
fn the_line_of_the_menu_can_be_read_in_both_languages() {
    assert_eq!(label(Lang::English), "Language (언어): English");
    assert_eq!(label(Lang::Korean), "언어 (Language): 한국어");
    let a = app(1.0, false);
    let lines: Vec<String> = (0..5).flat_map(|menu| a.menu_entries(menu)).filter(|e| e.cmd == Cmd::CycleLanguage).map(|e| e.label).collect();
    assert_eq!((lines, group_of(Cmd::CycleLanguage)), (vec!["Language (언어): English".to_string()], Some("Settings")));
}

#[test]
fn a_press_changes_the_language_at_once_also_when_the_host_cannot_keep_it() {
    let mut a = app(1.0, false);
    a.run_cmd(Cmd::CycleLanguage);
    assert_eq!(a.ui.language, Lang::Korean);
    let flash = a.ui.flash.clone().unwrap();
    assert!(flash.starts_with("언어 (Language): 한국어") && flash.contains("not kept"), "{flash}");
    a.run_cmd(Cmd::CycleLanguage);
    assert_eq!(a.ui.language, Lang::English);
}

#[test]
fn the_language_is_the_one_the_host_keeps_and_a_change_paints_everything_again() {
    let mut a = app(1.0, false);
    for (said, lang) in [(json!({"language": "ko"}), Lang::Korean), (json!({}), Lang::English), (json!({"language": "ko"}), Lang::Korean), (json!({"language": "fr"}), Lang::English)] {
        a.sync_language(&said);
        assert_eq!(a.ui.language, lang, "{said}");
        assert!(a.ui.composed.is_none());
    }
}

#[test]
fn a_panel_is_said_in_the_language_but_not_the_text_of_a_file() {
    use super::super::panel::files_ui::{Explorer, FilePreview};
    use super::super::panel::Step;
    let mut a = app(1.0, false);
    a.panel_open(Step::Files);
    let body: Vec<String> = ["[<- Back to directory]   (Backspace or Esc)", "", "New session", "New session", "", "Page 1 / 1  (lines 1-2 of 2)", "", "Esc  back out"].map(String::from).to_vec();
    let _frame = lico_gui_primitives::lang::scoped(Lang::Korean);
    let list = a.panel_said(&body);
    assert_eq!((list[2].as_str(), list[5].as_str()), ("새 대화", "1/1쪽  (2줄 중 1~2)"));
    let mut files = Explorer::new(None, Vec::new(), "/work".into());
    files.preview = Some(FilePreview { path: "/work/a".into(), name: "a".into(), size: 2, binary: false, truncated: false, text: String::new(), written: true, shape: None, lines: Vec::new(), from: Vec::new(), cols: 0, top: 0 });
    a.ui.panel.as_mut().unwrap().files = Some(files);
    let shown = a.panel_said(&body);
    assert_eq!((shown[2].as_str(), shown[3].as_str(), &shown[5], &shown[7]), ("New session", "New session", &list[5], &list[7]), "the two lines of the file stay");
}

#[test]
fn every_line_of_the_menus_and_every_button_has_its_korean_words() {
    let mut a = app(1.0, false);
    let mut texts: Vec<String> = (0..5).flat_map(|menu| a.menu_entries(menu)).flat_map(|e| [Some(e.label), e.reason.map(String::from)]).flatten().collect();
    a.run_cmd(Cmd::ToggleSidebar);
    texts.extend((0..5).flat_map(|menu| a.menu_rows(menu)).map(|row| row.label));
    texts.extend(super::super::menu::TITLES.map(String::from));
    texts.extend(a.toolbar_entries().into_iter().map(|e| e.label));
    let _frame = lico_gui_primitives::lang::scoped(Lang::Korean);
    let left: Vec<&String> = texts.iter().filter(|text| !lico_gui_primitives::lang::say(text).chars().any(|c| ('가'..='힣').contains(&c))).collect();
    assert!(texts.len() > 60 && left.is_empty(), "{left:?} of {}", texts.len());
}

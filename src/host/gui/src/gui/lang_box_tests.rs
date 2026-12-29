use super::*;
use crate::gui::panel::Step;
use crate::gui::scroll_oracle::app;
use crate::gui::theme::Choice;
use winit::event::{DeviceId, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::keyboard::ModifiersState;

const W: usize = 1200;
const H: usize = 800;

fn frame(a: &mut App, width: usize) -> Vec<u32> {
    let mut buf = vec![0u32; width * H];
    assert!(a.compose(&mut buf, width, H, 0).is_some());
    buf
}

fn drawn(scale: f32, width: usize) -> App {
    let mut a = app(scale, false);
    frame(&mut a, width);
    a
}

fn opened(scale: f32) -> App {
    let mut a = drawn(scale, W);
    let r = a.ui.lang_box.rect.expect("the box is drawn");
    press(&mut a, r);
    frame(&mut a, W);
    assert!(a.lang_box_open());
    a
}

fn point(a: &mut App, r: Rect) {
    a.ui.mouse = (f64::from((r[0] + r[2]) * 0.5), f64::from((r[1] + r[3]) * 0.5));
    let at = winit::dpi::PhysicalPosition::new(a.ui.mouse.0, a.ui.mouse.1);
    assert!(a.ui_window_event(&WindowEvent::CursorMoved { device_id: DeviceId::dummy(), position: at }));
}

fn button(a: &mut App, button: MouseButton) -> bool {
    a.ui_window_event(&WindowEvent::MouseInput { device_id: DeviceId::dummy(), state: ElementState::Pressed, button })
}

fn press(a: &mut App, r: Rect) {
    point(a, r);
    assert!(button(a, MouseButton::Left));
}

fn box_of(a: &App, is: impl Fn(&Action) -> bool) -> Rect {
    a.ui.controls.hits.iter().rev().find(|h| is(&h.action)).expect("it is drawn").rect
}

fn key(a: &mut App, key: NamedKey) -> bool {
    a.lang_box_typed(&Key::Named(key), false)
}

fn wheel(a: &mut App) {
    assert!(a.ui_window_event(&WindowEvent::MouseWheel { device_id: DeviceId::dummy(), delta: MouseScrollDelta::LineDelta(0.0, 1.0), phase: TouchPhase::Moved }));
}

fn other(a: &App) -> usize {
    Lang::ALL.iter().position(|l| *l != a.ui.language).unwrap()
}

/// A host that answers one request and gives it back.
fn host(name: &str, reply: Value) -> (String, std::thread::JoinHandle<Value>) {
    use std::io::{BufRead, BufReader, Write};
    let dir = std::env::temp_dir().join(format!("lico-lang-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("h.sock");
    let listener = lico_os::unix::net::UnixListener::bind(&path).unwrap();
    let answers = move || {
        let (stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        (&stream).write_all(format!("{reply}\n").as_bytes()).unwrap();
        serde_json::from_str(&line).unwrap()
    };
    (path.to_string_lossy().into_owned(), std::thread::spawn(answers))
}

#[test]
fn the_box_stands_at_the_right_end_of_the_menu_row_with_the_whole_name_and_stays_there_in_every_language() {
    for scale in [1.0f32, 1.5, 2.0] {
        let mut a = drawn(scale, 2400);
        let menu = a.ui.menu_geom.titles[0];
        let mut places = Vec::new();
        for on in Lang::ALL {
            a.ui.language = on;
            frame(&mut a, 2400);
            let r = a.ui.lang_box.rect.unwrap();
            assert!(r[2] == 2400.0 - 6.0 * scale && r[1] >= 2.0 * scale && r[3] <= menu[3] - 2.0 * scale, "{r:?} at scale {scale}");
            assert_eq!(a.lang_box_json()["label"], on.name(), "in its own words, whatever the window speaks");
            let _names = lang::as_is();
            let wide = a.ui.controls.width(a.font_system.as_mut().unwrap(), on.name());
            assert!(r[0] + 7.0 * scale + wide < r[2] - 13.0 * scale, "{} ends before the arrow: {wide} in {r:?}", on.name());
            places.push(r);
        }
        assert!(places.windows(2).all(|p| p[0] == p[1]), "{places:?}");
    }
}

#[test]
fn a_narrow_row_has_the_short_name_and_then_none_and_a_title_is_never_covered() {
    for scale in [1.0f32, 2.0] {
        for on in Lang::ALL {
            let mut a = app(scale, false);
            a.ui.language = on;
            let (mut whole, mut short, mut none) = (0, 0, 0);
            for width in (0..80).map(|n| (300 + n * 12) * scale as usize) {
                frame(&mut a, width);
                let titles = a.ui.menu_geom.titles.last().unwrap()[2];
                match a.ui.lang_box.rect {
                    Some(r) => {
                        assert!(r[0] >= titles + 6.0 * scale && r[2] <= width as f32, "{r:?} against {titles} in {width}");
                        let label = a.lang_box_json()["label"].as_str().unwrap().to_string();
                        assert!(label == on.name() || label == on.short(), "{label}");
                        if a.ui.lang_box.short { short += 1 } else { whole += 1 }
                    }
                    None => {
                        assert!(!a.ui.controls.hits.iter().any(|h| h.action == Action::LanguageBox));
                        none += 1;
                    }
                }
            }
            assert!(whole > 0 && short > 0 && none > 0, "whole {whole}, short {short}, none {none} at scale {scale}");
        }
    }
    assert!(place(100.0, 300.0, 24.0, [60.0, 20.0], 1.0).is_some_and(|(r, short)| !short && r[0] == 208.0));
    assert!(place(204.0, 300.0, 24.0, [60.0, 20.0], 1.0).is_some_and(|(r, short)| short && r[0] == 248.0));
    assert!(place(243.0, 300.0, 24.0, [60.0, 20.0], 1.0).is_none());
}

#[test]
fn the_list_has_every_language_by_its_own_name_under_the_box_and_a_mark_at_the_one_that_is_on() {
    for scale in [1.0f32, 2.0] {
        for on in Lang::ALL {
            let mut a = drawn(scale, 2400);
            a.ui.language = on;
            assert!(a.lang_box_json()["items"].as_array().unwrap().is_empty() && a.lang_box_json()["open"] == false);
            a.lang_box_show();
            frame(&mut a, 2400);
            let (it, dump) = (&a.ui.lang_box, a.lang_box_json());
            let (r, list) = (it.rect.unwrap(), it.list.unwrap());
            assert!(list[2] == r[2] && list[1] >= r[3] && list[0] <= r[0] && list[3] <= H as f32, "{list:?} under {r:?}");
            assert!(it.items.iter().all(|i| i[0] >= list[0] && i[2] <= list[2] && i[1] >= list[1] && i[3] <= list[3]));
            let items = dump["items"].as_array().unwrap();
            assert_eq!(items.iter().map(|i| i["label"].as_str().unwrap()).collect::<Vec<_>>(), Lang::ALL.map(Lang::name));
            assert_eq!(items.iter().map(|i| i["on"] == true).collect::<Vec<_>>(), Lang::ALL.map(|l| l == on));
            assert_eq!(dump["selected"], Lang::ALL.iter().position(|l| *l == on).unwrap(), "the keys begin at the one that is on");
        }
    }
}

#[test]
fn a_language_that_is_chosen_is_there_at_once_and_the_host_keeps_it() {
    let mut a = opened(1.0);
    let to = other(&a);
    let (socket, host) = host("keeps", json!({"ok": 1, "settings": {"language": Lang::ALL[to].word()}}));
    a.socket = socket;
    let line = a.ui.lang_box.items[to];
    press(&mut a, line);
    assert_eq!(host.join().unwrap(), json!({"op": "settings.set", "language": Lang::ALL[to].word()}));
    assert_eq!((a.ui.language, a.lang_box_open()), (Lang::ALL[to], false));
    assert!(a.ui.flash.as_deref().is_some_and(|f| f.contains(Lang::ALL[to].name()) && !f.contains("not kept")), "{:?}", a.ui.flash);
}

#[test]
fn a_host_that_does_not_answer_leaves_the_choice_and_the_window_says_that_it_was_not_kept() {
    let mut a = opened(1.0);
    let to = other(&a);
    let line = a.ui.lang_box.items[to];
    press(&mut a, line);
    assert_eq!((a.ui.language, a.lang_box_open()), (Lang::ALL[to], false));
    assert!(a.ui.flash.as_deref().is_some_and(|f| f.contains("not kept")), "{:?}", a.ui.flash);
}

#[test]
fn a_click_on_the_language_that_is_on_or_on_the_box_only_closes() {
    let mut a = opened(1.0);
    let on = a.ui.lang_box.items[a.ui.lang_box.open.unwrap()];
    press(&mut a, on);
    assert!(!a.lang_box_open() && a.ui.flash.is_none() && a.ui.language == Lang::default(), "the host was not asked: {:?}", a.ui.flash);
    let mut a = opened(1.0);
    let r = a.ui.lang_box.rect.unwrap();
    press(&mut a, r);
    assert!(!a.lang_box_open() && a.ui.flash.is_none());
}

#[test]
fn a_press_on_the_list_or_beside_it_reaches_nothing_below() {
    // the theme button is under the list, and the edge of the list belongs to no line of it
    let mut a = opened(1.0);
    let (theme, list) = (a.ui.toolbar_geom.rect_of("theme").unwrap(), a.ui.lang_box.list.unwrap());
    assert!(list[1] < theme[1] && list[0] < theme[2] && list[2] > theme[0], "{list:?} lies over {theme:?}");
    press(&mut a, [list[0], list[1], list[0] + 1.0, list[1] + 1.0]);
    assert_eq!((a.lang_box_open(), a.ui.theme.choice, a.ui.flash.take()), (false, Choice::Dark, None));

    let mut a = opened(1.0);
    let session = box_of(&a, |h| *h == Action::Toolbar("new_session"));
    press(&mut a, session);
    assert!(!a.lang_box_open() && a.ui.panel.is_none(), "a press elsewhere only closes the list");
    press(&mut a, session);
    assert!(a.ui.panel.is_some(), "the next one is the button's again");
}

#[test]
fn a_title_of_the_menu_opens_its_menu_instead_and_the_box_takes_the_place_of_an_open_menu() {
    let mut a = opened(1.0);
    let title = a.ui.menu_geom.titles[2];
    press(&mut a, title);
    assert_eq!((a.lang_box_open(), a.ui.menu_open), (false, Some(2)));
    frame(&mut a, W);
    let r = a.ui.lang_box.rect.unwrap();
    press(&mut a, r);
    assert_eq!((a.lang_box_open(), a.ui.menu_open), (true, None));
}

#[test]
fn a_panel_a_change_of_size_and_another_button_of_the_mouse_close_it() {
    let mut a = opened(1.0);
    a.panel_open(Step::Accounts);
    assert!(!a.lang_box_open(), "a panel came up");
    let mut a = opened(1.0);
    a.ui_window_event(&WindowEvent::Resized(winit::dpi::PhysicalSize::new(900, 700)));
    assert!(!a.lang_box_open(), "the window has another size");
    for other in [MouseButton::Right, MouseButton::Middle, MouseButton::Back] {
        let mut a = opened(1.0);
        assert!(button(&mut a, other) && !a.lang_box_open(), "{other:?}");
        assert!(a.ui.chatmenu.is_none() && a.ui.sidebar.dirmenu.is_none(), "and open nothing else");
    }
    let mut a = opened(1.0);
    frame(&mut a, 300);
    assert!(!a.lang_box_open(), "a row without the box has no list");
}

#[test]
fn the_keys_move_and_choose_and_what_is_typed_is_not_written_behind_the_list() {
    let mut a = opened(1.0);
    let last = Lang::ALL.len() - 1;
    assert!(key(&mut a, NamedKey::ArrowUp) && a.ui.lang_box.open == Some(0), "it stops at the ends");
    for _ in 0..=last {
        assert!(key(&mut a, NamedKey::ArrowDown));
    }
    assert_eq!(a.ui.lang_box.open, Some(last));
    assert!(a.lang_box_typed(&Key::Character("x".into()), false) && key(&mut a, NamedKey::Tab) && a.lang_box_open(), "every other key is the list's");
    assert!(key(&mut a, NamedKey::Enter) && !a.lang_box_open());
    assert_eq!(a.ui.language, Lang::ALL[last]);
    assert!(!key(&mut a, NamedKey::Enter) && !key(&mut a, NamedKey::Escape), "a closed list takes no key");

    let mut a = opened(1.0);
    assert!(key(&mut a, NamedKey::ArrowDown) && key(&mut a, NamedKey::Escape));
    assert!(!a.lang_box_open() && a.ui.language == Lang::default() && a.ui.flash.is_none(), "Esc changes nothing");
}

#[test]
fn a_key_that_is_for_the_window_closes_the_list_and_goes_on() {
    let mut a = opened(1.0);
    assert!(!key(&mut a, NamedKey::F10) && !a.lang_box_open());
    for (mods, letter) in [(ModifiersState::ALT, "f"), (ModifiersState::CONTROL, "q")] {
        let mut a = opened(1.0);
        a.ui.mods = mods;
        assert!(key(&mut a, NamedKey::Alt) && a.lang_box_open(), "the modifier by itself is nothing yet");
        assert!(!a.lang_box_typed(&Key::Character(letter.into()), false) && !a.lang_box_open(), "{letter}");
    }
}

#[test]
fn over_a_panel_it_changes_the_language_and_the_panel_the_draft_and_the_place_stay() {
    let mut a = drawn(1.0, W);
    a.ed.put("my draft");
    a.panel_open(Step::Rename);
    a.ed.put("a new name");
    a.ui.scroll = 3;
    frame(&mut a, W);
    let r = a.ui.lang_box.rect.unwrap();
    press(&mut a, r);
    frame(&mut a, W);
    let to = other(&a);
    let line = a.ui.lang_box.items[to];
    press(&mut a, line);
    assert_eq!((a.ui.language, a.ui.scroll, a.ed.text()), (Lang::ALL[to], 3, "a new name"));
    assert!(a.ui.panel.as_ref().is_some_and(|p| p.step == Step::Rename));
    a.panel_close();
    assert_eq!(a.ed.text(), "my draft");
}

#[test]
fn the_pointer_lights_the_box_once_and_what_the_list_covers_stays_dark() {
    let mut a = drawn(1.0, W);
    let r = a.ui.lang_box.rect.unwrap();
    let away = frame(&mut a, W);
    a.ui.mouse = (f64::from(r[0] + 3.0), f64::from(r[1] + 3.0));
    assert!(a.lang_box_hover_moved() && !a.lang_box_hover_moved(), "drawn again only when it changes");
    assert_ne!(away, frame(&mut a, W));
    a.dirty = false;
    assert!(!a.ui_window_event(&WindowEvent::CursorLeft { device_id: DeviceId::dummy() }) && a.dirty && !a.lang_box_left(), "the pointer left the window over it");
    assert!(away == frame(&mut a, W), "every pixel is what it was");

    let mut a = opened(1.0);
    let theme = a.ui.toolbar_geom.rect_of("theme").unwrap();
    let line = *a.ui.lang_box.items.iter().find(|i| i[1] < theme[3] && i[3] > theme[1] && i[2] > theme[0]).expect("a line lies over the theme button");
    point(&mut a, [theme[0], line[1].max(theme[1]), theme[2], line[3].min(theme[3])]);
    assert_eq!((a.ui.toolbar_geom.hover, a.lang_box_json()["hover"].clone()), (None, json!(false)));
    assert!(a.ui.lang_box.open.is_some_and(|at| a.ui.lang_box.items[at] == line), "the line under the pointer is the one that is lit");
    frame(&mut a, W);
    assert!(a.hover_tip_json()["rect"].is_null(), "and no box of words comes up: {}", a.hover_tip_json());
}

#[test]
fn the_words_at_the_box_name_it_in_both_languages_and_are_not_over_the_open_list() {
    for (on, first) in [(Lang::English, "Language of the window (언어)"), (Lang::Korean, "화면 언어 (Language)")] {
        let mut a = drawn(1.0, W);
        a.ui.language = on;
        let r = a.ui.lang_box.rect.unwrap();
        point(&mut a, r);
        frame(&mut a, W);
        assert_eq!(a.hover_tip_json()["lines"][0], first);
        assert!(button(&mut a, MouseButton::Left) && a.lang_box_open());
        frame(&mut a, W);
        assert!(a.hover_tip_json()["rect"].is_null());
    }
}

#[test]
fn the_key_that_closed_the_list_stays_its_own_until_it_is_pressed_again() {
    for by in [NamedKey::Enter, NamedKey::Space, NamedKey::Escape] {
        let mut a = opened(1.0);
        assert!(key(&mut a, NamedKey::ArrowDown) && key(&mut a, by) && !a.lang_box_open());
        for _ in 0..3 {
            assert!(a.lang_box_typed(&Key::Named(by), true), "{by:?} that is held sends nothing and closes nothing behind the list");
        }
        assert!(!a.lang_box_typed(&Key::Named(NamedKey::Backspace), true), "the repeats of another key are not the list's");
        assert!(!key(&mut a, by) && !a.lang_box_typed(&Key::Named(by), true), "the next press of {by:?} is the window's, and so are its repeats");
    }
}

#[test]
fn the_second_press_of_a_double_click_on_a_language_reaches_nothing_below() {
    let mut a = opened(1.0);
    let (to, before) = (other(&a), (a.ui.theme.choice, a.ui.chat_detail));
    let line = a.ui.lang_box.items[to];
    let below = |id: &str| a.ui.toolbar_geom.rect_of(id).map(|r| [r[0].max(line[0]), r[1].max(line[1]), r[2].min(line[2]), r[3].min(line[3])]).filter(|r| r[0] < r[2] && r[1] < r[3]);
    let spot = below("chat_verbosity").or_else(|| below("theme")).expect("a button lies under the line");
    press(&mut a, spot);
    assert_eq!((a.ui.language, a.lang_box_open()), (Lang::ALL[to], false));
    frame(&mut a, W);
    press(&mut a, spot);
    assert_eq!((a.ui.theme.choice, a.ui.chat_detail, a.lang_box_open()), (before.0, before.1, false), "it belongs to the choice");
    let (at, line) = a.ui.lang_box.chosen.unwrap();
    a.ui.lang_box.chosen = Some((at.checked_sub(lico_gui_filelist::DOUBLE * 2).unwrap(), line));
    press(&mut a, spot);
    assert_ne!((a.ui.theme.choice, a.ui.chat_detail), before, "a later press is the button's again");
}

#[test]
fn a_press_that_is_not_the_second_one_of_the_choice_is_the_buttons_however_soon_it_comes() {
    let below = |a: &App| a.ui.toolbar_geom.rect_of("theme").expect("the button is there");
    for again in [false, true] {
        let mut a = opened(1.0);
        let (to, before) = (other(&a), a.ui.theme.choice);
        let line = a.ui.lang_box.items[to];
        let r = below(&a);
        let spot = [r[0].max(line[0]), r[1].max(line[1]), r[2].min(line[2]), r[3].min(line[3])];
        assert!(spot[0] < spot[2] && spot[1] < spot[3], "the button lies under the line: {r:?} {line:?}");
        if again {
            // chosen right over the button, then the list is opened and closed once more
            press(&mut a, spot);
            frame(&mut a, W);
            let r = a.ui.lang_box.rect.unwrap();
            press(&mut a, r);
            assert!(a.lang_box_open() && key(&mut a, NamedKey::Escape));
        } else {
            // chosen at the other end of the line, then the pointer goes on to the button
            press(&mut a, [line[2] - 4.0, line[1], line[2], line[3]]);
        }
        assert_eq!((a.ui.language, a.lang_box_open(), a.ui.theme.choice), (Lang::ALL[to], false, before));
        frame(&mut a, W);
        press(&mut a, spot);
        assert_ne!(a.ui.theme.choice, before, "opened again: {again}");
    }
}

#[test]
fn what_the_input_method_writes_closes_the_list_and_the_end_of_an_older_syllable_does_not() {
    let preedit = |text: &str| Ime::Preedit(text.into(), None);
    for typed in [preedit("하"), Ime::Commit("한글".into())] {
        let mut a = opened(1.0);
        a.lang_box_ime(&Ime::Enabled);
        a.lang_box_ime(&preedit(""));
        assert!(a.lang_box_open());
        a.lang_box_ime(&typed);
        assert!(!a.lang_box_open() && a.ui.language == Lang::default(), "{typed:?} is seen in the input line");
    }
    let mut a = drawn(1.0, W);
    a.preedit = "한".into();
    let r = a.ui.lang_box.rect.unwrap();
    press(&mut a, r);
    a.lang_box_ime(&preedit(""));
    a.lang_box_ime(&Ime::Commit("한".into()));
    assert!(a.lang_box_open(), "the syllable that was begun before ends with the first key, which is for the list");
    a.preedit.clear();
    a.lang_box_ime(&Ime::Commit("글".into()));
    assert!(!a.lang_box_open());
}

#[test]
fn a_question_that_an_agent_asks_waits_until_the_list_is_closed() {
    let mut a = opened(1.0);
    let (socket, host) = host("asks", json!({"ok": 1, "card": 3, "title": "Which engine?", "state": "open", "asker": "s1", "created_at": 1_000_000, "body": "why", "options": [{"id": "A", "text": "ARM64 first"}], "recommendation": "A"}));
    a.socket = socket;
    let open = json!([{"dir": "/work/a", "card": 3}]);
    a.questions_sync(&open);
    assert!(a.ui.panel.is_none() && a.lang_box_open() && a.ui.questions.shown.is_empty(), "it would take the keys that are meant for the list");
    assert!(key(&mut a, NamedKey::Escape));
    a.questions_sync(&open);
    assert!(a.ui.panel.as_ref().is_some_and(|p| p.step == Step::Dashboard), "and is there once the list is closed");
    assert_eq!(host.join().unwrap(), json!({"op": "decision.get", "dir": "/work/a", "card": 3}));
}

#[test]
fn the_wheel_over_the_list_turns_nothing_below_it() {
    let mut a = drawn(1.0, W);
    for n in 0..200 {
        a.push_line(n, format!("line {n}"));
    }
    a.lang_box_show();
    frame(&mut a, W);
    let (line, before) = (a.ui.lang_box.items[0], a.ui.scroll);
    point(&mut a, line);
    wheel(&mut a);
    assert_eq!((a.ui.scroll, a.lang_box_open()), (before, true));
    a.lang_box_close();
    assert!(!a.lang_box_covers(line[0] + 1.0, line[1] + 1.0), "a list that was closed covers nothing, also before the next frame");
    wheel(&mut a);
    assert_ne!(a.ui.scroll, before, "the same turn at the same place without the list");
}

#[test]
fn a_window_without_the_bar_has_no_box() {
    let mut a = app(1.0, false);
    a.ui.menu = false;
    frame(&mut a, W);
    assert!(a.lang_box_json()["rect"].is_null());
}

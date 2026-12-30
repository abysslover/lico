//! Tests of the names in a decision card (M33-P02).
use super::*;
use super::super::super::super::dashboard_ui::{CardView, Dashboard};
use serde_json::json;

fn card(body: &str) -> CardView {
    CardView::from_json(&json!({"card": 3, "title": "Which picture?", "state": "open", "asker": "s1", "created_at": 1_000_000, "body": body,
        "options": [{"id": "A", "text": "the first", "pro": "as in notes.md"}, {"id": "B", "text": "the second"}], "recommendation": "A. it is measured"}))
    .expect("a card")
}

fn looked_up(body: &str, rows: &[&str]) -> Vec<(String, Vec<(usize, usize, usize)>)> {
    let targets = targets(&card(body).texts());
    let mut found: Vec<_> = places(rows, &targets).into_iter().map(|(i, pieces)| (targets[i].0.clone(), pieces)).collect();
    found.sort_by_key(|f| f.1[0]);
    found
}

#[test]
fn a_name_that_takes_several_rows_is_one_name_and_a_longer_one_is_not_taken_for_it() {
    let found = looked_up("See /a/long/way/to.png now.\n/a/long/way/to.png.old and `my notes/x y.md`, http://h.org/a.html", &["  See", "  /a/long/w", "  ay/to.png now.", "  /a/long/way/to.png.old and `my", "  notes/x y.md`, http://h.org/a.html"]);
    assert_eq!(
        found,
        [
            ("/a/long/way/to.png".to_string(), vec![(1, 2, 11), (2, 2, 11)]),
            ("/a/long/way/to.png.old".to_string(), vec![(3, 2, 24)]),
            ("mynotes/xy.md".to_string(), vec![(3, 30, 32), (4, 2, 14)]),
            ("http://h.org/a.html".to_string(), vec![(4, 17, 36)]),
        ]
    );
}

#[test]
fn the_same_name_said_twice_is_a_link_in_both_places() {
    assert_eq!(looked_up("a.png is like a.png", &["  a.png is like a.png"]).len(), 2);
    assert!(looked_up("nothing to see", &["  nothing to see"]).is_empty());
}

/// A question with a long path of a picture over a conversation, drawn once.
fn scene(solo: bool) -> (App, Vec<u32>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("lico_cardlink_{}", lico_util::random::random_hex(6)));
    let deep = dir.join("a_folder_with_a_long_name_for_the_pictures_of_this_test/and_one_more_with_a_long_name_below_it/and_a_third");
    std::fs::create_dir_all(&deep).expect("a folder");
    let picture = deep.join("fast_bringB_622.png");
    std::fs::write(&picture, "x").expect("a file");
    std::fs::write(dir.join("notes.md"), "x").expect("a file");
    let mut a = super::super::super::super::scroll_oracle::app(1.0, false);
    a.panel_open(super::super::super::super::panel::Step::Dashboard);
    let cards = vec![card(&format!("Look at this one:\n{}\nand say.", picture.display()))];
    a.ui.panel.as_mut().expect("a panel").dashboard = Some(Dashboard { dir: dir.to_string_lossy().into_owned(), cards, expanded: Some(3), solo, ..Dashboard::default() });
    let mut buf = vec![0u32; 1200 * 900];
    for _ in 0..2 {
        assert!(a.compose(&mut buf, 1200, 900, 0).is_some()); // (the first frame says how many columns there are)
    }
    (a, buf, picture)
}

fn middle(r: &Rect) -> (f64, f64) {
    (f64::from(r[0] + r[2]) / 2.0, f64::from(r[1] + r[3]) / 2.0)
}

#[test]
fn every_row_of_the_path_of_a_picture_is_the_picture_and_a_press_opens_its_menu() {
    for solo in [true, false] {
        let (mut a, mut buf, picture) = scene(solo);
        let spots = a.ui.links.card.clone().expect("the names of the card").spots;
        let spot = spots.iter().find(|s| matches!(&s.target, Target::Name(n) if n.path == picture.to_string_lossy())).expect("the picture is a name");
        assert!(spot.rects.len() > 1 && !spot.chooses, "the path takes more than one row: {spot:?}");
        for r in &spot.rects {
            a.ui.mouse = middle(r);
            a.file_link_moved();
            assert_eq!(a.ui.links.file(), Some(picture.as_path()), "solo {solo}");
        }
        assert!(a.compose(&mut buf, 1200, 900, 0).is_some());
        assert_eq!(a.ui.links.drawn.len(), spot.rects.len(), "a line under each row");
        assert!(a.ui.links.place(20.0).is_some());
        let kept = a.ui.peek.path().map(std::path::Path::to_path_buf);
        assert_eq!(kept.as_deref(), Some(picture.as_path()), "the picture is asked for");
        a.on_image_peek(super::super::super::super::imagepeek::Peeked::refused(&picture));
        assert!(a.compose(&mut buf, 1200, 900, 0).is_some());
        assert!(a.image_peek_json()["why"].is_string() && a.image_peek_json()["rect"].is_array(), "what came of it is shown: solo {solo}");
        assert!(a.card_name_press(false) && a.ui.chatmenu.is_some());
    }
}

#[test]
fn in_the_box_of_a_choice_the_left_button_chooses_and_the_right_one_opens_the_menu() {
    let (mut a, _, _) = scene(true);
    let spots = a.ui.links.card.clone().expect("the names of the card").spots;
    let spot = spots.iter().find(|s| matches!(&s.target, Target::Name(n) if n.path == "notes.md")).expect("a relative name");
    assert!(spot.chooses);
    a.ui.mouse = middle(&spot.rects[0]);
    a.file_link_moved();
    assert!(a.ui.links.file().is_some(), "found in the folder of the project");
    assert!(!a.card_name_press(false) && a.ui.chatmenu.is_none());
    assert!(a.card_name_press(true) && a.ui.chatmenu.is_some());
}

#[test]
fn a_file_that_is_named_alone_is_found_in_a_folder_the_card_names() {
    let dir = std::env::temp_dir().join(format!("lico_cardfolder_{}", lico_util::random::random_hex(6)));
    let (project, other) = (dir.join("project"), dir.join("other"));
    for folder in [&project, &other] {
        std::fs::create_dir_all(folder).expect("a folder");
        std::fs::write(folder.join("both.png"), "x").expect("a file");
    }
    std::fs::write(other.join("made.png"), "x").expect("a file");
    let texts = [format!("Three are in {}/ now.\n1. made.png (688KB)\n2. both.png\n3. gone.png\n4. sub/made.png", other.display())];
    let targets = targets(&texts);
    let ctx = Ctx { cwd: project.to_string_lossy().into_owned(), home: dir.to_string_lossy().into_owned(), elsewhere: false, images_dir: None };
    let mut card = Card { ctx, folders: folders(&targets), spots: Vec::new() };
    let mut state = State::default();
    let mut at = |card: &Card, name: &str| {
        let name = names(name).remove(0);
        state.there_on_card(&name, card).map(|(_, path, _)| path)
    };
    assert_eq!(at(&card, "made.png"), Some(other.join("made.png")));
    assert_eq!(at(&card, "both.png"), Some(project.join("both.png")), "the project goes first");
    assert_eq!((at(&card, "gone.png"), at(&card, "sub/made.png")), (None, None), "a name with a folder of its own stays where it says");
    card.folders = vec!["~/other".into()];
    assert_eq!(at(&card, "made.png"), Some(other.join("made.png")), "from the home folder");
    std::fs::remove_dir_all(&dir).expect("removed");
}

#[test]
fn the_folders_of_a_card_are_those_of_its_whole_paths() {
    let texts = ["In /a/b/ and /a/b/, see /c/d/x.png, ~/e/y.jpg, /f/g and src/z.rs; also w.md and http://h.org/p/q.png and /top.png".to_string()];
    let mut found = folders(&targets(&texts));
    found.sort();
    assert_eq!(found, ["/a/b/", "/c/d", "/f/g", "~/e"]);
}

#[test]
fn a_card_that_is_gone_leaves_no_name_behind() {
    let (mut a, mut buf, _) = scene(true);
    a.panel_close();
    assert!(a.compose(&mut buf, 1200, 900, 0).is_some());
    assert!(a.ui.links.card.is_none() && a.ui.links.hover.is_none());
}

//! The ends of two settings that no unit test pinned until the move of the settings file (M28-P10-S4), found by hand mutations: the text size one pixel outside its range, and the last
//! folder that an empty word forgets. Both are read in the file itself, since the status resolves and checks a folder before it says it.

use super::{settings_path, update_settings, Patch, MAX_FONT_PX, MIN_FONT_PX};
use crate::test_support::Scratch;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn handoff_of(scratch: &Scratch) -> PathBuf {
    let handoff = scratch.0.join("handoff");
    std::fs::create_dir_all(&handoff).unwrap();
    handoff
}

fn stored(handoff: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(settings_path(handoff)).unwrap()).unwrap()
}

#[test]
fn the_text_size_is_taken_at_both_ends_of_its_range_and_refused_one_pixel_outside() {
    let scratch = Scratch::new("settings_font_ends");
    let handoff = handoff_of(&scratch);
    assert_eq!((MIN_FONT_PX, MAX_FONT_PX), (12, 20), "the range the window offers and the capabilities say");
    for px in [12, 20] {
        let rep = update_settings(&handoff, Patch { font_px: Some(px), ..Default::default() }).unwrap();
        assert_eq!(rep["settings"]["font_px"], json!(px));
        assert_eq!(stored(&handoff)["font_px"], json!(px));
    }
    for px in [11, 21, 0, -1] {
        assert_eq!(update_settings(&handoff, Patch { font_px: Some(px), ..Default::default() }), Err("bad_request"), "{px}");
        assert_eq!(stored(&handoff)["font_px"], json!(20), "a refused size writes nothing: {px}");
    }
}

#[test]
fn an_empty_last_folder_takes_the_key_out_of_the_file_and_leaves_the_others() {
    let scratch = Scratch::new("settings_last_folder_forgotten");
    let handoff = handoff_of(&scratch);
    update_settings(&handoff, Patch { last_cwd: Some("/var/tmp/../tmp"), last_view: Some("files"), ..Default::default() }).unwrap();
    assert_eq!(stored(&handoff)["last_cwd"], json!("/var/tmp/../tmp"), "the file holds the word as given: the rules of the folders are asked before, by `admin::apply_settings`");
    update_settings(&handoff, Patch { last_cwd: Some(""), ..Default::default() }).unwrap();
    let after = stored(&handoff);
    assert_eq!(after.get("last_cwd"), None, "the key is gone, not empty");
    assert_eq!(after["last_view"], json!("files"), "and the other keys stay");
}

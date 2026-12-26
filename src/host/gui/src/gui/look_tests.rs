use super::super::scroll_oracle::app;
use super::*;

const W: usize = 1200;
const H: usize = 800;

fn folder() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lico_look_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Puts another file at the place, as an editor does.
fn write(path: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt;
    let new = path.with_extension("new");
    std::fs::write(&new, text).unwrap();
    std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::fs::rename(&new, path).unwrap();
}

fn count(a: &mut App, color: u32) -> usize {
    let mut buf = vec![0u32; W * H];
    assert!(a.compose(&mut buf, W, H, 0).is_some());
    buf.iter().filter(|p| **p & 0x00FF_FFFF == color).count()
}

#[test]
fn a_file_changes_the_colours_and_the_lines_of_a_running_window_and_without_it_the_window_is_as_it_was() {
    let dir = folder();
    let path = dir.join(NAME);
    let mut a = app(1.0, false);
    let ground = lico_gui_primitives::BACKGROUND & 0x00FF_FFFF;
    let before = count(&mut a, ground);
    assert!(before > W * H / 4, "{before}");
    write(&path, r##"{"colors": {"#101418": "#123456"}, "line_gap": 3}"##);
    a.dirty = false;
    a.look_read(&path);
    assert!(std::mem::take(&mut a.dirty));
    assert_eq!((a.line_h(), a.look_json()), (21.0, json!({"colors": 1, "line_gap": 3, "trouble": null, "read": 1})));
    assert!(count(&mut a, 0x12_3456) > W * H / 4 && count(&mut a, ground) == 0);
    a.dirty = false;
    a.look_read(&path);
    assert!(!a.dirty, "the same file is not read again");
    std::fs::remove_file(&path).unwrap();
    a.look_read(&path);
    assert_eq!((a.line_h(), count(&mut a, ground)), (18.0, before));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_that_cannot_be_used_changes_nothing_and_the_window_says_why() {
    let dir = folder();
    let path = dir.join(NAME);
    let mut a = app(1.0, false);
    write(&path, r##"{"colors": {"#101418": "#123456"}, "line_gap": 1}"##);
    a.look_read(&path);
    for (text, why) in [
        ("{", "not JSON"),
        ("[]", "not an object"),
        (r##"{"colors": 1}"##, "colors is not an object"),
        (r##"{"colors": {"#101418": "red"}}"##, "a colour is written #1a2b3c"),
        (r##"{"line_gap": 13}"##, "from 0 to 12"),
        (r##"{"words": {}}"##, "knows colors and line_gap"),
    ] {
        write(&path, text);
        a.look_read(&path);
        assert!(a.ui.flash.as_deref().is_some_and(|f| f.starts_with("look.json is not used: ") && f.contains(why)), "{text}: {:?}", a.ui.flash);
        assert_eq!((a.ui.look.colors.len(), a.ui.look.line_gap), (1, 1), "the last one that could be used stays: {text}");
    }
    write(&path, "{}");
    std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o666)).unwrap();
    a.look_read(&path);
    assert!(a.ui.look.trouble.as_deref().is_some_and(|t| t.contains("others may write it")));
    write(&path, "{}");
    a.look_read(&path);
    assert_eq!((a.ui.look.colors.len(), a.ui.look.line_gap, a.ui.look.trouble.as_deref()), (0, 0, None));
    let _ = std::fs::remove_dir_all(dir);
}

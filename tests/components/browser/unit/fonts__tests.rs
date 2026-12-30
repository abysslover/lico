use super::*;

#[test]
fn korean_fonts_are_known_by_name_and_other_fonts_are_not() {
    for yes in ["NanumGothic.ttf", "NanumBarunGothic.ttf", "NotoSansCJK-Regular.ttc", "NotoSerifCJKkr-Regular.otf", "UnBatang.ttf", "UnDotum.ttf", "baekmuk-batang.ttf", "NANUMGOTHIC.TTF"] {
        assert!(is_korean_font(yes), "{yes}");
    }
    for no in ["DejaVuSans.ttf", "NotoSans-Regular.ttf", "NotoSansMono.ttf", "Unifont.ttf", "NanumGothic.txt", "nanum", "", "Liberation-Regular.ttf", "UnknownDisplay.ttf"] {
        assert!(!is_korean_font(no), "{no}");
    }
}

#[test]
fn the_first_directory_with_a_korean_font_wins_and_none_is_none() {
    let list = |d: &Path| match d.to_str().unwrap() {
        "/usr/share/fonts/truetype/nanum" => vec!["README".to_string()],
        "/usr/share/fonts/truetype/noto" => vec!["NotoSans-Regular.ttf".into()],
        "/usr/share/fonts/opentype/noto" => vec!["NotoSansCJK-Regular.ttc".into()],
        "/usr/share/fonts/truetype/baekmuk" => vec!["baekmuk-batang.ttf".into()],
        _ => Vec::new(),
    };
    assert_eq!(find(&DIRS, &list), Some(PathBuf::from("/usr/share/fonts/opentype/noto")), "a directory without a Korean font is passed over");
    assert_eq!(find(&DIRS[..3], &|_: &Path| Vec::new()), None);
    assert_eq!(find(&[], &list), None);
    assert!(DIRS.iter().all(|d| d.starts_with("/usr/share/fonts/")), "system directories only: no HOME, no network mount");
}

use super::*;

#[test]
fn the_standard_text_workload_is_unchanged() {
    // the pixel test and every earlier measurement use these lines: they must stay what they were
    assert_eq!(text_line(0, 110), "000000 the reads session 읽습니다 파일을 🙂 🙂 src/lib.rs:12 漢字 the e\u{301} src/lib.rs:12 e\u{301} 안");
    assert_eq!(text_line(7, 110), "000007 fn main() {} session let x = 42; 🙂 the 漢字 let x = 42; --flag=value 漢字 let x = 42; --flag=val");
    assert_eq!(text_line(123456, 110), "123456 읽습니다 안녕하세요 안녕하세요 the session reads let x = 42; 🙂 안녕하세요 --flag=");
}

#[test]
fn the_realistic_workload_is_the_same_lines_without_right_to_left_or_combining_characters() {
    let mut changed = 0;
    for seq in 0..500 {
        let (standard, realistic) = (text_line(seq, 110), realistic_line(seq, 110));
        assert!(!realistic.contains('ש') && !realistic.contains('\u{301}'), "{realistic:?}");
        let expected = standard.replace("שלום", "→").replace("e\u{301}", "✓");
        // the same words in the same places; the end of the line may be cut at another word because the replaced ones have other lengths
        assert_eq!(expected.chars().take(25).collect::<String>(), realistic.chars().take(25).collect::<String>());
        if standard != realistic {
            changed += 1;
        }
    }
    assert!(changed > 300, "the two words are on most lines of the standard workload ({changed} of 500 differ)");
}

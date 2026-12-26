use super::*;
use crate::theme::{self, tone, tone_ink, Mode};
use cosmic_text::Color;

fn table(pairs: &[(u32, u32)]) -> Rc<Table> {
    Rc::new(pairs.iter().copied().collect())
}

#[test]
fn a_colour_of_the_table_is_painted_as_the_person_wants_it_and_every_other_one_as_it_is() {
    let _look = scoped(&table(&[(0x10_1418, 0x20_0000)]));
    assert_eq!((chosen(0xFF10_1418), chosen(0x8010_1418), chosen(0xFF10_1419)), (0xFF20_0000, 0x8020_0000, 0xFF10_1419), "the alpha stays");
    assert_eq!((tone(0xFF10_1418), tone(0xFF20_0000)), (0xFF20_0000, 0xFF20_0000));
    let ink = |r, g, b, a| tone_ink(Color::rgba(r, g, b, a));
    assert_eq!((ink(0x10, 0x14, 0x18, 0x40), ink(1, 2, 3, 4)), (Color::rgba(0x20, 0, 0, 0x40), Color::rgba(1, 2, 3, 4)));
    let _light = theme::scoped(Mode::Light);
    assert_eq!(tone(0xFF10_1418), theme::tone_with(Mode::Light, 0xFF20_0000), "the light look is of the new colour");
    assert_eq!(ink(0x10, 0x14, 0x18, 0xFF), Color::rgb(0xFF, 0xDF, 0xDF));
}

#[test]
fn a_table_is_for_one_frame_and_the_one_before_it_comes_back() {
    let (first, second) = (table(&[(1, 2)]), table(&[(1, 3)]));
    {
        let _outer = scoped(&first);
        {
            let _inner = scoped(&second);
            assert_eq!(chosen(1), 3);
            let _none = scoped(&table(&[]));
            assert_eq!(chosen(1), 1, "an empty table is none");
        }
        assert_eq!(chosen(1), 2);
    }
    assert_eq!(chosen(1), 1);
}

#[test]
fn a_colour_is_written_with_a_hash_and_six_digits_and_in_no_other_way() {
    assert_eq!((parse("#1a2B3c"), parse("#000000"), parse("#ffffff")), (Some(0x1A_2B3C), Some(0), Some(0xFF_FFFF)));
    for not in ["", "#", "1a2b3c", "#1a2b3", "#1a2b3c4", "#+a2b3c", "#1a2b3g", " #1a2b3c", "red"] {
        assert_eq!(parse(not), None, "{not:?}");
    }
}

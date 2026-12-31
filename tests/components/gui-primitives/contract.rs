use lico_gui_primitives::controls::{fill, wrap_cols, Action, ChatKey, Controls};
use lico_gui_primitives::icons::{draw as draw_icon, Icon};
use lico_gui_primitives::pixels::{blend, keep_rows, rect};
use lico_gui_primitives::scroll::{decide, Cause, Composed, Extent, Key, LineRec, Now, Overlay, Shift};
use lico_gui_primitives::theme::{mode, scoped, tone, tone_with, Choice, Mode};
use lico_gui_primitives::{wide, BACKGROUND, FONT_PX};

#[test]
fn root_constants_and_wide_helper_are_stable() {
    assert_eq!(FONT_PX, 14.0);
    assert_eq!(BACKGROUND, 0xFF10_1418);
    assert!(!wide('a'));
    assert!(wide('\u{AC00}')); // Hangul syllable
    assert!(wide('\u{4E2D}')); // CJK ideograph
}

#[test]
fn pixels_blend_rect_and_keep_rows_respect_bounds_and_theme() {
    let mut px = 0xFF00_00FF;
    blend(&mut px, 0xFF, 0x80, 0x00, 128);
    assert_eq!(px, 0xFF80_407F);

    let (w, h) = (6, 4);
    let mut buf = vec![7u32; w * h + 2 * w];
    rect(&mut buf, w, h, -2, -1, 5, 10, 0x0011_2233);
    let on = tone(0x0011_2233);
    for row in 0..h + 2 {
        for col in 0..w {
            let inside = row < h && col < 3;
            assert_eq!(buf[row * w + col], if inside { on } else { 7 });
        }
    }

    let bg = tone(BACKGROUND);
    let mut sbuf: Vec<u32> = (0..6u32).flat_map(|r| std::iter::repeat_n(10 + r, 4)).collect();
    keep_rows(&mut sbuf, 4, 2, &Shift { lo: 2, hi: 4, dy: -1, kept: 0..0, old_first: 0 }, &[(5, 6)]);
    assert_eq!(&sbuf[4..8], &[bg, bg, 12, 12]);
    assert_eq!(&sbuf[20..24], &[bg, bg, bg, bg]);
}

#[test]
fn controls_hit_testing_and_wrap_cols_work_without_window() {
    let mut c = Controls::default();
    c.begin(1.0, 0.0);
    assert_eq!(c.font_px, FONT_PX);
    c.target([0.0, 0.0, 20.0, 20.0], Action::Allow);
    c.target([5.0, 5.0, 15.0, 15.0], Action::Deny);
    assert_eq!(c.hit_at(10.0, 10.0), Some(Action::Deny), "topmost target wins");
    assert_eq!(c.hit_at(1.0, 1.0), Some(Action::Allow));
    assert_eq!(c.hit_at(25.0, 25.0), None);

    let mut buf = vec![0u32; 16 * 16];
    fill(&mut buf, 16, 16, [2.0, 2.0, 4.0, 4.0], 0xFF12_3456);
    assert_eq!(buf[2 * 16 + 2], 0xFF12_3456);
    assert_eq!(buf[0], 0);

    let wrapped = wrap_cols("hello world again", 12);
    assert_eq!(wrapped, vec!["hello world", "again"]);
}

#[test]
fn theme_scroll_and_icons_contract_surface() {
    {
        let _guard = scoped(Mode::Light);
        assert_eq!(mode(), Mode::Light);
        assert_eq!(tone(0xFF00_0000), 0xFFFF_FFFF);
        assert_eq!(tone_with(Mode::Light, tone_with(Mode::Light, BACKGROUND)), BACKGROUND);
        assert_eq!(Choice::Dark.next(), Choice::Light);
    }
    assert_eq!(mode(), Mode::Dark);

    let frame = Composed {
        width: 800,
        height: 600,
        scale: 1.0,
        fonts: 1,
        list_w: 90,
        top: 0,
        hint_y: 580,
        corner: 0,
        overlay: Overlay::default(),
        lines: vec![LineRec {
            key: Key::Transcript(1),
            role: 0,
            text: "one".into(),
            top: 20.0,
            bottom: 40.0,
            rows: 1,
            ext: Extent { top: 22, bottom: 38, left: 100 },
        }],
    };
    assert_eq!(
        decide(None, &Now { allowed: true, age: 1, row_height: 20.0, composed: &frame }).err(),
        Some(Cause::First)
    );

    let mut ibuf = vec![0u32; 48 * 48];
    draw_icon(&mut ibuf, 48, 48, Icon::Plus, [8.0, 8.0, 40.0, 40.0], 0xFFFF_FFFF, 0xFF11_2233);
    assert!(ibuf.iter().any(|&p| p == 0xFFFF_FFFF));
    assert_eq!(Icon::ALL.len(), 45);
    assert!(
        Icon::ALL.contains(&Icon::ChatOnly)
            && Icon::ALL.contains(&Icon::ChatDetail)
            && Icon::ALL.contains(&Icon::ChatEvents)
            && Icon::ALL.contains(&Icon::Fold)
            && Icon::ALL.contains(&Icon::Unfold)
            && Icon::ALL.contains(&Icon::Ncue)
            && Icon::ALL.contains(&Icon::Dcue)
            && Icon::ALL.contains(&Icon::Relay)
    );
}

#[test]
fn a_picture_that_is_no_button_says_what_it_is_until_a_box_drawn_later_lies_over_it() {
    let card = Action::SidebarChatEntry(ChatKey { provider: "claude".into(), provider_session: "c1".into(), account: None, ssh_host: None, deleted: false });
    let mut c = Controls::default();
    c.begin(1.0, 14.0);
    c.target([0.0, 0.0, 100.0, 20.0], card.clone());
    c.note([10.0, 0.0, 30.0, 20.0], "The account is signed in");
    assert_eq!(c.note_at(10.0, 0.0), Some(([10.0, 0.0, 30.0, 20.0], "The account is signed in")), "over the card it stands in");
    assert_eq!((c.note_at(9.9, 5.0), c.note_at(30.0, 5.0), c.note_at(15.0, 20.0)), (None, None, None), "and only on the picture");
    assert_eq!(c.hit_at(15.0, 5.0), Some(card), "a click on it is still the card's");
    c.target([20.0, 0.0, 60.0, 40.0], Action::Allow);
    assert!(c.note_at(25.0, 5.0).is_none() && c.note_at(15.0, 5.0).is_some(), "a box that was drawn later hides the part it covers");
    assert_eq!(c.hit_box_at(25.0, 5.0).map(|h| (h.rect, h.action.clone())), Some(([20.0, 0.0, 60.0, 40.0], Action::Allow)), "the box on top, with its place");
    c.begin(1.0, 14.0);
    assert!(c.note_at(15.0, 5.0).is_none(), "the next frame says its own");
}

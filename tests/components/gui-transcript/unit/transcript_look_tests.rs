//! The pixels of the decorations with a gutter and with the band of the agent's own text (`M24-P11b`).
use super::*;

const W: usize = 300;
const H: usize = 60;
const LIST_W: usize = 100;
const MARK: u32 = 0xFF0A_0B0C;

type Rows = Vec<(f32, f32, usize, u16)>;

fn rows(roles: &[u16]) -> Rows {
    roles.iter().enumerate().map(|(i, &role)| (i as f32 * 10.0, i as f32 * 10.0 + 10.0, i, role)).collect()
}

fn paint(roles: &[u16], look: Look, cleared: Option<&[(i32, i32)]>) -> Vec<u32> {
    let mut buf = vec![MARK; W * H];
    let canvas = Canvas { buf: &mut buf, width: W, height: H, list_w: LIST_W, scale: 1.0, top_y: 0, hint_y: H as i32 };
    paint_transcript_decorations(canvas, &rows(roles), cleared, look);
    buf
}

fn px(buf: &[u32], x: usize, row: usize) -> u32 {
    buf[(row * 10 + 5) * W + x]
}

const CARD: [u16; 3] = [STYLE_USER | ROLE_PEER_BG | ROLE_BOX_TOP, STYLE_USER | ROLE_PEER_BG, STYLE_USER | ROLE_PEER_BG | ROLE_BOX_BOT];
const BOX: [u16; 3] = [STYLE_CMD | ROLE_BOX | ROLE_BOX_TOP, STYLE_CMD_OUT | ROLE_BOX, STYLE_CMD_OUT | ROLE_BOX | ROLE_BOX_BOT];

#[test]
fn without_a_gutter_the_bands_run_to_the_window_edge_as_before() {
    let buf = paint(&[STYLE_USER | ROLE_USER_BG], Look::default(), None);
    assert_eq!((px(&buf, LIST_W - 1, 0), px(&buf, LIST_W, 0), px(&buf, W - 1, 0)), (MARK, USER_BG, USER_BG), "the person's band, from the list to the edge");
    let peer = paint(&CARD, Look::default(), None);
    assert_eq!((px(&peer, W - 3, 1), px(&peer, W - 2, 1)), (PEER_BORDER, MARK), "a card keeps two pixels from the edge, its border in the last of the rest");
    let boxed = paint(&BOX, Look::default(), None);
    assert_eq!((px(&boxed, W - 3, 1), px(&boxed, W - 2, 1)), (CMD_BORDER, MARK));
}

#[test]
fn with_a_gutter_every_band_and_box_ends_where_it_begins() {
    let look = Look { gutter: 60, response: true };
    let edge = W - 60;
    let user = paint(&[STYLE_USER | ROLE_USER_BG], look, None);
    assert_eq!((px(&user, edge - 1, 0), px(&user, edge, 0), px(&user, W - 1, 0)), (USER_BG, MARK, MARK), "the person's band");
    let peer = paint(&CARD, look, None);
    assert_eq!((px(&peer, edge - 3, 1), px(&peer, edge - 2, 1), px(&peer, edge, 1), px(&peer, W - 1, 1)), (PEER_BORDER, MARK, MARK, MARK), "a card: two pixels short of the gutter");
    assert_eq!((px(&peer, LIST_W + 1, 1), px(&peer, 150, 1)), (PEER_RAIL, PEER_BG), "the rail and the body keep their places");
    let boxed = paint(&BOX, look, None);
    assert_eq!((px(&boxed, edge - 3, 1), px(&boxed, edge - 2, 1), px(&boxed, W - 1, 1)), (CMD_BORDER, MARK, MARK), "a command box");
    assert_eq!(px(&boxed, 150, 1), CMD_BG);
}

#[test]
fn what_was_sent_has_a_card_of_its_own_colour_beside_the_person_and_the_other_session() {
    let sent = CARD.map(|role| role & !ROLE_PEER_BG | ROLE_SENT_BG);
    let buf = paint(&sent, Look { gutter: 60, response: true }, None);
    let edge = W - 60;
    assert_eq!((px(&buf, LIST_W + 1, 1), px(&buf, 150, 1), px(&buf, edge - 3, 1), px(&buf, edge - 2, 1)), (SENT_RAIL, SENT_BG, SENT_BORDER, MARK));
    let grounds = [USER_BG, PEER_BG, SENT_BG, RESPONSE_BG];
    let apart = |a: u32, b: u32| (0..3).map(|i| ((a >> (8 * i)) as u8).abs_diff((b >> (8 * i)) as u8) as u32).sum::<u32>();
    for (i, a) in grounds.iter().enumerate() {
        assert!(grounds[i + 1..].iter().all(|b| apart(*a, *b) >= 30), "{a:08X} is told from the others");
        assert!(*a == USER_BG || apart(*a, RESPONSE_BG) < apart(USER_BG, RESPONSE_BG), "the person's words stand out most");
    }
}

#[test]
fn the_agents_own_text_has_a_band_that_ends_at_the_gutter_and_a_note_has_none() {
    let look = Look { gutter: 60, response: true };
    let edge = W - 60;
    let reply = paint(&[STYLE_AGENT, STYLE_AGENT], look, None);
    assert_eq!((px(&reply, LIST_W - 1, 0), px(&reply, LIST_W, 0), px(&reply, edge - 1, 0), px(&reply, edge, 0)), (MARK, RESPONSE_BG, RESPONSE_BG, MARK));
    assert_eq!(px(&reply, 150, 1), RESPONSE_BG, "every line of the reply");
    let full = paint(&[STYLE_AGENT], Look { gutter: 0, response: true }, None);
    assert_eq!((px(&full, LIST_W, 0), px(&full, W - 1, 0)), (RESPONSE_BG, RESPONSE_BG), "with no gutter the band runs to the edge like the person's");
    let none = paint(&[STYLE_AGENT], Look { gutter: 60, response: false }, None);
    assert_eq!(px(&none, 150, 0), MARK, "a view that is not a conversation (the page's rows) has no band");
    for note in [STYLE_ERROR, STYLE_TOOL, STYLE_USER] {
        let buf = paint(&[note], look, None);
        assert_eq!(px(&buf, 150, 0), MARK, "style {note}: no band");
    }
    assert_eq!(RESPONSE_BG, 0xFF17_1A1A);
}

#[test]
fn a_scroll_step_paints_only_the_rows_that_were_cleared() {
    let look = Look { gutter: 60, response: true };
    let buf = paint(&[STYLE_AGENT, STYLE_AGENT, STYLE_AGENT], look, Some(&[(10, 20)]));
    assert_eq!((px(&buf, 150, 0), px(&buf, 150, 1), px(&buf, 150, 2)), (MARK, RESPONSE_BG, MARK), "the other rows are what the last frame left, moved");
}

#[test]
fn a_gutter_wider_than_the_area_paints_nothing_and_does_not_panic() {
    let look = Look { gutter: 5000, response: true };
    for roles in [&[STYLE_USER | ROLE_USER_BG][..], &CARD[..], &BOX[..], &[STYLE_AGENT][..]] {
        let buf = paint(roles, look, None);
        assert!(buf.iter().all(|&p| p == MARK), "{roles:?}");
    }
}

#[test]
fn where_the_program_shortened_the_conversation_is_sky_blue_and_where_lico_let_it_go_on_light_green_in_every_view() {
    use crate::transcript::{classify, tint_role, LineKind, AGENT_INK, COMPACTED_BG, COMPACTED_INK, STYLE_COMPACTED, STYLE_WENT_ON, WENT_ON_BG, WENT_ON_INK};
    use lico_gui_primitives::theme::{scoped, tone_ink, Mode};
    let said = "[compacted] The conversation so far was shortened to its gist.";
    let went_on = "[new context] The conversation goes on from here.";
    let lines: std::collections::VecDeque<(i64, String)> = [">> go on", "the answer", said, "the next answer", went_on].iter().enumerate().map(|(i, t)| (i as i64 + 1, t.to_string())).collect();
    let shown = crate::transcript::filter_chat_only(crate::transcript::compute_visible_transcript(&lines, lines.len(), false));
    let of = |style: u16| shown.iter().filter(|e| e.3 == style).map(|e| e.1).collect::<Vec<i64>>();
    assert_eq!((shown.len(), of(STYLE_COMPACTED), of(STYLE_WENT_ON)), (5, vec![3], vec![5]), "{shown:?}");
    let ink = |text: &str| tint_role(cosmic_text::AttrsList::new(&cosmic_text::Attrs::new()), text, shown.iter().find(|e| e.2 == text).unwrap().3).defaults().color_opt;
    assert_eq!((ink(said), ink(went_on), ink("the next answer")), (Some(COMPACTED_INK), Some(WENT_ON_INK), Some(AGENT_INK)));
    assert_eq!((WENT_ON_BG, COMPACTED_BG), (0xFFB8_F06E, 0xFF93_D0FF), "light green and sky blue");
    for mode in [Mode::Dark, Mode::Light] {
        let _mode = scoped(mode);
        for (style, ground, ink) in [(STYLE_COMPACTED, COMPACTED_BG, COMPACTED_INK), (STYLE_WENT_ON, WENT_ON_BG, WENT_ON_INK)] {
            let band = paint(&[style, STYLE_AGENT], Look { gutter: 60, response: true }, None);
            assert_eq!((px(&band, LIST_W - 1, 0), px(&band, LIST_W, 0), px(&band, W - 61, 0), px(&band, W - 60, 0)), (MARK, ground, ground, MARK), "the same colour in both themes: {mode:?}");
            assert!(px(&band, 150, 1) != ground && tone_ink(ink) == ink, "no other line has it, and its words are dark on it");
        }
    }
    let turn: std::collections::VecDeque<(i64, String)> = ["[peer turn started]", ">> [from session 'B' (s222222) | 10:00 | message | 5 B]", ">> do it", "what is done for it", said, "more of it", "[turn completed]"].iter().enumerate().map(|(i, t)| (i as i64 + 1, t.to_string())).collect();
    let shown = crate::transcript::compute_visible_transcript(&turn, turn.len(), false);
    assert_eq!(shown.iter().map(|e| e.1).collect::<Vec<_>>(), [2, 5], "also in the turn of another session, whose work is not shown: {shown:?}");
    for other in ["[compacted]the rest", "[compacted 3] x", "compacted", "[agent] [compacted] x"] {
        assert!(!matches!(classify(other), LineKind::Compacted | LineKind::WentOn), "{other}");
    }
}

#[test]
fn voice_messages_render_distinct_plum_rose_card_and_ink_in_dark_and_light_themes() {
    use cosmic_text::{Attrs, AttrsList};
    use lico_gui_primitives::theme::{scoped, tone, Mode};
    let voice_card = [
        STYLE_VOICE | ROLE_VOICE_BG | ROLE_BOX_TOP,
        STYLE_VOICE | ROLE_VOICE_BG,
        STYLE_VOICE | ROLE_VOICE_BG | ROLE_BOX_BOT,
    ];
    let edge = W - 60;
    for mode in [Mode::Dark, Mode::Light] {
        let _mode = scoped(mode);
        let buf = paint(&voice_card, Look { gutter: 60, response: true }, None);
        assert_eq!(
            (px(&buf, LIST_W + 1, 1), px(&buf, 150, 1), px(&buf, edge - 3, 1), px(&buf, edge - 2, 1)),
            (tone(VOICE_RAIL), tone(VOICE_BG), tone(VOICE_BORDER), MARK),
            "voice card paints rail, ground, border in {mode:?}"
        );
        assert_eq!(buf[0 * 10 * W + 150], tone(VOICE_BORDER), "top border in {mode:?}");
        assert_eq!(buf[(2 * 10 + 9) * W + 150], tone(VOICE_BORDER), "bottom border in {mode:?}");
    }
    let apart = |a: u32, b: u32| (0..3).map(|i| ((a >> (8 * i)) as u8).abs_diff((b >> (8 * i)) as u8) as u32).sum::<u32>();
    for other in [USER_BG, PEER_BG, SENT_BG, CMD_BG, RESPONSE_BG] {
        assert!(apart(VOICE_BG, other) >= 30, "VOICE_BG {VOICE_BG:08X} must stand apart from {other:08X}");
    }
    let base = AttrsList::new(&Attrs::new());
    let voice_tinted = tint_role(base.clone(), ">> spoken text", STYLE_VOICE | ROLE_VOICE_BG);
    let user_tinted = tint_role(base, ">> typed text", STYLE_USER | ROLE_USER_BG);
    assert_eq!(voice_tinted.defaults().color_opt, Some(VOICE_INK));
    assert_ne!(voice_tinted.defaults().color_opt, user_tinted.defaults().color_opt);
    let lead_color = voice_tinted.spans_iter().find(|(range, _)| **range == (0..2)).and_then(|(_, attrs)| attrs.color_opt);
    assert_eq!(lead_color, Some(VOICE_LEAD_INK));
}

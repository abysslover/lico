//! Public contract of `lico-gui-transcript`: transcript classification and styling,
//! block boundaries and timestamp formatting, tool/command card folding, block folding,
//! and timestamp query cache with `TranscriptHost` port callbacks.

use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};

use cosmic_text::{Attrs, AttrsList};
use lico_gui_transcript::block_fold::{apply as apply_block_fold, pill, State as BlockFoldState, MAX_FOLDED};
use lico_gui_transcript::blocks::{block_span, form_for, gutter_px, kind_of, stamp_form, starts_block, Form, Kind, TEXT_MIN_COLS};
use lico_gui_transcript::times::{stamp_rows, Times, SPAN};
use lico_gui_transcript::tool_fold::{apply as apply_tool_fold, card_head_seq_for_raw, format_folded_pill};
use lico_gui_transcript::transcript::{
    classify, compute_visible_transcript, compute_visible_transcript_with, default_role, header_look, is_user_prompt, tint_role, HeaderLook, LineKind, ROLE_BLOCK_FOLDED, ROLE_BOX, ROLE_PEER_BG, ROLE_TOOL_FOLDED, ROLE_USER_BG, STYLE_AGENT, STYLE_USER, USER_INK,
};
use lico_gui_transcript::TranscriptHost;
use serde_json::json;

struct MockHost {
    fast_requested: AtomicBool,
}

impl TranscriptHost for MockHost {
    fn strip_call_done_display_line(&self, line: &str) -> Option<String> {
        let stripped = line.replace("[call done]", "").trim().to_string();
        if stripped.is_empty() { None } else { Some(stripped) }
    }

    fn request_fast_times(&self) {
        self.fast_requested.store(true, Ordering::SeqCst);
    }
}

#[test]
fn transcript_and_host_port_classify_and_filter_records() {
    assert_eq!(TEXT_MIN_COLS, 60);
    assert_eq!(SPAN, 2000);
    assert_eq!(MAX_FOLDED, 512);

    assert_eq!(classify(">> hello"), LineKind::User);
    assert_eq!(classify("[turn completed]"), LineKind::ControlEvent);
    assert_eq!(classify("[error] bad"), LineKind::ErrorNote);
    assert_eq!(classify("$ ls"), LineKind::Tool);
    assert!(is_user_prompt(">> hello"));
    assert!(matches!(
        header_look(">> [from session 'peer' (s012345) | 12:00 | message | 5 B]"),
        Some(HeaderLook::Session(_))
    ));
    assert!(!is_user_prompt(">> [from session 'peer' (s012345) | 12:00 | message | 5 B]"));

    let raw: VecDeque<(i64, String)> = [">> hi", "answer [call done]", "[call done]", "[turn completed]"]
        .into_iter()
        .enumerate()
        .map(|(i, s)| (i as i64, s.to_string()))
        .collect();

    let plain = compute_visible_transcript(&raw, raw.len(), false);
    assert_eq!(plain.len(), 3);

    let host = MockHost { fast_requested: AtomicBool::new(false) };
    let hosted = compute_visible_transcript_with(&raw, raw.len(), false, &host);
    assert_eq!(hosted.iter().map(|e| e.2.as_str()).collect::<Vec<_>>(), [">> hi", "answer"]);
    assert_eq!(hosted[0].3 & (STYLE_USER | ROLE_USER_BG), STYLE_USER | ROLE_USER_BG);
    assert_eq!(hosted[1].3, STYLE_AGENT);
    assert!(host.strip_call_done_display_line("[call done]").is_none());
    host.request_fast_times();
    assert!(host.fast_requested.load(Ordering::SeqCst));

    let attrs = tint_role(AttrsList::new(&Attrs::new()), ">> hi", default_role(">> hi"));
    assert_eq!(attrs.defaults().color_opt, Some(USER_INK));
}

#[test]
fn blocks_tool_fold_and_block_fold_preserve_first_line_identity() {
    assert_eq!(form_for(810, 10.0), Some(Form::Full));
    assert_eq!(gutter_px(810, 10.0), 210);
    assert_eq!(stamp_form(Form::Clock, 3661, 0), "01:01:01");
    assert_eq!(kind_of(STYLE_USER | ROLE_PEER_BG), Kind::Peer);
    assert!(starts_block(None, STYLE_AGENT));
    assert_eq!(block_span(&[STYLE_AGENT, STYLE_AGENT, STYLE_USER | ROLE_USER_BG], 1), Some((0, 1)));

    let raw: VecDeque<(i64, String)> = [">> prompt", "$ echo hi", "hi", "[exit 0]", "line 1", "line 2"]
        .into_iter()
        .enumerate()
        .map(|(i, s)| ((i + 10) as i64, s.to_string()))
        .collect();
    let vis = compute_visible_transcript(&raw, raw.len(), false);
    assert_eq!(card_head_seq_for_raw(&vis, 2), Some(11));

    let expanded = HashSet::new();
    let cards = apply_tool_fold(vis, &expanded, "s1");
    assert_eq!(cards[1].2, format_folded_pill("$ echo hi", 2, false));
    assert_ne!(cards[1].3 & ROLE_TOOL_FOLDED, 0);
    assert_ne!(cards[1].3 & ROLE_BOX, 0);

    let mut state = BlockFoldState::default();
    assert!(state.start_open);
    assert!(state.set_start_open(false));
    let folded = apply_block_fold(cards, &state.folded, "s1", state.start_open);
    assert_eq!(folded[2].2, pill("line 1", 2));
    assert_ne!(folded[2].3 & ROLE_BLOCK_FOLDED, 0);
    assert_eq!(state.json("s1", Some((0, 1)))["start_open"], false);
}

#[test]
fn times_cache_orders_onscreen_and_tail_queries() {
    let mut times = Times::default();
    let req = times.next("s1", Some((0, 20)), 1).expect("first query");
    assert!(req.contains("\"op\":\"stamps\""));
    assert!(times.on_reply(&json!({
        "ok": 1,
        "session": "s1",
        "from": 0,
        "until": 20,
        "stamps": [[5, 1_764_000_000u64]],
        "approx": [[0, 1_763_999_000u64]],
        "exact_from": 5
    })));
    assert_eq!(times.marked(2), Some((1_763_999_000, true)));
    assert_eq!(times.marked(7), Some((1_764_000_000, false)));
    assert!(!times.look_at(Some((0, 10))));
    assert!(times.look_at(Some((15, 25))));

    let rows = stamp_rows(&[(0.0, 18.0, 0, STYLE_AGENT)], &|raw| Some(raw as i64), &|seq| times.marked(seq), &|s| s.to_string());
    assert_eq!(rows, vec![(0.0, 18.0, "~1763999000".to_string())]);
}

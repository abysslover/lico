use super::*;
use crate::blocks::{kind_of, Kind};
use crate::transcript::{
    ROLE_BLOCK_FOLDED, ROLE_BOX, ROLE_BOX_BOT, ROLE_BOX_TOP, ROLE_PEER_BG, ROLE_USER_BG, STYLE_AGENT, STYLE_CMD, STYLE_CMD_OUT, STYLE_ERROR, STYLE_USER,
};

const USER: u16 = STYLE_USER | ROLE_USER_BG;

fn e(raw: usize, seq: i64, text: &str, role: u16) -> Entry {
    (raw, seq, text.to_string(), role)
}

fn set(keys: &[(&str, i64)]) -> HashSet<(String, i64)> {
    keys.iter().map(|(s, q)| (s.to_string(), *q)).collect()
}

mod pure {
    use super::*;

    fn conversation() -> Vec<Entry> {
        vec![
            e(0, 10, ">> hello there", USER),
            e(1, 11, "Reply line one", STYLE_AGENT),
            e(2, 12, "Reply line two", STYLE_AGENT),
            e(3, 13, "Reply line three", STYLE_AGENT),
            e(4, 14, ">> thanks", USER),
        ]
    }

    #[test]
    fn nothing_is_changed_when_nothing_is_folded() {
        assert_eq!(apply(conversation(), &HashSet::new(), "s1", true), conversation());
        assert_eq!(apply(conversation(), &set(&[("s2", 11)]), "s1", true), conversation(), "a block folded in another session is open here");
        assert_eq!(apply(conversation(), &set(&[("s1", 12)]), "s1", true), conversation(), "the key is the first line of the block, not another line of it");
    }

    #[test]
    fn a_block_that_is_folded_is_one_line_with_the_first_lines_place_colour_and_time() {
        let out = apply(conversation(), &set(&[("s1", 11)]), "s1", true);
        assert_eq!(out.len(), 3, "the reply's three lines are one");
        assert_eq!(out[0], conversation()[0], "the block before is as it was");
        assert_eq!(out[2], conversation()[4], "and the one after");
        let (raw, seq, text, role) = &out[1];
        assert_eq!((*raw, *seq, text.as_str()), (1, 11, "▸ Reply line one  / 3 lines"), "the raw index and seq of the first line: its time is the block's");
        assert_ne!(role & ROLE_BLOCK_FOLDED, 0);
        assert_eq!(kind_of(*role), Kind::Response, "who spoke is still said by the colour");
        assert_eq!(role & (ROLE_BOX_TOP | ROLE_BOX_BOT), 0, "the agent's band has no card borders");
    }

    #[test]
    fn a_message_of_the_person_folds_and_keeps_its_band() {
        let entries = vec![e(0, 5, ">> first line of a long message", USER), e(1, 6, ">> second line", USER), e(2, 7, "Answer", STYLE_AGENT)];
        let out = apply(entries, &set(&[("s1", 5)]), "s1", true);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].2, "▸ >> first line of a long message  / 2 lines");
        assert_eq!((out[0].3 & (STYLE_USER | ROLE_USER_BG), out[0].3 & ROLE_BLOCK_FOLDED != 0), (STYLE_USER | ROLE_USER_BG, true));
        assert_eq!(out[1].2, "Answer");
        assert_eq!(out[0].3 & (ROLE_BOX_TOP | ROLE_BOX_BOT), 0, "the person's band has no card borders");
    }

    #[test]
    fn a_peers_card_folds_to_one_closed_card() {
        let top = STYLE_USER | ROLE_PEER_BG | ROLE_BOX_TOP;
        let mid = STYLE_USER | ROLE_PEER_BG;
        let end = STYLE_USER | ROLE_PEER_BG | ROLE_BOX_BOT;
        let entries = vec![e(0, 1, ">> [from session 'api' (s012345)]", top), e(1, 2, ">> a message", mid), e(2, 3, ">> its end", end), e(3, 4, "Reply", STYLE_AGENT)];
        let out = apply(entries, &set(&[("s1", 1)]), "s1", true);
        assert_eq!(out.len(), 2);
        let role = out[0].3;
        assert_eq!(kind_of(role), Kind::Peer);
        assert_eq!((role & ROLE_BOX_TOP != 0, role & ROLE_BOX_BOT != 0, role & ROLE_BLOCK_FOLDED != 0), (true, true, true), "a card of one row has both its borders");
        assert!(out[0].2.ends_with("  / 3 lines"), "{}", out[0].2);
    }

    #[test]
    fn a_command_a_note_and_a_short_single_line_are_never_folded() {
        let cmd_top = STYLE_CMD | ROLE_BOX | ROLE_BOX_TOP;
        let cmd_end = STYLE_CMD_OUT | ROLE_BOX | ROLE_BOX_BOT;
        let entries = vec![e(0, 1, "$ ls", cmd_top), e(1, 2, "a.txt", cmd_end), e(2, 3, "[error] boom", STYLE_ERROR), e(3, 4, "short", STYLE_AGENT)];
        let all = set(&[("s1", 1), ("s1", 3), ("s1", 4)]);
        assert_eq!(apply(entries.clone(), &all, "s1", true), entries, "the card has its own fold, a note is one line, a short line has nothing to fold");
        let long = format!("[error] {}", "boom ".repeat(30));
        let wide = vec![e(0, 1, &long, STYLE_ERROR), e(1, 2, &format!("$ {}", "x".repeat(100)), STYLE_CMD | ROLE_BOX | ROLE_BOX_TOP | ROLE_BOX_BOT)];
        assert_eq!(apply(wide.clone(), &set(&[("s1", 1), ("s1", 2)]), "s1", true), wide, "a note or a card is not the block of anyone, however long");
    }

    #[test]
    fn a_long_single_line_folds_and_says_it_was_one_line() {
        let long = "word ".repeat(30);
        let entries = vec![e(0, 1, &long, STYLE_AGENT), e(1, 2, ">> next", USER)];
        let out = apply(entries, &set(&[("s1", 1)]), "s1", true);
        assert_eq!(out.len(), 2);
        assert!(out[0].2.starts_with("▸ word word word"), "{}", out[0].2);
        assert!(out[0].2.ends_with("…  / 1 line"), "the words are cut and the count is singular: {}", out[0].2);
    }

    #[test]
    fn each_block_folds_by_itself() {
        let entries = vec![
            e(0, 1, "a1", STYLE_AGENT), e(1, 2, "a2", STYLE_AGENT),
            e(2, 3, "$ ls", STYLE_CMD | ROLE_BOX | ROLE_BOX_TOP | ROLE_BOX_BOT),
            e(3, 4, "b1", STYLE_AGENT), e(4, 5, "b2", STYLE_AGENT),
        ];
        let out = apply(entries.clone(), &set(&[("s1", 4)]), "s1", true);
        assert_eq!(out.iter().map(|x| x.2.as_str()).collect::<Vec<_>>(), ["a1", "a2", "$ ls", "▸ b1  / 2 lines"], "the second reply folds, the first stays");
        let both = apply(entries, &set(&[("s1", 1), ("s1", 4)]), "s1", true);
        assert_eq!(both.iter().map(|x| x.2.as_str()).collect::<Vec<_>>(), ["▸ a1  / 2 lines", "$ ls", "▸ b1  / 2 lines"]);
    }

    #[test]
    fn a_block_that_is_folded_has_a_count_that_follows_it() {
        let mut entries = vec![e(0, 1, "a1", STYLE_AGENT), e(1, 2, "a2", STYLE_AGENT)];
        let folded = set(&[("s1", 1)]);
        assert_eq!(apply(entries.clone(), &folded, "s1", true)[0].2, "▸ a1  / 2 lines");
        entries.push(e(2, 3, "a3", STYLE_AGENT));
        assert_eq!(apply(entries, &folded, "s1", true)[0].2, "▸ a1  / 3 lines", "a reply that goes on growing keeps its key");
    }

    #[test]
    fn a_block_has_something_to_fold_with_two_lines_or_a_line_longer_than_the_pill() {
        let one = |text: &str| vec![e(0, 1, text, STYLE_AGENT)];
        assert!(!foldable(&one("short")));
        assert!(!foldable(&one(&"x".repeat(84))), "as wide as the pill is nothing to fold");
        assert!(foldable(&one(&"x".repeat(85))));
        assert!(!foldable(&one(&format!("   {}   ", "x".repeat(84)))), "the spaces around the words are not in the pill: nothing to fold");
        assert!(!foldable(&one(&"한".repeat(84))), "characters are counted, not bytes");
        assert!(foldable(&one(&"한".repeat(85))));
        assert!(foldable(&[e(0, 1, "a", STYLE_AGENT), e(1, 2, "b", STYLE_AGENT)]));
        assert!(!foldable(&[]));
        assert!(foldable(&[e(0, 1, "▸ short  / 3 lines", STYLE_AGENT | ROLE_BLOCK_FOLDED)]), "a block that is folded can be opened, whatever its pill says");
    }

    #[test]
    fn the_pill_says_how_many_lines_were_folded() {
        assert_eq!(pill("head", 3), "▸ head  / 3 lines");
        assert_eq!(pill("head", 2), "▸ head  / 2 lines");
        assert_eq!(pill("head", 1), "▸ head  / 1 line");
        assert_eq!(pill("  padded  ", 2), "▸ padded  / 2 lines", "the spaces around the words go");
        let cut = pill(&"x".repeat(100), 2);
        assert_eq!(cut, format!("▸ {}…  / 2 lines", "x".repeat(83)), "84 characters of the head at most, the last of them the ellipsis");
        assert_eq!(pill(&"x".repeat(84), 2), format!("▸ {}  / 2 lines", "x".repeat(84)), "84 fit");
    }

    #[test]
    fn what_the_person_wrote_begins_open_and_the_answers_of_agents_and_peers_begin_folded() {
        let out = apply(conversation(), &HashSet::new(), "s1", false);
        assert_eq!(out.iter().map(|x| x.2.as_str()).collect::<Vec<_>>(), [">> hello there", "▸ Reply line one  / 3 lines", ">> thanks"], "the reply is one line, the person's own lines are as they were");
        assert_eq!(apply(conversation(), &HashSet::new(), "s1", true), conversation(), "with the setting off every block begins open");
        let top = STYLE_USER | ROLE_PEER_BG | ROLE_BOX_TOP;
        let end = STYLE_USER | ROLE_PEER_BG | ROLE_BOX_BOT;
        let short = vec![e(0, 1, ">> [from session 'api' (s012345)]", top), e(1, 2, ">> its end", end)];
        assert_eq!(apply(short.clone(), &HashSet::new(), "s1", false), short, "one short line under the name is nothing to fold (M33-P14)");
        let peer = vec![e(0, 1, ">> [from session 'api' (s012345)]", top), e(1, 2, ">> a message", STYLE_USER | ROLE_PEER_BG), e(2, 3, ">> its end", end)];
        let out = apply(peer.clone(), &HashSet::new(), "s1", false);
        assert_eq!((out.len(), kind_of(out[0].3), out[0].3 & ROLE_BLOCK_FOLDED != 0), (1, Kind::Peer, true), "a peer's card begins as one closed card");
        assert_eq!(apply(peer, &HashSet::new(), "s1", true).len(), 3);
    }

    #[test]
    fn only_a_whole_header_is_left_out_of_what_there_is_to_fold() {
        let two = |first: &str| foldable(&[e(0, 1, first, USER), e(1, 2, ">> more", USER)]);
        assert!(!two(">> [You | 10:00]") && !two("<< [to session 'api' (s012345) | 10:00 | 5 B]"), "one short line under a header");
        assert!(two(">> [1] first point") && two(">> an array x[0]"), "a line that only begins or only ends like one is a line of the message");
    }

    #[test]
    fn a_key_turns_a_block_over_from_the_way_it_began() {
        let own = vec![e(0, 5, ">> first line of a long message", USER), e(1, 6, ">> second line", USER), e(2, 7, "Answer one", STYLE_AGENT), e(3, 8, "Answer two", STYLE_AGENT)];
        let shown = |keys: &[(&str, i64)], start_open: bool| apply(own.clone(), &set(keys), "s1", start_open).iter().map(|x| x.2.clone()).collect::<Vec<_>>();
        assert_eq!(shown(&[], false), [">> first line of a long message", ">> second line", "▸ Answer one  / 2 lines"]);
        assert_eq!(shown(&[("s1", 7)], false), [">> first line of a long message", ">> second line", "Answer one", "Answer two"], "a click opened the answer");
        assert_eq!(shown(&[("s1", 5)], false), ["▸ >> first line of a long message  / 2 lines", "▸ Answer one  / 2 lines"], "the person's own block can be folded, and the answer stays as it began");
        assert_eq!(shown(&[("s1", 7)], true), [">> first line of a long message", ">> second line", "▸ Answer one  / 2 lines"], "with the setting off a key folds the answer, as in M24-P11c");
    }

    #[test]
    fn a_short_single_line_answer_begins_open_for_there_is_nothing_to_fold() {
        let entries = vec![e(0, 1, ">> hi", USER), e(1, 2, "Hello.", STYLE_AGENT)];
        assert_eq!(apply(entries.clone(), &HashSet::new(), "s1", false), entries);
    }

    #[test]
    fn only_the_blocks_of_a_peer_and_of_the_agent_begin_folded() {
        for (kind, folded) in [(Kind::Peer, true), (Kind::Response, true), (Kind::User, false), (Kind::Command, false), (Kind::Note, false)] {
            assert_eq!(begins_folded(kind, false), folded, "{kind:?}");
            assert!(!begins_folded(kind, true), "{kind:?}: the setting off opens every block");
        }
    }

    #[test]
    fn the_setting_changing_takes_what_the_person_turned_over_away_and_the_same_word_changes_nothing() {
        let mut state = State::default();
        assert!(state.start_open, "the default is expanded: answers begin open");
        state.folded.insert(("s1".into(), 4));
        state.before = Some((1, 2));
        assert!(!state.set_start_open(true) && state.folded.len() == 1 && state.before.is_some(), "the same word: nothing changes");
        assert!(state.set_start_open(false) && !state.start_open && state.folded.is_empty() && state.before.is_none(), "a key means the other way round than it began, and the beginning has changed");
        assert!(!state.set_start_open(false));
    }
}

mod look {
    use super::*;
    use crate::transcript::{tint_role, AGENT_INK, PEER_INK, TOOL_FOLD_INK, USER_INK};
    use cosmic_text::{Attrs, AttrsList};

    #[test]
    fn a_folded_block_is_in_the_dim_ink_of_a_folded_card_whoever_spoke_and_an_open_one_is_not() {
        let base = AttrsList::new(&Attrs::new());
        for role in [STYLE_AGENT, USER, STYLE_USER | ROLE_PEER_BG | ROLE_BOX_TOP | ROLE_BOX_BOT] {
            let pill = tint_role(base.clone(), "▸ words  / 2 lines", role | ROLE_BLOCK_FOLDED);
            assert_eq!(pill.defaults().color_opt, Some(TOOL_FOLD_INK), "role {role:#x}");
        }
        let open = [(STYLE_AGENT, AGENT_INK), (USER, USER_INK), (STYLE_USER | ROLE_PEER_BG, PEER_INK)];
        for (role, ink) in open {
            assert_eq!(tint_role(base.clone(), "words", role).defaults().color_opt, Some(ink), "role {role:#x}: an open block keeps its own ink");
        }
    }

    #[test]
    fn the_dump_says_how_many_blocks_of_the_session_are_folded_and_what_is_selected() {
        let mut state = State::default();
        state.folded.insert(("s1".into(), 4));
        state.folded.insert(("s1".into(), 9));
        state.folded.insert(("s2".into(), 4));
        assert_eq!(state.json("s1", Some((2, 5))), serde_json::json!({"folded": 2, "start_open": true, "sel": [2, 5]}));
        assert_eq!(state.json("s3", None), serde_json::json!({"folded": 0, "start_open": true, "sel": null}));
    }

    #[test]
    fn a_voice_block_folds_and_keeps_its_voice_kind_and_card_borders() {
        use crate::transcript::{ROLE_VOICE_BG, STYLE_VOICE};
        let voice = STYLE_VOICE | ROLE_VOICE_BG;
        let entries = vec![
            e(0, 20, ">> voice line one", voice | ROLE_BOX_TOP),
            e(1, 21, ">> voice line two", voice | ROLE_BOX_BOT),
            e(2, 22, ">> typed reply", USER),
        ];
        assert!(!begins_folded(Kind::Voice, false), "voice messages start open like typed user messages");
        let out = apply(entries, &set(&[("s1", 20)]), "s1", true);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].2, "▸ >> voice line one  / 2 lines");
        assert_eq!(kind_of(out[0].3), Kind::Voice);
        assert_eq!((out[0].3 & ROLE_BOX_TOP != 0, out[0].3 & ROLE_BOX_BOT != 0, out[0].3 & ROLE_BLOCK_FOLDED != 0), (true, true, true));
        assert_eq!(out[1].2, ">> typed reply");
    }
}

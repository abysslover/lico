    use super::*;

    const PACKED_ID: &str = "0f3a9c52-1111-4222-8333-444455556666";

    /// The lines `s` holds, each with the time it was written as of.
    fn lines_of_session(s: &Session) -> Vec<(String, u64)> {
        let times = s.stamps(0, s.last_seq() + 1).runs;
        let at = |seq: i64| times.iter().rev().find(|run| run.0 <= seq).map_or(0, |run| run.1);
        s.log_view().read(0, i64::MAX, usize::MAX).unwrap().into_iter().map(|(seq, bytes)| (String::from_utf8(bytes).unwrap(), at(seq))).collect()
    }

    #[test]
    fn a_conversation_brought_back_shows_its_last_sayings_cut_short_and_one_kept_nowhere_else_is_shown_whole() {
        let dir = std::env::temp_dir().join(format!("lico_show_whole_{}", lico_util::random::random_hex(6)));
        let long: String = (0..MAX_LINES_PER_TURN + 40).map(|n| format!("line {n}\n")).collect();
        let turns: Vec<Turn> = (0..60u64).map(|n| (n % 2 == 0, if n == 59 { long.clone() } else { format!("saying {n}") }, (n % 3 != 1).then_some(1_600_000_000 + n * 60))).collect();

        let mut cut = Session::new("s1".into(), false, &dir, 0, 100);
        cut.lines_in_memory();
        show_turns(&mut cut, "c1", &turns);
        let shown = lines_of_session(&cut);
        assert_eq!(shown.len(), 1 + (MAX_SEED_TURNS - 1) + MAX_LINES_PER_TURN, "the last 24 sayings, the long one cut");
        assert_eq!(shown.last().unwrap().0, "(41 more lines of this are not shown here)", "and it says so");
        assert_eq!((shown[0].0.as_str(), shown[1].0.as_str()), ("[provider reconnected] resumed c1", ">> saying 36"));

        let mut whole = Session::new("s2".into(), false, &dir, 0, 100);
        whole.lines_in_memory();
        show_whole(&mut whole, "c1", &turns);
        let shown = lines_of_session(&whole);
        assert_eq!(shown.len(), 1 + 59 + MAX_LINES_PER_TURN + 40, "every saying and every line of the long one");
        assert_eq!((shown[1].clone(), shown[2].clone()), ((">> saying 0".to_string(), 1_600_000_000), ("saying 1".to_string(), 1_600_000_000)), "a saying without a time takes the time of the one before it");
        assert_eq!(shown[3], (">> saying 2".to_string(), 1_600_000_120));
        assert_eq!((shown[60].0.as_str(), shown[99].0.as_str(), shown[99].1), ("line 0", "line 39", 1_600_000_000 + 59 * 60));
        assert_eq!(whole.auto_title.as_deref(), Some("saying 0"));
    }

    #[test]
    fn a_long_paragraph_is_brought_back_whole_of_the_person_and_of_the_program() {
        let long = "한글 문단 ".repeat(3000);
        assert_eq!(turn_lines(true, &long), [format!(">> {long}")]);
        assert_eq!(turn_lines(false, &long), [long]);
    }

    #[test]
    fn a_page_of_agys_store_has_no_more_lines_for_a_saying_than_the_step_has_numbers_and_says_what_is_left_out() {
        let text = |n: usize| (0..n).map(|k| format!("l{k}\n")).collect::<String>();
        assert_eq!(page_lines(true, &text(16)).last().unwrap(), ">>   l15");
        let cut = page_lines(true, &text(20));
        assert_eq!((cut.len(), cut[15].as_str()), (lico_agy_store::LINES, ">>   (5 more lines of this are not shown here)"));
    }

    /// A home whose sessions tree holds the frames `bytes` as the compressed record of `id`.
    fn packed_home(id: &str, bytes: &[u8]) -> PathBuf {
        let home = std::env::temp_dir().join(format!("lico_seed_{}", lico_util::random::random_hex(6)));
        let dir = home.join("sessions").join("2026").join("11").join("01");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("rollout-2026-11-01T10-00-00-{id}.jsonl.zst")), bytes).unwrap();
        home
    }

    #[test]
    fn the_past_of_a_resumed_compressed_conversation_is_read_from_its_stream_in_order_and_is_nothing_when_it_cannot_be_read() {
        let whole = lico_zstd::testing::fixture("codex_400");
        let home = packed_home(PACKED_ID, whole);
        let turns = packed_turns(&home, PACKED_ID, MAX_SEED_DECODED);
        assert_eq!(turns.len(), 800, "400 questions and 400 answers");
        assert!(turns[0].0 && turns[0].1 == "question number 0 about the old build", "{:?}", turns[0]);
        assert!(!turns[799].0 && turns[799].1 == "answer number 399 about the old build", "{:?}", turns[799]);
        assert!(turns.iter().all(|t| t.2.is_some()), "each saying has its time");
        assert!(packed_turns(&home, "1f3a9c52-1111-4222-8333-444455556666", MAX_SEED_DECODED).is_empty(), "no such conversation");
        assert!(packed_turns(&home, PACKED_ID, 150_362).is_empty(), "a record that decodes to more than the bound shows no past, not the first part of it");
        assert_eq!(packed_turns(&home, PACKED_ID, 150_363).len(), 800, "and one that decodes to the bound is read whole");
        let cut = packed_home(PACKED_ID, &whole[..whole.len() / 2]);
        assert!(packed_turns(&cut, PACKED_ID, MAX_SEED_DECODED).is_empty(), "a record that is cut off shows no past, not the first half of it");
        std::fs::remove_dir_all(&home).unwrap();
        std::fs::remove_dir_all(&cut).unwrap();
    }

    #[test]
    fn what_a_follower_looks_for_is_a_plain_record_and_never_a_compressed_one() {
        let home = packed_home(PACKED_ID, lico_zstd::testing::fixture("codex_one"));
        assert_eq!(locate_codex_file(&home, PACKED_ID), None, "a compressed file has no byte position to follow from");
        let day = home.join("sessions").join("2026").join("11").join("01");
        let plain = day.join(format!("rollout-2026-11-01T10-00-00-{PACKED_ID}.jsonl"));
        std::fs::write(&plain, "{}\n").unwrap();
        assert_eq!(locate_codex_file(&home, PACKED_ID), Some(plain), "the plain record that Codex writes when the conversation goes on is found");
        std::fs::remove_dir_all(&home).unwrap();
    }

    /// What was said and by whom, without the times (those have their own tests).
    fn said_in(provider: &str, reader: impl Read) -> Vec<(bool, String)> {
        read_turns_from_jsonl(provider, reader).into_iter().map(|(user, text, _)| (user, text)).collect()
    }

    #[test]
    fn a_command_with_words_is_no_title_of_a_resumed_claude_chat_and_the_first_words_of_the_person_are() {
        let text = r#"{"type":"user","message":{"role":"user","content":"<command-name>/model</command-name>\n<command-message>model</command-message>\n<command-args></command-args>"}}
{"type":"user","message":{"role":"user","content":"<command-name>/orchestration</command-name>\n<command-args>fix the bug</command-args>"}}
{"type":"user","message":{"role":"user","content":"plan the release"}}
"#;
        let turns = said_in("claude", std::io::Cursor::new(text.as_bytes().to_vec()));
        assert_eq!(turns.iter().filter(|(user, _)| *user).find_map(|(_, first)| derive_auto_title(first)).as_deref(), Some("plan the release"), "a command with words is no title, as before");
    }

    #[test]
    fn a_saying_without_a_time_takes_the_one_before_it_and_the_first_takes_the_next_and_none_at_all_is_none() {
        let turn = |at: Option<u64>| (true, "x".to_string(), at);
        assert_eq!(filled(&[turn(None), turn(Some(5)), turn(None), turn(Some(9)), turn(None)]), vec![Some(5), Some(5), Some(5), Some(9), Some(9)]);
        assert_eq!(filled(&[turn(None), turn(None)]), vec![None, None], "no time anywhere: the lines are stamped as they are written, as before");
        assert!(filled(&[]).is_empty());
    }

    #[test]
    fn a_record_longer_than_the_limit_is_read_from_its_end() {
        let line = |n: usize| format!("{{\"type\":\"user\",\"message\":{{\"role\":\"user\",\"content\":\"question {n:06} {}\"}}}}\n", "x".repeat(1000));
        let mut record = String::new();
        let mut n = 0;
        while (record.len() as u64) < MAX_SEED_BYTES * 3 {
            record.push_str(&line(n));
            n += 1;
        }
        let turns = said_in("claude", tail_of(std::io::Cursor::new(record.clone().into_bytes())));
        let last = format!("question {:06}", n - 1);
        assert!(turns.last().is_some_and(|(_, text)| text.starts_with(&last)), "the end of the conversation opens: {:?}", turns.last().map(|t| &t.1[..20]));
        assert!(turns.iter().all(|(_, text)| !text.starts_with("question 000000")), "and not the front of it");
        assert!(turns.len() > 24 && (turns.len() as u64) * 1000 < MAX_SEED_BYTES * 2, "{} turns, the cut line is dropped, not read", turns.len());
        let short = said_in("claude", tail_of(std::io::Cursor::new(line(1).into_bytes())));
        assert_eq!(short.len(), 1, "a record shorter than the limit is read whole");
    }

    #[test]
    fn a_cut_that_falls_inside_a_letter_of_three_bytes_costs_only_the_cut_line() {
        let line = |n: usize| format!("{{\"type\":\"user\",\"message\":{{\"role\":\"user\",\"content\":\"질문 {n:06} {}\"}}}}\n", "가".repeat(300));
        for pad in 0..3 {   // the front of the record moves by one byte each time, so the cut falls on each of the three bytes of a letter
            let mut record = "x".repeat(pad);
            record.push('\n');
            let mut n = 0;
            while (record.len() as u64) < MAX_SEED_BYTES * 3 {
                record.push_str(&line(n));
                n += 1;
            }
            let turns = said_in("claude", tail_of(std::io::Cursor::new(record.into_bytes())));
            assert!(turns.last().is_some_and(|(_, text)| text.starts_with(&format!("질문 {:06}", n - 1))), "pad {pad}: the end of the conversation opens");
            assert!(turns.len() > 24, "pad {pad}: {} turns, only the cut line is lost", turns.len());
        }
    }

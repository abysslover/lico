use super::*;

/// Each test uses ids of its own: the lists are the host's, and the tests run side by side.
fn ask(bot: &str, since: u64) -> Ask {
    Ask { bot: bot.into(), session: format!("s-of-{bot}"), text: format!("words for {bot}"), since }
}

#[test]
fn a_command_is_a_slash_at_the_very_start_and_the_plain_name_after_it_up_to_the_first_blank() {
    for (text, name) in [
        ("/compact", "compact"),
        ("/compact now", "compact"),
        ("/clear\nand then some", "clear"),
        ("/new\tx", "new"),
        ("/a", "a"),
        ("/pr-comments", "pr-comments"),
        ("/my_command2 with words", "my_command2"),
        ("/abcdefghijklmnopqrstuvwxyz012345", "abcdefghijklmnopqrstuvwxyz012345"), // 32 characters: the longest
        ("/compact 컴팩트", "compact"),
    ] {
        assert_eq!(command(text), Some(name), "{text:?}");
    }
}

#[test]
fn what_is_no_command_is_not_heard() {
    for text in [
        "", "/", "/ compact", " /compact", "\n/compact", "compact", "say /compact", "//compact", "/etc/hosts", "/etc/hosts is wrong", "/compact.", "/Compact", "/a:b", "/컴팩트", "/compact\u{7f}", "/a@b",
        "/abcdefghijklmnopqrstuvwxyz0123456", // 33 characters: one too many
        "@other /compact",
    ] {
        assert_eq!(command(text), None, "{text:?}");
    }
}

#[test]
fn the_pace_is_ten_minutes_and_two_and_the_environment_can_only_make_it_shorter() {
    assert_eq!(pace_from(None, None), Pace { spacing_ms: 600_000, patience_ms: 120_000 });
    assert_eq!(pace_from(Some("5000"), Some("1000")), Pace { spacing_ms: 5_000, patience_ms: 1_000 });
    assert_eq!(pace_from(Some("600000"), Some("120000")), Pace { spacing_ms: 600_000, patience_ms: 120_000 }, "the longest is the default itself");
    for refused in ["999", "600001", "-5", "ten", "", "5 000"] {
        assert_eq!(pace_from(Some(refused), None).spacing_ms, 600_000, "spacing {refused:?}");
    }
    for refused in ["999", "120001", "0", "soon"] {
        assert_eq!(pace_from(None, Some(refused)).patience_ms, 120_000, "patience {refused:?}");
    }
}

#[test]
fn a_bot_is_asked_once_in_the_spacing_and_each_bot_has_its_turn_of_its_own() {
    let (one, two) = ("spacing-one", "spacing-two");
    let spacing = 600_000;
    assert_eq!(take_turn(one, 1_000_000, spacing), Ok(()));
    assert_eq!(take_turn(one, 1_000_000, spacing), Err(600_000), "the same moment");
    assert_eq!(take_turn(one, 1_300_000, spacing), Err(300_000), "half of the spacing has passed: the rest is told");
    assert_eq!(take_turn(one, 1_599_999, spacing), Err(1), "a millisecond short");
    assert_eq!(take_turn(two, 1_300_000, spacing), Ok(()), "another Bot is not held back by this one");
    assert_eq!(take_turn(one, 1_600_000, spacing), Ok(()), "exactly the spacing after: allowed, and it starts the next wait");
    assert_eq!(take_turn(one, 1_600_001, spacing), Err(599_999));
    assert_eq!(take_turn(two, 1_000_000, spacing), Err(600_000), "a clock that went back counts as no time passed");
}

#[test]
fn the_wait_a_person_is_told_is_in_whole_seconds_rounded_up() {
    for (ms, told) in [(0, 0), (1, 1), (999, 1), (1_000, 1), (1_001, 2), (599_999, 600), (600_000, 600)] {
        assert_eq!(seconds(ms), told, "{ms} ms");
    }
}

#[test]
fn an_ask_that_is_dropped_gives_the_turn_back() {
    let bot = "give-back";
    assert_eq!(take_turn(bot, 5_000_000, 600_000), Ok(()));
    assert!(take_turn(bot, 5_000_001, 600_000).is_err());
    give_back(bot);
    assert_eq!(take_turn(bot, 5_000_002, 600_000), Ok(()), "asked again at once");
    give_back("never-asked"); // nothing to give back is no error
}

#[test]
fn an_ask_waits_in_the_list_one_for_each_bot_until_it_is_settled() {
    let (a, b) = ("list-a", "list-b");
    queue(ask(a, 10));
    queue(ask(b, 20));
    let mine: Vec<Ask> = waiting().into_iter().filter(|x| x.bot == a || x.bot == b).collect();
    assert_eq!(mine, vec![ask(a, 10), ask(b, 20)], "oldest first");
    queue(Ask { text: "newer words".into(), since: 30, ..ask(a, 0) });
    let mine: Vec<Ask> = waiting().into_iter().filter(|x| x.bot == a || x.bot == b).collect();
    assert_eq!(mine, vec![ask(b, 20), Ask { text: "newer words".into(), since: 30, ..ask(a, 0) }], "a Bot has one ask: the later one takes the place of the earlier");
    assert!(settle(a) && settle(b));
    assert!(!settle(a), "it is settled once");
    assert!(waiting().iter().all(|x| x.bot != a && x.bot != b));
}

#[test]
fn the_words_of_an_ask_name_the_command_the_session_the_program_and_the_folder_and_tell_what_to_do_with_the_note() {
    let text = ask_text("14:05", &Why::Command { name: "compact", session: "s0000000000000012", program: "claude", folder: "/work/alpha/sub" });
    let (head, body) = text.split_once('\n').unwrap();
    assert_eq!(head, "[from lico | 14:05 | note update]");
    for needed in ["The person ran /compact in session s0000000000000012 (claude, folder /work/alpha/sub)", "action memory", "action find with kind chats, then chat", "action remember", "the whole note", "48 KiB", "do nothing else"] {
        assert!(body.contains(needed), "{needed:?} is missing from {body:?}");
    }
    assert!(!body.contains('\n') && text.len() < 1_200, "one line after the head, and short: {} bytes", text.len());
}

#[test]
fn the_folder_in_an_ask_has_no_control_character_and_is_cut() {
    let text = ask_text("09:00", &Why::Command { name: "clear", session: "s1", program: "codex", folder: "/w\nork\u{1b}[31m\r\u{0}x" });
    assert_eq!(text.matches('\n').count(), 1, "only the end of the head is a line end: {text:?}");
    assert!(text.chars().all(|c| !c.is_control() || c == '\n'), "{text:?}");
    assert!(text.contains("folder /w ork [31m  x)"), "{text:?}");
    let long = "a".repeat(500);
    let text = ask_text("09:00", &Why::Command { name: "clear", session: "s1", program: "codex", folder: &long });
    assert!(text.contains(&"a".repeat(200)) && !text.contains(&"a".repeat(201)), "the folder is cut at 200 characters");
    let korean = "가".repeat(300);
    let text = ask_text("09:00", &Why::Command { name: "clear", session: "s1", program: "codex", folder: &korean });
    assert!(text.contains(&"가".repeat(200)) && !text.contains(&"가".repeat(201)), "200 characters, not 200 bytes");
}

#[test]
fn the_words_of_an_ask_by_hand_name_no_session_and_no_command() {
    let text = ask_text("23:59", &Why::ByHand);
    let (head, body) = text.split_once('\n').unwrap();
    assert_eq!(head, "[from lico | 23:59 | note update]");
    assert!(body.starts_with("The person asked you to bring your note up to date now (lico bot refresh)"), "{body:?}");
    for needed in ["action memory", "action find, then chat", "action remember", "48 KiB", "do nothing else"] {
        assert!(body.contains(needed), "{needed:?} is missing from {body:?}");
    }
    assert!(!body.contains("session s") && !body.contains("The person ran") && !body.contains('\n'), "{body:?}");
}

#[test]
fn a_lock_that_a_panic_poisoned_is_used_all_the_same() {
    // a listener may never stop an input: a thread that panicked while it held the lists leaves them usable
    let _ = std::thread::spawn(|| {
        let _last = LAST.lock().unwrap();
        let _waiting = WAITING.lock().unwrap();
        panic!("a listener that failed (this line is the test's own)");
    })
    .join();
    assert!(LAST.is_poisoned() && WAITING.is_poisoned());
    assert_eq!(take_turn("after-a-panic", 7_000_000, 600_000), Ok(()));
    queue(ask("after-a-panic", 1));
    assert!(waiting().iter().any(|x| x.bot == "after-a-panic") && settle("after-a-panic"));
    give_back("after-a-panic");
}

#[test]
fn the_head_of_a_note_update_is_the_one_the_start_note_of_a_bot_describes() {
    // the start note of a Bot (`lico_bots::bots::note_for`) says that an update begins "[from lico | " and says "note update"; moved here from the test of the note when the record became a component
    let ask = ask_text("00:00", &Why::ByHand);
    let head = ask.lines().next().unwrap();
    assert!(head.starts_with("[from lico | ") && head.contains("note update"), "{head}");
}

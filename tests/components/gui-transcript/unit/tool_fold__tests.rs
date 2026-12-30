use super::*;
use crate::transcript::compute_visible_transcript;
use std::collections::VecDeque;

#[test]
fn tool_and_command_cards_collapse_by_default_and_expand_when_toggled_by_head_seq() {
    let raw: VecDeque<(i64, String)> = [
        ">> 안녕하세요",
        "[tool] mcp__lico__send",
        "> [to sf87442] 날씨 알려줘",
        "> {\"sent\":true}",
        "응답을 기다리는 중입니다.",
        "$ cargo test -q",
        "test result: FAILED",
        "[exit 1]",
        "[patch] 2 change(s)",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, s)| ((i + 10) as i64, s.to_string()))
    .collect();

    let base = compute_visible_transcript(&raw, raw.len(), false);
    let mut expanded = HashSet::new();
    let folded = apply(base.clone(), &expanded, "s1");
    let texts: Vec<&str> = folded.iter().map(|e| e.2.as_str()).collect();
    assert_eq!(
        texts,
        vec![
            ">> 안녕하세요",
            "\u{25b8} [tool] mcp__lico__send  / 3 lines",
            "응답을 기다리는 중입니다.",
            "\u{25b8} $ cargo test -q  / error (3 lines)",
            "\u{25b8} [patch] 2 change(s)",
        ]
    );
    assert_ne!(folded[1].3 & ROLE_TOOL_FOLDED, 0);
    assert_ne!(folded[3].3 & ROLE_ERR_ROW, 0);

    // Toggle `[tool] mcp__lico__send` (raw_idx = 1 -> seq = 11)
    let seq = card_head_seq_for_raw(&base, 1).unwrap();
    assert_eq!(seq, 11);
    expanded.insert(("s1".to_string(), seq));
    let opened = apply(base.clone(), &expanded, "s1");
    let opened_texts: Vec<&str> = opened.iter().map(|e| e.2.as_str()).collect();
    assert_eq!(
        opened_texts,
        vec![
            ">> 안녕하세요",
            "\u{25be} [tool] mcp__lico__send",
            "> [to sf87442] 날씨 알려줘",
            "> {\"sent\":true}",
            "응답을 기다리는 중입니다.",
            "\u{25b8} $ cargo test -q  / error (3 lines)",
            "\u{25b8} [patch] 2 change(s)",
        ]
    );
    assert_ne!(opened[1].3 & ROLE_TOOL_HEAD, 0);
    // Clicking any line inside the expanded card resolves back to the same `head_seq = 11`!
    assert_eq!(card_head_seq_for_raw(&base, 2), Some(11));
    assert_eq!(card_head_seq_for_raw(&base, 3), Some(11));
    assert_eq!(card_head_seq_for_raw(&base, 4), None);
}

/// The record of a Claude turn (an answer at the end of a session, 2026-12-01): a command is followed by result lines that all begin with `> `, and no exit note.
fn lines_of(raw: &[&str]) -> VecDeque<(i64, String)> {
    raw.iter().enumerate().map(|(i, s)| (i as i64, s.to_string())).collect()
}

#[test]
fn the_answer_that_follows_the_result_lines_of_a_command_is_the_agents_and_is_shown_when_the_cards_fold() {
    let raw = lines_of(&[
        ">> 너는 Bot 공간에 있나?",
        "[session started] model=claude-opus-5-5",
        "[tool] ToolSearch",
        "> ",
        "[tool] mcp__lico__sessions",
        "> {\"sessions\":[]}",
        "$ ls -la ~/state | head -5",
        "> total 88",
        "> drwx------ 13 u u 4096 .",
        "$ cd ~/state; python3 -c 'print(1)'",
        "> {",
        "> }",
        "> Shell cwd was reset to ~/ws",
        "아니요, 이 세션이 Bot 공간에 있다는 근거가 없어요.",
        "",
        "- 이 세션은 scratch 입니다.",
        "[turn completed]",
    ]);
    let base = compute_visible_transcript(&raw, raw.len(), false);
    for answer in ["아니요, 이 세션이 Bot 공간에 있다는 근거가 없어요.", "", "- 이 세션은 scratch 입니다."] {
        let role = base.iter().find(|e| e.2 == answer).expect(answer).3;
        assert_eq!(role & ROLE_BOX, 0, "{answer:?} is the agent's, not a line of the command card");
    }
    let folded = apply(base, &HashSet::new(), "s1");
    let texts: Vec<&str> = folded.iter().map(|e| e.2.as_str()).collect();
    assert_eq!(
        texts,
        vec![
            ">> 너는 Bot 공간에 있나?",
            "\u{25b8} [tool] ToolSearch  / 2 lines",
            "\u{25b8} [tool] mcp__lico__sessions  / 2 lines",
            "\u{25b8} $ ls -la ~/state | head -5  / 3 lines",
            "\u{25b8} $ cd ~/state; python3 -c 'print(1)'  / 4 lines",
            "아니요, 이 세션이 Bot 공간에 있다는 근거가 없어요.",
            "",
            "- 이 세션은 scratch 입니다.",
        ]
    );
}

#[test]
fn the_plain_output_of_a_command_that_prints_a_line_with_an_angle_stays_in_its_card_until_the_exit_note_also_after_a_card_of_result_lines() {
    let raw = lines_of(&["$ echo hi", "> hi", "$ diff a b", "1c1", "> new line", "2c2", "[exit 1]", "두 파일이 다르다는 뜻입니다."]);
    let base = compute_visible_transcript(&raw, raw.len(), false);
    let role = |text: &str| base.iter().find(|e| e.2 == text).expect(text).3;
    assert_eq!(role("1c1") & ROLE_BOX, ROLE_BOX);
    assert_eq!(role("> new line") & ROLE_BOX, ROLE_BOX);
    assert_eq!(role("2c2") & ROLE_BOX, ROLE_BOX, "the first line was plain, so the output is plain output: only the exit note ends the card");
    assert_ne!(role("[exit 1]") & ROLE_BOX_BOT, 0);
    assert_eq!(role("두 파일이 다르다는 뜻입니다.") & ROLE_BOX, 0);
    let folded = apply(base, &HashSet::new(), "s1");
    let texts: Vec<&str> = folded.iter().map(|e| e.2.as_str()).collect();
    assert_eq!(texts, vec!["\u{25b8} $ echo hi  / 2 lines", "\u{25b8} $ diff a b  / error (5 lines)", "두 파일이 다르다는 뜻입니다."]);
}

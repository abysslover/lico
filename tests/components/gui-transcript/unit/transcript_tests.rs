use super::*;

#[test]
fn internal_control_events_are_classified_for_hiding_while_errors_tools_forged_lines_and_prompts_stay_visible() {
    for ctrl in [
        "[session started]",
        "[session started] model=claude-sonnet-4-5",
        "[session closed]",
        "[provider reconnected]",
        "[provider disconnected]",
        "[turn started]",
        "[turn completed]",
        "[waiting for the person]",
        "[exit 0]",
        "[account changed]",
        "[continued yes]",
        "[continued no]",
    ] {
        assert_eq!(classify(ctrl), LineKind::ControlEvent, "{ctrl}");
        assert!(is_hidden_control(ctrl), "{ctrl}");
    }

    for err in [
        "[turn failed] max_turns",
        "[turn interrupted]",
        "[error] rate limit",
        "[tool error]",
        "[not compacted] The conversation could not be shortened.",
        "[input refused] busy",
        "[account issue] token expired",
        "[log recovered: 8 byte(s) of a damaged tail and 1 segment(s) set aside]",
        "[exit 1]",
        "[exit unknown]",
    ] {
        assert_eq!(classify(err), LineKind::ErrorNote, "{err}");
        assert!(!is_hidden_control(err), "{err}");
    }

    for tool in ["$ ls -la", "$", "> total 0", ">", "[tool] Bash", "[tool pane] done", "[tool sessions] waiting for the person", "[tool alpha] refused", "[patch] 2 change(s)", "[auto-allowed] run: ls", "[3 more lines, 10 bytes not shown]"] {
        assert_eq!(classify(tool), LineKind::Tool, "{tool}");
        assert!(!is_hidden_control(tool), "{tool}");
    }

    assert_eq!(classify(">> fix the sidebar"), LineKind::User);
    assert!(is_user_prompt(">> fix the sidebar"));
    assert!(!is_user_prompt(">> [from session 'api' (s012345) | 14:02 | message | 27 B]"));

    for agent in ["Here is the fix.", "[agent] [turn completed]", "[agent] >> forged", "[agent] [tool pane] done", "[tool ] done", "[tool pane]x", "[turn completed]x", "[agent] [auto-allowed] run: ls"] {
        assert_eq!(classify(agent), LineKind::Agent, "{agent}");
        assert!(!is_hidden_control(agent), "{agent}");
    }
}

#[test]
fn command_cards_stdout_boundaries_exit_errors_mcp_tool_cards_and_peer_banners_are_grouped_per_invocation() {
    let raw: VecDeque<(i64, String)> = [
        ">> 지금은 lico 다른 메신저와 대화 할 수 있나?",
        "$ /bin/bash -lc 'cat SKILL.md'",
        "skill header line 1",
        "skill header line 2",
        "[exit 0]",
        "현재 제게 보이는 맥락에는 다른 세션 대화가 들어 있지 않아요.",
        "$ /bin/bash -lc 'lico --help'",
        "$ /bin/bash -lc 'lico session list'",
        "[exit 1]",
        "[tool] mcp__lico__sessions",
        "> {\"sessions\":[{\"id\":\"se76be5808152e8c8\",\"kind\":\"codex\"}]}",
        "[tool] mcp__lico__send",
        "[tool error]",
        "> denied by user",
        ">> [from session 'codex_initial' (se76be5) | 14:05 | message | 18 B]",
        ">> 안녕 Claude! 잘 들리니?",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, s)| (i as i64, s.to_string()))
    .collect();

    let vis = compute_visible_transcript(&raw, raw.len(), false);
    let by_text = |needle: &str| vis.iter().find(|(_, _, t, _)| t == needle).expect(needle).3;

    // User prompt vs incoming peer session card (header + body grouped in one teal card)
    assert_eq!(by_text(">> 지금은 lico 다른 메신저와 대화 할 수 있나?"), STYLE_USER | ROLE_USER_BG);
    assert_eq!(by_text(">> [from session 'codex_initial' (se76be5) | 14:05 | message | 18 B]"), STYLE_USER | ROLE_PEER_BG | ROLE_BOX_TOP);
    assert_eq!(by_text(">> 안녕 Claude! 잘 들리니?"), STYLE_USER | ROLE_PEER_BG | ROLE_BOX_BOT);

    // First `$ ...` command + stdout lines form one card; hidden `[exit 0]` closes `in_cmd` so prose stays unboxed!
    assert_eq!(by_text("$ /bin/bash -lc 'cat SKILL.md'"), STYLE_CMD | ROLE_BOX | ROLE_BOX_TOP);
    assert_eq!(by_text("skill header line 1"), STYLE_CMD_OUT | ROLE_BOX);
    assert_eq!(by_text("skill header line 2"), STYLE_CMD_OUT | ROLE_BOX | ROLE_BOX_BOT);
    assert!(vis.iter().all(|(_, _, t, _)| t != "[exit 0]"));
    assert_eq!(by_text("현재 제게 보이는 맥락에는 다른 세션 대화가 들어 있지 않아요."), STYLE_AGENT);

    // Back-to-back `$ ...` invocations split into separate cards, and `[exit 1]` gets error row + bottom border
    assert_eq!(by_text("$ /bin/bash -lc 'lico --help'"), STYLE_CMD | ROLE_BOX | ROLE_BOX_TOP | ROLE_BOX_BOT);
    assert_eq!(by_text("$ /bin/bash -lc 'lico session list'"), STYLE_CMD | ROLE_BOX | ROLE_BOX_TOP);
    assert_eq!(by_text("[exit 1]"), STYLE_EXIT_ERR | ROLE_BOX | ROLE_BOX_BOT | ROLE_ERR_ROW);

    // Consecutive `[tool] ...` invocations also split into distinct cards, with `[tool error]` highlighted
    assert_eq!(by_text("[tool] mcp__lico__sessions"), STYLE_TOOL | ROLE_BOX | ROLE_BOX_TOP);
    assert_eq!(by_text("> {\"sessions\":[{\"id\":\"se76be5808152e8c8\",\"kind\":\"codex\"}]}"), STYLE_TOOL | ROLE_BOX | ROLE_BOX_BOT);
    assert_eq!(by_text("[tool] mcp__lico__send"), STYLE_TOOL | ROLE_BOX | ROLE_BOX_TOP);
    assert_eq!(by_text("[tool error]"), STYLE_EXIT_ERR | ROLE_BOX | ROLE_ERR_ROW);
    assert_eq!(by_text("> denied by user"), STYLE_TOOL | ROLE_BOX | ROLE_BOX_BOT);

    let base = AttrsList::new(&cosmic_text::Attrs::new());
    assert_eq!(tint(base.clone(), "$ echo hi").defaults().color_opt, Some(CMD_TEXT_INK));
    assert_eq!(tint(base.clone(), ">> user prompt").defaults().color_opt, Some(USER_INK));
    assert_eq!(tint_role(base.clone(), ">> 안녕 Claude! 잘 들리니?", by_text(">> 안녕 Claude! 잘 들리니?")).defaults().color_opt, Some(PEER_INK));
    assert_ne!(PEER_INK, USER_INK, "incoming peer card text must not share human blue ink");
    assert_eq!(tint_role(base, "skill header line 1", by_text("skill header line 1")).defaults().color_opt, Some(CMD_OUT_INK));
}

#[test]
fn unsolicited_peer_turn_and_host_notice_hide_while_peer_reply_card_and_caller_turn_render_visibly() {
    let raw: VecDeque<(i64, String)> = [
        ">> 사용자가 직접 질문한 항목",
        "사람 질문에 대한 답변입니다.",
        "[turn completed]",
        "[peer turn started]",
        ">> [from session 'ClaudeMain' (sd220fe) | 05:31 | message | 121 B]",
        ">> 안녕하세요 Codex! 첫 줄입니다.",
        ">> 두 번째 줄입니다.",
        "[turn started]",
        "반갑습니다 Claude!",
        "[turn completed]",
        "[host notice]",
        ">> [from lico | 05:31 | approval 1]",
        ">> approved and done: 121 B delivered to session 'CodexWorker' (s999999) (inline); the receiver was idle",
        "[peer reply]",
        ">> [peer reply from 'CodexWorker' (s999999) | 05:31 | 24 B]",
        ">> 받았음.",
        "Codex로부터 답장이 도착했습니다.",
        "[turn completed]",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, s)| (i as i64, s.to_string()))
    .collect();

    let vis = compute_visible_transcript(&raw, raw.len(), false);
    let texts: Vec<String> = vis.iter().map(|(_, _, t, _)| t.clone()).collect();
    assert_eq!(
        texts,
        vec![
            ">> 사용자가 직접 질문한 항목",
            "사람 질문에 대한 답변입니다.",
            ">> [from session 'ClaudeMain' (sd220fe) | 05:31 | message | 121 B]",
            ">> [peer reply from 'CodexWorker' (s999999) | 05:31 | 24 B]",
            ">> 받았음.",
            "Codex로부터 답장이 도착했습니다.",
        ]
    );
    let by_text = |needle: &str| vis.iter().find(|(_, _, t, _)| t == needle).expect(needle).3;
    assert_eq!(by_text(">> [peer reply from 'CodexWorker' (s999999) | 05:31 | 24 B]"), STYLE_USER | ROLE_PEER_BG | ROLE_BOX_TOP);
    assert_eq!(by_text(">> 받았음."), STYLE_USER | ROLE_PEER_BG | ROLE_BOX_BOT);
    assert_eq!(by_text("Codex로부터 답장이 도착했습니다."), STYLE_AGENT);
    let shown = compute_visible_transcript(&raw, raw.len(), true);
    assert_eq!(shown.len(), raw.len());
}

#[test]
fn local_named_tool_lines_form_foldable_cards_separate_from_assistant_replies_and_highlight_refusals() {
    use std::collections::HashSet;

    let raw: VecDeque<(i64, String)> = [
        ">> check pane",
        "checking",
        "[tool pane] done",
        "[tool alpha] refused",
        "answer line",
        "[turn completed]",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, s)| (i as i64, s.to_string()))
    .collect();

    let vis = compute_visible_transcript(&raw, raw.len(), false);
    let texts: Vec<&str> = vis.iter().map(|(_, _, t, _)| t.as_str()).collect();
    assert_eq!(texts, vec![">> check pane", "checking", "[tool pane] done", "[tool alpha] refused", "answer line"]);

    assert_eq!(vis[2].3, STYLE_TOOL | ROLE_BOX | ROLE_BOX_TOP | ROLE_BOX_BOT);
    assert_eq!(vis[3].3, STYLE_EXIT_ERR | ROLE_BOX | ROLE_BOX_TOP | ROLE_BOX_BOT | ROLE_ERR_ROW);
    assert_eq!(vis[4].3, STYLE_AGENT);
    assert_eq!(kind_of(vis[2].3), Kind::Command);
    assert_eq!(kind_of(vis[4].3), Kind::Response);
    assert!(crate::blocks::starts_block(Some(vis[2].3), vis[3].3));
    assert!(crate::blocks::starts_block(Some(vis[3].3), vis[4].3));

    let folded = crate::tool_fold::apply(vis.clone(), &HashSet::new(), "s1");
    assert_eq!(folded[2].2, "\u{25b8} [tool pane] done");
    assert_eq!(folded[2].3, STYLE_TOOL_FOLD | ROLE_BOX | ROLE_BOX_TOP | ROLE_BOX_BOT | ROLE_TOOL_FOLDED);
    assert_eq!(folded[3].2, "\u{25b8} [tool alpha] refused  / error");
    assert_eq!(folded[3].3, STYLE_EXIT_ERR | ROLE_BOX | ROLE_BOX_TOP | ROLE_BOX_BOT | ROLE_TOOL_FOLDED | ROLE_ERR_ROW);

    let base = AttrsList::new(&cosmic_text::Attrs::new());
    let done_tinted = tint_role(base.clone(), &vis[2].2, vis[2].3);
    assert!(done_tinted.spans_iter().any(|(r, a)| *r == (0..11) && a.color_opt == Some(TOOL_BADGE_INK)));
    let folded_tinted = tint_role(base, &folded[2].2, folded[2].3);
    assert!(folded_tinted.spans_iter().any(|(r, a)| *r == (0..15) && a.color_opt == Some(TOOL_BADGE_INK)));
}

#[test]
fn local_named_tool_cards_group_args_and_results_fold_into_one_pill_and_expand_with_action_tag() {
    use std::collections::HashSet;

    let raw: VecDeque<(i64, String)> = [
        ">> check pwd",
        "[tool pane] done (type)",
        "> args: {\"action\":\"type\",\"tab\":\"t1\",\"text\":\"pwd\"}",
        "> result: {\"ok\":true,\"reply\":{\"written\":3}}",
        "[tool pane] refused (open)",
        "> args: {\"action\":\"open\"}",
        "> result: error: denied",
        "done checking.",
        "[turn completed]",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, s)| (i as i64, s.to_string()))
    .collect();

    let vis = compute_visible_transcript(&raw, raw.len(), false);
    assert_eq!(vis.len(), 8);
    assert_eq!(vis[1].3, STYLE_TOOL | ROLE_BOX | ROLE_BOX_TOP);
    assert_eq!(vis[2].3, STYLE_TOOL | ROLE_BOX);
    assert_eq!(vis[3].3, STYLE_TOOL | ROLE_BOX | ROLE_BOX_BOT);
    assert_eq!(vis[4].3, STYLE_EXIT_ERR | ROLE_BOX | ROLE_BOX_TOP | ROLE_ERR_ROW);
    assert_eq!(vis[5].3, STYLE_TOOL | ROLE_BOX);
    assert_eq!(vis[6].3, STYLE_TOOL | ROLE_BOX | ROLE_BOX_BOT);
    assert_eq!(vis[7].3, STYLE_AGENT);
    assert!(crate::blocks::starts_block(Some(vis[6].3), vis[7].3));

    let folded = crate::tool_fold::apply(vis.clone(), &HashSet::new(), "s1");
    assert_eq!(folded.len(), 4);
    assert_eq!(folded[1].2, "\u{25b8} [tool pane] done (type)  / 3 lines");
    assert_eq!(folded[1].3, STYLE_TOOL_FOLD | ROLE_BOX | ROLE_BOX_TOP | ROLE_BOX_BOT | ROLE_TOOL_FOLDED);
    assert_eq!(folded[2].2, "\u{25b8} [tool pane] refused (open)  / error (3 lines)");
    assert_eq!(folded[2].3, STYLE_EXIT_ERR | ROLE_BOX | ROLE_BOX_TOP | ROLE_BOX_BOT | ROLE_TOOL_FOLDED | ROLE_ERR_ROW);

    let expanded_set: HashSet<(String, i64)> = [("s1".to_string(), vis[1].1), ("s1".to_string(), vis[4].1)].into_iter().collect();
    let expanded = crate::tool_fold::apply(vis, &expanded_set, "s1");
    assert_eq!(expanded.len(), 8);
    assert_eq!(expanded[1].2, "\u{25be} [tool pane] done (type)");
    assert_eq!(expanded[2].2, "> args: {\"action\":\"type\",\"tab\":\"t1\",\"text\":\"pwd\"}");
    assert_eq!(expanded[3].2, "> result: {\"ok\":true,\"reply\":{\"written\":3}}");
    assert_eq!(expanded[4].2, "\u{25be} [tool pane] refused (open)");
    assert_eq!(expanded[4].3, STYLE_EXIT_ERR | ROLE_BOX | ROLE_BOX_TOP | ROLE_TOOL_HEAD | ROLE_ERR_ROW);
    assert_eq!(expanded[5].2, "> args: {\"action\":\"open\"}");
    assert_eq!(expanded[6].2, "> result: error: denied");
}

#[test]
fn filter_chat_only_drops_all_tool_command_patch_and_pane_cards_while_keeping_conversation() {
    let raw: VecDeque<(i64, String)> = [
        ">> user ask",
        ">> [from session 'peer' (s123456) | 14:02 | message | 10 B]",
        ">> peer ask",
        "checking files",
        "$ ls -la",
        "total 8",
        "[exit 0]",
        "[tool] mcp__lico__sessions",
        "> {\"sessions\":[]}",
        "[tool error]",
        "> denied",
        "[patch] 2 change(s)",
        "[tool pane] done (type)",
        "> args: {\"action\":\"type\"}",
        "> result: {\"ok\":true}",
        "[tool pane] refused (open)",
        "> args: {\"action\":\"open\"}",
        "> result: error: denied",
        "[error] transient notice",
        "final answer",
        "[turn completed]",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, s)| (i as i64, s.to_string()))
    .collect();

    let vis = compute_visible_transcript(&raw, raw.len(), false);
    let chat = filter_chat_only(vis);
    let texts: Vec<&str> = chat.iter().map(|(_, _, t, _)| t.as_str()).collect();
    assert_eq!(
        texts,
        vec![
            ">> user ask",
            ">> [from session 'peer' (s123456) | 14:02 | message | 10 B]",
            ">> peer ask",
            "checking files",
            "[error] transient notice",
            "final answer",
        ]
    );
}

#[test]
fn waiting_for_the_person_hides_in_normal_view_while_events_and_tool_cards_keep_it() {
    let raw: VecDeque<(i64, String)> = [
        ">> check dir",
        "[tool capture] waiting for the person",
        "[waiting for the person]",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, s)| (i as i64, s.to_string()))
    .collect();

    assert_eq!(classify("[tool capture] waiting for the person"), LineKind::Tool);
    let normal: Vec<String> = compute_visible_transcript(&raw, raw.len(), false).into_iter().map(|(_, _, t, _)| t).collect();
    assert_eq!(normal, vec![">> check dir", "[tool capture] waiting for the person"]);
    let with_events: Vec<String> = compute_visible_transcript(&raw, raw.len(), true).into_iter().map(|(_, _, t, _)| t).collect();
    assert_eq!(with_events, vec![">> check dir", "[tool capture] waiting for the person", "[waiting for the person]"]);
}

#[test]
fn what_the_host_allowed_by_itself_is_a_card_of_its_own_in_the_detail_view_and_not_there_in_the_chat() {
    let raw: VecDeque<(i64, String)> = [">> rename it", "[auto-allowed] run: ls", "[auto-allowed] run: pwd", "$ pwd", "> /work", "It is done.", "[agent] [auto-allowed] my own words"]
        .iter()
        .enumerate()
        .map(|(i, s)| (i as i64, s.to_string()))
        .collect();
    let vis = compute_visible_transcript(&raw, raw.len(), false);
    for text in ["[auto-allowed] run: ls", "[auto-allowed] run: pwd"] {
        let role = vis.iter().find(|e| e.2 == text).unwrap().3;
        assert_eq!(role, STYLE_TOOL | ROLE_BOX | ROLE_BOX_TOP | ROLE_BOX_BOT, "{text}: a card of one line");
    }
    let chat: Vec<String> = filter_chat_only(vis).into_iter().map(|e| e.2).collect();
    assert_eq!(chat, [">> rename it", "It is done.", "[agent] [auto-allowed] my own words"], "words of the agent are never hidden by how they begin");
}

#[test]
fn a_turn_the_person_stopped_is_over_for_a_peer_turn_too_and_what_is_said_after_it_is_shown() {
    let raw: VecDeque<(i64, String)> = ["[peer turn started]", ">> [from session 'Main' (sd220fe) | 05:31 | message | 5 B]", ">> hello", "half an answer", "[turn stopped]", "a word of the next turn", "[turn completed]"].into_iter().enumerate().map(|(i, s)| (i as i64, s.to_string())).collect();
    let texts: Vec<String> = compute_visible_transcript(&raw, raw.len(), false).into_iter().map(|(_, _, t, _)| t).collect();
    assert_eq!(texts, [">> [from session 'Main' (sd220fe) | 05:31 | message | 5 B]", "a word of the next turn"], "one line says who wrote; the rest is in the Call Room");
    assert_eq!(classify("[turn stopped]"), LineKind::ErrorNote, "the end of a turn that gave no answer, as an interrupted one is");
}

#[test]
fn the_head_of_a_reply_in_a_call_is_known_with_the_round_alone_and_with_the_limit_it_had_before() {
    let head = |round: &str| header_look(&format!(">> [peer reply from 'worker' (s012345) | 05:31 | 24 B | call c0a1b2c round {round}]")).is_some();
    for round in ["1", "5", "123", "1/4", "4/4"] {
        assert!(head(round), "{round}");
    }
    for round in ["", "/", "1/", "/4", "1/4/4", "x", "1x", "-1"] {
        assert!(!head(round), "{round:?}");
    }
}

#[test]
fn what_the_person_says_through_a_call_is_one_line_in_the_chat_of_its_reader() {
    let head = ">> [lico call 'A / B' (c0a1b2c) | from 'Pri-A' (s012345) | 14:02 | round 1 | OWNER-AUTHORIZED]";
    let Some(HeaderLook::Session(name)) = header_look(head) else { panic!("no header: {head}") };
    assert_eq!(&head[name], "Pri-A");
    for other in [head.replace("c0a1b2c", "x0a1b2c"), head.replace("round 1", "round x"), head.replace("14:02", "noon"), head.replace("OWNER-AUTHORIZED", "OK"), head[3..].to_string()] {
        assert_eq!(header_look(&other), None, "{other}");
    }
    let raw: VecDeque<(i64, String)> = ["[peer turn started]", head, ">> [message]", ">> a long text", "an answer", "[turn completed]"].iter().enumerate().map(|(i, t)| (i as i64, t.to_string())).collect();
    let shown: Vec<String> = compute_visible_transcript(&raw, raw.len(), false).into_iter().map(|e| e.2).collect();
    assert_eq!(shown, [head]);
}

fn seen(lines: &[&str]) -> Vec<(String, u16)> {
    let raw: VecDeque<(i64, String)> = lines.iter().enumerate().map(|(i, s)| (i as i64, s.to_string())).collect();
    compute_visible_transcript(&raw, raw.len(), false).into_iter().map(|(_, _, text, role)| (text, role)).collect()
}

const SENT_HEAD: &str = "<< [to session 'api' (s012345) | 10:08 | 9 B]";

#[test]
fn what_was_sent_to_a_session_is_a_card_of_its_own_and_two_messages_are_two_cards() {
    let got = seen(&["I ask it.", SENT_HEAD, "<< how long", "<< does it take", SENT_HEAD, "<< and why", "It was asked."]);
    let sent = STYLE_AGENT | ROLE_SENT_BG;
    let roles: Vec<u16> = got.iter().map(|(_, role)| *role).collect();
    assert_eq!(roles, [STYLE_AGENT, sent | ROLE_BOX_TOP, sent, sent | ROLE_BOX_BOT, sent | ROLE_BOX_TOP, sent | ROLE_BOX_BOT, STYLE_AGENT]);
    assert!(crate::blocks::starts_block(Some(roles[3]), roles[4]) && crate::blocks::starts_block(Some(roles[0]), roles[1]));
}

#[test]
fn what_was_sent_is_seen_in_a_turn_whose_other_lines_are_hidden_and_never_as_the_output_of_a_command() {
    let got = seen(&["[peer turn started]", ">> [from session 'api' (s012345) | 10:07 | message | 5 B]", ">> how?", "so it is", SENT_HEAD, "work", "[turn completed]", SENT_HEAD]);
    let texts: Vec<&str> = got.iter().map(|(text, _)| text.as_str()).collect();
    assert_eq!(texts, [">> [from session 'api' (s012345) | 10:07 | message | 5 B]", SENT_HEAD, SENT_HEAD]);
    let got = seen(&["$ lico session send api hello", SENT_HEAD, "<< hello", "said"]);
    assert_eq!(got[1].1 & (ROLE_SENT_BG | ROLE_BOX), ROLE_SENT_BG);
    assert_eq!(got[3].1, STYLE_AGENT, "the words after it are the agent's");
}

#[test]
fn what_the_person_writes_and_is_told_is_seen_whoever_else_writes_in_the_same_turn() {
    let texts = |lines: &[&str]| seen(lines).into_iter().map(|(text, _)| text).collect::<Vec<_>>();
    let head = ">> [from session 'api' (s012345) | 10:07 | message | 5 B]";
    let peers = ["[peer turn started]", head, ">> how?", "work for it", "[turn completed]"];
    // the person writes right after another session did (the owner's words of 2026-12-27: what was written was not to be seen)
    assert_eq!(texts(&["[peer turn started]", head, ">> how?", "[person]", ">> who leads?", "I do.", "[turn completed]"]), [head, ">> who leads?", "I do."]);
    assert_eq!(texts(&["[host notice]", ">> [from lico | 10:00 | restart]", "[person]", ">> who leads?", "I do."]), [">> who leads?", "I do."]);
    assert_eq!(texts(&["[peer reply]", ">> [peer reply from 'api' (s012345) | 05:31 | 24 B | call c0a1b2c round 1]", ">> so", "[person]", ">> mine"]).last().unwrap(), ">> mine");
    // another session writes into the turn of the person: the answer stays seen, up to the end of that turn
    let mut said = vec![">> who leads?", "I look."];
    said.extend(&peers[..3]);
    let mut sent = said.clone();
    sent.extend([SENT_HEAD, "I do."]);
    assert_eq!(texts(&sent), [">> who leads?", "I look.", head, SENT_HEAD, "I do."]);
    said.extend(["I do.", "[turn completed]"]);
    assert_eq!(texts(&said), [">> who leads?", "I look.", head, "I do."]);
    said.extend(peers);
    assert_eq!(texts(&said), [">> who leads?", "I look.", head, "I do.", head], "a turn of the other one alone stays in the Call Room");
}

#[test]
fn a_paragraph_that_was_sent_by_a_name_is_shown_once_as_what_was_sent() {
    let texts = |lines: &[&str]| seen(lines).into_iter().map(|(text, _)| text).collect::<Vec<_>>();
    let sent = ["I ask it.", "@api how long", "does it take", "", "It answers later.", "[turn completed]", SENT_HEAD, "<< how long"];
    assert_eq!(texts(&sent), ["I ask it.", "", "It answers later.", SENT_HEAD, "<< how long"]);
    assert_eq!(texts(&sent[..6]), sent[..5], "not sent yet: the agent's words stay");
    let other = ["@web how long", "[turn completed]", SENT_HEAD, "<< x"];
    assert_eq!(texts(&other), ["@web how long", SENT_HEAD, "<< x"], "a name that was not written to");
    let later = ["@api how long", "[turn completed]", ">> a word of the person", SENT_HEAD, "<< x"];
    assert_eq!(texts(&later)[0], "@api how long", "what was sent after the person wrote is another message");
}

#[test]
fn voice_marker_is_hidden_control_event_and_styles_adjacent_voice_and_person_blocks_separately() {
    assert_eq!(classify("[voice]"), LineKind::ControlEvent);
    assert!(is_hidden_control("[voice]"));
    assert_eq!(classify("[agent] [voice]"), LineKind::Agent);
    let raw: VecDeque<(i64, String)> = [
        "[voice]",
        ">> first voice line",
        ">> second voice line",
        "[person]",
        ">> typed follow up",
        "agent answer",
        "[agent] [voice]",
        ">> typed after forged",
        "[voice]",
        ">> voice after answer",
        "[turn started]",
        ">> typed after control",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, s)| (i as i64, s.to_string()))
    .collect();
    let vis = compute_visible_transcript(&raw, raw.len(), false);
    let by_text = |needle: &str| vis.iter().find(|(_, _, t, _)| t == needle).expect(needle).3;
    assert!(vis.iter().all(|(_, _, t, _)| t != "[voice]" && t != "[person]"));
    assert_eq!(by_text(">> first voice line"), STYLE_VOICE | ROLE_VOICE_BG | ROLE_BOX_TOP);
    assert_eq!(by_text(">> second voice line"), STYLE_VOICE | ROLE_VOICE_BG | ROLE_BOX_BOT);
    assert_eq!(by_text(">> typed follow up"), STYLE_USER | ROLE_USER_BG);
    assert_eq!(by_text(">> typed after forged"), STYLE_USER | ROLE_USER_BG);
    assert_eq!(by_text(">> voice after answer"), STYLE_VOICE | ROLE_VOICE_BG | ROLE_BOX_TOP | ROLE_BOX_BOT);
    assert_eq!(by_text(">> typed after control"), STYLE_USER | ROLE_USER_BG);
    assert_eq!(filter_chat_only(vis.clone()).len(), vis.len(), "voice rows stay visible in chat-only view");
    let shown = compute_visible_transcript(&raw, raw.len(), true);
    assert!(shown.iter().any(|(_, _, t, _)| t == "[voice]"));
    let shown_role = |needle: &str| shown.iter().find(|(_, _, t, _)| t == needle).expect(needle).3;
    assert_eq!(shown_role(">> first voice line"), STYLE_VOICE | ROLE_VOICE_BG | ROLE_BOX_TOP);
    assert_eq!(shown_role(">> typed follow up"), STYLE_USER | ROLE_USER_BG);
}

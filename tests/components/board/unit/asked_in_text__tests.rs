use super::*;

#[test]
fn a_question_that_waits_for_the_person_is_found_in_both_languages() {
    for text in [
        "두 가지 방법이 있습니다.\n1. 지금 고칩니다\n2. 나중에 고칩니다\n\n어느 쪽으로 진행할까요?",
        "정리했습니다. 이대로 커밋하고 푸시할까요?",
        "**결정해 주세요**: A 또는 B",
        "배포 승인이 필요합니다.",
        "A안과 B안 중 하나를 골라 주세요.",
        "어느 폴더에 둘지 알려 주시면 바로 진행하겠습니다.",
        "이 파일을 지워도 될까요?",
        "GPU 2번을 써도 되나요? 답을 주시면 돌리겠습니다.\n해도 되는지 결정 부탁드립니다.",
        "I found two causes. Should I fix both now?",
        "Which option do you prefer: A or B?",
        "The branch is ready. Would you like me to push it?",
        "Please choose one of the three.",
        "Both work. Let me know which one to use.",
        "정리했습니다. 원하시면 바로 통합 작업에 착수하겠습니다.",
        "필요하시면 이어서 배포까지 진행할 수 있습니다.",
        "두 모델의 통합 여부 등 다음 지시를 기다리겠습니다.",
        "원하시면 바로 `v0.0.2` 품질 고도화에 착수해 연동까지 마무리하겠습니다.",
        "원하시면 바로 `v0.0.2` 품질 고도화에 착수해 연동까지 마무리하겠습니다. 어떻게 진행할까요?",
        "If you want, I can start on the second part now.",
        "The plan is written. If you'd like, I'll implement it.",
    ] {
        assert!(asks(text), "{text}");
    }
}

#[test]
fn a_report_an_offer_and_a_question_of_what_is_ask_for_nothing() {
    for text in [
        "",
        "모두 끝났습니다. 검사 1132개가 통과했습니다.",
        "다른 머리 모양 비교 렌더가 필요하시면 말씀해 주세요.",
        "원하시면 표로 정리해 드릴까요?",
        "왜 이런 일이 생겼을까요? 원인은 캐시였습니다.",
        "결정하신 대로 A안으로 고쳤습니다.",
        "사용자가 선택해 주신 방식으로 바꿨습니다.",
        "Lico를 다시 시작한 뒤 화면을 확인해 주세요.",
        "결정은 대시보드에 올려 두었습니다.",
        "Done. All tests pass.",
        "If you want, I can also add a test. Should I need more data I will say so.",
        "Let me know if you want a table.",
        "모두 끝났습니다. 다음 지시를 기다리겠습니다.",
        "더 필요하신 것이 있으면 말씀해 주세요.",
        "빌드가 끝나기를 기다립니다.",
        "If you want, I can also show the numbers.",
        "The check is:\n```\necho 'Should I go on?'\n```\nIt passed.",
        "> 어느 쪽으로 할까요?\n이 질문에는 A로 답하셨습니다.",
    ] {
        assert!(!asks(text), "{text}");
    }
}

#[test]
fn only_the_end_of_an_answer_is_looked_at() {
    let long = format!("Should I go on?\n{}", "a line of the report\n".repeat(LAST_LINES));
    assert!(!asks(&long), "a question that the work went past");
    assert!(asks(&format!("{long}Should I go on?")));
}

#[test]
fn a_question_that_a_question_tool_left_in_the_text_is_found_whatever_its_words() {
    let left = "Two things are open.\nWhich database?\n- [1] (Recommended) SQLite\n- [2] Postgres";
    assert!(asks(left));
    assert!(asks("Name of the branch?\n- [1] a\n- [2] b\n\nColour of the button?\n- [1] red\n- [2] blue\n- [3] green\n"), "several questions, one under the other");
    for text in [left.replace("database?", "databases there are:"), left.replace("- [2]", "- [3]"), left.replace("\n- [2] Postgres", ""), format!("{left}\nI took SQLite and went on."), format!("```\n{left}\n```"), "- [1] a\n- [2] b".into()] {
        assert!(!asks(&text), "{text}");
    }
}

#[test]
fn the_words_name_the_dashboard_and_the_tool_in_one_line() {
    let said = start_words("mcp__lico__decision");
    assert!(said.contains("Dashboard") && said.contains("대시보드") && said.contains("mcp__lico__decision") && !said.contains('\n') && said.len() < 950, "{said}");
    for tool in ["`ask_question`", "`AskUserQuestion`", "`request_user_input`"] {
        assert!(said.contains(tool), "a skill may name the question tool of any of the programs: {said}");
    }
    assert!(reminder().contains("`decision`") && !asks(reminder()), "the reminder is no question of its own");
    assert!(reminder().contains("Nobody has answered it") && reminder().contains("no choice of the person"), "agy takes the next message for the answer to its question tool");
}

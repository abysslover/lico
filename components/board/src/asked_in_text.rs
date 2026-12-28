//! A question for the person that an agent left in the text of its answer, with no card (M31-P15, the owner's words of 2026-12-26: "every time I go there I have to write that it should be put on the
//! Dashboard"). Pure words: what an agent is told of the Dashboard when it starts (`start_words`), whether the end of an answer asks the person to decide (`asks`), and what the agent is told then
//! (`reminder`). The host decides when to look and tells it at most once (`ipc/dashboard_words.rs`).
//!
//! `asks` looks at the last lines only and errs on the quiet side: an offer of an extra ("if you like, I can make a table"), a question of what is or why, and a request to look at something ask for
//! no decision. An offer to begin the work itself ("if you like, I will start on it") does: the work stands still until the person says yes, whatever the shape of the sentence (M33-P20).

/// How many of the last lines that say something are looked at.
const LAST_LINES: usize = 12;

/// Korean words of a question that asks for a yes or a choice, with no spaces (the writing of spaces varies).
const KO_QUESTION: &[&str] = &["할까요", "될까요", "갈까요", "둘까요", "볼까요", "릴까요", "을까요", "울까요", "길까요", "하시겠", "주시겠", "시겠습니까", "원하시나요", "원하십니까", "원하세요", "해도되", "어느쪽", "어느것", "어떤방향", "어떤방식", "어떤안"];
/// A question with one of these asks what is or why, not for a decision.
const KO_NO_DECISION: &[&str] = &["왜", "무엇일까요", "있을까요", "없을까요", "않을까요", "였을까요", "했을까요"];
/// Korean words that ask for a decision without a question mark.
const KO_REQUEST: &[&str] = &["결정", "선택", "승인", "허락", "골라", "정해"];
const KO_PLEASE: &[&str] = &["해주세요", "해주십", "해주시면", "해주셔야", "내려주", "라주세요", "라주십", "라주시면", "부탁드", "부탁합", "이필요합니다", "을기다리", "를기다리"];
/// Korean words that tell the agent goes on when it is told which way.
const KO_WAITS: &[&str] = &["알려주시면", "말씀해주시면", "말씀주시면", "답해주시면", "답주시면", "확인해주시면"];
const KO_THEN: &[&str] = &["진행하", "시작하", "작업하", "이어가", "이어서", "반영하", "적용하"];
/// An offer that waits for nothing.
const KO_OFFER: &[&str] = &["필요하시면", "필요하면", "필요하신", "원하시면", "원하면", "궁금하", "있으시면", "있으면말씀", "더필요"];

/// The work itself, in an offer: it begins only with the person's yes.
const KO_BEGINS: &[&str] = &["착수하", "진행하", "시작하", "작업하", "이어가", "이어서", "반영하", "적용하", "통합하", "구현하", "배포하", "커밋하", "올리겠", "고치겠", "수정하"];
/// Something open that the answer says it waits for ("whether to join the two").
const KO_OPEN: &[&str] = &["여부", "방향", "승인", "결정", "선택"];
const KO_STANDS: &[&str] = &["기다리", "대기하"];

const EN_QUESTION: &[&str] = &["should i ", "should we ", "shall i ", "shall we ", "do you want", "would you like", "would you prefer", "do you prefer", "which one", "which option", "which way", "which of ", "may i ", "ok to ", "okay to ", "want me to", "is it ok", "proceed?", "go ahead?"];
const EN_REQUEST: &[&str] = &["please choose", "please decide", "please pick", "please select", "please approve", "please confirm which", "please confirm whether", "let me know which", "let me know whether", "tell me which", "your decision", "your approval", "your choice", "your go-ahead", "you decide", "need you to decide"];
const EN_BEGINS: &[&str] = &["start", "begin", "proceed", "go ahead", "implement", "continue with", "merge", "deploy", "push"];
const EN_OFFER: &[&str] = &["if you want", "if you'd like", "if you like", "if you would like", "if needed", "if you need", "whenever you"];

fn has(text: &str, words: &[&str]) -> bool {
    words.iter().any(|w| text.contains(w))
}

/// One sentence, `question` when it ended with a question mark.
fn sentence_asks(sentence: &str, question: bool) -> bool {
    let bare: String = sentence.chars().filter(|c| !c.is_whitespace() && !matches!(c, '*' | '`' | '_')).collect();
    let lower = format!("{}{}", sentence.trim().replace(['*', '`'], "").replace('\u{2019}', "'").to_lowercase(), if question { "?" } else { "" });
    if has(&bare, KO_OFFER) || has(&lower, EN_OFFER) {
        let says_it_would = has(&bare, KO_BEGINS) && (bare.ends_with("겠습니다") || bare.ends_with("수있습니다") || question);
        return says_it_would || (has(&lower, EN_OFFER) && ["i can ", "i will ", "i'll ", "i could "].iter().any(|i| lower.split_once(i).is_some_and(|(_, rest)| has(rest, EN_BEGINS))));
    }
    if has(&bare, KO_OPEN) && has(&bare, KO_STANDS) {
        return true;
    }
    if question && ((has(&bare, KO_QUESTION) && !has(&bare, KO_NO_DECISION)) || has(&lower, EN_QUESTION)) {
        return true;
    }
    (has(&bare, KO_REQUEST) && has(&bare, KO_PLEASE)) || (has(&bare, KO_WAITS) && has(&bare, KO_THEN)) || has(&lower, EN_REQUEST)
}

/// Whether the text ends as a question tool leaves it (`ask_question` of agy, which has no window here and ends its turn): a question, and under it choices with numbers, `- [1] ...`. Its question may be of any words.
fn ends_with_choices(said: &[&str]) -> bool {
    let choices = said.iter().rev().take_while(|line| line.starts_with("- [")).count();
    let (above, list) = said.split_at(said.len() - choices);
    choices > 1 && list.iter().zip(1..).all(|(line, n)| line.starts_with(&format!("- [{n}] "))) && above.last().is_some_and(|line| line.ends_with(['?', '\u{ff1f}']))
}

/// Whether the end of an answer asks the person to decide something. Quoted lines and blocks of code are no words of the agent.
pub fn asks(answer: &str) -> bool {
    let mut fenced = false;
    let mut said: Vec<&str> = Vec::new();
    for line in answer.lines().map(str::trim) {
        if line.starts_with("```") {
            fenced = !fenced;
        } else if !fenced && !line.is_empty() && !line.starts_with('>') {
            said.push(line);
        }
    }
    ends_with_choices(&said) || said.iter().rev().take(LAST_LINES).any(|line| {
        line.split_inclusive(['?', '\u{ff1f}', '!', '\u{3002}']).flat_map(|part| part.split_inclusive(". ")).any(|part| {
            let words = part.trim_end();
            let question = words.ends_with(['?', '\u{ff1f}']);
            sentence_asks(words.trim_end_matches(['?', '\u{ff1f}', '!', '.', '\u{3002}']), question)
        })
    })
}

/// What an agent is told when its program starts; `tool` is the name the program shows the tool under. One line.
pub fn start_words(tool: &str) -> String {
    format!("Lico has a Dashboard (in Korean: 대시보드): the one place where the person decides. When your work needs their choice (a direction, a yes, one of several ways), put it there with {tool} (action `ask`), one card for each question, before you end your turn, and never leave it only in the text of your answer: they do not read the end of every conversation. `If you like, I will start on X` is such a question too, and so is one that another session of the project may know of: ask your own. A command or a skill (`/grill-me`) that tells you to use a question tool of your program (`ask_question`, `AskUserQuestion`, `request_user_input`) means this too: Lico shows no such window, so put each of its questions there as a card. The answer comes to you as a message. When the person says Dashboard or 대시보드, they mean this.")
}

/// What an agent is told after a turn that ended with such a question.
pub fn reminder() -> &'static str {
    "Your last answer asks the person something in its text, and you have no open card. Nobody has answered it: also when you asked with a question tool of your program, these words are no choice of the person. The person decides on the Dashboard (대시보드) and may not see that text for hours. If your work waits for this answer, put it on the Dashboard now with the tool `decision` of `lico` (action `ask`), one card for each question, with the options and your recommendation. If nothing waits for it, say so in one short sentence and end your turn. Do not ask the question again in the text."
}

#[cfg(test)]
mod tests {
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
}

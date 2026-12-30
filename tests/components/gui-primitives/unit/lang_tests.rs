use super::{as_is, say, scoped, Lang, Table};

fn korean(text: &str) -> String {
    let _scope = scoped(Lang::Korean);
    say(text).into_owned()
}

#[test]
fn a_language_has_a_word_a_name_and_a_next_one_and_all_come_round() {
    for lang in Lang::ALL {
        assert_eq!(Lang::of_word(lang.word()), Some(lang));
    }
    assert_eq!((Lang::of_word("KO"), Lang::of_word("")), (None, None));
    assert_eq!((Lang::default(), Lang::English.next(), Lang::Korean.next()), (Lang::English, Lang::Korean, Lang::English));
    assert_eq!((Lang::English.name(), Lang::Korean.name()), ("English", "한국어"));
    assert_eq!((Lang::English.short(), Lang::Korean.short()), ("EN", "한"));
}

#[test]
fn a_text_is_said_in_the_language_of_the_scope_only_and_the_scope_gives_back_what_it_found() {
    assert_eq!(say("New session"), "New session", "outside of a frame nothing is changed");
    let outer = scoped(Lang::Korean);
    assert_eq!(say("New session"), "새 대화");
    {
        let _own = as_is();
        assert_eq!(say("New session"), "New session", "a name that a person gave stays");
        assert_eq!(say("보관됨"), "보관됨");
    }
    assert_eq!(say("New session"), "새 대화", "and after it the language is there again");
    {
        let _english = scoped(Lang::English);
        assert_eq!(say("New session"), "New session");
        assert_eq!(say("읽기 전용 (sleep)"), "Read only (sleep)", "the few Korean texts of the sources");
        assert_eq!(say("한글 이름"), "한글 이름");
    }
    drop(outer);
    assert_eq!(say("New session"), "New session");
}

#[test]
fn a_text_nobody_put_into_the_language_stays_as_it_is_and_so_do_its_spaces() {
    for text in ["an answer nobody translated", "", " ", "12:30", "/work/lico/New session", "한국어"] {
        assert_eq!(korean(text), text);
    }
    assert_eq!(korean("   New session "), "   새 대화 ");
}

#[test]
fn holes_keep_what_stands_in_them_and_say_what_is_known_but_never_a_quoted_name() {
    let table = Table::of("# a remark\n{} of {} => {1} 중 {0}\nRenamed to '{}'. => '{}'(으)로 바꿨습니다.\nTheme: {} => 테마: {}\ndark => 어두움\n{#} tasks => 작업 {}개\nTheme: {} now => 지금 테마: {}\n{} rows{}{}. => {}줄{}{}.\nno arrow here");
    let say = |text: &str| table.say(text, 0);
    assert_eq!(say("3 of 7").as_deref(), Some("7 중 3"));
    assert_eq!(say("Theme: dark").as_deref(), Some("테마: 어두움"));
    assert_eq!(say("Theme: blue").as_deref(), Some("테마: blue"));
    assert_eq!(say("Theme: dark now").as_deref(), Some("지금 테마: 어두움"), "the form with the most letters of its own goes first");
    assert_eq!(say("Renamed to 'dark'.").as_deref(), Some("'dark'(으)로 바꿨습니다."));
    assert_eq!(say("12 tasks").as_deref(), Some("작업 12개"));
    assert_eq!(say("5 rows of 7, cut.").as_deref(), Some("5줄 of 7, cut."), "holes that touch lose nothing");
    assert_eq!((say("my tasks"), say("no arrow here"), say("# a remark")), (None, None, None));
}

#[test]
fn the_wait_for_a_limit_is_said_with_its_time_and_with_its_date_when_it_is_another_day() {
    assert_eq!(korean("waits for the limit until 16:44"), "16:44까지 한도 대기");
    assert_eq!(korean("… waits for the limit until 12/30 09:05"), "… 12/30 09:05까지 한도 대기");
}

#[test]
fn a_line_of_several_texts_is_said_piece_by_piece() {
    let table = Table::of("Name => 이름\nSize => 크기\nIt is gone. => 없어졌습니다.\nLook again. => 다시 보세요.\non => 켜짐\noff => 꺼짐");
    let say = |text: &str| table.say(text, 0);
    assert_eq!(say("Name  Size").as_deref(), Some("이름  크기"));
    assert_eq!(say("Size      Name").as_deref(), Some("크기      이름"), "a column begins where it began: the word takes as many columns");
    assert_eq!(say("Name          x").as_deref(), Some("이름          x"), "four columns each");
    assert_eq!(say("on        Name").as_deref(), Some("켜짐      이름"), "a longer word takes from the gap");
    assert_eq!(say("Name | my own | off").as_deref(), Some("이름 | my own | 꺼짐"));
    assert_eq!(say("on, off").as_deref(), Some("켜짐, 꺼짐"));
    assert_eq!(say("on, however"), None, "a half of a sentence is not said alone");
    assert_eq!(say("It is gone. Look again.").as_deref(), Some("없어졌습니다. 다시 보세요."));
    assert_eq!((say("It is gone. Nobody knows."), say("a  b")), (None, None));
}

#[test]
fn every_line_of_the_tables_is_whole_and_its_holes_are_those_of_the_source() {
    for (name, file) in [("en", include_str!("../../../../components/gui-primitives/lang/en.txt")), ("ko", include_str!("../../../../components/gui-primitives/lang/ko.txt"))] {
        let mut seen = std::collections::HashSet::new();
        for line in file.lines().filter(|l| !l.starts_with("# ")) {
            let (from, into) = line.split_once(" => ").unwrap_or_else(|| panic!("{name}: no arrow in {line:?}"));
            assert!(seen.insert(from), "{name}: twice: {from}");
            assert!(!into.trim().is_empty() && from.trim() == from && into.trim() == into, "{name}: {line:?}");
            let holes = from.matches("{}").count() + from.matches("{#}").count();
            let given: Vec<&str> = into.split('{').skip(1).filter_map(|rest| rest.split_once('}')).map(|(which, _)| which).collect();
            let numbered = given.iter().all(|which| which.parse::<usize>().is_ok_and(|n| n < holes));
            assert!(numbered || given.len() <= holes && given.iter().all(|which| which.is_empty()), "{name}: the holes of {line:?}");
        }
        assert!(seen.len() > 3, "{name}");
    }
}

#[test]
fn a_known_text_is_said_behind_a_mark_in_a_button_and_after_a_title() {
    let _korean = scoped(Lang::Korean);
    assert_eq!(say("v Tools"), "v \u{b3c4}\u{ad6c}");
    assert_eq!(say("[ Send ]"), "[ \u{bcf4}\u{b0b4}\u{ae30} ]");
    assert_eq!(say("Tools / just now / Tools"), "Tools / \u{bc29}\u{ae08} / \u{b3c4}\u{ad6c}", "the title is somebody's");
    assert_eq!(say("v nothing the table has"), "v nothing the table has");
    let page = say("Page 1 / 3  (9 entries, hidden: off)  |  F9 refresh");
    assert!(page.starts_with("1/3\u{cabd}  (9\u{ac1c}, "), "a number takes one word, so the longer form wins: {page}");
}

#[test]
fn sentences_are_said_together_when_two_of_them_are_one_text_of_the_table() {
    let _korean = scoped(Lang::Korean);
    let pair = "The session ends. Its conversation stays in Chats, where a click opens it again.";
    let said = say(&format!("{pair} The answer that is being written is cut.")).into_owned();
    assert!(said.starts_with(&*say(pair)) && !said.contains("The "), "{said}");
}

#[test]
fn busy_archive_menu_and_confirmation_texts_translate_in_korean() {
    let _korean = scoped(Lang::Korean);
    assert_eq!(say("Archive (stops current work)"), "보관하기 (진행 중인 작업을 멈춥니다)");
    assert_eq!(say("Archive session"), "대화 보관");
    assert_eq!(say("Stop the work of \"worker-1\" and archive it?"), "\"worker-1\"의 작업을 멈추고 보관할까요?");
    assert_eq!(say("Y  stop and archive"), "Y  멈추고 보관하기");
    assert_eq!(
        say("The conversation is archived (read only). Right-click its card in Chats to take it out."),
        "대화는 읽기 전용으로 보관됩니다. 대화 목록에서 카드를 오른쪽 버튼으로 눌러 꺼낼 수 있습니다."
    );
    assert_eq!(say("Last spoken: 2026-12-26 08:17:43"), "마지막 대화: 2026-12-26 08:17:43");
}

#[test]
fn dashboard_three_tabs_and_reports_translate_in_korean() {
    let _korean = scoped(Lang::Korean);
    assert_eq!(say("Decisions"), "결정");
    assert_eq!(say("Decisions 3"), "결정 3");
    assert_eq!(say("Search"), "검색");
    assert_eq!(say("Details"), "자세히 보기");
    assert_eq!(say("Daily"), "일별");
    assert_eq!(say("Weekly"), "주간별");
    assert_eq!(say("Monthly"), "월별");
    assert_eq!(say("Total"), "총");
    assert_eq!(say("Manual"), "수동");
    assert_eq!(say("Auto 4 (since 09:30)"), "자동 4 (09:30부터)");
    assert_eq!(say("Auto 0 (Attended)"), "자동 0 (대면)");
    assert_eq!(say("Indexed conversations"), "인덱싱된 대화");
    assert_eq!(say("Search words..."), "말로 찾기...");
}

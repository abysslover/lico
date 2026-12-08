//! Tests of the word search of a board (M27-P01): what it finds, the Korean endings, and that a caller's words are never the query language of the engine.

use super::db_tests::scratch;
use super::search::query_of;
use super::store::NewCard;
use super::*;

fn board() -> Board {
    Board::open(&scratch().join("board.sqlite")).unwrap()
}

fn card(b: &mut Board, title: &str, body: &str) -> i64 {
    b.card_put(&NewCard { id: None, expect_ver: None, title, body, options: "[]", asker: "s" }).unwrap().id
}

#[test]
fn the_words_of_a_caller_are_quoted_and_cut_at_signs_so_they_are_never_the_query_language() {
    assert_eq!(query_of("decision board").as_deref(), Some("\"decision\"* \"board\"*"));
    assert_eq!(query_of("a OR b NEAR(c) \"d\" -e *").as_deref(), Some("\"a\"* \"OR\"* \"b\"* \"NEAR\"* \"c\"* \"d\"* \"e\"*"));
    assert_eq!(query_of("  ;; -- "), None);
    assert_eq!(query_of("1 2 3 4 5 6 7 8 9 10").unwrap().matches('*').count(), search::MAX_WORDS);
}

#[test]
fn an_empty_search_is_refused_and_a_word_of_the_engine_is_only_a_word() {
    let b = board();
    assert_eq!(b.search("  ", 5).err(), Some(Error::Refused("empty_query")));
    assert!(b.search("title:x OR NOT y", 5).unwrap().is_empty());
}

#[test]
fn a_word_finds_the_card_by_its_title_or_its_body_and_says_where() {
    let mut b = board();
    let one = card(&mut b, "Which storage engine", "sqlite or a journal");
    card(&mut b, "Another subject", "nothing here");
    let by_title = b.search("engine", 10).unwrap();
    assert_eq!((by_title[0].kind, by_title[0].reference.as_str()), ("card", one.to_string().as_str()));
    assert!(by_title[0].snippet.contains("[engine]"), "{}", by_title[0].snippet);
    assert!(b.search("journal", 10).unwrap().iter().any(|h| h.kind == "card" && h.reference == one.to_string()));
    assert!(b.search("absent", 10).unwrap().is_empty());
}

#[test]
fn a_korean_word_finds_the_card_that_holds_it_with_an_ending_joined_to_it() {
    let mut b = board();
    let one = card(&mut b, "보드 저장소를 정한다", "결정을 기록한다");
    for word in ["결정", "결정을", "저장소", "보드"] {
        assert!(b.search(word, 10).unwrap().iter().any(|h| h.reference == one.to_string()), "{word}");
    }
    assert!(b.search("정한다 결정", 10).unwrap().iter().any(|h| h.reference == one.to_string()), "two words are both needed and both there");
    assert!(b.search("결정 없는말", 10).unwrap().is_empty());
}

#[test]
fn a_card_that_was_changed_is_found_by_its_new_words_and_no_longer_by_the_old() {
    let mut b = board();
    let one = card(&mut b, "oldword title", "");
    b.card_put(&NewCard { id: Some(one), expect_ver: Some(1), title: "newword title", body: "", options: "[]", asker: "s" }).unwrap();
    assert!(b.search("oldword", 10).unwrap().is_empty());
    assert_eq!(b.search("newword", 10).unwrap().len(), 1);
}

#[test]
fn the_answers_the_notes_and_the_events_are_found_by_their_words_too() {
    let mut b = board();
    let one = card(&mut b, "A question", "");
    b.answer(one, "other", "because of the migration order", "window").unwrap();
    b.note_put("plan/notes", "remember the checkpoint rule", None).unwrap();
    b.event_add("told", Some(one), "s", "delivered at the boundary").unwrap();
    let kinds = |w: &str| b.search(w, 10).unwrap().into_iter().map(|h| (h.kind, h.reference)).collect::<Vec<_>>();
    assert_eq!(kinds("migration"), vec![("answer", one.to_string())]);
    assert_eq!(kinds("checkpoint"), vec![("note", "plan/notes".to_string())]);
    assert_eq!(kinds("boundary"), vec![("event", one.to_string())]);
}

#[test]
fn the_best_hits_come_first_and_the_limit_holds() {
    let mut b = board();
    for i in 0..12 {
        card(&mut b, &format!("storage {i}"), "");
    }
    let hits = b.search("storage", 5).unwrap();
    assert_eq!(hits.len(), 5);
    assert!(hits.windows(2).all(|w| w[0].rank <= w[1].rank));
}

//! M31-P13: what is shown of a file that is named by a title, where the title stands in a line that is drawn row by row, and what a click on it does.

use super::*;
use crate::gui::long_line;

fn entry(raw: usize, text: &str) -> Entry {
    (raw, raw as i64, text.to_string(), STYLE_AGENT)
}

fn titles(text: &str) -> Vec<(String, String, Option<u32>)> {
    shown(text).map_or(Vec::new(), |(line, titles)| titles.into_iter().map(|t| (line[t.start..t.end].to_string(), t.file.path, t.file.line)).collect())
}

#[test]
fn a_title_stands_for_its_file_and_the_words_around_it_stay() {
    let text = "- **검수 페이지**: [index.html](file:///srv/a/index.html), [그림 (정면)](/srv/a/f.png) 끝";
    assert_eq!(shown(text).unwrap().0, "- **검수 페이지**: index.html, 그림 (정면) 끝");
    assert_eq!(titles(text), [("index.html".into(), "/srv/a/index.html".into(), None), ("그림 (정면)".into(), "/srv/a/f.png".into(), None)]);
    assert_eq!(titles("see [`main.rs`](src/main.rs:12)"), [("main.rs".into(), "src/main.rs".into(), Some(12))]);
    assert_eq!(shown("![front](./img/front.png)").unwrap().0, "front");
    assert_eq!(titles("[my notes](file:///srv/my%20notes.md)"), [("my notes".into(), "/srv/my notes.md".into(), None)]);
}

#[test]
fn a_web_address_and_what_is_no_file_stay_as_they_are_written() {
    for text in ["[site](https://example.com/a)", "a[0](x)", "[ ](file:///srv/a.png)", "[x](file:///srv/a.png", "plain words", "[done] (see below)", "/srv/a.png"] {
        assert_eq!(shown(text), None, "{text}");
    }
}

#[test]
fn only_what_the_agent_says_is_shorter() {
    let text = "[a.txt](/srv/a.txt)";
    let all: Vec<Entry> = [STYLE_AGENT, crate::gui::transcript::STYLE_USER, crate::gui::transcript::STYLE_CMD_OUT, STYLE_AGENT | ROLE_BLOCK_FOLDED].iter().map(|role| (0, 0, text.to_string(), *role)).collect();
    assert_eq!(shorten(all).into_iter().map(|e| e.2).collect::<Vec<_>>(), ["a.txt", text, text, text]);
}

#[test]
fn a_title_is_found_in_the_piece_of_a_long_line_it_stands_in() {
    let words = "word ".repeat(60);
    let text = format!("{words}[the report of today](file:///srv/r.md) {words}[b.png](/srv/b.png)");
    let whole = [entry(3, "before"), entry(4, &text)];
    let drawn = long_line::split(shorten(whole.to_vec()), 40);
    assert!(drawn.len() > 10, "drawn row by row");
    let found = on_screen(&drawn, 0..drawn.len(), |raw| (raw == 4).then_some(text.as_str()));
    let mut seen: Vec<(usize, &str, &str)> = found.iter().flat_map(|(at, titles)| titles.iter().map(|t| (*at, &drawn[*at].2[t.start..t.end], t.file.path.as_str()))).collect();
    seen.sort();
    assert_eq!(seen.iter().map(|(_, words, _)| *words).collect::<Vec<_>>().join(" "), "the report of today b.png");
    assert!(seen.iter().all(|(_, words, path)| *path == if *words == "b.png" { "/srv/b.png" } else { "/srv/r.md" }), "{seen:?}");
    assert!(on_screen(&drawn, 1..2, |_| Some("another line")).is_empty());
}

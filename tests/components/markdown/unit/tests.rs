use super::*;

fn cells(c: char) -> usize {
    match c as u32 {
        0x200B => 0,
        0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xFF00..=0xFF60 => 2,
        _ => 1,
    }
}

fn said(text: &str, cols: usize) -> Vec<String> {
    page(text, cols, cells).rows.iter().map(|r| r.text(cells)).collect()
}

/// The words of the only row that have a style, by a test on the style.
fn those(text: &str, is: fn(&Style) -> bool) -> Vec<String> {
    page(text, 80, cells).rows.iter().flat_map(|r| r.pieces.iter().filter(|p| is(&p.style)).map(|p| p.text.trim().to_string())).filter(|t| !t.is_empty()).collect()
}

#[test]
fn headings_of_both_forms_are_larger_and_have_a_line_under_them() {
    let p = page("# One #\ntext\n\nTwo\n---\n### Three\n#no heading", 40, cells);
    let heads: Vec<_> = p.rows.iter().filter(|r| r.pieces.first().is_some_and(|x| matches!(x.style.ink, Ink::Head(_)))).map(|r| (r.text(cells), r.large, r.under, r.line)).collect();
    assert_eq!(heads, [("One".to_string(), 130, true, 0), ("Two".to_string(), 115, true, 3), ("Three".to_string(), 100, false, 5)]);
    assert_eq!(said("#no heading", 40), ["#no heading"]);
}

#[test]
fn the_lines_of_a_paragraph_are_one_and_two_spaces_or_a_stroke_begin_a_new_one() {
    assert_eq!(said("one\ntwo\n\nthree  \nfour\\\nfive", 40), ["one two", "", "three", "four", "five"]);
}

#[test]
fn a_row_ends_at_a_space_or_between_two_wide_letters() {
    assert_eq!(said("one two three", 16), ["one two three"]);
    assert_eq!(said("a word that is long enough", 16), ["a word that is", "long enough"]);
    assert_eq!(said("가나다라마바사아자차", 16), ["가나다라마바사아", "자차"]);
    assert_eq!(said(&"x".repeat(40), 16), ["x".repeat(16), "x".repeat(16), "x".repeat(8)]);
}

#[test]
fn words_are_bold_italic_struck_and_code() {
    assert_eq!(those("a **b c** d __e__", |s| s.bold), ["b c", "e"]);
    assert_eq!(those("a *b* _c_ snake_case_name 2 * 3 * 4", |s| s.italic), ["b", "c"]);
    assert_eq!(those("***both*** x", |s| s.bold && s.italic), ["both"]);
    assert_eq!(those("~~gone~~ ~kept~", |s| s.struck), ["gone"]);
    assert_eq!(those("`a*b*` and ``c`d``", |s| s.ink == Ink::Code), ["a*b*", "c`d"]);
    assert_eq!(said("a ** b `c **d* \\*e\\* &lt;&amp;&#44;&nothing;", 60), ["a ** b `c *d \\*e\\* <&,&nothing;".replace("\\*", "*")]);
    assert_eq!(those("**굵은 글씨**입니다", |s| s.bold), ["굵은 글씨"]);
}

#[test]
fn links_say_their_words_and_go_to_their_address() {
    let text = "[the **plan**](docs/plan.md \"title\") ![](a/pic.png) <https://a.b/c> see https://x.y/z(1). [ref][R] [r]\n\n[r]: https://ref.er";
    let p = page(text, 200, cells);
    assert_eq!(p.links, ["docs/plan.md", "a/pic.png", "https://a.b/c", "https://x.y/z(1)", "https://ref.er"]);
    assert_eq!(p.rows.len(), 1);
    assert_eq!(p.rows[0].text(cells), "the plan [pic.png] https://a.b/c see https://x.y/z(1). ref r");
    assert!(p.rows[0].pieces.iter().any(|x| x.text == "plan" && x.style.bold && x.style.link == Some(0)));
    assert_eq!(said("[x] [no](", 40), ["[x] [no]("]);
    let p = page("**a** *b* [**one** two](x) **c [d](y) e** f", 200, cells);
    assert_eq!(p.rows[0].text(cells), "a b one two c d e f");
    assert_eq!(p.rows[0].pieces.iter().filter(|x| x.style.bold).map(|x| x.text.trim()).collect::<Vec<_>>(), ["a", "one", "c", "d", "e"]);
}

#[test]
fn lists_stand_in_one_another_and_their_words_under_their_words() {
    assert_eq!(said("- one\n- two that is long\n  - inner\n    more\n1. first\n10. tenth\n- [ ] open\n- [x] done", 16), ["\u{2022} one", "\u{2022} two that is long", "  \u{2022} inner more", "1. first", "10. tenth", "\u{2610} open", "\u{2611} done"]);
    assert_eq!(said("- one\n\n  its second part\n\n- two\n\nafter", 40), ["\u{2022} one", "", "  its second part", "", "\u{2022} two", "", "after"]);
    assert_eq!(said("- a\n\n      code in it\n- b\nlazy", 40), ["\u{2022} a", "", "   code in it", "\u{2022} b lazy"]);
    assert_eq!(said("text\n- item", 40), ["text", "", "\u{2022} item"]);
}

#[test]
fn quotes_have_a_bar_and_may_hold_anything() {
    let p = page("> said\n> - a\n> > deeper\n\nafter", 40, cells);
    assert_eq!(p.rows[0].bars, [0]);
    assert!(p.rows.iter().any(|r| r.bars == [0, 2] && r.text(cells).ends_with("deeper")));
    assert!(p.rows.last().unwrap().bars.is_empty());
    assert_eq!(p.rows[0].pieces[0].style.ink, Ink::Quote);
}

#[test]
fn code_is_kept_as_it_is_written() {
    let p = page("```rust\nfn a() {\n    **b**\n}\n```\nafter\n\n    indented\n", 40, cells);
    let code: Vec<_> = p.rows.iter().filter(|r| r.ground == Ground::Code).map(|r| r.text(cells)).collect();
    assert_eq!(code, [" fn a() {", "     **b**", " }", " indented"]);
    assert_eq!(said("```\nnever closed", 40), [" never closed"]);
    assert_eq!(said("```\n0123456789abcdefgh\n```", 16), [" 0123456789abcd", " efgh"]);
}

#[test]
fn a_table_has_columns_as_wide_as_their_words_and_wraps_them_when_there_is_no_room() {
    let text = "| Name | Size |\n|:--|--:|\n| a.txt | 5 |\n| `x|y` \\| 가 | 1000 |";
    let p = page(text, 60, cells);
    assert_eq!(p.rows.iter().map(|r| r.text(cells)).collect::<Vec<_>>(), ["Name       Size", "a.txt         5", "x|y | 가   1000"]);
    assert!(p.rows[0].ground == Ground::Head && p.rows[0].pieces[0].style.bold && p.rows.iter().all(|r| r.under && r.to == 15));
    let narrow = page("| a | words that need more room than there is |\n|-|-|\n| b | c |", 20, cells);
    assert!(narrow.rows.len() > 3 && narrow.rows.iter().all(|r| r.to <= 20), "{narrow:?}");
    assert_eq!(said("a | b\nno table", 40), ["a | b no table"]);
}

#[test]
fn notes_and_definitions_are_not_said_and_a_head_of_values_is() {
    assert_eq!(said("a\n<!-- hidden\nstill -->\nb\n\n[x]: http://y", 40), ["a b"]);
    let p = page("---\ntitle: T\n---\n# H", 40, cells);
    assert_eq!((p.rows[0].ground, p.rows[0].text(cells).as_str()), (Ground::Code, " title: T"));
    assert_eq!(said("```\n<!-- in code -->\n[x]: y\n```", 40), [" <!-- in code -->", " [x]: y"]);
}

#[test]
fn a_line_of_the_text_is_found_again() {
    let p = page("# H\n\none\ntwo\n\n```\na\nb\n```\nend", 40, cells);
    assert_eq!(p.rows[p.row_of(0)].text(cells), "H");
    assert_eq!(p.rows[p.row_of(3)].text(cells), "one two");
    assert_eq!(p.rows[p.row_of(9)].line, 9);
    assert_eq!(Page::default().row_of(5), 0);
}

#[test]
fn a_text_that_is_made_to_be_slow_is_not() {
    let n = 20_000;
    let began = std::time::Instant::now();
    for text in ["[".repeat(n), "*a ".repeat(n), "a** ".repeat(n), "**a ".repeat(n) + &"a** ".repeat(n), "`".repeat(n), "> ".repeat(n), "- ".repeat(n), "- a\n".to_string() + &"\n".repeat(n), "[a](".repeat(n), "|".repeat(n) + "\n" + &"|-".repeat(n), "<".repeat(n), "&".repeat(n), "- a\n".repeat(n), "http://a ".repeat(n / 4)] {
        let p = page(&text, 80, cells);
        assert!(p.rows.len() <= 4 * n);
    }
    assert!(began.elapsed().as_secs() < 20, "{:?}", began.elapsed());
}

#[test]
fn parse_and_lay_match_page_across_widths_and_constructs() {
    let md = "\
# 제목 Header

Plain **bold** *italic* ~~struck~~ `code` and [link one](https://a.example/1) plus [link two](https://b.example/2) and [link one](https://a.example/1).

| 항목 | 설명 | 수량 |
|:---|:---:|---:|
| 사과 | 빨간 **과일** | 12 |
| 배 | 시원하고 달콤한 계절 과일입니다 | 3 |

- 목록 하나
  - 안쪽 [참조][r]
- [x] 완료 항목

> 인용문 **강조**
> > 깊은 인용문

```rust
fn hello() {
    println!(\"안녕하세요\");
}
```

[r]: https://ref.example/item
";
    let parsed = parse(md);
    for cols in [40, 80, 120] {
        assert_eq!(lay(&parsed, cols, cells), page(md, cols, cells), "cols={cols}");
    }
    assert_eq!(lay(&parsed, 80, cells).links, ["https://a.example/1", "https://b.example/2", "https://ref.example/item"]);
}

#[test]
fn block_span_at_reports_innermost_spans_tables_and_blanks() {
    let md = "\
---
title: Demo
---

# Title

first line
second line

```rust
fn f() {}
```

> quote one
>
> quote two

- item one

  item part two

| A | B |
|---|---|
| 1 | 2 |

---
";
    let p = parse(md);
    // Frontmatter 0..3, blank line 3
    for l in 0..3 {
        assert_eq!(p.block_span_at(l), Some((0, 3)), "frontmatter line {l}");
    }
    assert_eq!(p.block_span_at(3), None, "top-level blank after frontmatter");
    // Heading 4..5, blank line 5
    assert_eq!(p.block_span_at(4), Some((4, 5)));
    assert_eq!(p.block_span_at(5), None);
    // Multi-line paragraph 6..8, blank line 8
    assert_eq!(p.block_span_at(6), Some((6, 8)));
    assert_eq!(p.block_span_at(7), Some((6, 8)));
    assert_eq!(p.block_span_at(8), None);
    // Fenced code 9..12 (includes opening & closing fences), blank line 12
    for l in 9..12 {
        assert_eq!(p.block_span_at(l), Some((9, 12)), "fence line {l}");
    }
    assert_eq!(p.block_span_at(12), None);
    // Quote 13..16: leaves 13..14 and 15..16, internal blank 14 falls back to 13..16
    assert_eq!(p.block_span_at(13), Some((13, 14)));
    assert_eq!(p.block_span_at(14), Some((13, 16)));
    assert_eq!(p.block_span_at(15), Some((15, 16)));
    assert_eq!(p.block_span_at(16), None);
    // List item 17..20: leaves 17..18 and 19..20, internal blank 18 falls back to 17..20
    assert_eq!(p.block_span_at(17), Some((17, 18)));
    assert_eq!(p.block_span_at(18), Some((17, 20)));
    assert_eq!(p.block_span_at(19), Some((19, 20)));
    assert_eq!(p.block_span_at(20), None);
    // Table 21..24: whole table span on header, separator, and body rows
    for l in 21..24 {
        assert_eq!(p.block_span_at(l), Some((21, 24)), "table line {l}");
    }
    assert_eq!(p.block_span_at(24), None);
    // Rule 25..26, EOF beyond last block
    assert_eq!(p.block_span_at(25), Some((25, 26)));
    assert_eq!(p.block_span_at(26), None);
    assert_eq!(p.block_span_at(99), None);

    // Header-only table includes separator line; unclosed fence covers through EOF.
    let edge = parse("| H |\n|---|\n\n```\nopen");
    assert_eq!(edge.block_span_at(0), Some((0, 2)));
    assert_eq!(edge.block_span_at(1), Some((0, 2)));
    assert_eq!(edge.block_span_at(2), None);
    assert_eq!(edge.block_span_at(3), Some((3, 5)));
    assert_eq!(edge.block_span_at(4), Some((3, 5)));
    assert_eq!(edge.block_span_at(5), None);

    // Setext heading covers underline; indented code omits trailing blank line.
    let edge2 = parse("Sub\n---\n\n    code\n\nend");
    assert_eq!(edge2.block_span_at(0), Some((0, 2)));
    assert_eq!(edge2.block_span_at(1), Some((0, 2)));
    assert_eq!(edge2.block_span_at(2), None);
    assert_eq!(edge2.block_span_at(3), Some((3, 4)));
    assert_eq!(edge2.block_span_at(4), None);
    assert_eq!(edge2.block_span_at(5), Some((5, 6)));
}

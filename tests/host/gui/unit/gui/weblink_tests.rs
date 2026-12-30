//! M31-P09: what an address is in a text, where it opens, the title in front of it, and the click and the menu in a conversation.

use super::*;
use crate::gui::scroll_oracle::app;
use crate::gui::ui::Row;

fn urls(text: &str) -> Vec<String> {
    addresses(text).into_iter().map(|a| a.url).collect()
}

#[test]
fn an_address_is_found_in_what_agents_write_without_the_marks_around_it() {
    for (text, url) in [
        ("[Report] (http://localhost:8888/xxx)", "http://localhost:8888/xxx"),
        ("[Report](http://localhost:8888/xxx)", "http://localhost:8888/xxx"),
        ("see http://localhost:8888/a_b/c.html?x=1&y=2#part.", "http://localhost:8888/a_b/c.html?x=1&y=2#part"),
        ("**https://example.com/a**", "https://example.com/a"),
        ("`http://localhost:3000`", "http://localhost:3000"),
        ("<https://example.com>", "https://example.com"),
        ("https://en.example.org/wiki/Rust_(language), and", "https://en.example.org/wiki/Rust_(language)"),
        ("http://[::1]:8000/x", "http://[::1]:8000/x"),
        ("listens on localhost:8888/lab now", "http://localhost:8888/lab"),
        ("127.0.0.1:5000", "http://127.0.0.1:5000"),
        ("Running on http://0.0.0.0:8000/", "http://127.0.0.1:8000/"),
        ("http://localhost:8888/보고서.html을 여세요", "http://localhost:8888/보고서.html"),
        ("http://localhost:8888/에서 봅니다", "http://localhost:8888/"),
        ("http://localhost:8888에서", "http://localhost:8888"),
        ("http://localhost:8888/보고", "http://localhost:8888/보고"),
    ] {
        assert_eq!(urls(text), [url], "{text}");
    }
    assert_eq!(urls("a http://a.test/1 b https://b.test/2"), ["http://a.test/1", "https://b.test/2"]);
    for text in ["http://", "http://<host>/x", "localhost: it is down", "mylocalhost:80", "http://name@evil.test/", "http://a.test:port/", "xhttp://a.test"] {
        assert!(urls(text).is_empty(), "{text}: {:?}", urls(text));
    }
    let text = "열기 http://a.test/x.";
    let a = &addresses(text)[0];
    assert_eq!(&text[a.start..a.end], "http://a.test/x");
}

#[test]
fn lico_opens_what_its_browser_loads_and_the_rest_goes_to_the_persons_own() {
    for url in ["http://localhost:8888/x", "https://LOCALHOST/", "http://127.0.0.1:5000", "http://[::1]:8000/", "http://app.localhost:3000/"] {
        assert_eq!(place(url), Place::Here { local: true }, "{url}");
    }
    for url in ["https://example.com/a", "http://example.com:8080/", "http://93.184.216.34/"] {
        assert_eq!(place(url), Place::Here { local: false }, "{url}");
    }
    for url in ["http://192.168.0.7/", "http://10.1.2.3:8888/", "http://nas/", "http://printer.local/", "http://example.com:9000/", "http://[fe80::1]/"] {
        assert_eq!(place(url), Place::Outside, "{url}");
    }
}

#[test]
fn a_title_stands_for_what_is_in_the_brackets_behind_it() {
    let parts = |text: &'static str| titled(text).into_iter().map(|(w, t)| (&text[w.0..w.1], &text[t.0..t.1])).collect::<Vec<_>>();
    assert_eq!(parts("see [the report](http://a.test/x) now"), [("[the report](http://a.test/x)", "http://a.test/x")]);
    assert_eq!(parts("[제목] (http://localhost:8888/x)"), [("[제목] (http://localhost:8888/x)", "http://localhost:8888/x")]);
    assert_eq!(parts("[a [b]](<my file.md>) [c](d_(e).md)"), [("[a [b]](<my file.md>)", "my file.md"), ("[c](d_(e).md)", "d_(e).md")]);
    for text in ["[a] and (b)", "a](b)", "[a](b", "[ ]", ""] {
        assert!(titled(text).is_empty(), "{text}");
    }
}

/// A window that shows `text` in a conversation of a session in `cwd`, on another computer when `far`.
fn scene(text: &str, cwd: &str, far: bool) -> App {
    let mut a = app(1.0, false);
    let ssh_host = if far { "far".to_string() } else { String::new() };
    a.ui.rows = vec![Row { session: "session-s0".into(), provider: "claude".into(), state: "running".into(), activity: "idle".into(), cwd: cwd.into(), ssh_host, ..Default::default() }];
    a.push_line(1, text.to_string());
    let mut buf = vec![0u32; 1400 * 900];
    assert!(a.compose(&mut buf, 1400, 900, 0).is_some());
    a
}

/// The pointer on the middle of `needle`: what is under it, and the bytes of the line it covers.
fn over(a: &mut App, needle: &str) -> Option<(Kind, String, String)> {
    let buffer = &a.view.as_ref().expect("a view").buffer;
    let (i, at) = buffer.lines.iter().enumerate().find_map(|(i, l)| Some((i, l.text().find(needle)?))).expect("the text is shown");
    let text = buffer.lines[i].text().to_string();
    let (sp, (ox, oy)) = (super::super::spans(buffer, i, at, at + needle.len()).remove(0), a.ui.links.origin);
    a.ui.mouse = (((sp.x0 + sp.x1) / 2.0 + ox) as f64, ((sp.top + sp.bottom) / 2.0 + oy) as f64);
    let _ = a.file_link_moved();
    a.ui.links.hover.as_ref().map(|h| (h.kind, h.name.clone(), text[h.start..h.end].to_string()))
}

#[test]
fn the_title_and_the_address_are_one_link_and_either_button_opens_its_menu() {
    let whole = "[My page] (http://localhost:8888/xxx)";
    let mut a = scene(&format!("see {whole} here"), "/", false);
    for part in ["My page", "localhost"] {
        assert_eq!(over(&mut a, part), Some((Kind::Web, "http://localhost:8888/xxx".into(), whole.into())), "{part}");
        assert!(a.ui.links.hand);
    }
    assert_eq!(over(&mut a, "here"), None);
    assert!(!a.link_menu(), "no link there: the menu of the chat");
    let _ = over(&mut a, "My page");
    assert!(a.link_menu());
    let labels = |a: &App| a.ui.chatmenu.as_ref().map(|m| m.items.iter().map(|i| i.label.clone()).collect::<Vec<_>>()).unwrap_or_default();
    assert_eq!(labels(&a), ["Open in Lico", "Open in your own browser", "Copy address"]);
    a.chatmenu_run(2);
    assert_eq!(a.ui.flash.as_deref(), Some("Address copied."));
    let _ = over(&mut a, "My page");
    assert!(a.file_link_click());
    assert_eq!((labels(&a), a.ui.browser.links.len()), (vec!["Open in Lico".into(), "Open in your own browser".into(), "Copy address".into()], 0), "the left button asks too, and nothing opens before the answer");
    let mut b = scene("the disk at http://192.168.0.7/ is full", "/", false);
    let _ = over(&mut b, "192.168");
    assert!(b.link_menu());
    assert_eq!(labels(&b), ["Open in your own browser", "Copy address"], "Lico's browser does not load it");
}

#[test]
fn on_another_computer_only_addresses_that_mean_the_same_here_are_links() {
    let mut a = scene("see /usr/bin and http://localhost:8888/x and https://example.com/y", "/", true);
    assert_eq!(over(&mut a, "/usr/bin"), None, "the file is there, not here");
    assert_eq!(over(&mut a, "localhost"), None, "its localhost is not ours");
    assert_eq!(over(&mut a, "example").map(|h| h.1), Some("https://example.com/y".into()));
}

#[test]
fn a_file_is_known_in_the_other_ways_agents_write_it() {
    let dir = std::env::temp_dir().join(format!("lico_weblink_{}", lico_util::random::random_hex(6)));
    std::fs::create_dir_all(&dir).expect("a folder");
    for name in ["a.rs", "my notes.md", "보고서.md", "run.sh"] {
        std::fs::write(dir.join(name), "x\n").expect("a file");
    }
    let cwd = dir.to_string_lossy().into_owned();
    let found = |text: &str, needle: &str| {
        let mut a = scene(text, &cwd, false);
        over(&mut a, needle).map(|h| (h.1, h.2, a.ui.links.hover.as_ref().and_then(|h| h.line)))
    };
    let is = |name: &str, shown: &str, line| Some((name.to_string(), shown.to_string(), line));
    assert_eq!(found("at a.rs#L42 now", "a.rs"), is("a.rs", "a.rs#L42", Some(42)));
    assert_eq!(found("at a.rs#L4-L20, now", "a.rs"), is("a.rs", "a.rs#L4-L20", Some(4)));
    assert_eq!(found("at a.rs:10-20 now", "a.rs"), is("a.rs", "a.rs:10-20", Some(10)));
    assert_eq!(found("[the code](a.rs#L7)", "the code"), is("a.rs", "the code", Some(7)), "the title is what is shown (`filetitle`)");
    assert_eq!(found("[notes](my%20notes.md)", "notes"), is("my notes.md", "notes", None));
    assert_eq!(found("[notes](<my notes.md>)", "notes"), is("my notes.md", "notes", None));
    assert_eq!(found("open `my notes.md` now", "my notes"), is("my notes.md", "my notes.md", None));
    assert_eq!(found("run `cat a.rs` now", "a.rs"), is("a.rs", "a.rs", None), "a command between the quotes: the file in it");
    let file = format!("{cwd}/보고서.md");
    assert_eq!(found(&format!("file://{file} is done"), "보고서"), is(&file, &format!("file://{file}"), None));
    assert_eq!(found("no.rs#L3", "no.rs"), None);
    let mut a = scene("see run.sh", &cwd, false);
    let _ = over(&mut a, "run.sh");
    assert!(a.link_menu());
    a.chatmenu_run(1); // (`Show as text`: the first line runs it, `runnable.rs`)
    assert!(a.ui.panel.as_ref().is_some_and(|p| p.files.is_some()), "a script is not handed to the system: the viewer shows it");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_second_click_is_for_the_tab_the_first_one_opens() {
    let page = "http://localhost:8888/report";
    let mut a = scene("words", "/tmp", false);
    let links = |a: &App| a.ui.browser.links.clone();
    a.browser_open_address(page, true); // (no host answers in this test: every question to it is refused at once, and a refused address is forgotten)
    assert!(links(&a).is_empty(), "a refused one can be asked again");
    a.ui.browser.links = vec![(page.into(), String::new())];
    a.browser_open_address(page, true);
    assert_eq!(links(&a), [(page.to_string(), String::new())], "the host is asked once while it makes the tab");
    a.browser_linked(page.into(), true, serde_json::json!({"ok": 1, "tab": "b1", "loading": true}));
    assert_eq!((links(&a), a.ui.browser.active.as_deref()), (vec![(page.to_string(), "b1".to_string())], Some("b1")));
    a.browser_open_address(page, true);
    assert_eq!(links(&a), [(page.to_string(), "b1".to_string())], "its page has not told its address yet: the same tab");
    a.ui.browser.tabs[0].row = serde_json::json!({"url": "http://localhost:8888/other", "loading": false});
    a.browser_open_address(page, true);
    assert!(links(&a).is_empty(), "the person went on in that tab: the host is asked for another one");
    assert_eq!(a.ui.browser.tabs.len(), 1);
}

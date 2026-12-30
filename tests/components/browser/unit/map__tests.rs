use super::*;

fn ev(method: &str, params: Value) -> Event {
    Event { method: method.into(), params, session_id: Some("S".into()) }
}

#[test]
fn the_user_agent_names_lico_and_the_engine_and_claims_no_chrome() {
    let ua = user_agent("0.7.0", "1.1.25");
    assert_eq!(ua, "Mozilla/5.0 (X11; Linux x86_64) Lico/0.7.0 Moli/1.1.25");
    assert!(!ua.contains("Chrome") && !ua.contains("Windows") && !ua.contains("Safari") && !ua.contains("Obscura"));
    assert!(user_agent("0.7.0", "unpinned").ends_with("Moli/unpinned"));
}

const ID: &str = "4f8a1c2e-1111-2222-3333-444455556666";

fn answer(body: &str) -> String {
    format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n\r\n{body}")
}

fn page(url: &str) -> String {
    answer(&format!("{{\"Browser\":\"Moli/1.1.25\",\"webSocketDebuggerUrl\":\"{url}\"}}"))
}

#[test]
fn the_socket_path_is_the_one_the_discovery_page_gives_whole_or_in_a_chunk() {
    let want = Some(format!("/devtools/browser/{ID}"));
    assert_eq!(socket_path(&page(&format!("ws://127.0.0.1:41000/devtools/browser/{ID}"))), want);
    assert_eq!(socket_path(&page(&format!("ws://localhost:9/devtools/browser/{ID}"))), want, "the host the page names is not used");
    let body = format!("{{\"webSocketDebuggerUrl\":\"ws://x/devtools/browser/{ID}\"}}");
    let chunked = format!("HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n{:x}\r\n{body}\r\n0\r\n\r\n", body.len());
    assert_eq!(socket_path(&chunked), want);
    assert_eq!(socket_path(&format!("HTTP/1.0 200 OK\r\n\r\n{body}")), want);
}

#[test]
fn anything_else_on_the_discovery_page_is_no_socket() {
    let id = |s: &str| page(&format!("ws://127.0.0.1:1/devtools/browser/{s}"));
    for (what, response) in [
        ("not 200", format!("HTTP/1.1 404 Not Found\r\n\r\n{{\"webSocketDebuggerUrl\":\"ws://h/devtools/browser/{ID}\"}}")),
        ("no end of headers", "HTTP/1.1 200 OK\r\n{}".to_string()),
        ("nothing", String::new()),
        ("no JSON", answer("hello")),
        ("braces the wrong way round", answer("} {")),
        ("no key", answer("{\"Browser\":\"x\"}")),
        ("key is not text", answer("{\"webSocketDebuggerUrl\": 5}")),
        ("https scheme", page(&format!("https://h/devtools/browser/{ID}"))),
        ("wss scheme", page(&format!("wss://h/devtools/browser/{ID}"))),
        ("no path", page("ws://h")),
        ("the fixed path with no id", page("ws://h/devtools/browser")),
        ("an empty id", id("")),
        ("a page socket", page(&format!("ws://h/devtools/page/{ID}"))),
        ("another path", page("ws://h/evil")),
        ("dots in the id", id("..")),
        ("a slash in the id", id("a/b")),
        ("a query", id("a?b=c")),
        ("a percent", id("a%2e")),
        ("a space", id("a b")),
        ("an id that is too long", id(&"a".repeat(65))),
    ] {
        assert_eq!(socket_path(&response), None, "{what}");
    }
    assert_eq!(socket_path(&id(&"a".repeat(64))), Some(format!("/devtools/browser/{}", "a".repeat(64))), "an id of exactly the longest allowed");
}

#[test]
fn every_effect_is_one_call_with_the_parameters_of_the_cdp_builders() {
    let w = |e: Effect| wire_of(&e, (800, 600));
    assert_eq!(w(Effect::Navigate("https://a.test/".into())).method, "Page.navigate");
    assert_eq!(w(Effect::Navigate("https://a.test/".into())).params, json!({"url": "https://a.test/"}));
    assert_eq!(w(Effect::SetViewport { width: 800, height: 600 }).params["width"], json!(800));
    let s = w(Effect::StartScreencast);
    assert_eq!((s.method, s.params["format"].clone(), s.params["quality"].clone(), s.params["maxWidth"].clone(), s.params["everyNthFrame"].clone()), ("Page.startScreencast", json!("jpeg"), json!(90), json!(800), json!(1)), "JPEG at quality 90, never larger than the tab");
    assert_eq!(w(Effect::Ack(7)).params, json!({"sessionId": 7}));
    assert_eq!(w(Effect::StopScreencast).method, "Page.stopScreencast");
    assert_eq!(w(Effect::Reload).method, "Page.reload");
    assert_eq!(w(Effect::CaptureScreenshot).params, json!({"format": "jpeg", "quality": 90}));
    assert_eq!(w(Effect::InsertText("안녕".into())).params, json!({"text": "안녕"}));
    let m = w(Effect::Mouse { kind: VMouse::Pressed, x: 1.0, y: 2.0, button: VButton::Left, clicks: 1, delta: 0.0 });
    assert_eq!((m.method, m.params["type"].clone(), m.params["button"].clone()), ("Input.dispatchMouseEvent", json!("mousePressed"), json!("left")));
    let k = w(Effect::Key { kind: VKey::Down, key: "a".into(), code: "KeyA".into(), text: "a".into() });
    assert_eq!((k.method, k.params["type"].clone()), ("Input.dispatchKeyEvent", json!("keyDown")));
    assert!(w(Effect::Ack(1)).timeout < w(Effect::Navigate("https://a.test/".into())).timeout, "a navigation waits longer than an acknowledgement");
}

#[test]
fn base64_is_standard_and_anything_else_is_refused() {
    assert_eq!(base64_decode("").unwrap(), b"");
    assert_eq!(base64_decode("Zg==").unwrap(), b"f");
    assert_eq!(base64_decode("Zm8=").unwrap(), b"fo");
    assert_eq!(base64_decode("Zm9v").unwrap(), b"foo");
    assert_eq!(base64_decode("Zm9vYmFy").unwrap(), b"foobar");
    assert_eq!(base64_decode("+/+/").unwrap(), vec![0xfb, 0xff, 0xbf]);
    for bad in ["Z", "Zg=", "Zg=a", "Zm9v!", "Zm 9v", "Zm9v\n", "Zm9", "-_-_", "Zg==Zg==", "=Zg="] {
        assert_eq!(base64_decode(bad), None, "{bad:?}");
    }
    assert_eq!(base64_decode("Zh=="), None, "padding bits that are not zero are not a canonical encoding");
}

#[test]
fn engine_events_become_model_events() {
    let frame = engine_events(&ev("Page.screencastFrame", json!({"data": "Zm9v", "sessionId": 9})));
    assert_eq!(frame, vec![EngineEvent::Frame { id: 9, png: b"foo".to_vec() }]);
    let bad = engine_events(&ev("Page.screencastFrame", json!({"data": "***", "sessionId": 10})));
    assert_eq!(bad, vec![EngineEvent::Frame { id: 10, png: Vec::new() }], "still acknowledged");
    assert_eq!(engine_events(&ev("Page.frameNavigated", json!({"frame": {"id": "F", "url": "https://a.test/x"}}))), vec![EngineEvent::Navigated("https://a.test/x".into())]);
    assert!(engine_events(&ev("Page.frameNavigated", json!({"frame": {"id": "G", "parentId": "F", "url": "https://ads.test/"}}))).is_empty(), "a subframe is not the page");
    assert_eq!(engine_events(&ev("Page.navigatedWithinDocument", json!({"url": "https://a.test/#top"}))), vec![EngineEvent::Navigated("https://a.test/#top".into())]);
    assert_eq!(engine_events(&ev("Page.frameStartedLoading", json!({}))), vec![EngineEvent::LoadStarted]);
    assert_eq!(engine_events(&ev("Page.loadEventFired", json!({"timestamp": 1}))), vec![EngineEvent::LoadFinished]);
    assert_eq!(engine_events(&ev("Target.targetInfoChanged", json!({"targetInfo": {"title": "T"}}))), vec![EngineEvent::Title("T".into())]);
    assert_eq!(engine_events(&ev("Target.targetCrashed", json!({}))), vec![EngineEvent::Crashed]);
    assert_eq!(engine_events(&ev("Target.targetDestroyed", json!({}))), vec![EngineEvent::TargetGone]);
    assert!(engine_events(&ev("Network.requestWillBeSent", json!({}))).is_empty() && engine_events(&ev("Page.frameNavigated", json!({}))).is_empty());
}

#[test]
fn the_engines_own_refusal_of_a_numeric_address_is_recognised_only_by_its_words() {
    assert!(is_local_refusal("Access to private/internal IP address 127.0.0.1 is blocked"));
    assert!(is_local_refusal("Network error: Network error: Access to localhost domain 'localhost' is not allowed"), "the name localhost is refused by the engine too (measured in P06)");
    assert!(!is_local_refusal("net::ERR_NAME_NOT_RESOLVED") && !is_local_refusal(""));
}

#[test]
fn the_host_of_an_address_is_what_the_guard_names() {
    for (url, host) in [("https://Example.COM/a?b#c", "example.com"), ("http://a.test:8080/", "a.test"), ("http://user:pw@b.test/x", "b.test"), ("http://[::1]:80/", "::1"), ("https://c.test", "c.test"), ("http://d.test?q=1", "d.test"), ("about:blank", ""), ("", "")] {
        assert_eq!(host_of(url), host, "{url}");
    }
}

#[test]
fn a_refusal_goes_to_the_loading_tabs_of_that_host_else_to_every_loading_tab_and_never_to_an_idle_one() {
    let tabs = [
        TabView { id: "b1", loading: true, url: "http://a.test/" },
        TabView { id: "b2", loading: true, url: "http://b.test/" },
        TabView { id: "b3", loading: false, url: "http://a.test/" },
        TabView { id: "b4", loading: true, url: "http://A.test/other" },
    ];
    assert_eq!(refusal_targets(&tabs, "a.test"), ["b1", "b4"], "the loading tabs with that host; b3 is not loading");
    assert_eq!(refusal_targets(&tabs, "A.TEST"), ["b1", "b4"], "the host is compared without case");
    assert_eq!(refusal_targets(&tabs, "cdn.test"), ["b1", "b2", "b4"], "a subresource host nobody navigated to: every loading tab");
    assert!(refusal_targets(&tabs[2..3], "a.test").is_empty());
    assert!(refusal_targets(&[], "a.test").is_empty());
}

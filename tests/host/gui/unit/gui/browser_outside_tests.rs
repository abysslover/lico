use super::{sign_in_refused, wanted};

#[test]
fn the_refusal_of_google_is_known_and_no_other_page_is_taken_for_it() {
    for url in ["https://accounts.google.com/v3/signin/rejected?continue=https%3A%2F%2Fx.com&rrk=46", "https://accounts.google.com/signin/rejected"] {
        assert!(sign_in_refused(url), "{url}");
    }
    for url in ["https://accounts.google.com/v3/signin/identifier", "https://example.com/signin/rejected", "http://accounts.google.com/signin/rejected", "https://accounts.google.com.example.com/signin/rejected", ""] {
        assert!(!sign_in_refused(url), "{url}");
    }
}

#[test]
fn the_page_that_asked_for_the_sign_in_is_opened_and_never_the_refusal() {
    let refusal = "https://accounts.google.com/v3/signin/rejected?x=1";
    assert_eq!(wanted(refusal, Some("https://x.com/login")), Some("https://x.com/login"));
    assert_eq!(wanted(refusal, None), Some("https://accounts.google.com/"));
    assert_eq!(wanted("https://example.com/a", Some("https://x.com/")), Some("https://example.com/a"), "any other page is opened as it stands");
    assert_eq!(wanted("about:blank", None), None);
}

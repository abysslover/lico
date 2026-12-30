#[test]
fn windows_and_old_mac_line_ends_become_lf() {
    assert_eq!(super::with_lf("a\r\nb\rc\n\r\n\r\rd"), "a\nb\nc\n\n\n\nd");
    assert_eq!(super::with_lf("plain\ttext 한글\n"), "plain\ttext 한글\n");
}

#[test]
fn random_token_returns_twelve_lowercase_hex_chars() {
    let a = super::random_token();
    let b = super::random_token();
    assert_eq!(a.len(), 12);
    assert!(a.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)), "{a}");
    assert_ne!(a, b);
}

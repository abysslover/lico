use super::*;

fn fresh() -> Login {
    Login { state: "waiting", url: None, needs_code: false, exit_code: None, started: Instant::now(), cancel: false, stdin: None }
}

#[test]
fn the_words_agy_asks_for_its_code_in_are_a_prompt_for_a_code_and_the_address_above_them_is_the_sign_in_address() {
    let mut login = fresh();
    let address_line = "https://accounts.google.com/o/oauth2/auth?client_id=x&state=y";
    assert_eq!(address_of(address_line).as_deref(), Some(address_line));
    assert!(!asks_for_code(&mut login, "Open this link in a browser to log in with Google:"), "the line above the address asks for nothing");
    assert!(asks_for_code(&mut login, "Then paste the authorization code, or the full URL of the page you land on, and press Enter: "), "no newline follows the prompt");
    assert!(login.needs_code && login.state == "code");
    let mut again = fresh();
    assert!(asks_for_code(&mut again, "\u{1b}[1mThen PASTE THE AUTHORIZATION CODE\u{1b}[0m"), "capitals and escapes do not hide it");
    let mut claude = fresh();
    assert!(asks_for_code(&mut claude, "Paste code here if prompted >"), "the words of the others still ask");
    assert!(!asks_for_code(&mut fresh(), "authorization is pending"), "a sentence that only says authorization is no prompt");
}

#[test]
fn the_program_of_agys_sign_in_is_the_one_the_host_was_told_and_agy_signs_in_one_way_only() {
    set_agy_program(PathBuf::from("/opt/agy-for-the-test"));
    assert_eq!(agy_program(), PathBuf::from("/opt/agy-for-the-test"));
    assert_eq!(agy_words("browser"), Some(vec!["acp", "--login", "--disable-telemetry"]), "the program's own sign-in (ACP terminal auth) and no telemetry, as a session");
    assert_eq!(agy_words("device"), None, "no other way is supported");
    assert!(!agy_words("browser").unwrap().iter().any(|w| w.contains("skip")), "no flag that skips anything");
}

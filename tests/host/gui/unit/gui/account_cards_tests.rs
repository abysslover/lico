use super::*;
use crate::gui::scroll_oracle::app;

fn acct(id: &str, provider: &str, label: &str, default: bool) -> (String, String, String, bool) {
    (id.into(), provider.into(), label.into(), default)
}

/// A window with the accounts screen open on these accounts (no host: they are put in by hand).
fn list(accounts: Vec<(String, String, String, bool)>) -> App {
    let mut app = app(1.0, false);
    app.panel_open(Step::Accounts);
    app.ui.panel.as_mut().unwrap().accounts = accounts;
    app
}

fn three() -> App {
    list(vec![acct("a1", "claude", "Work", true), acct("a2", "codex", "Home", true), acct("a3", "claude", "Other", false)])
}

#[test]
fn a_card_of_an_account_whose_login_is_lost_says_so_and_the_card_of_a_new_account_never_does() {
    let mut app = three();
    assert!(app.account_cards().iter().all(|c| !c.lost), "nothing is lost until the host says so");
    app.ui.signin.signed_out.insert("a2".into());
    let lost: Vec<(String, bool)> = app.account_cards().iter().map(|c| (c.account.clone(), c.lost)).collect();
    assert_eq!(lost, [("a1".to_string(), false), ("a2".to_string(), true), ("a3".to_string(), false), (String::new(), false)], "the plus has no account");
}

#[test]
fn a_card_of_an_account_the_host_says_is_signed_in_has_the_green_key_and_a_lost_one_the_red_key_never_both() {
    let mut app = three();
    app.signin_note_accounts(&[serde_json::json!({"account": "a1", "signed_in": true}), serde_json::json!({"account": "a2", "signed_in": false}), serde_json::json!({"account": "a3", "signed_in": null})]);
    let keys: Vec<(String, bool, bool)> = app.account_cards().iter().map(|c| (c.account.clone(), c.lost, c.signed_in)).collect();
    assert_eq!(keys, [("a1".to_string(), false, true), ("a2".to_string(), true, false), ("a3".to_string(), false, false), (String::new(), false, false)], "green = signed in, red = lost, none = not known, and the plus has none");
}

#[test]
fn the_key_is_drawn_half_as_big_again_about_the_centre_of_its_target_and_its_ring_stays_inside_the_card() {
    for s in [1.0_f32, 2.0] {
        let card = [10.0 * s, 100.0, 300.0 * s, 100.0 + 16.0 * s];
        let target = key_rect(card, s, true);
        let ink = key_ink(target);
        let side = ink[2] - ink[0];
        assert!((side - 1.5 * (target[2] - target[0])).abs() < 0.01 && (ink[3] - ink[1] - side).abs() < 0.01, "a square half as big again at {s}");
        assert!(((ink[0] + ink[2]) - (target[0] + target[2])).abs() < 0.01 && ((ink[1] + ink[3]) - (target[1] + target[3])).abs() < 0.01, "about the same centre at {s}");
        assert!(side * 0.54 <= card[3] - card[1], "the ring (about 0.54 of the side) is not taller than the card at {s}");
    }
}

#[test]
fn the_key_of_a_lost_login_lies_at_the_right_end_of_the_card_left_of_the_quota_disc() {
    for s in [1.0_f32, 2.0] {
        let card = [10.0 * s, 100.0, 300.0 * s, 100.0 + 30.0 * s];
        for disc in [false, true] {
            let k = key_rect(card, s, disc);
            assert!(k[0] >= card[0] && k[2] <= card[2] && k[1] == card[1] && k[3] == card[3] && k[2] > k[0], "inside the card at {s}, disc {disc}: {k:?}");
            assert_eq!(k[2] - k[0], card[3] - card[1], "a square of the card's height");
        }
        assert_eq!(key_rect(card, s, true)[2], key_rect(card, s, false)[2] - (card[3] - card[1]), "the disc of the quota takes the right end, the key is left of it");
    }
}

#[test]
fn what_is_left_of_a_quota_is_a_tone_by_the_least_of_the_two_figures() {
    assert_eq!(tone_of(None, None), Tone::None);
    assert_eq!(tone_of(Some(3), None), Tone::Critical);
    assert_eq!(tone_of(Some(100), Some(4)), Tone::Critical, "the least counts, the short figure too");
    assert_eq!(tone_of(Some(5), None), Tone::Low, "under 5 is critical, 5 is not");
    assert_eq!(tone_of(Some(19), Some(80)), Tone::Low);
    assert_eq!(tone_of(None, Some(20)), Tone::Ok);
    assert_eq!(tone_of(Some(90), Some(60)), Tone::Ok);
}

#[test]
fn the_list_is_a_card_for_each_account_in_the_line_of_its_number_and_a_plus_two_lines_under_the_last() {
    let mut app = three();
    app.ui.quotas.insert("a2".into(), (Some(3), Some(50)));
    app.ui.ssh_hosts.insert("a3".into(), "far".into());
    let cards = app.account_cards();
    assert_eq!(cards.iter().map(|c| (c.line, c.icon, c.plus)).collect::<Vec<_>>(), [(0, Icon::Claude, false), (1, Icon::Codex, false), (2, Icon::Claude, false), (4, Icon::Plus, true)]);
    assert_eq!(cards.iter().map(|c| c.default).collect::<Vec<_>>(), [true, true, false, false]);
    assert_eq!(cards.iter().map(|c| c.tone).collect::<Vec<_>>(), [Tone::None, Tone::Critical, Tone::None, Tone::None]);
    assert_eq!(cards[2].text, "Other [ssh: far]", "an account on an ssh host says so, as the line does");
    assert_eq!(cards[3].text, "New account");
}

#[test]
fn with_no_account_there_is_only_the_plus_under_the_sentence_and_with_more_than_nine_only_nine_are_cards() {
    let none = list(Vec::new());
    assert_eq!(none.account_cards().iter().map(|c| (c.line, c.plus)).collect::<Vec<_>>(), [(2, true)], "the sentence is line 0, a blank line 1, the key A line 2");
    let many = list((1..=11).map(|i| acct(&format!("a{i}"), "claude", &format!("L{i}"), i == 1)).collect());
    let cards = many.account_cards();
    assert_eq!(cards.len(), 10, "nine accounts and the plus: the digit keys name nine");
    assert_eq!(cards[9].line, 10);
}

#[test]
fn there_are_no_cards_and_no_pictures_on_any_other_screen() {
    let mut app = app(1.0, false);
    assert!(app.account_cards().is_empty() && app.account_buttons().is_empty());
    app.panel_open(Step::Accounts);
    assert!(app.account_buttons().is_empty(), "the list has cards, not the six pictures");
    app.ui.panel.as_mut().unwrap().step = Step::Actions;
    assert!(app.account_cards().is_empty(), "the page has the six pictures, not cards");
}

#[test]
fn an_accounts_page_has_six_pictures_for_the_six_keys_and_the_one_asked_for_once_is_pending() {
    let mut app = three();
    app.ui.panel.as_mut().unwrap().step = Step::Actions;
    let b = app.account_buttons();
    assert_eq!(b.iter().map(|b| (b.icon, b.key)).collect::<Vec<_>>(), [(Icon::Key, 's'), (Icon::Pencil, 'r'), (Icon::Star, 'f'), (Icon::Box, 'k'), (Icon::Trash, 'd'), (Icon::TrashX, 'e')]);
    assert!(b.iter().all(|b| !b.pending));
    assert_eq!(b.iter().map(|b| b.word).collect::<Vec<_>>(), ["Sign in", "Rename", "Default", "Keyring", "Remove", "Wipe"]);
    app.ui.panel.as_mut().unwrap().confirm = Some('e');
    assert_eq!(app.account_buttons().iter().map(|b| b.pending).collect::<Vec<_>>(), [false, false, false, false, false, true]);
}

#[test]
fn a_card_covers_the_line_whose_click_does_what_the_card_says() {
    let n = three().account_cards().len();
    for (i, card) in three().account_cards().iter().enumerate() {
        let mut app = three();
        assert!(app.accounts_or_label_click(card.line), "the line {} of card {i} is clickable", card.line);
        let p = app.ui.panel.as_ref().unwrap();
        if card.plus {
            assert_ne!(p.step, Step::Accounts, "the plus leaves the list for the new account's screen");
        } else {
            assert_eq!((p.step, p.account.as_str()), (Step::Actions, ["a1", "a2", "a3"][i]), "the card {i} opens its own account");
        }
    }
    assert_eq!(n, 4);
    let mut none = list(Vec::new());
    assert!(none.accounts_or_label_click(none.account_cards()[0].line), "with no account the plus is the line of the key A under the sentence");
    assert_ne!(none.ui.panel.as_ref().unwrap().step, Step::Accounts);
}

#[test]
fn a_click_on_a_picture_does_what_its_key_does() {
    let mut app = three();
    app.ui.panel.as_mut().unwrap().step = Step::Actions;
    app.ui.panel.as_mut().unwrap().account = "a2".into();
    assert!(app.account_click(&Action::AccountAct('d')));
    assert!(app.ui.panel.as_ref().unwrap().notice.starts_with("Could not list the sessions"), "the bin ran the key D, which asks the host who is bound first (it has no host here): {}", app.ui.panel.as_ref().unwrap().notice);
    assert!(app.account_click(&Action::AccountAct('f')));
    assert!(app.ui.panel.as_ref().unwrap().notice.starts_with("Not changed"), "the star ran the key F (the window has no host here): {}", app.ui.panel.as_ref().unwrap().notice);
}

#[test]
fn an_action_that_is_not_one_of_the_six_pictures_is_not_taken() {
    let mut app = three();
    assert!(!app.account_click(&Action::WizardPick(0)));
    assert_eq!(app.ui.panel.as_ref().unwrap().step, Step::Accounts);
}

/// The screen of a new account, opened from the list (no form): `agy_found` is whether the program is on this machine (the unit tests start with none found).
fn adding(agy_found: bool) -> App {
    let mut app = three();
    app.open_add_account_from_accounts();
    app.ui.panel.as_mut().unwrap().agy = agy_found;
    app
}

fn provider_of(app: &App) -> String {
    app.ui.panel.as_ref().unwrap().provider.clone()
}

#[test]
fn the_provider_of_a_new_account_is_three_pictures_claude_agy_codex_and_the_one_chosen_is_marked() {
    let app = adding(true);
    let b = app.provider_buttons();
    assert_eq!(b.iter().map(|b| (b.provider, b.icon, b.word, b.chosen, b.enabled)).collect::<Vec<_>>(), [("claude", Icon::Claude, "Claude", true, true), ("agy", Icon::Agy, "agy", false, true), ("codex", Icon::Codex, "Codex", false, true)]);
    assert!(!adding(false).provider_buttons()[1].enabled, "the picture of a program that is not here is grey");
    assert!(adding(false).provider_buttons().iter().filter(|b| b.provider != "agy").all(|b| b.enabled));
    let mut other = adding(true);
    other.ui.panel.as_mut().unwrap().provider = "codex".into();
    assert_eq!(other.provider_buttons().iter().map(|b| b.chosen).collect::<Vec<_>>(), [false, false, true]);
}

#[test]
fn there_are_no_provider_pictures_on_any_other_screen_nor_when_the_form_has_chosen_the_provider() {
    let mut app = three();
    assert!(app.provider_buttons().is_empty(), "the list");
    app.ui.panel.as_mut().unwrap().step = Step::Actions;
    assert!(app.provider_buttons().is_empty(), "an account's page");
    let mut asked = adding(true);
    assert!(!asked.provider_buttons().is_empty());
    asked.form_open();
    asked.ui.panel.as_mut().unwrap().step = Step::Label;
    assert!(asked.provider_buttons().is_empty(), "a new account asked for by the form is of the provider the form is on");
}

#[test]
fn a_click_on_a_picture_chooses_its_provider_agy_has_no_host_and_a_picture_that_cannot_be_chosen_says_why() {
    let mut app = adding(true);
    app.ui.panel.as_mut().unwrap().ssh_hosts = vec!["gpu-box".into()];
    app.cycle_label_host(1);
    assert_eq!(app.ui.panel.as_ref().unwrap().new_ssh_host.as_deref(), Some("gpu-box"));
    assert!(app.account_click(&Action::ProviderPick(1)));
    assert_eq!(provider_of(&app), "agy");
    assert_eq!(app.ui.panel.as_ref().unwrap().new_ssh_host, None, "the host chosen for Claude is not carried to a program that runs here only");
    app.cycle_label_host(1);
    assert_eq!(app.ui.panel.as_ref().unwrap().new_ssh_host, None, "and none can be chosen for it");
    assert!(app.account_click(&Action::ProviderPick(2)));
    assert_eq!(provider_of(&app), "codex");
    let mut grey = adding(false);
    assert!(grey.account_click(&Action::ProviderPick(1)));
    assert_eq!(provider_of(&grey), "claude", "not taken");
    assert_eq!(grey.ui.panel.as_ref().unwrap().notice, "agy is not installed on this machine.");
    assert!(grey.account_click(&Action::ProviderPick(2)));
    assert!(grey.ui.panel.as_ref().unwrap().notice.is_empty(), "a picture that is taken clears what was said");
    assert!(!grey.account_click(&Action::ProviderPick(7)) || provider_of(&grey) == "codex", "a number that is no picture changes nothing");
}

#[test]
fn tab_goes_round_the_providers_that_can_be_chosen_and_back_with_shift() {
    let mut app = adding(true);
    let mut seen = vec![provider_of(&app)];
    for _ in 0..3 {
        app.cycle_label_provider(1);
        seen.push(provider_of(&app));
    }
    assert_eq!(seen, ["claude", "agy", "codex", "claude"]);
    app.cycle_label_provider(-1);
    assert_eq!(provider_of(&app), "codex");
    let mut grey = adding(false);
    grey.cycle_label_provider(1);
    assert_eq!(provider_of(&grey), "codex", "the grey one is skipped");
    grey.cycle_label_provider(1);
    assert_eq!(provider_of(&grey), "claude");
}

#[test]
fn the_screen_of_a_new_agy_account_says_that_the_sign_in_is_the_persons_and_what_the_account_keeps() {
    let mut app = adding(true);
    assert!(!app.panel_view().unwrap().1.iter().any(|l| l.starts_with("Sign-in:")), "Claude signs in inside its account");
    assert!(app.accounts_or_label_click(PROVIDER_LINES));
    let (_, body) = app.panel_view().unwrap();
    assert_eq!(body[PROVIDER_LINES + 1], "Sign-in:  yours, of this desktop. The account keeps its own settings and chats.", "{body:?}");
}

#[test]
fn the_lines_keep_six_blank_lines_for_the_pictures_then_the_provider_and_the_host_but_the_host_never_for_agy() {
    let mut app = adding(true);
    let (title, body) = app.panel_view().unwrap();
    assert_eq!(title, "New claude account");
    assert!(body[..PROVIDER_LINES].iter().all(|l| l.trim().is_empty() && !l.is_empty()), "blank lines with a space in them (an empty line has no height): {body:?}");
    assert!(body[PROVIDER_LINES].starts_with("Provider: < claude >") && body[PROVIDER_LINES + 1].starts_with("Target:"), "{body:?}");
    assert!(app.accounts_or_label_click(PROVIDER_LINES), "the line of the provider is a click on the provider");
    assert_eq!(provider_of(&app), "agy");
    let (title, body) = app.panel_view().unwrap();
    assert_eq!(title, "New agy account");
    assert!(body[PROVIDER_LINES].starts_with("Provider: < agy >") && !body.iter().any(|l| l.starts_with("Target:")), "{body:?}");
    assert!(!app.accounts_or_label_click(PROVIDER_LINES + 1), "no host to click for agy");
    app.ui.panel.as_mut().unwrap().ssh_hosts = vec!["gpu-box".into()];
    assert!(app.accounts_or_label_click(PROVIDER_LINES), "the next provider");
    assert_eq!(provider_of(&app), "codex");
    assert!(app.accounts_or_label_click(PROVIDER_LINES + 1) && app.ui.panel.as_ref().unwrap().new_ssh_host.as_deref() == Some("gpu-box"), "the line of the target cycles the host for Codex");
    assert!(!app.accounts_or_label_click(0), "the blank lines under the pictures are no click");
}

#[test]
fn a_new_account_opens_on_the_provider_last_chosen_if_it_is_one_of_the_three_pictures_that_can_be_chosen_else_on_claude() {
    let mut app = three();
    app.ui.panel.as_mut().unwrap().provider = "agy".into();
    app.open_add_account_from_accounts();
    assert_eq!(provider_of(&app), "claude", "the program is not found (the unit tests find none): its picture is grey, and a grey picture is never the one chosen");
    app.ui.panel.as_mut().unwrap().step = Step::Accounts;
    app.ui.panel.as_mut().unwrap().provider = "codex".into();
    app.open_add_account_from_accounts();
    assert_eq!(provider_of(&app), "codex", "the one chosen last stays");
    app.ui.panel.as_mut().unwrap().provider = "local".into();
    app.open_add_account_from_accounts();
    assert_eq!(provider_of(&app), "claude", "a provider that is no picture is not a provider of accounts");
}

#[test]
fn an_account_of_agy_is_listed_with_the_picture_of_agy() {
    let app = list(vec![acct("g1", "agy", "Google", true)]);
    assert_eq!(app.account_cards()[0].icon, Icon::Agy);
}

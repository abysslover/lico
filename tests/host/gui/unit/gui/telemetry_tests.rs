use super::*;

#[test]
fn the_strip_shows_no_folder_and_keeps_only_the_place_of_a_bot_on_another_machine() {
    // (global, ssh host) -> left out
    let table = [(true, "", true), (true, "gpu-box", false), (false, "", true), (false, "gpu-box", true)];
    for (global, host, left_out) in table {
        assert_eq!(place_is_said_by_the_bar(global, host), left_out, "global {global}, host {host:?}");
    }
}

#[test]
fn the_key_of_the_strip_is_a_square_at_the_left_and_its_picture_is_half_as_big_again_about_its_centre() {
    let (target, ink) = signin_ui::strip_key(10.0, 20.0, 16.0);
    assert_eq!(target, [10.0, 20.0, 26.0, 36.0], "the click target is the square");
    assert_eq!(ink, [6.0, 16.0, 30.0, 40.0], "24 wide about the centre (18, 28)");
}

#[test]
fn a_global_session_says_home_in_the_bottom_bar_with_its_address_here_and_its_host_on_ssh() {
    assert_eq!(home_place(""), "Home  lico://home");
    assert_eq!(home_place("gpu-box"), "Home [ssh:gpu-box]");
}

#[test]
fn the_strip_says_how_full_the_conversation_is_in_the_colours_of_the_persons_limit_and_no_part_without_a_size() {
    let said = |fill| { let (text, level, _) = fill_part(fill, None); (text, level) };
    let table = [
        (None, "Ctx:--", "unknown"),
        (Some((334_000, None)), "Ctx:334k", "critical"),
        (Some((124_000, Some(200_000))), "Ctx:62% (124k/200k)", "ok"),
        (Some((140_000, Some(200_000))), "Ctx:70% (140k/200k)", "low"),
        (Some((301_000, Some(1_050_000))), "Ctx:29% (301k/1.05M)", "critical"),
        (Some((250_000, Some(1_050_000))), "Ctx:24% (250k/1.05M)", "low"),
        (Some((182_000, Some(200_000))), "Ctx:91% (182k/200k)", "critical"),
    ];
    for (fill, text, level) in table {
        assert_eq!(said(fill), (text.to_string(), level));
    }
    let (text, level, _) = fill_part(Some((230_000, Some(1_000_000))), Some(267_000));
    assert_eq!((text.as_str(), level), ("Ctx:23% (230k/1.00M), compacts itself at 267k", "low"));
}

#[test]
fn token_and_reset_formatting_stays_compact_and_exact() {
    assert_eq!(fmt_tokens(0), "0");
    assert_eq!(fmt_tokens(942), "942");
    assert_eq!(fmt_tokens(1_250), "1.2k");
    assert_eq!(fmt_tokens(95_700), "95.7k");
    assert_eq!(fmt_tokens(245_000), "245k");
    assert_eq!(fmt_tokens(2_510_000), "2.51M");

    assert_eq!(fmt_reset(1_000, None), "");
    assert_eq!(fmt_reset(1_000, Some(900)), "");
    assert_eq!(fmt_reset(1_000, Some(1_000 + 45 * 60)), " (45m)");
    assert_eq!(fmt_reset(1_000, Some(1_000 + 3_600 + 16 * 60)), " (1h16m)");
    assert_eq!(fmt_reset(1_000, Some(1_000 + 4 * 86_400 + 9 * 3_600)), " (4d9h)");
}

#[test]
fn a_local_session_shows_its_model_and_says_it_has_no_folder() {
    let mut a = super::super::super::scroll_oracle::app(1.0, false);
    a.session = "s".into();
    a.ui.rows = vec![crate::gui::ui::Row { session: "s".into(), provider: "local".into(), chosen_model: "qwen-small".into(), state: "running".into(), ..Default::default() }];
    let parts = a.session_telemetry_parts(&a.ui.rows[0].clone());
    assert_eq!((parts.0.as_str(), parts.2.as_str()), ("qwen-small", "Local (no files)"));
    a.focus_active_session_dir();
    assert_eq!(a.ui.flash.as_deref(), Some("A local session has no folder."));
}

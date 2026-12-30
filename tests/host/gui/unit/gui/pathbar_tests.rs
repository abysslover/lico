use super::*;

#[test]
fn a_path_is_dir_slash_name_with_the_host_in_front_on_an_ssh_host() {
    assert_eq!(path_text(None, "/work/u/proj", Some("notes.txt")), "/work/u/proj/notes.txt");
    assert_eq!(path_text(None, "/work/u/proj/", None), "/work/u/proj");
    assert_eq!(path_text(Some("gpu-box"), "/srv/app", Some("src")), "gpu-box:/srv/app/src");
    assert_eq!(path_text(Some(""), "/srv/app", None), "/srv/app", "an empty host is no host");
    assert_eq!(path_text(None, "/", None), "/");
    assert_eq!(path_text(None, "/", Some("etc")), "/etc");
    assert_eq!(path_text(None, "", Some("x")), "", "no folder, no path");
}

#[test]
fn a_path_that_does_not_fit_keeps_its_end_behind_an_ellipsis_with_wide_characters_counted_twice() {
    assert_eq!(fit("/work/u/proj", 40), ("/work/u/proj".to_string(), false));
    let long = "/work/u/\u{d55c}\u{ae00}\u{b85c}-\u{c544}\u{c8fc}-\u{ae34}-\u{b514}\u{b809}\u{d130}\u{b9ac}/\u{b450}\u{bc88}\u{c9f8}-\u{ae34}-\u{b514}\u{b809}\u{d130}\u{b9ac}/end";
    let (shown, cut) = fit(long, 30);
    assert!(cut && shown.starts_with('\u{2026}') && long.ends_with(&shown[3..]), "{shown}");
    assert!(width(&shown) + MARK.len() + 2 <= 30, "{shown}: room is left for the mark");
    assert_eq!(fit("short", 3).1, true);
}

#[test]
fn the_pointer_wins_over_the_selection_and_the_selection_over_the_session() {
    let s = |t: &str| Some(t.to_string());
    assert_eq!(pick(s("/a"), s("/b"), s("/c")), ("/a".to_string(), Source::Pointer));
    assert_eq!(pick(None, s("/b"), s("/c")), ("/b".to_string(), Source::Selection));
    assert_eq!(pick(None, s(""), s("/c")), ("/c".to_string(), Source::Session));
    assert_eq!(pick(None, None, None), ("lico://home".to_string(), Source::Home), "Home has no folder: the row says where the person is");
    assert_eq!(pick(None, s(""), s("")), ("lico://home".to_string(), Source::Home), "an empty text is no text");
}

#[test]
fn active_local_llm_and_ssh_terminal_show_their_own_place_over_sidebar_selection() {
    let mut a = super::super::scroll_oracle::app(1.0, false);
    a.ui.sidebar.ssh_host = Some("gpu-box".into());
    a.ui.sidebar.cwd = "/remote/work".into();
    a.ui.rows = vec![crate::gui::ui::Row { session: "loc1".into(), provider: "local".into(), ssh_host: "gpu-box".into(), local_endpoint: "127.0.0.1:8000".into(), state: "running".into(), ..Default::default() }];
    a.session = "loc1".into();
    assert_eq!(a.path_now(), ("local://ssh:gpu-box/127.0.0.1:8000 (chat only, no folder)".into(), Source::Session));

    a.ui.rows = vec![crate::gui::ui::Row { session: "loc_ssh_cwd".into(), provider: "local".into(), ssh_host: "gpu-box".into(), cwd: "/srv/u".into(), local_endpoint: "127.0.0.1:8000".into(), state: "running".into(), ..Default::default() }];
    a.session = "loc_ssh_cwd".into();
    assert_eq!(a.path_now(), ("ssh:gpu-box:/srv/u (local://ssh:gpu-box/127.0.0.1:8000)".into(), Source::Session));

    a.ui.rows = vec![crate::gui::ui::Row { session: "loc_cwd".into(), provider: "local".into(), cwd: "/work/app".into(), local_endpoint: "127.0.0.1:11434".into(), state: "running".into(), ..Default::default() }];
    a.session = "loc_cwd".into();
    assert_eq!(a.path_now(), ("/work/app (local://127.0.0.1:11434)".into(), Source::Session));

    a.session.clear();
    a.terminal_activate("t1");
    a.on_terminal_async(crate::gui::terminal::TermJob::Open, json!({"ok": 1, "tab": "t1", "cwd": "/remote/work", "ssh_host": "gpu-box", "cols": 80, "rows": 24}));
    assert_eq!(a.path_now(), ("ssh:gpu-box:/remote/work".into(), Source::Session));
}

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

#[test]
fn local_reveal_path_accepts_local_paths_and_rejects_remote_or_virtual_places() {
    assert_eq!(local_reveal_path("/work/app"), Some("/work/app".into()));
    assert_eq!(local_reveal_path("/work/app (local://127.0.0.1:11434)"), Some("/work/app".into()));
    assert_eq!(local_reveal_path("C:\\Users\\dev\\proj"), Some("C:\\Users\\dev\\proj".into()));
    assert_eq!(local_reveal_path("D:/repo/app"), Some("D:/repo/app".into()));
    assert_eq!(local_reveal_path("lico://home"), None);
    assert_eq!(local_reveal_path("local://127.0.0.1:11434 (chat only, no folder)"), None);
    assert_eq!(local_reveal_path("ssh:gpu-box:/srv/work"), None);
    assert_eq!(local_reveal_path("gpu-box:/srv/work"), None);
    assert_eq!(local_reveal_path(""), None);
}

#[test]
fn draw_path_bar_places_reveal_button_only_for_local_paths_over_path_copy() {
    let mut a = super::super::scroll_oracle::app(1.0, false);
    let mut buf = vec![0u32; 1200 * 800];
    a.ui.sidebar.cwd = "/srv/local_proj".into();
    a.ui.sidebar.ssh_host = None;
    a.ui.rows = vec![crate::gui::ui::Row { session: "s1".into(), cwd: "/srv/local_proj".into(), state: "idle".into(), ..Default::default() }];
    a.session = "s1".into();
    assert!(a.compose(&mut buf, 1200, 800, 0).is_some());
    let btn = a.ui.path_bar.reveal_rect.expect("local path renders Open reveal button");
    let bar = a.ui.path_bar.rect.unwrap();
    assert!(btn[0] > bar[0] + 100.0 && btn[2] <= bar[2] && btn[1] >= bar[1] && btn[3] <= bar[3]);
    assert_eq!(a.ui.controls.hit_at((btn[0] + btn[2]) * 0.5, (btn[1] + btn[3]) * 0.5), Some(Action::PathReveal));
    assert_eq!(a.ui.controls.hit_at(bar[0] + 20.0, (bar[1] + bar[3]) * 0.5), Some(Action::PathCopy));

    // Remote SSH path hides reveal button
    a.ui.sidebar.ssh_host = Some("gpu-box".into());
    a.ui.rows = vec![crate::gui::ui::Row { session: "s1".into(), ssh_host: "gpu-box".into(), cwd: "/srv/remote".into(), state: "idle".into(), ..Default::default() }];
    assert!(a.compose(&mut buf, 1200, 800, 0).is_some());
    assert!(a.ui.path_bar.reveal_rect.is_none());
}

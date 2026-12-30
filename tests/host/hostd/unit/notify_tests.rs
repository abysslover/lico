use super::*;

#[test]
fn a_window_that_a_notice_starts_is_one_that_follows_the_host() {
    assert_eq!(window_args("/run/user/1/lico/host.sock", Some("/run/user/1")), ["gui"]);
    assert_eq!(window_args("/tmp/x/host.sock", Some("/run/user/1")), ["gui", "--socket", "/tmp/x/host.sock"]);
    assert_eq!(window_args("/tmp/x/host.sock", None), ["gui", "--socket", "/tmp/x/host.sock"]);
}

#[test]
fn notification_body_uses_only_sanitized_label_and_missing_or_disabled_helper_is_clean() {
    let body = format_body("s1234567890", Some("api\nsecret"), Some("/work/api"), "finished");
    assert_eq!(body, "'api secret' finished");
    assert!(!body.contains("s1234567890"));

    // Missing helper binary: returns cleanly without panicking or leaving children.
    assert!(!show(&OsString::from("/nonexistent/lico_no_such_notify_send"), "'api' finished"));

    // Without DBUS_SESSION_BUS_ADDRESS (e.g. headless Xvfb), default notify-send is skipped so GLib never autolaunches dbus-daemon.
    assert_eq!(notify_bin_from(None, None), None);
    assert_eq!(notify_bin_from(None, Some(OsString::new())), None);
    assert_eq!(notify_bin_from(None, Some(OsString::from("unix:path=/run/user/1000/bus"))), Some(OsString::from("notify-send")));
    assert_eq!(notify_bin_from(Some(OsString::new()), Some(OsString::from("unix:path=/run/user/1000/bus"))), None);
    assert_eq!(notify_bin_from(Some(OsString::from("/bin/true")), None), Some(OsString::from("/bin/true")));

    // Enabled vs disabled in settings.json with a tiny shell double.
    let dir = std::env::temp_dir().join(format!("lico_notify_{}", lico_util::random::random_hex(6)));
    let handoff = dir.join("handoff");
    std::fs::create_dir_all(&handoff).unwrap();
    let out = dir.join("calls.txt");
    let bin = dir.join("mock_notify.sh");
    lico_testkit::stand_in(&bin, &format!("#!/bin/sh\necho \"$*\" >> '{}'\n", out.display()));

    assert!(notifications_enabled(&settings_path(&handoff)), "notifications default to on");
    assert!(!show(&OsString::from(&bin), "'docs' needs approval"), "it went away and was not clicked");
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "--action=default=Open --app-name=Lico Lico 'docs' needs approval\n");

    let clicked = dir.join("clicked.sh");
    lico_testkit::stand_in(&clicked, "#!/bin/sh\necho default\n");
    assert!(show(&OsString::from(&clicked), "'docs' finished"));
    // one that knows no actions shows the notice as before, and nothing is taken for a click
    let (old, plain) = (dir.join("old.sh"), dir.join("plain.txt"));
    lico_testkit::stand_in(&old, &format!("#!/bin/sh\ncase \"$1\" in --action*) echo default; exit 1;; esac\necho \"$*\" >> '{}'\necho default\n", plain.display()));
    assert!(!show(&OsString::from(&old), "'docs' finished"));
    assert_eq!(std::fs::read_to_string(&plain).unwrap(), "--app-name=Lico Lico 'docs' finished\n");
    // the oldest is let go when there are too many
    let stays = dir.join("stays.sh");
    lico_testkit::stand_in(&stays, "#!/bin/sh\nexec sleep 60\n");
    let first = NEWEST.fetch_add(1, Ordering::Relaxed) + 1;
    let waits = std::thread::spawn({ let stays = OsString::from(&stays); move || run_once(&stays, &[], first) });
    NEWEST.fetch_add(NOTICES, Ordering::Relaxed);
    assert_eq!(waits.join().unwrap(), None);

    crate::host_settings::set_settings(&handoff, None, Some(false)).unwrap();
    assert!(!notifications_enabled(&settings_path(&handoff)));
    fire_with(&handoff, OsString::from(&bin), "s1111111", Some("docs"), None, "finished", || {});
    std::thread::sleep(Duration::from_millis(40));
    assert_eq!(std::fs::read_to_string(&out).unwrap().lines().count(), 1, "nothing fired while disabled");
    let _ = std::fs::remove_dir_all(&dir);
}

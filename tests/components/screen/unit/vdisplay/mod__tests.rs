use super::*;

#[test]
fn two_sessions_get_distinct_displays_survive_caller_thread_exit_and_leave_no_process_after_stop() {
    let _pass = crate::testgate::X_SERVERS.enter(); // its servers are started below by the program itself
    let a = format!("vd-test-a-{}", lico_util::random::random_hex(4));
    let b = format!("vd-test-b-{}", lico_util::random::random_hex(4));
    let a_clone = a.clone();
    let da = std::thread::spawn(move || ensure_for_session(&a_clone).expect("xvfb a")).join().unwrap();
    std::thread::sleep(Duration::from_millis(50));
    let db = std::thread::spawn({
        let b_clone = b.clone();
        move || ensure_for_session(&b_clone).expect("xvfb b")
    })
    .join()
    .unwrap();
    assert_ne!(da, db, "two sessions never share a virtual display even after their HTTP request threads exit");
    assert_eq!(ensure_for_session(&a).unwrap(), da, "a second call reuses the live Xvfb");
    let pid_a = pid_of(&a).expect("pid a");
    let (disp, fig) = info(&a).expect("info a");
    assert_eq!(disp, da);
    assert!(fig.private_kb > 0 && fig.rss_kb >= fig.private_kb && fig.processes == 1, "{fig:?}");
    assert!(stop(&a) && !stop(&a));
    assert!(info(&a).is_none());
    assert!(!std::path::Path::new(&format!("/proc/{pid_a}")).exists(), "Xvfb was reaped");
    assert!(stop(&b));
}

/// On a busy computer the server does not end in the time it is given; here it is held.
#[test]
fn a_server_that_has_to_be_killed_leaves_no_socket_and_one_in_use_stays() {
    let _pass = crate::testgate::X_SERVERS.enter();
    let session = format!("vd-test-c-{}", lico_util::random::random_hex(4));
    let display = ensure_for_session(&session).expect("xvfb");
    let made = socket_of(&display);
    let (path, _) = made.clone().expect("a running server has a socket");
    remove_socket(&display, &made);
    assert!(std::path::Path::new(&path).exists(), "a server answers there");
    // SAFETY: a plain system call; 19 is SIGSTOP, and the server is the test's own.
    unsafe { kill(pid_of(&session).unwrap() as i32, 19) };
    assert!(stop(&session));
    assert!(!std::path::Path::new(&path).exists());
}

#[test]
fn idle_secs_clamps_to_at_most_ten_minutes_and_ignores_zero_or_invalid() {
    assert_eq!(clamp_idle_secs(None), DEFAULT_IDLE_SECS);
    assert_eq!(clamp_idle_secs(Some("0")), DEFAULT_IDLE_SECS);
    assert_eq!(clamp_idle_secs(Some("bad")), DEFAULT_IDLE_SECS);
    assert_eq!(clamp_idle_secs(Some("120")), 120);
    assert_eq!(clamp_idle_secs(Some("86400")), DEFAULT_IDLE_SECS);
}

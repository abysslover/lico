use super::*;

#[test]
fn create_request_supports_local_flags_and_rejects_unknown_flags() {
    let cwd = Path::new("/work/repo");
    let req = create_request(
        &[
            "--kind", "local", "--endpoint", "127.0.0.1:8000", "--api", "openai", "--model", "qwen4",
            "--llm-ssh-host", "gpu-box", "--vision", "--effort", "none", "--no-thinking", "--response-format", "json_object",
        ],
        cwd,
    )
    .unwrap();
    assert_eq!(req["pane_host"], json!("local"));
    assert_eq!(req["ssh_host"], json!("gpu-box"));
    assert_eq!(req["vision"], json!(true));
    assert_eq!(req["effort"], json!("none"));
    assert_eq!(req["enable_thinking"], json!(false));
    assert_eq!(req["response_format"], json!("json_object"));

    let overridden = create_request(
        &["--kind", "local", "--llm-ssh-host", "gpu-box", "--pane-host", "ssh", "--no-vision", "--thinking", "on"],
        cwd,
    )
    .unwrap();
    assert_eq!(overridden["pane_host"], json!("ssh"));
    assert_eq!(overridden["vision"], json!(false));
    assert_eq!(overridden["enable_thinking"], json!(true));

    assert_eq!(create_request(&["--unknown-flag"], cwd), Err("usage"));
    assert_eq!(create_request(&["--vision", "--no-vision"], cwd), Err("usage"));
    assert_eq!(create_request(&["--thinking", "on", "--no-thinking"], cwd), Err("usage"));
    assert_eq!(create_request(&["--pane-host", "remote"], cwd), Err("usage"));
    assert_eq!(create_request(&["--response-format", "xml"], cwd), Err("usage"));
}

#[test]
fn parse_history_accepts_latest_omitted_before_and_explicit_seq() {
    assert_eq!(parse_history(&["s1"]), Ok(("s1".into(), HistoryBefore::Latest, 100)));
    assert_eq!(parse_history(&["s1", "latest"]), Ok(("s1".into(), HistoryBefore::Latest, 100)));
    assert_eq!(parse_history(&["s1", "latest", "25"]), Ok(("s1".into(), HistoryBefore::Latest, 25)));
    assert_eq!(parse_history(&["s1", "10", "50"]), Ok(("s1".into(), HistoryBefore::Seq(10), 50)));
    assert_eq!(parse_history(&[]), Err("usage"));
    assert_eq!(parse_history(&["-bad"]), Err("usage"));
    assert_eq!(parse_history(&["s1", "latest", "0"]), Err("usage"));
}

#[test]
fn parse_send_handles_images_wait_timeout_and_double_dash() {
    assert_eq!(
        parse_send(&["s1", "--image", "a.png", "--image", "b.png", "--wait", "--timeout", "30", "describe"]),
        Ok((
            "s1".into(),
            SendMode::Direct { text: "describe".into(), request_id: None, images: vec!["a.png".into(), "b.png".into()], wait: true, timeout_s: 30 }
        ))
    );
    assert_eq!(
        parse_send(&["s1", "--wait", "--", "--help"]),
        Ok(("s1".into(), SendMode::Direct { text: "--help".into(), request_id: None, images: vec![], wait: true, timeout_s: 120 }))
    );
    assert!(parse_send(&["s1", "--timeout", "10", "hi"]).is_err());
    assert!(parse_send(&["s1", "--image", "1.png", "--image", "2.png", "--image", "3.png", "--image", "4.png", "--image", "5.png", "hi"]).is_err());
    assert!(parse_send(&["s1", "--conversation", "--from", "s0", "--wait"]).is_err());
    assert_eq!(parse_send(&["s1", "--conversation", "--from", "s0", "--full"]), Ok(("s1".into(), SendMode::Conversation { from: "s0".into(), full: true })));
    assert_eq!(parse_send(&["s1", "--conversation", "--from", "s0"]), Ok(("s1".into(), SendMode::Conversation { from: "s0".into(), full: false })));
    assert!(parse_send(&["s1", "--full", "hi"]).is_err());
    assert_eq!(parse_send(&["Right", "--from", "Left", "--wait", "--timeout", "30", "hi"]), Ok(("Right".into(), SendMode::PeerWait { from: "Left".into(), text: "hi".into(), timeout_s: 30 })));
    assert_eq!(parse_send(&["Right", "--from", "Left", "hi"]), Ok(("Right".into(), SendMode::PeerText { from: "Left".into(), text: "hi".into() })));
    assert!(parse_send(&["Right", "--from", "Left", "--timeout", "30", "hi"]).is_err() && parse_send(&["Right", "--from", "Left", "--wait", "--image", "a.png", "hi"]).is_err());
}

#[test]
fn turn_waiter_reconstructs_answer_and_separates_notes() {
    let mut w = TurnWaiter::new(4);
    assert_eq!(w.push_line(5, ">> hello"), None);
    assert_eq!(w.push_line(6, "[tool bash] done (run)"), None);
    assert_eq!(w.push_line(7, "> args: {\"cmd\":\"pwd\"}"), None);
    assert_eq!(w.push_line(8, "First line"), None);
    assert_eq!(w.push_line(9, "[agent] > quoted"), None);
    assert_eq!(w.push_line(10, "[agent] >> not-echo"), None);
    assert_eq!(w.push_line(11, "[turn completed]"), Some("completed"));
    assert_eq!(w.answer(), "First line\n> quoted\n>> not-echo");
    assert_eq!(w.notes, vec!["[tool bash] done (run)", "> args: {\"cmd\":\"pwd\"}"]);
    assert_eq!(w.last_seq, 11);
}

#[test]
fn decode_rec_text_prefers_text_and_falls_back_to_hex() {
    assert_eq!(decode_rec_text(&json!({"text": "ok", "data": "6e6f"})).as_deref(), Some("ok"));
    assert_eq!(decode_rec_text(&json!({"data": "686921"})).as_deref(), Some("hi!"));
    assert_eq!(decode_rec_text(&json!({"data": "0"})), None);
}

use super::*;

#[test]
fn parse_archive_handles_session_and_provider_conv_with_flags() {
    assert_eq!(
        parse_archive(&["agy:7c4a0135-0bac"]),
        Ok(ArchiveArgs { target: ArchiveTarget::Conv { provider: "agy".into(), provider_session: "7c4a0135-0bac".into() }, archived: true, force: false })
    );
    assert_eq!(
        parse_archive(&["InhouseData-Refiner", "--force"]),
        Ok(ArchiveArgs { target: ArchiveTarget::Session("InhouseData-Refiner".into()), archived: true, force: true })
    );
    assert_eq!(
        parse_archive(&["--unarchive", "s236224"]),
        Ok(ArchiveArgs { target: ArchiveTarget::Session("s236224".into()), archived: false, force: false })
    );
    assert_eq!(parse_archive(&[]), Err("usage"));
    assert_eq!(parse_archive(&["local:abc"]), Err("usage"));
    assert_eq!(parse_archive(&["agy:"]), Err("usage"));
    assert_eq!(parse_archive(&["s1", "--unknown"]), Err("usage"));
    assert_eq!(parse_archive(&["s1", "s2"]), Err("usage"));

    // force is omitted when false so older daemons accept unforced calls
    let plain = archive_request_conv("agy", "c1", true, false);
    assert!(plain.get("force").is_none() && plain["archived"] == json!(true));
    let forced = archive_request_conv("agy", "c1", true, true);
    assert_eq!(forced["force"], json!(true));
    let by_sess = archive_request_session("s1", true, false);
    assert!(by_sess.get("force").is_none() && by_sess["session"] == json!("s1"));
}

#[test]
fn parse_close_or_purge_supports_hide_tab_on_close_only() {
    assert_eq!(
        parse_close_or_purge("close", &["MySession", "--hide-tab", "--keep-worktree"]),
        Ok(CloseArgs { target: "MySession".into(), worktree: Some("keep"), force_dirty: false, hide_tab: true })
    );
    assert_eq!(parse_close_or_purge("purge", &["MySession", "--hide-tab"]), Err("usage"));
    assert_eq!(parse_close_or_purge("delete", &["MySession", "--hide-tab"]), Err("usage"));
    assert_eq!(parse_close_or_purge("close", &[]), Err("usage"));
    assert_eq!(parse_close_or_purge("close", &["--hide-tab"]), Err("usage"));
}

#[test]
fn parse_focus_requires_single_target_word() {
    assert_eq!(parse_focus(&["DataSpec-Refiner"]), Ok("DataSpec-Refiner".into()));
    assert_eq!(parse_focus(&["s90bb9a6"]), Ok("s90bb9a6".into()));
    assert_eq!(parse_focus(&[]), Err("usage"));
    assert_eq!(parse_focus(&["a", "b"]), Err("usage"));
    assert_eq!(parse_focus(&["--bad"]), Err("usage"));
    assert!(focus_allowed(false).is_ok());
    assert!(focus_allowed(true).is_err());
}

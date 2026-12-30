use super::*;

fn test_shared(dir: &std::path::Path) -> Shared {
    crate::test_shared::shared_with(crate::test_shared::config(dir))
}

#[test]
fn search_scans_multiple_segments_across_sessions_with_ascii_and_unicode_and_skips_purged_or_synthetic() {
    let dir = std::env::temp_dir().join(format!("lico_search_{}", lico_util::random::random_hex(6)));
    let shared = test_shared(&dir);
    let make = |id: &str, name: &str, provider: &'static str, text_mode: bool| {
        let mut s = Session::new(id.to_string(), false, &shared.cfg.log_dir, 64, 8);
        s.text_mode = text_mode;
        s.provider = provider;
        s.settings.name = Some(name.to_string());
        Arc::new(Mutex::new(s))
    };
    let a = make("s11111111", "api", "claude", true);
    let b = make("s22222222", "docs", "codex", true);
    let syn = make("s33333333", "raw", "", false);
    {
        let mut sa = a.lock().unwrap();
        for i in 0..45 {
            sa.append(format!("line {i} ordinary output").into_bytes());
        }
        sa.append(b"Found LOGIN_TOKEN mismatch in auth.py".to_vec()); // seq 45 (older than the 8-line in-memory window once more lines follow)
        for i in 46..60 {
            sa.append(format!("later line {i}").into_bytes());
        }
    }
    {
        let mut sb = b.lock().unwrap();
        sb.append("한글 검색 테스트 login_token second session".as_bytes().to_vec());
    }
    syn.lock().unwrap().append(b"login_token in synthetic".to_vec());
    shared.sessions.write().unwrap().extend([a.clone(), b.clone(), syn]);

    let one = search_op(&shared, "login_token", Some("s11111111"), 50).unwrap();
    assert_eq!(one["scope"], json!("session"));
    assert_eq!(one["total"], json!(1));
    assert_eq!(one["matches"][0]["seq"], json!(45));

    let all = search_op(&shared, "login_token", None, 50).unwrap();
    assert_eq!(all["scope"], json!("all"));
    assert_eq!(all["total"], json!(2));
    assert_eq!(all["matches"][0]["session"], json!("s11111111"));
    assert_eq!(all["matches"][1]["session"], json!("s22222222"));

    let kor = search_op(&shared, "검색 테스트", None, 50).unwrap();
    assert_eq!(kor["total"], json!(1));
    assert_eq!(kor["matches"][0]["name"], json!("docs"));

    // Purged session disappears from search.
    b.lock().unwrap().purged = true;
    let after_purge = search_op(&shared, "login_token", None, 50).unwrap();
    assert_eq!(after_purge["total"], json!(1));
    assert_eq!(search_op(&shared, "login_token", Some("s22222222"), 50), Err("unknown_session"));
    let _ = std::fs::remove_dir_all(&dir);
}

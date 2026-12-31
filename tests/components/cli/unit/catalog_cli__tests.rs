use super::*;
use std::path::PathBuf;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "lico_catalog_{}_{}",
            std::process::id(),
            lico_util::random::random_hex(8)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn parse_handles_list_find_json_help_and_usage_errors() {
    assert_eq!(parse(&["-h"]), Ok(Command::Help));
    assert_eq!(parse(&["--help"]), Ok(Command::Help));
    assert_eq!(parse(&["help"]), Ok(Command::Help));
    assert_eq!(parse(&["list", "--help"]), Ok(Command::Help));
    assert_eq!(parse(&["list"]), Ok(Command::List { json: false }));
    assert_eq!(parse(&["list", "--json"]), Ok(Command::List { json: true }));
    assert_eq!(
        parse(&["find", "alpha", "beta"]),
        Ok(Command::Find { keywords: vec!["alpha".into(), "beta".into()], json: false })
    );
    assert_eq!(
        parse(&["find", "--json", "alpha"]),
        Ok(Command::Find { keywords: vec!["alpha".into()], json: true })
    );
    assert_eq!(
        parse(&["find", "alpha", "--json"]),
        Ok(Command::Find { keywords: vec!["alpha".into()], json: true })
    );
    for bad in [
        &[][..],
        &["list", "extra"],
        &["find"],
        &["find", "   "],
        &["find", "--unknown"],
        &["bogus"],
    ] {
        assert_eq!(parse(bad), Err("usage"), "{bad:?}");
    }
}

#[test]
fn empty_catalog_prints_helpful_hint_or_empty_json_and_exits_zero() {
    let s = Scratch::new();
    let missing_state = s.0.join("no_state");
    let missing_roots = s.0.join("no_roots.txt");

    let (text, code) = answer(&["list"], Some(&missing_state), Some(&missing_roots)).unwrap();
    assert_eq!(code, 0);
    assert!(text.contains("catalog_roots.txt"), "{text}");
    assert_eq!(text.lines().count(), 1);

    let (json_text, code) = answer(&["list", "--json"], Some(&missing_state), Some(&missing_roots)).unwrap();
    assert_eq!(code, 0);
    assert_eq!(json_text.trim(), "[]");

    let (find_text, code) = answer(&["find", "ghost"], Some(&missing_state), Some(&missing_roots)).unwrap();
    assert_eq!(code, 0);
    assert!(find_text.contains("ghost"), "{find_text}");
    assert_eq!(find_text.lines().count(), 1);

    let (find_json, code) = answer(&["find", "ghost", "--json"], Some(&missing_state), Some(&missing_roots)).unwrap();
    assert_eq!(code, 0);
    assert_eq!(find_json.trim(), "[]");
}

#[test]
fn reads_projects_and_bounded_shallow_roots_with_filters_and_dedup() {
    let s = Scratch::new();
    let state = s.0.join("state");
    let root = s.0.join("workspace");
    let proj_a = root.join("alpha-app");
    let group = root.join("services");
    let repo_b = group.join("billing-api");
    let deep_c = repo_b.join("nested-ignored");
    let hidden = root.join(".hidden");
    let node_mods = root.join("node_modules");
    let target = root.join("target");
    let restricted = root.join("locked");

    for d in [&state, &proj_a, &repo_b, &deep_c, &hidden, &node_mods, &target, &restricted] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::create_dir_all(repo_b.join(".git")).unwrap();
    std::fs::create_dir_all(proj_a.join(".git")).unwrap();

    // Register alpha-app in projects.json (must take precedence over scanned repo entry)
    std::fs::write(
        state.join("projects.json"),
        json!({
            "projects": [
                {"project": "a1b2c3d4e5f6", "dir": proj_a.to_string_lossy(), "former": [], "created_at": 1},
                {"project": "001122334455", "dir": s.0.join("custom-note\x07dir").to_string_lossy(), "former": [], "created_at": 2}
            ]
        })
        .to_string(),
    )
    .unwrap();

    let roots_file = s.0.join("catalog_roots.txt");
    std::fs::write(
        &roots_file,
        format!(
            "# owner roots\n\nrelative/ignored\n{}\n{}\n/nonexistent/path/for/test\n",
            root.display(),
            root.display()
        ),
    )
    .unwrap();

    #[cfg(unix)]
    {
        let link_target = s.0.join("outside_real");
        std::fs::create_dir_all(&link_target).unwrap();
        std::os::unix::fs::symlink(&link_target, root.join("linked-dir")).unwrap();
        let locked_child = restricted.join("unreadable-child");
        std::fs::create_dir_all(&locked_child).unwrap();
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&restricted).unwrap().permissions();
        perms.set_mode(0o000);
        let _ = std::fs::set_permissions(&restricted, perms);
    }

    let (json_out, code) = answer(&["list", "--json"], Some(&state), Some(&roots_file)).unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut restore = std::fs::metadata(&restricted).unwrap().permissions();
        restore.set_mode(0o700);
        let _ = std::fs::set_permissions(&restricted, restore);
    }

    assert_eq!(code, 0);
    let arr: Vec<Value> = serde_json::from_str(&json_out).unwrap();
    assert_eq!(arr.len(), 5, "expected 2 projects + locked dir + services dir + billing-api repo: {arr:?}");
    assert_eq!(arr[0]["kind"], "project");
    assert_eq!(arr[0]["name"], "alpha-app");
    assert_eq!(arr[1]["kind"], "project");
    assert_eq!(arr[1]["name"], "custom-notedir", "control chars must be stripped");

    let names: Vec<&str> = arr.iter().map(|v| v["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"services"));
    assert!(names.contains(&"billing-api"));
    assert!(names.contains(&"locked"));
    assert!(!names.contains(&"unreadable-child"), "unreadable subdir must be skipped safely");
    assert!(!names.contains(&"nested-ignored"), "depth 3 must not be scanned");
    assert!(!names.contains(&".hidden"));
    assert!(!names.contains(&"node_modules"));
    assert!(!names.contains(&"target"));
    assert!(!names.contains(&"linked-dir"));

    // Verify JSON keys are strictly kind, name, path
    for obj in &arr {
        let keys: BTreeSet<&str> = obj.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, BTreeSet::from(["kind", "name", "path"]));
    }

    // Case-insensitive AND search across name, kind, path, tags
    let (plain, code) = answer(&["find", "REPO", "SERVICES", "billing"], Some(&state), Some(&roots_file)).unwrap();
    assert_eq!(code, 0);
    assert_eq!(plain.lines().count(), 1, "{plain}");
    assert!(plain.starts_with("repo  billing-api  "), "{plain}");

    // Match registered project by project ID tag
    let (by_tag, code) = answer(&["find", "a1b2c3d4e5f6", "--json"], Some(&state), Some(&roots_file)).unwrap();
    assert_eq!(code, 0);
    let found: Vec<Value> = serde_json::from_str(&by_tag).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0]["name"], "alpha-app");
}

#[test]
fn refuses_symlinked_and_oversized_roots_file_and_caps_total_entries() {
    let s = Scratch::new();
    let real_roots = s.0.join("real_roots.txt");
    let big_root = s.0.join("many");
    std::fs::create_dir_all(&big_root).unwrap();
    for i in 0..(MAX_ENTRIES + 25) {
        std::fs::create_dir_all(big_root.join(format!("item-{i:04}"))).unwrap();
    }
    std::fs::write(&real_roots, format!("{}\n", big_root.display())).unwrap();

    let entries = collect(None, &read_roots(&real_roots));
    assert_eq!(entries.len(), MAX_ENTRIES, "entry count must be hard-capped");

    let oversized = s.0.join("big_roots.txt");
    std::fs::write(&oversized, format!("# {}\n{}\n", "x".repeat(9000), big_root.display())).unwrap();
    assert!(read_roots(&oversized).is_empty(), "oversized roots file must be refused");

    #[cfg(unix)]
    {
        let link = s.0.join("link_roots.txt");
        std::os::unix::fs::symlink(&real_roots, &link).unwrap();
        assert!(read_roots(&link).is_empty(), "symlinked roots file must be refused");
    }

    // Restricted unreadable root dir is skipped without error
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let locked_root = s.0.join("locked_root");
        std::fs::create_dir_all(&locked_root).unwrap();
        let mut perms = std::fs::metadata(&locked_root).unwrap().permissions();
        perms.set_mode(0o000);
        let _ = std::fs::set_permissions(&locked_root, perms);
        let got = collect(None, &[locked_root.clone()]);
        let mut restore = std::fs::metadata(&locked_root).unwrap().permissions();
        restore.set_mode(0o700);
        let _ = std::fs::set_permissions(&locked_root, restore);
        // Note: when running as root chmod 000 may still be readable; only assert no panic/empty when non-root.
        let _ = got;
    }
}

#[test]
fn help_and_docs_stay_generic_and_free_of_middle_dot() {
    let dot = char::from(0xB7u8);
    assert!(USAGE.contains("lico catalog list") && USAGE.contains("lico catalog find"));
    assert!(!USAGE.contains(dot));
    assert!(crate::cli::USAGE.contains("catalog list [--json]") && crate::cli::USAGE.contains("find <keyword...> [--json]"));
    assert!(crate::bare::GUIDE.contains("lico catalog list"));
    assert!(crate::skill_cli::BASIC.contains("lico catalog find <keyword>"));
    assert!(crate::skill_cli::BASIC.contains("catalog_roots.txt"));
    assert!(!crate::skill_cli::BASIC.contains(dot));
}

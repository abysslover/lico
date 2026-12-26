//! The kept Local LLM chats as items of a list, with a stand-in for `ssh` that runs the far end here, in a home of its own. No session of the real machine is read.

use super::*;
use lico_core::core::Config;
use lico_host_guard::handoff::Scratch;
use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicUsize;
use std::sync::RwLock;
use std::time::Instant;

fn shared_with_ssh(dir: &Path) -> Shared {
    std::fs::create_dir_all(dir.join("log")).unwrap();
    std::fs::create_dir_all(dir.join("home/work")).unwrap();
    let ssh = dir.join("ssh.sh");
    lico_testkit::stand_in(&ssh, &format!("#!/bin/sh\nfor last; do :; done\nexport HOME={}\nunset XDG_STATE_HOME\nexec sh -c \"$last\"\n", dir.join("home").display()));
    Shared {
        cfg: Config {
            login_bin: None, login_args: Vec::new(), login_timeout: 60, log_dir: dir.join("log"), agent: PathBuf::new(),
            retain: 500, window: 20, queue_bytes: 1 << 20, payload: 4096, max_sessions: 8, codex: PathBuf::new(), codex_args: Vec::new(),
            claude: PathBuf::new(), claude_args: Vec::new(), cred_bin: PathBuf::new(), cred_args: Vec::new(), job_bin: PathBuf::new(),
            cred_dir: dir.join("cred"), workspace_root: dir.join("work"), handoff_dir: dir.join("handoff"),
            accounts_dir: dir.join("accounts"), registry_dir: dir.join("registry"), ssh_bin: ssh, ssh_config: None, text: true, realistic_text: false,
        },
        sessions: RwLock::new(Vec::new()),
        views: Mutex::new(HashMap::new()),
        started: Instant::now(),
        pending_creates: AtomicUsize::new(0),
        accounts: Default::default(),
        logins: Default::default(),
        clip: Default::default(),
        calls: Default::default(),
        panes: Default::default(),
    }
}

fn keep(dir: &Path, name: &str, record: &str, about: Option<String>) {
    let folder = dir.join("home/.local/state/lico/kept/local");
    std::fs::create_dir_all(&folder).unwrap();
    for d in [folder.clone(), folder.parent().unwrap().to_path_buf()] {
        std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    for (file, text) in [(format!("{name}.jsonl"), Some(record.to_string())), (format!("{name}.about"), about)] {
        if let Some(text) = text {
            std::fs::write(folder.join(&file), text).unwrap();
            std::fs::set_permissions(folder.join(&file), std::fs::Permissions::from_mode(0o600)).unwrap();
        }
    }
}

#[test]
fn a_kept_chat_is_an_item_of_its_folder_with_the_title_of_its_note_or_its_first_words_and_its_record_name_as_its_number() {
    let scratch = Scratch::new("chats_kept_items");
    let shared = shared_with_ssh(&scratch.0);
    let work = scratch.0.join("home/work");
    let at = |cwd: &Path, more: &str| Some(format!("{{\"cwd\":\"{}\"{more}}}", cwd.display()));
    keep(&scratch.0, "s00000000000000aa", "{\"v\":1,\"t\":\"user\",\"text\":\"what is in this folder?\"}\n", at(&work, ""));
    keep(&scratch.0, "s00000000000000bb", "{\"v\":1,\"t\":\"user\",\"text\":\"ignored\"}\n", at(&work, ",\"title\":\"The plan of the week\""));
    keep(&scratch.0, "s00000000000000cc", "", at(&work, ""));
    keep(&scratch.0, "s00000000000000dd", "{\"v\":1,\"t\":\"user\",\"text\":\"of the home\"}\n", None);
    let folder = work.to_str().unwrap();
    let (mut found, more) = items(&shared, "far", folder, &[]).unwrap();
    found.sort_by(|a, b| a.provider_session.cmp(&b.provider_session));
    assert!(!more);
    let said: Vec<(&str, &str)> = found.iter().map(|it| (it.provider_session.as_str(), it.title.as_str())).collect();
    assert_eq!(said, vec![("s00000000000000aa", "what is in this folder?"), ("s00000000000000bb", "The plan of the week"), ("s00000000000000cc", "Local LLM (s0000000)")]);
    for it in &found {
        assert_eq!((it.provider.as_str(), it.ssh_host.as_deref(), it.cwd.as_deref(), it.account.as_deref(), it.recorded, it.global), ("local", Some("far"), Some(folder), None, true, false));
        assert!(it.open_session.is_none() && it.open_state.is_none() && it.file.is_none() && it.updated_at > 0);
    }
    let home = scratch.0.join("home");
    assert_eq!(items(&shared, "far", home.to_str().unwrap(), &[]).unwrap().0.iter().map(|it| it.title.as_str()).collect::<Vec<_>>(), vec!["of the home"], "a record whose note names no folder is of the home");
    // a computer that cannot say has none, and nothing fails
    std::fs::set_permissions(home.join(".local/state/lico/kept/local"), std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(items(&shared, "far", folder, &[]).unwrap().0.is_empty());
    // a home that is not there keeps no list to tell, and
    std::fs::rename(&home, scratch.0.join("off")).unwrap();
    assert_eq!(items(&shared, "far", folder, &[]).err(), Some("folder_missing"));
    // one that went away says so: an empty list would say that its chats are gone
    lico_testkit::stand_in(&scratch.0.join("ssh.sh"), "#!/bin/sh\nexit 255\n");
    assert_eq!(items(&shared, "far", folder, &[]).err(), Some("ssh_unreachable"));
}

#[test]
fn a_record_something_else_named_is_an_item_in_the_folder_its_note_says_and_in_the_home_when_the_note_says_none_or_no_path() {
    let scratch = Scratch::new("chats_kept_found");
    let shared = shared_with_ssh(&scratch.0);
    let noted = |name: &str, about: Option<&str>| Kept {
        name: name.into(),
        bytes: 10,
        changed_at: 1_700_000_000,
        about: about.map(|a| serde_json::from_str(a).unwrap()),
        first: "the first words".into(),
    };
    let kept = vec![
        noted("s00000000000000aa", Some("{\"cwd\":\"/srv/work\",\"title\":\"The plan\"}")),
        noted("s00000000000000bb", Some("{\"cwd\":\"~/notes\"}")),
        noted("s00000000000000cc", Some("{\"cwd\":\"work/here\"}")),
        noted("s00000000000000dd", Some("{\"cwd\":\"/srv/a\\nb\"}")),
        noted("s00000000000000ee", Some("{\"cwd\":7}")),
        noted("s00000000000000ff", None),
    ];
    let items = found(&shared, "far", kept);
    let said: Vec<(&str, &str, &str)> = items.iter().map(|it| (it.provider_session.as_str(), it.cwd.as_deref().unwrap(), it.title.as_str())).collect();
    assert_eq!(
        said,
        vec![
            ("s00000000000000aa", "/srv/work", "The plan"),
            ("s00000000000000bb", "~/notes", "the first words"),
            ("s00000000000000cc", "~", "the first words"),
            ("s00000000000000dd", "~", "the first words"),
            ("s00000000000000ee", "~", "the first words"),
            ("s00000000000000ff", "~", "the first words"),
        ],
        "the order is kept: the search there gave the newest first"
    );
    assert!(items.iter().all(|it| it.provider == "local" && it.ssh_host.as_deref() == Some("far") && it.open_session.is_none() && it.updated_at == 1_700_000_000));
}

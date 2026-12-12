//! The Native entries (class L0, a private state folder): only homes that are off are listed here, so that no test counts the chats of the real machine's own homes; the
//! count of a home that is on is pinned on a private home by the Python tests of the Native account.

use super::*;
use crate::handoff::Scratch;
use crate::host_settings::{update_settings, Patch};

#[test]
fn a_native_home_that_is_off_is_listed_with_its_fixed_id_its_label_and_no_count_of_chats() {
    let scratch = Scratch::new("native_entries_off");
    let shared = crate::test_shared::shared(&scratch.0);
    std::fs::create_dir_all(&shared.cfg.handoff_dir).unwrap();
    update_settings(&shared.cfg.handoff_dir, Patch { native_claude: Some("off"), native_codex: Some("off"), ..Default::default() }).unwrap();
    let listed = entries(&shared);
    assert_eq!(listed.len(), 2);
    for (entry, (id, provider)) in listed.iter().zip([("native-claude", "claude"), ("native-codex", "codex")]) {
        assert_eq!((entry["account"].as_str(), entry["provider"].as_str()), (Some(id), Some(provider)));
        assert_eq!((entry["state"].as_str(), entry["chosen"].as_str()), (Some("off"), Some("off")), "{provider}");
        assert_eq!(entry["chats"], Value::Null, "a home that is off is not counted: {provider}");
        let label = entry["label"].as_str().unwrap();
        assert!(label.starts_with("Native (") && label.ends_with(')'), "{label}");
        assert_eq!(entry.as_object().unwrap().len(), 6, "account, provider, label, state, chosen, chats and nothing else");
    }
}

use super::*;
use std::fs;

struct Place(PathBuf);

impl Place {
    fn new(tag: &str) -> Place {
        let dir = std::env::temp_dir().join(format!("lico-rules-{tag}-{}-{}", std::process::id(), lico_util::random::random_hex(6)));
        fs::create_dir_all(dir.join("me/.claude")).unwrap();
        fs::create_dir_all(dir.join("account/claude")).unwrap();
        fs::write(dir.join("me/.claude/CLAUDE.md"), "Write it in Rust.\n").unwrap();
        Place(dir)
    }

    fn rules(&self, provider: &str) -> Rules {
        rules_of(provider, &self.0.join("me"), None, &self.0.join("account/own"), &self.0.join("account").join(provider)).unwrap()
    }

    fn copy(&self) -> PathBuf {
        self.0.join("account/claude/CLAUDE.md")
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        crate::account_skills::make_removable(&self.0);
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn an_account_reads_the_rules_of_the_person_as_they_are_now_and_none_when_that_is_turned_off() {
    let place = Place::new("follows");
    let rules = place.rules("claude");
    put(true, &rules).unwrap();
    let text = fs::read_to_string(place.copy()).unwrap();
    assert!(text.ends_with("\nWrite it in Rust.\n") && text.lines().next().unwrap().contains(&rules.from.display().to_string()), "{text}");
    assert!(fs::metadata(place.copy()).unwrap().permissions().readonly());
    fs::write(&rules.from, "Write it in Rust, the tests too.\n").unwrap();
    put(true, &rules).unwrap();
    assert!(fs::read_to_string(place.copy()).unwrap().ends_with("the tests too.\n"));
    let written = fs::metadata(place.copy()).unwrap().modified().unwrap();
    put(true, &rules).unwrap();
    assert_eq!(fs::metadata(place.copy()).unwrap().modified().unwrap(), written, "nothing changed: nothing is written");
    put(false, &rules).unwrap();
    assert_eq!(fs::read_dir(&rules.folder).unwrap().count(), 0, "turned off: the copy goes, and nothing of it stays");
    put(true, &rules).unwrap();
    fs::remove_file(&rules.from).unwrap();
    put(true, &rules).unwrap();
    assert!(!place.copy().exists(), "no rules any more: no copy of old ones");
}

#[test]
fn rules_the_account_has_of_its_own_are_never_touched() {
    let place = Place::new("own");
    let rules = place.rules("claude");
    fs::write(place.copy(), "mine\n").unwrap();
    for on in [true, false] {
        put(on, &rules).unwrap();
        assert_eq!(fs::read_to_string(place.copy()).unwrap(), "mine\n");
    }
    fs::remove_file(place.copy()).unwrap();
    put(true, &rules).unwrap();
    crate::account_skills::make_removable(&place.copy());
    let changed = format!("{}and mine\n", fs::read_to_string(place.copy()).unwrap());
    fs::write(place.copy(), &changed).unwrap();
    fs::write(&rules.from, "new\n").unwrap();
    for on in [true, false] {
        put(on, &rules).unwrap();
        assert_eq!(fs::read_to_string(place.copy()).unwrap(), changed, "a copy somebody wrote into is the account's own from then on");
    }
}

#[test]
fn each_program_finds_them_where_it_looks_and_no_rules_make_no_file() {
    let place = Place::new("places");
    let there = |provider: &str| place.rules(provider).folder.join(place.rules(provider).name).strip_prefix(&place.0).unwrap().to_path_buf();
    assert_eq!([there("claude"), there("codex"), there("agy")], ["account/claude/CLAUDE.md", "account/codex/AGENTS.md", "account/own/.gemini/GEMINI.md"].map(PathBuf::from));
    assert!(rules_of("local", &place.0, None, &place.0, &place.0).is_none());
    put(true, &place.rules("codex")).unwrap();
    assert!(!place.0.join("account/codex").exists());
    let long = place.rules("claude");
    fs::write(&long.from, "x".repeat(MAX_BYTES as usize + 1)).unwrap();
    put(true, &long).unwrap();
    assert!(!place.copy().exists());
}

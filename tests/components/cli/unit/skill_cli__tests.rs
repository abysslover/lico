use super::*;

/// A private folder under the system's temporary one that is removed when it goes out of scope.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Scratch {
        let dir = std::env::temp_dir().join(format!("lico_skill_{}_{}", std::process::id(), lico_util::random::random_hex(8)));
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn skill(place: &Path, name: &str, text: &str) {
    std::fs::create_dir_all(place.join(name)).unwrap();
    std::fs::write(place.join(name).join("SKILL.md"), text).unwrap();
}

#[test]
fn the_programs_own_skill_is_kept_in_the_persons_place_and_a_skill_of_the_project_is_found_from_a_folder_below_and_hides_the_persons() {
    let scratch = Scratch::new();
    let (home, project) = (scratch.0.join("config").join("lico").join("skills"), scratch.0.join("project"));
    let deep = project.join("src").join("inner");
    std::fs::create_dir_all(&deep).unwrap();
    assert_eq!(answer(&["list"], Some(&home), &deep, &[]).unwrap(), "no skill\n", "neither place exists yet");

    keep_basic(&home).unwrap();
    skill(&home, BASIC_NAME, "edited by hand");
    skill(&home, REPO_LAYOUT_NAME, "edited by hand");
    keep_basic(&home).unwrap();
    assert_eq!(std::fs::read_to_string(home.join(BASIC_NAME).join("SKILL.md")).unwrap(), BASIC, "the program's own text comes back");
    assert_eq!(std::fs::read_to_string(home.join(REPO_LAYOUT_NAME).join("SKILL.md")).unwrap(), REPO_LAYOUT, "the built-in repo-layout skill comes back");
    assert!(BASIC.contains("change the name of this conversation") && BASIC.contains("`lico session rename \"$LICO_SESSION\" \"NEW NAME\"`"), "it says how a session is renamed (M31-P07t)");
    assert!(BASIC.contains("lico skill show repo-layout"), "the lico skill points to the repo-layout standard");
    assert!(description_of(BASIC).starts_with("Use when the name LICO_SESSION is set"), "the text of the program has a head that says what it is for");
    assert!(description_of(REPO_LAYOUT).contains("Standard public repository layout"), "the repo-layout skill has a head description");
    assert!(REPO_LAYOUT.contains("tests/components/<name>/") && REPO_LAYOUT.contains("private/"), "the repo-layout skill specifies the canonical tree");
    assert_eq!(answer(&["show", "lico"], Some(&home), &deep, &[]).unwrap(), BASIC);
    assert_eq!(answer(&["show", "repo-layout"], Some(&home), &deep, &[]).unwrap(), REPO_LAYOUT);

    let theirs = project.join(".lico").join("skills");
    skill(&theirs, "release", "---\nname: release\ndescription: \"How this project is released.\"\n---\nsteps\n");
    skill(&theirs, "lico", "---\ndescription: the project's own words\n---\n");
    skill(&theirs, "Not A Name", "---\ndescription: x\n---\n");
    skill(&home, "notes", "no head");
    assert_eq!(project_skills(&deep), Some(theirs.clone()), "found from a folder below the project's");
    let all = list(Some(&home), project_skills(&deep).as_deref());
    let seen: Vec<(&str, &str, &str)> = all.iter().map(|s| (s.name.as_str(), s.place, s.description.as_str())).collect();
    assert_eq!(seen, [("lico", "project", "the project's own words"), ("release", "project", "How this project is released."), ("notes", "home", ""), ("repo-layout", "home", description_of(REPO_LAYOUT).as_str())]);
    let listed = answer(&["list", "--cwd", deep.to_str().unwrap()], Some(&home), &scratch.0, &[]).unwrap();
    assert!(listed.starts_with("lico  [project]  the project's own words\n") && listed.ends_with("read one with: lico skill show NAME\n"), "{listed}");
    assert_eq!(answer(&["show", "release"], Some(&home), &deep, &[]).unwrap(), "---\nname: release\ndescription: \"How this project is released.\"\n---\nsteps\n");
    assert_eq!(answer(&["show", "release"], Some(&home), &scratch.0, &[]), Err("no_such_skill"), "outside the project its skills are not seen");
    for bad in [&[][..], &["list", "x"], &["show"], &["show", "a", "b"], &["list", "--cwd"], &["list", "--all"], &["read", "lico"]] {
        assert_eq!(answer(bad, Some(&home), &deep, &[]), Err("usage"), "{bad:?}");
    }
}
#[test]
fn the_skills_that_lie_elsewhere_are_named_with_their_place_unless_the_asking_program_loads_them() {
    let scratch = Scratch::new();
    let (person, work) = (scratch.0.join("person"), scratch.0.join("work"));
    std::fs::create_dir_all(&work).unwrap();
    for (place, name) in [(".agents/skills", "shared"), (".agents/skills", "left-over"), (".claude/skills", "shared"), (".claude/skills", "claude-only"), (".codex/skills", "codex_only"), (".codex/skills", ".system")] {
        skill(&person.join(place), name, "---\ndescription: d\n---\nwords\n");
    }
    std::fs::create_dir_all(person.join(".agents/skills/no-text")).unwrap();
    let names = |loaded: &[PathBuf]| elsewhere(&person, loaded).into_iter().flat_map(|(_, names)| names).collect::<Vec<_>>();
    let set = |given: Vec<(&'static str, PathBuf)>| move |name: &str| given.iter().find(|(n, _)| *n == name).map(|(_, v)| v.clone());
    let claude = loaded_places(set(vec![("HOME", person.clone()), ("CLAUDECODE", "1".into())]), &work);
    assert_eq!(names(&claude), ["left-over", "codex_only"], "a session of Claude Code");
    let codex = loaded_places(set(vec![("HOME", person.clone()), ("CODEX_THREAD_ID", "t".into())]), &work);
    assert_eq!(names(&codex), ["claude-only"], "a session of Codex");
    assert_eq!(names(&loaded_places(set(vec![("HOME", person.clone())]), &work)), ["left-over", "shared", "claude-only", "codex_only"], "a program that is not known");

    // a session bound to an account has a home of its own inside the person's
    let own = person.join(".local/state/lico/accounts/ab12/home");
    assert_eq!((person_home(&own), person_home(&person)), (person.clone(), person.clone()));
    let bound = loaded_places(set(vec![("HOME", own.clone()), ("CLAUDECODE", "1".into()), ("CLAUDE_CONFIG_DIR", own.with_file_name("claude"))]), &work);
    let others = elsewhere(&person_home(&own), &bound);
    let listed = answer(&["list"], None, &work, &others).unwrap();
    let agents = person.join(".agents/skills");
    assert!(listed.starts_with("on this computer too, but not loaded by this session (4):\n") && listed.contains(&format!("    {}: left-over, shared\n", agents.display())), "{listed}");
    assert_eq!(answer(&["show", "left-over"], None, &work, &others).unwrap(), "---\ndescription: d\n---\nwords\n");
    assert_eq!(answer(&["show", "no-text"], None, &work, &others), Err("no_such_skill"));
}

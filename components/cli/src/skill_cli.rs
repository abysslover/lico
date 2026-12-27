//! `lico skill list|show NAME [--cwd DIR]` (`M31-P06a`, the owner's answer to OD-248): the skills an agent in Lico reads. A skill is a folder with a `SKILL.md`: a head between
//! two `---` lines that holds `description: ...`, then the text. Two places hold them: the person's, `CONFIG/lico/skills/NAME/` (CONFIG is `XDG_CONFIG_HOME` or `HOME/.config`),
//! and the project's, `.lico/skills/NAME/` in the folder asked for or in the nearest folder above it that has one. A skill of the project hides the person's of the same name.
//! The skill `lico` is the program's own: its text is a part of the program and is written to the person's place whenever this command runs and the file is not that text, so it
//! changes with the program. Nothing here asks the host: the files are read by this process.
//! Since `M33-P27` the list ends with the skills that lie on this computer for the other programs and that the asking program does not load by itself, with their place.

use std::path::{Path, PathBuf};

/// The name of the program's own skill and its text.
pub const BASIC_NAME: &str = "lico";
pub const BASIC: &str = include_str!("../skill/lico/SKILL.md");

/// The largest `SKILL.md` that is read, how many folders of one place are looked at, and how many folders above the one asked for.
const MAX_FILE: u64 = 256 * 1024;
const MOST: usize = 200;
const ABOVE: usize = 32;

/// One skill: its name (the name of its folder), what its head says it is for, the place that holds it (`project` or `home`) and its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub place: &'static str,
    pub file: PathBuf,
}

/// Where the person's skills lie, when the surroundings name an absolute place for the settings.
pub fn home_skills() -> Option<PathBuf> {
    let absolute = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    Some(absolute("XDG_CONFIG_HOME").or_else(|| absolute("HOME").map(|home| home.join(".config")))?.join("lico").join("skills"))
}

/// Where the skills of the project of `cwd` lie: `.lico/skills` in it, or in the nearest folder above it that has one.
pub fn project_skills(cwd: &Path) -> Option<PathBuf> {
    cwd.ancestors().take(ABOVE).map(|dir| dir.join(".lico").join("skills")).find(|dir| dir.is_dir())
}

/// The person's home: `HOME`, or for a session bound to an account, whose `HOME` is a folder of Lico's own, the home that folder lies in.
fn person_home(home: &Path) -> PathBuf {
    let bound = home.ancestors().nth(6).filter(|top| {
        home.strip_prefix(top).is_ok_and(|rest| rest.starts_with(".local/state/lico/accounts") && rest.file_name() == Some("home".as_ref()))
    });
    bound.unwrap_or(home).to_path_buf()
}

/// The places the asking program loads its skills from by itself, known by the names it sets for what it starts; none for a program that sets no such name.
fn loaded_places(of: impl Fn(&str) -> Option<PathBuf>, cwd: &Path) -> Vec<PathBuf> {
    let (home, set) = (of("HOME").unwrap_or_default(), |name: &str| of(name).is_some());
    let up = |inner: &str| cwd.ancestors().take(ABOVE).map(|dir| dir.join(inner)).collect::<Vec<_>>();
    if set("CLAUDECODE") {
        let own = of("CLAUDE_CONFIG_DIR").unwrap_or_else(|| home.join(".claude")).join("skills");
        return [vec![own], up(".claude/skills")].concat();
    }
    if set("CODEX_THREAD_ID") || set("CODEX_CI") {
        let own = of("CODEX_HOME").unwrap_or_else(|| home.join(".codex")).join("skills");
        return [vec![own, home.join(".agents/skills")], up(".agents/skills")].concat();
    }
    Vec::new()
}

/// The names of the skills in `dir`: folders with a `SKILL.md` that is a file.
fn names_in(dir: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten().take(MOST);
    let plain = |name: &String| !name.starts_with('.') && name.len() <= 64 && name.chars().all(|c| c.is_alphanumeric() || " -_.".contains(c));
    let mut names: Vec<String> = entries.filter(|entry| entry.path().join("SKILL.md").is_file()).filter_map(|entry| entry.file_name().into_string().ok().filter(plain)).collect();
    names.sort();
    names
}

/// The skills of the other programs in the person's home that no place of `loaded` holds, by place; a name is told once, at the first place that has it.
pub fn elsewhere(person: &Path, loaded: &[PathBuf]) -> Vec<(PathBuf, Vec<String>)> {
    let mut told: std::collections::BTreeSet<String> = loaded.iter().flat_map(|dir| names_in(dir)).collect();
    let mut places = Vec::new();
    for dir in [".agents/skills", ".claude/skills", ".codex/skills"].map(|inner| person.join(inner)) {
        let names: Vec<String> = names_in(&dir).into_iter().filter(|name| told.insert(name.clone())).collect();
        if !names.is_empty() {
            places.push((dir, names));
        }
    }
    places
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

fn text_of(file: &Path) -> Option<String> {
    std::fs::metadata(file).ok().filter(|m| m.is_file() && m.len() <= MAX_FILE)?;
    std::fs::read_to_string(file).ok()
}

/// What the head of a skill's text says it is for: the `description:` line between the two `---` lines, at most 400 characters; empty when there is none.
pub fn description_of(text: &str) -> String {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return String::new();
    }
    let said = lines.take_while(|line| line.trim() != "---").find_map(|line| line.strip_prefix("description:"));
    said.map(|d| d.trim().trim_matches('"').chars().take(400).collect()).unwrap_or_default()
}

fn of_place(dir: &Path, place: &'static str) -> Vec<Skill> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten().take(MOST);
    let mut found: Vec<Skill> = entries
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok().filter(|name| valid_name(name))?;
            let file = entry.path().join("SKILL.md");
            let description = description_of(&text_of(&file)?);
            Some(Skill { name, description, place, file })
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

/// The skills of the two places, the project's first; one of the project hides the person's of the same name.
pub fn list(home: Option<&Path>, project: Option<&Path>) -> Vec<Skill> {
    let mut all = project.map(|dir| of_place(dir, "project")).unwrap_or_default();
    for skill in home.map(|dir| of_place(dir, "home")).unwrap_or_default() {
        if !all.iter().any(|known| known.name == skill.name) {
            all.push(skill);
        }
    }
    all
}

/// Keep the program's own skill in the person's place `home`: written when the file is not there or is not the text of this program.
pub fn keep_basic(home: &Path) -> std::io::Result<()> {
    let dir = home.join(BASIC_NAME);
    let file = dir.join("SKILL.md");
    if text_of(&file).as_deref() == Some(BASIC) {
        return Ok(());
    }
    std::fs::create_dir_all(&dir)?;
    let fresh = dir.join(format!(".SKILL.md.{}", std::process::id()));
    std::fs::write(&fresh, BASIC)?;
    std::fs::rename(&fresh, &file)
}

/// What the command prints for `args` (`list` or `show NAME`, each with an optional `--cwd DIR`), with the person's place `home` and the folder `cwd`; `others` are the skills of
/// the other programs (`elsewhere`). `Err("usage")` is a wrong command line, `Err("no_such_skill")` a name no place holds.
pub fn answer(args: &[&str], home: Option<&Path>, cwd: &Path, others: &[(PathBuf, Vec<String>)]) -> Result<String, &'static str> {
    let (verb, rest) = args.split_first().ok_or("usage")?;
    let (mut name, mut folder, mut rest) = (None, cwd.to_path_buf(), rest.iter());
    while let Some(arg) = rest.next() {
        match *arg {
            "--cwd" => folder = PathBuf::from(rest.next().ok_or("usage")?),
            word if word.starts_with("--") || name.is_some() => return Err("usage"),
            word => name = Some(word),
        }
    }
    let all = list(home, project_skills(&folder).as_deref());
    match (*verb, name) {
        ("list", None) if all.is_empty() && others.is_empty() => Ok("no skill\n".to_string()),
        ("list", None) => {
            let lines: String = all.iter().map(|s| format!("{}  [{}]  {}\n    {}\n", s.name, s.place, s.description, s.file.display())).collect();
            let count: usize = others.iter().map(|(_, names)| names.len()).sum();
            let more: String = others.iter().map(|(dir, names)| format!("    {}: {}\n", dir.display(), names.join(", "))).collect();
            let more = if count == 0 { more } else { format!("on this computer too, but not loaded by this session ({count}):\n{more}") };
            Ok(format!("{lines}{more}read one with: lico skill show NAME\n"))
        }
        ("show", Some(name)) => {
            let there = others.iter().find(|(_, names)| names.iter().any(|n| n == name)).map(|(dir, _)| dir.join(name).join("SKILL.md"));
            all.iter().find(|s| s.name == name).map(|s| s.file.clone()).or(there).and_then(|file| text_of(&file)).ok_or("no_such_skill")
        }
        _ => Err("usage"),
    }
}

/// The command: the program's own skill is kept in the person's place first, then the answer is printed. The exit code: 0, 1 for a wrong command line, 2 for an unknown name.
pub fn run(args: &[&str], cwd: &Path, usage: &str) -> i32 {
    let home = home_skills();
    if let Some(Err(error)) = home.as_deref().map(keep_basic) {
        eprintln!("lico: the skill `{BASIC_NAME}` could not be written to the settings folder: {error}");
    }
    let of = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let others = of("HOME").map(|own| elsewhere(&person_home(&own), &loaded_places(of, cwd))).unwrap_or_default();
    match answer(args, home.as_deref(), cwd, &others) {
        Ok(text) => {
            print!("{text}");
            0
        }
        Err("no_such_skill") => {
            eprintln!("lico: no such skill; `lico skill list` names them");
            2
        }
        Err(_) => {
            eprintln!("{usage}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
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
        keep_basic(&home).unwrap();
        assert_eq!(std::fs::read_to_string(home.join(BASIC_NAME).join("SKILL.md")).unwrap(), BASIC, "the program's own text comes back");
        assert!(BASIC.contains("change the name of this conversation") && BASIC.contains("`lico session rename \"$LICO_SESSION\" \"NEW NAME\"`"), "it says how a session is renamed (M31-P07t)");
        assert!(description_of(BASIC).starts_with("Use when the name LICO_SESSION is set"), "the text of the program has a head that says what it is for");
        assert_eq!(answer(&["show", "lico"], Some(&home), &deep, &[]).unwrap(), BASIC);

        let theirs = project.join(".lico").join("skills");
        skill(&theirs, "release", "---\nname: release\ndescription: \"How this project is released.\"\n---\nsteps\n");
        skill(&theirs, "lico", "---\ndescription: the project's own words\n---\n");
        skill(&theirs, "Not A Name", "---\ndescription: x\n---\n");
        skill(&home, "notes", "no head");
        assert_eq!(project_skills(&deep), Some(theirs.clone()), "found from a folder below the project's");
        let all = list(Some(&home), project_skills(&deep).as_deref());
        let seen: Vec<(&str, &str, &str)> = all.iter().map(|s| (s.name.as_str(), s.place, s.description.as_str())).collect();
        assert_eq!(seen, [("lico", "project", "the project's own words"), ("release", "project", "How this project is released."), ("notes", "home", "")]);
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
}

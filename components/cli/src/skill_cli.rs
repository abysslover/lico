//! `lico skill list|show NAME [--cwd DIR]` (`M31-P06a`, the owner's answer to OD-248): the skills an agent in Lico reads. A skill is a folder with a `SKILL.md`: a head between
//! two `---` lines that holds `description: ...`, then the text. Two places hold them: the person's, `CONFIG/lico/skills/NAME/` (CONFIG is `XDG_CONFIG_HOME` or `HOME/.config`),
//! and the project's, `.lico/skills/NAME/` in the folder asked for or in the nearest folder above it that has one. A skill of the project hides the person's of the same name.
//! The skill `lico` is the program's own: its text is a part of the program and is written to the person's place whenever this command runs and the file is not that text, so it
//! changes with the program. Nothing here asks the host: the files are read by this process.
//! Since `M33-P27` the list ends with the skills that lie on this computer for the other programs and that the asking program does not load by itself, with their place.

use std::path::{Path, PathBuf};

/// The names and texts of the program's own built-in skills (`lico` and `repo-layout`).
pub const BASIC_NAME: &str = "lico";
pub const BASIC: &str = include_str!("../skill/lico/SKILL.md");
pub const REPO_LAYOUT_NAME: &str = "repo-layout";
pub const REPO_LAYOUT: &str = include_str!("../skill/repo-layout/SKILL.md");
pub const BUILTIN_SKILLS: &[(&str, &str)] = &[(BASIC_NAME, BASIC), (REPO_LAYOUT_NAME, REPO_LAYOUT)];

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
pub(crate) fn person_home(home: &Path) -> PathBuf {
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

/// Keep the program's own built-in skills in the person's place `home`: written when a file is not there or is not the text of this program.
pub fn keep_basic(home: &Path) -> std::io::Result<()> {
    for &(name, text) in BUILTIN_SKILLS {
        let dir = home.join(name);
        let file = dir.join("SKILL.md");
        if text_of(&file).as_deref() == Some(text) {
            continue;
        }
        std::fs::create_dir_all(&dir)?;
        let fresh = dir.join(format!(".SKILL.md.{}", std::process::id()));
        std::fs::write(&fresh, text)?;
        std::fs::rename(&fresh, &file)?;
    }
    Ok(())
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
#[path = "../../../tests/components/cli/unit/skill_cli__tests.rs"]
mod tests;

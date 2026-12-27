//! Which command only reads the folder of the conversation (M33-P22). agy 1.6.4 asks for every command, `ls` too, and a person who asked a Bot one question had to press Allow ten times.
//! What stands here is a list of what is known to read, not of what is known to write: a program, an option, a sign of the shell or a path that is not on it is asked as before.

use std::path::Path;

/// A longer line is asked: nobody writes one only to look.
const MAX_LINE: usize = 2000;

/// Whether every program of this shell line only reads, and only in `folder`.
pub fn only_reads(line: &str, folder: &Path) -> bool {
    let Some(commands) = commands(line) else { return false };
    !commands.is_empty() && commands.iter().all(|words| words.iter().skip(1).all(|word| stays(word, folder)) && reads(words))
}

/// The commands of a line, each as its words; nothing when the line holds anything but words, quotes, `&&`, `||`, `;`, `|` and an error output that is thrown away.
fn commands(line: &str) -> Option<Vec<Vec<String>>> {
    if line.len() > MAX_LINE || line.chars().any(|c| c.is_control() && c != '\t') {
        return None;
    }
    let (mut all, mut words, mut word) = (Vec::new(), Vec::new(), None::<String>);
    let mut signs = line.trim().trim_end_matches(';').chars().peekable();
    while let Some(sign) = signs.next() {
        match sign {
            '\'' | '"' => {
                let text = word.get_or_insert_with(String::new);
                loop {
                    match signs.next()? {
                        end if end == sign => break,
                        '$' | '`' | '\\' if sign == '"' => return None,
                        inner => text.push(inner),
                    }
                }
            }
            ' ' | '\t' => words.extend(word.take()),
            '&' | '|' | ';' => {
                let twice = signs.peek() == Some(&sign);
                if (sign == '&' && !twice) || (sign == ';' && twice) {
                    return None;
                }
                if twice {
                    signs.next();
                }
                words.extend(word.take());
                if words.is_empty() {
                    return None;
                }
                all.push(std::mem::take(&mut words));
            }
            '2' if word.is_none() && signs.peek() == Some(&'>') => {
                let rest: String = signs.clone().take_while(|c| !matches!(c, ' ' | '\t' | ';' | '|')).collect();
                if rest != ">/dev/null" && rest != ">&1" {
                    return None;
                }
                signs.by_ref().take(rest.len()).for_each(drop);
            }
            '$' | '`' | '\\' | '<' | '>' | '(' | ')' | '{' | '}' | '*' | '?' | '[' | ']' | '!' | '#' => return None,
            '~' if word.is_none() => return None,
            other => word.get_or_insert_with(String::new).push(other),
        }
    }
    words.extend(word.take());
    if words.is_empty() {
        return None;
    }
    all.push(words);
    Some(all)
}

/// A word that names nothing outside the folder: no `..` as a part of a path, no path from the root but one of the folder, and no path glued to an option.
fn stays(word: &str, folder: &Path) -> bool {
    if word.split(['/', ':', '=']).any(|part| part == "..") || word.contains(":/") || word.contains("=/") || word.contains("=~") || word.starts_with('~') {
        return false;
    }
    if word.starts_with('-') {
        return !word.contains('/');
    }
    !word.starts_with('/') || Path::new(word).starts_with(folder)
}

/// Whether this program, with these options, only reads.
fn reads(words: &[String]) -> bool {
    let (program, rest) = (words[0].as_str(), &words[1..]);
    let options = || rest.iter().map(String::as_str).filter(|word| word.starts_with('-'));
    let short = |signs: &str| options().all(|o| o.starts_with("--") || !o.contains(|c| signs.contains(c)));
    match program {
        "pwd" | "ls" | "cat" | "head" | "wc" | "echo" | "true" | "stat" | "du" | "cut" | "tr" | "grep" | "nl" | "basename" | "dirname" | "diff" => true,
        "cd" => rest.len() == 1 && !rest[0].starts_with('-'),
        "tail" => short("fF") && !options().any(|o| o.starts_with("--")), // one that follows a file never ends
        "sort" => short("oT") && !options().any(|o| o.starts_with("--")), // `-o FILE` writes, `--compress-program` runs
        "uniq" => rest.iter().all(|word| word.starts_with('-')),          // its second name is a file it writes
        "date" => rest.iter().all(|word| word.starts_with('+')),
        "rg" => !options().any(|o| o.starts_with("--pre") || o.starts_with("--hostname")), // these run a program
        "sed" => matches!(rest, [quiet, script, ..] if quiet == "-n" && prints(script)) && !rest[2..].iter().any(|word| word.starts_with('-')),
        "find" => options().all(|o| FIND.contains(&o)),
        "git" => git(rest),
        "lico" => matches!(rest, [skill, what, ..] if skill == "skill" && (what == "list" || what == "show")),
        _ => false,
    }
}

/// The tests of `find` that look; `-exec`, `-delete`, `-fprint` and the like are not among them.
const FIND: [&str; 20] = [
    "-name", "-iname", "-path", "-ipath", "-type", "-maxdepth", "-mindepth", "-size", "-empty", "-newer", "-mtime", "-mmin", "-not", "-o", "-a", "-or", "-and", "-prune", "-print", "-ls",
];

/// `10p` or `10,20p`: the one script of `sed` that is known to print.
fn prints(script: &str) -> bool {
    let number = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    script.strip_suffix('p').is_some_and(|lines| match lines.split_once(',') {
        Some((from, to)) => number(from) && (number(to) || to == "$"),
        None => number(lines),
    })
}

fn git(mut rest: &[String]) -> bool {
    loop {
        rest = match rest {
            [pager, more @ ..] if pager == "--no-pager" => more,
            [at, folder, more @ ..] if at == "-C" && !folder.starts_with('-') => more,
            _ => break,
        };
    }
    let [what, rest @ ..] = rest else { return false };
    if rest.iter().any(|word| word.starts_with("--ou") || word.starts_with("--ext")) {
        return false; // `--output=FILE` writes, `--ext-diff` runs a program
    }
    match what.as_str() {
        "status" | "log" | "diff" | "show" | "rev-parse" | "rev-list" | "ls-files" | "ls-tree" | "blame" | "shortlog" | "describe" => true,
        "branch" => rest.iter().all(|word| matches!(word.as_str(), "-a" | "-r" | "-v" | "-vv" | "--all" | "--list" | "--show-current")),
        "tag" => rest.is_empty() || (rest.len() == 1 && (rest[0] == "-l" || rest[0] == "--list")),
        "stash" | "worktree" => rest.len() == 1 && rest[0] == "list",
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(lines: &[&str], want: bool) {
        for line in lines {
            assert_eq!(only_reads(line, Path::new("/work/one")), want, "{line}");
        }
    }

    #[test]
    fn a_look_at_the_folder_is_known_as_one() {
        all(
            &[
                "ls",
                "ls -la src | head -20",
                "git status -sb && git log --oneline -n 5",
                "git log origin/main..HEAD --stat --format='%h %s (%an)'",
                "cd /work/one && git --no-pager diff HEAD~3 -- src/a.rs",
                "git -C /work/one/sub show HEAD:doc/PLAN.md",
                "cat /work/one/PLAN.md; wc -l README.md",
                "rg -n 'fn (a|b)\\s*$' src 2>/dev/null | sort -u | uniq -c",
                "grep -rn \"a; rm b\" doc || echo none",
                "find . -maxdepth 2 -name '*.md' -not -path './private/*' 2>&1 | tail -n 5",
                "sed -n '10,40p' src/a.rs",
                "git branch -vv; git worktree list;",
                "date '+%F %T'",
                "lico skill show lico",
            ],
            true,
        );
    }

    #[test]
    fn what_may_write_or_run_something_is_asked() {
        all(
            &[
                "",
                ";",
                "ls &&",
                "rm -rf a",
                "ls && rm a",
                "ls | xargs rm",
                "ls & rm a",
                "echo a > b",
                "echo a >> b",
                "ls 2>errors",
                "ls 2>/dev/null>b",
                "ls 2>&1>b",
                "echo $(rm a)",
                "echo \"$(rm a)\"",
                "echo `rm a`",
                "echo \"`rm a`\"",
                "ls\nrm a",
                "echo 'a",
                "A=b ls",
                "./ls",
                "/bin/ls",
                "sudo ls",
                "ls *",
                "sort -o b a",
                "sort -uo b a",
                "sort --output=b a",
                "sort --compress-program=x a",
                "uniq a b",
                "rg --pre=x a",
                "rg --pre x a",
                "find . -delete",
                "find . -exec rm a ;",
                "find . -fprint b",
                "sed -i 1p a",
                "sed -n 'w b' a",
                "sed -n 1p -i a",
                "tail -f a",
                "tail --follow a",
                "date -s 1",
                "git",
                "git push",
                "git branch new",
                "git branch -D old",
                "git tag v1",
                "git stash",
                "git stash drop",
                "git -c core.pager=x log",
                "git diff --output=b",
                "git log --ext-diff",
                "git remote -v",
                "lico kill s1",
                "python3 a.py",
            ],
            false,
        );
    }

    #[test]
    fn a_look_outside_the_folder_is_asked() {
        all(
            &[
                "cat /etc/passwd",
                "cat /work/one/../two/a",
                "cat ../two/a",
                "cat /work/onetwo/a",
                "cat ~/.ssh/id",
                "cat '~/a'",
                "cd",
                "cd .. && ls",
                "cd - && ls",
                "cd / && ls",
                "grep -f/etc/passwd a",
                "grep --file=/etc/passwd a",
                "git -C /work/two log",
                "git --git-dir=/work/two/.git log",
                "find / -name a",
                "git show HEAD:../a",
            ],
            false,
        );
    }

    #[test]
    fn a_line_that_is_too_long_is_asked() {
        assert!(only_reads(&format!("echo {}", "a".repeat(1000)), Path::new("/w")));
        assert!(!only_reads(&format!("echo {}", "a".repeat(2000)), Path::new("/w")));
    }
}

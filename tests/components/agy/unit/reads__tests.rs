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

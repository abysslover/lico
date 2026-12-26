"""A source file of a component that its own tests hold keeps the tests of those that use the component out of a change inside it
(src/lico_measure/solid.py, asked by src/lico_measure/testmap.py) - on small git trees written for the purpose, and once with a real, tiny crate that
cargo builds. Of the real tree only the records are read (tests/solid.toml)."""
import subprocess
import sys

import pytest

from lico_measure import solid, solid_kept, testmap

HOSTD = "src/host/hostd/src/"
GUARD, HOST = "tests/test_guard.py", "tests/test_host.py"
TMAP = {"areas": {GUARD: [], HOST: ["host"]}, "rust": {"modules": {"x": ["host"]}}, "always": {"tests": [GUARD]}, "inert": [{"glob": "**/*.md", "reason": "documents"}]}
KEEP, KEEP_TESTS, CONTRACT = "components/a/src/keep.rs", "components/a/src/keep_tests.rs", "components/a/tests/contract.rs"
KEEP_TEXT = """//! Keeps a count.
pub const CAP: usize = 4;

pub struct Keep { solid: usize }

impl Keep {
    pub fn add(&mut self, more: usize) -> bool {
        if self.solid + more > CAP {
            return false;
        }
        self.solid += more;
        true
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_count_over_the_cap_is_refused() { assert!(!super::Keep { solid: 4 }.add(1)); }
}
"""
TREE = {
    "components/a/Cargo.toml": '[package]\nname = "lico-a"\nversion = "0.0.1"\n',
    "components/a/src/lib.rs": "pub mod keep;\n#[cfg(test)]\nmod keep_tests;\n",
    KEEP: KEEP_TEXT,
    KEEP_TESTS: "#[test]\nfn the_cap_is_four() { assert_eq!(crate::keep::CAP, 4); }\n",
    CONTRACT: "#[test]\nfn a_count_under_the_cap_is_taken() { assert!(lico_a::keep::Keep::new().add(1)); }\n",
    "components/b/Cargo.toml": '[package]\nname = "lico-b"\nversion = "0.0.1"\n\n[dependencies]\nlico-a = { path = "../a" }\n',
    "components/b/src/lib.rs": "pub fn g() { lico_a::keep::CAP; }\n",
    HOSTD + "lib.rs": "pub mod x;\n", HOSTD + "x.rs": "use lico_a::keep::Keep;\n",
    GUARD: "def test_it(): pass\n", HOST: "def test_it(): pass\n",
}
ALL_NOTICED = {"built": 5, "noticed": 5, "no_end": 0, "no_build": 0, "missed": []}


def git(root, *args):
    done = subprocess.run(["git", "-C", str(root), "-c", "user.name=t", "-c", "user.email=t@example.invalid", *args], capture_output=True, text=True)
    assert done.returncode == 0, done.stderr
    return done.stdout


def write(root, files):
    for name, text in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)


def a_tree(tmp_path, measured=True):
    """The small tree, committed; with `measured`, the record of the kept file as a measure would have written it, committed too."""
    root = tmp_path / "tree"
    root.mkdir(parents=True)
    git(root, "init", "-q")
    write(root, TREE)
    if measured:
        assert solid.record({KEEP: ALL_NOTICED}, root=root) == [KEEP]
    git(root, "add", "-A")
    git(root, "commit", "-q", "-m", "the tree")
    return root


def asked(root, path=KEEP):
    files = git(root, "ls-files", "-co", "--exclude-standard").splitlines()
    got = testmap.select([path], TMAP, files, root)
    return got, next(why for p, why in got.reasons if p == path)


def test_what_a_source_promises_its_bodies_and_its_tests_are_told_apart():
    text = '''use std::fmt; // a comment with a brace {
pub struct S<'a> { name: &'a str, open: char, call: fn(u32) -> u32 }
/* a block { comment /* nested } */ still */
pub const OPEN: char = '{';
pub trait T {
    fn told(&self) -> String;
    fn said(&self) -> String {
        let brace = "} not the end {";
        format!(r#"raw " }} "#)
    }
}
impl S<'_> {
    pub fn one_line(&self) -> usize { self.name.len() }
    pub fn long(
        &self,
        more: usize,
    ) -> usize {
        self.name.len() + more
    }
}
impl Made for fn() -> u8 {
    const SIZE: usize = 1;
}
#[cfg(test)]
use std::collections::HashMap;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_holds() { assert_eq!(1 + 1, 2); }
}
#[test]
fn alone() {
    assert!(true);
}
'''
    got = solid.parts(text)
    assert got["bodies"] == ['let brace = "} not the end {";', 'format!(r#"raw " }} "#)', "}", "self.name.len() + more", "}"]
    assert got["tests"] == ["#[cfg(test)]", "use std::collections::HashMap;", "#[cfg(test)]", "mod tests {", "use super::*;", "#[test]", "fn it_holds() { assert_eq!(1 + 1, 2); }", "}",
                            "#[test]", "fn alone() {", "assert!(true);", "}"]
    assert got["promise"] == ["use std::fmt;", "pub struct S<'a> { name: &'a str, open: char, call: fn(u32) -> u32 }", "pub const OPEN: char = '{';", "pub trait T {",
                              "fn told(&self) -> String;", "fn said(&self) -> String {", "}", "impl S<'_> {", "pub fn one_line(&self) -> usize { self.name.len() }",
                              "pub fn long(", "&self,", "more: usize,", ") -> usize {", "}",
                              "impl Made for fn() -> u8 {", "const SIZE: usize = 1;", "}"], "the type of a function pointer opens no body: what stands in that `impl` is promised"
    assert solid.parts("#![cfg(test)]\nfn helper() -> bool { true }\n")["promise"] == []
    try:
        solid.parts("fn open() {\n")
        raise AssertionError("a source whose braces do not balance was read")
    except ValueError:
        pass


def test_the_texts_the_characters_and_the_numbers_of_the_bodies_are_counted_and_no_other():
    text = '''pub const CAP: usize = 40;
pub fn said(n: usize, pair: (u8, u8)) -> String { format!("one line {n} 7") }
pub fn long(n: usize, pair: (u8, u8)) -> String {
    // a comment with "a text", 'c' and 99
    let wide = n + 12 + 0x1F + 1_000u64 as usize + pair.0 as usize; // 13
    for _ in 0..5 {}
    let half = 1.5e3 * 2.0;
    let gap = " ";
    let raw = r#"raw "text" 3"#;
    let two = "first
        second";
    let c = ('x', '\\n', b'y');
    format!("{wide} {gap}{raw}{two} {half} {c:?} v2")
}
#[cfg(test)]
mod tests {
    #[test]
    fn it() { assert_eq!(super::long(1, (2, 3)).len(), 77, "seventy-seven"); }
}
'''
    got = solid.values(text)
    numbers = {k: v for k, v in got.items() if k[0].isdigit()}
    assert numbers == {"12": 1, "0x1F": 1, "1_000u64": 1, "0": 1, "5": 1, "1.5e3": 1, "2.0": 1}, "no number of a promise, a comment, a text, a field of a pair or a name"
    texts = sorted(k for k in got if k[0] in 'r"')
    assert texts == ['" "', '"first\n        second"', '"{wide} {gap}{raw}{two} {half} {c:?} v2"', 'r#"raw "text" 3"#']
    assert sorted(k for k in got if k[0] == "'") == ["'\\n'", "'x'", "'y'"] and sum(got.values()) == 7 + 4 + 3
    for old, new in [('" "', '"  "'), ("0..5", "0..6"), ("'x'", "'z'"), ("second", "third"), ("2.0", "2.5"), ("0x1F", "0x2F"), ("{half}", "{half:.1}")]:
        assert solid.values(text.replace(old, new)) != got, (old, new)
    for old, new in [("= 40;", "= 41;"), ("and 99", "and 98"), ("pair.0", "pair.1"), ("3)).len(), 77", "4)).len(), 78"), ("let gap", "let gaps"), ("one line {n} 7", "one line {n} 8")]:
        assert solid.values(text.replace(old, new)) == got, (old, new)


def test_the_small_changes_leave_tests_comments_strings_and_declarations_alone():
    got = [(no, kind, old, new) for no, kind, _, old, new in solid.changes(KEEP_TEXT)]
    assert got == [(8, "gt", " > ", " <= "), (8, "plus", " + ", " - "), (9, "false", "false", "true"), (11, "plus_eq", " += ", " -= "), (12, "true", "true", "false")]
    quiet = ('const A: bool = true;\nfn f() -> bool {\n    let said = "a == b && true"; // x != y\n    assert!(1 == 1);\n    said.len() == 0\n}\n'
             "#[cfg(test)]\nmod tests {\n    fn helper() -> bool { 1 == 2 }\n}\n")
    assert [(no, kind) for no, kind, *_ in solid.changes(quiet)] == [(5, "eq")]


def test_a_change_inside_a_solid_file_selects_the_tests_of_its_component_and_no_test_of_those_that_use_it(tmp_path):
    root = a_tree(tmp_path)
    write(root, {KEEP: KEEP_TEXT.replace("self.solid += more;", "self.solid = self.solid + more;")})
    got, why = asked(root)
    assert "not solid: its record is of another content of the file" in why and HOST in got.files, "a file that changed has to earn its record again"
    assert solid.stale(root) == [(KEEP, "the file changed since it was measured")]
    assert solid.record({KEEP: ALL_NOTICED}, root=root) == [KEEP] and solid.stale(root) == []
    got, why = asked(root)
    assert got.files == {GUARD} and got.components == {"lico-a", "lico-b"} and not got.cargo, why
    assert "a solid file" in why and "no test of those that use it" in why

    bare = a_tree(tmp_path / "bare", measured=False)
    write(bare, {KEEP: KEEP_TEXT.replace("self.solid += more;", "self.solid = self.solid + more;")})
    got, why = asked(bare)
    assert HOST in got.files and "solid" not in why, "a file with no record selects as it did"


def test_the_lexer_blanks_comments_and_texts_and_keeps_the_place_of_every_character():
    """What the measure reads of a source: its comments blanked, its texts and characters too unless they are asked for, every character at its place. It takes
    the plain runs of a source at once (M30-P19: a commit's look at the records took 2.8 s of this lexer, a character at a time), so each form that ends
    such a run is stated here: a comment, a text that begins with a letter or a mark, a character, and what only looks like one."""
    cases = [
        ('a // b"x" \'c\'\nd', 'a            \nd', 'a            \nd'),                                  # a comment to the end of its line, whatever stands in it
        ('a /* b /* c */ "d" */ e', 'a                     e', 'a                     e'),                  # a comment inside a comment
        ('let s = "a // b"; t', 'let s = "      "; t', 'let s = "a // b"; t'),                                # a text keeps its two ends
        ('r#"a "b" // c"# + 1', '"             " + 1', 'r#"a "b" // c"# + 1'),                                # a raw text ends at its own end only
        ("m('a', '\\n', b'x') + &'a str", "m(   ,     , b   ) + &'a str", "m('a', '\\n', b'x') + &'a str"),   # characters; a lifetime is not one
        ('bar"x"', 'bar" "', 'bar"x"'),                                                                       # the last letter of a name begins no text
        ('b"x\\"y" r"z\\" #', '"     " "   " #', 'b"x\\"y" r"z\\" #'),                                      # an escaped end; a raw text has no escape
    ]
    for text, bare, kept in cases:
        assert solid.blanked(text) == bare and solid.blanked(text, strings=True) == kept and len(bare) == len(text), text


def test_a_solid_file_asks_those_that_use_it_when_its_promise_or_the_tests_of_its_component_changed(tmp_path):
    body = KEEP_TEXT.replace("self.solid += more;", "self.solid = self.solid + more;")
    cases = [
        ("what it promises changed", {KEEP: body.replace("pub const CAP: usize = 4;", "pub const CAP: usize = 5;")}),
        ("what it promises changed", {KEEP: body.replace("more: usize) -> bool", "more: usize, _why: &str) -> bool")}),
        ("a text or a number in the bodies of its functions changed", {KEEP: body.replace("return false;", "return more == 0;")}),
        ("a text or a number in the bodies of its functions changed", {KEEP: body.replace("return false;", 'return "no" == "yes";')}),
        ("a text or a number in the bodies of its functions changed", {KEEP: body.replace("return false;", "return 'n' == 'y';")}),
        ("a line of the tests of its component was taken away or changed", {KEEP: body, KEEP_TESTS: TREE[KEEP_TESTS].replace("4);", "5);")}),
        ("a line of the tests of its component was taken away or changed", {KEEP: body, CONTRACT: "\n"}),
        ("a line of the tests of its component was taken away or changed", {KEEP: body.replace("solid: 4 }.add(1)", "solid: 4 }.add(2)")}),
    ]
    for n, (said, files) in enumerate(cases):
        root = a_tree(tmp_path / str(n))
        write(root, files)
        assert solid.record({KEEP: ALL_NOTICED}, root=root) == [KEEP]
        got, why = asked(root)
        assert f"not solid: {said}" in why and HOST in got.files, (said, why)

    root = a_tree(tmp_path / "later")
    write(root, {KEEP: body})
    assert solid.record({KEEP: ALL_NOTICED}, root=root) == [KEEP]
    write(root, {CONTRACT: TREE[CONTRACT] + "#[test]\nfn one_more() {}\n"})
    got, why = asked(root)
    assert "not solid: its record is of other tests of the component" in why and HOST in got.files, "tests that changed after the measure are not the tests that noticed"
    assert solid.stale(root) == [(KEEP, "the tests of its component changed since it was measured")]
    assert solid.record({KEEP: ALL_NOTICED}, root=root) == [KEEP]
    got, why = asked(root)
    assert got.files == {GUARD}, "a test that was added takes nothing away: " + why
    write(root, {KEEP: body + "// a note\n"})
    assert solid.record({KEEP: ALL_NOTICED}, root=root) == [KEEP]
    assert asked(root)[0].files == {GUARD}, "a comment is no promise"

    git(root, "add", "-A")
    git(root, "commit", "-q", "-m", "bodies and a test")
    first = git(root, "rev-list", "--max-parents=0", "HEAD").strip()
    write(root, {KEEP: body.replace("pub const CAP: usize = 4;", "pub const CAP: usize = 5;")})
    assert solid.record({KEEP: ALL_NOTICED}, root=root) == [KEEP]
    git(root, "add", "-A")
    git(root, "commit", "-q", "-m", "another cap")
    write(root, {KEEP: body.replace("pub const CAP: usize = 4;", "pub const CAP: usize = 5;").replace("return false;", "return more > CAP;")})
    assert solid.record({KEEP: ALL_NOTICED}, root=root) == [KEEP]
    files = git(root, "ls-files", "-co", "--exclude-standard").splitlines()
    assert testmap.select([KEEP], TMAP, files, root).files == {GUARD}, "against the commit before it, only a body changed"
    assert HOST in testmap.select([KEEP], TMAP, files, root, base=first).files, "against the first commit, the cap changed too"

    new = "components/a/src/fresh.rs"
    write(root, {new: "pub fn f() -> bool {\n    true\n}\n"})
    assert solid.record({new: ALL_NOTICED}, root=root) == [new]
    got, why = asked(root, new)
    assert "not solid: the file is new" in why and HOST in got.files


def test_a_file_one_change_of_which_went_unnoticed_gets_no_record_and_loses_the_one_it_had(tmp_path):
    root = a_tree(tmp_path)
    missed = {"built": 5, "noticed": 4, "no_end": 0, "no_build": 0, "missed": [(8, "gt", "if self.solid + more > CAP {")]}
    assert solid.record({KEEP: missed}, root=root) == [] and solid.records(root) == {}
    nothing = {"built": 0, "noticed": 0, "no_end": 0, "no_build": 2, "missed": []}
    assert solid.record({KEEP: nothing}, root=root) == [], "a file no change of which was built has shown nothing"
    assert not solid.holds(nothing) and not solid.holds(missed) and solid.holds(ALL_NOTICED)
    assert solid.record({KEEP: ALL_NOTICED}, root=root) == [KEEP] and solid.stale(root) == []
    (root / KEEP).unlink()
    assert solid.stale(root) == [(KEEP, "no source of a component is there")], "the record of a file that is gone is to be taken away"


def test_git_show_many_matches_git_show_and_marks_missing_blobs(tmp_path):
    root = a_tree(tmp_path)
    asked_paths = [KEEP, KEEP_TESTS, CONTRACT, "components/a/src/does_not_exist.rs"]
    batched = solid._git_show_many(root, "HEAD", asked_paths)
    expected = {p: solid.git_show(root, "HEAD", p) for p in asked_paths}
    assert batched == expected
    assert batched["components/a/src/does_not_exist.rs"] is None
    assert solid._git_show_many(root, "HEAD", []) == {}


LIB = "components/tiny/src/lib.rs"
NO_SPACE = "error: failed to write `target/x`\n\nCaused by:\n  No space left on device (os error 28)\n"


def test_only_what_cargo_says_of_a_test_is_a_change_noticed_and_an_end_it_does_not_know_is_one_that_went_unnoticed(tmp_path, monkeypatch):
    died = "error: test failed, to rerun pass `-p lico-tiny --lib`\n\nCaused by:\n  process didn't exit successfully: `tiny-0f` (signal: 6, SIGABRT: process abort signal)\n"
    for code, out, end in [
        (0, "test tests::a ... ok\n\ntest result: ok. 1 passed; 0 failed\n", ("survived", "")),
        (101, "test tests::a ... FAILED\ntest tests::b ... ok\n\ntest result: FAILED. 1 passed; 1 failed\n\nerror: test failed, to rerun pass `--lib`\n", ("noticed", "tests::a")),
        (101, "running 2 tests\n\nthread 'tests::a' has overflowed its stack\n" + died, ("noticed", "a test program died")),
        (101, "error: doctest failed, to rerun pass `-p lico-tiny --doc`\n", ("noticed", "a test program died")),
        (101, "running 2 tests\ntest tests::roomy ... memory allocation of 1073741824 bytes failed\ntest tests::strict ... " + died, ("noticed", "a test program died")),
    ]:
        assert solid._end(code, out) == end, out
    assert solid._end(101, "error[E0308]: mismatched types\nerror: could not compile `lico-tiny` (lib test) due to 1 previous error\n")[0] == "no_build"
    for out in [NO_SPACE, "error: package ID specification `lico-tiny` did not match any packages\n", ""]:
        assert solid._end(101, out)[0] == "unknown", "a run that ended for a reason that is no test is never a change noticed"
    assert solid._end(97, "cage: Landlock: Operation not permitted\n")[0] == "unknown", "a cage that could not be made says nothing of the tests"

    root, text = tmp_path / "tree", "pub fn larger(a: i32, b: i32) -> bool {\n    a > b\n}\n"
    a_crate(root, text)

    def a_run(copy, place, package, limit, root, *first):
        return ("survived", "", 0.1) if (copy / LIB).read_text() == text else ("unknown", NO_SPACE, 0.1)
    monkeypatch.setattr(solid, "_run_tests", a_run)
    got = solid.measure([LIB], root=root, work=tmp_path / "work", workers=1)[LIB]
    assert (got["built"], got["noticed"]) == (1, 0) and not solid.holds(got), got
    assert got["missed"] == [(2, "gt", "a > b   [the run ended in a way the measure does not know: No space left on device (os error 28)]")]

    for gone in ("prlimit", "setsid"):                           # without them a test program has no limit of memory and no group of its own
        monkeypatch.setattr(solid.shutil, "which", lambda name, gone=gone: None if name == gone else "/usr/bin/" + name)
        with pytest.raises(SystemExit, match="the measure needs"):
            solid._caged_env(root, tmp_path / "scratch")


def a_crate(root, text):
    root.mkdir()
    git(root, "init", "-q")
    write(root, {"Cargo.toml": '[workspace]\nmembers = ["components/tiny"]\nresolver = "2"\n',
                 "components/tiny/Cargo.toml": '[package]\nname = "lico-tiny"\nversion = "0.0.1"\nedition = "2021"\n', LIB: text,
                 "Cargo.lock": '# This file is automatically @generated by Cargo.\n# It is not intended for manual editing.\nversion = 4\n\n[[package]]\nname = "lico-tiny"\nversion = "0.0.1"\n'})


def test_a_change_that_makes_the_tests_run_without_end_is_stopped_counted_as_noticed_and_counted_apart(tmp_path, monkeypatch):
    root = tmp_path / "tree"
    a_crate(root, "pub fn halvings(from: u32) -> u32 {\n    let (mut n, mut steps) = (from, 0);\n    loop {\n        if n <= 1 {\n            break;\n        }\n"
                  "        n /= 2;\n        steps += 1;\n    }\n    steps\n}\n\n"
                  "#[cfg(test)]\nmod tests {\n    use super::*;\n    #[test]\n    fn halves() { assert!(halvings(EIGHT.trim().parse().unwrap()) == 3 && halvings(1) == 0); }\n"
                  '    const EIGHT: &str = include_str!("../../../tests/fixtures/eight.txt");\n}\n')
    write(root, {"tests/fixtures/eight.txt": "8\n"})          # a source may read a fixture of the tree: the copy holds those too
    monkeypatch.setattr(solid, "PATIENCE", (5.0, 2))
    times, said = {}, []
    results = solid.measure([LIB], root=root, work=tmp_path / "work", workers=1, times=times)
    got = results[LIB]
    assert got["built"] == 3 and got["noticed"] == 3 and got["missed"] == [], f"`<=` to `>`, `break;` to `continue;` (a loop without end), `+=` to `-=`: {got}"
    assert got["no_end"] >= 1, "the loop without end is counted among those noticed, and apart: a record earned by waiting is worth less"
    assert (5, "break", "break;   [did not end: tests::halves]") in got["waited"] and len(got["waited"]) == got["no_end"], (
        f"each change that was noticed only by waiting is named, with the tests that did not end: {got}")
    solid.report(results, said.append)
    assert "    noticed only by tests that did not end: line 5 (break): break;   [did not end: tests::halves]" in said, said
    printed = ("     Running unittests src/lib.rs (target/gate/deps/lico_tiny-0f)\n\nrunning 3 tests\ntest tests::one ... ok\ntest tests::two ... FAILED\n"
               "     Running tests/contract.rs (target/gate/deps/contract-4a)\n\nrunning 1 test\n   Doc-tests lico_tiny\ntest src/lib.rs - f (line 3) ... ok\n")
    assert solid._reported(printed) == {"unittests src/lib.rs": {"tests::one", "tests::two"}, "tests/contract.rs": set(), "lico_tiny": {"src/lib.rs - f (line 3)"}}
    waited = [seconds for seconds, path, no, kind, result in times["each"] if result == "no_end"]
    assert len(times["each"]) == 3 and waited and min(waited) >= 5.0, f"the seconds of each change are kept, and the waiting is the patience: {times}"
    assert times["changes"] >= sum(s for s, *_ in times["each"]) - 0.5 and times["unchanged"] > 0, "one worker: the changes take what each of them took"


def test_what_a_changed_source_does_stays_in_the_cage(tmp_path, monkeypatch):
    monkeypatch.setenv("LICO_NOT_FOR_THE_CAGE", "a key")
    monkeypatch.setenv("DISPLAY", ":0")
    root = tmp_path / "tree"
    a_crate(root, "pub fn tidy(keep: bool, path: &str) -> bool {\n    if !keep {\n        return std::fs::remove_file(path).is_ok();\n    }\n    false\n}\n\n"
                  'pub fn stop(mine: bool) -> bool {\n    if !mine {\n        return std::process::Command::new("sh").args(["-c", "kill -TERM 0"]).status().is_ok();\n    }\n    false\n}\n\n'
                  "#[cfg(test)]\nmod tests {\n    #[test]\n    fn a_kept_file_stays() {\n"
                  '        let guarded = concat!(env!("CARGO_MANIFEST_DIR"), "/guarded.txt");\n'
                  "        assert!(!super::tidy(true, guarded));\n        assert!(std::path::Path::new(guarded).exists());\n    }\n"
                  "    #[test]\n    fn nothing_is_stopped() { assert!(!super::stop(true)); }\n"
                  "    #[test]\n    fn the_places_are_of_the_cage_and_empty() {\n        let of = |name: &str| std::env::var(name).unwrap_or_default();\n"
                  '        assert!(of("HOME").ends_with("/scratch/home") && of("XDG_RUNTIME_DIR").ends_with("/scratch/run") && of("TMPDIR").ends_with("/scratch/tmp"));\n'
                  '        assert!(of("LICO_NOT_FOR_THE_CAGE").is_empty() && of("DISPLAY").is_empty() && of("DBUS_SESSION_BUS_ADDRESS").is_empty());\n'
                  '        assert!(!of("TMPDIR").contains("a_long_name"), "a socket of a test lives under this folder, and its whole name has 107 bytes at most");\n'
                  '        let mark = std::path::Path::new(&of("TMPDIR")).join("mark");\n'
                  '        assert!(!mark.exists(), "what an earlier run left is still there");\n        std::fs::write(&mark, "left").unwrap();\n'
                  '        let locked = std::path::Path::new(&of("TMPDIR")).join("locked");\n'
                  '        assert!(!locked.exists(), "a folder an earlier run locked is still there");\n        std::fs::create_dir_all(locked.join("inner")).unwrap();\n'
                  '        std::fs::write(locked.join("inner").join("kept"), "left").unwrap();\n'
                  '        use std::os::unix::fs::PermissionsExt;\n        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0)).unwrap();\n    }\n'
                  "    #[test]\n    fn a_hundred_threads_at_once_have_room() {\n        let gate = std::sync::Arc::new(std::sync::Barrier::new(100));\n"
                  "        let all: Vec<_> = (0..100u8).map(|i| {\n            let gate = gate.clone();\n"
                  "            std::thread::spawn(move || {\n                let held = vec![i; 4096];\n                gate.wait();\n                held.len()\n            })\n        }).collect();\n"
                  "        assert!(all.into_iter().all(|thread| thread.join().unwrap() == 4096));\n    }\n}\n")
    write(root, {"components/tiny/guarded.txt": "kept\n"})
    (tmp_path / "work").mkdir()
    (tmp_path / ("a_long_name_that_is_a_link_" * 3)).symlink_to(tmp_path / "work")
    got = solid.measure([LIB], root=root, work=tmp_path / ("a_long_name_that_is_a_link_" * 3), workers=1)[LIB]
    assert (tmp_path / "work" / "tree0" / "components/tiny/guarded.txt").read_text() == "kept\n", "the change that removes what it was told to keep removed it: nothing held it"
    assert not (tmp_path / "work" / "place0" / "scratch").exists(), "what the last run left (a folder it locked too) is taken away when the measure ends"
    assert (got["built"], got["noticed"]) == (6, 3) and [m[:2] for m in got["missed"]] == [(2, "not"), (3, "ok"), (10, "ok")], (
        f"with `if keep` the file is asked to be removed, the cage refuses, and the test sees a file that stayed; with `if mine` the test program "
        f"signals its group, which is itself alone (the build goes on and says that a test program died): {got}")


def test_unchanged_tests_run_once_parse_finished_in_and_clean_scratch_on_failure(tmp_path, monkeypatch):
    out = ("     Running unittests src/lib.rs (target/gate/deps/lico_tiny-0f)\n"
           "test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.25s\n"
           "     Running tests/contract.rs (target/gate/deps/contract-4a)\n"
           "test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.50s\n")
    assert solid._test_seconds(out, 99.0) == pytest.approx(1.75)
    assert solid._test_seconds("no summary line here\n", 4.2) == 4.2

    root = tmp_path / "tree"
    a_crate(root, "pub fn more(n: u32) -> u32 {\n    n + 1\n}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn bad() { assert_eq!(super::more(1), 3); }\n}\n")
    with pytest.raises(SystemExit, match="do not pass as the tree is"):
        solid.measure([LIB], root=root, work=tmp_path / "work", workers=1)
    assert not (tmp_path / "work" / "place0" / "scratch").exists(), "a measure that says it cannot go on leaves nothing in its scratch folder either"

    seen_limits = []
    fake_root = tmp_path / "fake"
    a_crate(fake_root, "pub fn larger(a: i32, b: i32) -> bool {\n    a > b\n}\n")
    calls = []

    def fake_run(copy, place, package, limit, root_arg, first=()):
        calls.append((bool(first), limit))
        if not first:
            return ("survived", out, 50.0)   # 50 s wall (compile included), but libtest says 1.75 s
        seen_limits.append(limit)
        return ("noticed", "tests::t", 0.2)

    monkeypatch.setattr(solid, "_run_tests", fake_run)
    monkeypatch.setattr(solid, "PATIENCE", (10.0, 20))
    got = solid.measure([LIB], root=fake_root, work=tmp_path / "fake_work", workers=1)[LIB]
    assert got["noticed"] == 1 and calls[0][0] is False and seen_limits == [pytest.approx(35.0)], (calls, seen_limits)


def test_caged_env_enables_rust_lld_when_available(tmp_path):
    root = tmp_path / "tree"
    root.mkdir()
    scratch = tmp_path / "scratch"
    env = solid._caged_env(root, scratch)
    gcc_ld = solid._gcc_ld_dir(env.get("RUSTUP_HOME", ""), env.get("RUSTUP_TOOLCHAIN", ""), env.get("PATH", ""))
    if gcc_ld:
        assert "-fuse-ld=lld" in env.get("RUSTFLAGS", "") and f"-B{gcc_ld}" in env["RUSTFLAGS"]
        from lico_measure import cage
        caged = [sys.executable, "-B", cage.__file__, "--limit", "10", "--", f"{gcc_ld}/ld.lld", "--version"]      # a process of its own: the keeper is given every orphan from then on
        assert subprocess.run(caged, timeout=60).returncode == 0


def test_the_measure_runs_the_tests_of_the_component_for_each_change_and_says_which_went_unnoticed(tmp_path, monkeypatch):
    root = tmp_path / "tree"
    lib = LIB
    source = ("pub fn larger(a: i32, b: i32) -> bool {\n    a > b\n}\n\npub fn both(a: bool, b: bool) -> bool {\n    a && b\n}\n\n"
              "pub fn next_even(from: i32) -> i32 {\n    let mut n = from;\n    loop {\n        n += 1;\n        if n % 2 == 1 { continue; }\n        break n;\n    }\n}\n\n"
              "pub fn depth(n: u32) -> u32 {\n    if n == 0 { return 0; }\n    1 + depth(n - 1)\n}\n")
    even = "assert!(next_even(1) == 2 && next_even(2) == 4); assert!(depth(3) == 3);"
    roomy = "    #[test]\n    fn roomy() { let big: Vec<u8> = Vec::with_capacity(1 << 30); assert!(big.capacity() >= 1 << 30); }\n"
    strict = f"#[cfg(test)]\nmod tests {{\n    use super::*;\n    #[test]\n    fn strict() {{ assert!(larger(2, 1) && !larger(1, 1)); assert!(both(true, true) && !both(true, false)); {even} }}\n{roomy}}}\n"
    loose = f"#[cfg(test)]\nmod tests {{\n    use super::*;\n    #[test]\n    fn loose() {{ assert!(larger(2, 1) && !larger(1, 1)); assert!(both(true, true)); {even} }}\n}}\n"
    a_crate(root, source + strict)
    got = solid.measure([lib], root=root, work=tmp_path / "work", workers=1)
    assert got[lib] == {"built": 7, "noticed": 7, "no_end": 0, "no_build": 1, "kept": 0, "missed": [], "waited": []}, (
        "eight changes; `break;` for `continue;` does not build, and a change that does not build shows nothing; "
        "`depth(n + 1)` never comes back and the test program dies of it, which is a change noticed")
    assert solid.record(got, root=root) == [lib] and solid.records(root)[lib]["changes"] == 7
    assert (root / lib).read_text() == source + strict and (tmp_path / "work" / "tree0" / lib).read_text() == source + strict, "the change is made in a copy, and taken back there"

    write(root, {lib: source + loose})
    got = solid.measure([lib], root=root, work=tmp_path / "work", workers=1)
    assert got[lib]["noticed"] == 6 and got[lib]["missed"] == [(6, "and", "a && b")] and got[lib]["kept"] == 0, f"asked for whole, a measure takes nothing from the one before: {got}"
    assert solid.record(got, root=root) == [] and solid.records(root) == {}, "the record it had is gone"

    write(root, {lib: source + strict.replace("larger(2, 1)", "larger(1, 2)")})
    try:
        solid.measure([lib], root=root, work=tmp_path / "work", workers=1)
        raise AssertionError("tests that fail as the tree is were taken for tests that notice")
    except SystemExit as refused:
        assert "do not pass as the tree is" in str(refused)

    write(root, {lib: source + strict})
    monkeypatch.setattr(solid, "MEMORY", 1 << 29)                # a test program may not ask for memory without end: `roomy` asks for more than this
    try:
        solid.measure([lib], root=root, work=tmp_path / "work", workers=1)
        raise AssertionError("a test program asked for more memory than the measure gives, and got it")
    except SystemExit as refused:
        assert "do not pass as the tree is" in str(refused) and "a test program died" in str(refused)


def test_the_tests_inside_the_library_run_first_and_the_rest_only_when_they_noticed_nothing(tmp_path, monkeypatch):
    root, runs = tmp_path / "copy", []
    a_crate(root, "pub fn larger(a: i32, b: i32) -> bool {\n    a > b\n}\n\npub fn both(a: bool, b: bool) -> bool {\n    a && b\n}\n\n"
                  "#[cfg(test)]\nmod tests {\n    #[test]\n    fn inside() { assert!(super::larger(2, 1) && !super::larger(1, 1)); }\n}\n")
    write(root, {"components/tiny/tests/beside.rs": "#[test]\nfn beside() { assert!(lico_tiny::both(true, true) && !lico_tiny::both(true, false)); }\n"})
    start = subprocess.Popen

    def seen(argv, *more, **how):
        if "cargo" in argv:
            lines = (how["cwd"] / LIB).read_text().split("\n")
            runs.append((lines[1].strip(), lines[5].strip(), "--lib" in argv))
        return start(argv, *more, **how)
    monkeypatch.setattr(solid.subprocess, "Popen", seen)
    got = solid.measure([LIB], root=root, work=tmp_path / "work", workers=1)[LIB]
    assert got == {"built": 2, "noticed": 2, "no_end": 0, "no_build": 0, "kept": 0, "missed": [], "waited": []}, "`>` is held inside the library, `&&` only by the test beside it"
    as_it_is = [lib for larger, both, lib in runs if (larger, both) == ("a > b", "a && b")]
    assert as_it_is == [False], f"unchanged, the tests are run whole once, the library's not first: {runs}"
    assert [lib for larger, both, lib in runs if larger != "a > b"] == [True], f"a change the library notices is built and run once: {runs}"
    assert [lib for larger, both, lib in runs if both != "a && b"] == [True, False], f"one it does not notice is given to the rest, which notices it: {runs}"


def test_what_a_measure_found_is_named_by_the_function_it_stands_in_and_taken_again_only_while_it_still_holds(tmp_path):
    text = ("pub fn larger(a: i32, b: i32) -> bool {\n    a > b\n}\n\npub fn both(a: bool, b: bool) -> bool {\n    a && b\n}\n\npub fn one(a: i32) -> bool { a == 1 }\n\n"
            "impl A {\n    fn is(&self) -> bool {\n        self.0 > 1\n    }\n}\n\nimpl B {\n    fn is(&self) -> bool {\n        self.0 > 1\n    }\n}\n")

    def named(text):
        found = solid.changes(text)
        return dict(zip([(no, kind) for no, kind, *_ in found], solid_kept.names(text, solid.kinds(text), solid.blanked(text, strings=True).split("\n"), found)))
    was = named(text)
    assert set(was) == {(2, "gt"), (6, "and"), (9, "eq"), (13, "gt"), (19, "gt")} and len(set(was.values())) == 5, "the same function under two heads is two places"
    now = named(text.replace("    a > b\n", "    let more = a;\n    more > b\n"))
    assert now[(3, "gt")] != was[(2, "gt")], "a function that changed has no change that was measured"
    assert [now[k] for k in ((7, "and"), (10, "eq"), (14, "gt"), (20, "gt"))] == [was[k] for k in ((6, "and"), (9, "eq"), (13, "gt"), (19, "gt"))], (
        "the functions below it moved by a line and are what they were")
    assert named(text.replace("    a && b\n", "    a && b // both\n"))[(6, "and")] != was[(6, "and")], "to the character: a comment inside a function makes it another text"
    assert named(text.replace("pub fn one(a: i32) -> bool { a == 1 }\n\n", ""))[(11, "gt")] != was[(13, "gt")], "a line of the promise taken away before it: another place"
    longer = "pub fn first(a: i32, b: i32) -> bool {\n    if a > b {\n        return true;\n    }\n    false\n}\n"
    assert named(longer)[(2, "gt")] != named(longer.replace("    false\n", "    a == 0\n"))[(2, "gt")], (
        "another line of its function changed, below it: the change is of another function now, and is measured again")

    work, file = tmp_path / "work", "components/tiny/src/lib.rs"
    tests = solid_kept.short(["t.rs: fn a() {", "t.rs: assert!(larger(2, 1));", "t.rs: }"])
    found = {"n1": ["noticed", []], "n2": ["no_end", ["tests::halves"]], "n3": ["no_build", []]}
    solid_kept.write(work, file, "promise", tests, "tool", {**found, "n4": ["survived", []], "n5": ["unknown", []]})
    read = lambda promise="promise", tests=tests, tool="tool", file=file: solid_kept.read(work, file, promise, tests, tool)
    assert read() == found, "what was noticed and what did not build is kept; a change that went unnoticed never is"
    assert read(tests=tests + solid_kept.short(["t.rs: fn added() {}"])) == found, "tests were added: every test that noticed is still there"
    assert read(tests=tests[:2]) == {} and read(tests=tests[:1] + solid_kept.short(["t.rs: assert!(true);"]) + tests[2:]) == {}, "a line of the tests taken away, or changed"
    assert read(promise="another") == {} and read(tool="another") == {} and read(file="components/tiny/src/other.rs") == {}
    kept = next((work / "kept").iterdir())
    by_hand = solid_kept.json.loads(kept.read_text())
    by_hand["ended"]["n6"] = ["survived", []]
    kept.write_text(solid_kept.json.dumps(by_hand))
    assert read() == found, "a line that says a change went unnoticed is not read as one that was noticed"
    for broken in ("{", "[]", '{"format": 1}', solid_kept.json.dumps({**by_hand, "ended": {"n1": "noticed"}}), solid_kept.json.dumps({**by_hand, "tests": [["a"]]})):
        kept.write_text(broken)
        assert read() == {}, f"a file that cannot be read says nothing, and every change runs: {broken}"


def test_a_change_inside_one_function_runs_the_changes_of_that_function_and_a_test_that_was_added_runs_none(tmp_path, monkeypatch):
    root, runs = tmp_path / "tree", []
    larger, both = "pub fn larger(a: i32, b: i32) -> bool {\n    a > b\n}\n\n", "pub fn both(a: bool, b: bool) -> bool {\n    a && b\n}\n\n"
    holds = "#[cfg(test)]\nmod tests {\n    use super::*;\n    #[test]\n    fn holds() { assert!(larger(2, 1) && !larger(1, 1)); assert!(both(true, true) && !both(true, false)); }\n}\n"
    a_crate(root, larger + both + holds)
    start = subprocess.Popen

    def seen(argv, *more, **how):
        runs.append("cargo") if "cargo" in argv else None
        return start(argv, *more, **how)
    monkeypatch.setattr(solid.subprocess, "Popen", seen)

    def measured(**how):
        del runs[:]
        times = {}
        got = solid.measure([LIB], root=root, work=tmp_path / "work", workers=1, times=times, **how)
        return got, [(no, kind, result) for seconds, path, no, kind, result in times["each"]], len(runs)
    got, each, ran = measured(reuse=True)
    assert got[LIB] == {"built": 2, "noticed": 2, "no_end": 0, "no_build": 0, "kept": 0, "missed": [], "waited": []} and len(each) == 2, "nothing was measured before: both run"

    write(root, {LIB: larger + both.replace("    a && b\n", "    let all = a && b;\n    all\n") + holds})
    got, each, ran = measured(reuse=True)
    assert got[LIB] == {"built": 2, "noticed": 2, "no_end": 0, "no_build": 0, "kept": 1, "missed": [], "waited": []}, f"`both` changed, `larger` is as it was measured: {got}"
    assert each == [(6, "and", "noticed")] and ran == 2, f"the tests as they are once, and the one change of the function that changed: {each}, {ran} runs"
    said = []
    solid.report(got, said.append)
    assert said == [f"SOLID                2 of    2 changes noticed (1 as the last measure found them)  {LIB}",
                    "1 of 1 file(s) solid; 2 of 2 changes noticed; 1 run now, 1 taken as the last measure found them"], said
    assert solid.record(got, root=root) == [LIB] and solid.records(root)[LIB]["changes"] == 2, "the record counts every change, run now or before"

    added = holds.replace("    #[test]\n", "    #[test]\n    fn added() { assert!(!larger(1, 2)); }\n    #[test]\n", 1)
    write(root, {LIB: larger + both.replace("    a && b\n", "    let all = a && b;\n    all\n") + added})
    got, each, ran = measured(reuse=True)
    assert (got[LIB]["built"], got[LIB]["noticed"], got[LIB]["kept"]) == (2, 2, 2) and each == [] and ran == 1, (
        f"a test was added and none taken away: no change runs, and the tests as they are run once, for they must pass: {got}, {each}, {ran} runs")
    got, each, ran = measured()
    assert (got[LIB]["built"], got[LIB]["noticed"], got[LIB]["kept"]) == (2, 2, 0) and len(each) == 2, f"asked for whole, every change runs: {got}"

    write(root, {LIB: larger + both.replace("    a && b\n", "    let all = a && b;\n    all\n") + added.replace("fn added() { assert!(!larger(1, 2)); }", "fn added() { assert!(larger(1, 2)); }")})
    with pytest.raises(SystemExit, match="do not pass as the tree is"):
        measured(reuse=True)

    loose = holds.replace(" && !both(true, false)", "")
    write(root, {LIB: larger + both.replace("    a && b\n", "    let all = a && b;\n    all\n") + loose})
    got, each, ran = measured(reuse=True)
    assert got[LIB]["kept"] == 0 and len(each) == 2 and [m[:2] for m in got[LIB]["missed"]] == [(6, "and")], (
        f"a line of the tests was changed: nothing is taken from the last measure, and the change the line held goes unnoticed: {got}")
    got, each, ran = measured(reuse=True)
    assert got[LIB]["kept"] == 1 and each == [(6, "and", "survived")] and not solid.holds(got[LIB]), f"a change that went unnoticed is run every time: {got}, {each}"


def test_mirror_is_content_addressed_incremental_and_repairs_drift(tmp_path, monkeypatch):
    import json
    import os
    from pathlib import Path

    root = a_tree(tmp_path)
    work = tmp_path / "work"
    tree = work / "tree0"
    state_file = work / "tree0.mirror.json"
    listed = sorted(git(root, "ls-files", "-co", "--exclude-standard").splitlines())

    # 1. Clean populate writes mirror state beside tree, never inside tree
    solid._mirror(root, tree, listed)
    assert state_file.is_file() and not (tree / "tree0.mirror.json").exists()
    state = json.loads(state_file.read_text())
    assert state["format"] == 1 and set(state["files"]) == set(listed)
    assert (tree / KEEP).read_bytes() == (root / KEEP).read_bytes()
    assert state["files"][KEEP][0].startswith("git:")

    # 2. Unchanged skip: neither src nor dst bytes are re-read
    def forbid_read_bytes(self):
        raise AssertionError(f"unexpected read_bytes on {self}")
    monkeypatch.setattr(Path, "read_bytes", forbid_read_bytes)
    solid._mirror(root, tree, listed)
    monkeypatch.undo()

    # 3. Edited source (dirty file falls back to sha256 digest) refreshes dst
    edited = KEEP_TEXT.replace("CAP: usize = 4", "CAP: usize = 9")
    write(root, {KEEP: edited})
    solid._mirror(root, tree, listed)
    assert (tree / KEEP).read_text() == edited
    new_entry = json.loads(state_file.read_text())["files"][KEEP]
    assert not new_entry[0].startswith("git:")

    # 4. Corrupted dst: size mismatch triggers rewrite
    (tree / CONTRACT).write_text("corrupt")
    solid._mirror(root, tree, listed)
    assert (tree / CONTRACT).read_text() == TREE[CONTRACT]

    # 5. Mutated dst: same-size mtime mismatch triggers rewrite (simulated crashed fault run)
    orig = (tree / KEEP_TESTS).read_bytes()
    mutated = orig.replace(b"4", b"7", 1)
    assert len(mutated) == len(orig)
    (tree / KEEP_TESTS).write_bytes(mutated)
    st = (tree / KEEP_TESTS).stat()
    os.utime(tree / KEEP_TESTS, ns=(st.st_atime_ns, st.st_mtime_ns + 5_000_000_000))
    solid._mirror(root, tree, listed)
    assert (tree / KEEP_TESTS).read_bytes() == orig

    # 6. Removed file is deleted from tree and pruned from mirror state
    stray = tree / "components/a/src/stray.rs"
    stray.write_text("stale")
    shorter = [p for p in listed if p != CONTRACT]
    solid._mirror(root, tree, shorter)
    assert not (tree / CONTRACT).exists() and not stray.exists()
    assert CONTRACT not in json.loads(state_file.read_text())["files"]

    # 7. Corrupt mirror state is ignored and repopulates safely
    state_file.write_text("{not json")
    solid._mirror(root, tree, listed)
    assert (tree / CONTRACT).read_text() == TREE[CONTRACT]
    assert json.loads(state_file.read_text())["format"] == 1

    # 8. Shared cached reader reads each changed source once across trees
    reads = []
    orig_read_bytes = Path.read_bytes
    def count_read(self):
        if self.is_relative_to(root):
            reads.append(self.relative_to(root).as_posix())
        return orig_read_bytes(self)
    monkeypatch.setattr(Path, "read_bytes", count_read)
    digests, reader = solid._source_digests(root, listed), solid._cached_reader(root)
    solid._together(lambda i: solid._mirror(root, work / f"par{i}", listed, digests, reader), 2)
    assert sorted(reads) == sorted(listed)


def test_solid_fast_helpers_cache_host_single_pass_blank_and_gate_override(tmp_path, monkeypatch):
    # Single-pass blanked(both=True) matches the two separate calls
    sample = 'a // c\n/* x /* y */ z */ let s = "q // r"; let ch = \'a\'; r#"b "c""#\n'
    assert solid.blanked(sample, both=True) == (solid.blanked(sample), solid.blanked(sample, strings=True))

    # _test_lines skips parts() for non-test .rs files without "test"
    called = []
    orig_parts = solid.parts
    monkeypatch.setattr(solid, "parts", lambda text: (called.append(text), orig_parts(text))[1])
    files = {"components/a/src/plain.rs": "pub fn f() -> u32 { 1 }\n", "components/a/src/with.rs": "#[test]\nfn t() {}\n"}
    got = solid._test_lines(list(files), files.get)
    assert len(called) == 1 and "with.rs" in got[0]

    # _rustc_host caches rustc -vV
    solid._rustc_host.cache_clear()
    calls = []
    orig_run = subprocess.run
    def spy_run(argv, *args, **kwargs):
        if argv[:2] == ["rustc", "-vV"]:
            calls.append(argv)
        return orig_run(argv, *args, **kwargs)
    monkeypatch.setattr(solid.subprocess, "run", spy_run)
    h1 = solid._rustc_host("", "", solid.os.environ.get("PATH", ""))
    h2 = solid._rustc_host("", "", solid.os.environ.get("PATH", ""))
    assert h1 and h1 == h2 and len(calls) == 1

    # _cargo_test passes opt-level=0 override only when [profile.gate] exists
    seen_argv = []
    class FakeProc:
        returncode = 0
        def communicate(self, timeout=None):
            return ("", "")
    monkeypatch.setattr(solid, "_caged_env", lambda root, scratch: {})
    monkeypatch.setattr(solid.subprocess, "Popen", lambda argv, *a, **kw: (seen_argv.append(list(argv)), FakeProc())[1])
    for name, toml, want in [("plain", '[workspace]\nmembers = []\n', False), ("gated", '[workspace]\n[profile.gate]\nopt-level = 0\n', True)]:
        tree = tmp_path / name
        tree.mkdir()
        (tree / "Cargo.toml").write_text(toml)
        solid._cargo_test(tree, tmp_path / f"p-{name}", "lico-a", 30, tree, ("--lib",))
        argv = seen_argv[-1]
        assert ("--config" in argv and "profile.gate.package.lico-core.opt-level=0" in argv) is want, argv

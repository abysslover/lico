"""Forms of source that are refused by their text: each was written more than once before it was a rule, and each rule tells its story below.

These are guards of every change: they read the whole tree, a file read each. The file keeps the name of its first rule (the tab press): a test file that
is renamed selects the whole suite with no receipt honoured, and a name is not worth that run."""
import re
import subprocess
from pathlib import Path

from lico_measure import solid, testmap

# ---- the place of a session tab (M28-P09) ------------------------------------------------------------
#
# A test presses a session tab at the place the rig reads from the settled window (`ProductWindow.tab`, `tab_body`), never at a place it worked out itself.
#
# The place of a tab changes when a tab is opened, closed or pinned (until M29-P17 also whenever a session spoke), and the window learns of that by
# a list that comes when it comes: a place read before that list is the place of another tab after it. One test of the commit gate pressed the tab of another session that way 8 times in 60 runs
# (2026-12-12, M28-P09). The two hand-written forms that were in 36 test files are refused here by their text. What a text rule cannot see (a place
# kept in a variable and pressed later) is not refused: the rig's two functions are the way.

BODY_BY_HAND = re.compile(r'\["rect"\]\[0\] \+ \w+\["close_rect"\]\[0\]')        # the point between the left edge of a tab and its close button
PRESS_FROM_A_LIST = re.compile(r'\.(click|move)\(.*\["tabs"\]\["items"\]')      # a press at a place taken from a list of tabs on the same line


def pressed_by_hand(files: dict[str, str]) -> list[str]:
    found = []
    for path, text in sorted(files.items()):
        for n, line in enumerate(text.splitlines(), 1):
            if BODY_BY_HAND.search(line):
                found.append(f"{path}:{n} works out the body of a tab by hand: use w.tab_body(session)")
            if PRESS_FROM_A_LIST.search(line):
                found.append(f"{path}:{n} presses at a place it took from a list of tabs: use w.tab(session) or w.tab_body(session)")
    return found


def test_no_test_works_out_the_place_of_a_session_tab_by_hand():
    tests = {str(p.relative_to(testmap.REPO)): p.read_text(errors="replace") for p in sorted((testmap.REPO / "tests").glob("*.py")) if p.name != "test_tab_press_rule.py"}
    assert len(tests) > 100, "the tests are read from the repository"
    assert pressed_by_hand(tests) == []


def test_the_rule_names_the_two_forms_and_lets_the_rigs_functions_pass():
    by_hand = 'w.click((tab["rect"][0] + tab["close_rect"][0]) / 2.0, (tab["rect"][1] + tab["rect"][3]) / 2.0)\n'
    from_a_list = 'u = w.ui()\nw.click(*centre(next(t for t in u["tabs"]["items"] if t["session"] == sid)["rect"]))\n'
    assert pressed_by_hand({"a.py": by_hand}) == ["a.py:1 works out the body of a tab by hand: use w.tab_body(session)"]
    assert pressed_by_hand({"b.py": from_a_list}) == ["b.py:2 presses at a place it took from a list of tabs: use w.tab(session) or w.tab_body(session)"]
    assert pressed_by_hand({"c.py": 'w.click(*w.tab_body(sid))\nw.click(*centre(w.tab(sid)["close_rect"]))\nassert len(w.ui()["tabs"]["items"]) == 2\n'}) == []


# ---- an interrupted read of a socket (M30-P07) -------------------------------------------------------
#
# A read of a socket says, in its own `match`, what an interrupted read is (M30-P07).
#
# A socket read with a time limit is not taken up again by the system when the process was stopped and went on, or the computer slept and woke: the read
# answers "interrupted", which says nothing of the other end. Read as any other error it was taken for a connection that ended, in four places that were
# found one after another: the probe of a model server (M30-P02: 6 of 120 runs of its tests), then the fetch guard of the browser tab, the host's HTTP
# reader and the bus of the keyring (M30-P07). So the form is refused here by its text: in a Rust source file that names a socket, every read is the
# subject of a `match` whose arms name `Interrupted`.
#
# What a text rule cannot see is not refused: a socket read in a file that does not name the socket's type, and whether the arm does the right thing (the
# tests beside each reader are for that). The readers of the standard library that read again by themselves (`read_exact`, `read_to_end`, `read_line`,
# `read_until`) are not looked at, and neither is test code: no test is stopped while it reads, but the ones written for exactly that.

ROOTS = ("components", "src/host", "tools")
SOCKET = re.compile(r"\b(TcpStream|UnixStream)\b")
READ = re.compile(r"\.read\(\s*[^)\s]")                                              # a read with something to read into (not the `read()` of a lock)
MATCHED = re.compile(r"\bmatch\b.*\.read\(.*\{\s*$")                                  # the read is what a `match` looks at
TEST_MODULE = re.compile(r"^#\[cfg\(test\)\]\n(pub(\(crate\))? )?mod \w+ \{", re.M)  # the tests at the end of a source file


def is_test(path: str) -> bool:
    name = path.rsplit("/", 1)[-1]
    return "/tests/" in path or name.endswith("tests.rs") or name.startswith("tests_") or name.endswith("_oracle.rs")


def block(lines: list[str], start: int) -> str:
    """The lines from `start` to the one that closes what it opens."""
    depth, taken = 0, []
    for line in lines[start:]:
        taken.append(line)
        depth += line.count("{") - line.count("}")
        if depth <= 0:
            break
    return "\n".join(taken)


def _git_rs_sources(root: Path) -> dict[str, str]:
    ls = subprocess.run(["git", "-C", str(root), "ls-files", "-s", "-z", "--", *ROOTS], capture_output=True, check=True).stdout
    diff = subprocess.run(["git", "-C", str(root), "diff-files", "--name-only", "-z", "--", *ROOTS], capture_output=True, check=True).stdout
    others = subprocess.run(["git", "-C", str(root), "ls-files", "--others", "--exclude-standard", "-z", "--", *ROOTS], capture_output=True, check=True).stdout
    dirty = {name.decode("utf-8") for name in diff.split(b"\0") if name}
    entries = []
    for raw_entry in ls.split(b"\0"):
        if not raw_entry:
            continue
        meta, raw_path = raw_entry.split(b"\t", 1)
        name = raw_path.decode("utf-8")
        if not name.endswith(".rs"):
            continue
        mode, oid, stage = meta.decode("ascii").split(" ")
        entries.append((name, mode, oid, stage))
    clean_oids = list(dict.fromkeys(
        oid for name, mode, oid, stage in entries
        if name not in dirty and stage == "0" and mode in ("100644", "100755")
    ))
    blobs: dict[str, str] = {}
    if clean_oids:
        batch = subprocess.run(
            ["git", "-C", str(root), "cat-file", "--batch"],
            input="".join(f"{oid}\n" for oid in clean_oids).encode("ascii"),
            capture_output=True,
            check=True,
        ).stdout
        pos = 0
        for oid in clean_oids:
            end = batch.index(b"\n", pos)
            parts = batch[pos:end].decode("ascii").split(" ")
            pos = end + 1
            if len(parts) < 3:
                continue
            size = int(parts[2])
            raw = batch[pos:pos + size]
            pos += size + 1
            if parts[1] == "blob":
                blobs[oid] = raw.decode("utf-8", errors="replace")
    sources: dict[str, str] = {}
    for name, mode, oid, stage in entries:
        if name in dirty or stage != "0":
            full = root / name
            if not full.is_symlink() and full.is_file():
                sources[name] = full.read_text(errors="replace")
        elif mode in ("100644", "100755") and oid in blobs:
            sources[name] = blobs[oid]
    for raw_name in others.split(b"\0"):
        if not raw_name:
            continue
        name = raw_name.decode("utf-8")
        if not name.endswith(".rs"):
            continue
        full = root / name
        if not full.is_symlink() and full.is_file():
            sources[name] = full.read_text(errors="replace")
    return sources


_REPO_RS_CACHE: dict[str, str] | None = None


def _repo_rs_sources(root: Path) -> dict[str, str]:
    global _REPO_RS_CACHE
    if root == testmap.REPO:
        if _REPO_RS_CACHE is None:
            _REPO_RS_CACHE = _git_rs_sources(root) if (root / ".git").exists() else {
                str(p.relative_to(root)): p.read_text(errors="replace")
                for sub in ROOTS if (root / sub).exists() for p in sorted((root / sub).rglob("*.rs"))
            }
        return _REPO_RS_CACHE
    if (root / ".git").exists():
        return _git_rs_sources(root)
    return {
        str(p.relative_to(root)): p.read_text(errors="replace")
        for sub in ROOTS if (root / sub).exists() for p in sorted((root / sub).rglob("*.rs"))
    }


def reads(text: str) -> list[tuple[int, str]]:
    """Every read of a source that names a socket: its line number and what is wrong with it ("" when nothing is)."""
    if "TcpStream" not in text and "UnixStream" not in text:
        return []
    cut = TEST_MODULE.search(text)
    text = text[: cut.start()] if cut else text
    if not SOCKET.search(text):
        return []
    lines, found = text.splitlines(), []
    for n, line in enumerate(lines):
        if not READ.search(line) or line.lstrip().startswith("//"):
            continue
        if not MATCHED.search(line):
            found.append((n + 1, "reads a socket outside a `match`: an interrupted read is taken for whatever the other errors are taken for"))
        elif "Interrupted" not in block(lines, n):
            found.append((n + 1, "reads a socket in a `match` that does not name `Interrupted`: such a read says nothing of the other end, read again"))
        else:
            found.append((n + 1, ""))
    return found


def unnamed_interruptions(files: dict[str, str]) -> list[str]:
    return [f"{path}:{n} {what}" for path, text in sorted(files.items()) if not is_test(path) for n, what in reads(text) if what]


def test_every_read_of_a_socket_says_what_an_interrupted_read_is():
    sources = _repo_rs_sources(testmap.REPO)
    product = {path: text for path, text in sources.items() if not is_test(path)}
    looked_at = sum(len(reads(text)) for text in product.values())
    assert len(product) > 300 and looked_at >= 15, f"the sources are read from the repository: {len(product)} files, {looked_at} reads of a socket"
    assert unnamed_interruptions(sources) == []


def test_the_rule_names_the_two_forms_and_lets_a_read_that_names_the_interruption_pass():
    bare = "use std::net::TcpStream;\nfn f(mut s: TcpStream) {\n    let n = s.read(&mut buf).unwrap_or(0);\n}\n"
    unnamed = "use std::os::unix::net::UnixStream;\nfn f(mut s: UnixStream) {\n    match s.read(&mut buf) {\n        Ok(0) | Err(_) => return,\n        Ok(n) => n,\n    };\n    // Interrupted\n}\n"
    named = unnamed.replace("        Ok(0) | Err(_) => return,\n", "        Err(e) if e.kind() == ErrorKind::Interrupted => {}\n        Ok(0) | Err(_) => return,\n")
    assert unnamed_interruptions({"a.rs": bare}) == ["a.rs:3 reads a socket outside a `match`: an interrupted read is taken for whatever the other errors are taken for"]
    assert unnamed_interruptions({"b.rs": unnamed}) == ["b.rs:3 reads a socket in a `match` that does not name `Interrupted`: such a read says nothing of the other end, read again"]
    assert unnamed_interruptions({"c.rs": named}) == [] and [n for n, _ in reads(named)] == [3]
    # a file that names no socket, a lock, a comment, the tests at the end of a file and a test file are not looked at
    assert reads(bare.replace("TcpStream", "File")) == [] and reads("use std::net::TcpStream;\nlet g = lock.read();\n// s.read(&mut buf)\n") == []
    assert reads("use std::net::TcpStream;\nfn f() {}\n\n#[cfg(test)]\nmod tests {\n    fn g(mut s: TcpStream) { s.read(&mut buf).unwrap(); }\n}\n") == []
    assert unnamed_interruptions({"components/x/tests/contract.rs": bare, "src/x_tests.rs": bare}) == []


# ---- a program a test wrote itself (M30-P11) ---------------------------------------------------------
#
# A test does not write, or copy, a file itself that it then runs: the stand-in for a program is written by `lico_testkit::stand_in` and a copy of a
# program is made by `lico_testkit::copied`, both through a child process (M30-P11).
#
# The tests of one Rust test binary run in threads, and many of them start programs. A file the process writes is open for writing, for a moment, also in
# whatever another thread has just forked and not yet replaced by its program, and the system refuses to run a file that is open for writing anywhere:
# "Text file busy". The test then reads a stand-in that did not start as a computer that does not answer, a tool that is missing, a turn that failed. It was
# found three times in one day, each time in another component (2026-12-23: 3 of 60 runs of the tests of `lico-ssh`, one gate run with a test of the
# clipboard picture, one gate run of M30-P07), and each time the helper was written again beside the tests. Measured with 8 other threads starting
# programs: 240, 232 and 247 of 2,000 programs written by the process itself could not be run at once; 0 of 2,000 written through a child, three times.
# So the forms are refused here by their text, in the test code of every Rust source:
#
# - a file is made runnable (`set_permissions` with a mode that lets its owner run it) within 8 lines after the same path was written (`fs::write`,
#   `File::create`), or after a line that holds the first line of a script (`"#!/`) and is not the call of the helper;
# - a file is opened to be written with such a mode (`OpenOptions` and `.mode(0o7..)` on one line);
# - a file is copied by the process (`fs::copy`): a copy of a program is a program, and the text does not say what the file is.
#
# What a text rule cannot see is not refused: a file written in one function and made runnable in another, or more than 8 lines later; a write over a
# program that is there already; a program whose mode comes from a variable. Not refused because nothing of it is wrong: the mode of a folder, the mode of
# a file that is only read (a test of what a mode lets through), a mode given to a file the helper wrote, a script handed to `/bin/sh` as its argument,
# and a file a child shell writes. The tests in Python are not looked at: a test process of the suite starts its programs from one thread.

RUNNABLE = re.compile(r"set_permissions\(\s*(.+?),\s*(?:std::)?(?:fs::)?Permissions::from_mode\(0o[0-7]*[1357][0-7]{2}\)\)")  # the owner may run it
WRITTEN = re.compile(r"\b(?:fs::write|File::create)\(\s*(.+)")
SCRIPT = re.compile(r'"#!/')
HELPER = re.compile(r"\bstand_in\(")
OPENED_RUNNABLE = re.compile(r"\bOpenOptions\b.*\.mode\(0o[0-7]*[1357][0-7]{2}\)")
COPIED = re.compile(r"\bfs::copy\(")
NEAR = 8
SUPPORT = ("test_support.rs", "testing.rs")                                           # written for tests only, whatever their folder


def same_path(written: str, made: str) -> bool:
    """Whether what was written (the rest of its line) is the path that is made runnable: `&p`, `p` and `p.clone()` are one path."""
    written, made = written.strip().removeprefix("&"), made.strip().removeprefix("&").removesuffix(".clone()")
    return any(written.startswith(made + end) for end in (",", ")", ".clone()"))


def code_of_tests(path: str, text: str) -> list[tuple[int, str]]:
    """The lines of a Rust source that are test code, with their numbers: all of a test file, the tests at the end of another."""
    lines = list(enumerate(text.splitlines(), 1))
    if is_test(path) or path.rsplit("/", 1)[-1] in SUPPORT:
        return lines
    cut = TEST_MODULE.search(text)
    return lines[text[: cut.start()].count("\n"):] if cut else []


def programs_written_by_a_test(files: dict[str, str]) -> list[str]:
    found = []
    for path, text in sorted(files.items()):
        if "set_permissions" not in text and "OpenOptions" not in text and "fs::copy" not in text:
            continue
        lines = code_of_tests(path, text)
        for at, (n, line) in enumerate(lines):
            if line.lstrip().startswith("//"):
                continue
            if COPIED.search(line):
                found.append(f"{path}:{n} copies a file itself: a copy of a program is a program, use lico_testkit::copied")
            if OPENED_RUNNABLE.search(line):
                found.append(f"{path}:{n} opens a file to write it as a program: use lico_testkit::stand_in")
            made = RUNNABLE.search(line)
            if not made:
                continue
            for _, before in lines[max(0, at - NEAR): at]:
                wrote = WRITTEN.search(before)
                if (wrote and same_path(wrote.group(1), made.group(1))) or (SCRIPT.search(before) and not HELPER.search(before)):
                    found.append(f"{path}:{n} makes a file it wrote itself a program: use lico_testkit::stand_in")
                    break
    return found


def _has_test_code(path: str, text: str) -> bool:
    """Whether a Rust source has any test lines, without splitting the whole file."""
    if is_test(path) or path.rsplit("/", 1)[-1] in SUPPORT:
        return bool(text)
    return bool(TEST_MODULE.search(text))


def test_no_test_writes_or_copies_a_program_itself():
    sources = _repo_rs_sources(testmap.REPO)
    looked_at = [path for path, text in sources.items() if _has_test_code(path, text)]
    through_a_child = sum(text.count("lico_testkit::stand_in(") + text.count("lico_testkit::copied(") for text in sources.values())
    assert len(looked_at) > 300 and through_a_child >= 40, f"the sources are read from the repository: {len(looked_at)} with test code, {through_a_child} programs through a child"
    assert programs_written_by_a_test(sources) == []


def test_repo_rs_sources_handles_committed_dirty_untracked_and_deleted(tmp_path):
    def git(*args):
        subprocess.run(["git", "-C", str(tmp_path), *args], capture_output=True, check=True)

    git("init")
    git("config", "user.name", "Test User")
    git("config", "user.email", "test@example.com")
    (tmp_path / "components" / "a").mkdir(parents=True)
    (tmp_path / "tools").mkdir()
    (tmp_path / "other").mkdir()
    (tmp_path / "components" / "a" / "committed.rs").write_text("fn c() {}\n")
    (tmp_path / "components" / "a" / "dirty.rs").write_text("fn old() {}\n")
    (tmp_path / "components" / "a" / "gone.rs").write_text("fn g() {}\n")
    (tmp_path / "tools" / "note.txt").write_text("ignored by suffix\n")
    (tmp_path / "other" / "outside.rs").write_text("ignored by root\n")
    (tmp_path / ".gitignore").write_text("ignored.rs\n")
    git("add", ".gitignore", "components", "tools", "other")
    git("commit", "-m", "initial")

    (tmp_path / "components" / "a" / "dirty.rs").write_text("fn new() {}\n")
    (tmp_path / "components" / "a" / "gone.rs").unlink()
    (tmp_path / "components" / "a" / "untracked.rs").write_text("fn u() {}\n")
    (tmp_path / "components" / "a" / "ignored.rs").write_text("fn i() {}\n")

    got = _repo_rs_sources(tmp_path)
    assert got == {
        "components/a/committed.rs": "fn c() {}\n",
        "components/a/dirty.rs": "fn new() {}\n",
        "components/a/untracked.rs": "fn u() {}\n",
    }

    (tmp_path / "components" / "a" / "dirty.rs").write_text(
        "use std::net::TcpStream;\nfn f(mut s: TcpStream) { s.read(&mut b).unwrap(); }\n"
    )
    (tmp_path / "components" / "a" / "untracked.rs").write_text(
        "#[cfg(test)]\nmod tests { fn g() { std::fs::copy(a, b); } }\n"
    )
    mutated = _repo_rs_sources(tmp_path)
    assert len(unnamed_interruptions(mutated)) == 1
    assert len(programs_written_by_a_test(mutated)) == 1

    plain = tmp_path / "plain"
    (plain / "src" / "host").mkdir(parents=True)
    (plain / "src" / "host" / "fallback.rs").write_text("fn fb() {}\n")
    assert _repo_rs_sources(plain) == {"src/host/fallback.rs": "fn fb() {}\n"}


def test_the_rule_names_the_forms_of_a_program_a_test_wrote_itself_and_lets_the_helper_pass():
    made = "{path}:{n} makes a file it wrote itself a program: use lico_testkit::stand_in"
    written = 'fn f() {\n    std::fs::write(&p, "#!/bin/sh\\nexit 0\\n").unwrap();\n    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();\n}\n'
    created = "fn f() {\n    let mut file = File::create(p.clone()).unwrap();\n    file.write_all(text).unwrap();\n    fs::set_permissions(p, fs::Permissions::from_mode(0o700)).unwrap();\n}\n"
    by_a_helper = 'fn f() {\n    dir.write(name, "#!/bin/sh\\ntouch mark\\n");\n    let program = dir.path().join(name);\n    std::fs::set_permissions(&program, Permissions::from_mode(0o500)).unwrap();\n}\n'
    opened = "fn f() {\n    let mut f = fs::OpenOptions::new().write(true).create_new(true).mode(0o700).open(&bin).unwrap();\n}\n"
    copied = 'fn f() {\n    std::fs::copy("/usr/bin/true", &path).unwrap();\n}\n'
    assert programs_written_by_a_test({"a_tests.rs": written}) == [made.format(path="a_tests.rs", n=3)]
    assert programs_written_by_a_test({"x/tests/contract.rs": created}) == [made.format(path="x/tests/contract.rs", n=4)]
    assert programs_written_by_a_test({"b_tests.rs": by_a_helper}) == [made.format(path="b_tests.rs", n=4)]
    assert programs_written_by_a_test({"c_tests.rs": opened}) == ["c_tests.rs:2 opens a file to write it as a program: use lico_testkit::stand_in"]
    assert programs_written_by_a_test({"test_support.rs": copied}) == ["test_support.rs:2 copies a file itself: a copy of a program is a program, use lico_testkit::copied"]
    # the tests at the end of a source are test code, what is above them is not
    assert programs_written_by_a_test({"d.rs": copied + "\n#[cfg(test)]\nmod tests {\n" + written + "}\n"}) == [made.format(path="d.rs", n=9)]
    assert programs_written_by_a_test({"e.rs": written + copied + opened}) == []
    # the helper, a mode given to what the helper wrote, the mode of a folder or of a file that is only read, another path, a comment, a write far above
    helper = 'fn f() {\n    lico_testkit::stand_in(&p, "#!/bin/sh\\nexit 0\\n");\n    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();\n    lico_testkit::copied(&p, &q);\n}\n'
    modes = "fn f() {\n    std::fs::create_dir_all(&at).unwrap();\n    std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o700)).unwrap();\n    std::fs::write(&note, text).unwrap();\n    std::fs::set_permissions(&note, std::fs::Permissions::from_mode(0o640)).unwrap();\n    std::fs::write(&other, text).unwrap();\n    std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o700)).unwrap();\n    // std::fs::copy(a, b)\n}\n"
    far = written.replace("unwrap();\n    std::fs::set_permissions", "unwrap();\n" + "    let _ = 1;\n" * NEAR + "    std::fs::set_permissions")
    assert programs_written_by_a_test({"f_tests.rs": helper, "g_tests.rs": modes, "h_tests.rs": far}) == []


# ---- a record of a solid file is of the tree as it is (M30-P13) -----------------------------------------
#
# `tests/solid.toml` says which source files of the components are held by the tests of their own component, and the selection leaves the tests of the
# users of a component out of a change inside such a file. A record is the hash of the file and of the test code of its component when every small
# change of the file was noticed. A commit that changes the file, or the tests of its component, and leaves the record as it was would keep a line
# in the tree that says something nobody measured: the next change of the file would then have to find that out. So no commit holds such a record.
# The rule's own test, on small trees, is in tests/test_selection_solid.py.
#

def test_every_record_of_a_solid_file_is_of_the_file_and_of_the_tests_as_they_are():
    old = solid.stale(testmap.REPO)
    assert old == [], "measure them again (`python -m lico_measure.solid again`), which takes away those that no longer hold: " + "; ".join(f"{path}: {why}" for path, why in old)


# The records of the tree are looked over here too (moved from tests/test_selection_solid.py in M30-P19): a change of the records runs this file, which takes
# seconds, and not the tests of the tool, which build and run a made crate in the cage (20 s) and are due when the tool changes.

def test_the_records_of_the_tree_name_tracked_sources_of_components_once_and_in_order():
    found = list(solid.records().values())
    tracked = set(testmap.tracked())
    names = [r["file"] for r in found]
    assert names == sorted(set(names)), "one record a file, in order (the measure writes them so)"
    assert len(names) == 77, ("the number of solid files is written here so that a record cannot come or go unseen: a file that was made solid raises "
                              f"it, a file whose record was dropped lowers it, and either is said in the commit that changes this line (now {len(names)})")
    for r in found:
        assert r["file"] in tracked and solid.component_of(r["file"]) and not solid.TEST_FILE.search(r["file"]), r["file"]
        assert re.fullmatch(r"[0-9a-f]{64}", r["source"]) and re.fullmatch(r"[0-9a-f]{64}", r["tests"]) and r["changes"] >= 1, r

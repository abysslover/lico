"""M28-P09-S4: a file that passed has its receipt when it finishes, not when the whole run ends. A run that is killed (the 300 s of the commit hook) used to leave nothing, and the next run
started from nothing. The rule "a run a guard refuses leaves nothing the next run can skip" stays (its test is in test_selection.py and is not changed): such a run takes back what it gave
and puts back what was there before it. What is tried here is `suite.run` with small programs for test files; no test of the product is run."""

import argparse
import json
import sys
import time

import pytest

from lico_measure import receipts, suite, testmap

PASSES = "def test_small():\n    assert True\n"
SLOW = "import time\n\ndef test_slow():\n    time.sleep(1.5)\n"


@pytest.fixture
def bench(tmp_path, monkeypatch, capsys):
    monkeypatch.setattr(suite, "ensure_build", lambda files: ("build: skipped (test)", 0.0))
    monkeypatch.setattr(suite, "LOGS", tmp_path / "logs")
    monkeypatch.setattr(receipts, "DIRECTORY", tmp_path / "receipts")
    (tmp_path / "pytest.ini").write_text("[pytest]\n")      # the small test files have a root of their own: without it pytest lists every folder above them (6 s a job under a temporary folder of 39,310 entries)
    monkeypatch.setenv("LICO_JOB_TMP", str(tmp_path / "jobs"))
    monkeypatch.setattr(testmap, "changed", lambda base=None, root=None: [])      # a run with receipts asks what the working tree changed: here nothing, whatever the real tree holds

    class Bench:
        table = suite.budget()

        def file(self, name, text):
            (tmp_path / name).write_text(text)
            return str(tmp_path / name)

        def run(self, *files, cold=False, tight=False, memory=None):
            """Runs the files in the order given on one worker; `tight` makes every test over 1 s a test over its budget, `memory` is the bound of the run's memory in MiB.
            Returns (exit code, the files a receipt skipped)."""
            table = dict(self.table, default_s=1.0, allow=[]) if tight else self.table
            monkeypatch.setattr(suite, "budget", lambda root=None: dict(table, peak_rss_mib=memory) if memory else table)
            code = suite.run(argparse.Namespace(changed=None, paths=list(files), receipts=True, cold=cold, workers=1, ledger=None))
            return code, [line[len("skipped (receipt) "):] for line in capsys.readouterr().out.splitlines() if line.startswith("skipped (receipt) ")]

    return Bench()


def looks_for(path, there):
    return f"import pathlib\n\ndef test_looks():\n    assert pathlib.Path({str(path)!r}).exists() is {there}\n"


def test_the_receipt_of_a_file_that_passed_is_there_while_the_next_file_still_runs(bench):
    first = bench.file("test_first.py", PASSES)
    second = bench.file("test_second.py", looks_for(receipts.path_of(first), True))      # what a run killed at this moment would leave behind
    assert bench.run(first, second) == (0, [])
    assert bench.run(first, second) == (0, [first, second]), "and the receipts of a green run are the ones it gave on the way"


def test_a_changed_file_nobody_declared_makes_a_run_of_named_files_skip_nothing_and_say_why(bench, monkeypatch, capsys):
    # M28-P10: the chunks of a commit chain name their files; a new file the map did not list was skipped over by receipt there and refused by the commit hook
    first = bench.file("test_first.py", PASSES)
    assert bench.run(first) == (0, [])
    assert bench.run(first) == (0, [first])
    monkeypatch.setattr(testmap, "changed", lambda base=None, root=None: ["a_file_nobody_declared.xyz"])
    code = suite.run(argparse.Namespace(changed=None, paths=[first], receipts=True, cold=False, workers=1, ledger=None))
    said = capsys.readouterr().out
    assert code == 0 and not [line for line in said.splitlines() if line.startswith("skipped (receipt) ")] and "1 passed; 0 skipped (receipt)" in said and "default-deny" in said, said
    monkeypatch.setattr(testmap, "changed", lambda base=None, root=None: [])
    assert bench.run(first) == (0, [first]), "the working tree is as the map says again: the receipt counts"


def test_a_file_with_a_test_over_its_budget_gets_no_receipt_even_for_a_moment(bench):
    slow = bench.file("test_slow.py", SLOW)
    after = bench.file("test_after.py", looks_for(receipts.path_of(slow), False))
    assert bench.run(slow, after, tight=True) == (3, []), "the file passed (the second file saw no receipt of it) and the guard refused the run"
    assert not receipts.path_of(slow).exists() and not receipts.path_of(after).exists(), "and the receipt the second file got when it passed was taken back"
    assert bench.run(slow) == (0, []), "nothing was left to skip: the file runs again, and within the usual budget it passes"


def test_every_run_leaves_a_summary_of_what_it_took_what_was_slow_and_why_it_was_refused(bench, tmp_path):
    first, slow = bench.file("test_first.py", PASSES), bench.file("test_slow.py", SLOW)
    broken = bench.file("test_broken.py", "def test_broken():\n    assert False\n")

    def said():
        found = sorted((tmp_path / "logs").glob("*/summary.json"), key=lambda path: path.stat().st_mtime_ns)
        return json.loads(found[-1].read_text())

    assert bench.run(first, slow, tight=True) == (3, [])
    told = said()
    assert told["exit_code"] == 3 and len(told["guards"]) == 1 and "over their budget" in told["guards"][0] and told["workers"] == 1 and told["tests"] == 2
    assert [row["nodeid"].split("::")[1] for row in told["slowest_tests"]] == ["test_slow", "test_small"] and told["slowest_tests"][0]["wall_s"] >= 1.5
    assert told["total_s"] >= 1.5 and told["peak_rss_mib"] > 0 and len(told["load_1min"]) == 2 and told["skipped_by_receipt"] == 0
    assert bench.run(first) == (0, [])
    assert bench.run(first, broken) == (1, [first])
    told = said()
    assert told["exit_code"] == 1 and told["skipped_by_receipt"] == 1 and told["guards"] == [] and [(job["name"], job["passed"]) for job in told["jobs"]] == [(broken, False)]


def test_a_run_that_is_already_over_the_memory_bound_gives_no_receipt_even_for_a_moment(bench):
    first = bench.file("test_first.py", PASSES)
    after = bench.file("test_after.py", looks_for(receipts.path_of(first), False))
    assert bench.run(first, after, memory=1) == (3, []), "every run is over a bound of 1 MiB: both files passed, the second saw no receipt of the first, the guard refused the run"
    assert not receipts.path_of(first).exists() and not receipts.path_of(after).exists()


def test_a_run_a_guard_refuses_takes_back_what_it_gave_and_puts_back_what_was_there(bench):
    first, slow = bench.file("test_first.py", PASSES), bench.file("test_slow.py", SLOW)
    assert bench.run(first, slow, tight=True) == (3, [])                                # the first file got its receipt when it passed; the slow file then broke the budget
    assert not receipts.path_of(first).exists(), "the refused run took back the receipt it gave"
    assert bench.run(first) == (0, [])
    kept = receipts.path_of(first).read_text()
    assert bench.run(first, slow, cold=True, tight=True) == (3, []), "a cold run runs the file although it has a receipt, and is refused"
    assert receipts.path_of(first).read_text() == kept, "the receipt of the green run before it is put back as it was"
    assert bench.run(first) == (0, [first])
    receipts.forget(first)                                                              # the file failed the last time it ran
    assert bench.run(first, slow, tight=True) == (3, [])
    assert first in receipts.failed() and not receipts.path_of(first).exists(), "and a file that was failing stays so after a refused run in which it passed"


def test_the_receipt_of_the_unit_tests_is_theirs_and_not_that_of_a_job_that_ended_before_them(tmp_path, bench, monkeypatch):
    # the unit tests fail after a component's own tests have passed: the run took "the first job without a ledger that ended" for the unit tests and recorded a receipt for them
    def job(name, program, out):
        made = suite.Job(name, [sys.executable, "-c", program], tmp_path, {})
        made.log = out / (name.replace(" ", "_") + ".log")
        return made

    monkeypatch.setattr(testmap, "changed", lambda base=None: ["a_changed_file"])
    monkeypatch.setattr(testmap, "select", lambda paths, files=None: testmap.Selection(cargo={"some::"}, components={"lico-some"}))
    monkeypatch.setattr(suite, "ensure_cargo_test_build", lambda: 0.0)
    monkeypatch.setattr(suite, "cargo_job", lambda filters, out, package=None: job("cargo test", "import time; time.sleep(1.0); raise SystemExit(1)", out))
    monkeypatch.setattr(suite, "component_job", lambda name, out: job(f"component {name}", "pass", out))
    monkeypatch.setattr(suite, "verify_job", lambda out: job("verify", "pass", out))
    asked = argparse.Namespace(changed="", paths=[], receipts=True, cold=False, workers=3, ledger=None)
    began = time.monotonic()
    assert suite.run(asked) == 1, "the unit tests failed"
    assert time.monotonic() - began < 30
    assert not receipts.path_of("cargo_host").exists() and "cargo_host" in receipts.failed(), "no receipt for unit tests that failed, whatever ended before them"


def _git(root, *args):
    import subprocess
    done = subprocess.run(["git", "-C", str(root), "-c", "user.name=t", "-c", "user.email=t@example.invalid", *args], capture_output=True, text=True)
    assert done.returncode == 0, done.stderr
    return done.stdout


def test_git_index_digests_tracks_clean_files_and_invalidates_every_change_form(tmp_path):
    from lico_measure import pygraph

    # Non-git directory returns empty map so callers fall back to sha256 digest().
    plain = tmp_path / "plain"
    plain.mkdir()
    (plain / "a.txt").write_text("hello\n")
    assert receipts.git_index_digests(["a.txt"], root=plain) == {}

    repo = tmp_path / "repo"
    repo.mkdir()
    _git(repo, "init", "-q")
    (repo / "a.txt").write_text("aaaa\n")
    (repo / "b.txt").write_text("bbbb\n")
    (repo / "c.txt").write_text("cccc\n")
    (repo / "d.txt").write_text("dddd\n")
    _git(repo, "add", ".")
    _git(repo, "commit", "-q", "-m", "base")

    clean = receipts.git_index_digests(["a.txt", "b.txt", "c.txt", "d.txt"], root=repo)
    assert set(clean) == {"a.txt", "b.txt", "c.txt", "d.txt"}
    assert all(v.startswith("git:") and len(v) == 44 for v in clean.values())

    # Same-second, same-size unstaged edit must be excluded (racy-clean safe).
    (repo / "a.txt").write_text("zzzz\n")
    after_edit = receipts.git_index_digests(["a.txt", "b.txt", "c.txt", "d.txt"], root=repo)
    assert "a.txt" not in after_edit and after_edit["b.txt"] == clean["b.txt"]

    # Staged edit changes the blob digest.
    _git(repo, "add", "a.txt")
    after_stage = receipts.git_index_digests(["a.txt", "b.txt"], root=repo)
    assert "a.txt" in after_stage and after_stage["a.txt"] != clean["a.txt"]

    # Deleted file is excluded.
    (repo / "b.txt").unlink()
    assert "b.txt" not in receipts.git_index_digests(["b.txt"], root=repo)

    # Untracked file is excluded.
    (repo / "new.txt").write_text("new\n")
    assert "new.txt" not in receipts.git_index_digests(["new.txt"], root=repo)

    # assume-unchanged file is excluded (tag 'h', not 'H').
    _git(repo, "update-index", "--assume-unchanged", "c.txt")
    assert "c.txt" not in receipts.git_index_digests(["c.txt"], root=repo)

    # skip-worktree file is excluded (tag 'S', not 'H').
    _git(repo, "update-index", "--skip-worktree", "d.txt")
    assert "d.txt" not in receipts.git_index_digests(["d.txt"], root=repo)

    # Symlink replacement (typechange) is excluded.
    (repo / "e.txt").write_text("eeee\n")
    _git(repo, "add", "e.txt")
    (repo / "e.txt").unlink()
    (repo / "e.txt").symlink_to("a.txt")
    assert "e.txt" not in receipts.git_index_digests(["e.txt"], root=repo)

    # Unmerged conflict (stage != 0) is excluded.
    (repo / "e.txt").unlink()
    _git(repo, "rm", "--cached", "-f", "e.txt")
    _git(repo, "checkout", "-q", "-b", "branch")
    (repo / "f.txt").write_text("one\n")
    _git(repo, "add", "f.txt")
    _git(repo, "commit", "-q", "-m", "one")
    _git(repo, "checkout", "-q", "-")
    (repo / "f.txt").write_text("two\n")
    _git(repo, "add", "f.txt")
    _git(repo, "commit", "-q", "-m", "two")
    import subprocess
    subprocess.run(["git", "-C", str(repo), "merge", "branch"], capture_output=True)
    assert "f.txt" not in receipts.git_index_digests(["f.txt"], root=repo)

    # Statement-only AST walker finds imports inside match/try/if/class/def and ignores unused modules in python_deps.
    py_repo = tmp_path / "py"
    for rel, text in {
        "tests/test_entry.py": (
            "def f(x):\n"
            "    match x:\n"
            "        case 1:\n"
            "            from lico_measure import m1\n"
            "        case _:\n"
            "            try:\n"
            "                if x:\n"
            "                    import lico_measure.m2\n"
            "            except Exception:\n"
            "                pass\n"
        ),
        "src/lico_measure/__init__.py": "",
        "src/lico_measure/m1.py": "from . import m3\n",
        "src/lico_measure/m2.py": "",
        "src/lico_measure/m3.py": "",
        "src/lico_measure/unrelated.py": "def broken(:\n",
    }.items():
        p = py_repo / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text)
    files = ["tests/test_entry.py", "src/lico_measure/__init__.py", "src/lico_measure/m1.py",
             "src/lico_measure/m2.py", "src/lico_measure/m3.py", "src/lico_measure/unrelated.py"]
    full = pygraph.python_graph(files, root=py_repo)
    lazy = pygraph.python_deps(["tests/test_entry.py"], files, root=py_repo)
    assert "src/lico_measure/unrelated.py" not in lazy
    assert receipts.reach(lazy, "tests/test_entry.py") == receipts.reach(full, "tests/test_entry.py")
    assert {"src/lico_measure/m1.py", "src/lico_measure/m2.py", "src/lico_measure/m3.py"} <= receipts.reach(lazy, "tests/test_entry.py")


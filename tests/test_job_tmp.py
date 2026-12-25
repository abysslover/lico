"""M25-P28e-S4b: a job of the suite (a file of Python tests, the Rust unit tests) gets a temporary folder of its own that is removed when the job ends. Tests make scratch folders in the temp folder and
not all of them remove theirs: `gui/archive_tests.rs` left a sparse file of 9 GiB in each of 614 folders of /tmp (6.5 TiB of apparent size) before this. What is tried here is the rule of `suite.execute`,
with small programs for jobs; no test of the product is run."""

import argparse
import os
import stat
import sys

from lico_measure import receipts, suite

LEAVE = "import os, pathlib; t = pathlib.Path(os.getenv('TMPDIR')); (t / 'deep').mkdir(); (t / 'deep' / 'f').write_text('x'); (t / 'deep').chmod(0o500); print(t)"


def run_job(tmp_path, program):
    job = suite.Job("probe", [sys.executable, "-c", program], tmp_path, {})
    job.log = tmp_path / "probe.log"
    suite.execute(job, 1, {"PATH": os.getenv("PATH", ""), "TMPDIR": str(tmp_path / "base")})
    return job, (tmp_path / "probe.log").read_text().strip()


def test_a_job_gets_a_temporary_folder_of_its_own_that_is_gone_when_it_ends_even_with_a_read_only_folder_in_it(tmp_path):
    (tmp_path / "base").mkdir()
    job, seen = run_job(tmp_path, LEAVE)
    assert job.rc == 0
    assert seen.startswith(str(tmp_path / "base" / "lico-job-")), seen
    assert not os.path.exists(seen), "the folder and what the job left in it are removed"
    assert os.listdir(tmp_path / "base") == [], "nothing else is left in the folder the job was started from"


def test_the_folder_is_removed_when_the_job_fails_and_two_jobs_do_not_share_one(tmp_path):
    (tmp_path / "base").mkdir()
    failed, first = run_job(tmp_path, LEAVE + "; raise SystemExit(3)")
    assert failed.rc == 3 and os.listdir(tmp_path / "base") == []
    _, second = run_job(tmp_path, LEAVE)
    assert first != second, "each job is given a name of its own"
    assert os.listdir(tmp_path / "base") == []


def test_the_remover_takes_out_a_tree_whose_folders_cannot_be_written(tmp_path):
    root = tmp_path / "t"
    (root / "a" / "b").mkdir(parents=True)
    (root / "a" / "b" / "f").write_text("x")
    for folder in (root / "a" / "b", root / "a"):
        folder.chmod(stat.S_IRUSR | stat.S_IXUSR)
    suite.remove_tree(root)
    assert not root.exists()


# --- where the folders are made (M28-P09-S2, OD-225 A) ----------------------------------------------------------

def test_the_place_of_the_job_folders_is_said_by_the_environment_then_by_the_machines_file_then_by_tmpdir(tmp_path):
    settings = tmp_path / "gate.toml"
    assert suite.job_tmp_root({"TMPDIR": "/t"}, settings) == ("/t", "TMPDIR"), "no file: as it always was"
    assert suite.job_tmp_root({}, settings) == ("/tmp", "TMPDIR")
    settings.write_text('job_tmp = "/fast/jobs"\n')
    assert suite.job_tmp_root({"TMPDIR": "/t"}, settings) == ("/fast/jobs", "private/gate.toml"), "the file of the machine wins over the session's TMPDIR"
    assert suite.job_tmp_root({"TMPDIR": "/t", "LICO_JOB_TMP": "/e"}, settings) == ("/e", "LICO_JOB_TMP"), "the environment wins over the file"
    settings.write_text('other = 1\n')
    assert suite.job_tmp_root({"TMPDIR": "/t"}, settings) == ("/t", "TMPDIR"), "a file that does not say it changes nothing"


def test_the_kind_of_disk_is_read_from_the_kernel_for_a_disk_and_for_a_partition_and_is_unknown_otherwise(tmp_path):
    device = os.stat(tmp_path).st_dev
    name = f"{os.major(device)}:{os.minor(device)}"
    for turning, word in ((True, "1"), (False, "0")):
        blocks = tmp_path / f"sys{word}"
        (blocks / "devices" / "sda" / "sda1").mkdir(parents=True)
        (blocks / "devices" / "sda" / "queue").mkdir()
        (blocks / "devices" / "sda" / "queue" / "rotational").write_text(word + "\n")
        (blocks / name).symlink_to(blocks / "devices" / "sda" / "sda1")           # a partition: the queue is its disk's
        assert suite.disk_turns(tmp_path, blocks) is turning
        (blocks / name).unlink()
        (blocks / name).symlink_to(blocks / "devices" / "sda")                    # a whole disk
        assert suite.disk_turns(tmp_path, blocks) is turning
    assert suite.disk_turns(tmp_path, tmp_path / "nothing") is None, "the kernel does not say"
    assert suite.disk_turns(tmp_path / "absent", tmp_path / "sys1") is None, "a folder that is not there"


def test_the_line_of_a_run_says_a_rotational_disk_and_a_long_root_in_words():
    slow = suite.job_tmp_line("/d/t", "TMPDIR", True)
    assert slow.startswith("job temporary folders: /d/t (TMPDIR; a rotational disk") and "private/gate.toml" in slow and "characters" not in slow
    assert suite.job_tmp_line("/f/j", "private/gate.toml", False) == "job temporary folders: /f/j (private/gate.toml; not a rotational disk)"
    long = "/" + "a" * suite.JOB_TMP_LONG
    assert f"{len(long)} characters, over {suite.JOB_TMP_LONG}" in suite.job_tmp_line(long, "LICO_JOB_TMP", None) and "not known" in suite.job_tmp_line(long, "LICO_JOB_TMP", None)
    assert "characters" not in suite.job_tmp_line(long[:-1], "LICO_JOB_TMP", None), "exactly the bound is not long"


PROBE = "import os\n\ndef test_small():\n    here = os.getenv('TMPDIR')\n    assert here.startswith(ROOT + '/lico-job-'), here\n"


def test_a_run_makes_the_folders_of_its_jobs_where_it_was_told_says_so_and_stops_when_it_cannot(tmp_path, monkeypatch, capsys):
    monkeypatch.setattr(suite, "ensure_build", lambda files: ("build: skipped (test)", 0.0))
    monkeypatch.setattr(suite, "LOGS", tmp_path / "logs")
    monkeypatch.setattr(receipts, "DIRECTORY", tmp_path / "receipts")
    root = tmp_path / "fast" / "jobs"
    monkeypatch.setenv("LICO_JOB_TMP", str(root))
    monkeypatch.setenv("TMPDIR", str(tmp_path / "elsewhere"))
    (tmp_path / "pytest.ini").write_text("[pytest]\n")      # a root of its own: pytest does not list the folders above it
    small = tmp_path / "test_small.py"
    small.write_text(f"ROOT = {str(root)!r}\n" + PROBE)
    asked = argparse.Namespace(changed=None, paths=[str(small)], receipts=False, cold=False, workers=1, ledger=None)
    assert suite.run(asked) == 0, capsys.readouterr().out
    assert f"job temporary folders: {root} (LICO_JOB_TMP; " in capsys.readouterr().out
    assert os.listdir(root) == [] and not (tmp_path / "elsewhere").exists(), "made, used, emptied; the session's TMPDIR is not touched"
    (tmp_path / "file").write_text("x")
    monkeypatch.setenv("LICO_JOB_TMP", str(tmp_path / "file" / "jobs"))
    assert suite.run(asked) == 2, "a folder that cannot be made stops the run: it does not go on somewhere else"
    assert "cannot be made" in capsys.readouterr().out


# --- a build that warns is refused (M28-P09-S5) -----------------------------------------------------------------

WARNS = ("   Compiling lico-host v0.9.70\nwarning: function `encode_target` is never used\n   --> src/host/hostd/src/create.rs:107:4\n    |\n"
         "warning: `lico-host` (lib) generated 1 warning\n    Finished `release` profile [optimized] target(s) in 0.25s\n")
CLEAN = "   Compiling lico-host v0.9.70\n    Finished `release` profile [optimized] target(s) in 0.25s\n"


def test_a_build_that_prints_a_warning_about_the_code_is_refused_and_the_line_that_counts_them_is_not_one(tmp_path, monkeypatch):
    said = argparse.Namespace(returncode=0, stderr=WARNS)
    try:
        suite.refuse_warnings(said, "the build")
        raise AssertionError("a warning was let through")
    except SystemExit as stop:
        assert "the build printed 1 warning(s) and none is allowed" in str(stop) and "encode_target" in str(stop) and "generated" not in str(stop)
    suite.refuse_warnings(argparse.Namespace(returncode=0, stderr=CLEAN), "the build")
    # the two builds of a run go through it: the program (no stamp is written for a build that warned, so the next run builds and says it again) and the unit tests
    builds = []
    monkeypatch.setattr(suite, "_lld_rustflags", lambda flags="", env=None: flags)       # which linker there is is asked of rustc, and that is no build (M30-P25)
    monkeypatch.setattr(suite.subprocess, "run", lambda argv, **kw: builds.append(argv) or said)
    monkeypatch.setattr(receipts, "build_root", lambda: tmp_path)
    (tmp_path / "host_hostd" / "release").mkdir(parents=True)
    for build in (lambda: suite.ensure_build(["README.md"]), suite.ensure_cargo_test_build):
        try:
            build()
            raise AssertionError("a build that warned was accepted")
        except SystemExit as stop:
            assert "none is allowed" in str(stop)
    assert [argv[:2] for argv in builds] == [["cargo", "build"], ["cargo", "test"]] and not (tmp_path / "host_hostd" / "release" / ".tree").exists()

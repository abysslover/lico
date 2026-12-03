"""M25-P28e-S4b: a job of the suite (a file of Python tests, the Rust unit tests) gets a temporary folder of its own that is removed when the job ends. Tests make scratch folders in the temp folder and
not all of them remove theirs: `gui/archive_tests.rs` left a sparse file of 9 GiB in each of 614 folders of /tmp (6.5 TiB of apparent size) before this. What is tried here is the rule of `suite.execute`,
with small programs for jobs; no test of the product is run."""

import os
import stat
import sys

from lico_measure import suite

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

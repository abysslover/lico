"""M25-P29: `lico archive` through the real executable (class L3, a private home, no host and no window). What the unit and contract tests of the component `lico-archive` prove about the rules of a pass is not repeated; here the
command line is: where the folder is set and who may read it, the exit codes, what a pass prints (counts and sizes, never a name or a word of a conversation), that a source is never written to, and
that what a program removed stays in the archive. The real conversations of the person are not used: the home is a private folder."""

import os
import stat
import subprocess
import time
from pathlib import Path

import pytest

from lico_measure.p02 import HOSTD_DIR
from lico_measure.rig import private_dir

EXE = HOSTD_DIR / "lico"
SECRET = "SECRET-WORDS-OF-A-CONVERSATION"


def lico(home, *args):
    env = {"PATH": "/usr/bin:/bin", "LANG": "C.UTF-8", "HOME": str(home), "XDG_CONFIG_HOME": str(home / "config")}
    # umask 0: whatever a file or folder of the archive is not readable by, it is the program's own mode that says so, not a strict umask of the test's
    done = subprocess.run([str(EXE), "archive", *args], env=env, capture_output=True, text=True, timeout=60, umask=0)
    return done.returncode, done.stdout, done.stderr


def home_with_a_conversation(directory):
    home = Path(directory) / "home"
    transcript = home / ".claude" / "projects" / "-proj" / "abc.jsonl"
    transcript.parent.mkdir(parents=True)
    transcript.write_text(f'{{"text":"{SECRET}"}}\n', encoding="utf-8")
    (home / ".codex" / "sessions" / "2026" / "11" / "28").mkdir(parents=True)
    (home / ".codex" / "sessions" / "2026" / "11" / "28" / "rollout-1.jsonl").write_text('{"c":1}\n', encoding="utf-8")
    return home, transcript


def mode(path):
    return stat.S_IMODE(os.stat(path).st_mode)


def test_without_a_folder_nothing_is_copied_and_the_command_says_how_to_set_one():
    with private_dir() as directory:
        home, _ = home_with_a_conversation(directory)
        code, out, err = lico(home, "--once")
        assert (code, out) == (2, "")
        assert "--set-dir" in err
        assert not (home / "config").exists(), "a command that was refused leaves nothing behind"


def test_the_folder_is_set_once_owner_only_and_a_pass_copies_what_the_programs_keep_and_tells_only_counts():
    with private_dir() as directory:
        home, transcript = home_with_a_conversation(directory)
        folder = Path(directory) / "archive"
        before = transcript.read_bytes(), transcript.stat().st_mtime_ns
        code, out, err = lico(home, "--set-dir", str(folder))
        assert (code, err) == (0, ""), out
        assert mode(folder) == 0o700 and mode(home / "config" / "lico" / "archive.json") == 0o600
        code, out, err = lico(home, "--once", "--quiet", "0", "--min-free", "0")
        assert (code, err) == (0, ""), out
        assert "claude: 1 files" in out and "codex: 1 files" in out and out.rstrip().endswith("pass done"), out
        assert SECRET not in out and "abc.jsonl" not in out, "a pass tells counts and sizes, never a name or a word of a conversation"
        copy = folder / "claude" / "main" / "projects" / "-proj" / "abc.jsonl"
        assert copy.read_bytes() == transcript.read_bytes() and mode(copy) == 0o600
        assert (transcript.read_bytes(), transcript.stat().st_mtime_ns) == before, "a source is never written to"
        assert mode(folder / "manifest.jsonl") == 0o600 and mode(folder / "last_pass.txt") == 0o600 and "last pass" in lico(home, "--status")[1]
        everything = [folder, *folder.rglob("*"), home / "config", *(home / "config").rglob("*")]
        open_to_others = [str(p.relative_to(directory)) for p in everything if mode(p) & 0o077]
        assert open_to_others == [], f"nothing of the archive or of its setting has a permission for the group or others, even under umask 0: {open_to_others}"
        status = lico(home, "--status")[1]
        assert "claude: 1 files" in status and SECRET not in status and "abc.jsonl" not in status, status


def test_a_second_pass_changes_nothing_and_what_a_program_removed_stays_in_the_archive():
    with private_dir() as directory:
        home, transcript = home_with_a_conversation(directory)
        folder = Path(directory) / "archive"
        lico(home, "--set-dir", str(folder))
        lico(home, "--once", "--quiet", "0", "--min-free", "0")
        manifest = (folder / "manifest.jsonl").read_bytes()
        code, out, _ = lico(home, "--once", "--quiet", "0", "--min-free", "0")
        assert code == 0 and "unchanged 1" in out and "copied 0" in out, out
        assert (folder / "manifest.jsonl").read_bytes() == manifest, "a pass that found nothing new writes nothing to the manifest"
        copy = folder / "claude" / "main" / "projects" / "-proj" / "abc.jsonl"
        kept = copy.read_bytes()
        transcript.unlink()  # the program's own cleanup
        code, out, _ = lico(home, "--once", "--quiet", "0", "--min-free", "0")
        assert code == 0 and "gone 1" in out, out
        assert copy.read_bytes() == kept, "no byte that was archived is lost with the source"


def test_a_dry_run_says_what_it_would_do_and_writes_nothing():
    with private_dir() as directory:
        home, _ = home_with_a_conversation(directory)
        folder = Path(directory) / "archive"
        lico(home, "--set-dir", str(folder))
        code, out, _ = lico(home, "--once", "--dry-run", "--quiet", "0", "--min-free", "0")
        assert code == 0 and "would copy 1" in out and out.rstrip().endswith("dry run done"), out
        assert sorted(p.name for p in folder.iterdir()) == [], "nothing is written, not even a lock"


@pytest.mark.parametrize("args", [["--bogus"], ["--every"], ["--every", "soon"], ["--rate", "fast"], ["once"], ["--set-dir"]])
def test_a_bad_command_line_is_refused_with_the_usage_and_nothing_is_done(args):
    with private_dir() as directory:
        home, _ = home_with_a_conversation(directory)
        code, out, err = lico(home, *args)
        assert (code, out) == (1, "") and err.startswith("usage: lico archive"), err
        assert not (home / "config").exists()


def test_a_folder_that_is_not_an_absolute_path_is_refused():
    with private_dir() as directory:
        home, _ = home_with_a_conversation(directory)
        code, _, err = lico(home, "--set-dir", "relative/folder")
        assert code == 1 and "absolute" in err
        assert not (home / "config").exists() and not (home / "relative").exists()


def test_lico_wait_ends_when_the_thing_happens_and_uses_no_processor_time_until_then(tmp_path):
    """M31-P10: what an agent runs in the background in place of `sleep`. It needs no host, and its environment names none."""
    env = {"PATH": "/usr/bin:/bin", "HOME": str(tmp_path)}
    begin = lambda *args: subprocess.Popen([str(EXE), "wait", *args], cwd=tmp_path, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    other = subprocess.Popen(["sleep", "60"])
    waits = {"file": begin("file", "sub/result.txt"), "process": begin("process", str(other.pid))}
    try:
        time.sleep(1)
        for name, wait in waits.items():
            assert wait.poll() is None, f"{name}: nothing has happened"
            ticks = Path(f"/proc/{wait.pid}/stat").read_text(encoding="utf-8").rsplit(")", 1)[1].split()[11:13]
            assert sum(map(int, ticks)) <= 2, f"{name}: it sleeps"
        (tmp_path / "sub").mkdir()
        (tmp_path / "sub" / "result.txt").write_text("done", encoding="utf-8")
        out, err = waits["file"].communicate(timeout=10)
        assert (waits["file"].returncode, out.strip(), err) == (0, f"there: {tmp_path}/sub/result.txt", "")
        assert waits["process"].poll() is None
        other.kill()
        other.wait()
        out, _ = waits["process"].communicate(timeout=10)
        assert (waits["process"].returncode, out.strip()) == (0, f"ended: {other.pid}")
        late = subprocess.run([str(EXE), "wait", "change", "sub", "--limit", "1"], cwd=tmp_path, env=env, capture_output=True, text=True, timeout=20)
        assert late.returncode == 124
        assert subprocess.run([str(EXE), "wait", "for", "it"], cwd=tmp_path, env=env, capture_output=True, text=True, timeout=20).returncode == 1
    finally:
        for process in [other, *waits.values()]:
            if process.poll() is None:
                process.kill()
                process.wait()

"""The cage of the measure of solid files (`lico_measure.cage`, M30-P13): a program built from a source that was changed on purpose writes only where it
was told to, signals only what was started inside, and ends with its time. Each test runs a small program in a real cage and looks at the machine after."""
import os
import signal
import subprocess
import sys
import time
from pathlib import Path

from lico_measure import cage

CAGE = [sys.executable, "-B", str(Path(cage.__file__))]


def caged(program, tmp_path, limit=20, write=True, env=None):
    """(how the cage ended, what was printed) of a Python program run in a cage that may write under `tmp_path/in`."""
    (tmp_path / "in").mkdir(exist_ok=True)
    done = subprocess.run([*CAGE, *(["--write", str(tmp_path / "in")] if write else []), "--limit", str(limit), "--", sys.executable, "-B", "-c", program],
                          capture_output=True, text=True, timeout=60, cwd=tmp_path, env=env)
    return done.returncode, done.stdout + done.stderr


def a_sleeper():
    """A process outside every cage, in a group of its own."""
    return subprocess.Popen(["sleep", "60"], start_new_session=True)


def alive(pid):
    try:
        with open(f"/proc/{pid}/stat") as f:
            return f.read().rsplit(")", 1)[1].split()[0] not in ("Z", "X")
    except OSError:
        return False


def test_a_program_in_the_cage_writes_under_the_folders_it_was_given_and_nowhere_else(tmp_path):
    (tmp_path / "out").mkdir()
    (tmp_path / "out" / "kept.txt").write_text("kept")
    code, said = caged("""
import os, shutil
open("in/made.txt", "w").write("made")
os.mkdir("in/sub"); os.rename("in/made.txt", "in/sub/moved.txt")
print("read:", open("out/kept.txt").read())
for what, call in [("write", lambda: open("out/new.txt", "w")), ("append", lambda: open("out/kept.txt", "a")), ("remove", lambda: os.remove("out/kept.txt")),
                   ("folder", lambda: os.mkdir("out/sub")), ("tree", lambda: shutil.rmtree("out")), ("move in", lambda: os.rename("out/kept.txt", "in/taken.txt")),
                   ("move out", lambda: os.rename("in/sub/moved.txt", "out/moved.txt")), ("beside", lambda: open("beside.txt", "w"))]:
    try:
        call()
        print("DONE:", what)
    except OSError as e:
        print("refused:", what, e.errno)
open("/dev/null", "w").write("x")
""", tmp_path)
    assert code == 0 and "read: kept" in said and "DONE" not in said and said.count("refused:") == 8, said
    assert (tmp_path / "in" / "sub" / "moved.txt").read_text() == "made" and (tmp_path / "out" / "kept.txt").read_text() == "kept"
    assert sorted(p.name for p in (tmp_path / "out").iterdir()) == ["kept.txt"] and sorted(p.name for p in tmp_path.iterdir()) == ["in", "out"]

    code, said = caged("open('in/x', 'w')", tmp_path, write=False)
    assert code == 1 and "PermissionError" in said, "with no folder given, nothing is written"


def test_a_signal_from_the_cage_reaches_only_what_was_started_inside(tmp_path):
    # No program of this file sends a signal to all (`-1`), not even to see it refused: were the cage broken, the test would end every process of the
    # person. That call is held by the test of the one who answers, below, which sends nothing.
    outside = a_sleeper()
    try:
        code, said = caged(f"""
import ctypes, os, signal, struct, subprocess, resource
there, me = {outside.pid}, os.getpid()
libc = ctypes.CDLL(None, use_errno=True)
def raw(number, *args):                                          # the calls Python has no name for: to a thread, and with a value
    if libc.syscall(ctypes.c_long(number), *[ctypes.c_long(a) if isinstance(a, int) else a for a in args]) != 0:
        raise OSError(ctypes.get_errno(), "refused")
info = ctypes.create_string_buffer(128)
struct.pack_into("iii", info, 0, signal.SIGTERM, 0, -1)
ways = [("kill", lambda: os.kill(there, signal.SIGTERM)), ("group", lambda: os.killpg(there, signal.SIGTERM)),
        ("pidfd", lambda: signal.pidfd_send_signal(os.pidfd_open(there), signal.SIGTERM)), ("keeper", lambda: os.kill(os.getppid(), signal.SIGTERM)),
        ("limit", lambda: resource.prlimit(there, resource.RLIMIT_CPU, (1, 1))), ("by a program", lambda: subprocess.run(["kill", "-TERM", str(there)], check=True)),
        ("by a shell", lambda: subprocess.run(["sh", "-c", "kill -9 " + str(there)], check=True)),
        ("thread of a process", lambda: raw(234, there, there, signal.SIGTERM)), ("thread", lambda: raw(200, there, signal.SIGTERM)),
        ("with a value", lambda: raw(129, there, signal.SIGTERM, info)), ("thread with a value", lambda: raw(297, there, there, signal.SIGTERM, info))]
for what, call in ways:
    try:
        call()
        print("DONE:", what)
    except (OSError, subprocess.CalledProcessError) as e:
        print("refused:", what)
os.kill(there, 0); os.kill(-1, 0)
print("asked whether it is there")
mine = subprocess.Popen(["sleep", "60"], start_new_session=True)
os.killpg(mine.pid, signal.SIGTERM)
print("own group ended with", mine.wait())
mine = subprocess.Popen(["sleep", "60"])
signal.pidfd_send_signal(os.pidfd_open(mine.pid), signal.SIGKILL)
print("own child ended with", mine.wait())
resource.prlimit(0, resource.RLIMIT_NOFILE, (64, 64))
signal.signal(signal.SIGTERM, lambda *a: print("my own group heard me", flush=True))
if os.getpgid(0) != me or os.getsid(0) != me:
    raise SystemExit("the program is not the head of a group of its own: a signal to its group would leave the cage")
os.kill(0, signal.SIGTERM)
""", tmp_path)
        assert code == 0 and "DONE" not in said and said.count("refused:") == 11, said
        assert "asked whether it is there" in said and "own group ended with -15" in said and "own child ended with -9" in said and "my own group heard me" in said, said
        assert outside.poll() is None and alive(outside.pid), "the process outside the cage lives"
    finally:
        outside.kill()
        outside.wait()


def test_the_cage_ends_as_its_program_ended_and_takes_with_it_what_the_program_left_behind(tmp_path):
    assert caged("raise SystemExit(7)", tmp_path)[0] == 7
    assert caged("import os, signal; os.kill(os.getpid(), signal.SIGKILL)", tmp_path)[0] == 128 + 9
    code, said = caged("""
import os, subprocess, sys
left = subprocess.Popen([sys.executable, "-c", "import os, time; os.setsid(); print(os.getpid(), flush=True); time.sleep(60)"], stdout=subprocess.PIPE, text=True)
print("left", left.stdout.readline().strip(), flush=True)
""", tmp_path)
    left = int(said.split("left ")[1].split()[0])
    assert code == 0 and not alive(left), "a process that made a session of its own and outlived the program is ended with the cage"

    began = time.monotonic()
    code, said = caged("""
import os, subprocess, sys, time
deep = subprocess.Popen([sys.executable, "-c", "import os, time; os.setsid(); print(os.getpid(), flush=True); time.sleep(60)"], stdout=subprocess.PIPE, text=True)
print("deep", deep.stdout.readline().strip(), "top", os.getpid(), flush=True)
while True:
    pass
""", tmp_path, limit=1.5)
    took, words = time.monotonic() - began, said.split()
    assert code == cage.NO_END == 124 and 1.4 < took < 15, (code, took)                 # the numbers are what the callers of the cage read
    assert not alive(int(words[1])) and not alive(int(words[3])), "after the limit nothing started inside lives"


def test_a_cage_that_cannot_be_made_says_so_and_runs_nothing(tmp_path):
    done = subprocess.run([*CAGE, "--write", str(tmp_path / "not_there"), "--", sys.executable, "-c", "print('RAN')"], capture_output=True, text=True, timeout=60)
    assert done.returncode == cage.BROKEN == 97 and "RAN" not in done.stdout and done.stderr.startswith("cage: "), (done.returncode, done.stderr)
    done = subprocess.run([*CAGE, "--", str(tmp_path / "no_such_program")], capture_output=True, text=True, timeout=60)
    assert done.returncode == cage.BROKEN and "cage: " in done.stderr
    assert subprocess.run([*CAGE, "--limit", "1"], capture_output=True, text=True, timeout=60).returncode == 2


def test_the_one_who_answers_reads_the_call_as_the_kernel_gives_it():
    keeper, child = os.getpid(), subprocess.Popen(["sleep", "60"])
    try:
        minus = lambda n: (1 << 64) + n if n < 0 else n
        term = signal.SIGTERM
        assert cage.inside(child.pid, keeper) and not cage.inside(keeper, keeper) and not cage.inside(1, keeper) and not cage.inside(os.getppid(), keeper)
        assert not cage.inside(0, keeper) and not cage.inside(-1, keeper) and not cage.inside(4194999, keeper), "what is not there is not inside"
        deep = subprocess.run(["sh", "-c", "sleep 60 >/dev/null 2>&1 & echo $!; exec sleep 0.2"], capture_output=True, text=True)
        grandchild = int(deep.stdout)                            # its parent, the shell, is gone: it is not this process's any more
        assert not cage.inside(grandchild, keeper) and child.pid in cage._all_inside(keeper) and grandchild not in cage._all_inside(keeper)
        os.kill(grandchild, signal.SIGKILL)
        assert set(cage._all_inside(keeper)) <= {child.pid} | {int(p) for p in os.listdir("/proc") if p.isdigit() and cage._stat(int(p)) and cage._stat(int(p))[0] == keeper}, (
            "only this process's own children: the keeper ends what is inside, so one process too many here is one process of the person ended")
        assert cage.allowed("kill", child.pid, [child.pid, term, 0, 0, 0, 0], keeper)
        assert not cage.allowed("kill", child.pid, [keeper, term, 0, 0, 0, 0], keeper), "the keeper itself is not inside"
        assert not cage.allowed("kill", child.pid, [minus(-1), term, 0, 0, 0, 0], keeper) and cage.allowed("kill", child.pid, [minus(-1), 0, 0, 0, 0, 0], keeper)
        assert not cage.allowed("kill", child.pid, [minus(-1) & 0xFFFFFFFF, term, 0, 0, 0, 0], keeper), "the process is the low half of the argument"
        assert not cage.allowed("kill", child.pid, [minus(-os.getpgid(0)), term, 0, 0, 0, 0], keeper), "a group that holds a process from outside (the keeper's own)"
        assert cage.allowed("tgkill", child.pid, [child.pid, child.pid, term, 0, 0, 0], keeper) and not cage.allowed("tgkill", child.pid, [1, 1, term, 0, 0, 0], keeper)
        assert cage.allowed("tgkill", child.pid, [1, 1, 0, 0, 0, 0], keeper) and not cage.allowed("tkill", child.pid, [1, term, 0, 0, 0, 0], keeper)
        assert not cage.allowed("tkill", child.pid, [0, term, 0, 0, 0, 0], keeper) and cage.allowed("kill", child.pid, [0, term, 0, 0, 0, 0], keeper)
        assert cage.allowed("prlimit64", child.pid, [0, 7, 0, 0, 0, 0], keeper) and not cage.allowed("prlimit64", child.pid, [1, 7, 0, 0, 0, 0], keeper)
        assert not cage.allowed("pidfd_send_signal", child.pid, [999, term, 0, 0, 0, 0], keeper), "a descriptor that names no process"
    finally:
        child.kill()
        child.wait()

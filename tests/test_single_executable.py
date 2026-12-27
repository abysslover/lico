import concurrent.futures
import hashlib
import json
import os
import pty
import re
import shutil
import signal
import subprocess
import tempfile
import time
import tomllib
from pathlib import Path

import pytest

from lico_measure import notices
from lico_measure.p02 import HOSTD_DIR
from lico_measure.rig import REPO, Xvfb, private_dir, short_base

EXE = HOSTD_DIR / "lico"
ALLOWED_LIBRARIES = {"linux-vdso.so.1", "libgcc_s.so.1", "libm.so.6", "libc.so.6", "/lib64/ld-linux-x86-64.so.2"}


def alone(directory):
    """The program copied into an otherwise empty directory, and the plain environment it is run with."""
    folder = Path(directory) / "only-this"
    folder.mkdir()
    exe = folder / "lico"
    shutil.copy2(EXE, exe)
    home = Path(directory) / "home"
    for name in ("home", "state"):
        (Path(directory) / name).mkdir(mode=0o700)
    runtime = short_base("rt") / Path(directory).name[-6:]                  # a short path: a socket's path may not be longer than about 100 bytes
    runtime.mkdir(mode=0o700, parents=True, exist_ok=True)
    env = {"PATH": "/usr/bin:/bin", "LANG": "C.UTF-8", "HOME": str(home), "XDG_RUNTIME_DIR": str(runtime), "XDG_STATE_HOME": str(Path(directory) / "state")}
    return exe, env


def run(exe, env, *args, timeout=30):
    return subprocess.run([str(exe), *args], env=env, capture_output=True, text=True, timeout=timeout)


def bare_at_a_terminal(exe, env, *words):
    """What `lico` with `words` after it writes on a terminal of its own; it has ended, with 0, when this returns."""
    here, there = pty.openpty()
    try:
        done = subprocess.run([str(exe), *words], env=env, stdin=there, stdout=there, stderr=there, timeout=30)
        assert done.returncode == 0
        return os.read(here, 65536).decode()
    finally:
        os.close(here)
        os.close(there)


def windows_on(display):
    """The processes whose window is on this screen."""
    env = dict(os.environ, DISPLAY=display)
    ids = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", "Lico"], env=env, capture_output=True, text=True).stdout.split()
    pids = [subprocess.run(["xdotool", "getwindowpid", i], env=env, capture_output=True, text=True).stdout.strip() for i in ids]
    return sorted({int(pid) for pid in pids if pid})  # (none: the window went away between the two questions)


def wait_until(look, seconds=20):
    end = time.monotonic() + seconds
    while not (found := look()) and time.monotonic() < end:
        time.sleep(0.05)
    return found


def test_the_single_executable_runs_every_role_alone_in_an_empty_directory():
    with private_dir() as directory:
        exe, env = alone(directory)
        assert sorted(p.name for p in exe.parent.iterdir()) == ["lico"]
        # it needs the C library and nothing else on disk; the display libraries are loaded by name when the client starts
        libraries = {line.split()[0] for line in subprocess.run(["ldd", str(exe)], capture_output=True, text=True).stdout.splitlines()}
        assert libraries <= ALLOWED_LIBRARIES, libraries
        for form in ("version", "--version"):
            line = run(exe, env, form).stdout.strip()                       # the package version as it is, the commit it was built from, and the build id
            assert re.fullmatch(r"lico \S+ \(commit ([0-9a-f]{7,}(-dirty)?|unknown), build [0-9a-f]{16}\)", line), line
            assert line.startswith("lico 0.10.99 (commit "), line             # 0.10.99: background work lives on when a conversation goes on by itself
        # with nothing after it and no terminal (an agent, a script): the common commands, and no window; `help` has every command
        assert run(exe, dict(env, DISPLAY=":0")).stdout == run(exe, env, "-h").stdout == run(exe, env, "--help").stdout
        brief, every = run(exe, env).stdout, run(exe, env, "help").stdout
        assert brief.startswith("usage: lico") and "lico help" in brief and len(every) > 5 * len(brief) and "approval answer" in every
        text = run(exe, env, "licenses").stdout
        assert "Permission is hereby granted, free of charge" in text and "THIRD-PARTY NOTICES" in text and len(text) > 100_000   # its own and every crate's, inside the file
        status = run(exe, env, "cred", "--data-dir", str(Path(directory) / "creds"), "status")
        assert status.returncode == 3 and json.loads(status.stdout)["keyring"] == "unavailable"   # a role of the same file, and it fails closed
        # the client finds no host, starts one itself with a state directory of its own, and shows the first view
        xvfb = Xvfb()
        client = None
        try:
            display_env = dict(env, DISPLAY=xvfb.display)
            client = subprocess.Popen([str(exe), "gui"], env=display_env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
            ready = json.loads(client.stdout.readline())
            assert ready["ev"] == "ready"
            client.stdin.write("ui\n")
            client.stdin.flush()
            view = {}
            while view.get("ev") != "ui":                      # the window also prints `state` events
                view = json.loads(client.stdout.readline())
            assert view["rows"] == [] and view["header"] == "select a session"
            # the name alone, at a terminal: a second window for a person, whose terminal is free again at once; the guide for an agent there
            assert bare_at_a_terminal(exe, dict(display_env, LICO_SESSION="s1")).startswith("usage: lico")
            assert windows_on(xvfb.display) == [client.pid]
            for words in ((), ("gui",)):                       # `lico gui` says and does the same: the window's own lines are for a program that reads them, and for `--verbose` (M33-P18)
                said = bare_at_a_terminal(exe, display_env, *words)
                assert said.startswith("Opening the Lico window. ") and len(said.splitlines()) == 1, (words, said)
                second = wait_until(lambda: [p for p in windows_on(xvfb.display) if p != client.pid])
                assert len(second) == 1 and os.getsid(second[0]) == second[0], "a window apart from the terminal that asked for it"
                os.kill(second[0], signal.SIGTERM)
                assert wait_until(lambda: windows_on(xvfb.display) == [client.pid])
            here, there = pty.openpty()                        # with `--verbose` it stays in the terminal and its lines are seen
            loud = subprocess.Popen([str(exe), "gui", "--verbose"], env=display_env, stdin=there, stdout=there, stderr=there)
            try:
                os.close(there)
                assert b'"ev":"ready"' in os.read(here, 65536) and loud.poll() is None
            finally:
                loud.kill()
                loud.wait(10)
                os.close(here)
            socket = Path(env["XDG_RUNTIME_DIR"]) / "lico" / "host.sock"
            assert socket.exists() and oct(socket.parent.stat().st_mode & 0o777) == "0o700"
            state = Path(directory) / "state" / "lico"
            assert state.is_dir() and oct(state.stat().st_mode & 0o777) == "0o700"
            pid = json.loads(run(exe, env, "--socket", str(socket), "status").stdout)["pid"]        # the command line answers from the same file
            # accounts and sessions are managed from the same command line, which finds the host by itself
            made = json.loads(run(exe, env, "account", "create", "--provider", "codex", "--label", "Work").stdout)
            account = made["account"]
            listed = json.loads(run(exe, env, "account", "list").stdout)
            assert [(a["account"], a["label"]) for a in listed["accounts"]] == [(account, "Work")]
            assert json.loads(run(exe, env, "account", "affected", account).stdout)["sessions"] == []
            assert run(exe, env, "account", "remove", account, "detach").returncode == 0
            assert json.loads(run(exe, env, "account", "list").stdout)["accounts"] == []
            # closing the window does not end the host: it was started in a session of its own
            client.stdin.write("quit\n")
            client.stdin.flush()
            client.wait(timeout=10)
            time.sleep(0.5)
            assert Path(f"/proc/{pid}").exists() and run(exe, env, "--socket", str(socket), "status").returncode == 0
            os.kill(pid, signal.SIGTERM)                       # the host this test started, by its own pid
            time.sleep(0.5)
            shutil.rmtree(env["XDG_RUNTIME_DIR"], ignore_errors=True)
        finally:
            if client and client.poll() is None:
                client.kill()
            xvfb.stop()


def _accept_tmp_base() -> Path:
    """Resolve the acceptance scratch base dir: LICO_ACCEPT_TMP -> REPO/private/gate.toml job_tmp -> short_base("runs")."""
    env_dir = os.environ.get("LICO_ACCEPT_TMP", "").strip()
    if env_dir:
        return Path(env_dir).resolve()
    gate = REPO / "private" / "gate.toml"
    if gate.is_file():
        try:
            raw = tomllib.loads(gate.read_text()).get("job_tmp")
        except (OSError, tomllib.TOMLDecodeError):
            raw = None
        if isinstance(raw, str) and raw.strip():
            return Path(raw.strip()).resolve()
    return short_base("runs").resolve()


@pytest.mark.acceptance                                          # two clean release builds: a property of the build recipe, run by `pytest -m acceptance tests`
def test_a_clean_clone_builds_the_same_executable_twice_without_private_or_host_content():
    base = _accept_tmp_base()
    base.mkdir(mode=0o700, parents=True, exist_ok=True)
    jobs = os.environ.get("LICO_ACCEPT_JOBS", "").strip() or "6"
    tmp = tempfile.TemporaryDirectory(dir=base, prefix="accept-")
    directory = Path(tmp.name)
    os.chmod(directory, 0o700)

    def build_one(number: int) -> str:
        clone = directory / f"clone-{number}-in-a-differently-named-place"
        out = directory / f"out-{number}"
        try:
            subprocess.run(["git", "clone", "-q", "--no-hardlinks", str(REPO), str(clone)], check=True, capture_output=True)
            env = {k: v for k, v in os.environ.items() if k != "CARGO_TARGET_DIR"}                  # its own target directory: never the shared one, whose binary other tests use
            env.update(CARGO_NET_OFFLINE="true", CARGO_HOME=str(REPO / "private" / "cargo-home"), CARGO_BUILD_JOBS=jobs)
            subprocess.run(["sh", str(clone / "src" / "host" / "hostd" / "build-release.sh"), str(out)], check=True, capture_output=True, env=env, timeout=1500)
            content = (out / "lico").read_bytes()
            digest = hashlib.sha256(content).hexdigest()
            assert (out / "lico.sha256").read_text().split()[0] == digest
            forbidden = (
                str(REPO).encode(),
                str(clone).encode(),
                str(Path.home()).encode(),
                str(REPO.parent).encode(),
                str(base).encode(),
                b"/private/",
            )
            for item in forbidden:
                assert item not in content, item                 # nothing of where it was built (only LICENSE and NOTICES are compiled in besides the sources)
            return digest
        finally:
            shutil.rmtree(clone, ignore_errors=True)
            shutil.rmtree(out / "target", ignore_errors=True)

    try:
        with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
            futures = [pool.submit(build_one, number) for number in (1, 2)]
            digests = [future.result() for future in futures]
        assert digests[0] == digests[1], digests                # two builds, two places, one file
    finally:
        shutil.rmtree(directory, ignore_errors=True)
        try:
            tmp.cleanup()
        except OSError:
            pass


def test_every_bundled_dependency_has_its_license_notice():
    assert notices.problems() == []                              # each crate listed, each license one the project accepts, each attributable
    committed = (notices.HOSTD / "NOTICES.txt").read_text()
    assert committed == notices.build(), "NOTICES.txt is out of date: run `python -m lico_measure notices`"
    packages = notices.locked_packages()
    assert len(packages) > 50 and all(f"{n} {v} | " in committed for n, v in packages)
    text = subprocess.run([str(EXE), "licenses"], capture_output=True, text=True).stdout
    assert text.endswith(committed) and (REPO / "LICENSE").read_text() in text    # what the program prints is what is committed, after its own license

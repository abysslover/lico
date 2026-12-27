import ctypes
import functools
import json
import shutil
import subprocess
import tempfile
import time
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import HOSTD_DIR, LICO
from lico_measure.rig import private_dir

from tests.adapter_helpers import wait_for

_KNOWN_FNV: dict[str, str] = {}


@functools.cache
def _fnv_lib():
    cc = shutil.which("cc")
    if not cc:
        return None
    tmp = tempfile.mkdtemp(prefix="lico-fnv-")
    so = Path(tmp) / "fnv1a.so"
    src = (
        "#include <stdint.h>\n"
        "#include <stddef.h>\n"
        "uint64_t fnv1a(const uint8_t *p, size_t n) {\n"
        "    uint64_t h = 0xcbf29ce484222325ULL;\n"
        "    for (size_t i = 0; i < n; i++) h = (h ^ p[i]) * 0x100000001b3ULL;\n"
        "    return h;\n"
        "}\n"
    )
    subprocess.run([cc, "-O2", "-shared", "-fPIC", "-x", "c", "-", "-o", str(so)], input=src, text=True, check=True)
    lib = ctypes.CDLL(str(so))
    lib.fnv1a.argtypes = [ctypes.c_char_p, ctypes.c_size_t]
    lib.fnv1a.restype = ctypes.c_uint64
    return lib


@functools.cache
def fnv(path):
    key = str(path)
    if key in _KNOWN_FNV:
        return _KNOWN_FNV[key]
    data = Path(path).read_bytes()
    lib = _fnv_lib()
    if lib is not None:
        return f"{lib.fnv1a(data, len(data)):016x}"
    h = 0xCBF29CE484222325
    for b in data:
        h = ((h ^ b) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return f"{h:016x}"


def older_build(directory):
    """A copy of the program with one byte more: another build as far as the window can tell."""
    folder = Path(directory) / "older"
    folder.mkdir()
    shutil.copy2(LICO, folder / "lico")
    shutil.copy2(HOSTD_DIR / "lico-synth-agent", folder / "lico-synth-agent")
    out = folder / "lico"
    with out.open("ab") as handle:
        handle.write(b"\0")
    base = int(fnv(LICO), 16)
    _KNOWN_FNV[str(out)] = f"{((base ^ 0) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF:016x}"
    return out


def status(w, deadline=10.0):
    """The host's status. While a host is being replaced the socket answers nothing for a moment (the command prints nothing),
    so read again until it answers or the deadline passes."""
    end = time.monotonic() + deadline
    while True:
        done = subprocess.run([str(LICO), "--socket", w.socket, "status"], env=w.env, capture_output=True, text=True, timeout=10)
        try:
            return json.loads(done.stdout)
        except ValueError:
            if time.monotonic() > end:
                raise
            time.sleep(0.1)


def alive(pid):
    return Path(f"/proc/{pid}").exists() and not Path(f"/proc/{pid}/stat").read_text().split(") ")[1].startswith(("Z", "X"))


def test_an_idle_host_of_another_build_is_replaced_by_the_window():
    with private_dir() as directory:
        with ProductWindow(host_binary=older_build(directory), host_args=["--no-renew"]) as w:
            old = w.old_pid
            wait_for(lambda: status(w)["pid"] != old, timeout=15)
            assert not alive(old)                                             # asked over its socket, not killed by name
            assert status(w)["build"] == fnv(LICO)                            # the new one is this window's build
            wait_for(lambda: f"Restarted the host (new build {fnv(LICO)[:8]}, was {fnv(w.host_binary)[:8]}); resumed 0 sessions." in w.ui()["header"], timeout=10)


def test_a_host_of_another_build_with_a_session_is_replaced_too_and_the_stop_command_still_refuses_without_force():
    with private_dir() as directory:
        with ProductWindow(host_binary=older_build(directory), host_sessions=1, host_args=["--no-renew"]) as w:
            old = w.old_pid
            wait_for(lambda: status(w)["pid"] != old, timeout=15)             # sessions do not keep an old host alive any more (S04)
            assert not alive(old) and status(w)["build"] == fnv(LICO)
            wait_for(lambda: f"Restarted the host (new build {fnv(LICO)[:8]}, was {fnv(w.host_binary)[:8]});" in w.ui()["header"], timeout=10)
    with private_dir() as directory:
        with ProductWindow(host_binary=LICO, host_sessions=1) as w:           # the same build: the window leaves it alone; the stop command is the explicit way
            old = w.old_pid
            refused = subprocess.run([str(LICO), "--socket", w.socket, "host", "stop"], env=w.env, capture_output=True, text=True, timeout=10)
            assert refused.returncode == 2 and "busy" in refused.stdout and alive(old)       # sessions exist: nothing is ended
            forced = subprocess.run([str(LICO), "--socket", w.socket, "host", "stop", "--force"], env=w.env, capture_output=True, text=True, timeout=10)
            assert forced.returncode == 0
            wait_for(lambda: not alive(old), timeout=10)

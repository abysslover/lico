"""M28-P09-S6c: a host started by a test is told the memory of its machine by a file of the test, not by the machine the tests run on. Before, a host under test read `/proc/meminfo`:
when other work on the machine left under 20 percent available, the window of a test said so in its strip and in the line under its list, and tests that read them failed for it (two
commits were refused). `LICO_MEMINFO` names the file for such a host; the two rigs (`rig.Host`, `captures.ProductWindow`) give one that says half of 16 GiB, and a test of the low-memory
words gives its own. A person's host has no such variable and reads the machine."""

from __future__ import annotations

from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import ProtoConn as Conn
from lico_measure.rig import MACHINE_AVAILABLE_KB, MACHINE_TOTAL_KB, Host, HostConn, private_dir
from tests.test_codex_adapter import wait_for

USUAL = {"available_kb": MACHINE_AVAILABLE_KB, "total_kb": MACHINE_TOTAL_KB}


def real_machine() -> dict:
    """What the machine the tests run on says now (never equal to the rig's file: no machine has exactly 16 GiB in total)."""
    said = dict(line.split(":") for line in Path("/proc/meminfo").read_text().splitlines())
    return {"available_kb": int(said["MemAvailable"].split()[0]), "total_kb": int(said["MemTotal"].split()[0])}


def test_a_host_started_by_the_rig_says_the_memory_of_the_rigs_file_and_a_test_may_name_another():
    assert real_machine()["total_kb"] != MACHINE_TOTAL_KB, "the figures of the rig could be taken for those of this machine"
    with private_dir() as directory:
        host = Host(directory, sessions=1, producing=0, impl="hostd")
        try:
            assert HostConn(host.socket).call(op="status")["machine_memory"] == USUAL
        finally:
            host.stop()
    with private_dir() as directory:
        low = Path(directory) / "low"
        low.write_text("MemTotal:        1000000 kB\nMemAvailable:     140000 kB\n")
        host = Host(directory, sessions=1, producing=0, impl="hostd", env_overrides={"LICO_MEMINFO": str(low)})
        try:
            assert HostConn(host.socket).call(op="status")["machine_memory"] == {"available_kb": 140_000, "total_kb": 1_000_000}
        finally:
            host.stop()


def test_the_window_of_a_test_says_nothing_of_low_memory_unless_the_test_gives_it_a_machine_that_is_low():
    with ProductWindow() as w:
        assert Conn(w.socket).call(op="status")["machine_memory"] == USUAL, "the host the window started for itself is told by the same file"
        line = wait_for(lambda: (t := w.ui()["memory"]["total"]) and "host " in t and t)
        assert "free" not in line, line
    with private_dir() as directory:
        low = Path(directory) / "low"
        low.write_text("MemTotal:        1000000 kB\nMemAvailable:     140000 kB\n")
        with ProductWindow(env_extra={"LICO_MEMINFO": str(low)}) as w:
            assert Conn(w.socket).call(op="status")["machine_memory"] == {"available_kb": 140_000, "total_kb": 1_000_000}
            line = wait_for(lambda: (t := w.ui()["memory"]["total"]) and "free" in t and t)
            assert line.startswith("free 14% "), line

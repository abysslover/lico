"""The tools that measure and keep the suite's memory down: who held the peak (lico_measure/ledger.py) and the sweep of a module's host (lico_measure/sweep.py).

The first is checked on a made-up process table and once on a real child; the second against a host that is only a recording."""
import os
import random
import subprocess
import sys

from lico_measure.ledger import PAGE, Tree
from lico_measure.sweep import end_all


def table(*rows):
    """pid -> (ppid, start, rss pages, comm), the shape of ledger.scan()."""
    return {pid: (ppid, 0, pages, name) for pid, ppid, pages, name in rows}


def test_the_peak_is_split_by_the_direct_children_of_the_root_with_everything_below_them():
    tree = Tree(1)
    found = table((1, 0, 5, "suite"), (2, 1, 10, "cargo"), (4, 2, 7, "rustc"), (5, 4, 1, "lld"), (3, 1, 20, "pytest"), (6, 3, 2, "lico"), (9, 8, 99, "stranger"))
    counted = {1, 2, 3, 4, 5, 6}
    assert tree.split(found, counted) == {2: (10 + 7 + 1) * PAGE, 3: (20 + 2) * PAGE}, "the root itself and a process outside the tree are not in it"


def test_a_real_child_is_found_in_the_split_of_a_new_peak():
    child = subprocess.Popen([sys.executable, "-c", "import time; x = bytearray(20_000_000); time.sleep(30)"])
    try:
        tree = Tree(os.getpid())
        for _ in range(100):
            tree.sample()
            if tree.run_peak_split.get(child.pid, 0) > 15_000_000:
                break
            subprocess.run(["sleep", "0.05"])
        assert tree.run_peak_split.get(child.pid, 0) > 15_000_000, tree.run_peak_split
        assert sum(tree.run_peak_split.values()) <= tree.run_peak
    finally:
        child.kill()
        child.wait()


class Machine:
    """A made-up process table that stands in for /proc: pids only rise, an orphan goes to pid 1, and the list is read while processes are born."""

    def __init__(self, seed):
        self.rng, self.next, self.clock, self.reads = random.Random(seed), 100, 0, []
        self.table = {1: (0, 0, 1, "init"), 10: (1, 0, 3, "suite"), 11: (1, 0, 9, "shell")}

    def born(self, parent):
        self.next += 1
        self.clock += 1
        self.table[self.next] = (parent, self.clock, self.rng.randint(1, 50), "job")
        return self.next

    def step(self):
        for _ in range(self.rng.randint(0, 4)):
            self.born(self.rng.choice(sorted(self.table)))
        for pid in [p for p in self.table if p not in (1, 10, 11) and self.rng.random() < 0.15]:
            del self.table[pid]
            for child, (parent, *rest) in list(self.table.items()):
                if parent == pid:
                    self.table[child] = (1, *rest)
        for pid, (parent, start, _, name) in list(self.table.items()):
            self.table[pid] = (parent, start, self.rng.randint(1, 50), name)

    def listed(self):
        """What one reading of /proc gives: now and then a child born during it is in the list and its parent, born just before it, is not."""
        alive = set(self.table)
        if self.rng.random() < 0.4:
            parent = self.born(self.rng.choice(sorted(self.table)))
            alive.add(self.born(parent))
        return alive

    def scan(self, pids):
        self.reads.append(set(pids))
        return {pid: self.table[pid] for pid in pids if pid in self.table}


def tree_of_everything(found, known, root):
    """The rule the sampler had when it read every process of the machine each time (until M29-P13), kept as the oracle."""
    counted = {root} | {pid for pid, start in known.items() if pid in found and (start is None or found[pid][1] == start)}
    grew = True
    while grew:
        grew = False
        for pid, (ppid, *_) in found.items():
            if pid not in counted and ppid in counted:
                counted.add(pid)
                grew = True
    return counted


def test_the_tree_is_the_one_a_reading_of_every_process_gives_although_the_strangers_are_read_once():
    biggest, late = 0, 0
    for seed in range(60):
        machine, tree, known = Machine(seed), Tree(10), {10: None}
        seen = {}
        tree.listed, tree.scan = lambda: seen.setdefault("alive", machine.listed()), machine.scan
        for _ in range(60):
            machine.step()
            seen.clear()
            total = tree.sample()
            found = {pid: machine.table[pid] for pid in seen["alive"]}
            counted = tree_of_everything(found, known, 10)
            known = {pid: found[pid][1] for pid in counted}
            assert tree.known == known and total == sum(found[pid][2] for pid in counted) * PAGE, (seed, tree.known, known)
            assert not tree.outside & counted and tree.outside <= seen["alive"]
            late += any(found[pid][0] not in found for pid in found if found[pid][0])
            biggest = max(biggest, len(counted))
        assert all(11 not in pids for pids in machine.reads[1:]), "a stranger is read once"
    assert biggest > 8 and late > 100, (biggest, late)      # trees of some size, and children listed before their parents, were among what was tried


class Recording:
    def __init__(self, sessions):
        self.sessions, self.calls = sessions, []

    def call(self, **request):
        self.calls.append(request)
        return {"ok": 1, "sessions": self.sessions}


def test_the_sweep_purges_every_session_the_host_has_with_the_generation_it_is_on_and_nothing_else():
    conn = Recording([{"session": "a1", "generation": 1}, {"session": "b2", "generation": 3}])
    end_all(conn)
    assert conn.calls == [{"op": "status"}, {"op": "session.purge", "session": "a1", "generation": 1}, {"op": "session.purge", "session": "b2", "generation": 3}]


def test_the_sweep_of_an_empty_host_asks_once_and_purges_nothing():
    conn = Recording([])
    end_all(conn)
    assert conn.calls == [{"op": "status"}]

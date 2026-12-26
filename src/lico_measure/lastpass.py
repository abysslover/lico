"""What passed last, and on which tree (M31-P14, the owner's words of 2026-12-26: a small correction was followed by the whole suite again and again).

A phase is one change against HEAD until it is committed, and the receipt of a test that starts the program names the program: one word corrected in the host made every such receipt old, and the
next run did again all that the phase needs. Here a run of what changed writes down the tree it tried and the test files that passed on it. The next one asks the same map (`testmap.select`)
what the changes SINCE that tree need: a file that passed there and is not in the answer need not run again. This is the trust that a run against HEAD has in the last commit, no more: a file
that failed is never in the list, a run that a guard refused writes nothing, and before a publication the whole suite runs once with no receipt (`suite run`)."""
import json
import os
import subprocess
import sys
import tempfile

from . import receipts, testmap


def path():
    return receipts.DIRECTORY / "last_pass.json"


def tree(root=testmap.REPO):
    """The id of the tree of all files as they are now (staged, unstaged and new), or None where git cannot say. The index of the person is not touched: a copy of it takes the files."""
    index = subprocess.run(["git", "-C", str(root), "rev-parse", "--path-format=absolute", "--git-path", "index"], capture_output=True, text=True).stdout.strip()
    with tempfile.TemporaryDirectory(prefix="lico_tree_") as folder:
        env = dict(os.environ, GIT_INDEX_FILE=f"{folder}/index")
        try:
            with open(index, "rb") as now, open(env["GIT_INDEX_FILE"], "wb") as copy:
                copy.write(now.read())
        except OSError:
            return None
        for command in (["add", "-A", "."], ["write-tree"]):
            done = subprocess.run(["git", "-C", str(root), *command], capture_output=True, text=True, env=env)
            if done.returncode:
                return None
    return done.stdout.strip() or None


def still_good(now, files, every, profile, root=testmap.REPO):
    """The test files that passed on the tree of the last run and that no change from there to the tree `now` needs."""
    try:
        last = json.loads(path().read_text())
        base, passed = last["tree"], set(last["passed"])
    except (OSError, ValueError, KeyError, TypeError):
        return set()
    if now is None or (last.get("profile"), last.get("python")) != (profile, list(sys.version_info[:3])):
        return set()
    if now != base:
        came = subprocess.run(["git", "-C", str(root), "diff", "--no-renames", "--name-only", base, now], capture_output=True, text=True)
        if came.returncode:                                      # (git has thrown the old tree away)
            return set()
        passed -= set(testmap.select(sorted(came.stdout.splitlines()), files=files, root=root, base=base).tests(every))
    return passed - receipts.failed()


def write(tried, passed, profile, root=testmap.REPO):
    """`tried` is the tree the run began with. When it is another one now it was changed under the run: then nothing is known of it."""
    if tried is None or tree(root) != tried:
        return
    path().parent.mkdir(parents=True, exist_ok=True)
    path().write_text(json.dumps({"tree": tried, "profile": profile, "python": list(sys.version_info[:3]), "passed": sorted(passed)}) + "\n")

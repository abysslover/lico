"""What a measure found of each small change of a source (`lico_measure.solid`), kept so that it is not found again: a change inside one function
is then answered by the changes of that function, and a test that was added by none.

What was found of a change is taken again, and the change not run, only when all of this is so:
  - it was noticed (by a test that failed, or by tests that did not end) or it did not build: a change that went unnoticed is never kept;
  - the function it stands in has the text it had, to the character, under the same head (or, outside the functions, its line has);
  - what the file promises is what it was: the lines outside the bodies of its functions;
  - the test code of the component holds every line it held: tests may have been added, none taken away or changed;
  - the measure tries the same changes with the same patience.
Nothing is said by this of what the other functions of the file do now: as a record of one file says nothing of the other files of its component.
`python -m lico_measure.solid verify`, and `measure --whole`, take nothing from here and run every change.

The files are private (under the build root, beside the copies of the tree): a file that is gone, or that cannot be read, means that every change runs.
"""
import collections
import hashlib
import json
import os
from pathlib import Path

FORMAT = 1
KEPT = ("noticed", "no_end", "no_build")


def short(lines):
    """The lines of the test code of a component, each as a short hash: what is kept of them, and what they are compared by."""
    return [hashlib.sha256(line.encode()).hexdigest()[:16] for line in lines]


def names(text, kind, bare, found):
    """For each change of `found` (as `solid.changes` gives them) the name of its place: the hash of how many lines of the promise stand before
    it, of the function it stands in (its head line and its whole body, to the character; outside the functions its own line), of where in that
    text it is and of what is swapped. `kind` is `solid.kinds(text)` and `bare` the lines of the text without their comments."""
    lines, block, before, seen = text.split("\n"), {}, [], 0
    for i, line in enumerate(lines):
        before.append(seen)
        seen += kind[i] == "promise" and bool(bare[i].strip())
    i = 0
    while i < len(lines):
        if kind[i] != "bodies":
            i += 1
            continue
        last = i
        while last + 1 < len(lines) and kind[last + 1] == "bodies":
            last += 1
        for k in range(i, last + 1):
            block[k] = (max(i - 1, 0), last)
        i = last + 1
    out = []
    for no, name, at, old, new in found:
        first, last = block.get(no - 1, (no - 1, no - 1))
        said = json.dumps([before[first], lines[first:last + 1], no - 1 - first, name, at, old, new])
        out.append(hashlib.sha256(said.encode()).hexdigest()[:32])
    return out


def _file(work, path):
    return Path(work) / "kept" / (hashlib.sha256(path.encode()).hexdigest()[:24] + ".json")


def read(work, path, promise, tests, tool):
    """{the name of a change: [how it ended, the tests that did not end]} of the last measure of `path`, when it still says something of the tree as
    it is (the promise and the tool are the same, and `tests`, the short hashes of the test lines of the component now, hold all it was measured with)."""
    try:
        got = json.loads(_file(work, path).read_text())
        same = (got["format"], got["file"], got["promise"], got["tool"]) == (FORMAT, path, promise, tool)
        if not same or collections.Counter(got["tests"]) - collections.Counter(tests):
            return {}
        return {name: [end, [str(t) for t in left]] for name, (end, left) in got["ended"].items() if end in KEPT}
    except (OSError, ValueError, KeyError, TypeError, AttributeError):
        return {}


def write(work, path, promise, tests, tool, ended):
    """Keeps what this measure knows of `path`: `ended` as `read` gives it, of the changes that were run now and of those that were taken again."""
    file = _file(work, path)
    file.parent.mkdir(parents=True, exist_ok=True)
    part = file.with_suffix(f".{os.getpid()}.part")
    part.write_text(json.dumps({"format": FORMAT, "file": path, "promise": promise, "tool": tool, "tests": tests,
                                "ended": {name: e for name, e in ended.items() if e[0] in KEPT}}))
    os.replace(part, file)

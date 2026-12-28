"""The drift check (M28-P04a): what a program that updates itself says today, against what Lico pins about it.

    python -m lico_measure.drift check            # one line for each program; writes private/drift/last.json; exits 0 whatever it finds
    python -m lico_measure.drift accept agy       # rewrites the pin of agy in the files that carry it from the installed program, then checks
    python -m lico_measure.drift accept codex     # the same for Codex, and takes the hashes and the copy of its schema from the installed program

The tests that ask a live program carry the mark `live` and are left out of the daily run and of the commit gate (pyproject.toml): a
program that updated itself between two commits must not stop a commit. What Lico does with the protocol of a program is still pinned by
the doubles (the simulator and the recorded fixtures), which cannot drift. The check only warns; `accept` is the one step that follows an update.
"""

from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]

# What each program carries: the binary, the file that says which version the record describes, every file that names that version,
# and the tests (marked `live`) that ask the installed program.
PROGRAMS = {
    "agy": {
        "binary": "agy",
        "record": "src/host/adapters/agy/capabilities.json",
        "pin_files": [
            "src/host/adapters/README.md",
            "src/host/adapters/agy/capabilities.json",
            "src/host/adapters/agy/simulator.py",
            "tests/fixtures/agy_acp/resume_with_replay.json",
            "tests/fixtures/agy_acp/turn_signed_out.json",
            "tests/fixtures/agy_acp/turn_with_permission.json",
            "tests/test_agy_adapter.py", "tests/stage/tests/all/agy/contract.rs", "tests/stage/src/stand_in/agy.rs",
        ],
        "live_tests": ["tests/test_agy_adapter.py"],
    },
    # Codex: besides its version, the record carries the hashes of the schema the program generates, and the commit gate reads a copy of that schema (`schema`): `accept` takes both from the
    # installed program. The decisions of the record are a person's and are never rewritten.
    "codex": {
        "binary": "codex",
        "record": "src/host/adapters/codex/capabilities.json",
        "pin_files": ["src/host/adapters/codex/capabilities.json", "tests/test_adapter_contract.py", "tests/stage/tests/all/accounts/codex_contract.rs"],
        "live_tests": ["tests/test_adapter_contract.py"],
        "schema": "tests/fixtures/codex_app_server/schema",
    },
}

VERSION = re.compile(r"\d+\.\d+\.\d+")


def pinned_version(root: Path, name: str) -> str | None:
    """The version the record of a program says it describes (`version.cli` of its capabilities file); none when the record cannot be read."""
    try:
        record = json.loads((root / PROGRAMS[name]["record"]).read_text(encoding="utf-8"))
        return str(record["version"]["cli"])
    except (OSError, ValueError, KeyError):
        return None


def live_version(binary: str, search: str | None = None) -> str | None:
    """What the installed program says it is, asked in an empty home with a minimal environment (nothing of the person's is read); none when it is not there or does not answer."""
    found = shutil.which(binary, path=search)
    if found is None:
        return None
    with tempfile.TemporaryDirectory(prefix="lico-drift-") as home:
        try:
            done = subprocess.run([found, "--version"], env={"HOME": home, "PATH": "/usr/bin:/bin"}, cwd=home, capture_output=True, text=True, timeout=30)
        except (OSError, subprocess.SubprocessError):
            return None
    said = VERSION.search(done.stdout)
    return said.group(0) if said else None


def line(name: str, pinned: str | None, live: str | None, outcome: str, why: str = "") -> str:
    """One line for a program: `agy 1.5.28 ok`, `agy 1.5.29 differs: ...`, `agy not installed ...`."""
    if live is None:
        return f"{name} not installed (or it does not say its version)"
    if outcome == "passed" and live == pinned:
        return f"{name} {live} ok"
    reason = why or (f"the record describes {pinned}" if live != pinned else "the live comparison failed")
    return f"{name} {live} differs: {reason}"


def run_live(root: Path, name: str) -> tuple[str, str]:
    """Run the tests marked `live` of a program: (`passed` or `failed`, the first line that says why)."""
    env = dict(os.environ)
    env["PYTHONPATH"] = f"{root / 'src'}:{root}"
    done = subprocess.run([sys.executable, "-m", "pytest", "-o", "addopts=", "-m", "live", "-q", "-p", "no:cacheprovider", "-x", *PROGRAMS[name]["live_tests"]],
                          cwd=root, capture_output=True, text=True, env=env)
    if done.returncode == 0:
        return "passed", ""
    said = [text.strip() for text in done.stdout.splitlines() if text.startswith("E ")]
    return "failed", (said[0][1:].strip() if said else f"pytest exit {done.returncode}")[:200]


def check(root: Path = REPO, names: list[str] | None = None) -> list[str]:
    """One line for each program, saved under `private/drift/last.json`; never raises on what it finds."""
    lines, rows = [], {}
    for name in names or list(PROGRAMS):
        pinned, live = pinned_version(root, name), live_version(PROGRAMS[name]["binary"])
        outcome, why = run_live(root, name) if live is not None else ("skipped", "")
        text = line(name, pinned, live, outcome, why)
        lines.append(text)
        rows[name] = {"pinned": pinned, "live": live, "outcome": outcome, "line": text}
    folder = root / "private" / "drift"
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "last.json").write_text(json.dumps(rows, indent=1) + "\n", encoding="utf-8")
    return lines


def accept(root: Path, name: str, live: str) -> list[str]:
    """Rewrite the pin of a program in every file that names it; the files changed (none when it already is the live version or the record cannot be read)."""
    old = pinned_version(root, name)
    if old is None or old == live:
        return []
    changed = []
    for rel in PROGRAMS[name]["pin_files"]:
        path = root / rel
        text = path.read_text(encoding="utf-8")
        if old in text:
            path.write_text(text.replace(old, live), encoding="utf-8")
            changed.append(rel)
    schema = PROGRAMS[name].get("schema")
    if schema:
        from . import providers

        providers.follow_installed(root / PROGRAMS[name]["record"], root / schema)
        changed.append(schema)
    return changed


def main(argv: list[str]) -> int:
    if argv == ["check"]:
        for text in check(REPO):
            print(text)
        return 0
    if len(argv) == 2 and argv[0] == "accept" and argv[1] in PROGRAMS:
        live = live_version(PROGRAMS[argv[1]]["binary"])
        if live is None:
            print(f"{argv[1]} is not installed here; nothing to accept")
            return 2
        changed = accept(REPO, argv[1], live)
        print(f"{argv[1]}: the pin is {live} in {len(changed)} files" + ("" if changed else " (it already was)"))
        for text in check(REPO, [argv[1]]):
            print(text)
        return 0
    print(__doc__)
    return 2


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))

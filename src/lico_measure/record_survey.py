"""M25-P20 step 1: a survey of the past data the three programs keep on this machine, STRUCTURE ONLY.

For each program (Claude, Codex, agy) it counts the files by kind, and for a sample of them it records the shape of what is inside: the names of the keys, the JSON types of their values, how often
each of a few discriminating keys (`type`, `role`, `kind`, ...) takes each of its short enum-like values, and the version strings. It never keeps a message text, a path of the person's, a name of
a project or a number of a conversation: a value is kept only when its key is one of the discriminating ones or a version and it looks like an enum word or a version; every other string is counted
as `<text>`. The output is a JSON file (kept outside the repository by default) and a short print of the verdicts the next step stands on. Read-only: nothing of the programs' is opened for writing,
a SQLite store is opened immutable and read-only, and a `.zst` file is decoded in memory by the `zstd` command (this tool is a measurement, not the product: the product's decoder is the owner's decision).

    python -m lico_measure.record_survey [--out FILE] [--files N] [--lines N]
"""

from __future__ import annotations

import argparse
import collections
import json
import os
import re
import sqlite3
import subprocess
import sys
import time
from pathlib import Path

DISCRIMINATORS = {"type", "subtype", "role", "kind", "event", "level", "status", "stop_reason", "originator", "source", "phase", "name_kind", "sender", "category", "op"}
ENUM_WORD = re.compile(r"^[A-Za-z0-9_.:\-]{1,40}$")
KEY_WORD = re.compile(r"^[A-Za-z_][A-Za-z0-9_]{0,47}$")  # a name of the format; a file name (a dot, a dash) or a path is data
MAX_FORMAT_KEYS = 40  # a record with more keys than this is a table of data (names to values), and its keys are not names of the format
VERSION = re.compile(r"^\d+(\.\d+){1,3}([-+][0-9A-Za-z.\-]+)?$")
VERSION_KEYS = {"version", "cli_version", "client_version", "app_version", "agent_version", "model_version"}
MAX_LINE = 4 << 20
MAX_DEPTH = 5


class Shape:
    """What was seen in a set of JSON documents: key paths with their types, discriminator values, versions."""

    def __init__(self) -> None:
        self.paths: dict[str, collections.Counter] = collections.defaultdict(collections.Counter)
        self.values: dict[str, collections.Counter] = collections.defaultdict(collections.Counter)
        self.versions: collections.Counter = collections.Counter()
        self.documents = 0
        self.bad_lines = 0
        self.too_long = 0

    def add(self, doc, path: str = "", depth: int = 0) -> None:
        if depth > MAX_DEPTH:
            return
        kind = type(doc).__name__ if doc is not None else "null"
        if path:
            self.paths[path][kind] += 1
        if isinstance(doc, dict):
            table = len(doc) > MAX_FORMAT_KEYS
            for key, value in doc.items():
                key = str(key)
                if table or not KEY_WORD.match(key):
                    key = "<key>"  # a key that is data (a path, a file name, an id), not a name of the format
                here = f"{path}.{key}" if path else key
                last = key
                if isinstance(value, str):
                    if last in VERSION_KEYS and VERSION.match(value):
                        self.versions[value] += 1
                    elif last in DISCRIMINATORS and ENUM_WORD.match(value):
                        self.values[here][value] += 1
                self.add(value, here, depth + 1)
        elif isinstance(doc, list):
            for item in doc[:20]:
                self.add(item, path + "[]", depth + 1)

    def summary(self) -> dict:
        return {
            "documents": self.documents, "bad_lines": self.bad_lines, "too_long": self.too_long,
            "paths": {p: dict(c) for p, c in sorted(self.paths.items())},
            "values": {p: dict(c.most_common(25)) for p, c in sorted(self.values.items())},
            "versions": dict(self.versions.most_common(20)),
        }


def pick(files: list[Path], count: int) -> list[Path]:
    """Evenly spaced through the sorted names, plus the newest five: old and new versions both show."""
    files = sorted(files)
    if len(files) <= count:
        return files
    step = len(files) / count
    chosen = {files[int(i * step)] for i in range(count)}
    chosen |= set(sorted(files, key=lambda f: f.stat().st_mtime)[-5:])
    return sorted(chosen)


def lines_of(data: bytes, limit: int) -> list[bytes]:
    lines = data.split(b"\n")
    if len(lines) <= 2 * limit:
        return lines
    return lines[:limit] + lines[-limit:]


def read_jsonl(path: Path, limit: int, shape: Shape) -> None:
    size = path.stat().st_size
    with open(path, "rb") as handle:
        if size <= (8 << 20):
            data = handle.read()
        else:  # a big record: its head and its tail, cut at line ends
            head = handle.read(2 << 20)
            handle.seek(size - (2 << 20))
            data = head.rsplit(b"\n", 1)[0] + b"\n" + handle.read().split(b"\n", 1)[-1]
    feed(lines_of(data, limit), shape)


def read_zst(path: Path, limit: int, shape: Shape) -> bool:
    """The first and last `limit` lines of a `.zst` record, decoded as a stream so a big record is never held whole."""
    head: list[bytes] = []
    tail: collections.deque = collections.deque(maxlen=limit)
    try:
        proc = subprocess.Popen(["zstd", "-dc", "--no-progress", str(path)], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    except OSError:
        return False
    assert proc.stdout is not None
    started = time.monotonic()
    for line in proc.stdout:
        if len(head) < limit:
            head.append(line)
        else:
            tail.append(line)
        if time.monotonic() - started > 60:
            proc.kill()
            break
    proc.stdout.close()
    ok = proc.wait() == 0
    feed(head + list(tail), shape)
    return ok


def feed(lines: list[bytes], shape: Shape) -> None:
    for line in lines:
        if not line.strip():
            continue
        if len(line) > MAX_LINE:
            shape.too_long += 1
            continue
        try:
            doc = json.loads(line)
        except ValueError:
            shape.bad_lines += 1
            continue
        shape.documents += 1
        shape.add(doc)


def count_files(root: Path) -> dict:
    """Files below `root` by kind: the last one or two extensions, with counts, bytes and the first and last modification day."""
    kinds: dict[str, dict] = {}
    for dirpath, _dirs, names in os.walk(root, followlinks=False):
        for name in names:
            path = Path(dirpath) / name
            try:
                st = path.lstat()
            except OSError:
                continue
            parts = name.split(".")
            kind = ".".join(parts[-2:]) if len(parts) > 2 and parts[-1] in {"zst", "gz", "wal", "shm"} else (parts[-1] if len(parts) > 1 else "<none>")
            entry = kinds.setdefault(kind, {"files": 0, "bytes": 0, "first": st.st_mtime, "last": st.st_mtime})
            entry["files"] += 1
            entry["bytes"] += st.st_size
            entry["first"], entry["last"] = min(entry["first"], st.st_mtime), max(entry["last"], st.st_mtime)
    day = lambda t: time.strftime("%Y-%m-%d", time.localtime(t))
    return {k: {**v, "first": day(v["first"]), "last": day(v["last"])} for k, v in sorted(kinds.items())}


def files_under(root: Path, suffix: str) -> list[Path]:
    return [Path(d) / n for d, _x, names in os.walk(root, followlinks=False) for n in names if n.endswith(suffix)]


def survey_jsonl(root: Path, suffix: str, files: int, lines: int, zst: bool = False) -> dict:
    shape, decoded = Shape(), 0
    sample = pick(files_under(root, suffix), files)
    for path in sample:
        if zst:
            decoded += read_zst(path, lines, shape)
        else:
            read_jsonl(path, lines, shape)
    return {"sampled_files": len(sample), "decoded": decoded if zst else None, **shape.summary()}


def survey_sqlite(path: Path) -> dict:
    """Tables, columns with their declared types and the row counts of one SQLite store, opened immutable and read-only; no cell is read."""
    uri = f"file:{path}?mode=ro&immutable=1"
    out: dict = {"tables": {}}
    try:
        db = sqlite3.connect(uri, uri=True)
        for (name,) in db.execute("select name from sqlite_master where type='table' order by name"):
            columns = [(c[1], c[2]) for c in db.execute(f'pragma table_info("{name}")')]
            rows = db.execute(f'select count(*) from "{name}"').fetchone()[0]
            out["tables"][name] = {"columns": columns, "rows": rows}
        out["user_version"] = db.execute("pragma user_version").fetchone()[0]
        db.close()
    except sqlite3.Error as error:
        out["error"] = type(error).__name__
    return out


def survey_agy(home: Path, files: int, lines: int) -> dict:
    root = home / ".gemini" / "antigravity-cli"
    out: dict = {"root_present": root.is_dir()}
    if not root.is_dir():
        return out
    out["files_by_kind"] = {"conversations": count_files(root / "conversations") if (root / "conversations").is_dir() else {}, "brain": count_files(root / "brain") if (root / "brain").is_dir() else {}}
    dbs = sorted((root / "conversations").glob("*.db")) if (root / "conversations").is_dir() else []
    out["stores"] = {"count": len(dbs), "schemas": collections.Counter(json.dumps(survey_sqlite(p), sort_keys=True) for p in pick(dbs, min(files, 12)))}
    out["stores"]["schemas"] = [{"seen_in": n, **json.loads(s)} for s, n in out["stores"]["schemas"].most_common()]
    out["brain_logs"] = survey_jsonl(root / "brain", ".jsonl", files, lines) if (root / "brain").is_dir() else {}
    history = root / "history.jsonl"
    if history.is_file():
        shape = Shape()
        read_jsonl(history, lines, shape)
        out["history"] = shape.summary()
    return out


def versions_of_file(path: Path, zst: bool, edge: int = 64) -> collections.Counter:
    """The version strings in the first `edge` lines of a record and in the last `edge` lines of a plain one (the program that wrote the end may be newer than the one that began the file)."""
    found: collections.Counter = collections.Counter()

    def take(lines: list[bytes]) -> None:
        for line in lines:
            if b"version" not in line or len(line) > MAX_LINE:
                continue
            try:
                doc = json.loads(line)
            except ValueError:
                continue
            shape = Shape()
            shape.add(doc)
            found.update(shape.versions)

    if zst:
        proc = subprocess.Popen(["zstd", "-dc", "--no-progress", str(path)], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        assert proc.stdout is not None
        head = []
        for line in proc.stdout:
            head.append(line)
            if len(head) >= edge:
                break
        proc.kill()
        proc.stdout.close()
        proc.wait()
        take(head)
        return found
    size = path.stat().st_size
    with open(path, "rb") as handle:
        head = handle.read(min(size, 256 << 10)).split(b"\n")[:edge]
        take(head)
        if size > (256 << 10):
            handle.seek(max(0, size - (256 << 10)))
            take(handle.read().split(b"\n")[1:][-edge:])
    return found


def survey_versions(home: Path) -> dict:
    """Every record of Claude and Codex: how many files hold each version string (by file, not by line). Structure only."""
    out: dict = {}
    for name, root, suffixes in (("claude", home / ".claude" / "projects", (".jsonl",)), ("codex", home / ".codex" / "sessions", (".jsonl", ".jsonl.zst"))):
        per: dict = {suffix: collections.Counter() for suffix in suffixes}
        mixed: collections.Counter = collections.Counter()
        files = [p for suffix in suffixes for p in files_under(root, suffix)] if root.is_dir() else []
        for path in files:
            zst = path.name.endswith(".zst")
            try:
                found = versions_of_file(path, zst)
            except OSError:
                per[".jsonl.zst" if zst else ".jsonl"]["<unreadable>"] += 1
                continue
            key = ".jsonl.zst" if zst else ".jsonl"
            if not found:
                per[key]["<none>"] += 1
            for version in found:
                per[key][version] += 1
            mixed[len(found)] += 1
        out[name] = {"files": len(files), "files_by_version": {k: dict(sorted(v.items())) for k, v in per.items()}, "versions_in_one_file": dict(sorted(mixed.items()))}
    return out


def survey(home: Path, files: int, lines: int) -> dict:
    claude, codex = home / ".claude", home / ".codex"
    out: dict = {"taken": time.strftime("%Y-%m-%d"), "sample": {"files_per_kind": files, "lines_head_and_tail": lines}}
    out["claude"] = {"files": count_files(claude / "projects") if (claude / "projects").is_dir() else {}, "records": survey_jsonl(claude / "projects", ".jsonl", files, lines) if (claude / "projects").is_dir() else {}}
    sessions = codex / "sessions"
    out["codex"] = {
        "files": count_files(sessions) if sessions.is_dir() else {},
        "records": survey_jsonl(sessions, ".jsonl", files, lines) if sessions.is_dir() else {},
        "compressed": survey_jsonl(sessions, ".jsonl.zst", min(files, 20), lines, zst=True) if sessions.is_dir() else {},
        "archived_sessions": count_files(codex / "archived_sessions") if (codex / "archived_sessions").is_dir() else {},
    }
    out["agy"] = survey_agy(home, files, lines)
    return out


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--out", default=None, help="where the JSON goes (default: private/scratch/<month>/<day>/00001_p20_survey/survey.json below the repository)")
    parser.add_argument("--files", type=int, default=60, help="files sampled per kind")
    parser.add_argument("--lines", type=int, default=60, help="lines read from the head and from the tail of each sampled file")
    parser.add_argument("--versions", action="store_true", help="instead of the shape: count the files of Claude and Codex by version string (every file, head and tail only)")
    args = parser.parse_args(argv)
    result = survey_versions(Path.home()) if args.versions else survey(Path.home(), args.files, args.lines)
    if args.versions:
        result = {"taken": time.strftime("%Y-%m-%d"), **result}
    out = Path(args.out) if args.out else Path(__file__).resolve().parents[2] / "private" / "scratch" / time.strftime("%Y%m") / time.strftime("%Y%m%d") / "00001_p20_survey" / "survey.json"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(result, indent=1, ensure_ascii=False, sort_keys=True) + "\n")
    os.chmod(out, 0o600)
    print(f"written: {out}")
    if args.versions:
        for agent in ("claude", "codex"):
            print(agent, result[agent]["files"], "files;", {k: len(v) for k, v in result[agent]["files_by_version"].items()}, "versions;", result[agent]["versions_in_one_file"])
        return 0
    for agent in ("claude", "codex", "agy"):
        print(agent, {k: (v if not isinstance(v, dict) else {kk: vv for kk, vv in v.items() if kk in ("documents", "sampled_files", "versions", "bad_lines")}) for k, v in result[agent].items() if k != "files"})
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

"""Receipts: a test file that passed need not run again while nothing it depends on has changed.

A receipt is private/receipts/<test file>.json: {"key": ..., "tests": n, "seconds": s}. The key is a hash of everything the file's
result can depend on, and of nothing else:
  the test file, and every Python file it imports (directly or not)
  the files it reads by path: the fixtures named in those sources, and the [[sources]] of the map that its tests cover
  the executables under the build root, if the file starts any process of the product (tests/testmap.toml, [areas])
  pyproject.toml (the pytest options) and the Python version
A file that failed has no receipt and is also written to failed.json, which no key can override: it runs again. `--cold` ignores
receipts altogether (and still writes the ones it earns)."""
import ast
import hashlib
import json
import os
import subprocess
import sys
import time
import tomllib
from pathlib import Path

from . import testmap

DIRECTORY = testmap.REPO / "private" / "receipts"
# the executables the daily tests start (see rig.HOST_BUILD and rig.candidate_command): relative to the build root.
BINARIES = ("host_hostd/release/lico", "host_hostd/release/lico-synth-agent")
BROAD_AREAS = {"smoke", "host_control", "gui_window", "host", "gui", "cred", "*", "cli", "synth"}
CORE_SPINE_FILES = ("src/host/hostd/src/lib.rs", "src/host/hostd/src/host.rs", "src/host/hostd/src/ipc.rs")
GUI_SPINE_FILES = (
    "src/host/gui/src/lib.rs",
    *(f"src/host/gui/src/gui/{name}.rs" for name in sorted(testmap.GUI_SPINE)),
)


def build_root():
    return Path(os.environ.get("LICO_BUILD_ROOT", testmap.REPO / "private" / "build"))


def git_index_digests(files, root=testmap.REPO):
    """Return `{path: "git:<blob-sha1>"}` for regular tracked files whose working-tree bytes match the git index.

    Uses `git ls-files -v -s -z` (only normal `H`, stage `0`, regular modes `100644`/`100755`) minus everything
    reported by `git diff-files --name-only -z` (which runs git's own lstat + racy-clean content check).
    Returns `{}` outside a git repo or on any git error so callers fall back to `digest()`."""
    root_path = Path(root)
    if not (root_path / ".git").exists():
        return {}
    try:
        listed = subprocess.run(["git", "-C", str(root_path), "ls-files", "-v", "-s", "-z"], capture_output=True, stdin=subprocess.DEVNULL)
        dirty_run = subprocess.run(["git", "-C", str(root_path), "diff-files", "--name-only", "-z"], capture_output=True, stdin=subprocess.DEVNULL)
    except OSError:
        return {}
    if listed.returncode or dirty_run.returncode:
        return {}
    dirty = {entry.decode("utf-8", errors="surrogateescape") for entry in dirty_run.stdout.split(b"\0") if entry}
    wanted = set(files)
    out = {}
    for raw in listed.stdout.split(b"\0"):
        if not raw or b"\t" not in raw:
            continue
        meta_b, path_b = raw.split(b"\t", 1)
        meta = meta_b.decode("ascii", errors="ignore").split()
        if len(meta) != 4 or meta[0] != "H" or meta[3] != "0" or meta[1] not in ("100644", "100755"):
            continue
        path = path_b.decode("utf-8", errors="surrogateescape")
        if path in wanted and path not in dirty:
            out[path] = f"git:{meta[2]}"
    return out


def digest(path):
    hasher = hashlib.sha256()
    try:
        with open(path, "rb") as handle:
            for block in iter(lambda: handle.read(1 << 20), b""):
                hasher.update(block)
    except OSError:
        return "absent"
    return hasher.hexdigest()


def ast_digest(path):
    """AST-normalized sha256 for `.py` files (ignores comments/whitespace), falling back to raw bytes on SyntaxError."""
    try:
        raw = Path(path).read_bytes()
    except OSError:
        return "absent"
    try:
        tree = ast.parse(raw.decode("utf-8"), filename=str(path))
    except (UnicodeDecodeError, SyntaxError):
        return hashlib.sha256(raw).hexdigest()
    return hashlib.sha256(ast.dump(tree, include_attributes=False).encode("utf-8")).hexdigest()


def binaries():
    """name -> sha256 of every executable the tests may start that exists."""
    root = build_root()
    profile = os.environ.get("LICO_BUILD_PROFILE", "release")
    names = tuple(f"host_hostd/{profile}/{exe}" for exe in ("lico", "lico-synth-agent"))
    return {name: digest(root / name) for name in names if (root / name).is_file()}


def reach(graph, start):
    """Every file `start` imports, however indirectly (start included)."""
    found, todo = {start}, [start]
    while todo:
        for edge in graph.get(todo.pop(), ()):
            if edge not in found:
                found.add(edge)
                todo.append(edge)
    return found


def _ext_lock_hash(root):
    lock_path = Path(root) / "Cargo.lock"
    try:
        doc = tomllib.loads(lock_path.read_text())
    except (OSError, tomllib.TOMLDecodeError):
        return "absent"
    lines = sorted(
        f"{p.get('name', '')} {p.get('version', '')} {p.get('checksum', '')}"
        for p in doc.get("package", [])
        if "source" in p or "checksum" in p or (p.get("name", "") != "lico" and not p.get("name", "").startswith("lico-"))
    )
    return hashlib.sha256("\n".join(lines).encode()).hexdigest()


def _domain_context(files, root, hashes):
    """Cache component dependency closure, component Rust consumers, and external Cargo.lock hash in `hashes`."""
    lock_digest = hashes.setdefault("Cargo.lock", digest(Path(root) / "Cargo.lock"))
    ctx_key = ("_domain_ctx", str(root), len(files), lock_digest)
    if ctx_key in hashes:
        return hashes[ctx_key]
    packages = testmap.component_packages(files, root)
    names, reexports = testmap.rust_names(files, root, include_tests=False), testmap.root_reexports(files, root)
    cfg_test = testmap.cfg_test_files(files, root)
    comp_users = {
        comp_dir: testmap.component_users(files, pkg_name, names, reexports, root, include_tests=False)
        for comp_dir, (pkg_name, _) in packages.items()
    }
    ctx = (packages, comp_users, _ext_lock_hash(root), cfg_test)
    hashes[ctx_key] = ctx
    return ctx


def _domain_rust_files(mine, tmap, files, root, hashes, closure=()):
    """Return Rust module files, component files (with transitive component deps), and core/GUI spine files for `mine`."""
    module_areas = tmap.get("rust", {}).get("modules", {})
    mine_set = set(mine)
    domain_mods = {m for m, ma in module_areas.items() if (set(ma) & mine_set) and m != "unified"}
    packages, comp_users, ext_lock, cfg_test = _domain_context(files, root, hashes)
    # `#[cfg(test)]` and `_oracle` modules are not compiled into the binary that Python integration tests run.
    domain_only_mods = {
        m for m in domain_mods
        if not (set(module_areas.get(m, [])) & BROAD_AREAS)
        and not m.endswith(("_tests", "_oracle")) and m != "test_shared"
    }
    comp_dirs = {d for d, users in comp_users.items() if users & domain_only_mods}
    todo = list(comp_dirs)
    while todo:
        cur = todo.pop()
        for dep in packages.get(cur, ("", set()))[1]:
            if dep in packages and dep not in comp_dirs:
                comp_dirs.add(dep)
                todo.append(dep)
    comp_prefixes = tuple(f"components/{d}/" for d in comp_dirs)
    wants_gui_spine = any(a.startswith("gui_") for a in mine) or any(f.endswith("/captures.py") for f in closure)
    gui_spine_set = set(GUI_SPINE_FILES) if wants_gui_spine else set()
    rust_files = set()
    for f in files:
        if f in cfg_test:
            continue
        if f.startswith("components/") and (f.endswith(("/RECEIPT.json", ".md", "_tests.rs", "/tests.rs", "/test_support.rs")) or "/target/" in f or "/tests/" in f):
            continue
        if f.startswith("src/host/lico/") or f.startswith("components/core/src/") or f in CORE_SPINE_FILES or f in gui_spine_set:
            rust_files.add(f)
        elif f.startswith(comp_prefixes):
            rust_files.add(f)
        elif (mod := testmap.rust_module(f)) is not None and mod in domain_mods and not mod.endswith(("_tests", "_oracle")) and mod != "test_shared":
            rust_files.add(f)
    return rust_files, ext_lock


def _uses_binary_key(test_file, mine, tmap):
    if not mine:
        return False
    if set(mine) & BROAD_AREAS:
        return True
    bk = tmap.get("binary_key", {})
    if isinstance(bk, dict):
        return bool(bk.get(test_file)) or test_file in bk.get("tests", [])
    return False


def uses_binaries(test_file, tmap):
    """Whether `test_file` depends on the product binaries (matches `key()`: any declared area, defaulting to `["*"]` for unlisted tests)."""
    mine = tmap.get("areas", {}).get(test_file, ["*"])
    return bool(mine) or _uses_binary_key(test_file, mine, tmap)


def key(test_file, graph, tmap, files, hashes, binary_hashes, root=testmap.REPO):
    """The hash of what `test_file`'s result depends on. `hashes` caches the sha256 of the files read, by path."""
    closure = reach(graph, test_file)
    texts = " ".join((Path(root) / f).read_text(errors="replace") for f in sorted(closure))
    always_tests = set(tmap.get("always", {}).get("tests", []))
    everywhere_tests = set(tmap.get("everywhere", {}).get("tests", []))
    text_inspector = test_file in (always_tests | everywhere_tests)
    raw_read = {f for f in files if f.startswith("tests/fixtures/") and Path(f).name in texts}
    for entry in tmap.get("sources", []):
        if set(entry["tests"]) & closure:
            raw_read |= {f for f in files if testmap.glob_match(f, entry["glob"])}
    if test_file in always_tests:
        raw_read |= {f for f in files if f.endswith((".rs", ".py", ".toml")) and f.startswith(("src/", "tests/"))}      # it reads the whole tree
    if test_file in everywhere_tests:
        raw_read |= set(files)                                                                  # it reads every tracked file, a document too
    raw_read.add("pyproject.toml")
    parts = [f"python {sys.version_info[:3]}"]
    if test_file in tmap.get("tree", {}).get("tests", []):
        parts.append("tree " + hashlib.sha256("\n".join(sorted(files)).encode()).hexdigest())      # it reads which files exist: one more or fewer is another key
    mine = tmap.get("areas", {}).get(test_file, ["*"])
    use_binary = _uses_binary_key(test_file, mine, tmap)
    if mine and not use_binary:
        domain_files, ext_lock = _domain_rust_files(mine, tmap, files, root, hashes, closure)
        raw_read |= domain_files
        parts.append(f"ext_lock {ext_lock}")
    if text_inspector:
        raw_read |= set(closure)
        ast_read = set()
    else:
        ast_read = {f for f in closure if f.endswith(".py") and f not in raw_read}
        raw_read |= set(closure) - ast_read
    for f in sorted(ast_read | raw_read):
        if f in ast_read:
            ck = ("ast", f)
            if ck not in hashes:
                hashes[ck] = ast_digest(Path(root) / f)
            parts.append(f"{f} {hashes[ck]}")
        else:
            if f not in hashes:
                hashes[f] = digest(Path(root) / f)
            parts.append(f"{f} {hashes[f]}")
    if use_binary:                                           # broad spine tests hash the built executables
        parts += [f"binary {name} {value}" for name, value in sorted(binary_hashes.items())]
    return hashlib.sha256("\n".join(parts).encode()).hexdigest()


def path_of(test_file):
    return DIRECTORY / (test_file.replace("/", "__") + ".json")


def valid(test_file, current_key):
    """Is there a receipt for this exact key, and was the file not failing the last time it ran?"""
    if test_file in failed():
        return False
    try:
        return json.loads(path_of(test_file).read_text())["key"] == current_key
    except (OSError, ValueError, KeyError):
        return False


def failed():
    try:
        return set(json.loads((DIRECTORY / "failed.json").read_text()))
    except (OSError, ValueError):
        return set()


def record(test_file, current_key, tests, seconds):
    DIRECTORY.mkdir(parents=True, exist_ok=True)
    path_of(test_file).write_text(json.dumps({"key": current_key, "tests": tests, "seconds": round(seconds, 1), "at": time.strftime("%F %T")}) + "\n")
    mark_failed(test_file, False)


def lend(test_file, current_key, tests, seconds):
    """Records a receipt before the run that earned it has been judged by the guards, and returns what it replaced (the text that was there or None, and whether the file was marked as
    failing), for `take_back`."""
    try:
        before = path_of(test_file).read_text()
    except OSError:
        before = None
    was_failing = test_file in failed()
    record(test_file, current_key, tests, seconds)
    return before, was_failing


def take_back(test_file, replaced):
    """Undoes `lend`: a guard refused the run, so what the run gave is gone and what was there before it is there again."""
    before, was_failing = replaced
    if before is None:
        path_of(test_file).unlink(missing_ok=True)
    else:
        path_of(test_file).write_text(before)
    mark_failed(test_file, was_failing)


def forget(test_file):
    path_of(test_file).unlink(missing_ok=True)
    mark_failed(test_file, True)


def mark_failed(test_file, bad):
    DIRECTORY.mkdir(parents=True, exist_ok=True)
    names = failed()
    names = names | {test_file} if bad else names - {test_file}
    (DIRECTORY / "failed.json").write_text(json.dumps(sorted(names)) + "\n")


def durations():
    try:
        return json.loads((DIRECTORY / "durations.json").read_text())
    except (OSError, ValueError):
        return {}


def save_durations(seen):
    DIRECTORY.mkdir(parents=True, exist_ok=True)
    now = durations()
    now.update({name: round(value, 1) for name, value in seen.items()})
    (DIRECTORY / "durations.json").write_text(json.dumps(dict(sorted(now.items())), indent=1) + "\n")

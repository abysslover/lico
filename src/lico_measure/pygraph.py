"""Which Python file imports which: the graph the selection of tests walks (`lico_measure.testmap`), moved out of that module whole in M30-P08, when it had
no line left for a new rule. Nothing here knows of the test map or of Rust."""

import ast
import functools
import json
import os
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
CACHE_PATH = REPO / "private" / "receipts" / "pygraph_cache.json"
CACHE_FORMAT = 1
IMPORT_ROOTS = ("src/", "")         # PYTHONPATH=src:. - `lico_measure.x` lives under src/, `tests.x` under the root


def _candidates(parts):
    for prefix in IMPORT_ROOTS:
        yield prefix + "/".join(parts) + ".py"
        yield prefix + "/".join(parts) + "/__init__.py"


_STMT_FIELDS = ("body", "orelse", "finalbody", "handlers", "cases")


def _iter_import_nodes(tree):
    """Yield every `ast.Import` and `ast.ImportFrom` in `tree` without walking expression subtrees."""
    stack = [tree]
    while stack:
        node = stack.pop()
        if isinstance(node, (ast.Import, ast.ImportFrom)):
            yield node
            continue
        for field in _STMT_FIELDS:
            children = getattr(node, field, None)
            if isinstance(children, list):
                stack.extend(children)


@functools.lru_cache(maxsize=4096)
def _import_parts(path, text):
    """The dotted names a Python source imports, as lists of parts (`import a.b` is `["a", "b"]`; `from . import x` is made absolute from `path`), or None when the text does not parse.
    Parsing is what costs, and the answer depends on the text and the path only, so it is kept by both: a file that changed is another key."""
    try:
        tree = ast.parse(text, filename=path)
    except SyntaxError:
        return None
    package = path.rsplit("/", 1)[0].removeprefix("src/").split("/") if "/" in path else []
    wanted = []
    for node in _iter_import_nodes(tree):
        if isinstance(node, ast.Import):
            wanted += [alias.name.split(".") for alias in node.names]
        else:
            module = node.module.split(".") if node.module else []
            if node.level:
                module = package[:len(package) - node.level + 1] + module
            wanted.append(module)
            wanted += [module + [alias.name] for alias in node.names]
    return tuple(tuple(parts) for parts in wanted)


def _is_py_source(path):
    return path.endswith(".py") and (path.startswith("src/") or path.startswith("tests/"))


def _edges_from_wanted(path, wanted, known):
    edges = set()
    for parts in wanted:
        for n in range(1, len(parts) + 1):               # `import a.b.c` runs a, a.b and a.b.c
            edges |= {c for c in _candidates(parts[:n]) if c in known}
    edges.discard(path)
    return edges


def _load_cache(cache_path):
    try:
        doc = json.loads(Path(cache_path).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}
    if not isinstance(doc, dict) or doc.get("format") != CACHE_FORMAT or not isinstance(doc.get("entries"), dict):
        return {}
    out = {}
    for path, val in doc["entries"].items():
        if (
            isinstance(path, str)
            and isinstance(val, list)
            and len(val) == 2
            and isinstance(val[0], str)
            and isinstance(val[1], list)
            and all(isinstance(parts, list) and all(isinstance(seg, str) for seg in parts) for parts in val[1])
        ):
            out[path] = (val[0], tuple(tuple(seg for seg in parts) for parts in val[1]))
    return out


def _save_cache(cache_path, entries):
    cache_path = Path(cache_path)
    cache_path.parent.mkdir(parents=True, exist_ok=True)
    payload = {
        "format": CACHE_FORMAT,
        "entries": {p: [d, [list(parts) for parts in wanted]] for p, (d, wanted) in sorted(entries.items())},
    }
    fd, tmp_name = tempfile.mkstemp(prefix=".pygraph_cache.", suffix=".tmp", dir=cache_path.parent)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as fh:
            json.dump(payload, fh, separators=(",", ":"))
        os.replace(tmp_name, cache_path)
    except BaseException:
        try:
            os.unlink(tmp_name)
        except OSError:
            pass
        raise


def _cache_context(files, root):
    if Path(root).resolve() != REPO.resolve():
        return None, None, None, None
    from . import receipts
    py_files = [p for p in files if _is_py_source(p)]
    cache = _load_cache(CACHE_PATH)
    before = dict(cache)
    digests = receipts.git_index_digests(py_files, root) if py_files else {}
    return cache, before, digests, receipts.digest


def _edges_of(path, known, root, cache=None, digests=None, digest_fn=None):
    if not _is_py_source(path):
        return None
    dig = None
    if cache is not None:
        dig = (digests.get(path) if digests else None) or digest_fn(Path(root) / path)
        hit = cache.get(path)
        if hit is not None and hit[0] == dig:
            return _edges_from_wanted(path, hit[1], known)
    try:
        text = (Path(root) / path).read_text()
    except (OSError, UnicodeDecodeError):
        if cache is not None:
            cache.pop(path, None)
        return set()
    wanted = _import_parts(path, text)
    if wanted is None:
        if cache is not None:
            cache.pop(path, None)
        return set()
    if cache is not None and dig is not None and dig != "absent":
        cache[path] = (dig, wanted)
    return _edges_from_wanted(path, wanted, known)


def python_graph(files, root=REPO):
    """file -> the tracked Python files it imports (a module, or a name taken from a package)."""
    known = set(files)
    cache, before, digests, digest_fn = _cache_context(files, root)
    graph = {}
    for path in files:
        edges = _edges_of(path, known, root, cache, digests, digest_fn)
        if edges is not None:
            graph[path] = edges
    if cache is not None:
        for stale in [p for p in cache if p not in known]:
            cache.pop(stale, None)
        if cache != before:
            _save_cache(CACHE_PATH, cache)
    return graph


def python_deps(starts, files, root=REPO):
    """Lazy forward import graph containing only `starts` and the tracked Python files they transitively import."""
    known = set(files)
    cache, before, digests, digest_fn = _cache_context(files, root)
    graph = {}
    todo = [p for p in starts if p in known]
    while todo:
        path = todo.pop()
        if path in graph:
            continue
        edges = _edges_of(path, known, root, cache, digests, digest_fn)
        if edges is None:
            continue
        graph[path] = edges
        todo.extend(e for e in edges if e not in graph)
    if cache is not None:
        for stale in [p for p in cache if p not in known]:
            cache.pop(stale, None)
        if cache != before:
            _save_cache(CACHE_PATH, cache)
    return graph


def importers(graph, start):
    """Every file that imports one of `start`, however indirectly (start included)."""
    reverse = {}
    for path, edges in graph.items():
        for edge in edges:
            reverse.setdefault(edge, set()).add(path)
    found, todo = set(start), list(start)
    while todo:
        for path in reverse.get(todo.pop(), ()):
            if path not in found:
                found.add(path)
                todo.append(path)
    return found

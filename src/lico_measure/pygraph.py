"""Which Python file imports which: the graph the selection of tests walks (`lico_measure.testmap`), moved out of that module whole in M30-P08, when it had
no line left for a new rule. Nothing here knows of the test map or of Rust."""

import ast
import functools
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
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


def _edges_of(path, known, root):
    if not path.endswith(".py") or not (path.startswith("src/") or path.startswith("tests/")):
        return None
    try:
        text = (Path(root) / path).read_text()
    except (OSError, UnicodeDecodeError):
        return set()
    wanted = _import_parts(path, text)
    if wanted is None:
        return set()
    edges = set()
    for parts in wanted:
        for n in range(1, len(parts) + 1):               # `import a.b.c` runs a, a.b and a.b.c
            edges |= {c for c in _candidates(parts[:n]) if c in known}
    edges.discard(path)
    return edges


def python_graph(files, root=REPO):
    """file -> the tracked Python files it imports (a module, or a name taken from a package)."""
    known = set(files)
    graph = {}
    for path in files:
        edges = _edges_of(path, known, root)
        if edges is not None:
            graph[path] = edges
    return graph


def python_deps(starts, files, root=REPO):
    """Lazy forward import graph containing only `starts` and the tracked Python files they transitively import."""
    known = set(files)
    graph = {}
    todo = [p for p in starts if p in known]
    while todo:
        path = todo.pop()
        if path in graph:
            continue
        edges = _edges_of(path, known, root)
        if edges is None:
            continue
        graph[path] = edges
        todo.extend(e for e in edges if e not in graph)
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

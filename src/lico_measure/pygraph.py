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


@functools.lru_cache(maxsize=4096)
def _import_parts(path, text):
    """The dotted names a Python source imports, as lists of parts (`import a.b` is `["a", "b"]`; `from . import x` is made absolute from `path`), or None when the text does not parse.
    Parsing is what costs (about 1.8 s for the 520 Python files of this tree), and the answer depends on the text and the path only, so it is kept by both: a file that changed is another key."""
    try:
        tree = ast.parse(text, filename=path)
    except SyntaxError:
        return None
    package = path.rsplit("/", 1)[0].removeprefix("src/").split("/") if "/" in path else []
    wanted = []
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            wanted += [alias.name.split(".") for alias in node.names]
        elif isinstance(node, ast.ImportFrom):
            module = node.module.split(".") if node.module else []
            if node.level:
                module = package[:len(package) - node.level + 1] + module
            wanted.append(module)
            wanted += [module + [alias.name] for alias in node.names]
    return tuple(tuple(parts) for parts in wanted)


def python_graph(files, root=REPO):
    """file -> the tracked Python files it imports (a module, or a name taken from a package)."""
    known = set(files)
    graph = {}
    for path in files:
        if not path.endswith(".py") or not (path.startswith("src/") or path.startswith("tests/")):
            continue
        try:
            text = (Path(root) / path).read_text()
        except (OSError, UnicodeDecodeError):
            graph[path] = set()
            continue
        wanted = _import_parts(path, text)
        if wanted is None:
            graph[path] = set()
            continue
        edges = set()
        for parts in wanted:
            for n in range(1, len(parts) + 1):               # `import a.b.c` runs a, a.b and a.b.c
                edges |= {c for c in _candidates(parts[:n]) if c in known}
        edges.discard(path)
        graph[path] = edges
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

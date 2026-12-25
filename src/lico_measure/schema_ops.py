"""Which operations a change of the protocol's schema is about (M31-P02c).

`src/lico_protocol/v1.py` is imported, directly or not, by about a hundred test files: every test that speaks to a host validates what it sends and
what it gets. So one optional field added to one operation selected them all. But the schema is a table: `REQUESTS`, `REPLIES` and `INVENTORY` are
dict literals keyed by the name of the operation, the constants above them are the parts of those entries, and the functions under them look an
entry up by the name they are given (`REQUESTS[op]`). A test that never names an operation whose entry changed validates against entries that are
as they were.

`changed_ops(old, new)` says which entries a change reaches: the entries that differ, and the entries built from a constant that differs (followed
through the constants built from it). It answers None, and the selection is as wide as before, whenever the change is anything else: a function, an
import, a spread of another table, an operation more or fewer, or a constant that a function reads.

`namers(...)` are the files that name one of those operations in quotes, or use a changed constant or a changed table as a name of their code; the
selection takes the test files among them and the test files that import one of them.
"""
import ast
import re
from pathlib import Path

from .manifests import git_show

SCHEMA = "src/lico_protocol/v1.py"
REGISTRIES = ("INVENTORY", "REQUESTS", "REPLIES")
FIXTURE_TEXT = (".json", ".jsonl", ".txt", ".toml")
FIXTURE_MAX = 1 << 20


def _dump(node):
    return ast.dump(node, include_attributes=False)


def _names(node):
    return {n.id for n in ast.walk(node) if isinstance(n, ast.Name)}


def _top(tree):
    """The top of a module: the value of each name assigned once as `NAME = value`, and every other statement."""
    named, other = {}, []
    for node in tree.body:
        target = node.targets[0] if isinstance(node, ast.Assign) and len(node.targets) == 1 else node.target if isinstance(node, ast.AnnAssign) and node.value is not None else None
        if isinstance(target, ast.Name) and target.id not in named:
            named[target.id] = node.value
        else:
            other.append(node)
    return named, other


def _entries(node):
    """The entries of a table written as a dict literal with text keys, and its spreads (`**OTHER`); None for any other shape."""
    if not isinstance(node, ast.Dict):
        return None
    entries, spreads = {}, []
    for key, value in zip(node.keys, node.values):
        if key is None:
            spreads.append(value)
        elif isinstance(key, ast.Constant) and isinstance(key.value, str) and key.value not in entries:
            entries[key.value] = value
        else:
            return None
    return entries, spreads


def _looked_up_only(other):
    """Whether every statement outside the constants reads the tables only as `TABLE[name]`: a function that walks a table answers for every entry."""
    for node in other:
        subscripted = {id(n.value) for n in ast.walk(node) if isinstance(n, ast.Subscript)}
        if any(isinstance(n, ast.Name) and n.id in REGISTRIES and id(n) not in subscripted for n in ast.walk(node)):
            return False
    return True


def changed_ops(old_text, new_text):
    """(the operations whose entries the change reaches, the names a file may read them by) or None when the change is not one of entries and their parts."""
    try:
        (old, old_other), (new, new_other) = _top(ast.parse(old_text)), _top(ast.parse(new_text))
    except SyntaxError:
        return None
    if [_dump(n) for n in old_other] != [_dump(n) for n in new_other] or not _looked_up_only(new_other):
        return None
    ops, names, tables = set(), set(), set()
    for name in old.keys() | new.keys():
        a, b = old.get(name), new.get(name)
        if a is not None and b is not None and _dump(a) == _dump(b):
            continue
        if name not in REGISTRIES:
            names.add(name)
            continue
        was, now = a is not None and _entries(a), b is not None and _entries(b)
        if not was or not now or [_dump(s) for s in was[1]] != [_dump(s) for s in now[1]] or was[0].keys() != now[0].keys():
            return None                           # an operation more or fewer changes the list a host announces, which no test names by an operation
        ops |= {k for k in was[0].keys() | now[0].keys() if k not in was[0] or k not in now[0] or _dump(was[0][k]) != _dump(now[0][k])}
        tables.add(name)
    grew = True
    while grew:                                   # the constants built from a changed constant
        grew = False
        for name, value in new.items():
            if name not in names and name not in REGISTRIES and _names(value) & names:
                names.add(name)
                grew = True
    if any(_names(node) & names for node in new_other):
        return None                               # a function reads a changed constant: it may be for every operation
    for table in REGISTRIES:
        if table not in new:
            continue
        found = _entries(new[table])
        if found is None or any(_names(s) & names for s in found[1]):
            if found is None and not _names(new[table]) & names:
                continue
            return None
        reached = {k for k, v in found[0].items() if _names(v) & names}
        if reached:
            ops |= reached
            tables.add(table)
    grew = True
    while grew:                                   # the constants made from a table that changed (`ORACLE_OPS`) are read by their own name
        grew = False
        for name, value in new.items():
            if name not in tables and name not in names and _names(value) & tables:
                tables.add(name)
                grew = True
    return ops, names | tables


def reached(base, root):
    """`changed_ops` of the schema as it is against `base or HEAD`; None when it cannot be read, is as it was, or the change reaches nothing that has a name."""
    old = git_show(root, base or "HEAD", SCHEMA)
    try:
        new = (Path(root) / SCHEMA).read_text(encoding="utf-8")
    except OSError:
        return None
    found = None if old is None or old == new else changed_ops(old, new)
    return found if found and (found[0] or found[1]) else None


def _reads(text, words):
    """Whether the code of `text` uses one of `words` as a name: a comment or a text that only mentions a table reads nothing of it. A file that cannot be parsed counts as reading."""
    try:
        tree = ast.parse(text)
    except SyntaxError:
        return True
    for node in ast.walk(tree):
        found = node.id if isinstance(node, ast.Name) else node.attr if isinstance(node, ast.Attribute) else node.name if isinstance(node, ast.alias) else None
        if found in words:
            return True
    return False


def namers(ops, words, files, root):
    """The Python files (the schema apart) that name one of `ops` in quotes or one of `words` as a word, and the names of the fixture files that name one of `ops`."""
    if not ops and not words:
        return set(), set()
    quoted = [f"{q}{op}{q}" for op in ops for q in "\"'"]
    word = re.compile(r"\b(?:" + "|".join(map(re.escape, sorted(words))) + r")\b") if words else None
    python, fixtures = set(), set()
    for f in files:
        is_python = f.endswith(".py") and f.startswith(("src/", "tests/")) and f != SCHEMA
        is_fixture = f.startswith("tests/fixtures/") and f.endswith(FIXTURE_TEXT)
        if not (is_python or is_fixture):
            continue
        path = Path(root) / f
        try:
            if is_fixture and not is_python and path.stat().st_size > FIXTURE_MAX:
                continue
            text = path.read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        if is_python and (any(q in text for q in quoted) or (word is not None and word.search(text) and _reads(text, words))):
            python.add(f)
        elif is_fixture and any(q in text for q in quoted):
            fixtures.add(Path(f).name)
    return python, fixtures

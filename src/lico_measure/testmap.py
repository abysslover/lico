"""Which tests a change needs: the checked-in map (tests/testmap.toml) and the reading of `git diff`.

    python -m lico_measure.suite select --changed [BASE]

A changed file selects tests by what it is:
  a test file          itself, and every test file that imports it
  a Python source      the test files that import it, directly or through other modules
  a Rust source        `cargo test -p lico-host -p lico-gui --lib -- <module>::` for the module and for every module that uses it, plus the test
                       files that start a process running that code (the "areas" of the map)
  a file the map calls inert (a document)   nothing
  any change but an inert one      also the tests the map lists as `always` (guards that read the whole tree, cheap)
  any change at all                also the tests the map lists as `everywhere` (guards that read the text of every tracked file)
  anything else        EVERYTHING (default-deny): a file nobody declared is a file nobody can say is safe to skip
Imports are read from the source, not listed by hand; what the map lists is what a test starts (areas) and which modules run in
which process. Nothing is guessed from a file's name."""
import ast
import fnmatch
import functools
import re
import subprocess
import tomllib
from dataclasses import dataclass, field
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
HOSTD = "src/host/hostd/src/"
IMPORT_ROOTS = ("src/", "")         # PYTHONPATH=src:. - `lico_measure.x` lives under src/, `tests.x` under the root


@dataclass
class Selection:
    everything: bool = False
    files: set = field(default_factory=set)         # test files, repo-relative
    cargo: set = field(default_factory=set)         # cargo test filters; "" means the whole binary's tests
    acceptance: list = field(default_factory=list)  # the changed files that make the acceptance run due
    xtask: bool = False                             # the tools' own cargo tests (`cargo test -p lico-xtask`) are due
    components: set = field(default_factory=set)    # packages of `components/` whose own tests (`cargo xtask test NAME`) are due
    verify: bool = False                            # a receipt changed: `cargo xtask verify` is due (it names what no longer matches)
    reasons: list = field(default_factory=list)     # (changed file, why)
    warnings: list = field(default_factory=list)    # what the scan could not read and therefore assumed the worst of

    def tests(self, every_file):
        return sorted(every_file) if self.everything else sorted(self.files & set(every_file))


def glob_match(path, pattern):
    """fnmatch with `**` meaning any number of directories (`*` stops at a slash)."""
    out, i = "", 0
    while i < len(pattern):
        if pattern.startswith("**/", i):
            out, i = out + "(?:.*/)?", i + 3
        elif pattern.startswith("**", i):
            out, i = out + ".*", i + 2
        elif pattern[i] == "*":
            out, i = out + "[^/]*", i + 1
        elif pattern[i] == "?":
            out, i = out + "[^/]", i + 1
        else:
            out, i = out + re.escape(pattern[i]), i + 1
    return re.fullmatch(out, path) is not None


def load_map(root=REPO):
    return tomllib.loads((Path(root) / "tests" / "testmap.toml").read_text())


def git(root, *args):
    done = subprocess.run(["git", "-C", str(root), *args], capture_output=True, text=True)
    if done.returncode:
        raise SystemExit(f"git {' '.join(args)}: {done.stderr.strip()}")
    return done.stdout


def tracked(root=REPO):
    """Every file git knows plus the new ones it would add (not the ignored ones)."""
    return sorted(set(git(root, "ls-files", "-co", "--exclude-standard").splitlines()))


def changed(base=None, root=REPO):
    """The files changed in the working tree: staged and unstaged edits, new files, and what was committed since BASE.
    Both sides of a rename are listed, so a moved module also names the place it left."""
    names = set(git(root, "diff", "--no-renames", "--name-only", base or "HEAD").splitlines())
    names |= set(git(root, "ls-files", "--others", "--exclude-standard").splitlines())
    return sorted(names)


# --- Python imports -------------------------------------------------------------------------------------------

def _candidates(parts):
    for prefix in IMPORT_ROOTS:
        base = prefix + "/".join(parts)
        yield base + ".py"
        yield base + "/__init__.py"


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


# --- Rust modules ---------------------------------------------------------------------------------------------

GUI_SRC = "src/host/gui/src/"           # the window crate (`lico-gui`): everything in it is the one module `gui`, as it was before the crate was cut out
MAIN_SRC = "src/host/lico/src/main.rs"  # the executable (`lico`): the root that names the roles, so a change in it selects all, as `unified.rs` did
HOST_ROOT = HOSTD + "lib.rs"            # the library root (`lico-host`): the list of modules and which are pub, the same


def rust_module(path):
    """src/host/hostd/src/core.rs -> "core", src/host/gui/src/gui/ui.rs -> "gui" (the top-level module a file belongs to; the window crate is the module
    `gui`, the library root and the executable are `unified`); None if it is not one of the program's files."""
    if not path.endswith(".rs"):
        return None
    if path.startswith(GUI_SRC):
        return "gui"
    if path in (MAIN_SRC, HOST_ROOT):
        return "unified"
    if not path.startswith(HOSTD):
        return None
    return path.removeprefix(HOSTD).split("/")[0].removesuffix(".rs")


def test_homes(files, root=REPO):
    """{module of the map: the module its tests run under}. A file of the host's root that another file of the root declares by its path
    (`#[path = "pane_tests.rs"] mod tests;` in `pane.rs`) is a module of the map by its file name, `pane_tests`, but its tests are `pane::tests::...`:
    a filter of its own name matches none of them (`M28-P10`: a commit of such a file alone was refused because no test ran, and beside other filters
    its tests were left out). The root itself declares modules, not tests, and is not read."""
    homes = {}
    for f in files:
        if f.startswith(HOSTD) and f.endswith(".rs") and "/" not in f.removeprefix(HOSTD) and f != HOST_ROOT:
            try:
                text = (Path(root) / f).read_text(errors="replace")
            except OSError:
                continue
            for name in re.findall(r'#\[path = "([A-Za-z0-9_]+)\.rs"\]', text):
                homes[name] = f.removeprefix(HOSTD).removesuffix(".rs")
    return homes


def _group_heads(rest):
    """`rest` starts at the `{` of a `use` group: the first path segment of each item at the group's own level (what is nested deeper
    belongs to that item), or None where the group or an item is not a plain path (a glob, `self`, unbalanced braces)."""
    depth, current, items = 0, [], []
    for ch in rest:
        if ch == "{":
            depth += 1
            if depth == 1:
                continue
        elif ch == "}":
            depth -= 1
            if depth == 0:
                break
        elif ch == "," and depth == 1:
            items.append("".join(current))
            current = []
            continue
        current.append(ch)
    else:
        return None
    items.append("".join(current))
    heads = []
    for item in (i.strip() for i in items):
        if not item:                                                  # a trailing comma
            continue
        head = re.match(r"(\w+)(?:\s*$|\s*::|\s+as\b)", item)
        if head is None or head.group(1) in ("self", "super", "crate"):
            return None
        heads.append(head.group(1))
    return heads


def crate_names(text):
    """(the top-level modules a Rust source names through `crate::`, what it names in a shape this scan cannot read).
    Read: `crate::name::...` and a group `crate::{a, b::{c, d}, e as f}` in any layout. Comments are not code. Anything else after
    `crate::` (a glob, a path that continues on no name) is returned as unreadable, never skipped."""
    text = re.sub(r"//[^\n]*|/\*.*?\*/", " ", text, flags=re.S)
    names, unreadable = set(), []
    for match in re.finditer(r"\bcrate::", text):
        rest = text[match.end():]
        name = re.match(r"\w+", rest)
        if name:
            names.add(name.group(0))
        elif rest.startswith("{") and (heads := _group_heads(rest)) is not None:
            names |= set(heads)
        else:
            unreadable.append(text[match.start():match.end() + 24].split("\n")[0])
    return names, unreadable


def rust_names(files, root=REPO):
    """top-level module -> (every name its code puts after `crate::`, the first path the scan cannot read or None). The names are not only
    modules: a name the host's root re-exports from a component (`crate::core`) is among them."""
    texts = {}
    for path in files:
        module = rust_module(path)
        if module and not path.startswith(HOSTD + "bin/"):
            text = (Path(root) / path).read_text(errors="replace")
            if path.startswith(GUI_SRC):
                text = text.replace("lico_host::", "crate::")        # the window names the host through its crate: the same as `crate::name` was before the cut
            texts.setdefault(module, []).append(text)
    found = {}
    for module, parts in texts.items():
        used, bad = set(), []
        for text in parts:
            names, unread = crate_names(text)
            used |= names
            bad += unread
        found[module] = (used, bad[0] if bad else None)
    return found


def rust_uses(files, root=REPO, unreadable=None):
    """top-level module -> the top-level modules whose code it names with `crate::`. A module with a `crate::` path the scan cannot
    read is assumed to use every other module (default-deny: more is selected, never less) and is appended to `unreadable`."""
    names = rust_names(files, root)
    uses = {}
    for module, (used, bad) in names.items():
        uses[module] = (used & set(names)) - {module}
        if bad:
            uses[module] = set(names) - {module}
            if unreadable is not None:
                unreadable.append((module, bad))
    return uses


def root_reexports(files, root=REPO):
    """library crate (`lico_core`) -> the names the host's root re-exports from it (`pub use lico_core::{core, session};`), or None where the
    re-export is in a shape this scan cannot read (a glob, an alias). The other modules say `crate::core` for such a name, so the word
    `lico_core` is in the root alone: without this a change of that component would select the tests of no module that uses it."""
    if HOST_ROOT not in files:
        return {}
    text = re.sub(r"//[^\n]*|/\*.*?\*/", " ", (Path(root) / HOST_ROOT).read_text(errors="replace"), flags=re.S)
    found = {}
    for match in re.finditer(r"\bpub\s+use\s+(\w+)::", text):
        crate, rest = match.group(1), text[match.end():]
        if crate in ("crate", "self", "super"):
            continue
        statement = rest.split(";")[0]
        name = re.fullmatch(r"\s*(\w+)\s*", statement)
        heads = [name.group(1)] if name else _group_heads(rest) if rest.startswith("{") and " as " not in statement else None
        if heads is None or found.get(crate, set()) is None:
            found[crate] = None
        else:
            found.setdefault(crate, set()).update(heads)
    return found


def component_packages(files, root=REPO):
    """`components/<dir>/Cargo.toml` -> {directory: (package name, directories of the components it depends on by path)}."""
    found = {}
    for f in files:
        parts = f.split("/")
        if len(parts) == 3 and parts[0] == "components" and parts[2] == "Cargo.toml":
            manifest = tomllib.loads((Path(root) / f).read_text())
            deps = manifest.get("dependencies", {})
            found[parts[1]] = (manifest["package"]["name"], {d["path"].removeprefix("../") for d in deps.values() if isinstance(d, dict) and str(d.get("path", "")).startswith("../")})
    return found


def component_consumers(files, package, root=REPO):
    """The top-level modules of the program whose code names the library of this component (`lico_png`)."""
    word = re.compile(r"\b" + re.escape(package.replace("-", "_")) + r"\b")
    return {rust_module(f) for f in files if rust_module(f) and not f.startswith(HOSTD + "bin/") and word.search((Path(root) / f).read_text(errors="replace"))}


def component_users(files, package, names, reexports, root=REPO):
    """The modules that name the component: by its crate (`component_consumers`), or by a name the host's root re-exports from it
    (`names` is `rust_names`, `reexports` is `root_reexports`)."""
    users = component_consumers(files, package, root)
    crate = package.replace("-", "_")
    if crate in reexports:
        exported = reexports[crate]
        users |= {m for m, (used, bad) in names.items() if exported is None or bad or used & exported}
    return users


def rust_dependents(uses, module):
    """The module and every module that, directly or not, uses it."""
    found, todo = {module}, [module]
    while todo:
        target = todo.pop()
        for name, used in uses.items():
            if target in used and name not in found:
                found.add(name)
                todo.append(name)
    return found


# --- the selection --------------------------------------------------------------------------------------------

def select(paths, tmap=None, files=None, root=REPO):
    tmap = tmap or load_map(root)
    files = files if files is not None else tracked(root)
    test_files = [f for f in files if re.fullmatch(r"tests/test_[^/]+\.py", f)]
    graph = python_graph(files, root)
    unreadable = []
    uses = rust_uses(files, root, unreadable)
    names, reexports = rust_names(files, root), root_reexports(files, root)
    areas_of_file = tmap.get("areas", {})
    packages = component_packages(files, root)
    module_areas = tmap.get("rust", {}).get("modules", {})
    homes = test_homes(files, root)
    result = Selection()
    result.warnings = [f"rust module {m} names `{snippet}` in a shape the scan cannot read: assumed to use every module" for m, snippet in unreadable]

    def runs(test_file, areas):
        """Does this test file start a process that runs code of these areas? A file the map does not list is assumed to."""
        mine = areas_of_file.get(test_file)
        if mine is None:
            return True
        return bool(mine) if "*" in areas else bool(set(mine) & areas)

    def everything(path, why):
        result.everything = True
        result.xtask = True
        result.components |= {name for name, _ in packages.values()}
        result.cargo.add("")
        result.reasons.append((path, why))

    for path in paths:
        if any(glob_match(path, pattern) for pattern in tmap.get("acceptance", {}).get("triggers", [])):
            result.acceptance.append(path)
        inert = next((entry for entry in tmap.get("inert", []) if glob_match(path, entry["glob"])), None)
        module = rust_module(path)
        if path.startswith("components/") and path.endswith("/RECEIPT.json"):
            result.verify = True                                                         # a receipt is an output: its inputs are checked, no test runs for it
            result.reasons.append((path, "a receipt: verified against its inputs"))
        elif path.startswith("components/") and path.count("/") >= 2 and path.split("/")[1] in packages:
            name = packages[path.split("/")[1]][0]
            dependents = {d for d, (_, deps) in packages.items() if path.split("/")[1] in deps}   # components that depend on it: their own tests too
            result.components |= {name} | {packages[d][0] for d in dependents}
            consumers = component_users(files, name, names, reexports, root)
            affected = consumers                                                        # the modules that name it, their own tests only (the rule), not what uses them
            areas = set().union(*(set(module_areas.get(m, ["*"])) for m in affected)) if affected else set()
            result.cargo |= {f"{homes.get(m, m)}::" for m in sorted(affected)}
            result.files |= {f for f in test_files if runs(f, areas)} if affected else set()
            result.reasons.append((path, f"component {name}: its own tests; consumers {', '.join(sorted(consumers)) or 'none'}; their own tests only"))
            if (source := next((entry for entry in tmap.get("sources", []) if glob_match(path, entry["glob"])), None)):
                result.files |= importers(graph, set(source["tests"])) & set(test_files)   # a file of a component that a test of the product reads by path (a generated table)
                result.cargo |= set(source.get("cargo", []))
                result.reasons.append((path, f"read by path: {source['reason']}"))
        elif inert:
            result.reasons.append((path, f"inert: {inert['reason']}"))
        elif path.startswith("tools/xtask/"):
            result.xtask = True                                                          # the tools have tests of their own and nothing of the product reads them
            result.reasons.append((path, "the tools of the component rules: their own cargo tests"))
        elif any(glob_match(path, pattern) for pattern in tmap.get("rust", {}).get("everything", [])):
            if path in ("Cargo.toml", "Cargo.lock"):                                     # the workspace manifest and the lock are theirs too
                result.xtask = True
                result.components |= {name for name, _ in packages.values()}
            result.cargo.add("")
            result.files |= {f for f in test_files if runs(f, {"*"})}                   # a build input: every test that runs the binary
            result.reasons.append((path, "build input of the binary: the whole binary's tests"))
        elif (source := next((entry for entry in tmap.get("sources", []) if glob_match(path, entry["glob"])), None)):
            hit = importers(graph, set(source["tests"])) & set(test_files)
            result.files |= hit
            result.cargo |= set(source.get("cargo", []))                                # unit tests that read it with include_str!
            result.reasons.append((path, f"read by path: {source['reason']}"))
        elif module is not None and module in module_areas:
            dependents = rust_dependents(uses, module)
            areas = set().union(*(set(module_areas.get(m, ["*"])) for m in dependents))
            result.cargo |= {f"{homes.get(m, m)}::" for m in sorted(dependents)}
            result.files |= {f for f in test_files if runs(f, areas)}
            result.reasons.append((path, f"rust module {module}; used by {', '.join(sorted(dependents - {module})) or 'nothing'}; areas {', '.join(sorted(areas))}"))
        elif module is not None and module not in module_areas and not (Path(root) / path).exists():
            # a file of a module that has left the tree (it became a component): what named it changed in the same commit, or the build says so
            result.reasons.append((path, f"inert: a removed file of rust module {module}, which is no longer in the map"))
        elif module is not None:
            everything(path, f"rust module {module} is not in the map")
        elif path.startswith("tests/fixtures/"):
            # a fixture is named by its file name in the test that reads it; the tests that import that test come with it
            hit = importers(graph, {f for f in test_files if Path(path).name in (Path(root) / f).read_text(errors="replace")}) & set(test_files)
            if hit:
                result.files |= hit
                result.reasons.append((path, f"fixture named by {len(hit)} test file(s)"))
            else:
                everything(path, "a fixture no test file names")
        elif path in graph:
            hit = {f for f in importers(graph, {path}) if f in test_files}
            if hit:
                result.files |= hit
                result.reasons.append((path, f"imported (directly or not) by {len(hit)} test file(s)"))
            else:
                everything(path, "a Python file no test imports and the map does not call inert")
        else:
            everything(path, "not in the map (default-deny)")
    if any(not r[1].startswith("inert") for r in result.reasons):
        result.files |= set(tmap.get("always", {}).get("tests", [])) & set(test_files)       # the cheap guards that read the whole tree
    if paths:
        result.files |= set(tmap.get("everywhere", {}).get("tests", [])) & set(test_files)     # guards that read every tracked file: any change, an inert one too
    gone = sorted(p for p in paths if not (Path(root) / p).exists())
    readers = set(tmap.get("tree", {}).get("tests", [])) & set(test_files)
    if gone and readers:
        result.files |= readers                                                          # the tests that read which files exist
        result.reasons.append((gone[0], f"left the tree ({len(gone)} file(s)): the tests that read which files exist"))
    if result.everything:
        result.files |= set(test_files)
    return result


def render(result, every_file):
    lines = [f"# warning: {w}" for w in result.warnings]
    lines += [f"# {reason[1]}  <- {reason[0]}" for reason in result.reasons]
    if result.cargo:
        lines.append("cargo " + ("(all unit tests)" if "" in result.cargo else " ".join(sorted(result.cargo))))
    if result.xtask:
        lines.append("cargo -p lico-xtask (the tools' own tests)")
    lines += [f"cargo xtask test {name} (a component's own tests)" for name in sorted(result.components)]
    if result.verify:
        lines.append("cargo xtask verify (a receipt changed)")
    lines += result.tests(every_file)
    if result.acceptance:
        lines.append("# acceptance run due (python -m lico_measure.suite acceptance): " + ", ".join(result.acceptance))
    return "\n".join(lines)

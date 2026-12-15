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


@functools.lru_cache(maxsize=4096)      # by the text itself, never by the file: the selection asks for the same sources once for each component (M29-P13)
def _clean_rs(text):
    return re.sub(r"//[^\n]*|/\*.*?\*/", " ", text, flags=re.S)


def glob_match(path, pattern):
    """fnmatch with `**` meaning any number of directories (`*` stops at a slash)."""
    out, i = "", 0
    while i < len(pattern):
        if pattern.startswith("**/", i):
            out, i = out + "(?:.*/)?", i + 3
        elif pattern.startswith("**", i):
            out, i = out + ".*", i + 2
        elif pattern[i] in "*?":
            out, i = out + ("[^/]*" if pattern[i] == "*" else "[^/]"), i + 1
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
    return sorted(names | set(git(root, "ls-files", "--others", "--exclude-standard").splitlines()))


# --- Python imports -------------------------------------------------------------------------------------------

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


# --- Rust modules ---------------------------------------------------------------------------------------------

GUI_SRC = "src/host/gui/src/"           # the window crate (`lico-gui`): spine files stay `gui`, submodules split as `gui_<submod>`
GUI_DIR = GUI_SRC + "gui/"
GUI_SPINE = {"mod", "ui", "ui_compose", "ui_pixels", "events", "wire", "update"}
GUI_HUBS = {"gui_panel", "gui_jobs", "gui_controls", "gui_scroll_oracle", "gui_sidebar", "gui_sidebar_render", "gui_toolbar", "gui_menu", "gui_editor", "gui_transcript", "gui_confirm"}
MAIN_SRC = "src/host/lico/src/main.rs"  # the executable (`lico`): the root that names the roles, so a change in it selects all, as `unified.rs` did
HOST_ROOT = HOSTD + "lib.rs"            # the library root (`lico-host`): the list of modules and which are pub, the same
CARGO_MANIFESTS = {"Cargo.toml", "Cargo.lock", "src/host/hostd/Cargo.toml", "src/host/gui/Cargo.toml", "src/host/lico/Cargo.toml"}
VERSION_ONLY_TESTS = {"tests/test_version_rules.py", "tests/test_control_parity.py", "tests/test_identity.py", "tests/test_single_executable.py"}


def rust_module(path):
    """src/host/hostd/src/core.rs -> "core", src/host/gui/src/gui/ui.rs -> "gui",
    src/host/gui/src/gui/sandbox_ui.rs -> "gui_sandbox_ui" (the top-level module a file belongs to;
    the GUI spine files and lib.rs stay `gui`, the library root and the executable are `unified`);
    None if it is not one of the program's files."""
    if not (path := path).endswith(".rs"):
        return None
    if path.startswith(GUI_DIR):
        rel = path.removeprefix(GUI_DIR)
        stem = rel.split("/")[0] if "/" in rel else rel.removesuffix(".rs")
        return "gui" if "/" not in rel and stem in GUI_SPINE else "gui_" + stem
    if path.startswith(GUI_SRC):
        return "gui"
    if path in (MAIN_SRC, HOST_ROOT):
        return "unified"
    if not path.startswith(HOSTD):
        return None
    if path.startswith(HOSTD + "ipc/"):
        return "ipc_" + path.removeprefix(HOSTD + "ipc/").split("/")[0].removesuffix(".rs")
    return path.removeprefix(HOSTD).split("/")[0].removesuffix(".rs")


def _resolve_mod(parent_file, rel, ident, dir_prefix=None):
    parent = Path(parent_file).parent
    if rel:
        return [(parent / rel).as_posix()]
    base_dir = Path(dir_prefix) if dir_prefix else (parent if parent_file.endswith(("/mod.rs", "/lib.rs", "/main.rs")) else Path(parent_file.removesuffix(".rs")))
    return [(base_dir / f"{ident}.rs").as_posix(), (base_dir / ident / "mod.rs").as_posix()]


def _submod_homes(entry_file, entry_rpath, dir_prefix, files, root=REPO):
    """{submod: Rust test path prefix} by walking `mod` and `#[path = "..."]` declarations from `entry_file`."""
    known, paths = set(files), {}
    if entry_file not in known:
        return paths
    queue, seen = [(entry_file, entry_rpath)], {entry_file}
    path_pat = re.compile(r'#\[path\s*=\s*"([^"]+\.rs)"\](?:\s*#\[[^\]]*\])*\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;')
    plain_pat = re.compile(r'(?m)^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;')
    while queue:
        fpath, rpath = queue.pop(0)
        try:
            cleaned = re.sub(r"//[^\n]*|/\*.*?\*/", " ", (Path(root) / fpath).read_text(errors="replace"), flags=re.S)
        except OSError:
            continue
        declared_by_path = set()
        for rel_file, ident in path_pat.findall(cleaned):
            declared_by_path.add(ident)
            child, child_rpath = _resolve_mod(fpath, rel_file, ident)[0], f"{rpath}::{ident}"
            if (mod_name := rust_module(child)) and mod_name != entry_rpath:
                paths[mod_name] = child_rpath
            if child in known and child not in seen:
                seen.add(child)
                queue.append((child, child_rpath))
        if fpath == entry_file:
            for ident in plain_pat.findall(cleaned):
                if ident in declared_by_path:
                    continue
                for candidate in _resolve_mod(fpath, None, ident, dir_prefix):
                    if candidate in known:
                        child_rpath = f"{entry_rpath}::{ident}"
                        if (mod_name := rust_module(candidate)) and mod_name != entry_rpath:
                            paths[mod_name] = child_rpath
                        if candidate not in seen:
                            seen.add(candidate)
                            queue.append((candidate, child_rpath))
                        break
    return paths


def gui_homes(files, root=REPO):
    return _submod_homes(GUI_DIR + "mod.rs", "gui", GUI_DIR, files, root)


def ipc_homes(files, root=REPO):
    return _submod_homes(HOSTD + "ipc.rs", "ipc", HOSTD + "ipc/", files, root)


def rust_filter(module, homes, g_homes, i_homes=()):
    """Cargo `--` test filter for a module name."""
    if module in homes:
        return f"{homes[module]}::"
    if module in g_homes:
        return f"{g_homes[module]}::"
    if module in i_homes:
        return f"{i_homes[module]}::"
    if module.startswith(("gui_", "ipc_")):
        prefix, sep, rest = module.partition("_")
        return f"{prefix}::{rest}::"
    return f"{module}::"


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
    text = _clean_rs(text)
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


def _super_refs(cleaned, rpath, rpath_to_mod, fallback_to_base=True):
    """Extract sibling submodule dependencies from `super::...` using `rpath_to_mod`."""
    refs, parts = set(), rpath.split("::")
    for match in re.finditer(r"\b((?:super::)+)([A-Za-z0-9_:{},\s*]+)", cleaned):
        depth = match.group(1).count("super::")
        if depth >= len(parts):
            continue
        base_rpath, rest = "::".join(parts[:-depth]), match.group(2).strip()
        if rest.startswith("*"):
            if (mod := rpath_to_mod.get(base_rpath)) is not None:
                refs.add(mod)
        elif rest.startswith("{"):
            refs |= {m for h in (_group_heads(rest) or ()) if (m := rpath_to_mod.get(f"{base_rpath}::{h}")) is not None}
        else:
            segs = re.findall(r"[A-Za-z_]\w*", rest.split(";")[0])
            for idx in range(len(segs), 0, -1):
                if (mod := rpath_to_mod.get(f"{base_rpath}::" + "::".join(segs[:idx]))) is not None:
                    refs.add(mod)
                    break
            else:
                if fallback_to_base and (mod := rpath_to_mod.get(base_rpath)) is not None:
                    refs.add(mod)
    return refs


def _gui_refs(text, rpath, gui_mods, g_rpath_to_mod):
    """Extract sibling `gui_<submod>` dependencies from `crate::gui::...` and `super::...` inside a non-spine GUI file."""
    cleaned = _clean_rs(text)
    refs = set()
    for match in re.finditer(r"\bcrate::gui::([A-Za-z0-9_:{},\s*]+)", cleaned):
        for token in re.findall(r"[A-Za-z_]\w*", match.group(1)):
            if (cand := f"gui_{token}") in gui_mods:
                refs.add(cand)
                break
    return refs | _super_refs(cleaned, rpath, g_rpath_to_mod, fallback_to_base=False)


def _ipc_refs(text, rpath, rpath_to_mod):
    """Extract sibling `ipc_<submod>` dependencies from `super::...` inside `src/host/hostd/src/ipc/*.rs`."""
    return _super_refs(_clean_rs(text), rpath, rpath_to_mod)


def _py_ast_unchanged(path, base, root):
    """True when `path` is a `.py` file whose text differs from `base or HEAD` ONLY in comments/whitespace."""
    if not path.endswith(".py") or (old_text := _git_show(root, base or "HEAD", path)) is None:
        return False
    try:
        new_text = (Path(root) / path).read_text(encoding="utf-8")
        return old_text != new_text and ast.dump(ast.parse(old_text, filename=path), include_attributes=False) == ast.dump(ast.parse(new_text, filename=path), include_attributes=False)
    except (OSError, UnicodeDecodeError, SyntaxError):
        return False


@functools.lru_cache(maxsize=4096)
def _strip_inline_cfg_tests(text):
    """Strip inline `#[cfg(test)] ... mod <ident> { ... }` blocks from comment-cleaned Rust source."""
    out, i, n, pat = [], 0, len(text), re.compile(r"#\[cfg\(test\)\](?:\s*#\[[^\]]*\])*\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*\{")
    while i < n and (m := pat.search(text, i)):
        out.append(text[i:m.start()])
        j, depth = m.end() - 1, 0
        while j < n:
            if text[j] == '"':
                j += 1
                while j < n and text[j] != '"':
                    j += 2 if text[j] == '\\' else 1
            elif text[j] in "{}":
                depth += 1 if text[j] == "{" else -1
                if depth == 0:
                    j += 1
                    break
            j += 1
        out.append(" "); i = j
    return "".join(out) + text[i:]


def cfg_test_files(files, root=REPO):
    """Host/GUI `.rs` files declared under `#[cfg(test)] mod ...;` (including nested submodules inside them)."""
    known, found = set(files), set()
    pat = re.compile(r"#\[cfg\(test\)\](?:\s*#\[[^\]]*\])*\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;")
    mod_pat = re.compile(r'(?:#\[path\s*=\s*"([^"]+)"\](?:\s*#\[[^\]]*\])*\s*)?(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;')
    path_attr = re.compile(r'#\[path\s*=\s*"([^"]+)"\]')
    for f in files:
        if f.endswith(".rs") and not f.startswith(("components/", "tools/")):
            for m in pat.finditer(_clean_rs((Path(root) / f).read_text(errors="replace"))):
                pa = path_attr.search(m.group(0))
                found |= {c for c in _resolve_mod(f, pa.group(1) if pa else None, m.group(1)) if c in known}
    todo = sorted(found)
    while todo:
        cur = todo.pop()
        for rel, ident in mod_pat.findall(_clean_rs((Path(root) / cur).read_text(errors="replace"))):
            for c in (c for c in _resolve_mod(cur, rel, ident) if c in known and c not in found):
                found.add(c); todo.append(c)
    return found


def rust_names(files, root=REPO, include_tests=False):
    """top-level module -> (every name its code puts after `crate::`, the first path the scan cannot read or None)."""
    texts = {}
    gui_mods = {rust_module(f) for f in files if rust_module(f) and rust_module(f).startswith("gui_")}
    g_homes, i_homes = gui_homes(files, root), ipc_homes(files, root)
    g_rpath_to_mod = {f"gui::{m.removeprefix('gui_')}": m for m in gui_mods} | {v: k for k, v in g_homes.items()}
    i_rpath_to_mod = {v: k for k, v in i_homes.items()}
    cfg_test = set() if include_tests else cfg_test_files(files, root)
    for path in files:
        module = rust_module(path)
        if module and not path.startswith(HOSTD + "bin/") and path not in cfg_test:
            raw = (Path(root) / path).read_text(errors="replace")
            if not include_tests:
                raw = _strip_inline_cfg_tests(_clean_rs(raw))
            texts.setdefault(module, []).append((path, raw, raw.replace("lico_host::", "crate::") if path.startswith(GUI_SRC) else raw))
    found = {}
    for module, parts in texts.items():
        used, bad = set(), []
        for path, raw, text in parts:
            names, unread = crate_names(text)
            used |= names
            bad += unread
            if module.startswith("gui_") and module not in GUI_HUBS and path.startswith(GUI_DIR):
                used |= _gui_refs(raw, g_homes.get(module, f"gui::{module.removeprefix('gui_')}"), gui_mods, g_rpath_to_mod)
            elif module.startswith("ipc_") and path.startswith(HOSTD + "ipc/"):
                used |= _ipc_refs(raw, i_homes.get(module, f"ipc::{module.removeprefix('ipc_')}"), i_rpath_to_mod)
        if module.startswith("gui_"):
            used.discard("gui")
        if module == "gui_browser_view":
            used.add("gui_browser_pages")
        elif module == "gui_newsession":
            used |= {"gui_bot_here", "gui_newsession_local"}
        found[module] = (used, bad[0] if bad else None)
    return found


def _rust_uses_from(names, unreadable=None):
    uses = {}
    for module, (used, bad) in names.items():
        uses[module] = (set(names) - {module}) if bad else (used & set(names)) - {module}
        if bad and unreadable is not None:
            unreadable.append((module, bad))
    return uses


def rust_uses(files, root=REPO, unreadable=None, include_tests=False):
    """top-level module -> the top-level modules whose code it names with `crate::`."""
    return _rust_uses_from(rust_names(files, root, include_tests=include_tests), unreadable)


def root_reexports(files, root=REPO):
    """library crate (`lico_core`) -> the names the host's root re-exports from it (`pub use lico_core::{core, session};`), or None where the
    re-export is in a shape this scan cannot read (a glob, an alias). The other modules say `crate::core` for such a name, so the word
    `lico_core` is in the root alone: without this a change of that component would select the tests of no module that uses it."""
    if HOST_ROOT not in files:
        return {}
    text = _clean_rs((Path(root) / HOST_ROOT).read_text(errors="replace"))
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


def _component_submods(comp_dir, path, files, root=REPO):
    """Submodules of `components/<comp_dir>/src/` affected by `path`, or None to fall back to all crate consumers."""
    prefix = f"components/{comp_dir}/src/"
    lib_path = prefix + "lib.rs"
    if not path.startswith(prefix) or path == lib_path or lib_path not in files:
        return None
    rel = path.removeprefix(prefix)
    submod = rel.split("/")[0].removesuffix(".rs")
    lib_clean = re.sub(r"//[^\n]*|/\*.*?\*/", " ", (Path(root) / lib_path).read_text(errors="replace"), flags=re.S)
    src_files = [f for f in files if f.startswith(prefix) and f.endswith(".rs") and f != lib_path and not f.endswith(("_tests.rs", "/tests.rs", "/test_support.rs")) and "/tests/" not in f]
    mods, todo = {submod}, [submod]
    while todo:
        cur = todo.pop()
        if not re.search(rf"\bpub\s+mod\s+{re.escape(cur)}\s*;", lib_clean) or re.search(rf"\bpub\s+use\s+(?:crate::|self::)?{re.escape(cur)}\b", lib_clean):
            return None
        for sf in src_files:
            sib = sf.removeprefix(prefix).split("/")[0].removesuffix(".rs")
            if sib not in mods:
                txt = re.sub(r"//[^\n]*|/\*.*?\*/", " ", (Path(root) / sf).read_text(errors="replace"), flags=re.S)
                if re.search(rf"\b{re.escape(cur)}\b", txt):
                    mods.add(sib)
                    todo.append(sib)
    return frozenset(mods)


def component_consumers(files, package, root=REPO, submods=None, include_tests=True):
    """The top-level modules of the program whose code names the library of this component (`lico_png`)."""
    crate = package.replace("-", "_")
    cfg_test = set() if include_tests else cfg_test_files(files, root)
    if submods:
        alts = "|".join(re.escape(s) for s in sorted(submods))
        pat = re.compile(rf"\b{re.escape(crate)}(?:::(?:{alts}\b|\{{[^}}]*\b(?:{alts})\b|\*)|\s+as\b|\s*;)")
    else:
        pat = re.compile(rf"\b{re.escape(crate)}\b")
    out = set()
    for f in files:
        mod = rust_module(f)
        if not mod or f.startswith(HOSTD + "bin/") or f in cfg_test:
            continue
        text = (Path(root) / f).read_text(errors="replace")
        if crate not in text:
            continue
        if not include_tests:
            text = _strip_inline_cfg_tests(_clean_rs(text))
        if pat.search(text):
            out.add(mod)
    return out


def component_users(files, package, names, reexports, root=REPO, submods=None, include_tests=True):
    """The modules that name the component: by its crate (`component_consumers`), or by a name the host's root re-exports from it
    (`names` is `rust_names`, `reexports` is `root_reexports`)."""
    users = component_consumers(files, package, root, submods=submods, include_tests=include_tests)
    crate = package.replace("-", "_")
    if crate in reexports:
        exported = reexports[crate]
        wanted = None if exported is None else (exported & submods if submods else exported)
        users |= {m for m, (used, bad) in names.items() if wanted is None or bad or used & wanted}
        if "unified" in users:
            root_pat = rf"\b(?:{'|'.join(re.escape(w) for w in sorted(wanted))})\b" if wanted else rf"\b{re.escape(crate)}\b"
            def _direct_root_hit(path):
                text = _clean_rs((Path(root) / path).read_text(errors="replace"))
                if path == HOST_ROOT:
                    text = re.sub(rf"\bpub\s+use\s+{re.escape(crate)}::[^;]*;", " ", text)
                return bool(re.search(root_pat, text))
            if not any(_direct_root_hit(f) for f in files if f in (MAIN_SRC, HOST_ROOT)):
                users.discard("unified")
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


def _git_show(root, rev, path):
    done = subprocess.run(["git", "-C", str(root), "show", f"{rev}:{path}"], capture_output=True, text=True)
    return done.stdout if done.returncode == 0 else None


def _is_internal_lico_dep(name, spec):
    return (name == "lico" or name.startswith("lico-")) and isinstance(spec, dict) and "path" in spec and "git" not in spec and "registry" not in spec


def _strip_version(spec):
    return {k: v for k, v in spec.items() if k != "version"} if isinstance(spec, dict) else spec


def _classify_manifest_diff(path, base, root, files, names, reexports):
    """Return ('version_only', caller_modules) when `path` differs from `base or HEAD` ONLY in
    package/internal-path versions or workspace members; otherwise None (fall back to full build input)."""
    old_text = _git_show(root, base or "HEAD", path)
    try:
        new_text = (Path(root) / path).read_text(errors="replace")
        if old_text is None or old_text == new_text:
            return None
        old, new = tomllib.loads(old_text), tomllib.loads(new_text)
    except (OSError, tomllib.TOMLDecodeError):
        return None
    if path == "Cargo.toml":
        ok = "workspace" in old and "workspace" in new and {k: v for k, v in old.items() if k != "workspace"} == {k: v for k, v in new.items() if k != "workspace"} and {k: v for k, v in old["workspace"].items() if k != "members"} == {k: v for k, v in new["workspace"].items() if k != "members"}
        return ("version_only", set()) if ok else None
    if path == "Cargo.lock":
        if old.get("version") != new.get("version"):
            return None
        def split_lock(doc):
            ext, intern = [], {}
            for p in doc.get("package", []):
                nm = p.get("name", "")
                if "source" in p or "checksum" in p or (nm != "lico" and not nm.startswith("lico-")):
                    ext.append((nm, p.get("version"), p.get("source"), p.get("checksum"), tuple(sorted(p.get("dependencies", [])))))
                else:
                    intern[nm] = sorted(d for d in p.get("dependencies", []) if not d.split(" ")[0].startswith("lico"))
            return sorted(ext), intern
        eo, io = split_lock(old)
        en, in_ = split_lock(new)
        return None if eo != en or any(io[k] != in_[k] for k in set(io) & set(in_)) else ("version_only", set())
    dep_keys = ("dependencies", "dev-dependencies", "build-dependencies")
    ignore = {"package", *dep_keys}
    if {k: v for k, v in old.items() if k not in ignore} != {k: v for k, v in new.items() if k not in ignore} or {k: v for k, v in old.get("package", {}).items() if k != "version"} != {k: v for k, v in new.get("package", {}).items() if k != "version"}:
        return None
    changed_int = set()
    for sec in dep_keys:
        od, nd = old.get(sec, {}), new.get(sec, {})
        for dep in set(od) | set(nd):
            if dep in od and dep in nd:
                both = _is_internal_lico_dep(dep, od[dep]) and _is_internal_lico_dep(dep, nd[dep])
                if (_strip_version(od[dep]) != _strip_version(nd[dep])) if both else (od[dep] != nd[dep]):
                    return None
            elif _is_internal_lico_dep(dep, nd[dep] if dep in nd else od[dep]):
                changed_int.add(dep)
            else:
                return None
    callers = {"unified"} if path == "src/host/lico/Cargo.toml" and changed_int else set()
    if path != "src/host/lico/Cargo.toml":
        for dep in changed_int:
            users = component_users(files, dep, names, reexports, root)
            callers |= {m for m in users if m == "gui" or m.startswith("gui_")} if path == "src/host/gui/Cargo.toml" else users
    return ("version_only", callers)


def scan_index(files, root=REPO, unreadable=None):
    graph, names, test_names = python_graph(files, root), rust_names(files, root, include_tests=False), rust_names(files, root, include_tests=True)
    reexports, cfg_test, packages = root_reexports(files, root), cfg_test_files(files, root), component_packages(files, root)
    mod_files = {}
    for f in files:
        if (m := rust_module(f)):
            mod_files.setdefault(m, []).append(f)
    pure_test_mods = {m for m, fs in mod_files.items() if all(f in cfg_test for f in fs)}
    return (graph, names, test_names, _rust_uses_from(names, unreadable), _rust_uses_from(test_names), reexports, cfg_test, packages, pure_test_mods, test_homes(files, root), gui_homes(files, root), ipc_homes(files, root))


def select(paths, tmap=None, files=None, root=REPO, base=None, _index=None):
    tmap = tmap or load_map(root)
    files = files if files is not None else tracked(root)
    test_files = [f for f in files if re.fullmatch(r"tests/test_[^/]+\.py", f)]
    unreadable = []
    graph, names, test_names, uses, test_uses, reexports, cfg_test, packages, pure_test_mods, homes, g_homes, i_homes = _index or scan_index(files, root, unreadable)
    areas_of_file, module_areas = tmap.get("areas", {}), tmap.get("rust", {}).get("modules", {})
    result = Selection(warnings=[f"rust module {m} names `{s}` in a shape the scan cannot read: assumed to use every module" for m, s in unreadable])

    def runs(test_file, areas):
        mine = areas_of_file.get(test_file)
        return True if mine is None else (bool(mine) if "*" in areas else bool(set(mine) & areas))

    def everything(path, why):
        result.everything = result.xtask = True
        result.components |= {name for name, _ in packages.values()}
        result.cargo.add("")
        result.reasons.append((path, why))

    for path in paths:
        if any(glob_match(path, pattern) for pattern in tmap.get("acceptance", {}).get("triggers", [])):
            result.acceptance.append(path)
        inert = next((entry for entry in tmap.get("inert", []) if glob_match(path, entry["glob"])), None)
        module = rust_module(path)
        if path.startswith("components/") and path.endswith("/RECEIPT.json"):
            result.verify = True
            result.reasons.append((path, "a receipt: verified against its inputs"))
        elif path.startswith("components/") and path.count("/") >= 2 and path.split("/")[1] in packages:
            comp_dir = path.split("/")[1]
            name = packages[comp_dir][0]
            dependents = {d for d, (_, deps) in packages.items() if comp_dir in deps}
            if path.endswith(("_tests.rs", "/tests.rs", "/test_support.rs")) or "/src/tests/" in path:
                result.components.add(name)
                result.reasons.append((path, f"component {name} unit test: its own tests only"))
            elif path.endswith(".md") or path.startswith(f"components/{comp_dir}/tests/"):
                result.components |= {name} | {packages[d][0] for d in dependents}
                result.reasons.append((path, f"component {name} test/doc: component tests only"))
            else:
                result.components |= {name} | {packages[d][0] for d in dependents}
                submods = _component_submods(comp_dir, path, files, root)
                prod_users = component_users(files, name, names, reexports, root, submods=submods, include_tests=False)
                cargo_users = component_users(files, name, test_names, reexports, root, submods=submods, include_tests=True)
                areas = set().union(*(set(module_areas.get(m, ["*"])) for m in prod_users)) if prod_users else set()
                result.cargo |= {rust_filter(m, homes, g_homes, i_homes) for m in sorted(cargo_users)}
                result.files |= {f for f in test_files if runs(f, areas)} if prod_users else set()
                result.reasons.append((path, f"component {name}: its own tests; consumers {', '.join(sorted(cargo_users)) or 'none'}; their own tests only"))
            if (source := next((entry for entry in tmap.get("sources", []) if glob_match(path, entry["glob"])), None)):
                result.files |= importers(graph, set(source["tests"])) & set(test_files)
                result.cargo |= set(source.get("cargo", []))
                result.reasons.append((path, f"read by path: {source['reason']}"))
        elif inert:
            result.reasons.append((path, f"inert: {inert['reason']}"))
        elif path.startswith("tools/xtask/"):
            result.xtask = True
            result.reasons.append((path, "the tools of the component rules: their own cargo tests"))
        elif path in CARGO_MANIFESTS and (smart := _classify_manifest_diff(path, base, root, files, names, reexports)) is not None:
            result.verify = True
            result.cargo |= {rust_filter(m, homes, g_homes, i_homes) for m in sorted(smart[1])}
            result.files |= VERSION_ONLY_TESTS & set(test_files)
            result.reasons.append((path, "manifest version/member/internal-path change only: version, parity, identity, and receipt verification"))
        elif any(glob_match(path, pattern) for pattern in tmap.get("rust", {}).get("everything", [])):
            if path in ("Cargo.toml", "Cargo.lock"):
                result.xtask = True
                result.components |= {name for name, _ in packages.values()}
            result.cargo.add("")
            result.files |= {f for f in test_files if runs(f, {"*"})}
            result.reasons.append((path, "build input of the binary: the whole binary's tests"))
        elif (source := next((entry for entry in tmap.get("sources", []) if glob_match(path, entry["glob"])), None)):
            result.files |= importers(graph, set(source["tests"])) & set(test_files)
            result.cargo |= set(source.get("cargo", []))
            result.reasons.append((path, f"read by path: {source['reason']}"))
        elif module is not None and module in module_areas:
            if path in cfg_test:
                cargo_deps = rust_dependents(test_uses, module) if module in pure_test_mods else {module}
                result.cargo |= {rust_filter(m, homes, g_homes, i_homes) for m in sorted(cargo_deps)}
                result.reasons.append((path, f"cfg(test) rust module {module}; unit tests only"))
            else:
                prod_deps, cargo_deps = rust_dependents(uses, module), rust_dependents(test_uses, module)
                areas = set().union(*(set(module_areas.get(m, ["*"])) for m in prod_deps))
                result.cargo |= {rust_filter(m, homes, g_homes, i_homes) for m in sorted(cargo_deps)}
                result.files |= {f for f in test_files if runs(f, areas)}
                result.reasons.append((path, f"rust module {module}; used by {', '.join(sorted(prod_deps - {module})) or 'nothing'}; areas {', '.join(sorted(areas))}"))
        elif (gone_mod := module or (path.removeprefix(HOSTD).split("/")[0].removesuffix(".rs") if path.startswith(HOSTD) else None)) is not None and gone_mod not in module_areas and not (Path(root) / path).exists():
            result.reasons.append((path, f"inert: a removed file of rust module {gone_mod}, which is no longer in the map"))
        elif module is not None:
            everything(path, f"rust module {module} is not in the map")
        elif path.startswith("tests/fixtures/"):
            hit = importers(graph, {f for f in test_files if Path(path).name in (Path(root) / f).read_text(errors="replace")}) & set(test_files)
            if hit:
                result.files |= hit
                result.reasons.append((path, f"fixture named by {len(hit)} test file(s)"))
            else:
                everything(path, "a fixture no test file names")
        elif path in graph:
            if _py_ast_unchanged(path, base, root):
                if path in test_files:
                    result.files.add(path)
                result.reasons.append((path, "comment/formatting-only Python edit: no semantic change (importers omitted)"))
            else:
                hit = {f for f in importers(graph, {path}) if f in test_files}
                if hit:
                    result.files |= hit
                    result.reasons.append((path, f"imported (directly or not) by {len(hit)} test file(s)"))
                else:
                    everything(path, "a Python file no test imports and the map does not call inert")
        else:
            everything(path, "not in the map (default-deny)")
    if any(not r[1].startswith("inert") for r in result.reasons):
        result.files |= set(tmap.get("always", {}).get("tests", [])) & set(test_files)
    if paths:
        result.files |= set(tmap.get("everywhere", {}).get("tests", [])) & set(test_files)
    if (gone_mod := [p for p in paths if not (Path(root) / p).exists()]):
        readers = set(tmap.get("tree", {}).get("tests", [])) & set(test_files)
        if readers:
            result.files |= readers
            result.reasons.append((sorted(gone_mod)[0], f"left the tree ({len(gone_mod)} file(s)): the tests that read which files exist"))
    if result.everything:
        result.files |= set(test_files)
    return result


def render(result, every_file):
    lines = [f"# warning: {w}" for w in result.warnings] + [f"# {r[1]}  <- {r[0]}" for r in result.reasons]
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

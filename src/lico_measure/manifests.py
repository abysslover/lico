"""What of a Cargo manifest changed since a commit, and which files entered the tree since it: what the selection of tests (`lico_measure.testmap`) asks
before it takes a manifest for a build input of everything. Moved out of that module in M30-P12, when it had five lines left. Nothing here knows of the
test map, of the modules of the host or of who uses a component."""

import functools
import subprocess
import tomllib
from pathlib import Path


def git_show(root, rev, path):
    done = subprocess.run(["git", "-C", str(root), "show", f"{rev}:{path}"], capture_output=True, text=True)
    return done.stdout if done.returncode == 0 else None


def _two(path, base, root):
    """The manifest as it was in `base or HEAD` and as it is, parsed; None when it is new, is as it was, or cannot be read."""
    old_text = git_show(root, base or "HEAD", path)
    try:
        new_text = (Path(root) / path).read_text(errors="replace")
        if old_text is None or old_text == new_text:
            return None
        return tomllib.loads(old_text), tomllib.loads(new_text)
    except (OSError, tomllib.TOMLDecodeError):
        return None


def _is_internal_lico_dep(name, spec):
    return (name == "lico" or name.startswith("lico-")) and isinstance(spec, dict) and "path" in spec and "git" not in spec and "registry" not in spec


def _strip_version(spec):
    return {k: v for k, v in spec.items() if k != "version"} if isinstance(spec, dict) else spec


def narrow_change(path, base, root):
    """For a manifest of the binary (the workspace's, the lock file, a package of the executable): the internal dependencies that came or went, when the
    manifest differs from `base or HEAD` ONLY in package versions, in the versions of internal path dependencies, in which internal dependencies there
    are, or in the members of the workspace. None for any other change: the manifest is then a build input of the whole binary."""
    two = _two(path, base, root)
    if two is None:
        return None
    old, new = two
    if path == "Cargo.toml":
        ok = "workspace" in old and "workspace" in new and {k: v for k, v in old.items() if k != "workspace"} == {k: v for k, v in new.items() if k != "workspace"} and {k: v for k, v in old["workspace"].items() if k != "members"} == {k: v for k, v in new["workspace"].items() if k != "members"}
        return set() if ok else None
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
        return None if eo != en or any(io[k] != in_[k] for k in set(io) & set(in_)) else set()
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
    return changed_int


def component_manifest_change(path, base, root):
    """What of a component's manifest differs from `base or HEAD`, when it is nothing but the version line and the lines of `[dev-dependencies]`:
    a set of "version" and "dev". None for any other change, and for a manifest that is new, is as it was or cannot be read.

    Neither is a build input of the product for every user of the component. The version is one only through a source of the component that reads it
    (`version_readers`), and a dependency of the tests is built for the tests of that component alone (the workspace uses the feature resolver 2, which
    keeps what a test dependency turns on out of the other builds; `tests/test_selection_manifests.py` holds the workspace to it)."""
    two = _two(path, base, root)
    if two is None:
        return None
    old, new = two

    def rest(doc):
        return {k: v for k, v in doc.items() if k not in ("package", "dev-dependencies")}, {k: v for k, v in doc.get("package", {}).items() if k != "version"}

    if rest(old) != rest(new):
        return None
    what = {"version"} if old.get("package", {}).get("version") != new.get("package", {}).get("version") else set()
    return (what | {"dev"} if old.get("dev-dependencies", {}) != new.get("dev-dependencies", {}) else what) or None


def version_readers(comp_dir, files, root):
    """The sources of a component that read its version at build time: a change of the version line is a change of these."""
    def reads(f):
        try:
            return "CARGO_PKG_VERSION" in (Path(root) / f).read_text(errors="replace")
        except OSError:
            return False
    return [f for f in files if f.startswith(f"components/{comp_dir}/") and f.endswith(".rs") and reads(f)]


@functools.lru_cache(maxsize=8)
def _tree_of(root, commit):
    done = subprocess.run(["git", "-C", root, "ls-tree", "-r", "--name-only", commit], capture_output=True, text=True)
    return frozenset(done.stdout.splitlines()) if done.returncode == 0 else None


def entered(paths, base, root):
    """Those of `paths` that are in the tree now and were not in `base or HEAD`; none when that commit cannot be read (a folder that is no repository)."""
    if not paths:
        return []
    found = subprocess.run(["git", "-C", str(root), "rev-parse", "--verify", "-q", (base or "HEAD") + "^{commit}"], capture_output=True, text=True)
    had = _tree_of(str(root), found.stdout.strip()) if found.returncode == 0 else None
    return [p for p in paths if p not in had and (Path(root) / p).exists()] if had is not None else []

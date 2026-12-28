"""Does a component hold what it promises by its own tests? A source file of a component is SOLID when every small change of it (one at a time, in a
copy of the tree) makes a test of the component fail: then the component's own tests answer for a change inside that file, and the selection
(`lico_measure.testmap`) leaves out the tests of the modules that use the component. The proof is a record in `tests/solid.toml`: the hash of the file and of the test code of
its component at the moment every change was noticed. A file that changed since has to earn its record again; until it does it selects as before.

A change of a solid file keeps its users out only when, besides the record:
  - what the file promises is as it was in the base commit: every line outside the bodies of its functions (signatures, types, constants);
  - no text, character or number in the bodies of its functions changed (the small changes try none of those);
  - no line of the test code of the component was taken away or changed since the base commit (tests may be added).

The small changes are swaps of a comparison, of `&&` and `||`, of `true` and `false`, of `+` and `-`, of an `if !`, of `is_some`/`is_none`,
`is_ok`/`is_err`, `is_empty`, of a bare `return;` and of `continue;`/`break;`, outside test code, comments and strings. "Solid" means solid against
these, no more.

  python -m lico_measure.solid measure PATH... [--workers K]   run the changes of each file; record those that hold, say what was not noticed
                                       [--times]               also the seconds of each part of the measure and of its ten longest changes
                                       [--whole]               run every change: take nothing from the last measure (`lico_measure.solid_kept`)
  python -m lico_measure.solid survey COMPONENT_DIR...         the same for every source of the components, as a table (nothing is recorded with --dry)
  python -m lico_measure.solid verify [--since REV]            run the records again (all, or those whose line changed since REV), every change
                                                               of each: each must still hold
  python -m lico_measure.solid again                           measure again the records that are not of the tree as it is (a changed file, changed tests)
  python -m lico_measure.solid list                            the records, and whether each is of the file and the tests as they are
"""
import collections
import functools
import hashlib
import json
import os
import re
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
import threading
import time
import tomllib
from pathlib import Path

from . import solid_kept
from .cage import NO_END
from .manifests import _tree_of, git_show

REPO = Path(__file__).resolve().parents[2]
RECORDS = "tests/solid.toml"
COPIED = ("components/", "src/host/", "tools/", "tests/fixtures/", "tests/stage/", "spec/")    # what a copy of the tree holds: the sources, and what they read from outside their folders
MEMORY = 4 << 30                                                                # the memory one test program may write to, in bytes (address space
                                                                                # that is only set aside is not counted: each thread sets 64 MiB aside)
PATIENCE = (60.0, 20)                                                           # tests that run longer than the larger of: seconds, times what they take unchanged, did not end
NUMBER = re.compile(r"(?<![A-Za-z_\d])(?<!\w\.)(?:0[xob][0-9a-fA-F_]+|\d[\d_]*(?:\.\d[\d_]*)?(?:[eE][+-]?\d+)?)(?:[iu](?:8|16|32|64|128|size)|f32|f64)?\b")
KEPT_ENV = ("PATH", "LANG", "LC_ALL", "LC_CTYPE", "TERM", "RUSTUP_TOOLCHAIN")     # what a build in the cage keeps of the environment of the person
TEST_FILE = re.compile(r"(?:_tests\.rs|/tests\.rs|/test_support\.rs)$|/tests/")
SWAPS = [
    ("eq", r"==", "!="), ("ne", r"!=", "=="), ("le", r"<=", ">"), ("ge", r">=", "<"), ("lt", r" < ", " >= "), ("gt", r" > ", " <= "),
    ("and", r"&&", "||"), ("or", r" \|\| ", " && "), ("true", r"\btrue\b", "false"), ("false", r"\bfalse\b", "true"),
    ("plus", r" \+ ", " - "), ("minus", r" - ", " + "), ("plus_eq", r" \+= ", " -= "), ("minus_eq", r" -= ", " += "), ("not", r"\bif !", "if "),
    ("some", r"\.is_some\(\)", ".is_none()"), ("none", r"\.is_none\(\)", ".is_some()"), ("ok", r"\.is_ok\(\)", ".is_err()"), ("err", r"\.is_err\(\)", ".is_ok()"),
    ("empty", r"\.is_empty\(\)", ".len() > 0"), ("return", r"\breturn;", "{}"), ("continue", r"\bcontinue;", "break;"), ("break", r"\bbreak;", "continue;"),
]
NOT_CHANGED = re.compile(r"\s*(?:#\[|#!\[|use |pub use |pub\(crate\) use |mod |pub mod |const |pub const |pub\(crate\) const |static |pub static |debug_assert|assert)")
HEADER = """# The source files of components that are SOLID by the tests of their own component: every small change of the file made one of those tests fail
# (`python -m lico_measure.solid measure PATH`, which writes these lines; never by hand). `source` is the hash of the file and `tests` the hash of
# the test code of its component at that moment; `changes` is how many changes were built, each one noticed. A change inside a solid file that
# leaves its promises and the tests of its component as they were selects the component's own tests and no test of the modules that use it
# (src/lico_measure/solid.py, src/lico_measure/testmap.py). A record that no longer matches selects nothing less: the file is asked about as before.
"""


PLAIN = re.compile(r"""[^/"'br#]+""")                 # a comment begins with `/`, a text with `"`, `b`, `r` or `#`, a character with `'`
NON_NL = re.compile(r"[^\n]+")
TEXT_BEGINS = re.compile(r'(?:br|r|b)?(#*)"')
CHARACTER = re.compile(r"'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]+\}|.)|[^\\'\n])'")


def blanked(text, strings=False, both=False):
    """The text with its comments blanked, and its strings and character literals too unless `strings`: same length, line ends kept.
    With `both=True`, returns `(bare, with_strings)` in one pass."""
    out, bare, i, n = [], ([] if both else None), 0, len(text)
    keep = lambda s: NON_NL.sub(lambda m: " " * len(m.group(0)), s)
    put = lambda full, masked=None: (out.append(full), both and bare.append(full if masked is None else masked))
    while i < n:
        if (plain := PLAIN.match(text, i)):                 # nothing of what follows begins with one of these: they are most of a source, taken at once
            put(plain.group(0))
            i = plain.end()
            continue
        c = text[i]
        if text.startswith("//", i):
            j = text.find("\n", i)
            j = n if j < 0 else j
            put(keep(text[i:j]))
        elif text.startswith("/*", i):
            depth, j = 1, i + 2
            while j < n and depth:
                step = 2 if text.startswith(("/*", "*/"), j) else 1
                depth += 1 if text.startswith("/*", j) else -1 if text.startswith("*/", j) else 0
                j += step
            put(keep(text[i:j]))
        elif (m := TEXT_BEGINS.match(text, i, i + 40)) and not (c != '"' and i and (text[i - 1].isalnum() or text[i - 1] == "_")):
            j, end = i + len(m.group(0)), '"' + m.group(1)
            if "r" in m.group(0):
                k = text.find(end, j)
                j = n if k < 0 else k + len(end)
            else:
                while j < n and text[j] != '"':
                    j += 2 if text[j] == "\\" else 1
                j = min(j + 1, n)
            raw = text[i:j]
            masked = '"' + keep(text[i + 1:j - 1]) + '"' if j - i >= 2 else keep(raw)
            put(raw if (strings or both) else masked, masked)
        elif c == "'" and (m := CHARACTER.match(text, i, i + 14)):
            j = i + len(m.group(0))
            masked = " " * (j - i)
            put(text[i:j] if (strings or both) else masked, masked)
        else:
            j = i + 1
            put(c)
        i = j
    return ("".join(bare), "".join(out)) if both else "".join(out)


def kinds(text, code=None):
    """For every line of a Rust source: `promise` (outside the bodies of functions: what the file says to those who use it), `bodies`, or `tests`
    (an item under `#[cfg(test)]` or `#[test]`). A line that holds a whole function, signature and body, is a promise."""
    kind, depth, stack, pending_test, pending_fn = [], 0, [], False, False
    code = blanked(text) if code is None else code
    if re.search(r"#!\s*\[\s*cfg\s*\(\s*test\s*\)", code):
        return ["tests"] * len(code.split("\n"))
    for line in code.split("\n"):
        kind.append(stack[-1][0] if stack else "promise")
        for m in re.finditer(r"#\s*\[\s*(?:cfg\s*\(\s*(?:all\s*\(\s*)?test\b|test\s*\])|\bfn\s+[A-Za-z_]|[{};]", line):
            tok = m.group(0)
            if tok.startswith("#"):
                pending_test = True
            elif tok.startswith("fn"):
                pending_fn = True
            elif tok == "{":
                if pending_test and not (stack and stack[-1][0] == "tests"):
                    stack.append(("tests", depth))
                elif pending_fn and not stack:
                    stack.append(("bodies", depth))
                pending_test = pending_fn = False
                depth += 1
            elif tok == "}":
                depth -= 1
                if stack and stack[-1][1] == depth:
                    stack.pop()
            elif not stack or depth == stack[-1][1]:
                if pending_test and not stack:
                    kind[-1] = "tests"                   # `#[cfg(test)] mod tests;`
                pending_test = pending_fn = False
        if (pending_test or stack and stack[-1][0] == "tests") and kind[-1] == "promise":
            kind[-1] = "tests"                           # the head of an item of the tests
    if depth or stack:
        raise ValueError("the braces of the source do not balance")
    return kind


def parts(text):
    """{"promise": [...], "bodies": [...], "tests": [...]}: the lines of each kind, without comments, stripped, the empty ones left out."""
    bare, full = blanked(text, both=True)
    got = {"promise": [], "bodies": [], "tests": []}
    for kind, line in zip(kinds(text, code=bare), full.split("\n")):
        if line.strip():
            got[kind].append(" ".join(line.split()))
    return got


def values(text):
    """The texts, the characters and the numbers that stand in the bodies of the functions of a source, each with how often: the small changes try none
    of them, so the tests of the component were never asked whether they hold one."""
    bare, full = blanked(text, both=True)
    kind = kinds(text, code=bare)
    starts, at = [], 0
    for line in bare.split("\n"):
        starts.append(at)
        at += len(line) + 1
    out, texts = collections.Counter(), []
    for m in re.finditer(r'"[ \n]*"', bare):                    # a text, blanked: its two ends and nothing between them
        texts.append((m.start(), m.end()))
        if kind[bare.count("\n", 0, m.start())] == "bodies":
            out[full[m.start():m.end()]] += 1
    inside = [False] * len(bare)
    for a, b in texts:
        inside[a:b] = [True] * (b - a)
    for no, line in enumerate(bare.split("\n")):
        if kind[no] != "bodies":
            continue
        out.update(NUMBER.findall(line))
        whole = full[starts[no]:starts[no] + len(line)]
        marks = "".join(c if c != line[i] and not inside[starts[no] + i] else "\n" for i, c in enumerate(whole))
        out.update(piece for piece in marks.split("\n") if piece)      # what is left is of the characters ('a'), which are blanked with their ends
    return out


def changes(text):
    """The small changes of a source: [(line number from 1, kind, column, old, new)], one for each kind a line of code outside the tests holds."""
    found, clean = [], blanked(text).split("\n")
    for no, (kind, line) in enumerate(zip(kinds(text), clean)):
        if kind == "tests" or NOT_CHANGED.match(line) or (re.search(r"\bfn\s", line) and line.rstrip().endswith(";")):
            continue
        for name, pattern, new in SWAPS:
            if (hit := re.search(pattern, line)):
                found.append((no + 1, name, hit.start(), hit.group(0), new))
    return found


def component_of(path):
    parts_ = path.split("/")
    return parts_[1] if len(parts_) >= 4 and parts_[0] == "components" and parts_[2] == "src" and path.endswith(".rs") else None


def _test_lines(paths, read):
    """The lines of test code of a component, from the `.rs` files of its folder: test files whole, the test items of the other sources."""
    lines = []
    for path in sorted(p for p in paths if p.endswith(".rs")):
        text = read(path)
        if text is None:
            continue
        if TEST_FILE.search(path) or path.split("/")[2] == "tests":
            lines += [f"{path}: {' '.join(l.split())}" for l in blanked(text, strings=True).split("\n") if l.strip()]
        elif "test" in text:
            try:
                lines += [f"{path}: {l}" for l in parts(text)["tests"]]
            except ValueError:
                lines.append(f"{path}: {hashlib.sha256(text.encode()).hexdigest()}")
    return lines


def test_lines(comp_dir, files, root=REPO):
    def read(path):
        try:
            return (Path(root) / path).read_text(errors="replace")
        except OSError:
            return None
    return _test_lines([f for f in files if f.startswith(f"components/{comp_dir}/")], read)


def digest_of(lines_or_text):
    text = lines_or_text if isinstance(lines_or_text, str) else "\n".join(lines_or_text)
    return hashlib.sha256(text.encode()).hexdigest()


def records(root=REPO):
    try:
        return {r["file"]: r for r in tomllib.loads((Path(root) / RECORDS).read_text()).get("solid", [])}
    except (OSError, tomllib.TOMLDecodeError, KeyError):
        return {}


def stale(root=REPO, files=None):
    """[(path, why)]: the records that are not of the tree as it is. A commit holds none (a guard says so): after a change of a solid file, or of the
    tests of its component, `python -m lico_measure.solid again` measures them again and takes away those that no longer hold."""
    root, out, tests_of = Path(root), [], {}
    files = files if files is not None else _listed(root)
    for path, r in sorted(records(root).items()):
        comp_dir = component_of(path)
        if comp_dir is None or not (root / path).is_file():
            out.append((path, "no source of a component is there"))
            continue
        if comp_dir not in tests_of:
            tests_of[comp_dir] = digest_of(test_lines(comp_dir, files, root))
        if digest_of((root / path).read_text(errors="replace")) != r.get("source"):
            out.append((path, "the file changed since it was measured"))
        elif tests_of[comp_dir] != r.get("tests"):
            out.append((path, "the tests of its component changed since it was measured"))
    return out


def _git_show_many(root, rev, paths):
    """Read `{path: text_or_None}` from `rev` in a single `git cat-file --batch` call."""
    if not paths:
        return {}
    req = "".join(f"{rev}:{p}\n" for p in paths).encode("utf-8")
    try:
        done = subprocess.run(["git", "-C", str(root), "cat-file", "--batch"], input=req, capture_output=True)
    except OSError:
        return {p: git_show(root, rev, p) for p in paths}
    if done.returncode:
        return {p: git_show(root, rev, p) for p in paths}
    buf, pos, out = done.stdout, 0, {}
    for p in paths:
        nl = buf.find(b"\n", pos)
        if nl < 0:
            out[p] = None
            continue
        header = buf[pos:nl].decode("utf-8", errors="replace").split()
        pos = nl + 1
        if len(header) >= 2 and header[1] == "missing":
            out[p] = None
            continue
        if len(header) >= 3 and header[1] == "blob":
            size = int(header[2])
            out[p] = buf[pos:pos + size].decode("utf-8", errors="replace")
            pos += size + 1
        else:
            out[p] = None
    return out


def solid_change(path, files, base, root=REPO):
    """(True, "") when a change of this source of a component keeps its users out; (False, why) when it does not, `why` None for a file with no record."""
    comp_dir, record = component_of(path), records(root).get(path)
    if comp_dir is None or record is None:
        return False, None
    try:
        now = (Path(root) / path).read_text(errors="replace")
    except OSError:
        return False, "the file is gone"
    if digest_of(now) != record.get("source"):
        return False, "its record is of another content of the file (measure it again)"
    mine = test_lines(comp_dir, files, root)
    if digest_of(mine) != record.get("tests"):
        return False, "its record is of other tests of the component (measure it again)"
    rev = base or "HEAD"
    before = git_show(root, rev, path)
    if before is None:
        return False, "the file is new"
    try:
        if parts(before)["promise"] != parts(now)["promise"]:
            return False, "what it promises changed (a line outside the bodies of its functions)"
        if values(before) != values(now):
            return False, "a text or a number in the bodies of its functions changed (the measure tries no such change)"
    except ValueError as e:
        return False, str(e)
    sha = subprocess.run(["git", "-C", str(root), "rev-parse", "--verify", "-q", rev + "^{commit}"], capture_output=True, text=True).stdout.strip()
    old_paths = [f for f in (_tree_of(str(root), sha) or ()) if f.startswith(f"components/{comp_dir}/") and f.endswith(".rs")]
    old_texts = _git_show_many(root, rev, old_paths)
    was = _test_lines(old_paths, old_texts.get)
    if collections.Counter(was) - collections.Counter(mine):
        return False, "a line of the tests of its component was taken away or changed"
    return True, ""


# --- the measure ----------------------------------------------------------------------------------------------------

def _listed(root):
    done = subprocess.run(["git", "-C", str(root), "ls-files", "-co", "--exclude-standard"], capture_output=True, text=True, check=True)
    return [f for f in done.stdout.splitlines() if (f.startswith(COPIED) or f in ("Cargo.toml", "Cargo.lock", "LICENSE")) and (Path(root) / f).is_file()]


def _source_digests(root, listed):
    from . import receipts
    idx = receipts.git_index_digests(listed, root)
    return {rel: idx[rel] if rel in idx else receipts.digest(Path(root) / rel) for rel in listed}


def _cached_reader(root):
    lock, cache = threading.Lock(), {}
    def read(rel):
        with lock:
            if rel not in cache:
                cache[rel] = (Path(root) / rel).read_bytes()
            return cache[rel]
    return read


def _load_mirror_state(path):
    try:
        doc = json.loads(path.read_text())
        if isinstance(doc, dict) and doc.get("format") == 1 and isinstance(doc.get("files"), dict):
            return doc["files"], True
    except (OSError, ValueError):
        pass
    return {}, False


def _save_mirror_state(path, files):
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp = tempfile.mkstemp(dir=path.parent, prefix=f".{path.name}.", suffix=".tmp")
    try:
        with os.fdopen(fd, "w") as handle:
            json.dump({"format": 1, "files": files}, handle, separators=(",", ":"))
        os.replace(tmp, path)
    except BaseException:
        Path(tmp).unlink(missing_ok=True)
        raise


def _mirror(root, tree, listed, digests=None, read_src=None):
    """Make `tree` hold exactly the listed files of `root`; files matching the recorded source digest, size, and mtime_ns are skipped without reading."""
    root, tree = Path(root), Path(tree)
    digests = _source_digests(root, listed) if digests is None else digests
    read_src = _cached_reader(root) if read_src is None else read_src
    state_path = tree.parent / f"{tree.name}.mirror.json"
    state, loaded_ok = _load_mirror_state(state_path)
    wanted = set(listed)
    if tree.exists():
        for old in [p for p in tree.rglob("*") if (p.is_file() or p.is_symlink()) and p.relative_to(tree).as_posix() not in wanted]:
            old.unlink()
    next_state = {}
    for name in listed:
        src_digest, dst = digests[name], tree / name
        try:
            st = os.lstat(dst)
        except OSError:
            st = None
        if st is not None and stat.S_ISREG(st.st_mode) and state.get(name) == [src_digest, st.st_size, st.st_mtime_ns]:
            next_state[name] = state[name]
            continue
        if st is not None and stat.S_ISLNK(st.st_mode):
            dst.unlink()
        data = read_src(name)
        dst.parent.mkdir(parents=True, exist_ok=True)
        dst.write_bytes(data)
        st = os.lstat(dst)
        next_state[name] = [src_digest, st.st_size, st.st_mtime_ns]
    if not loaded_ok or next_state != state:
        _save_mirror_state(state_path, next_state)


@functools.lru_cache(maxsize=4)
def _rustc_host(rustup_home="", rustup_toolchain="", path=""):
    """Cached `rustc -vV` host triple for the given toolchain environment."""
    env = {k: v for k, v in (("RUSTUP_HOME", rustup_home), ("RUSTUP_TOOLCHAIN", rustup_toolchain), ("PATH", path)) if v}
    try:
        vv = subprocess.run(["rustc", "-vV"], stdin=subprocess.DEVNULL, capture_output=True, text=True, env=env or None)
    except OSError:
        return ""
    return "" if vv.returncode else next((l.split(":", 1)[1].strip() for l in vv.stdout.splitlines() if l.startswith("host:")), "")


@functools.lru_cache(maxsize=4)
def _gcc_ld_dir(rustup_home="", rustup_toolchain="", path=""):
    """Bundled rust-lld gcc-ld wrapper directory in the active rustc sysroot, or None."""
    env = {k: v for k, v in (("RUSTUP_HOME", rustup_home), ("RUSTUP_TOOLCHAIN", rustup_toolchain), ("PATH", path)) if v}
    host = _rustc_host(rustup_home, rustup_toolchain, path)
    if not host:
        return None
    try:
        p1 = subprocess.run(["rustc", "--print", "sysroot"], stdin=subprocess.DEVNULL, capture_output=True, text=True, env=env or None)
    except OSError:
        return None
    candidate = Path(p1.stdout.strip()) / "lib" / "rustlib" / host / "bin" / "gcc-ld"
    return str(candidate) if not p1.returncode and (candidate / "ld.lld").is_file() else None


def lld_rustflags(existing="", env=None):
    src = os.environ if env is None else env
    gcc_ld = _gcc_ld_dir(src.get("RUSTUP_HOME", ""), src.get("RUSTUP_TOOLCHAIN", ""), src.get("PATH", ""))
    if not gcc_ld or "-fuse-ld=lld" in existing:
        return existing
    extra = f"-C link-arg=-B{gcc_ld} -C link-arg=-fuse-ld=lld"
    return f"{existing} {extra}".strip() if existing else extra


def _caged_env(root, scratch):
    """The environment of a build and a run in the cage. Of the person's own it keeps only what names no place of theirs: the home, the folder of
    sockets and the temporary folder are folders of `scratch`, and no display, no message bus and no key is named, so that a changed source that
    falls back to "the real one" finds none. Each test program is a session of its own (a signal to "my group" ends that program, not the build)
    under a limit of memory (a change may make a loop that asks for memory without end)."""
    own, private = os.environ, Path(root) / "private" / "cargo-home"
    env = {name: own[name] for name in KEPT_ENV if name in own}
    env.update(HOME=str(scratch / "home"), TMPDIR=str(scratch / "tmp"), XDG_RUNTIME_DIR=str(scratch / "run"), CARGO_NET_OFFLINE="true",
               CARGO_HOME=str(private) if private.exists() else own.get("CARGO_HOME", str(Path.home() / ".cargo")),
               RUSTUP_HOME=own.get("RUSTUP_HOME", str(Path.home() / ".rustup")))
    host = _rustc_host(env.get("RUSTUP_HOME", ""), env.get("RUSTUP_TOOLCHAIN", ""), env.get("PATH", ""))
    if not (host and shutil.which("prlimit") and shutil.which("setsid")):
        raise SystemExit("the measure needs `rustc`, `prlimit` and `setsid`: without them a test program has no limit of memory and no session of its own")
    env[f"CARGO_TARGET_{host.upper().replace('-', '_')}_RUNNER"] = f"setsid -w prlimit --data={MEMORY}"
    if lld := lld_rustflags(env.get("RUSTFLAGS", ""), env=env):
        env["RUSTFLAGS"] = lld
    return env


def _end(code, out):
    """("survived" | "noticed" | "no_build" | "unknown", what was said) of a run of `cargo test` that ended with `code` and printed `out`.
    Noticed is only what cargo says of a test: a test that failed, or a test program that died. Any other end is unknown, and never taken for noticed."""
    if code == 0:
        return "survived", ""
    failed = [line.split()[1] for line in out.splitlines() if line.startswith("test ") and line.rstrip().endswith("FAILED")]
    if failed or re.search(r"error: (?:doc)?test failed, to rerun pass", out):      # (not at the start of a line: a test that dies leaves its own line open)
        return "noticed", ", ".join(failed[:3]) or "a test program died"
    if "could not compile" in out:
        return "no_build", out[-600:]
    return "unknown", out[-600:]


def _empty(folder):
    """Takes `folder` away with all it holds, also what a test left without the right to read it or to write in it (a folder a test locked to see a
    refusal). No link is followed, and what cannot be taken away is said, never passed over: the next run must begin with nothing of this one."""
    for at, names, _ in os.walk(folder):
        for name in names:
            path = os.path.join(at, name)
            if not os.path.islink(path):
                os.chmod(path, 0o700)
    if os.path.lexists(folder):
        shutil.rmtree(folder)


def _reported(out):
    """{a test program as cargo names it: the tests it said the end of} in what `cargo test` printed. A test that is not among them, in a program
    that began, did not end."""
    got, at = {}, None
    for line in out.splitlines():
        if (m := re.match(r"\s+(?:Running|Doc-tests) (.+?)(?: \(.*\))?$", line)):
            at = got.setdefault(m.group(1), set())
        elif at is not None and (m := re.match(r"test (.+?) \.\.\. \w", line)):
            at.add(m.group(1))
    return got


def _test_seconds(out, fallback):
    """Sum of `finished in X.XXs` across libtest `test result:` lines, or `fallback` when none matched."""
    found = re.findall(r"^test result: .*?finished in (\d+(?:\.\d+)?)s\s*$", out, re.M)
    return sum(float(s) for s in found) if found else fallback


def _run_tests(tree, place, package, limit, root, first=()):
    """(the end as `_end` names it, or "no_end"; what was said; seconds) of the component's own tests in `tree`, built and run in the cage: nothing
    is written outside `place` (the build under `target`, and a `scratch` that is emptied before each run), and no signal leaves it.
    Of tests that passed, and of tests that did not end, what was said is all that `cargo test` printed: it names the tests that ended.
    With `first` (what selects a part of the tests: `--lib`, the tests inside the library) that part is built and run first, and all of it only when
    the part noticed nothing: a changed source that the first ones notice costs one build, not three. The tests as they are run whole, once."""
    if first:
        part = _cargo_test(tree, place, package, limit, root, first)
        if part[0] in ("noticed", "no_end", "no_build"):
            return part
    return _cargo_test(tree, place, package, limit, root, ())


def _cargo_test(tree, place, package, limit, root, only):
    target, scratch = place / "target", place / "scratch"
    _empty(scratch)
    for folder in (target, scratch / "home", scratch / "tmp", scratch / "run"):
        folder.mkdir(parents=True, exist_ok=True)
    profile = ["--profile", "gate", "--config", "profile.gate.package.lico-core.opt-level=0"] if "[profile.gate]" in (tree / "Cargo.toml").read_text() else []
    began = time.monotonic()
    proc = subprocess.Popen([sys.executable, "-B", str(Path(__file__).with_name("cage.py")), "--write", str(target), "--write", str(scratch), "--limit", str(limit), "--",
                             "cargo", "test", "--offline", *profile, "-p", package, *only, "--target-dir", str(target)], cwd=tree, env=_caged_env(root, scratch),
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, start_new_session=True, text=True, errors="replace")
    try:
        out, _ = proc.communicate(timeout=limit + 120)
    except subprocess.TimeoutExpired:
        os.killpg(proc.pid, signal.SIGKILL)
        proc.communicate()
        return "unknown", "the cage did not end", time.monotonic() - began
    seconds = time.monotonic() - began
    if proc.returncode == NO_END:
        return "no_end", out, seconds
    end, said = _end(proc.returncode, out)
    return end, out if end == "survived" else said, seconds


def _together(work, workers):
    threads = [threading.Thread(target=work, args=(i,)) for i in range(workers)]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()


def measure(paths, root=REPO, work=None, workers=4, times=None, reuse=False):
    """Runs the changes of each source file against the tests of its component. {path: {"built", "noticed", "missed": [(line, kind, text)], ...}}.
    `waited` names the changes that were noticed only because the tests did not end: each of them costs the whole patience of the measure.
    With `reuse` a change is not run when the last measure says how it ends and still says it of the tree as it is (`lico_measure.solid_kept`):
    `kept` counts those. What this measure knows is kept for the next one, with `reuse` or without.
    Raises SystemExit when the tests of a component fail before any change is made. What the runs left in their scratch folders is taken away at the end.
    A dictionary given as `times` is filled with the seconds of each part (`copies`, `unchanged`, `changes`) and of each change (`each`)."""
    root = Path(root)
    work = Path(work or Path(os.environ.get("LICO_BUILD_ROOT", root / "private" / "build")) / "solid").resolve()   # the short name: a socket of a test lives under it
    try:
        return _measure(paths, root, work, workers, {} if times is None else times, reuse)
    finally:
        for place in work.glob("place*"):
            _empty(place / "scratch")


def _counted(got, text, no, kind, result, left=(), said=""):
    """Counts how one change ended into what is said of its file."""
    line = text.split("\n")[no - 1].strip()[:150]
    if result == "no_end":
        got["waited"].append((no, kind, line + (f"   [did not end: {', '.join(left)}]" if left else "")))
    if result == "no_build":
        got["no_build"] += 1
        return
    got["built"] += 1
    got["noticed"] += result in ("noticed", "no_end")
    got["no_end"] += result == "no_end"
    if result in ("survived", "unknown"):
        how = "" if result == "survived" else f"   [the run ended in a way the measure does not know: {(said.strip().splitlines() or [''])[-1].strip()[:100]}]"
        got["missed"].append((no, kind, line + how))


def _measure(paths, root, work, workers, times, reuse):
    listed, began = _listed(root), time.monotonic()
    results = {p: {"built": 0, "noticed": 0, "no_end": 0, "no_build": 0, "kept": 0, "missed": [], "waited": []} for p in paths}
    jobs, known, tests_of, tool = [], {}, {}, digest_of(repr((solid_kept.FORMAT, SWAPS, NOT_CHANGED.pattern, PATIENCE)))
    for path in paths:
        text, comp_dir = (root / path).read_text(), component_of(path)
        if comp_dir not in tests_of:
            tests_of[comp_dir] = solid_kept.short(test_lines(comp_dir, listed, root))
        found, promise = changes(text), digest_of(parts(text)["promise"])
        before = solid_kept.read(work, path, promise, tests_of[comp_dir], tool) if reuse else {}
        known[path] = (promise, {})
        for change, name in zip(found, solid_kept.names(text, kinds(text), blanked(text, strings=True).split("\n"), found)):
            if name in before:
                _counted(results[path], text, change[0], change[1], *before[name])
                results[path]["kept"] += 1
                known[path][1][name] = before[name]
            else:
                jobs.append((path, text, change, name))
    workers = max(1, min(workers, len(jobs) or 1))
    packages, limits, ended = {}, {}, {}
    why = lambda run: "the tests did not end" if run[0] == "no_end" else run[1]
    for comp_dir in sorted({component_of(p) for p in paths}):
        packages[comp_dir] = tomllib.loads((root / "components" / comp_dir / "Cargo.toml").read_text())["package"]["name"]
    trees = [work / f"tree{i}" for i in range(workers)]
    digests, read_src = _source_digests(root, listed), _cached_reader(root)
    _together(lambda i: _mirror(root, trees[i], listed, digests, read_src), workers)
    times["copies"], began = time.monotonic() - began, time.monotonic()
    for comp_dir, package in packages.items():                  # the tests as they are must pass, in every copy: that also builds each copy once
        firsts = [None] * workers
        def first(i, package=package):
            firsts[i] = _run_tests(trees[i], work / f"place{i}", package, 1800, root)
        _together(first, workers)
        if any(f[0] != "survived" for f in firsts):
            raise SystemExit(f"{package}: its own tests do not pass as the tree is, so nothing can be said: {why(next(f for f in firsts if f[0] != 'survived'))}")
        if not any(component_of(job[0]) == comp_dir for job in jobs):
            continue                                            # no change of it is run: the tests as they are pass, and that is all that is asked
        pure_s = _test_seconds(firsts[0][1], firsts[0][2])      # pure test time from libtest `finished in`, avoiding a duplicate unchanged run
        limits[comp_dir], ended[comp_dir] = max(PATIENCE[0], PATIENCE[1] * pure_s), _reported(firsts[0][1])
    times["unchanged"], began, each = time.monotonic() - began, time.monotonic(), times.setdefault("each", [])
    lock, queue = threading.Lock(), list(reversed(jobs))

    def worker(i):
        while True:
            with lock:
                if not queue:
                    return
                path, text, (no, kind, at, old, new), name = queue.pop()
            lines = text.split("\n")
            lines[no - 1] = lines[no - 1][:at] + new + lines[no - 1][at + len(old):]
            target_file = trees[i] / path
            target_file.write_text("\n".join(lines))
            try:
                result, said, seconds = _run_tests(trees[i], work / f"place{i}", packages[component_of(path)], limits[component_of(path)], root, ("--lib",))
            finally:
                target_file.write_text(text)
            left = []
            if result == "no_end":
                left = sorted(t for program, tests in _reported(said).items() for t in ended[component_of(path)].get(program, set()) - tests)[:4]
            with lock:
                each.append((seconds, path, no, kind, result))
                _counted(results[path], text, no, kind, result, left, said)
                known[path][1][name] = [result, left]

    _together(worker, workers)
    times["changes"], times["kept"] = time.monotonic() - began, sum(got["kept"] for got in results.values())
    for path, (promise, ended_as) in known.items():
        solid_kept.write(work, path, promise, tests_of[component_of(path)], tool, ended_as)
    for got in results.values():
        got["missed"].sort()
        got["waited"].sort()
    return results


def holds(got):
    return got["built"] > 0 and got["noticed"] == got["built"]


def write_records(found, root=REPO):
    lines = [HEADER]
    for path in sorted(found):
        r = found[path]
        lines.append(f'[[solid]]\nfile = "{path}"\nsource = "{r["source"]}"\ntests = "{r["tests"]}"\nchanges = {r["changes"]}\n')
    (Path(root) / RECORDS).parent.mkdir(parents=True, exist_ok=True)
    (Path(root) / RECORDS).write_text("\n".join(lines))


def record(results, root=REPO, files=None):
    """Writes the record of each file that holds and takes away the record of each that does not. Returns the paths that hold."""
    root = Path(root)
    files = files if files is not None else _listed(root)
    found, good = records(root), []
    for path, got in results.items():
        if holds(got):
            found[path] = {"source": digest_of((root / path).read_text(errors="replace")), "tests": digest_of(test_lines(component_of(path), files, root)), "changes": got["built"]}
            good.append(path)
        else:
            found.pop(path, None)
    write_records(found, root)
    return good


def _sources(root, comp_dir):
    return [f for f in _listed(root) if component_of(f) == comp_dir and not TEST_FILE.search(f)]


def report(results, say=print):
    for path in sorted(results):
        got = results[path]
        state = "SOLID" if holds(got) else "no change to try" if not got["built"] else "not solid"
        say(f"{state:17s} {got['noticed']:4d} of {got['built']:4d} changes noticed" + (f" ({got['no_end']} by tests that did not end)" if got["no_end"] else "")
            + (f" ({got['no_build']} did not build)" if got["no_build"] else "") + (f" ({got['kept']} as the last measure found them)" if got.get("kept") else "")
            + f"  {path}")
        for no, kind, text in got["missed"]:
            say(f"    not noticed: line {no} ({kind}): {text}")
        for no, kind, text in got.get("waited", ()):
            say(f"    noticed only by tests that did not end: line {no} ({kind}): {text}")
    built, noticed = sum(g["built"] for g in results.values()), sum(g["noticed"] for g in results.values())
    kept = sum(g.get("kept", 0) for g in results.values())
    say(f"{sum(holds(g) for g in results.values())} of {len(results)} file(s) solid; {noticed} of {built} changes noticed"
        + (f"; {built + sum(g['no_build'] for g in results.values()) - kept} run now, {kept} taken as the last measure found them" if kept else ""))


def main(argv=None):
    args = list(sys.argv[1:] if argv is None else argv)

    def opt(name, default=None, flag=False):
        if name not in args:
            return default
        at = args.index(name)
        del args[at]
        return True if flag else args.pop(at)
    workers, since, dry, timed = int(opt("--workers", "4")), opt("--since"), opt("--dry", False, flag=True), opt("--times", False, flag=True)
    whole = opt("--whole", False, flag=True)
    mode, rest = (args[0] if args else "list"), args[1:]
    found = records(REPO)
    if mode == "list":
        old = dict(stale(REPO))
        for path, r in sorted(found.items()):
            print(f"{'to measure again' if path in old else 'as recorded':17s} {r['changes']:4d} changes  {path}" + (f"  ({old[path]})" if path in old else ""))
        print(f"{len(found)} record(s), {len(old)} to measure again")
        return 0
    if mode == "again":
        old = stale(REPO)
        gone = [p for p, _ in old if component_of(p) is None or not (REPO / p).is_file()]
        if gone:
            write_records({p: r for p, r in found.items() if p not in gone}, REPO)
        mode, rest = "measure", [p for p, _ in old if p not in gone]
        if not rest:
            print(f"every record is of the tree as it is ({len(gone)} of files that are gone taken away)")
            return 0
    if mode == "verify":
        paths = sorted(found)
        if since:
            was = tomllib.loads(git_show(REPO, since, RECORDS) or "").get("solid", [])
            paths = [p for p in paths if found[p] not in was]
        old = [p for p, _ in stale(REPO) if p in paths]
        paths = [p for p in paths if p not in old]
        results = measure(paths, workers=workers) if paths else {}
        report(results)
        lost = [p for p, got in results.items() if not holds(got) or got["built"] != found[p]["changes"]]
        print(f"{len(paths)} record(s) run again; not of the tree as it is: {', '.join(old) or 'none'}; no longer true: {', '.join(lost) or 'none'}")
        return 1 if lost or old else 0
    paths = [f for comp in rest for f in _sources(REPO, comp)] if mode == "survey" else rest
    if mode not in ("measure", "survey") or not paths or any(component_of(p) is None for p in paths):
        print(__doc__)
        return 2
    times = {}
    results = measure(paths, workers=workers, times=times, reuse=not whole)
    report(results)
    if timed:
        print(f"seconds: {times['copies']:.1f} the copies, {times['unchanged']:.1f} the tests as they are, {times['changes']:.1f} the changes "
              f"({len(times['each'])} run on {min(workers, len(times['each']) or 1)} worker(s), {times['kept']} not run)")
        took = sorted(e[0] for e in times["each"]) or [0.0]
        print(f"  a change: least {took[0]:.1f} s, middle {took[len(took) // 2]:.1f} s, most {took[-1]:.1f} s; all of them one after another {sum(took):.1f} s")
        for seconds, path, no, kind, result in sorted(times["each"], reverse=True)[:10]:
            print(f"  {seconds:6.1f} s  {result:8s}  {path}:{no} ({kind})")
    if not dry:
        record(results)
    return 0 if all(holds(g) or not g["built"] for g in results.values()) else 1


if __name__ == "__main__":
    sys.exit(main())

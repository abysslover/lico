"""The test suite as one command. Run it inside the heavy lane:

    pri-heavy --label lico --cap 5G --wait 3600 -- python -m lico_measure.suite run [--changed [BASE]] [--receipts | --cold] [--workers N]
    python -m lico_measure.suite select --changed [BASE]      # print what a change needs, run nothing
    pri-heavy --label lico --cap 5G --wait 3600 -- python -m lico_measure.suite acceptance

`run` builds the product once (not when the hash of its sources is the one the binary was built from), pre-builds the Rust unit
test binary when cargo tests are selected, and then runs the test files on up to 15 workers, a file at a time, the longest first (the tests mostly wait: about two thirds of their time is asleep, M31-P14).
Each worker has its own client home; every test already has its own socket, run directory and display. The summary names the tests
over their budget (tests/budget.toml); a run that goes over a budget, over the cold-run limit or over the memory bound exits 3, a
run with a failing test exits 1.
Exit: 0 all passed, 1 a test failed, 2 the run could not start, 3 a guard (budget, cold-run limit, memory) was broken.
A file that passed has its receipt when it finishes (a run that is killed keeps what it had shown), but a receipt outlives a run only when the guards were not broken: a run that ends
with exit 3 takes back the receipts it gave and puts back what was there, so the next run runs the files again."""
import argparse
import hashlib
import json
import os
import queue
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
import tomllib
from pathlib import Path

from . import lastpass, pygraph, receipts, solid, testmap
from .ledger import INTERVAL, Tree

REPO = testmap.REPO
LOGS = REPO / "private" / "suite"
COMPILE_JOBS = "2"        # rustc at opt-level 2 on the text libraries takes over a GiB each: a rebuild of the dependencies on all cores broke the memory bound
GATE_COMPILE_JOBS = "4"   # gate builds workspace crates at opt-level 0 (measured cold peak 1973.7 MiB <= 3072 MiB)
# How many unit tests run at a time, by package (M29-P13): with the small face database of its tests the window's 711 tests hold 190-205 MiB at 8 threads
# (289-295 MiB at 4 before it) and take 10-14 s in place of 14-17 s; the host's tests wait on processes and gain little from more.
TEST_THREADS = {"lico-host": "4", "lico-gui": "8"}
SLOWEST = 10              # how many tests the summary of a run names
RELEASE_SENSITIVE_TESTS = frozenset({
    "tests/test_host_core.py",
})


def build_profile():
    value = os.environ.get("LICO_BUILD_PROFILE") or "release"
    if value not in ("gate", "release"):
        raise ValueError(f"unknown LICO_BUILD_PROFILE: {value!r}")
    return value


def select_build_profile(wanted, *, full=False, acceptance=False):
    """Pick 'release' for acceptance, full runs, or release-sensitive tests; otherwise 'gate'."""
    if acceptance or full:
        return "release"
    for path in wanted or ():
        norm = path if str(path).startswith("tests/") else f"tests/{Path(path).name}"
        if norm in RELEASE_SENSITIVE_TESTS:
            return "release"
    return "gate"


_lld_rustflags = solid.lld_rustflags


def _ensure_role_links(profile_dir):
    if not (profile_dir / "lico").is_file():
        return
    for role in ("lico-host", "lico-cred", "lico-candidate-a2"):
        link = profile_dir / role
        if link.is_symlink() and os.readlink(link) == "lico":
            continue
        link.unlink(missing_ok=True)
        link.symlink_to("lico")


def budget(root=REPO):
    return tomllib.loads((Path(root) / "tests" / "budget.toml").read_text())


def allowed_seconds(nodeid, table):
    """The longest entry of the budget table that is a prefix of the node id (parameters ignored), else the default."""
    best = max((e for e in table.get("allow", []) if nodeid.startswith(e["test"])), key=lambda e: len(e["test"]), default=None)
    return best["seconds"] if best else table["default_s"]


def mib(size):
    return round(size / 2 ** 20, 1)


def over_budget(rows, table):
    return sorted(((r["wall_s"], r["nodeid"], allowed_seconds(r["nodeid"], table)) for r in rows if r["wall_s"] > allowed_seconds(r["nodeid"], table)), reverse=True)


# --- build once -----------------------------------------------------------------------------------------------

def _is_build_input(path):
    if path in ("LICENSE", "Cargo.toml", "Cargo.lock"):
        return True
    if not path.startswith(("src/host/hostd/", "src/host/gui/", "src/host/lico/", "components/", "tools/fake-engine/")):
        return False
    if path.startswith("components/") and path.split("/")[2:3] == ["tests"]:
        return False
    return path.endswith(".rs") or Path(path).name in ("Cargo.toml", "NOTICES.txt", "build-release.sh")


def source_hash(files):
    """A hash of everything the product binary is built from: the crate, the components it uses (not their receipts/docs/tests), the license text compiled in."""
    hasher = hashlib.sha256()
    for path in sorted(f for f in files if _is_build_input(f)):
        hasher.update(f"{path} {receipts.digest(REPO / path)}\n".encode())
    return hasher.hexdigest()


def refuse_warnings(done, what):
    """A build that printed a warning about the code of this repository is refused (`M28-P09`): three helpers of tests stood in production code as dead code for months because a warning
    stopped nothing. Cargo prints the warnings of the workspace again from its cache, so they are seen whether or not anything was compiled; the line that counts them is not one."""
    found = [line for line in done.stderr.splitlines() if line.startswith("warning:") and not re.match(r"warning: `[^`]+` \(.*\) generated \d+ warning", line)]
    if found:
        raise SystemExit(f"{what} printed {len(found)} warning(s) and none is allowed:\n" + "\n".join(found[:20]))


def ensure_build(files):
    """Build the binaries the tests start unless the stamp says they were built from exactly these sources. Returns (what happened, seconds)."""
    profile = build_profile()
    out = receipts.build_root() / "host_hostd"
    profile_dir = out / profile
    binary, stamp = profile_dir / "lico", profile_dir / ".tree"
    current = source_hash(files)
    try:
        recorded = json.loads(stamp.read_text())
    except (OSError, ValueError):
        recorded = {}
    if recorded.get("tree") == current and recorded.get("lico") == receipts.digest(binary) and (profile_dir / "lico-synth-agent").is_file() and (profile_dir / "lico-fake-engine").is_file():
        _ensure_role_links(profile_dir)
        return f"build ({profile}): skipped (the sources hash to the one the binary was built from)", 0.0
    jobs = GATE_COMPILE_JOBS if profile == "gate" else COMPILE_JOBS
    env = dict(os.environ, CARGO_HOME=str(REPO / "private" / "cargo-home"), CARGO_TARGET_DIR=str(out), CARGO_NET_OFFLINE="true", CARGO_BUILD_JOBS=jobs)
    env["RUSTFLAGS"] = _lld_rustflags(env.get("RUSTFLAGS", ""))
    profile_args = ["--release"] if profile == "release" else ["--profile", "gate"]
    began = time.monotonic()
    # Build lico, lico-host (lico-synth-agent), and the browser-engine test double (M17-P07) in one cargo invocation.
    done = subprocess.run(["cargo", "build", *profile_args, "--locked", "--offline", "-p", "lico", "-p", "lico-host", "-p", "lico-fake-engine", "--bins"],
                          cwd=REPO, env=env, capture_output=True, text=True)
    seconds = time.monotonic() - began
    if done.returncode:
        raise SystemExit(f"the build failed:\n{done.stderr[-3000:]}")
    refuse_warnings(done, "the build of the program")
    _ensure_role_links(profile_dir)
    stamp.write_text(json.dumps({"tree": current, "lico": receipts.digest(binary)}) + "\n")
    return f"build ({profile}): {seconds:.1f} s", seconds


def ensure_cargo_test_build():
    """Compile split unit-test crates (`lico-host`, `lico-gui`) separately with `--profile gate --lib --no-run` before worker threads start so feature unification matches `cargo_job` and rustc never overlaps GUI workers."""
    env = dict(os.environ, CARGO_HOME=str(REPO / "private" / "cargo-home"), CARGO_TARGET_DIR=str(receipts.build_root() / "host_hostd"),
               CARGO_NET_OFFLINE="true", CARGO_BUILD_JOBS=GATE_COMPILE_JOBS)
    env["RUSTFLAGS"] = _lld_rustflags(env.get("RUSTFLAGS", ""))
    began = time.monotonic()
    for pkg in ("lico-host", "lico-gui"):
        done = subprocess.run(["cargo", "test", "--profile", "gate", "-p", pkg, "--lib", "--no-run", "--locked", "--offline"],
                              cwd=REPO, env=env, capture_output=True, text=True)
        if done.returncode:
            raise SystemExit(f"the cargo test build ({pkg}) failed:\n{done.stderr[-3000:]}")
        refuse_warnings(done, f"the build of the unit tests ({pkg})")
    return time.monotonic() - began


# --- one job --------------------------------------------------------------------------------------------------

class Job:
    def __init__(self, name, argv, cwd, extra_env):
        self.name, self.argv, self.cwd, self.extra_env = name, argv, cwd, extra_env
        self.rc = None
        self.seconds = 0.0
        self.slot = None
        self.rows = []
        self.ledger = None
        self.log = None


def pytest_job(test_file, out):
    job = Job(test_file, None, REPO, {})
    job.ledger = out / (test_file.replace("/", "__") + ".json")
    job.log = out / (test_file.replace("/", "__") + ".log")
    job.argv = [sys.executable, "-m", "pytest", "-p", "lico_measure.ledger", "--ledger", str(job.ledger), "-q", "-p", "no:cacheprovider", test_file]
    return job


def cargo_job(filters, out, package=None):
    """A Rust unit-test job: either a single package (`lico-host` or `lico-gui`), or both when `package` is omitted."""
    profile = build_profile()
    pkgs = [package] if package else ["lico-host", "lico-gui"]
    pkg_args = [arg for p in pkgs for arg in ("-p", p)]
    job = Job(f"cargo test {' '.join(pkg_args)}" + "".join(f" {f}" for f in filters), None, REPO, {})
    suffix = "cargo" if package is None else f"cargo_{package.removeprefix('lico-')}"
    job.log = out / f"{suffix}.log"
    job.extra_env = {"CARGO_NET_OFFLINE": "true", "CARGO_HOME": str(REPO / "private" / "cargo-home"),
                     "CARGO_TARGET_DIR": str(receipts.build_root() / "host_hostd"), "CARGO_BUILD_JOBS": GATE_COMPILE_JOBS,
                     "RUSTFLAGS": _lld_rustflags(os.environ.get("RUSTFLAGS", "")), "LICO_BUILD_PROFILE": profile,
                     "LICO_BIN": str(receipts.build_root() / "host_hostd" / profile / "lico"), "RUST_TEST_THREADS": TEST_THREADS.get(package, "4")}      # the real program, for the unit tests that start it (helper::tests)
    job.argv = ["cargo", "test", *pkg_args, "--lib", "--profile", "gate", *(["--", *filters] if filters else [])]      # cargo takes one filter; libtest takes any number after --
    return job


def xtask_job(out, *, arch_only=False):
    """The tools' own tests (`tools/xtask`, M15-P02), or only `--test arch_guards` for host/core architecture checks."""
    name = "cargo test -p lico-xtask --test arch_guards" if arch_only else "cargo test -p lico-xtask"
    job = Job(name, None, REPO, {})
    job.log = out / ("xtask_arch.log" if arch_only else "xtask.log")
    job.extra_env = _xtask_env()
    job.argv = ["cargo", "test", "--offline", "-p", "lico-xtask", *(["--test", "arch_guards"] if arch_only else [])]
    return job


def _xtask_env():
    local_home = REPO / "private" / "cargo-home"
    cargo_home = str(local_home) if local_home.exists() else os.environ.get("CARGO_HOME", str(local_home))
    return {"CARGO_NET_OFFLINE": "true", "CARGO_HOME": cargo_home, "CARGO_TARGET_DIR": str(receipts.build_root() / "host_hostd"),
            "CARGO_BUILD_JOBS": COMPILE_JOBS, "RUSTFLAGS": _lld_rustflags(os.environ.get("RUSTFLAGS", ""))}


def component_job(name, out):
    """A component's own tests (`cargo xtask test NAME`, M15-P03): each test binary alone, the tree's memory and time against the manifest's budget."""
    job = Job(f"cargo xtask test {name}", None, REPO, {})
    job.log = out / f"component_{name}.log"
    job.extra_env = _xtask_env()
    job.argv = ["cargo", "xtask", "test", name]
    return job


def _xtask_inputs_hash(files, include_component_sources=False, hashes=None):
    """Hash of tools/xtask/**, components/*/Cargo.toml, components/*/RECEIPT.json, Cargo.lock (and component sources when verifying receipts)."""
    hasher = hashlib.sha256()
    for path in sorted(files):
        parts = path.split("/")
        is_xtask = path.startswith("tools/xtask/")
        is_comp_meta = len(parts) == 3 and parts[0] == "components" and parts[2] in ("Cargo.toml", "RECEIPT.json")
        is_comp_src = include_component_sources and path.startswith("components/") and not path.endswith("/RECEIPT.json")
        if is_xtask or is_comp_meta or is_comp_src or path in ("Cargo.toml", "Cargo.lock"):
            digest = (hashes.get(path) if hashes else None) or receipts.digest(REPO / path)
            hasher.update(f"{path} {digest}\n".encode())
    return hasher.hexdigest()


def _xtask_arch_inputs_hash(files, hashes=None):
    """Hash of inputs read by `tools/xtask/tests/arch_guards.rs` (excluding `RECEIPT.json`)."""
    hasher = hashlib.sha256()
    for path in sorted(files):
        parts = path.split("/")
        is_manifest = parts[-1] == "Cargo.toml" and ((len(parts) == 3 and parts[0] == "components") or (len(parts) == 4 and parts[:2] == ["src", "host"]))
        if path.startswith("tools/xtask/") or path.startswith(testmap.XTASK_READS) or is_manifest or path in ("Cargo.toml", "Cargo.lock", testmap.MAIN_SRC, "tests/system_tests.toml"):
            digest = (hashes.get(path) if hashes else None) or receipts.digest(REPO / path)
            hasher.update(f"{path} {digest}\n".encode())
    return hasher.hexdigest()


def _xtask_bin_hash(root=REPO):
    """Hash of tools/xtask/** (excluding target/), Cargo.toml, and Cargo.lock for direct xtask binary freshness."""
    root = Path(root)
    xdir = root / "tools" / "xtask"
    rel = [str(p.relative_to(root)) for p in xdir.rglob("*") if p.is_file() and "target" not in p.relative_to(xdir).parts] if xdir.is_dir() else []
    rel += [name for name in ("Cargo.toml", "Cargo.lock") if (root / name).is_file()]
    hasher = hashlib.sha256()
    for path in sorted(set(rel)):
        hasher.update(f"{path} {receipts.digest(root / path)}\n".encode())
    return hasher.hexdigest()


def _xtask_paths(target_dir=None):
    debug = Path(target_dir or (receipts.build_root() / "host_hostd")) / "debug"
    return debug / "xtask", debug / ".xtask-tree"


def _xtask_cmd(subargs, root=REPO, target_dir=None):
    """Invoke `<target>/debug/xtask` directly when its stamp matches sources and binary; otherwise fall back to `cargo xtask`."""
    binary, stamp = _xtask_paths(target_dir)
    if binary.is_file():
        try:
            recorded = json.loads(stamp.read_text())
        except (OSError, ValueError):
            recorded = {}
        if recorded.get("tree") == _xtask_bin_hash(root) and recorded.get("xtask") == receipts.digest(binary):
            return [str(binary), *subargs]
    return ["cargo", "xtask", *subargs]


def _stamp_xtask(root=REPO, target_dir=None):
    binary, stamp = _xtask_paths(target_dir)
    if not binary.is_file():
        return
    stamp.parent.mkdir(parents=True, exist_ok=True)
    stamp.write_text(json.dumps({"tree": _xtask_bin_hash(root), "xtask": receipts.digest(binary)}) + "\n")


def stale_components(root=REPO):
    """Component package names whose RECEIPT.json is missing or stale according to `cargo xtask stale`, or None if xtask failed."""
    cmd = _xtask_cmd(["stale"], root=root)
    done = subprocess.run(cmd, cwd=root, env={**os.environ, **_xtask_env()}, capture_output=True, text=True, stdin=subprocess.DEVNULL)
    if done.returncode:
        return None
    if cmd[:2] == ["cargo", "xtask"]:
        _stamp_xtask(root=root)
    return {line.strip() for line in done.stdout.splitlines() if line.strip()}


def verify_job(out):
    """The receipts of the components against their inputs (`cargo xtask verify`): names what no longer matches."""
    job = Job("cargo xtask verify", None, REPO, {})
    job.log = out / "verify.log"
    job.extra_env = _xtask_env()
    job.argv = ["cargo", "xtask", "verify"]
    return job


def remove_tree(path):
    """Removes a folder a job left, a read-only folder in it included; what still cannot be removed stays (nothing else depends on it)."""
    def force(func, name, _error):
        try:
            os.chmod(os.path.dirname(name), 0o700)
            os.chmod(name, 0o700)
            func(name)
        except OSError:
            pass
    shutil.rmtree(path, onexc=force)


JOB_TMP_SETTINGS = REPO / "private" / "gate.toml"      # this machine's own settings of the gate (not tracked): job_tmp = "a folder on a fast disk"
JOB_TMP_LONG = 40                                      # a job folder adds 18 characters and a test its own names: unix socket paths end at 108 bytes


def job_tmp_root(environ, settings=None):
    """(the folder the temporary folders of the jobs are made in, where that was said): the environment (`LICO_JOB_TMP`), then this machine's
    file, then `TMPDIR` as it always was. Tests wait for the disk their temporary files are on (M28-P08a: 1.2 s against 25 s for eight tests of
    the board), and the `TMPDIR` of an agent session and of a person's shell are not the same disk: the file makes every run of this machine the same."""
    if environ.get("LICO_JOB_TMP"):
        return environ["LICO_JOB_TMP"], "LICO_JOB_TMP"
    try:
        said = tomllib.loads((settings or JOB_TMP_SETTINGS).read_text()).get("job_tmp")
    except OSError:
        said = None
    if said:
        return str(said), "private/gate.toml"
    return environ.get("TMPDIR") or "/tmp", "TMPDIR"


def disk_turns(folder, sys_block=Path("/sys/dev/block")):
    """Is the disk under `folder` a rotational one? True, False, or None where the kernel does not say (a network or stacked file system)."""
    try:
        device = os.stat(folder).st_dev
        node = (sys_block / f"{os.major(device)}:{os.minor(device)}").resolve()
    except OSError:
        return None
    for place in (node, node.parent):                        # a partition has no queue of its own: its disk, one folder up, has
        flag = place / "queue" / "rotational"
        if flag.is_file():
            return flag.read_text().strip() == "1"
    return None


def job_tmp_line(root, source, turns):
    kind = {True: "a rotational disk: every test that writes a file waits for it; name a faster folder as job_tmp in private/gate.toml", False: "not a rotational disk", None: "the kind of disk is not known"}[turns]
    long = f"; {len(root)} characters, over {JOB_TMP_LONG}: a test that binds a unix socket under it can fail (108 bytes)" if len(root) > JOB_TMP_LONG else ""
    return f"job temporary folders: {root} ({source}; {kind}{long})"


JOB_LIMIT = 300                                              # seconds: the slowest job needs about 60 under the load of 15; one that hangs is a failure and does not hold the run (28 minutes, 2026-12-26)


def execute(job, slot, env):
    """Runs a job. It gets a temporary folder of its own (`TMPDIR`, which `std::env::temp_dir()` and `tempfile` in the tests find) that is removed when the job ends, however it ends:
    the scratch folders of the tests are not all removed by the tests (`gui/archive_tests.rs` left a sparse file of 9 GiB in each of 614 folders of /tmp, 2026-12-03)."""
    job.slot = slot
    began = time.monotonic()
    tmp = tempfile.mkdtemp(prefix="lico-job-", dir=env.get("TMPDIR") or "/tmp")
    try:
        with open(job.log, "wb") as log:
            proc = subprocess.Popen(job.argv, cwd=job.cwd, env={**env, "TMPDIR": tmp, **job.extra_env, "LICO_WORKER": str(slot)}, stdout=log, stderr=subprocess.STDOUT,
                                    start_new_session=True)
            job.pid = proc.pid
            try:
                job.rc = proc.wait(JOB_LIMIT)
            except subprocess.TimeoutExpired:
                os.killpg(proc.pid, signal.SIGKILL)
                job.rc = proc.wait()
                log.write(f"\nstopped: it did not end within {JOB_LIMIT} s\n".encode())
    finally:
        remove_tree(tmp)
    job.seconds = time.monotonic() - began
    if job.ledger and job.ledger.exists():
        job.rows = json.loads(job.ledger.read_text())["tests"]
    elif job.ledger and job.ledger.with_suffix(".jsonl").exists():       # the run was killed: what finished is in the journal
        job.rows = [json.loads(line) for line in job.ledger.with_suffix(".jsonl").read_text().splitlines() if line]
    return job


def selected_nothing(job):
    """A run of the unit tests with module filters in which no test ran proves nothing: the filters name a module that is not there any more (it became a component, was renamed) or a typo.
    Cargo says `ok` for it, so the log is read: tests ran, or the job failed."""
    argv = job.argv or []
    if job.ledger is not None or argv[:2] != ["cargo", "test"] or "-p" not in argv or "--lib" not in argv or "--" not in argv or not job.log or not Path(job.log).exists():
        return False
    text = Path(job.log).read_text(errors="replace")
    return "test result:" in text and sum(int(n) for n in re.findall(r"(\d+) passed", text)) == 0


def passed(job, acceptance_only):
    """rc 0; or pytest's 5 (nothing collected) for a file the map names as acceptance-only, whose every test the daily run leaves out.
    Anywhere else nothing collected is a mistake - a mistyped marker, an addopts that deselects everything - and not a pass.
    The unit tests run with module filters must run at least one test (`selected_nothing`)."""
    if job.rc == 0 and selected_nothing(job):
        return False
    return job.rc == 0 or (job.rc == 5 and job.ledger is not None and job.name in acceptance_only)


def summary(document, jobs, acceptance_only, broken, code, load):
    """What a run leaves behind in `private/suite/<stamp>/summary.json`, whether or not it was asked for a ledger: how long, how much memory, what was skipped, what was slow, what
    failed. The load of the machine is in it because the same suite takes twice as long beside other work (M29-P13)."""
    short = {key: value for key, value in document.items() if key != "tests"}
    return {**short, "exit_code": code, "guards": broken, "load_1min": load, "tests": len(document["tests"]),
            "jobs": [{"name": job.name, "seconds": round(job.seconds, 1), "passed": passed(job, acceptance_only)} for job in sorted(jobs, key=lambda job: -job.seconds)],
            "slowest_tests": [{key: row.get(key) for key in ("nodeid", "wall_s", "peak_rss_mib", "outcome")} for row in document["tests"][:SLOWEST]]}


# --- run ------------------------------------------------------------------------------------------------------

def use_receipts(args, selection):
    """(whether a receipt may skip a file, what to tell the reader). A selection of EVERYTHING means a changed file nobody declared:
    such a file is in no receipt key, so a receipt cannot say it is safe to skip - the run behaves as `--cold`."""
    if not args.receipts or args.cold:
        return False, None
    if selection is not None and selection.everything:
        return False, "a changed file nobody declared selects everything (default-deny): receipts are ignored, as with --cold"
    return True, None


def judged_selection(args, selection, files):
    """The selection the receipts of a run are judged by. `--changed` has its own. A run of named files, or of all of them, that asks for
    receipts is judged by what the working tree changed since HEAD: the chunks of a commit chain name their files, and a changed file
    nobody declared was skipped by receipt there and run whole by the commit hook afterwards (`M28-P10`)."""
    if selection is not None or not args.receipts or args.cold:
        return selection
    return testmap.select(testmap.changed(None), files=files)


def run(args):
    files = testmap.tracked()
    tmap = testmap.load_map()
    every = sorted(f for f in files if re.fullmatch(r"tests/test_[^/]+\.py", f))
    selection, cargo_filters = None, []
    if args.changed is not None:
        base_arg = {"base": args.changed} if args.changed else {}
        selection = testmap.select(testmap.changed(args.changed or None), files=files, **base_arg)
        wanted = selection.tests(every)
        cargo_filters = None if "" in selection.cargo else sorted(selection.cargo)
        print(testmap.render(selection, every), flush=True)
    else:
        wanted = [f for f in (args.paths or every) if f in every or Path(f).exists()]
        cargo_filters = None if not args.paths else []
    full = args.changed is None and not args.paths
    explicit = os.environ.get("LICO_BUILD_PROFILE")
    if explicit:
        if explicit not in ("gate", "release"):
            raise ValueError(f"unknown LICO_BUILD_PROFILE: {explicit!r}")
        profile = explicit
    else:
        profile = select_build_profile(wanted, full=full, acceptance=False)
    prev_profile = os.environ.get("LICO_BUILD_PROFILE")
    os.environ["LICO_BUILD_PROFILE"] = profile
    try:
        use_receipt, why_not = use_receipts(args, judged_selection(args, selection, files))
        if why_not:
            print(why_not, flush=True)
        jobs = []
        tree = Tree(os.getpid())            # the one tree and the one sampler: the whole run is measured from here, the build included
        tree.where = "the build"
        stop = threading.Event()
        clock0 = time.monotonic()

        def sampler():
            while not stop.wait(INTERVAL):
                tree.where = f"{time.monotonic() - clock0:.0f} s into the run: " + (", ".join(j.name for j in jobs if j.slot and j.rc is None) or "the build")
                tree.sample()                                    # a new peak keeps the text above: what was running when it was reached

        threading.Thread(target=sampler, name="suite-sampler", daemon=True).start()
        cargo_specs = []
        if cargo_filters is None:
            cargo_specs = [("cargo_host", "lico-host", []), ("cargo_gui", "lico-gui", [])]
        elif cargo_filters:
            host_filters = [f for f in cargo_filters if not f.startswith("gui::")]
            gui_filters = [f for f in cargo_filters if f.startswith("gui::")]
            if host_filters:
                cargo_specs.append(("cargo_host", "lico-host", host_filters))
            if gui_filters:
                cargo_specs.append(("cargo_gui", "lico-gui", gui_filters))
        needs_binary_build = full or bool(cargo_specs) or any(receipts.uses_binaries(f, tmap) for f in wanted)
        if needs_binary_build:
            build_line, build_s = ensure_build(files)
        else:
            build_line, build_s = f"build ({profile}): skipped (no selected test uses the product binaries)", 0.0
        print(build_line, flush=True)

        graph = pygraph.python_deps(wanted, files)
        hashes = receipts.git_index_digests(files)
        binary_hashes = receipts.binaries() if needs_binary_build else {}
        acceptance_only = set(tmap.get("acceptance", {}).get("only", []))
        keys = {f: receipts.key(f, graph, tmap, files, hashes, binary_hashes) for f in wanted}
        skipped = []
        if use_receipt:
            skipped = [f for f in wanted if receipts.valid(f, keys[f])]
            for f in skipped:
                print(f"skipped (receipt) {f}", flush=True)
        tried = lastpass.tree() if full or args.changed is not None else None
        good = lastpass.still_good(tried, files, every, profile) if use_receipt and args.changed is not None else set()
        lasting = sorted(good & (set(wanted) - set(skipped)))
        if lasting:
            print(f"skipped (passed on the last tree, and no change since then needs them): {len(lasting)} file(s)", flush=True)
        skipped += lasting
        todo = [f for f in wanted if f not in skipped]

        stamp = time.strftime("%Y%m%d-%H%M%S")
        out = LOGS / stamp
        out.mkdir(parents=True, exist_ok=True)
        estimate = receipts.durations()
        jobs.extend(pytest_job(f, out) for f in sorted(todo, key=lambda f: -estimate.get(f, 10.0)))
        tree_digest = source_hash(files) if cargo_specs else ""
        cargo_skipped, cargo_receipts, pending_cargo = 0, {}, []
        for rname, pkg, sub_filters in cargo_specs:
            rkey = hashlib.sha256((tree_digest + repr(sub_filters)).encode()).hexdigest()
            if use_receipt and receipts.valid(rname, rkey):
                cargo_skipped += 1
                print(f"skipped (receipt) cargo test -p {pkg} --lib", flush=True)
            else:
                pending_cargo.append((rname, pkg, sub_filters, rkey))
        if pending_cargo:
            test_build_s = ensure_cargo_test_build()
            build_s += test_build_s
            if test_build_s >= 0.5:
                build_line = f"{build_line} (+ {test_build_s:.1f} s test build)"
            for idx, (rname, pkg, sub_filters, rkey) in enumerate(pending_cargo):
                unit_job = cargo_job(sub_filters, out, package=pkg)
                cargo_receipts[id(unit_job)] = (rname, rkey)
                jobs.insert(idx, unit_job)
        run_xtask = (args.changed is None and not args.paths) or (selection is not None and selection.xtask)
        xtask_arch_only = bool(run_xtask and selection is not None and not selection.xtask_full and not full)
        xtask_rname = "xtask_arch" if xtask_arch_only else "xtask"
        xtask_key = (_xtask_arch_inputs_hash(files, hashes=hashes) if xtask_arch_only else _xtask_inputs_hash(files, include_component_sources=False, hashes=hashes)) if run_xtask else None
        xtask_unit, xtask_skipped = None, False
        if run_xtask:
            if use_receipt and receipts.valid(xtask_rname, xtask_key):
                xtask_skipped = True
                print(f"skipped (receipt) cargo test -p lico-xtask{' --test arch_guards' if xtask_arch_only else ''}", flush=True)
            else:
                xtask_unit = xtask_job(out, arch_only=xtask_arch_only)
                jobs.insert(len(pending_cargo), xtask_unit)
        names = sorted(selection.components) if selection is not None else []
        if full:
            names = sorted(name for name, _ in testmap.component_packages(testmap.tracked()).values())
        ran_stale = bool(use_receipt and names)
        stale = stale_components() if ran_stale else None
        xtask_prefix = _xtask_cmd([])
        component_skipped, component_queued = [], 0
        for name in names:
            if stale is not None and name not in stale:
                component_skipped.append(name)
                print(f"skipped (component receipt) {name}", flush=True)
            else:
                unit = component_job(name, out)
                if unit.argv[:2] == ["cargo", "xtask"]:
                    unit.argv = [*xtask_prefix, *unit.argv[2:]]
                jobs.append(unit)
                component_queued += 1
        run_verify = full or (selection is not None and (selection.verify or selection.components))
        verify_key = _xtask_inputs_hash(files, include_component_sources=True, hashes=hashes) if run_verify else None
        verify_unit, verify_skipped, verify_lent = None, False, None
        if run_verify:
            if use_receipt and receipts.valid("verify", verify_key):
                verify_skipped = True
                print("skipped (receipt) cargo xtask verify", flush=True)
            elif ran_stale and stale == set() and component_queued == 0:
                verify_skipped = True
                verify_lent = receipts.lend("verify", verify_key, 0, 0.0)
                print("skipped (stale proved empty) cargo xtask verify", flush=True)
            else:
                verify_unit = verify_job(out)
                if verify_unit.argv[:2] == ["cargo", "xtask"]:
                    verify_unit.argv = [*xtask_prefix, *verify_unit.argv[2:]]
                jobs.append(verify_unit)
        total_skipped = len(skipped) + cargo_skipped + int(xtask_skipped) + int(verify_skipped) + len(component_skipped)
        if not jobs:
            stop.set()
            lastpass.write(tried, good | set(skipped), profile)
            print(f"nothing to run: {len(skipped)} file(s) skipped by receipt" + (f" (+ {total_skipped - len(skipped)} rust/verify skipped)" if total_skipped > len(skipped) else ""))
            return 0

        job_tmp, said_by = job_tmp_root(os.environ)
        try:
            Path(job_tmp).mkdir(parents=True, exist_ok=True)
        except OSError as error:
            stop.set()
            print(f"the folder of the job temporary folders cannot be made: {job_tmp} ({said_by}): {error}")
            return 2
        print(job_tmp_line(job_tmp, said_by, disk_turns(job_tmp)), flush=True)
        env = dict(os.environ, PYTHONPATH=f"{REPO / 'src'}:{REPO}", LICO_BUILD_ROOT=str(receipts.build_root()), LICO_BUILD_PROFILE=profile, TMPDIR=job_tmp)
        pending, finished = queue.Queue(), []
        for job in jobs:
            pending.put(job)
        slots = queue.Queue()
        workers = max(1, min(args.workers, len(jobs)))
        for n in range(workers):
            slots.put(n + 1)
        load = [round(os.getloadavg()[0], 1)]
        began = time.monotonic()                                 # the cold-run limit counts from here: the tests, not the build
        build_peak = tree.run_peak                               # the build (rustc and the linker, 1.2 GiB) is alone: the peak of the tests is judged from here
        tree.run_peak, tree.run_peak_at, tree.run_peak_split = 0, "", {}
        table = budget()
        given, giving = {}, threading.Lock()                     # the receipts this run gave as its jobs passed, each with what it replaced

        def receipt_of(job):
            """(the name of the receipt of a job, its key): a test file has one, the unit tests, xtask, and verify have one, component runs use RECEIPT.json."""
            if job.ledger:
                return job.name, keys[job.name]
            if id(job) in cargo_receipts:
                return cargo_receipts[id(job)]
            if job is xtask_unit:
                return xtask_rname, xtask_key
            if job is verify_unit:
                return "verify", verify_key
            return None, None

        def give(job):
            """A job that passed gets its receipt when it ends, so that a run that is killed (the 300 s of the commit hook) keeps what it had shown. Not when a test of the job is over its
            budget or the memory is already over the bound: a guard refuses such a run at its end, and no receipt may be there for it even for a moment. A run that a guard refuses for
            something that comes later takes these back at its end."""
            name, key = receipt_of(job)
            if name is None or not passed(job, acceptance_only) or over_budget(job.rows, table) or mib(tree.run_peak) > table["peak_rss_mib"] or mib(build_peak) > table.get("build_peak_rss_mib", 3072):
                return
            with giving:
                given[name] = receipts.lend(name, key, len(job.rows), job.seconds)

        def worker():
            while True:
                try:
                    job = pending.get_nowait()
                except queue.Empty:
                    return
                slot = slots.get()
                try:
                    execute(job, slot, env)
                finally:
                    slots.put(slot)
                give(job)
                finished.append(job)
                count = len(job.rows) or "-"
                print(f"[{time.monotonic() - began:6.1f} s] {'ok  ' if passed(job, acceptance_only) else 'FAIL'} {job.name}  {count} tests  {job.seconds:.1f} s  (worker {job.slot})"
                      + ("  no test ran: a filter that selects nothing proves nothing" if job.rc == 0 and selected_nothing(job) else ""), flush=True)

        threads = [threading.Thread(target=worker) for _ in range(workers)]
        try:
            for t in threads:
                t.start()
            for t in threads:
                t.join()
        except KeyboardInterrupt:
            for job in jobs:
                if getattr(job, "pid", None) and job.rc is None:
                    try:
                        os.killpg(job.pid, signal.SIGTERM)
                    except OSError:
                        pass
            raise
        stop.set()
        tree.sample()
        wall = time.monotonic() - began

        rows = [dict(row, worker=job.slot) for job in finished for row in job.rows]
        failing = [job for job in finished if not passed(job, acceptance_only)]
        for job in failing:
            tail = job.log.read_text(errors="replace").splitlines()[-40:]
            print(f"\n--- {job.name} (rc {job.rc}), the end of {os.path.relpath(job.log, REPO)}\n" + "\n".join(tail))
        slow = over_budget(rows, table)
        peak, build_peak_mib = mib(tree.run_peak), mib(build_peak)
        named = {job.pid: job.name for job in finished if getattr(job, "pid", None)}
        peak_split = sorted(((named.get(pid, "the suite's own build"), round(held / 2 ** 20)) for pid, held in tree.run_peak_split.items()), key=lambda kv: -kv[1])
        broken = []                                              # a run the guards refuse (exit 3) leaves nothing the next run can skip: what it gave as its jobs passed is taken back below
        if slow:
            broken.append(f"{len(slow)} test(s) over their budget")
        if full and not skipped and wall > table["cold_run_s"]:
            broken.append(f"the cold run took {wall:.0f} s, the limit is {table['cold_run_s']} s")
        build_limit = table.get("build_peak_rss_mib", 3072)
        if peak > table["peak_rss_mib"]:
            broken.append(f"the peak memory {peak} MiB is over the bound of {table['peak_rss_mib']} MiB")
        if build_peak_mib > build_limit:
            broken.append(f"the build's peak memory {build_peak_mib} MiB is over the bound of {build_limit} MiB")
        seen = {job.name: job.seconds for job in finished if job.ledger}
        for job in finished:                                     # a job that passed and is not in `given` had a test over its budget or ran over the memory bound: the run is broken
            name, _ = receipt_of(job)
            if name is not None and not passed(job, acceptance_only):
                receipts.forget(name)
            elif name in given and broken:
                receipts.take_back(name, given[name])
        if verify_lent is not None and broken:
            receipts.take_back("verify", verify_lent)
        if any(j.rc == 0 and j.argv[:2] == ["cargo", "xtask"] for j in finished):
            _stamp_xtask()
        receipts.save_durations(seen)
        if not broken:
            lastpass.write(tried, good | set(skipped) | {job.name for job in finished if job.ledger and passed(job, acceptance_only)}, profile)

        document = {"total_s": round(wall, 1), "peak_rss_mib": peak, "build_peak_rss_mib": build_peak_mib, "build_profile": profile,
                    "peak_at": tree.run_peak_at, "peak_split_mib": dict(peak_split), "workers": workers,
                    "files": len(todo), "skipped_by_receipt": total_skipped, "build_s": round(build_s, 1),
                    "tests": sorted(rows, key=lambda r: -r.get("wall_s", 0))}
        if args.ledger:
            Path(args.ledger).parent.mkdir(parents=True, exist_ok=True)
            Path(args.ledger).write_text(json.dumps(document, indent=1) + "\n")

        outcomes = {}
        for row in rows:
            outcomes[row.get("outcome", "unknown")] = outcomes.get(row.get("outcome", "unknown"), 0) + 1
        print(f"\n{len(rows)} tests in {len(todo)} files on {workers} worker(s): {', '.join(f'{n} {k}' for k, n in sorted(outcomes.items()))}; "
              f"{total_skipped} skipped (receipt); {wall:.1f} s; peak {peak} MiB (all workers together) {tree.run_peak_at}; {build_line}, its peak {build_peak_mib} MiB")
        if peak_split:
            print("the peak was held by: " + ", ".join(f"{name} {held} MiB" for name, held in peak_split))
        for seconds, nodeid, limit in slow:
            print(f"over budget: {seconds:.1f} s > {limit} s  {nodeid}")
        for line in broken:
            print("GUARD:", line)
        code = 1 if failing else 3 if broken else 0
        (out / "summary.json").write_text(json.dumps(summary(document, finished, acceptance_only, broken, code, load + [round(os.getloadavg()[0], 1)]), indent=1) + "\n")
        return code
    finally:
        if prev_profile is None:
            os.environ.pop("LICO_BUILD_PROFILE", None)
        else:
            os.environ["LICO_BUILD_PROFILE"] = prev_profile


def marked(marker):
    env = dict(os.environ, PYTHONPATH=f"{REPO / 'src'}:{REPO}", LICO_BUILD_ROOT=str(receipts.build_root()))
    if marker == "acceptance":
        env["LICO_BUILD_PROFILE"] = "release"
    done = subprocess.run([sys.executable, "-m", "pytest", "-o", "addopts=", "-m", marker, "-q", "-p", "no:cacheprovider", "tests"],
                          cwd=REPO, env=env)
    return done.returncode


def acceptance(args):
    """The clean-clone build: marked `acceptance`, left out of the daily run. Due when a trigger of tests/testmap.toml changes, and before a merge."""
    code = marked("acceptance")
    from lico_measure import drift   # a warning only: a program that updated itself never fails the acceptance run
    print("drift check (warns, never fails):")
    for text in drift.check():
        print("  " + text)
    return code


def select(args):
    files = testmap.tracked()
    every = sorted(f for f in files if re.fullmatch(r"tests/test_[^/]+\.py", f))
    base_arg = {"base": args.changed} if args.changed else {}
    result = testmap.select(testmap.changed(args.changed or None), files=files, **base_arg)
    if args.json:
        print(json.dumps({"everything": result.everything, "cargo": sorted(result.cargo), "tests": result.tests(every), "acceptance": result.acceptance}, indent=1))
    else:
        print(testmap.render(result, every))
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(prog="python -m lico_measure.suite", description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)
    runner = sub.add_parser("run", help="build once, run the tests on up to 15 workers")
    runner.add_argument("paths", nargs="*", help="test files; none: the whole suite")
    runner.add_argument("--changed", nargs="?", const="", default=None, metavar="BASE", help="only what the changes since BASE (default HEAD: staged, unstaged, new) need")
    runner.add_argument("--receipts", action="store_true", help="skip a test file whose receipt is current (it says: skipped (receipt))")
    runner.add_argument("--cold", action="store_true", help="ignore receipts")
    runner.add_argument("--workers", type=int, default=min(15, os.cpu_count() or 5))
    runner.add_argument("--ledger", help="write the per-test time and peak memory of the run to this file")
    chooser = sub.add_parser("select", help="print the tests a change needs")
    chooser.add_argument("--changed", nargs="?", const="", default="", metavar="BASE")
    chooser.add_argument("--json", action="store_true")
    sub.add_parser("acceptance", help="the clean-clone build")
    args = parser.parse_args(argv)
    return {"run": run, "select": select, "acceptance": acceptance}[args.command](args)


if __name__ == "__main__":
    sys.exit(main())

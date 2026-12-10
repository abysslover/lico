"""The version rule of spec/versioning.md: a new component starts at 0.0.1, an agent only raises the patch, a minor or a major step needs the owner's words."""
import subprocess
import tomllib
from pathlib import Path

from lico_measure import testmap

APPROVED = tomllib.loads((testmap.REPO / "tests" / "version_steps_approved.toml").read_text()).get("step", [])
# The three packages of the program (M26-P03): the library, the window, the executable. They carry one version (the last test below).
MANIFESTS = ["src/host/hostd/Cargo.toml", "src/host/gui/Cargo.toml", "src/host/lico/Cargo.toml"]


def parse(text):
    return tuple(int(n) for n in text.split("."))


def step_problem(name, old, new, approved):
    """The sentence that says why the step from `old` to `new` of the crate `name` is not allowed, or None when it is. `old` is None for a crate that is new."""
    if any(a["crate"] == name and a.get("from") == old and a["to"] == new for a in approved):
        return None
    if old is None:
        return None if parse(new) == (0, 0, 1) else f"{name} is new and starts at {new}: a new component starts at 0.0.1"
    (a, b, c), (x, y, z) = parse(old), parse(new)
    if (x, y, z) == (a, b, c) or (x, y) == (a, b) and z > c or (c == 99 and (x, y, z) == (a, b + 1, 0)):
        return None
    if (x, y, z) < (a, b, c):
        return f"{name} goes down from {old} to {new}: a version is never lowered or reused"
    return f"{name} goes from {old} to {new}: an agent raises only the patch (the minor at the carry from 99); a bigger step needs the owner's words in tests/version_steps_approved.toml"


def name_and_version(text):
    package = tomllib.loads(text)["package"]
    return package["name"], package["version"]


def parent_text(path):
    done = subprocess.run(["git", "show", f"HEAD:{path}"], cwd=testmap.REPO, capture_output=True, text=True)
    return done.stdout if done.returncode == 0 else None


def manifests():
    return MANIFESTS + sorted(str(p.relative_to(testmap.REPO)) for p in (testmap.REPO / "components").glob("*/Cargo.toml"))


def problems(paths, read_now, read_parent, approved):
    found = []
    for path in paths:
        name, now = name_and_version(read_now(path))
        before = read_parent(path)
        if before is None and path in MANIFESTS:
            continue                                         # the program always exists; no parent means no history to read (a bare copy)
        old = name_and_version(before)[1] if before is not None else None
        why = step_problem(name, old, now, approved)
        if why:
            found.append(f"{path}: {why}")
    return found


def test_no_crate_takes_a_step_of_version_that_the_rule_does_not_allow():
    now = lambda p: (testmap.REPO / p).read_text()
    assert problems(manifests(), now, parent_text, APPROVED) == []


def test_the_rule_refuses_a_new_component_not_at_0_0_1_a_lowering_and_a_minor_step_and_accepts_the_patch_the_carry_and_a_recorded_step():
    assert step_problem("c", None, "0.0.1", []) is None
    assert "starts at 0.1.0" in step_problem("c", None, "0.1.0", [])
    assert "starts at 1.0.0" in step_problem("c", None, "1.0.0", [])
    assert step_problem("c", "0.0.1", "0.0.2", []) is None
    assert step_problem("c", "0.9.39", "0.9.40", []) is None
    assert step_problem("c", "0.0.99", "0.1.0", []) is None
    assert step_problem("c", "0.0.7", "0.0.7", []) is None
    assert "needs the owner" in step_problem("c", "0.0.7", "0.1.0", [])
    assert "needs the owner" in step_problem("c", "0.0.98", "0.1.0", [])
    assert "needs the owner" in step_problem("c", "0.9.40", "1.0.0", [])
    assert "never lowered" in step_problem("c", "0.9.40", "0.9.39", [])
    assert "never lowered" in step_problem("c", "1.0.0", "0.1.0", [])
    approved = [{"crate": "c", "from": "0.0.7", "to": "0.1.0", "approved": "words"}]
    assert step_problem("c", "0.0.7", "0.1.0", approved) is None
    assert step_problem("c", "0.0.7", "0.2.0", approved) is not None, "a recorded step is that step and no other"
    assert step_problem("d", "0.0.7", "0.1.0", approved) is not None, "and of that crate only"


def test_the_check_reads_the_parent_commit_and_names_the_manifest_that_broke_the_rule():
    files = {"components/a/Cargo.toml": '[package]\nname = "a"\nversion = "0.1.0"\n', "components/b/Cargo.toml": '[package]\nname = "b"\nversion = "0.0.2"\n'}
    parent = {"components/b/Cargo.toml": '[package]\nname = "b"\nversion = "0.0.1"\n'}
    found = problems(list(files), files.__getitem__, parent.get, [])
    assert found == ["components/a/Cargo.toml: a is new and starts at 0.1.0: a new component starts at 0.0.1"]


def test_the_rule_is_written_where_the_agents_are_pointed_and_names_this_test_and_the_record_of_approved_steps():
    spec = (testmap.REPO / "spec" / "versioning.md").read_text()
    for named in ("tests/test_version_rules.py", "tests/version_steps_approved.toml", "starts at `0.0.1`"):
        assert named in spec, f"spec/versioning.md no longer names {named}"
    assert "spec/versioning.md" in (testmap.REPO / "CONTRIBUTING.md").read_text()


def test_the_three_packages_of_the_program_carry_one_version():
    """`lico --version` is read from the library (`ident.rs`), the window and the executable are built from the same checkout: a different number in one of them would say a program that no one built."""
    versions = {path: name_and_version((testmap.REPO / path).read_text())[1] for path in MANIFESTS}
    assert len(set(versions.values())) == 1, versions

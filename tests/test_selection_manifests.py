"""What a change of a Cargo manifest selects, and what a file that enters the tree selects (src/lico_measure/manifests.py, asked by
src/lico_measure/testmap.py) - on small git trees written for the purpose. No process of the product runs here, and of the real tree one line
is read: the resolver of the workspace, on which the rule for the dependencies of a component's tests stands."""
import argparse
import subprocess
import sys
import tomllib

from lico_measure import manifests, receipts, suite, testmap

HOSTD = "src/host/hostd/src/"
GUARD, HOST, OTHER, LISTED = "tests/test_guard.py", "tests/test_host.py", "tests/test_other.py", "tests/test_listed.py"
TMAP = {
    "areas": {GUARD: [], HOST: ["host"], OTHER: ["other"], LISTED: []},
    "rust": {"modules": {"x": ["host"], "y": ["other"], "unified": ["*"]}},
    "always": {"tests": [GUARD]},
    "tree": {"tests": [LISTED]},
    "inert": [{"glob": "**/*.md", "reason": "documents"}],
}
A, B, C = "components/a/Cargo.toml", "components/b/Cargo.toml", "components/c/Cargo.toml"
TREE = {
    A: '[package]\nname = "lico-a"\nversion = "0.0.1"\nedition = "2021"\n\n[dependencies]\n\n[package.metadata.lico]\npurpose = "a"\n',
    "components/a/src/lib.rs": "pub fn f() {}\n",
    B: '[package]\nname = "lico-b"\nversion = "0.0.1"\n\n[dependencies]\nlico-a = { path = "../a" }\n',
    "components/b/src/lib.rs": "pub fn g() { lico_a::f() }\n",
    C: '[package]\nname = "lico-c"\nversion = "0.0.1"\n',
    "components/c/src/lib.rs": 'pub mod said;\n',
    "components/c/src/said.rs": 'pub const VERSION: &str = env!("CARGO_PKG_VERSION");\n',
    "components/t/Cargo.toml": '[package]\nname = "lico-t"\nversion = "0.0.1"\n',
    "components/t/src/lib.rs": "pub fn stand_in() {}\n",
    HOSTD + "lib.rs": "pub mod x;\npub mod y;\n", HOSTD + "x.rs": "use lico_a::f;\n", HOSTD + "y.rs": "use lico_c::said::VERSION;\n",
    **{name: "def test_it(): pass\n" for name in (GUARD, HOST, OTHER, LISTED)},
}
EVERY = sorted(TMAP["areas"])


def git(directory, *args):
    return subprocess.run(["git", "-C", str(directory), "-c", "user.name=t", "-c", "user.email=t@t", *args], capture_output=True, text=True, check=True).stdout


def a_tree(folder):
    """The small tree, committed; its first commit."""
    git(folder, "init", "-q")
    for name, text in TREE.items():
        (folder / name).parent.mkdir(parents=True, exist_ok=True)
        (folder / name).write_text(text)
    git(folder, "add", ".")
    git(folder, "commit", "-q", "-m", "base")
    return git(folder, "rev-parse", "HEAD").strip()


def chosen(folder, *paths, base=None, more=()):
    files = sorted({*TREE, *more})
    result = testmap.select(list(paths), tmap=TMAP, files=files, root=folder, base=base)
    return result, result.tests(EVERY)


def why(result):
    return " | ".join(reason for _, reason in result.reasons)


def test_the_version_line_of_a_component_selects_its_own_tests_and_the_receipts_and_no_test_of_those_that_use_it(tmp_path):
    base = a_tree(tmp_path)
    wide, tests = chosen(tmp_path, "components/a/src/lib.rs")
    assert (tests, wide.cargo, wide.components) == ([GUARD, HOST], {"x::"}, {"lico-a", "lico-b"}), "a source of the component: the tests of the module that uses it"
    assert manifests.component_manifest_change(A, None, tmp_path) is None and chosen(tmp_path, A)[1] == [GUARD, HOST], "a manifest that is as it was is asked about as a source is"
    (tmp_path / A).write_text(TREE[A].replace('version = "0.0.1"', 'version = "0.0.2"'))
    assert manifests.component_manifest_change(A, None, tmp_path) == {"version"}
    narrow, tests = chosen(tmp_path, A)
    assert (tests, narrow.cargo, narrow.components, narrow.verify, narrow.everything) == ([GUARD], set(), {"lico-a", "lico-b"}, True, False), why(narrow)
    assert "only its version line" in why(narrow) and "read by" not in why(narrow), why(narrow)
    # committed after the base: the same answer against the base, and the manifest is as it was against the commit that holds it
    git(tmp_path, "commit", "-q", "-am", "the version")
    assert chosen(tmp_path, A, base=base)[1] == [GUARD] and manifests.component_manifest_change(A, base, tmp_path) == {"version"}
    assert chosen(tmp_path, A)[1] == [GUARD, HOST]
    print(f"a source of the component -> {[GUARD, HOST]}; its version line alone -> {tests}, the component's own tests and those of lico-b, the receipts verified")


def test_the_version_line_of_a_component_that_reads_its_version_selects_what_the_source_that_reads_it_selects(tmp_path):
    a_tree(tmp_path)
    assert manifests.version_readers("c", sorted(TREE), tmp_path) == ["components/c/src/said.rs"] and manifests.version_readers("a", sorted(TREE), tmp_path) == []
    source, of_source = chosen(tmp_path, "components/c/src/said.rs")
    assert (of_source, source.cargo) == ([GUARD, OTHER], {"y::"})
    (tmp_path / C).write_text(TREE[C].replace('version = "0.0.1"', 'version = "0.0.2"'))
    result, tests = chosen(tmp_path, C)
    assert (tests, result.cargo, result.components, result.verify) == (of_source, source.cargo, {"lico-c"}, True), why(result)
    assert "the version is read by components/c/src/said.rs" in why(result), why(result)
    both, tests = chosen(tmp_path, C, "components/c/src/said.rs")
    assert tests == of_source and [where for where, _ in both.reasons].count("components/c/src/said.rs") == 1, "the source is asked about once when it changed too"


def test_the_dependencies_of_the_tests_of_a_component_select_its_own_tests_and_any_other_line_of_its_manifest_selects_as_a_source_does(tmp_path):
    a_tree(tmp_path)
    with_dev = TREE[A].replace("[package.metadata.lico]", '[dev-dependencies]\nlico-t = { path = "../t" }\n\n[package.metadata.lico]')
    (tmp_path / A).write_text(with_dev)
    result, tests = chosen(tmp_path, A)
    assert manifests.component_manifest_change(A, None, tmp_path) == {"dev"} and (tests, result.cargo, result.components, result.verify) == ([GUARD], set(), {"lico-a", "lico-b"}, True), why(result)
    assert "only the dependencies of its tests" in why(result), why(result)
    (tmp_path / A).write_text(with_dev.replace('version = "0.0.1"', 'version = "0.0.2"'))
    result, tests = chosen(tmp_path, A)
    assert manifests.component_manifest_change(A, None, tmp_path) == {"dev", "version"} and tests == [GUARD] and "only its version line and the dependencies of its tests" in why(result), why(result)
    wide = {
        "a dependency of the product": TREE[A].replace("[dependencies]\n", '[dependencies]\nlico-t = { path = "../t" }\n'),
        "the edition": TREE[A].replace('edition = "2021"', 'edition = "2018"'),
        "a feature": TREE[A] + "\n[features]\ntesting = []\n",
        "what the component says of itself": TREE[A].replace('purpose = "a"', 'purpose = "b"'),
        "the version and the edition": TREE[A].replace('version = "0.0.1"', 'version = "0.0.2"').replace('edition = "2021"', 'edition = "2018"'),
        "the version and a dependency of the product": TREE[A].replace('version = "0.0.1"', 'version = "0.0.2"').replace("[dependencies]\n", '[dependencies]\nlico-t = { path = "../t" }\n'),
        "a text that is no manifest": "[package\n",
    }
    for what, text in wide.items():
        (tmp_path / A).write_text(text)
        assert manifests.component_manifest_change(A, None, tmp_path) is None, what
        if what != "a text that is no manifest":           # the index of the tree reads every manifest, so a broken one is not selected at all: it stops the build
            assert chosen(tmp_path, A)[1] == [GUARD, HOST], what
    (tmp_path / A).write_text(TREE[A])
    new = "components/n/Cargo.toml"
    (tmp_path / new).parent.mkdir(parents=True)
    (tmp_path / new).write_text('[package]\nname = "lico-n"\nversion = "0.0.1"\n')
    assert manifests.component_manifest_change(new, None, tmp_path) is None, "a manifest that is new is no version line"
    print(f"the dependencies of the tests -> {[GUARD]}; {len(wide)} other changes of the manifest -> as a source of the component")


def test_a_file_that_enters_the_tree_selects_the_tests_that_read_which_files_exist(tmp_path):
    # M30-P11 added a component, and the test that pins the list of the components was not run: a file that left the tree selected it, one that entered did not
    base = a_tree(tmp_path)
    assert LISTED not in chosen(tmp_path, "components/a/src/lib.rs")[1], "a file that was there selects no reader of the tree"
    new = "components/a/src/more.rs"
    (tmp_path / new).write_text("pub fn more() {}\n")
    result, tests = chosen(tmp_path, new, more=[new])
    assert LISTED in tests and "entered the tree (1 file(s))" in why(result), why(result)
    assert manifests.entered([new, "components/a/src/lib.rs", "components/a/src/never.rs"], None, tmp_path) == [new], "one that was there and one that does not exist did not enter"
    note = "notes/a.md"
    (tmp_path / note).parent.mkdir()
    (tmp_path / note).write_text("x\n")
    assert chosen(tmp_path, note, more=[note])[1] == [], "a file no test reads selects no reader of the tree when it enters"
    # committed after the base: it entered against the base, and it is there against the commit that holds it
    git(tmp_path, "add", ".")
    git(tmp_path, "commit", "-q", "-m", "more")
    assert LISTED in chosen(tmp_path, new, base=base, more=[new])[1] and LISTED not in chosen(tmp_path, new, more=[new])[1]
    (tmp_path / new).unlink()
    gone, tests = chosen(tmp_path, new, more=[new])
    assert LISTED in tests and "left the tree" in why(gone) and "entered" not in why(gone), why(gone)
    assert manifests.entered([], None, tmp_path) == [] and manifests.entered([new], "no-such-commit", tmp_path) == []


def test_a_folder_that_is_no_repository_has_no_file_that_entered_and_no_version_line(tmp_path):
    for name, text in TREE.items():
        (tmp_path / name).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / name).write_text(text)
    git(tmp_path, "init", "-q")                              # a repository with no commit: nothing to compare with
    assert manifests.entered(["components/a/src/lib.rs"], None, tmp_path) == [] and manifests.component_manifest_change(A, None, tmp_path) is None
    assert chosen(tmp_path, A)[1] == [GUARD, HOST] and LISTED not in chosen(tmp_path, "components/a/src/lib.rs")[1]


def test_the_workspace_keeps_the_dependencies_of_tests_out_of_the_other_builds():
    # the rule for `[dev-dependencies]` stands on this: with the feature resolver 1 a feature a test dependency turns on is turned on in the product too
    assert tomllib.loads((testmap.REPO / "Cargo.toml").read_text())["workspace"]["resolver"] == "2"


def test_version_only_manifest_changes_avoid_full_selection_while_external_or_profile_edits_widen(tmp_path):
    git(tmp_path, "init", "-q")
    for rel, body in {
        "Cargo.toml": '[workspace]\nmembers = ["components/a"]\n[profile.release]\nopt-level = 2\n',
        "Cargo.lock": 'version = 4\n[[package]]\nname = "lico"\nversion = "0.9.76"\n[[package]]\nname = "serde_json"\nversion = "1.0.1"\nsource = "registry"\nchecksum = "aaa"\n',
        "src/host/lico/Cargo.toml": '[package]\nname = "lico"\nversion = "0.9.76"\n[dependencies]\nlico-host = { path = "../hostd" }\n',
        "components/a/Cargo.toml": '[package]\nname = "lico-a"\nversion = "0.0.1"\n',
        **{f"tests/test_{k}.py": f"def test_{k[0]}(): pass\n" for k in ("version_rules", "control_parity", "identity", "single_executable", "unrelated")},
    }.items():
        (tmp_path / rel).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / rel).write_text(body)
    git(tmp_path, "add", ".")
    git(tmp_path, "commit", "-q", "-m", "base")
    tmap = {"areas": {"tests/test_version_rules.py": [], "tests/test_control_parity.py": ["core_host"], "tests/test_identity.py": ["core_gui"], "tests/test_single_executable.py": ["core_gui"], "tests/test_unrelated.py": ["core_host"]},
            "rust": {"modules": {}, "everything": ["Cargo.toml", "Cargo.lock", "src/host/lico/Cargo.toml"]}}
    files = sorted(tmap["areas"]) + ["Cargo.toml", "Cargo.lock", "src/host/lico/Cargo.toml", "components/a/Cargo.toml"]
    (tmp_path / "Cargo.toml").write_text('[workspace]\nmembers = ["components/a", "components/b"]\n[profile.release]\nopt-level = 2\n')
    (tmp_path / "Cargo.lock").write_text('version = 4\n[[package]]\nname = "lico"\nversion = "0.9.77"\n[[package]]\nname = "serde_json"\nversion = "1.0.1"\nsource = "registry"\nchecksum = "aaa"\n')
    (tmp_path / "src/host/lico/Cargo.toml").write_text('[package]\nname = "lico"\nversion = "0.9.77"\n[dependencies]\nlico-host = { path = "../hostd" }\n')
    res = testmap.select(["Cargo.toml", "Cargo.lock", "src/host/lico/Cargo.toml"], tmap=tmap, files=files, root=tmp_path)
    assert res.verify and not res.components and not res.cargo and not res.xtask
    assert "tests/test_unrelated.py" not in res.tests(list(tmap["areas"])) and "tests/test_version_rules.py" in res.tests(list(tmap["areas"]))
    (tmp_path / "Cargo.lock").write_text('version = 4\n[[package]]\nname = "lico"\nversion = "0.9.77"\n[[package]]\nname = "serde_json"\nversion = "1.0.2"\nsource = "registry"\nchecksum = "bbb"\n')
    wide = testmap.select(["Cargo.lock"], tmap=tmap, files=files, root=tmp_path)
    assert wide.components == {"lico-a"} and "" in wide.cargo and wide.xtask and wide.xtask_full


def test_xtask_reads_select_arch_guards_only_and_hash_excludes_receipts(tmp_path, monkeypatch):
    real_files = testmap.tracked()
    real_idx = testmap.scan_index(real_files, testmap.REPO)
    real_map = testmap.load_map()
    for p in ("components/core/src/core.rs", "src/host/hostd/src/registry.rs"):
        sel = testmap.select([p], tmap=real_map, files=real_files, _index=real_idx)
        assert sel.xtask and not sel.xtask_full, p
    sel_tool = testmap.select(["tools/xtask/src/runner.rs"], tmap=real_map, files=real_files, _index=real_idx)
    assert sel_tool.xtask and sel_tool.xtask_full
    arch_j = suite.xtask_job(tmp_path, arch_only=True)
    full_j = suite.xtask_job(tmp_path)
    assert arch_j.name == "cargo test -p lico-xtask --test arch_guards"
    assert arch_j.argv == ["cargo", "test", "--offline", "-p", "lico-xtask", "--test", "arch_guards"]
    assert full_j.name == "cargo test -p lico-xtask" and full_j.argv == ["cargo", "test", "--offline", "-p", "lico-xtask"]
    digests = {"components/core/src/core.rs": "a1", "src/host/hostd/src/registry.rs": "b1", "components/core/RECEIPT.json": "r1",
               "components/core/Cargo.toml": "m1", "src/host/hostd/Cargo.toml": "h1", "tests/system_tests.toml": "s1"}
    monkeypatch.setattr(receipts, "digest", lambda p: digests.get(p.relative_to(suite.REPO).as_posix(), "z"))
    sample_files = sorted(digests)
    base_h = suite._xtask_arch_inputs_hash(sample_files)
    digests["components/core/RECEIPT.json"] = "r2"
    assert suite._xtask_arch_inputs_hash(sample_files) == base_h
    for changed_key in ("components/core/src/core.rs", "src/host/hostd/src/registry.rs", "components/core/Cargo.toml", "src/host/hostd/Cargo.toml", "tests/system_tests.toml"):
        old = digests[changed_key]
        digests[changed_key] = old + "_new"
        assert suite._xtask_arch_inputs_hash(sample_files) != base_h, changed_key
        digests[changed_key] = old
    # suite.run caches arch-only xtask runs under receipt name `xtask_arch`
    monkeypatch.setattr(suite, "ensure_build", lambda files: ("build: skipped (test)", 0.0))
    monkeypatch.setattr(suite, "LOGS", tmp_path / "logs")
    monkeypatch.setattr(receipts, "DIRECTORY", tmp_path / "receipts")
    monkeypatch.setattr(testmap, "changed", lambda base=None, root=None: ["src/host/hostd/src/registry.rs"])
    monkeypatch.setattr(testmap, "select", lambda paths, files=None: testmap.Selection(xtask=True, xtask_full=False))
    ran = []
    def fake_job(out, *, arch_only=False):
        label = "xtask_arch" if arch_only else "xtask"
        j = suite.Job(f"cargo test -p lico-xtask{' --test arch_guards' if arch_only else ''}", [sys.executable, "-c", f"print({label!r})"], tmp_path, {})
        j.log = tmp_path / f"{label}.log"
        ran.append(label)
        return j
    monkeypatch.setattr(suite, "xtask_job", fake_job)
    asked = argparse.Namespace(changed="", paths=[], receipts=True, cold=False, workers=1, ledger=None)
    assert suite.run(asked) == 0 and ran == ["xtask_arch"]
    assert receipts.path_of("xtask_arch").is_file() and not receipts.path_of("xtask").exists()
    ran.clear()
    assert suite.run(asked) == 0 and ran == []


def test_select_skips_rust_scan_when_not_needed_and_runs_lazily_with_warnings(tmp_path, monkeypatch):
    from lico_measure import solid

    a_tree(tmp_path)
    (tmp_path / HOSTD / "x.rs").write_text("use crate::*;\nuse lico_a::f;\n")
    (tmp_path / "components/a/RECEIPT.json").write_text("{}\n")
    (tmp_path / "components/a/src/keep.rs").write_text("pub fn f() -> bool {\n    true\n}\n")
    solid.record({"components/a/src/keep.rs": {"built": 1, "noticed": 1, "no_end": 0, "no_build": 0, "missed": []}}, root=tmp_path)
    git(tmp_path, "add", ".")
    git(tmp_path, "commit", "-q", "-m", "with receipt and solid")
    (tmp_path / "components/a/src/keep.rs").write_text("pub fn f() -> bool {\n    let ok = true;\n    ok\n}\n")
    solid.record({"components/a/src/keep.rs": {"built": 1, "noticed": 1, "no_end": 0, "no_build": 0, "missed": []}}, root=tmp_path)
    files = sorted({*TREE, "components/a/RECEIPT.json", "components/a/src/keep.rs", "tests/solid.toml"})

    calls = []
    orig_scan = testmap._rust_scan
    monkeypatch.setattr(testmap, "_rust_scan", lambda *a, **kw: calls.append(1) or orig_scan(*a, **kw))

    # Receipt, solid component file, and narrow component version bump never trigger _rust_scan.
    res_rcpt = testmap.select(["components/a/RECEIPT.json"], tmap=TMAP, files=files, root=tmp_path)
    assert res_rcpt.verify and calls == []
    res_solid = testmap.select(["components/a/src/keep.rs"], tmap=TMAP, files=files, root=tmp_path)
    assert res_solid.components == {"lico-a", "lico-b"} and calls == []
    (tmp_path / A).write_text(TREE[A].replace('version = "0.0.1"', 'version = "0.0.2"'))
    res_ver = testmap.select([A], tmap=TMAP, files=files, root=tmp_path)
    assert res_ver.verify and calls == []

    # Non-solid component source triggers _rust_scan once and emits unreadable warnings.
    res_comp = testmap.select(["components/a/src/lib.rs"], tmap=TMAP, files=files, root=tmp_path)
    assert len(calls) == 1 and any("crate::" in w for w in res_comp.warnings)

    # Host Rust file and multiple Rust files in one call trigger _rust_scan exactly once.
    calls.clear()
    res_both = testmap.select(["components/a/src/lib.rs", HOSTD + "x.rs"], tmap=TMAP, files=files, root=tmp_path)
    assert len(calls) == 1 and any("crate::" in w for w in res_both.warnings)

    # Precomputed _index never calls _rust_scan.
    calls.clear()
    idx = testmap.scan_index(files, tmp_path)
    calls.clear()
    testmap.select(["components/a/src/lib.rs", HOSTD + "x.rs"], tmap=TMAP, files=files, root=tmp_path, _index=idx)
    assert calls == []


def test_xtask_hashes_reuse_provided_digests_and_fall_back_for_missing(monkeypatch):
    sample = ["Cargo.toml", "components/core/Cargo.toml", "components/core/src/core.rs", "components/core/RECEIPT.json", "tools/xtask/src/main.rs"]
    disk_calls = []
    monkeypatch.setattr(receipts, "digest", lambda p: disk_calls.append(p.relative_to(suite.REPO).as_posix()) or "disk-val")
    provided = {"Cargo.toml": "git:aaa", "components/core/Cargo.toml": "git:bbb", "components/core/src/core.rs": "git:ccc", "tools/xtask/src/main.rs": "git:ddd"}
    h_arch = suite._xtask_arch_inputs_hash(sample, hashes=provided)
    assert disk_calls == []
    h_arch_changed = suite._xtask_arch_inputs_hash(sample, hashes={**provided, "components/core/src/core.rs": "git:zzz"})
    assert h_arch_changed != h_arch
    h_xtask = suite._xtask_inputs_hash(sample, include_component_sources=False, hashes=provided)
    assert disk_calls == ["components/core/RECEIPT.json"]
    disk_calls.clear()
    h_verify = suite._xtask_inputs_hash(sample, include_component_sources=True, hashes=provided)
    assert disk_calls == ["components/core/RECEIPT.json"] and h_verify != h_xtask
    disk_calls.clear()
    suite._xtask_arch_inputs_hash(sample)
    assert set(disk_calls) == {"Cargo.toml", "components/core/Cargo.toml", "components/core/src/core.rs", "tools/xtask/src/main.rs"}

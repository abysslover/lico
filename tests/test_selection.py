"""The selection of tests by changed file (src/lico_measure/testmap.py), the receipts and the budget table - on small trees written
for the purpose, and on the real map. No process of the product runs here."""
import argparse
import re
import subprocess
import sys
import time
import tomllib
from pathlib import Path

import pytest

from lico_measure import receipts, rig, suite, testmap

HOSTD = "src/host/hostd/src/"
GUI = "src/host/gui/src/gui/"       # the window crate (M26-P03): its module is still called gui
TMAP = {
    "areas": {"tests/test_window.py": ["gui", "host"], "tests/test_host.py": ["host"], "tests/test_cred.py": ["cred"], "tests/test_logic.py": [], "tests/test_user.py": []},
    "rust": {"modules": {"core": ["host"], "gui": ["gui"], "keyring": ["cred"], "unified": ["*"]}, "everything": ["src/host/hostd/Cargo.lock"]},
    "acceptance": {"triggers": ["src/host/hostd/Cargo.lock", "tests/test_window.py"]},
    "sources": [{"glob": "src/adapters/**", "tests": ["tests/test_host.py"], "reason": "started by path"},
                {"glob": "tests/tables/names.json", "tests": ["tests/test_host.py"], "cargo": ["core::"], "reason": "read by a test and by include_str!"}],
    "inert": [{"glob": "**/*.md", "reason": "documents"}],
}
TREE = {
    "tests/test_window.py": "from lico_measure import tool\n", "tests/test_host.py": "from tests.test_logic import helper\nFIXTURE = 'turn.json'\n",
    "tests/test_cred.py": "x = 1\n", "tests/test_logic.py": "from lico_measure import pure\ndef helper(): pass\n",
    "tests/test_user.py": "from tests.test_host import FIXTURE\n", "tests/fixtures/turn.json": "{}\n", "tests/fixtures/orphan.json": "{}\n",
    "src/lico_measure/__init__.py": "", "src/lico_measure/tool.py": "from . import base\n", "src/lico_measure/base.py": "",
    "src/lico_measure/pure.py": "", "src/lico_measure/unused.py": "", "src/adapters/sim.py": "", "tests/tables/names.json": "[]\n",
    HOSTD + "unified.rs": "mod core;\nmod gui;\nmod keyring;\n", HOSTD + "core.rs": "use crate::keyring_free;\n",
    HOSTD + "gui/mod.rs": "mod ui;\nuse crate::core::Thing;\n", HOSTD + "gui/ui.rs": "use super::*;\n",
    HOSTD + "keyring.rs": "fn k() {}\n", "src/host/hostd/Cargo.lock": "", "README.md": "x\n", "notes.txt": "x\n",
}
EVERY = sorted(f for f in TREE if f.startswith("tests/test_"))


def small_file(folder, text):
    """A test file with a pytest root of its own: without one pytest lists every folder above it (6 s a job under a temporary folder of 39,310 entries, M29-P13)."""
    (folder / "pytest.ini").write_text("[pytest]\n")
    (folder / "test_small.py").write_text(text)
    return folder / "test_small.py"


@pytest.fixture()
def tree(tmp_path):
    for name, text in TREE.items():
        (tmp_path / name).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / name).write_text(text)
    return tmp_path


def chosen(tree, *paths):
    result = testmap.select(list(paths), tmap=TMAP, files=sorted(TREE), root=tree)
    return result, result.tests(EVERY)


def test_an_unmapped_file_selects_everything_and_so_does_a_python_file_no_test_imports(tree):
    for path in ("notes.txt", "src/lico_measure/unused.py", "tests/fixtures/orphan.json"):
        result, tests = chosen(tree, path)
        assert result.everything and tests == EVERY and "" in result.cargo, path
        print(f"{path} -> everything ({len(tests)} of {len(EVERY)} test files, all unit tests)")


def test_a_changed_test_file_selects_itself_and_the_tests_that_import_it(tree):
    assert chosen(tree, "tests/test_cred.py")[1] == ["tests/test_cred.py"]
    assert chosen(tree, "tests/test_host.py")[1] == ["tests/test_host.py", "tests/test_user.py"]
    print("tests/test_host.py -> tests/test_host.py, tests/test_user.py (its importer)")


def test_a_python_source_selects_the_tests_that_import_it_directly_or_through_other_modules(tree):
    assert chosen(tree, "src/lico_measure/tool.py")[1] == ["tests/test_window.py"]
    assert chosen(tree, "src/lico_measure/base.py")[1] == ["tests/test_window.py"]                  # tool imports base
    assert chosen(tree, "src/lico_measure/pure.py")[1] == ["tests/test_host.py", "tests/test_logic.py", "tests/test_user.py"]     # through test_logic


def test_a_rust_module_selects_its_unit_tests_those_of_its_users_and_the_tests_that_start_what_runs_it(tree):
    result, tests = chosen(tree, HOSTD + "gui/ui.rs")
    assert (result.cargo, tests) == ({"gui::"}, ["tests/test_window.py"])                           # nothing uses gui
    result, tests = chosen(tree, HOSTD + "keyring.rs")
    assert (result.cargo, tests) == ({"keyring::"}, ["tests/test_cred.py"])
    result, tests = chosen(tree, HOSTD + "core.rs")
    assert result.cargo == {"core::", "gui::"} and tests == ["tests/test_host.py", "tests/test_window.py"]     # gui uses core
    assert "tests/test_logic.py" not in tests and not result.everything
    print("gui/ui.rs -> cargo gui::; tests/test_window.py | core.rs -> cargo core:: gui::; tests/test_host.py, tests/test_window.py")


def test_a_change_to_the_tools_selects_their_own_cargo_tests_and_no_test_of_the_product(tree):
    (tree / "tools" / "xtask" / "src").mkdir(parents=True)
    (tree / "tools" / "xtask" / "src" / "graph.rs").write_text("")
    result, tests = chosen(tree, "tools/xtask/src/graph.rs")
    assert result.xtask and not result.everything and not result.cargo and tests == []
    assert not chosen(tree, "README.md")[0].xtask, "a document does not need the tools' tests"


def test_a_rust_module_the_map_does_not_know_selects_everything(tree):
    (tree / (HOSTD + "newmod.rs")).write_text("")
    assert chosen(tree, HOSTD + "newmod.rs")[0].everything


def test_a_removed_file_of_a_module_that_left_the_tree_does_not_select_everything_but_a_file_that_is_there_still_does(tree):
    gone = HOSTD + "left/mod.rs"                                      # not in the tree: the module became a component
    result, tests = chosen(tree, gone)
    assert not result.everything and not result.cargo and tests == [] and result.reasons[0][1].startswith("inert: a removed file"), result.reasons
    (tree / (HOSTD + "newmod.rs")).write_text("")
    assert chosen(tree, HOSTD + "newmod.rs")[0].everything             # a file that exists and is in no map is still default-deny
    assert chosen(tree, HOSTD + "core.rs")[0].cargo == {"core::", "gui::"}, "a mapped module is selected as before"


def test_a_run_of_the_unit_tests_with_filters_in_which_no_test_ran_is_a_failure_and_one_in_which_tests_ran_is_not(tmp_path):
    job = suite.cargo_job(["gone::"], tmp_path)
    job.rc = 0
    job.log.write_text("running 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 2411 filtered out; finished in 0.00s\n")
    assert suite.selected_nothing(job) and not suite.passed(job, set()), "cargo says ok, the run proved nothing"
    job.log.write_text("running 3 tests\n\ntest result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 2408 filtered out; finished in 0.10s\n")
    assert not suite.selected_nothing(job) and suite.passed(job, set())
    everything = suite.cargo_job([], tmp_path)                       # no filter: the whole binary, never judged by this rule
    everything.rc = 0
    everything.log.write_text("test result: ok. 0 passed; 0 failed\n")
    assert not suite.selected_nothing(everything) and suite.passed(everything, set())
    job.log.unlink()
    assert not suite.selected_nothing(job), "no log: nothing to judge"


def test_a_build_input_selects_every_test_that_starts_the_product_and_makes_the_acceptance_run_due(tree):
    result, tests = chosen(tree, "src/host/hostd/Cargo.lock")
    assert tests == ["tests/test_cred.py", "tests/test_host.py", "tests/test_window.py"] and "" in result.cargo
    assert result.acceptance == ["src/host/hostd/Cargo.lock"] and not result.everything
    assert chosen(tree, "tests/test_window.py")[0].acceptance == ["tests/test_window.py"]


def test_a_file_read_by_path_selects_the_tests_the_map_names_and_a_fixture_the_tests_that_name_it(tree):
    assert chosen(tree, "src/adapters/sim.py")[1] == ["tests/test_host.py", "tests/test_user.py"]
    assert chosen(tree, "tests/fixtures/turn.json")[1] == ["tests/test_host.py", "tests/test_user.py"]


def test_a_table_read_by_a_rust_unit_test_selects_that_modules_tests_too(tree):
    result, tests = chosen(tree, "tests/tables/names.json")
    assert tests == ["tests/test_host.py", "tests/test_user.py"] and result.cargo == {"core::"}      # a change to the table reaches both readers
    assert not chosen(tree, "src/adapters/sim.py")[0].cargo


def test_an_inert_file_selects_nothing(tree):
    result, tests = chosen(tree, "README.md")
    assert tests == [] and not result.cargo and not result.everything


def test_a_guard_listed_as_everywhere_runs_for_an_inert_change_too_and_its_receipt_names_every_file(tree):
    tmap = {**TMAP, "everywhere": {"tests": ["tests/test_cred.py"]}}
    result = testmap.select(["README.md"], tmap=tmap, files=sorted(TREE), root=tree)
    assert result.tests(EVERY) == ["tests/test_cred.py"] and not result.cargo and not result.everything          # a document selects the guard, and only it
    assert testmap.select([], tmap=tmap, files=sorted(TREE), root=tree).tests(EVERY) == []                         # no change, no guard
    files = sorted(TREE)
    graph = testmap.python_graph(files, tree)
    old = receipts.key("tests/test_cred.py", graph, tmap, files, {}, {}, root=tree)
    (tree / "README.md").write_text("changed\n")
    assert receipts.key("tests/test_cred.py", graph, tmap, files, {}, {}, root=tree) != old                       # the document it reads
    assert receipts.key("tests/test_logic.py", graph, tmap, files, {}, {}, root=tree) == receipts.key("tests/test_logic.py", graph, TMAP, files, {}, {}, root=tree)


def test_the_import_graph_follows_a_file_that_changed_though_an_earlier_call_kept_the_parse_of_the_old_text(tree):
    # the parse of a source is kept (it is the 1.8 s of every selection of the real tree); it is kept by the path AND the text, so that a file that is written again is read again
    files = sorted(TREE)
    pure = "src/lico_measure/pure.py"
    assert pure not in testmap.python_graph(files, tree)["tests/test_cred.py"]
    (tree / "tests/test_cred.py").write_text("from lico_measure import pure\n")                 # the same path, another text
    assert pure in testmap.python_graph(files, tree)["tests/test_cred.py"]
    (tree / "tests/test_cred.py").write_text("x = 1\n")                                         # and back: the old text is found again, not another one
    assert testmap.python_graph(files, tree)["tests/test_cred.py"] == set()
    (tree / "tests/test_cred.py").write_text("def broken(:\n")                                  # a text that does not parse has no edge, and is no error
    assert testmap.python_graph(files, tree)["tests/test_cred.py"] == set()
    (tree / "src/lico_measure/tool.py").write_text("from . import pure\n")
    (tree / "src/adapters/sim.py").write_text("from . import pure\n")                          # the same text in two packages: a relative name follows the path
    graph = testmap.python_graph(files, tree)
    assert graph["src/lico_measure/tool.py"] == {pure, "src/lico_measure/__init__.py"} and graph["src/adapters/sim.py"] == set()


def test_a_new_test_file_the_map_does_not_list_runs_for_every_rust_change(tree):
    (tree / "tests/test_new.py").write_text("")
    files = sorted(TREE) + ["tests/test_new.py"]
    result = testmap.select([HOSTD + "keyring.rs"], tmap=TMAP, files=files, root=tree)
    assert result.tests(EVERY + ["tests/test_new.py"]) == ["tests/test_cred.py", "tests/test_new.py"]


def git(directory, *args):
    return subprocess.run(["git", "-C", str(directory), "-c", "user.name=t", "-c", "user.email=t@t", *args], capture_output=True, text=True, check=True).stdout


def test_changed_reads_staged_unstaged_new_and_committed_files_since_the_base(tmp_path):
    git(tmp_path, "init", "-q")
    for name in ("a.txt", "b.txt", "c.txt", "d.txt", "e.txt"):
        (tmp_path / name).write_text("1\n")
    git(tmp_path, "add", ".")
    git(tmp_path, "commit", "-q", "-m", "base")
    base = git(tmp_path, "rev-parse", "HEAD").strip()
    (tmp_path / "a.txt").write_text("2\n")
    git(tmp_path, "commit", "-q", "-am", "committed after the base")
    (tmp_path / "b.txt").write_text("2\n")
    git(tmp_path, "add", "b.txt")                                                                  # staged
    (tmp_path / "c.txt").write_text("2\n")                                                         # unstaged
    (tmp_path / "new.txt").write_text("2\n")                                                       # new
    git(tmp_path, "mv", "d.txt", "moved.txt")                                                      # both sides of a rename
    assert testmap.changed(None, root=tmp_path) == ["b.txt", "c.txt", "d.txt", "moved.txt", "new.txt"]
    assert testmap.changed(base, root=tmp_path) == ["a.txt", "b.txt", "c.txt", "d.txt", "moved.txt", "new.txt"]
    print("changed(HEAD) =", testmap.changed(None, root=tmp_path), "| changed(BASE) adds the committed a.txt")


# --- the real map --------------------------------------------------------------------------------------------

REAL = testmap.load_map()
REAL_FILES = testmap.tracked()
REAL_TESTS = sorted(f for f in REAL_FILES if f.startswith("tests/test_") and f.count("/") == 1 and f.endswith(".py"))
REAL_INDEX = testmap.scan_index(REAL_FILES, testmap.REPO)


def real(*paths):
    result = testmap.select(list(paths), tmap=REAL, files=REAL_FILES, _index=REAL_INDEX)
    return result, result.tests(REAL_TESTS)


def test_every_test_file_is_listed_with_what_it_starts_and_every_rust_module_with_where_it_runs():
    assert [f for f in REAL_TESTS if f not in REAL["areas"]] == []
    assert [f for f in REAL["areas"] if f not in REAL_TESTS] == [], "a listed test file that is gone"
    modules = {testmap.rust_module(f) for f in REAL_FILES if testmap.rust_module(f)}
    assert sorted(modules - set(REAL["rust"]["modules"])) == [] and sorted(set(REAL["rust"]["modules"]) - modules) == []
    kinds = {
        "smoke", "gui_chrome", "gui_window", "gui_transcript", "gui_times", "gui_editor", "gui_sidebar", "gui_wizard", "gui_cards", "gui_held",
        "host_providers", "host_session", "host_held", "host_tools", "host_control",
        "sandbox", "browser", "terminal", "board", "bots", "llm", "ssh", "ssh_files", "agy", "chats", "calls", "screen", "creds", "archive", "records", "search", "account", "cli", "synth", "*",
    }
    assert all(set(a) <= kinds for a in REAL["areas"].values()) and all(set(a) <= kinds for a in REAL["rust"]["modules"].values())
    for entry in REAL["sources"]:
        assert all(t in REAL_TESTS for t in entry["tests"]) and entry["reason"]
        assert all(re.fullmatch(r"[a-z_]+::", c) and c[:-2] in REAL["rust"]["modules"] for c in entry.get("cargo", []))
    assert all(entry["reason"] for entry in REAL["inert"])


def test_every_test_file_holds_a_test_or_is_named_acceptance_only():
    # a helper module named test_*.py collects nothing (pytest rc 5), which the runner now counts as a failure: the cold run found
    # tests/test_account_helpers.py this way; a helper takes a name that is not test_*.py
    empty = [f for f in REAL_TESTS if f not in REAL["acceptance"]["only"] and not re.search(r"^\s*(?:async\s+)?def test_", (testmap.REPO / f).read_text(), re.M)]
    assert empty == [], f"collects no test: {empty}"


def test_in_the_real_tree_a_window_change_leaves_the_host_and_credential_tests_alone_and_a_core_change_does_not():
    result, tests = real(GUI + "ui.rs")
    assert "tests/test_menu_bar.py" in tests and "tests/test_credential_store.py" not in tests and "tests/test_recovery.py" not in tests
    assert result.cargo == {"gui::"} and not result.everything
    result, tests = real("components/core/src/core.rs")
    assert result.components == {"lico-core", "lico-host-fs", "lico-host-guard", "lico-ssh", "lico-gui-editor", "lico-gui-files", "lico-gui-transcript", "lico-chats", "lico-screen-tools", "lico-cli", "lico-calls"} and {"ipc::", "calls_host::", "gui::"} <= result.cargo, "the kernel is re-exported by the host's root: the modules that name a re-exported name are its users"
    assert "quota::" not in result.cargo and "guard::" not in result.cargo, "a module that names nothing of the kernel is not its user"
    assert {"tests/test_menu_bar.py", "tests/test_recovery.py"} <= set(tests)
    assert real("components/core/src/session.rs")[0].components == {"lico-core", "lico-host-fs", "lico-host-guard", "lico-ssh", "lico-gui-editor", "lico-gui-files", "lico-gui-transcript", "lico-chats", "lico-screen-tools", "lico-cli", "lico-calls"}
    result, tests = real("tests/test_menu_bar.py")
    assert tests == ["tests/test_menu_bar.py", "tests/test_no_hidden_characters.py", "tests/test_size_ratchet.py", "tests/test_tab_press_rule.py", "tests/test_version_rules.py"] and not result.cargo       # itself, and the guards that read the whole tree
    result, tests = real("src/lico_measure/captures.py")
    assert "tests/test_menu_bar.py" in tests and "tests/test_recovery.py" not in tests
    assert real("a/file/nobody/declared.bin")[1] == REAL_TESTS
    print(f"real map: gui/ui.rs -> {len(real(GUI + 'ui.rs')[1])} of {len(REAL_TESTS)} test files; core.rs -> {len(real('components/core/src/core.rs')[1])}; a test file -> 4 (itself and the three guards)")


def test_the_rust_scan_reads_grouped_imports_nested_groups_aliases_and_ignores_comments(tmp_path):
    source = """
use crate::{a, b::{c, d}, e as f, g::h::{self, i}};
use crate::{
    j,
    // k is only talked about
    l as m,
};
use crate::n::o;
pub(in crate::p) fn q() {}
/* crate::r */
"""
    names, unreadable = testmap.crate_names(source)
    assert names == {"a", "b", "e", "g", "j", "l", "n", "p"} and unreadable == []
    sources = {"core.rs": "use crate::{session, gui::Thing};\n", "session.rs": "", "gui/mod.rs": "", "host.rs": "use crate::{accounts, core};\n", "accounts.rs": ""}
    for path, text in sources.items():
        (tmp_path / HOSTD / path).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / HOSTD / path).write_text(text)
    uses = testmap.rust_uses([HOSTD + n for n in sources], tmp_path)
    assert uses["core"] == {"session", "gui"} and uses["host"] == {"accounts", "core"}


def test_in_the_real_tree_host_and_cli_use_the_modules_their_grouped_imports_name():
    uses = testmap.rust_uses(REAL_FILES)
    assert {"accounts", "chats_port", "http_api", "ipc", "registry", "signin"} <= uses["host"]           # use crate::{accounts, chats, core, http_api, ipc, registry, session, signin}; (core/session/chats are extracted components)
    assert {"browser_cli"} <= uses["cli"]
    assert "host" in testmap.rust_dependents(uses, "http_api") and "cli" in testmap.rust_dependents(uses, "browser_cli")
    print("host uses", sorted(uses["host"]), "| cli uses", sorted(uses["cli"]))


def test_a_crate_path_the_scan_cannot_read_makes_its_module_use_everything_and_says_so(tmp_path):
    for name, text in TREE.items():
        (tmp_path / name).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / name).write_text(text)
    (tmp_path / HOSTD / "gui/mod.rs").write_text("mod ui;\nuse crate::*;\n")                    # a glob of the crate root: no module is named
    unreadable = []
    uses = testmap.rust_uses(sorted(TREE), tmp_path, unreadable)
    assert uses["gui"] == {"core", "keyring", "unified"} and [m for m, _ in unreadable] == ["gui"]
    result = testmap.select([HOSTD + "keyring.rs"], tmap=TMAP, files=sorted(TREE), root=tmp_path)
    assert "gui::" in result.cargo and any("gui" in w and "crate::" in w for w in result.warnings)
    assert any(line.startswith("# warning") for line in testmap.render(result, EVERY).splitlines())
    print(result.warnings[0])


LEGACY_FILES = ["tests/test_korean_ime.py", "tests/test_view_lifecycle.py", "tests/test_client_integration.py", "tests/test_unicode_clients.py",
                "tests/test_protocol_conformance.py"]


def test_the_cargo_job_hands_several_module_filters_to_the_test_binary_not_to_cargo(tmp_path):
    # `cargo test a:: b::` is refused ("unexpected argument"); libtest takes any number of filters after `--` (a core.rs change found this)
    argv = suite.cargo_job(["core::", "gui::", "session::"], tmp_path).argv
    packages = ["cargo", "test", "-p", "lico-host", "-p", "lico-gui", "--lib", "--profile", "gate"]   # the library and the window crate, one run (M26-P03)
    assert argv[:len(packages)] == packages and argv[len(packages):] == ["--", "core::", "gui::", "session::"]
    assert suite.cargo_job([], tmp_path).argv == packages                                          # no filter: every unit test
    print("cargo argv for a core.rs change:", " ".join(argv))


def test_the_window_crate_is_the_module_gui_and_the_two_roots_are_the_module_unified():
    assert testmap.rust_module(GUI + "ui.rs") == "gui" and testmap.rust_module("src/host/gui/src/lib.rs") == "gui"
    assert testmap.rust_module("src/host/lico/src/main.rs") == "unified" and testmap.rust_module(HOSTD + "lib.rs") == "unified"
    assert testmap.rust_module(HOSTD + "core.rs") == "core" and testmap.rust_module("src/host/hostd/build.rs") is None


def test_a_host_module_that_the_window_names_through_its_crate_selects_the_window(tmp_path):
    files = {HOSTD + "lib.rs": "pub mod core;\nmod keyring;\n", HOSTD + "core.rs": "", HOSTD + "keyring.rs": "", GUI + "mod.rs": "mod ui;\nuse lico_host::core::Thing;\n", GUI + "ui.rs": "use lico_host::{keyring, core::Other};\n"}
    for name, text in files.items():
        (tmp_path / name).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / name).write_text(text)
    uses = testmap.rust_uses(sorted(files), tmp_path)
    assert uses["gui"] == {"core", "keyring"}, "`lico_host::x` in the window is what `crate::x` was before the cut"
    assert testmap.rust_dependents(uses, "core") == {"core", "gui"} and testmap.rust_dependents(uses, "gui") == {"gui"}


def test_a_component_the_root_re_exports_by_name_is_used_by_the_modules_that_name_those_names(tmp_path):
    # the defect of M28-P07f: `lico_core` was a word of the root alone, so a change of the kernel selected the filter `unified::`, which matches no test
    files = {HOSTD + "lib.rs": "pub use lico_k::{a, b};\npub mod x;\nmod y;\nmod z;\n", HOSTD + "x.rs": "use crate::a::T;\n", HOSTD + "y.rs": "fn y() {}\n",
             HOSTD + "z.rs": "use crate::{y, b::U};\n", GUI + "mod.rs": "use lico_host::a;\n",
             "components/k/Cargo.toml": '[package]\nname = "lico-k"\n', "components/k/src/lib.rs": "pub mod a;\npub mod b;\n"}
    for name, text in files.items():
        (tmp_path / name).parent.mkdir(parents=True, exist_ok=True)
        (tmp_path / name).write_text(text)
    tmap = {"areas": {}, "rust": {"modules": {m: ["host"] for m in ("x", "y", "z", "gui", "unified")}}}
    assert testmap.root_reexports(sorted(files), tmp_path) == {"lico_k": {"a", "b"}}
    result = testmap.select(["components/k/src/lib.rs"], tmap=tmap, files=sorted(files), root=tmp_path)
    assert result.cargo == {"x::", "z::", "gui::"} and result.components == {"lico-k"}, "x and z and the window name a re-exported name, y and unified name none"
    for shape in ("pub use lico_k::*;\n", "pub use lico_k::{a as c, b};\n"):          # a shape the scan cannot read: every module is assumed to use the component
        (tmp_path / HOSTD / "lib.rs").write_text(shape + "pub mod x;\nmod y;\nmod z;\n")
        assert testmap.root_reexports(sorted(files), tmp_path) == {"lico_k": None}
        assert "y::" in testmap.select(["components/k/src/lib.rs"], tmap=tmap, files=sorted(files), root=tmp_path).cargo, shape
    (tmp_path / HOSTD / "lib.rs").write_text("pub use crate::x::T;\npub use lico_k::a;\npub mod x;\n")
    assert testmap.root_reexports(sorted(files), tmp_path) == {"lico_k": {"a"}}, "one name without a group; a re-export of the crate's own module is no component"


def test_the_unit_tests_of_a_file_declared_by_its_path_are_asked_for_under_the_module_that_declares_it(tree):
    # found by M28-P10-S3: `pane_tests.rs` is the module `pane_tests` of the map, but `pane.rs` declares it (`#[path = "pane_tests.rs"] mod tests;`), so its tests are
    # `pane::tests::...` and the filter `pane_tests::` matched none of them: a commit of that file alone was refused (no test ran), and beside other filters its tests were left out
    files = dict(TREE)
    files[HOSTD + "leaf.rs"] = "pub fn f() {}\n\n#[cfg(test)]\n#[path = \"leaf_tests.rs\"]\nmod tests;\n"
    files[HOSTD + "leaf_tests.rs"] = "use super::*;\nuse crate::keyring;\n#[test]\nfn t() {}\n"
    files[HOSTD + "unified.rs"] = TREE[HOSTD + "unified.rs"] + "mod leaf;\n"
    for name in (HOSTD + "leaf.rs", HOSTD + "leaf_tests.rs", HOSTD + "unified.rs"):
        tree.joinpath(name).write_text(files[name])
    tmap = {**TMAP, "rust": {**TMAP["rust"], "modules": {**TMAP["rust"]["modules"], "leaf": ["host"], "leaf_tests": ["host"]}}}
    assert testmap.test_homes(sorted(files), tree) == {"leaf_tests": "leaf"}
    tree.joinpath(HOSTD + "lib.rs").write_text('#[path = "elsewhere.rs"]\nmod other;\n')
    assert testmap.test_homes(sorted(files) + [HOSTD + "lib.rs", HOSTD + "gone.rs"], tree) == {"leaf_tests": "leaf"}, "the root declares modules, not tests; a file that is gone is not read"
    tree.joinpath(HOSTD + "lib.rs").unlink()
    assert testmap.select([HOSTD + "leaf_tests.rs"], tmap=tmap, files=sorted(files), root=tree).cargo == {"leaf::"}
    assert testmap.select([HOSTD + "leaf.rs"], tmap=tmap, files=sorted(files), root=tree).cargo == {"leaf::"}
    assert testmap.select([HOSTD + "keyring.rs"], tmap=tmap, files=sorted(files), root=tree).cargo == {"keyring::", "leaf::"}, "the test file names the changed module: its tests, under the name they have"
    assert testmap.select([HOSTD + "core.rs"], tmap=tmap, files=sorted(files), root=tree).cargo == chosen(tree, HOSTD + "core.rs")[0].cargo, "a module no such file names: as before"


def test_in_the_real_tree_no_filter_of_the_unit_tests_is_the_name_of_a_file_whose_tests_run_under_another_module():
    homes = testmap.test_homes(REAL_FILES)
    assert {"pane_tests": "pane", "parts_tests": "parts", "sandbox_ops_tests": "sandbox_ops"}.items() <= homes.items(), homes
    assert all(home in REAL["rust"]["modules"] and name in REAL["rust"]["modules"] for name, home in homes.items()), homes
    for name, home in sorted(homes.items()):
        cargo = testmap.select([HOSTD + name + ".rs"], files=REAL_FILES).cargo
        assert f"{home}::" in cargo and not {c for c in cargo if c.removesuffix("::") in homes}, (name, sorted(cargo))
    for path in ("components/core/src/session.rs", "components/png/src/lib.rs", HOSTD + "core.rs"):
        cargo = testmap.select([path], files=REAL_FILES).cargo
        assert not {c for c in cargo if c.removesuffix("::") in homes}, (path, sorted(c for c in cargo if c.removesuffix("::") in homes))
    print(f"{len(homes)} test files of the host's root run under the module that declares them: {sorted(homes)}")


def test_in_the_real_tree_a_change_of_any_component_that_the_program_uses_selects_unit_tests_that_exist():
    # a filter that matches no test makes the gate refuse the commit (`selected_nothing`): a component whose only filter is the root's would never pass
    files = testmap.tracked()
    homes, g_homes, i_homes = testmap.test_homes(files), testmap.gui_homes(files), testmap.ipc_homes(files)
    direct_tests = {testmap.rust_module(f) for f in files if testmap.rust_module(f) and "#[test]" in (testmap.REPO / f).read_text(errors="replace")}
    test_prefixes = [testmap.rust_filter(m, homes, g_homes, i_homes) for m in direct_tests]
    with_tests = {m for m in REAL["rust"]["modules"] if any(tp.startswith(testmap.rust_filter(m, homes, g_homes, i_homes)) for tp in test_prefixes)}
    names, reexports = testmap.rust_names(files), testmap.root_reexports(files)
    users = {package: testmap.component_users(files, package, names, reexports) for package, _ in testmap.component_packages(files).values()}
    empty = sorted((package, sorted(found)) for package, found in users.items() if found and not found & with_tests)
    assert not empty, f"a change of these components asks for unit tests that do not exist: {empty}"
    kernel = testmap.select(["components/core/src/lib.rs"], files=files).cargo
    assert len({c.removesuffix("::") for c in kernel} & with_tests) >= 30, sorted(kernel)
    assert testmap.select(["components/core/src/session.rs"], files=files).cargo < kernel
    print(f"{len(testmap.component_packages(files))} components: every one that the program names selects unit tests that exist; the kernel selects {len(kernel)} modules")


# --- receipts --------------------------------------------------------------------------------------------------

def receipt_key(tree, name, binaries):
    files = sorted(TREE)
    graph = testmap.python_graph(files, tree)
    return receipts.key(name, graph, TMAP, files, {}, binaries, root=tree)


def test_a_receipt_names_what_the_result_depends_on_and_nothing_else(tree):
    old = receipt_key(tree, "tests/test_host.py", {"lico": "aaa"})
    assert receipt_key(tree, "tests/test_host.py", {"lico": "aaa"}) == old
    assert receipt_key(tree, "tests/test_host.py", {"lico": "bbb"}) != old                           # the binary
    (tree / "tests/fixtures/turn.json").write_text("{ }\n")
    assert receipt_key(tree, "tests/test_host.py", {"lico": "aaa"}) != old                           # a fixture it names
    old = receipt_key(tree, "tests/test_host.py", {"lico": "aaa"})
    (tree / "tests/test_logic.py").write_text(TREE["tests/test_logic.py"] + "\ny = 1\n")
    assert receipt_key(tree, "tests/test_host.py", {"lico": "aaa"}) != old                           # a test file it imports
    old = receipt_key(tree, "tests/test_logic.py", {"lico": "aaa"})
    (tree / "src/lico_measure/pure.py").write_text("x = 1\n")
    assert receipt_key(tree, "tests/test_logic.py", {"lico": "aaa"}) != old                          # a source it imports
    old = receipt_key(tree, "tests/test_logic.py", {"lico": "aaa"})
    assert receipt_key(tree, "tests/test_logic.py", {"lico": "bbb"}) == old                          # pure Python never starts the binary
    (tree / "src/adapters/sim.py").write_text("x = 1\n")
    assert receipt_key(tree, "tests/test_logic.py", {}) == old                                       # a file it does not read
    host = receipt_key(tree, "tests/test_host.py", {})
    (tree / "src/adapters/sim.py").write_text("x = 2\n")
    assert receipt_key(tree, "tests/test_host.py", {}) != host                                       # one it reads by path


def test_a_test_that_reads_which_files_exist_names_the_list_of_the_files_in_its_receipt_and_runs_when_a_file_leaves_the_tree(tree):
    # found by M28-P10-S2: a new Rust module that the map did not list failed tests/test_selection.py in the commit hook, after a run of
    # the same tree had skipped that file by its receipt - the test reads WHICH files exist, and no receipt said so
    assert REAL["tree"]["tests"] == ["tests/test_selection.py"] and all(t in REAL_TESTS for t in REAL["tree"]["tests"])
    tmap = {**TMAP, "tree": {"tests": ["tests/test_cred.py"]}}
    files = sorted(TREE)
    graph = testmap.python_graph(files, tree)

    def key(name, of, with_map=tmap):
        return receipts.key(name, graph, with_map, of, {}, {}, root=tree)

    old = key("tests/test_cred.py", files)
    assert key("tests/test_cred.py", files) == old
    assert key("tests/test_cred.py", sorted(files + [HOSTD + "new_leaf.rs"])) != old                 # a file more, whatever is in it
    assert key("tests/test_cred.py", [f for f in files if f != "notes.txt"]) != old                  # a file fewer
    assert key("tests/test_cred.py", sorted([f for f in files if f != "notes.txt"] + ["other.txt"])) != old      # as many files, one under another name
    assert key("tests/test_cred.py", sorted(files + ["x.rs"]), TMAP) == key("tests/test_cred.py", files, TMAP)      # a test the map does not call a reader of the list
    assert key("tests/test_logic.py", sorted(files + ["x.rs"])) == key("tests/test_logic.py", files)               # another test of the same map
    stays = testmap.select(["README.md"], tmap=tmap, files=files, root=tree)
    assert stays.tests(EVERY) == [] and not stays.everything                                         # an inert file that is there: nothing
    tree.joinpath("README.md").unlink()
    gone = testmap.select(["README.md"], tmap=tmap, files=[f for f in files if f != "README.md"], root=tree)
    assert gone.tests(EVERY) == ["tests/test_cred.py"] and not gone.everything and not gone.cargo     # one that left: the reader of the list, and only it
    assert any("left the tree" in why for _, why in gone.reasons), gone.reasons
    assert testmap.select(["README.md"], tmap=TMAP, files=[f for f in files if f != "README.md"], root=tree).tests(EVERY) == []


def test_a_run_of_named_files_judges_its_receipts_by_what_the_working_tree_changed(monkeypatch):
    # the chunks of a commit chain name their files and ask for receipts: a changed file nobody declared was honoured by `--changed`
    # alone, so the chunks skipped by receipt what the commit hook then ran whole
    asked = argparse.Namespace(receipts=True, cold=False, changed=None, paths=["tests/test_selection.py"])
    monkeypatch.setattr(testmap, "changed", lambda base=None, root=testmap.REPO: ["a_file_nobody_declared.xyz"])
    judged = suite.judged_selection(asked, None, REAL_FILES)
    assert judged.everything and suite.use_receipts(asked, judged)[0] is False
    monkeypatch.setattr(testmap, "changed", lambda base=None, root=testmap.REPO: ["README.md"])
    assert suite.use_receipts(asked, suite.judged_selection(asked, None, REAL_FILES)) == (True, None)       # a declared change: receipts as before
    monkeypatch.setattr(testmap, "changed", lambda base=None, root=testmap.REPO: [])
    assert suite.use_receipts(asked, suite.judged_selection(asked, None, REAL_FILES)) == (True, None)       # a clean tree
    given = testmap.Selection(files={"tests/a.py"})
    assert suite.judged_selection(argparse.Namespace(receipts=True, cold=False, changed="", paths=[]), given, REAL_FILES) is given     # `--changed` has its own
    monkeypatch.setattr(testmap, "changed", lambda base=None, root=testmap.REPO: pytest.fail("the working tree is not asked when no receipt is"))
    assert suite.judged_selection(argparse.Namespace(receipts=False, cold=False, changed=None, paths=[]), None, REAL_FILES) is None
    assert suite.judged_selection(argparse.Namespace(receipts=True, cold=True, changed=None, paths=[]), None, REAL_FILES) is None


def test_a_receipt_skips_a_green_unchanged_file_and_never_one_that_failed(tmp_path, monkeypatch):
    monkeypatch.setattr(receipts, "DIRECTORY", tmp_path / "receipts")
    assert not receipts.valid("tests/a.py", "k1")                                                   # nothing recorded
    receipts.record("tests/a.py", "k1", 3, 1.5)
    assert receipts.valid("tests/a.py", "k1") and not receipts.valid("tests/a.py", "k2")            # another key: run
    receipts.forget("tests/a.py")                                                                  # it failed
    assert not receipts.valid("tests/a.py", "k1") and receipts.failed() == {"tests/a.py"}
    receipts.record("tests/a.py", "k1", 3, 1.5)                                                    # it passed again
    assert receipts.valid("tests/a.py", "k1") and receipts.failed() == set()
    receipts.mark_failed("tests/a.py", True)                                                       # a failure on record beats a matching key
    assert not receipts.valid("tests/a.py", "k1")


def test_a_selection_of_everything_ignores_receipts_because_a_file_nobody_declared_is_in_no_key():
    asked = argparse.Namespace(receipts=True, cold=False)
    use, why = suite.use_receipts(asked, testmap.Selection(everything=True))
    assert use is False and "default-deny" in why and "--cold" in why                              # run everything, and say why
    assert suite.use_receipts(asked, testmap.Selection(files={"tests/a.py"})) == (True, None)      # a narrow selection may skip a green file
    assert suite.use_receipts(asked, None) == (True, None)                                         # a plain run with --receipts
    assert suite.use_receipts(argparse.Namespace(receipts=False, cold=False), testmap.Selection(everything=True)) == (False, None)    # not asked: nothing to say
    assert suite.use_receipts(argparse.Namespace(receipts=True, cold=True), testmap.Selection()) == (False, None)
    print("--changed --receipts with an undeclared file:", why)


def test_pytest_collecting_nothing_passes_only_for_a_file_the_map_names_as_acceptance_only(tmp_path):
    job = suite.pytest_job("tests/test_x.py", tmp_path)
    job.rc = 5                                                                                      # pytest: no test was collected
    assert not suite.passed(job, set()) and not suite.passed(job, {"tests/test_other.py"})          # a mistyped marker must not print ok
    assert suite.passed(job, {"tests/test_x.py"})
    job.rc = 0
    assert suite.passed(job, set())
    job.rc = 1
    assert not suite.passed(job, {"tests/test_x.py"})
    assert not suite.passed(suite.cargo_job([], tmp_path), set())                                   # not a pytest job: 0 only
    only = REAL["acceptance"]["only"]
    assert all(f in REAL_TESTS for f in only)
    for f in only:                                                                                  # the daily run really collects nothing from them
        done = subprocess.run([sys.executable, "-m", "pytest", "--collect-only", "-q", "-p", "no:cacheprovider", f], cwd=testmap.REPO, capture_output=True, text=True)
        assert done.returncode == 5, (f, done.stdout[-300:])
    print("files the map names as acceptance-only (rc 5 is a pass for these and a failure for any other):", ", ".join(only) or "none")


def test_a_run_measures_with_one_tree_and_one_sampler_started_before_the_build(tmp_path, monkeypatch):
    # run() once built the Tree, the stop flag and the sampler twice: the first sampler thread went on, through the rebound names, sampling the second Tree too
    trees, at_build = [], []

    class Spy(suite.Tree):
        def __init__(self, root):
            super().__init__(root)
            self.samples = 0
            trees.append(self)
        def sample(self):
            self.samples += 1
            return super().sample()
    def fake_build(files):
        at_build.append(len(trees))
        return "build: skipped (test)", 0.0
    for obj, attr, val in ((suite, "Tree", Spy), (suite, "INTERVAL", 0.05), (suite, "ensure_build", fake_build), (suite, "LOGS", tmp_path / "logs"), (receipts, "DIRECTORY", tmp_path / "receipts")):
        monkeypatch.setattr(obj, attr, val)
    small = small_file(tmp_path, "import time\n\ndef test_small():\n    time.sleep(0.4)\n")
    asked = argparse.Namespace(changed=None, paths=[str(small)], receipts=False, cold=False, workers=1, ledger=None)
    assert suite.run(asked) == 0
    assert len(trees) == 1 and at_build == [1], (len(trees), at_build)                              # one tree, there before the build
    settled = trees[0].samples
    assert settled >= 2
    time.sleep(0.3)
    assert trees[0].samples == settled, "a sampler thread is still running after the run"
    print(f"one Tree, started before the build, {settled} samples, stopped with the run")


def test_a_run_a_guard_refuses_leaves_no_receipt_so_the_next_run_runs_the_file_again(tmp_path, monkeypatch, capsys):
    # the receipt used to be written before the guards were judged: an exit 3 (budget, cold-run limit, memory bound) was followed by a run that skipped the file and passed
    for obj, attr, val in ((suite, "ensure_build", lambda files: ("build: skipped (test)", 0.0)), (suite, "LOGS", tmp_path / "logs"), (receipts, "DIRECTORY", tmp_path / "receipts"), (testmap, "changed", lambda base=None, root=None: [])):
        monkeypatch.setattr(obj, attr, val)
    small = small_file(tmp_path, "def test_small():\n    assert True\n")
    asked = argparse.Namespace(changed=None, paths=[str(small)], receipts=True, cold=False, workers=1, ledger=None)
    table = suite.budget()
    monkeypatch.setattr(suite, "budget", lambda root=None: dict(table, peak_rss_mib=1))                   # every run is over a 1 MiB bound
    skipping = lambda: [l for l in capsys.readouterr().out.splitlines() if l.startswith("skipped (receipt) ")]
    assert suite.run(asked) == 3
    assert skipping() == []
    monkeypatch.setattr(suite, "budget", lambda root=None: table)
    assert suite.run(asked) == 0                                                                            # a refused run left nothing to skip: the file runs again, and now passes
    assert skipping() == [], "the run after the refused one skipped the file that the refused run left a receipt for"
    assert suite.run(asked) == 0
    assert len(skipping()) == 1, "only the green run left a receipt"


# --- budget ----------------------------------------------------------------------------------------------------

def test_the_budget_names_the_tests_over_their_limit_by_the_longest_matching_entry():
    table = {"default_s": 15, "allow": [{"test": "tests/test_x.py", "seconds": 30, "reason": "r"}, {"test": "tests/test_x.py::test_big", "seconds": 60, "reason": "r"}]}
    rows = [{"nodeid": "tests/test_a.py::test_a", "wall_s": 15.0}, {"nodeid": "tests/test_a.py::test_b[c2]", "wall_s": 15.1},
            {"nodeid": "tests/test_x.py::test_small", "wall_s": 29.0}, {"nodeid": "tests/test_x.py::test_small2", "wall_s": 31.0},
            {"nodeid": "tests/test_x.py::test_big[a2]", "wall_s": 59.0}, {"nodeid": "tests/test_x.py::test_big[b]", "wall_s": 61.0}]
    found = suite.over_budget(rows, table)
    for seconds, nodeid, limit in found:
        print(f"over budget: {seconds:.1f} s > {limit} s  {nodeid}")                                # the output the report quotes
    assert [(n, limit) for _, n, limit in found] == [("tests/test_x.py::test_big[b]", 60), ("tests/test_x.py::test_small2", 30), ("tests/test_a.py::test_b[c2]", 15)]


def test_the_checked_in_budget_has_a_default_a_cold_run_limit_and_a_reason_for_every_exception():
    table = suite.budget()
    assert table["default_s"] == 15 and table["cold_run_s"] == 180 and table["peak_rss_mib"] <= 1536
    for entry in table.get("allow", []):
        assert entry["seconds"] > table["default_s"] and entry["reason"].strip() and (testmap.REPO / entry["test"].split("::")[0]).exists(), entry


def test_the_hash_the_binary_is_built_from_covers_the_components_but_not_their_receipts(monkeypatch):
    seen = []
    monkeypatch.setattr(suite.receipts, "digest", lambda path: seen.append(str(path)) or "d")
    base = ["components/png/src/lib.rs", "components/png/Cargo.toml", "components/png/RECEIPT.json", "tools/xtask/src/lib.rs", "src/host/hostd/src/main.rs"]
    suite.source_hash(base)
    names = [p.split("17_lico/")[-1] if "17_lico/" in p else p for p in seen]
    assert any(p.endswith("components/png/src/lib.rs") for p in names), "a change to a component changes what the binary is built from"
    assert not any(p.endswith("RECEIPT.json") for p in names), "recording a receipt must not rebuild the binary"
    assert not any(p.endswith("tools/xtask/src/lib.rs") for p in names), "the tools are not in the binary"


def test_a_change_inside_a_component_selects_its_own_tests_and_those_of_its_consumers_only():
    result, _ = real("components/png/src/lib.rs")
    assert result.components == {"lico-png", "lico-browser", "lico-screen"} and not result.everything and not result.xtask, "the component and those that depend on it (browser and screen write PNGs with it)"
    assert real("src/host/hostd/src/registry.rs")[0].xtask and real("components/core/src/hooks.rs")[0].xtask and not real("src/host/gui/src/gui/mod.rs")[0].xtask, "the rules of the module graph are due for a change of what they read (M30-P08: a cycle of nine modules went unseen for six phases)"
    assert result.cargo == set(), "png_head and capture moved to components lico-host-fs and lico-screen"
    assert real("components/png/SPEC.md")[0].components == {"lico-png", "lico-browser", "lico-screen"}, "its specification is one of its inputs"
    assert real("components/png/tests/contract.rs")[0].components == {"lico-png", "lico-browser", "lico-screen"}


def test_a_file_inside_a_component_that_a_test_reads_by_path_also_selects_that_test():
    result, tests = real("components/text/src/marks/table.rs")
    assert result.components == {"lico-text", "lico-claude-record", "lico-records", "lico-agy", "lico-core", "lico-host-guard", "lico-gui-transcript", "lico-chats", "lico-screen-tools", "lico-calls"} and not result.everything, "the component and the ones that depend on it"
    assert "tests/test_mark_table.py" in tests, "the generated table is compared with its Python mirror by that test"
    assert real("components/zstd/fixtures/manifest.txt")[1].count("tests/test_continue_records.py") == 1
    assert "tests/test_mark_table.py" not in real("components/text/src/leads.rs")[1], "a file nobody reads by path selects the component's own tests only"


def test_a_change_in_a_consumer_selects_the_consumer_and_never_the_component():
    result, _ = real("src/host/hostd/src/screen_tools_host.rs")
    assert result.components == set() and "screen_tools_host::" in result.cargo


def test_a_changed_receipt_asks_for_the_receipts_to_be_verified_and_runs_no_test():
    result, tests = real("components/png/RECEIPT.json")
    assert result.verify and result.components == set() and not result.cargo and not result.everything


def test_a_build_input_of_the_binary_runs_every_component_too():
    expected = {"lico-png", "lico-convo", "lico-llm-fake", "lico-llm-http", "lico-llm-wire", "lico-toolloop", "lico-ws", "lico-cdp", "lico-engine", "lico-memguard", "lico-cdp-fake", "lico-sandbox", "lico-sandbox-runner", "lico-frame", "lico-browser-view", "lico-proxy", "lico-vt", "lico-fmindex", "lico-util", "lico-search", "lico-board", "lico-bots", "lico-zstd", "lico-text", "lico-agy-store", "lico-claude-record", "lico-sayings", "lico-records", "lico-procs", "lico-archive", "lico-driver", "lico-terminal", "lico-local", "lico-offered", "lico-agy", "lico-pages", "lico-browser", "lico-core", "lico-creds", "lico-host-fs", "lico-screen", "lico-host-guard", "lico-ssh", "lico-gui-primitives", "lico-gui-editor", "lico-gui-files", "lico-gui-terminal", "lico-gui-transcript", "lico-chats", "lico-screen-tools", "lico-cli", "lico-calls"}
    if testmap._classify_manifest_diff("Cargo.lock", None, testmap.REPO, REAL_FILES, {}, {}) is not None:
        res = real("Cargo.lock")[0]
        assert res.verify and res.components == set(), "version-only Cargo.lock diff stays narrow"
        assert testmap.select(["Cargo.lock"], tmap=REAL, files=REAL_FILES, base="__fallback__").components == expected
    else:
        assert real("Cargo.lock")[0].components == expected


def test_a_component_has_a_job_of_its_own_with_its_target_under_the_build_root_and_a_verify_job_exists(tmp_path):
    job = suite.component_job("lico-png", tmp_path)
    assert job.argv == ["cargo", "xtask", "test", "lico-png"] and job.name == "cargo xtask test lico-png"
    assert job.extra_env["CARGO_TARGET_DIR"].startswith(str(receipts.build_root())), "build output stays under the private build root"
    assert suite.verify_job(tmp_path).argv == ["cargo", "xtask", "verify"]


def test_the_rig_and_the_tree_know_only_the_product_rows_the_retired_prototypes_are_gone():
    for name in ("a", "b", "b2", "b3", "c", "c2", "d"):
        with pytest.raises(ValueError):
            rig.candidate_command(name, "x")
    assert rig.candidate_command("a2", "x")[0].endswith("lico-candidate-a2")
    assert set(rig.HOST_BUILD) == {"hostd"} and not hasattr(rig, "CANDIDATE_ENV")
    for gone in ("src/lico_measure/legacy.py", "src/lico_measure/hostcmp.py", "src/candidates", "src/host/rust", "src/host/c"):
        assert not (testmap.REPO / gone).exists(), gone
    assert "legacy_candidates" not in (testmap.REPO / "pyproject.toml").read_text()


def test_a_change_of_the_specification_of_the_bot_index_runs_the_unit_test_that_holds_it_to_the_code_and_the_other_documents_stay_inert():
    result, _ = real("spec/bot-index.md")
    assert result.cargo == {"ipc::"} and not result.everything and not result.xtask, "the one document that a unit test reads"
    for document in ("README.md", "src/README.md", "tests/README.md", "doc/manual_end_to_end.md"):
        assert not real(document)[0].cargo and not real(document)[0].everything, f"{document} is a document that no test reads"


def test_domain_narrowing_keeps_component_and_gui_submodule_fanout_small():
    result, tests = real("components/sandbox-runner/src/lib.rs")
    assert result.components == {"lico-sandbox-runner"} and result.cargo == {"sandbox_ops::"}
    assert len(tests) <= 15 and {"tests/test_sandbox_cli.py", "tests/test_sandbox_window.py"} <= set(tests), tests
    result, tests = real(GUI + "sandbox_ui.rs")
    assert result.cargo == {"gui::sandbox_ui::"} and not result.components
    assert len(tests) <= 10 and "tests/test_sandbox_window.py" in tests, tests
    assert testmap.select([GUI + "login_cards_tests.rs"], tmap=REAL, files=REAL_FILES, _index=REAL_INDEX).cargo == {"gui::ui::toolbar::login_cards::tests::"}
    assert testmap.select([HOSTD + "ipc/bots_spec_tests.rs"], tmap=REAL, files=REAL_FILES, _index=REAL_INDEX).cargo == {"ipc::bots_read::spec_tests::"}
    assert testmap.select([HOSTD + "ipc/bots_chats_plan_tests.rs"], tmap=REAL, files=REAL_FILES, _index=REAL_INDEX).cargo == {"ipc::bots_chats::tests::plan::"}
    ratchets = [
        ("components/ssh/src/ssh.rs", 45), ("components/ssh/src/ssh_remote.rs", 45), (HOSTD + "folders.rs", 105), (GUI + "pathbar.rs", 11), (GUI + "toolbar.rs", 56),
        ("components/local/src/model.rs", 13), ("components/terminal/src/ops.rs", 8), ("components/core/src/session.rs", 158),
        ("components/host-fs/src/host_settings/mod.rs", 61), ("components/host-fs/src/host_settings/theme_tests.rs", 4),
        (GUI + "scroll_oracle.rs", 4), ("tests/test_first_view.py", 5), ("tests/test_codex_adapter.py", 5),
    ]
    failures = [(p, len(real(p)[1]), cap) for p, cap in ratchets if len(real(p)[1]) > cap]
    assert not failures and all({"tests/test_hidden_and_ssh.py", "tests/test_ssh_accounts.py", "tests/test_ssh_sessions_and_files.py"} <= set(real("components/ssh/src/" + name)[1]) for name in ("ssh.rs", "ssh_remote.rs", "policy.rs")), f"fan-out exceeds downward ratchet, or a change of the ssh component does not select the ssh tests (M29-P16): {failures}"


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
    assert wide.components == {"lico-a"} and "" in wide.cargo and wide.xtask


def test_suite_skips_clean_components_caches_xtask_verify_and_separates_build_peak(tmp_path, monkeypatch, capsys):
    monkeypatch.setattr(suite, "ensure_build", lambda files: ("build: skipped (test)", 0.0))
    monkeypatch.setattr(suite, "LOGS", tmp_path / "logs")
    monkeypatch.setattr(receipts, "DIRECTORY", tmp_path / "receipts")
    monkeypatch.setattr(testmap, "changed", lambda base=None, root=None: ["a"])
    monkeypatch.setattr(testmap, "select", lambda paths, files=None: testmap.Selection(components={"clean-c", "stale-c"}, xtask=True, verify=True))
    monkeypatch.setattr(suite, "stale_components", lambda root=testmap.REPO: {"stale-c"})
    ran = []
    def fake_job(name):
        j = suite.Job(name, [sys.executable, "-c", f"print({name!r})"], tmp_path, {})
        j.log = tmp_path / f"{name.replace(' ', '_')}.log"
        ran.append(name)
        return j
    monkeypatch.setattr(suite, "xtask_job", lambda out: fake_job("xtask"))
    monkeypatch.setattr(suite, "component_job", lambda name, out: fake_job(f"comp:{name}"))
    monkeypatch.setattr(suite, "verify_job", lambda out: fake_job("verify"))
    table = suite.budget()
    monkeypatch.setattr(suite, "budget", lambda root=None: dict(table, peak_rss_mib=1536, build_peak_rss_mib=3072))
    asked = argparse.Namespace(changed="", paths=[], receipts=True, cold=False, workers=2, ledger=None)
    assert suite.run(asked) == 0
    assert "skipped (component receipt) clean-c" in capsys.readouterr().out and ran == ["xtask", "comp:stale-c", "verify"]
    ran.clear()
    assert suite.run(asked) == 0
    out2 = capsys.readouterr().out
    assert "skipped (receipt) cargo test -p lico-xtask" in out2 and "skipped (receipt) cargo xtask verify" in out2 and ran == ["comp:stale-c"]


def test_build_peak_uses_its_own_bound_and_domain_receipt_ignores_unrelated_components(tmp_path, monkeypatch):
    monkeypatch.setattr(suite, "ensure_build", lambda files: ("build: skipped (test)", 0.0))
    monkeypatch.setattr(suite, "LOGS", tmp_path / "logs")
    monkeypatch.setattr(receipts, "DIRECTORY", tmp_path / "receipts")
    monkeypatch.setattr(testmap, "changed", lambda base=None, root=None: [])
    small = small_file(tmp_path, "def test_ok():\n    assert True\n")
    class FakeTree(suite.Tree):
        def sample(self):
            self.run_peak = max(self.run_peak, 2000 * 2 ** 20 if self.where == "the build" else 64 * 2 ** 20)
    monkeypatch.setattr(suite, "Tree", FakeTree)
    assert suite.run(argparse.Namespace(changed=None, paths=[str(small)], receipts=True, cold=False, workers=1, ledger=None)) == 0 and receipts.path_of(str(small)).exists()
    files, graph, hashes = list(REAL_FILES), REAL_INDEX[0], {}
    k0 = receipts.key("tests/test_sandbox_window.py", graph, REAL, files, hashes, {"host_hostd/release/lico": "h1"})
    assert receipts.key("tests/test_sandbox_window.py", graph, REAL, files, dict(hashes), {"host_hostd/release/lico": "h2"}) == k0
    assert receipts.key("tests/test_sandbox_window.py", graph, REAL, files, {**hashes, "components/png/src/lib.rs": "x"}, {}) == k0
    assert receipts.key("tests/test_sandbox_window.py", graph, REAL, files, {**hashes, "components/sandbox-runner/src/lib.rs": "x"}, {}) != k0
    hashes_spine = {**hashes, "src/host/gui/src/gui/events.rs": "changed_spine"}
    assert receipts.key("tests/test_sandbox_window.py", graph, REAL, files, hashes_spine, {}) != k0
    assert receipts.key("tests/test_menu_bar.py", graph, REAL, files, dict(hashes_spine), {}) != receipts.key("tests/test_menu_bar.py", graph, REAL, files, dict(hashes), {})
    assert receipts.key("tests/test_recovery.py", graph, REAL, files, dict(hashes_spine), {}) == receipts.key("tests/test_recovery.py", graph, REAL, files, dict(hashes), {})
    build = tmp_path / "build"
    for prof in ("release", "gate"):
        (build / "host_hostd" / prof).mkdir(parents=True)
        (build / "host_hostd" / prof / "lico").write_text(prof)
    monkeypatch.setenv("LICO_BUILD_ROOT", str(build))
    monkeypatch.delenv("LICO_BUILD_PROFILE", raising=False)
    assert list(receipts.binaries()) == ["host_hostd/release/lico"]
    monkeypatch.setenv("LICO_BUILD_PROFILE", "gate")
    assert list(receipts.binaries()) == ["host_hostd/gate/lico"]


def test_rank1_helpers_and_snap_eliminate_cross_imports_and_bundle_hub():
    graph = REAL_INDEX[0]
    for h in ("tests/adapter_helpers.py", "tests/account_helpers.py", "tests/gui_helpers.py", "tests/http_helpers.py", "tests/domain_helpers.py"):
        assert not [e for e in graph[h] if e.startswith("tests/test_")], (h, graph[h])
    for hub in ("tests/test_codex_adapter.py", "tests/test_claude_adapter.py", "tests/test_first_view.py", "tests/test_accounts.py", "tests/test_credential_store.py", "tests/test_control_parity.py"):
        assert not [k for k, v in graph.items() if hub in v], hub
    assert "src/lico_measure/bundle.py" not in graph["src/lico_measure/p02.py"] and "tests/test_login.py" not in graph["src/lico_measure/p05.py"] and "tests/test_codex_adapter.py" not in graph["src/lico_measure/p05.py"]

def test_rank2_ast_normalized_receipts_and_comment_only_py_diffs(tmp_path):
    git(tmp_path, "init", "-q")
    for p, b in {"src/mod.py": "X = 1\n", "tests/test_a.py": "from mod import X\n", "tests/test_g.py": "pass\n", "pyproject.toml": ""}.items():
        (tmp_path / p).parent.mkdir(parents=True, exist_ok=True); (tmp_path / p).write_text(b)
    git(tmp_path, "add", "."); git(tmp_path, "commit", "-q", "-m", "base")
    files, tmap = ["src/mod.py", "tests/test_a.py", "tests/test_g.py", "pyproject.toml"], {"areas": {"tests/test_a.py": [], "tests/test_g.py": []}, "always": {"tests": ["tests/test_g.py"]}}
    graph = testmap.python_graph(files, tmp_path)
    k_a, k_g = receipts.key("tests/test_a.py", graph, tmap, files, {}, {}, tmp_path), receipts.key("tests/test_g.py", graph, tmap, files, {}, {}, tmp_path)
    (tmp_path / "src/mod.py").write_text("# comment\nX = 1\n")
    assert receipts.key("tests/test_a.py", graph, tmap, files, {}, {}, tmp_path) == k_a and receipts.key("tests/test_g.py", graph, tmap, files, {}, {}, tmp_path) != k_g
    assert testmap.select(["src/mod.py"], tmap=tmap, files=files, root=tmp_path).tests(files) == ["tests/test_g.py"]
    (tmp_path / "src/mod.py").write_text("X = 2\n")
    assert receipts.key("tests/test_a.py", graph, tmap, files, {}, {}, tmp_path) != k_a
    assert testmap.select(["src/mod.py"], tmap=tmap, files=files, root=tmp_path).tests(files) == ["tests/test_a.py", "tests/test_g.py"]
    (tmp_path / "src/mod.py").write_text("def broken(:\n")
    assert receipts.ast_digest(tmp_path / "src/mod.py") == receipts.digest(tmp_path / "src/mod.py")

def test_rank3_and_rank4_cfg_test_and_component_scoping():
    assert "gui_scroll_oracle" not in REAL_INDEX[3].get("gui_account_cards", set())
    guards = {"tests/test_no_hidden_characters.py", "tests/test_size_ratchet.py", "tests/test_tab_press_rule.py", "tests/test_version_rules.py"}
    for cfg in (GUI + "scroll_oracle.rs", GUI + "toprows_tests.rs", HOSTD + "agy/tests.rs"):
        res, tests = real(cfg); assert set(tests) == guards and res.cargo, (cfg, tests, res.cargo)
    dom_files, _ = receipts._domain_rust_files(["gui_transcript"], REAL, REAL_FILES, testmap.REPO, {})
    assert not any(f.endswith(("_tests.rs", "_oracle.rs", ".md")) or "/tests/" in f or f == HOSTD + "test_shared.rs" for f in dom_files)
    t_res, t_tests = real("components/host-fs/src/host_settings/theme_tests.rs")
    assert t_res.components == {"lico-host-fs"} and not t_res.cargo and set(t_tests) == guards
    hs_res, _ = real("components/host-fs/src/host_settings/mod.rs")
    assert len(hs_res.cargo) <= 10 and hs_res.cargo < real("components/host-fs/src/lib.rs")[0].cargo

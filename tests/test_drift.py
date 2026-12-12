"""M28-P04a: the drift check reports and never blocks; `accept` rewrites the pin of a program from what is installed, in a copy of the tree only."""

import json
import shutil
import stat

from lico_measure import drift


def fake_program(folder, version):
    """A program that says one version, standing in for an installed agy."""
    folder.mkdir(parents=True, exist_ok=True)
    path = folder / "agy"
    path.write_text(f"#!/bin/sh\necho 'agy {version}'\n", encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IXUSR)
    return folder


def copy_of_pins(tmp_path, name="agy"):
    """The files that carry the pin, copied under a private root so that `accept` never touches the real tree."""
    for rel in drift.PROGRAMS[name]["pin_files"]:
        target = tmp_path / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(drift.REPO / rel, target)
    return tmp_path


def test_the_live_version_is_what_the_program_says_and_none_when_it_is_missing(tmp_path):
    bin_dir = fake_program(tmp_path / "bin", "9.8.7")
    assert drift.live_version("agy", search=str(bin_dir)) == "9.8.7"
    assert drift.live_version("agy", search=str(tmp_path / "empty")) is None


def test_the_line_says_ok_only_when_the_versions_agree_and_the_live_tests_passed():
    assert drift.line("agy", "1.5.28", "1.5.28", "passed") == "agy 1.5.28 ok"
    assert drift.line("agy", "1.5.28", "1.5.29", "passed").startswith("agy 1.5.29 differs: the record describes 1.5.28")
    assert drift.line("agy", "1.5.28", "1.5.28", "failed", "assert x").endswith("differs: assert x")
    assert "not installed" in drift.line("agy", "1.5.28", None, "skipped")


def test_accept_rewrites_every_file_that_names_the_old_version_and_nothing_else(tmp_path):
    root = copy_of_pins(tmp_path / "tree")
    old = drift.pinned_version(root, "agy")
    assert old and old != "9.9.9"
    changed = drift.accept(root, "agy", "9.9.9")
    assert sorted(changed) == sorted(drift.PROGRAMS["agy"]["pin_files"])
    assert drift.pinned_version(root, "agy") == "9.9.9"
    for rel in changed:
        assert old not in (root / rel).read_text(encoding="utf-8")
    assert drift.accept(root, "agy", "9.9.9") == []


def test_accept_of_codex_rewrites_its_pin_and_takes_the_schema_from_the_installed_program_in_the_tree_it_is_given(tmp_path, monkeypatch):
    """M28-P09-S6e: the record of Codex carries the hashes of a schema and the gate reads a copy of it, so the version alone is not the pin. What `follow_installed` does is its own test
    (tests/test_adapter_contract.py); here: it is called once, for the record and the schema of the tree `accept` was given, never for the real tree."""
    from lico_measure import providers

    root = copy_of_pins(tmp_path / "tree", "codex")
    old, entry, called = drift.pinned_version(root, "codex"), drift.PROGRAMS["codex"], []
    assert old and old != "9.9.9"
    monkeypatch.setattr(providers, "follow_installed", lambda record, schema: called.append((record, schema)) or "9.9.9")
    changed = drift.accept(root, "codex", "9.9.9")
    assert called == [(root / entry["record"], root / entry["schema"])]
    assert sorted(changed) == sorted([*entry["pin_files"], entry["schema"]])
    assert drift.pinned_version(root, "codex") == "9.9.9" and 'PINNED = "9.9.9"' in (root / "tests" / "test_adapter_contract.py").read_text(encoding="utf-8")
    assert drift.accept(root, "codex", "9.9.9") == [] and len(called) == 1, "already the live version: nothing is asked again"
    assert "schema" not in drift.PROGRAMS["agy"], "agy has no schema to follow"


def test_accept_leaves_the_files_alone_when_the_record_cannot_be_read(tmp_path):
    assert drift.pinned_version(tmp_path, "agy") is None
    assert drift.accept(tmp_path, "agy", "9.9.9") == []


def test_check_writes_its_findings_and_gives_the_lines_whatever_they_say(tmp_path, monkeypatch):
    root = copy_of_pins(tmp_path / "tree")
    monkeypatch.setattr(drift, "live_version", lambda binary, search=None: "9.9.9")
    monkeypatch.setattr(drift, "run_live", lambda root, name: ("failed", "the answer changed"))
    lines = drift.check(root, ["agy"])
    assert lines == ["agy 9.9.9 differs: the answer changed"]
    saved = json.loads((root / "private" / "drift" / "last.json").read_text(encoding="utf-8"))
    assert saved["agy"]["live"] == "9.9.9" and saved["agy"]["outcome"] == "failed"


def test_the_command_line_accepts_in_the_tree_it_is_given_and_checks_afterwards(tmp_path, monkeypatch, capsys):
    root = copy_of_pins(tmp_path / "tree")
    monkeypatch.setattr(drift, "REPO", root)
    monkeypatch.setattr(drift, "live_version", lambda binary, search=None: "9.9.9")
    monkeypatch.setattr(drift, "run_live", lambda root, name: ("passed", ""))
    assert drift.main(["accept", "agy"]) == 0
    said = capsys.readouterr().out
    assert "the pin is 9.9.9 in 7 files" in said and "agy 9.9.9 ok" in said
    assert drift.main(["check"]) == 0 and "agy 9.9.9 ok" in capsys.readouterr().out
    assert drift.main(["nonsense"]) == 2

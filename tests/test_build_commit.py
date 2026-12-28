"""How the suite builds the program: the profile, the folder of the build, the numbers of threads. (The commit the program carries: tests/stage/tests/all/tree/commit.rs.)"""

from lico_measure import suite


def test_suite_select_build_profile_uses_gate_for_ordinary_changed_runs_and_release_for_a_full_one():
    assert suite.select_build_profile(["tests/test_menu_bar.py", "tests/test_recovery.py"]) == "gate"
    assert suite.select_build_profile(["tests/test_first_view.py", "tests/test_single_executable.py"]) == "gate"
    assert suite.select_build_profile([]) == "gate"
    assert suite.select_build_profile(["tests/test_menu_bar.py"], full=True) == "release"
    assert suite.select_build_profile(["tests/test_menu_bar.py"], acceptance=True) == "release"


def test_suite_unifies_target_dir_rustflags_source_hash_and_split_cargo_jobs(tmp_path, monkeypatch):
    seen = []
    monkeypatch.setattr(suite.receipts, "digest", lambda path: seen.append(str(path)) or "d")
    monkeypatch.setattr(suite.receipts, "build_root", lambda: tmp_path / "build")
    monkeypatch.setenv("LICO_BUILD_PROFILE", "gate")
    suite.source_hash([
        "components/png/src/lib.rs", "components/png/Cargo.toml", "components/png/SPEC.md",
        "components/png/RECEIPT.json", "components/png/tests/contract.rs",
        "src/host/hostd/NOTICES.txt", "src/host/hostd/build-release.sh", "tools/fake-engine/src/main.rs",
    ])
    hashed = {p.split("17_lico/")[-1] if "17_lico/" in p else p for p in seen}
    assert any(p.endswith("components/png/src/lib.rs") for p in hashed)
    assert any(p.endswith("components/png/Cargo.toml") for p in hashed)
    assert any(p.endswith("src/host/hostd/NOTICES.txt") for p in hashed)
    assert any(p.endswith("src/host/hostd/build-release.sh") for p in hashed)
    assert any(p.endswith("tools/fake-engine/src/main.rs") for p in hashed)
    assert not any(p.endswith("SPEC.md") or p.endswith("RECEIPT.json") or "/tests/" in p for p in hashed)

    host_job = suite.cargo_job(["core::"], tmp_path, package="lico-host")
    gui_job = suite.cargo_job(["gui::"], tmp_path, package="lico-gui")
    assert host_job.argv == ["cargo", "test", "-p", "lico-host", "--lib", "--profile", "gate", "--", "core::"]
    assert gui_job.argv == ["cargo", "test", "-p", "lico-gui", "--lib", "--profile", "gate", "--", "gui::"]
    host_job.log.write_text("test result: ok. 0 passed; 0 failed\n")
    assert suite.selected_nothing(host_job)
    unified_target = str(tmp_path / "build" / "host_hostd")
    xtask_j = suite.xtask_job(tmp_path)
    assert host_job.extra_env["CARGO_TARGET_DIR"] == unified_target
    assert gui_job.extra_env["CARGO_TARGET_DIR"] == unified_target
    assert xtask_j.extra_env["CARGO_TARGET_DIR"] == unified_target
    assert suite._xtask_env()["CARGO_TARGET_DIR"] == unified_target
    assert host_job.extra_env["RUSTFLAGS"] == xtask_j.extra_env["RUSTFLAGS"] == suite._xtask_env()["RUSTFLAGS"]
    assert host_job.extra_env["RUST_TEST_THREADS"] == "4" and gui_job.extra_env["RUST_TEST_THREADS"] == "8"
    assert suite.cargo_job([], tmp_path).extra_env["RUST_TEST_THREADS"] == "4", "both packages in one job: the smaller number"

    # Regression check: ensure_cargo_test_build compiles lico-host and lico-gui in separate invocations matching cargo_job.
    calls = []
    fake_done = type("D", (), {"returncode": 0, "stderr": ""})()
    monkeypatch.setattr(suite.subprocess, "run", lambda argv, **kw: calls.append((argv, kw.get("env", {}))) or fake_done)
    suite.ensure_cargo_test_build()
    assert [c[0] for c in calls] == [
        ["cargo", "test", "--profile", "gate", "-p", "lico-host", "--lib", "--no-run", "--locked", "--offline"],
        ["cargo", "test", "--profile", "gate", "-p", "lico-gui", "--lib", "--no-run", "--locked", "--offline"],
    ]
    assert all(c[1]["CARGO_TARGET_DIR"] == unified_target and c[1]["RUSTFLAGS"] == host_job.extra_env["RUSTFLAGS"] for c in calls)

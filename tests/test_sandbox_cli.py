"""M29-P03: `lico sandbox ...` CLI and socket-only `sandbox.*` security boundaries."""

from __future__ import annotations

import json
import os
from pathlib import Path
import subprocess

from lico_measure.p02 import LICO, ProtoConn as Conn, cli, start
from lico_measure.rig import private_dir

from tests.test_codex_adapter import usual_umask
from tests.test_host_control import _http


def _write_fake_runner(path: Path, calls_log: Path) -> None:
    path.write_text(
        "#!/bin/sh\n"
        f"printf '%s\\n' \"$*\" >> {calls_log}\n"
        'cmd="${1:-}"\n'
        'case "$cmd" in\n'
        "  list)\n"
        "    printf 'JOB_ID  TIER  NET  OUTBOX  PATH\\n'\n"
        "    printf 'j1  hdd  off  1  /tmp/j1\\n'\n"
        "    ;;\n"
        "  inspect)\n"
        '    printf \'=== Job: %s (/tmp/%s) ===\\n{"id": "%s", "net": "off"}\\n\' "$2" "$2" "$2"\n'
        "    printf '=== inbox/ ===\\nin.txt\\n'\n"
        "    printf '=== work/ ===\\nrun.log\\n'\n"
        "    printf '=== outbox/ ===\\nout.txt (verified SHA-256)\\n'\n"
        "    printf '=== outbox/SUMMARY.md (head) ===\\nDone ok\\n'\n"
        "    printf '=== Egress Audit ===\\ntotal=2 allow=1 deny=1\\n'\n"
        "    ;;\n"
        "  new|push|run|pull|clean)\n"
        '    printf "ok %s\\n" "$cmd"\n'
        "    ;;\n"
        "  *)\n"
        '    printf "unknown %s\\n" "$cmd" >&2\n'
        "    exit 1\n"
        "    ;;\n"
        "esac\n"
    )
    path.chmod(0o700)


def _sandbox_cli(host, *args, cwd=None):
    done = subprocess.run(
        [str(LICO), "--socket", host.socket, "sandbox", *args],
        capture_output=True,
        text=True,
        cwd=cwd,
        timeout=30,
        stdin=subprocess.DEVNULL,
    )
    return done.returncode, done.stdout, done.stderr


def test_sandbox_config_security_refusals():
    with usual_umask(), private_dir() as directory:
        state_dir = Path(directory) / "state"
        state_dir.mkdir(mode=0o700)
        token_file = os.path.join(directory, "http.token")
        host, _ = start(directory, sessions=0, producing=0, history=0, extra=["--state-dir", str(state_dir), "--http-port", "auto", "--http-token-file", token_file])
        try:
            # Missing config lists zero profiles cleanly
            empty = json.loads(cli(host, "sandbox", "profiles").stdout)
            assert empty["profiles"] == []

            cfg = state_dir / "sandboxes.json"
            runner = Path(directory) / "runner.sh"
            _write_fake_runner(runner, Path(directory) / "calls.log")
            payload = json.dumps({"profiles": [{"id": "box", "label": "Box", "runner": str(runner)}]})

            # Insecure 0644 permissions fail closed
            cfg.write_text(payload)
            cfg.chmod(0o644)
            code, out, _ = _sandbox_cli(host, "profiles")
            assert code == 2 and json.loads(out)["error"] == "config_insecure", (code, out)

            # Symlink sandboxes.json fails closed
            cfg.unlink()
            real_cfg = Path(directory) / "outside_cfg.json"
            real_cfg.write_text(payload)
            real_cfg.chmod(0o600)
            cfg.symlink_to(real_cfg)
            code, out, _ = _sandbox_cli(host, "profiles")
            assert code == 2 and json.loads(out)["error"] == "config_insecure", (code, out)
            cfg.unlink()

            # Invalid JSON fails closed
            cfg.write_text("{bad-json")
            cfg.chmod(0o600)
            code, out, _ = _sandbox_cli(host, "profiles")
            assert code == 2 and json.loads(out)["error"] == "config_invalid", (code, out)

            # Group-writable runner fails closed
            runner.chmod(0o720)
            cfg.write_text(payload)
            cfg.chmod(0o600)
            code, out, _ = _sandbox_cli(host, "profiles")
            assert code == 2 and json.loads(out)["error"] == "runner_invalid", (code, out)
        finally:
            host.stop()


def test_sandbox_cli_lifecycle_boundaries_and_http_rejection():
    with usual_umask(), private_dir() as directory:
        state_dir = Path(directory) / "state"
        state_dir.mkdir(mode=0o700)
        token_file = os.path.join(directory, "http.token")
        host, _ = start(directory, sessions=0, producing=0, history=0, extra=["--state-dir", str(state_dir), "--http-port", "auto", "--http-token-file", token_file])
        try:
            root = Path(directory)
            work_dir = root / "work"
            work_dir.mkdir()
            src_file = work_dir / "input.txt"
            src_file.write_text("hello")
            pull_dir = work_dir / "pulled"
            calls_log = root / "calls.log"
            runner = root / "runner.sh"
            _write_fake_runner(runner, calls_log)

            cfg = state_dir / "sandboxes.json"
            cfg.write_text(json.dumps({"profiles": [{"id": "box", "label": "Sandbox Box", "runner": str(runner), "default_net": "off", "default_job": "j1"}]}))
            cfg.chmod(0o600)

            profs = json.loads(cli(host, "sandbox", "profiles").stdout)
            assert profs["profiles"][0]["id"] == "box"

            created = json.loads(cli(host, "sandbox", "new", "--profile", "box", "--job", "j1", "--net", "off").stdout)
            assert created["exit_code"] == 0

            listed = json.loads(cli(host, "sandbox", "list", "--profile", "box").stdout)
            assert listed["jobs"][0]["job_id"] == "j1"

            pushed = json.loads(cli(host, "sandbox", "put", "--profile", "box", "--job", "j1", "--src", str(src_file)).stdout)
            assert pushed["exit_code"] == 0

            ran = json.loads(cli(host, "sandbox", "run", "--profile", "box", "--job", "j1", "--timeout", "10", "--thinking", "check input").stdout)
            assert ran["exit_code"] == 0

            inspected = json.loads(cli(host, "sandbox", "inspect", "--profile", "box", "--job", "j1").stdout)
            ins = inspected["inspect"]
            assert ins["egress"] == {"total": 2, "allow": 1, "deny": 1}
            assert ins["verified"] is True

            pulled = json.loads(cli(host, "sandbox", "pull", "--profile", "box", "--job", "j1", "--dest", str(pull_dir), "--file", "out.txt", "--force").stdout)
            assert pulled["exit_code"] == 0

            tui = json.loads(cli(host, "sandbox", "tui-cmd", "--profile", "box", "--job", "j1", "--mode", "tui", "--net", "off").stdout)
            assert f"'{runner}' 'tui' 'j1' --net 'off'" == tui["command"]

            cleaned = json.loads(cli(host, "sandbox", "clean", "--profile", "box", "--job", "j1", "--all").stdout)
            assert cleaned["exit_code"] == 0

            # Verify positional args forwarded to the runner
            calls_text = calls_log.read_text()
            for expected in (
                "new j1 --net off",
                "list",
                f"push j1 {src_file.resolve()}",
                "run j1 --net off --timeout 10 --thinking check input",
                "inspect j1",
                f"pull j1 {pull_dir.resolve()} --file out.txt --force",
                "clean j1 --all",
            ):
                assert expected in calls_text, (expected, calls_text)

            # SBX-03: state_dir boundary (direct file, non-existent subdir, symlink into state_dir)
            secret_in_state = state_dir / "secret.txt"
            secret_in_state.write_text("topsecret")
            escape_link = work_dir / "link_in_state"
            escape_link.symlink_to(secret_in_state)
            for forbidden_put in (secret_in_state, escape_link):
                code, out, _ = _sandbox_cli(host, "put", "--profile", "box", "--job", "j1", "--src", str(forbidden_put))
                assert code == 2 and json.loads(out)["error"] == "path_forbidden", (forbidden_put, code, out)
            code, out, _ = _sandbox_cli(host, "pull", "--profile", "box", "--job", "j1", "--dest", str(state_dir / "out_sub"))
            assert code == 2 and json.loads(out)["error"] == "path_forbidden", (code, out)

            # SBX-03: all 9 sandbox.* ops are socket-only (HTTP POST /v1 refuses with bad_request)
            token = Path(token_file).read_text().strip()
            auth = {"Authorization": f"Bearer {token}", "Content-Type": "application/json"}
            http_payloads = {
                "sandbox.profiles": {},
                "sandbox.list": {"profile": "box"},
                "sandbox.new": {"profile": "box", "job": "j1"},
                "sandbox.put": {"profile": "box", "job": "j1", "src": str(src_file)},
                "sandbox.run": {"profile": "box", "job": "j1", "prompt": "hi"},
                "sandbox.inspect": {"profile": "box", "job": "j1"},
                "sandbox.pull": {"profile": "box", "job": "j1", "dest": str(pull_dir)},
                "sandbox.clean": {"profile": "box", "job": "j1"},
                "sandbox.tui_cmd": {"profile": "box", "job": "j1"},
            }
            caps = Conn(host.socket).call(op="capabilities")
            for op, fields in http_payloads.items():
                assert op in caps["ops"] and op in caps["socket_only_ops"], op
                status, body = _http(host.http_port, "POST", "/v1", auth, json.dumps({"op": op, **fields}).encode())
                assert status == 400 and body is not None and body["error"] == "bad_request", (op, status, body)
        finally:
            host.stop()

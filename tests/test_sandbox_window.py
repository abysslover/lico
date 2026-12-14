"""M29-P04 in the window: `More -> Tools -> Sandbox Runner...` loads configured profiles from owner-only `sandboxes.json`, creates a job (`New`), requires explicit confirmation before `Push` and `Pull` (`SBX-05`: Cancel invokes zero host transfer), inspects verification and egress summary (`Inspect`), and launches an interactive `Open TUI` session inside a Terminal tab."""

from __future__ import annotations

import json
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO
from lico_measure.rig import private_dir
from tests.test_codex_adapter import usual_umask, wait_for
from tests.test_icon_toolbar_wizard import centre
from tests.test_new_session_screen import claude_args


def _write_fake_runner(path: Path, calls_log: Path, jobs_file: Path) -> None:
    jobs_file.write_text("")
    path.write_text(
        "#!/bin/sh\n"
        f"printf '%s\\n' \"$*\" >> {calls_log}\n"
        'cmd="${1:-}"\n'
        'case "$cmd" in\n'
        "  list)\n"
        "    printf 'JOB_ID  TIER  NET  OUTBOX  PATH\\n'\n"
        f'    while IFS= read -r jid; do [ -n "$jid" ] && printf \'%s  hdd  off  1  /tmp/%s\\n\' "$jid" "$jid"; done < {jobs_file}\n'
        "    ;;\n"
        "  new)\n"
        f'    printf \'%s\\n\' "$2" >> {jobs_file}\n'
        "    printf 'ok new\\n'\n"
        "    ;;\n"
        "  push|run|clean)\n"
        '    printf "ok %s\\n" "$cmd"\n'
        "    ;;\n"
        "  inspect)\n"
        '    printf \'=== Job: %s (/tmp/%s) ===\\n{"id": "%s", "net": "off"}\\n\' "$2" "$2" "$2"\n'
        "    printf '=== inbox/ ===\\nin.txt\\n'\n"
        "    printf '=== work/ ===\\nrun.log\\n'\n"
        "    printf '=== outbox/ ===\\nout.txt (verified SHA-256)\\n'\n"
        "    printf '=== outbox/SUMMARY.md (head) ===\\nDone ok\\n'\n"
        "    printf '=== Egress Audit ===\\ntotal=2 allow=1 deny=1\\n'\n"
        "    ;;\n"
        "  pull)\n"
        '    mkdir -p "$3"\n'
        '    printf "pulled ok\\n" > "$3/out.txt"\n'
        "    printf 'ok pull\\n'\n"
        "    ;;\n"
        "  tui|shell)\n"
        "    printf 'SANDBOX_TUI_LIVE_OK\\n'\n"
        "    ;;\n"
        "  *)\n"
        '    printf "unknown %s\\n" "$cmd" >&2\n'
        "    exit 1\n"
        "    ;;\n"
        "esac\n"
    )
    path.chmod(0o700)


def _open_sandbox_runner(w: ProductWindow) -> dict:
    more = wait_for(lambda: (u := w.ui()) and u["menu"]["shown"] and u["menu"]["titles"][4])
    w.click(*centre(more["rect"]))
    m = wait_for(lambda: (menu := w.ui()["menu"]) and menu["open"] == 4 and menu["items"] and menu)
    tools = next(i for i in m["items"] if i["label"] == "Tools")
    w.click(*centre(tools["rect"]))
    m2 = wait_for(lambda: (menu := w.ui()["menu"]) and menu["open"] == 4 and any(i["label"] == "Sandbox Runner..." for i in menu["items"]) and menu)
    item = next(i for i in m2["items"] if i["label"] == "Sandbox Runner...")
    w.click(*centre(item["rect"]))
    return wait_for(lambda: (sb := w.ui()["sandbox"]) and sb["open"] and not sb["busy"] and sb)


def test_sandbox_runner_modal_confirm_inspect_pull_and_open_tui():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        work = root / "work"
        work.mkdir()
        src_file = work / "input.txt"
        src_file.write_text("hello sandbox")
        pull_dir = work / "pulled"
        calls_log = root / "calls.log"
        calls_log.write_text("")
        runner = root / "runner.sh"
        _write_fake_runner(runner, calls_log, root / "jobs.txt")
        rc = root / "shrc"
        rc.write_text("PS1='lico$ '\n")
        c_args, _ = claude_args(root)

        def setup(w: ProductWindow) -> None:
            state = Path(w.directory) / "state" / "lico"
            state.mkdir(mode=0o700, parents=True, exist_ok=True)
            cfg = state / "sandboxes.json"
            cfg.write_text(json.dumps({"profiles": [{"id": "box", "label": "Test Sandbox", "runner": str(runner), "default_net": "off", "default_job": "demo-1"}]}))
            cfg.chmod(0o600)

        with ProductWindow(
            host_binary=LICO,
            host_args=[*c_args, "--log-dir", str(root / "logs")],
            env_extra={"LANG": "C.UTF-8", "SHELL": "/bin/sh", "ENV": str(rc)},
            before_window=setup,
        ) as w:
            wait_for(lambda: (u := w.ui()) and u["menu"]["shown"] and u["toolbar"]["shown"])
            sb = _open_sandbox_runner(w)
            assert sb["profile"] == "box" and sb["mode"] == "browse", sb

            # Create job demo-1
            w.click(*centre(sb["rects"]["new"]))
            wait_for(lambda: (s := w.ui()["sandbox"]) and s["mode"] == "prompt:new")
            if w.ui()["sandbox"]["draft"] != "demo-1":
                w.key("ctrl+u")
                w.type_text("demo-1")
            w.key("Return")
            sb = wait_for(lambda: (s := w.ui()["sandbox"]) and not s["busy"] and s["selected_job"] == "demo-1" and s)

            # Push: Cancel during SBX-05 confirmation executes zero host push
            w.click(*centre(sb["rects"]["push"]))
            wait_for(lambda: (s := w.ui()["sandbox"]) and s["mode"] == "prompt:push")
            w.type_text(str(src_file))
            w.key("Return")
            sb = wait_for(lambda: (s := w.ui()["sandbox"]) and s["mode"] == "confirm:push" and s["rects"]["cancel"] and s)
            assert not any(line.startswith("push ") for line in calls_log.read_text().splitlines()), calls_log.read_text()
            w.click(*centre(sb["rects"]["cancel"]))
            sb = wait_for(lambda: (s := w.ui()["sandbox"]) and s["mode"] == "browse" and not s["busy"] and s)
            assert not any(line.startswith("push ") for line in calls_log.read_text().splitlines()), calls_log.read_text()

            # Push: Confirm executes sandbox.put
            w.click(*centre(sb["rects"]["push"]))
            wait_for(lambda: (s := w.ui()["sandbox"]) and s["mode"] == "prompt:push")
            w.type_text(str(src_file))
            w.key("Return")
            sb = wait_for(lambda: (s := w.ui()["sandbox"]) and s["mode"] == "confirm:push" and s["rects"]["confirm"] and s)
            w.click(*centre(sb["rects"]["confirm"]))
            sb = wait_for(lambda: (s := w.ui()["sandbox"]) and s["mode"] == "browse" and not s["busy"] and s)
            assert f"push demo-1 {src_file.resolve()}" in calls_log.read_text(), calls_log.read_text()

            # Inspect shows verified outbox + egress counts
            w.click(*centre(sb["rects"]["inspect"]))
            sb = wait_for(lambda: (s := w.ui()["sandbox"]) and not s["busy"] and s["inspect"] is not None and s)
            assert sb["inspect"]["verified"] is True, sb["inspect"]
            assert sb["inspect"]["egress"] == {"total": 2, "allow": 1, "deny": 1}, sb["inspect"]

            # Pull: Cancel during SBX-05 confirmation executes zero host pull; Confirm transfers file
            w.click(*centre(sb["rects"]["pull"]))
            wait_for(lambda: (s := w.ui()["sandbox"]) and s["mode"] == "prompt:pull")
            w.key("ctrl+u")
            w.type_text(str(pull_dir))
            w.key("Return")
            sb = wait_for(lambda: (s := w.ui()["sandbox"]) and s["mode"] == "confirm:pull" and s["rects"]["cancel"] and s)
            assert not any(line.startswith("pull ") for line in calls_log.read_text().splitlines()), calls_log.read_text()
            w.click(*centre(sb["rects"]["cancel"]))
            sb = wait_for(lambda: (s := w.ui()["sandbox"]) and s["mode"] == "browse" and not s["busy"] and s)
            assert not any(line.startswith("pull ") for line in calls_log.read_text().splitlines()), calls_log.read_text()

            w.click(*centre(sb["rects"]["pull"]))
            wait_for(lambda: (s := w.ui()["sandbox"]) and s["mode"] == "prompt:pull")
            w.key("ctrl+u")
            w.type_text(str(pull_dir))
            w.key("Return")
            sb = wait_for(lambda: (s := w.ui()["sandbox"]) and s["mode"] == "confirm:pull" and s["rects"]["confirm"] and s)
            w.click(*centre(sb["rects"]["confirm"]))
            sb = wait_for(lambda: (s := w.ui()["sandbox"]) and s["mode"] == "browse" and not s["busy"] and s)
            assert f"pull demo-1 {pull_dir.resolve()}" in calls_log.read_text(), calls_log.read_text()
            assert (pull_dir / "out.txt").read_text().strip() == "pulled ok"

            # Open TUI closes modal and opens Terminal tab running sandbox tui command
            w.click(*centre(sb["rects"]["tui"]))
            wait_for(lambda: (u := w.ui()) and u["sandbox"] is None and u["terminal"]["shown"] and any("SANDBOX_TUI_LIVE_OK" in l for l in (u["terminal"]["lines"] or [])))

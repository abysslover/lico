"""M07-P01: maximized product window launch, dedicated Global general sessions,
multi-session horizontal tab bar, and color-coded per-session telemetry bar
(Model/Effort, live Tokens in/out, 5h & Weekly quota with reset countdown, and CWD/Global scope)."""

from __future__ import annotations

import subprocess
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from lico_protocol.v1 import validate_response
from tests.account_helpers import account
from tests.gui_helpers import menu_click
from tests.adapter_helpers import status_of
from tests.adapter_helpers import usual_umask, wait_for
from tests.adapter_helpers import claude_args
from tests.adapter_helpers import codex_args


def step_title(panel):
    """The wizard's step as the state says it (the title of the panel is only the name of what is made)."""
    return (((panel or {}).get("form") or {}).get("wizard") or {}).get("title", "")


def _centre(rect: list[float]) -> tuple[float, float]:
    return (rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0


def _reload(w: ProductWindow) -> None:
    w.proc.stdin.write("load\n")
    w.proc.stdin.flush()


def _fast_key(w: ProductWindow, *keys: str) -> None:
    subprocess.run(["xdotool", "key", *keys], env=w.env, check=True)


def test_maximized_launch_global_sessions_top_tabs_and_live_telemetry_bar():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = root / "workbench-repo"
        proj.mkdir(mode=0o700, parents=True, exist_ok=True)
        (proj / "README.md").write_text("# Workbench Repo\n", encoding="utf-8")
        log_dir = root / "logs"
        c_args, _ = claude_args(root)
        x_args, _ = codex_args(root)
        made: dict[str, str] = {}

        def setup(w: ProductWindow) -> None:
            conn = Conn(w.socket)
            a_claude = account(conn, "ClaudeMain", "claude")
            a_codex = account(conn, "CodexMain", "codex")
            made["a_claude"] = a_claude
            made["a_codex"] = a_codex

            opts = conn.call(op="session.options")
            effort = opts["efforts"][-1] if opts.get("efforts") else None
            create_claude = {
                "op": "session.create",
                "kind": "claude",
                "account": a_claude,
                "mode": "auto",
                "cwd": str(proj),
                "name": "Pri-Lico",
            }
            if effort:
                create_claude["effort"] = effort
            s_claude = conn.call(**create_claude)
            assert s_claude["ok"] == 1, s_claude

            s_codex = conn.call(
                op="session.create",
                kind="codex",
                account=a_codex,
                mode="auto",
                cwd=str(proj),
                name="CodexWorker",
            )
            assert s_codex["ok"] == 1, s_codex
            made["s_claude"] = s_claude["session"]
            made["g_claude"] = str(s_claude["generation"])
            made["s_codex"] = s_codex["session"]
            made["g_codex"] = str(s_codex["generation"])
            made["effort"] = effort or ""

        with ProductWindow(
            host_binary=LICO,
            host_args=[*c_args, *x_args, "--log-dir", str(log_dir)],
            env_extra={"LANG": "C.UTF-8"},
            before_window=setup,
        ) as w:
            conn = Conn(w.socket)
            assert conn.call(op="settings.set", goes_on=False)["ok"] == 1   # M33-P17: a conversation over its limit stays where it is, for its colour and its question are looked at here
            s_claude = made["s_claude"]
            s_codex = made["s_codex"]
            _reload(w)

            # 1. Maximized launch requested by default on `lico gui` + top tab bar visible
            u0 = wait_for(
                lambda: (u := w.ui())
                and u["tabs"]["shown"] is True
                and len(u["tabs"]["items"]) == 2
                and u
            )
            assert u0["layout"]["maximized_requested"] is True
            st0 = conn.call(op="status")
            assert validate_response("status", st0) == []
            st0_by_id = {s["session"]: s for s in st0["sessions"]}
            assert "tokens" not in st0_by_id[s_claude]

            # 2. Create a dedicated Home general session via the toolbar's house button (M22-P04: the tab row has no `+G` any more)
            assert "new_global_rect" not in u0["tabs"]
            menu_click(w, 1, "New Bot session")  # M27-P04: the robot of the toolbar makes the Bot of the current folder; the Bots-place session is on the Session menu (Ctrl+Shift+N)
            uf = wait_for(
                lambda: (u := w.ui())
                and u["panel"]
                and step_title(u["panel"]) == "New Bot session - step 1 of 3 - Choose"
                and u["panel"]["form"]["wizard"]["home"] is True
                and u
            )
            assert uf["panel"]["form"]["folder"] == ""
            assert uf["telemetry"]["shown"] is False  # hidden while modal panel owns prompt row

            # M22-P04b: the wizard: the icon that has the focus, Next on the account step (it says what a Bot session is), then Enter on the name row launches the Bot session
            _fast_key(w, "shift+Return")                                  # (a plain Enter starts the Bot session at once, M24-P02)
            us = wait_for(lambda: (u := w.ui()) and u["panel"] and u["panel"]["form"]["wizard"]["page"] == 1 and u)
            assert any("Bot session" in line for line in us["panel"]["body"])
            _fast_key(w, "Return")
            wait_for(lambda: (u := w.ui()) and u["panel"] and u["panel"]["form"]["wizard"]["page"] == 2 and u)
            _fast_key(w, "Return")
            ug = wait_for(
                lambda: (u := w.ui())
                and u["panel"] is None
                and len(u["tabs"]["items"]) == 3
                and u["telemetry"]["shown"] is True
                and u["telemetry"]["global"] is True
                and u
            )
            s_global = ug["selected"]
            assert s_global not in (s_claude, s_codex)
            global_tab = next(t for t in ug["tabs"]["items"] if t["session"] == s_global)
            assert global_tab["global"] is True and global_tab["picture"] == "bot"
            assert ug["telemetry"]["cwd_text"] == "" and ug["telemetry"]["cwd_rect"] is None  # M27-P04: the strip shows no folder and no place word for a session on this machine
            assert ug["telemetry"]["tokens_text"] == "Tok: in:-- out:--"
            assert (ug["telemetry"]["context_text"], ug["telemetry"]["context_level"]) == ("Ctx:--", "unknown")

            # 3. Emit live token + quota events on Claude & Codex sessions and verify telemetry bar
            assert conn.call(
                op="input",
                session=s_claude,
                generation=int(made["g_claude"]),
                request_id="tok-c1",
                text="tokens:1200:85:94500:200000",
            )["ok"] == 1
            wait_for(lambda: status_of(conn, s_claude)["activity"] == "idle")
            assert conn.call(
                op="input",
                session=s_claude,
                generation=int(made["g_claude"]),
                request_id="rl-c1",
                text="ratelimit:0.22:0.07",
            )["ok"] == 1
            wait_for(
                lambda: status_of(conn, s_claude)["activity"] == "idle"
                and status_of(conn, s_claude).get("account_usage", {}).get("weekly_remaining_pct") == 78
            )

            assert conn.call(
                op="input",
                session=s_codex,
                generation=int(made["g_codex"]),
                request_id="tok-x1",
                text="tokens:2510000:4200:250000:272000",
            )["ok"] == 1
            wait_for(lambda: status_of(conn, s_codex)["activity"] == "idle")
            assert conn.call(
                op="input",
                session=s_codex,
                generation=int(made["g_codex"]),
                request_id="rl-x1",
                text="ratelimit:92:15",
            )["ok"] == 1
            wait_for(
                lambda: status_of(conn, s_codex)["activity"] == "idle"
                and status_of(conn, s_codex).get("account_usage", {}).get("weekly_remaining_pct") == 8
            )

            st1 = conn.call(op="status")
            assert validate_response("status", st1) == []
            st1_by_id = {s["session"]: s for s in st1["sessions"]}
            assert st1_by_id[s_claude]["tokens"] == {"input": 95700, "output": 85}
            assert st1_by_id[s_codex]["tokens"] == {"input": 2510000, "output": 4200}
            assert st1_by_id[s_claude]["context"] == {"used": 95700, "size": 200000}  # M31-P07f: how full the conversation is
            assert st1_by_id[s_codex]["context"] == {"used": 250000, "size": 272000}

            # Open About panel, then click Claude tab directly -> closes panel & switches to Claude!
            w.key("alt+m")  # M24-P04: About Lico is on the menu More
            mh = wait_for(lambda: (u := w.ui()) and u["menu"]["open"] == 4 and u["menu"]["items"] and u)
            about_item = next(i for i in mh["menu"]["items"] if "About" in i["label"])
            w.click(*_centre(about_item["rect"]))
            wait_for(lambda: (u := w.ui()) and u["panel"] and u["panel"]["title"] == "About Lico")

            w.click(*_centre(w.tab(s_claude)["rect"]))     # the place of a tab is read from the settled window: the two sessions that just spoke move the tabs when the window learns of it
            uc = wait_for(
                lambda: (u := w.ui())
                and u["panel"] is None
                and u["selected"] == s_claude
                and u["telemetry"]["shown"] is True
                and "95.7k" in u["telemetry"]["tokens_text"]
                and u
            )
            assert uc["telemetry"]["tokens"] == {"input": 95700, "output": 85}
            assert uc["telemetry"]["tokens_text"] == "Tok: in:95.7k out:85"
            assert (uc["telemetry"]["context_text"], uc["telemetry"]["context_level"]) == ("Ctx:48% (95.7k/200k)", "ok")
            limits = {entry["who"]: entry["parts"] for entry in uc["limits"]["list"]}                       # M31-P16: on the last line of the window, once for each program
            assert [(text.split(" ")[0], level) for text, level in limits["Claude"]] == [("5h:93%", "ok"), ("Wk:78%", "ok")], limits
            assert [(text.split(" ")[0], level) for text, level in limits["Codex"]] == [("5h:85%", "ok"), ("Wk:8%", "critical")], limits
            assert uc["telemetry"]["cwd_text"] == "" and uc["telemetry"]["cwd_rect"] is None  # M27-P04: the folder is the path bar's alone
            assert uc["path_bar"]["text"] == str(proj), uc["path_bar"]
            if made["effort"]:
                assert f"({made['effort'].capitalize()})" in uc["telemetry"]["model_text"]

            # M31-P16: a click on the number of the background tasks says what they are, over the strip; Esc hides that and nothing else
            assert conn.call(op="input", session=s_claude, generation=status_of(conn, s_claude)["generation"], request_id="bg", text="bg:2")["ok"] == 1
            known = wait_for(lambda: (u := w.ui())["tasks"]["button"] and "BG: 2" in u["telemetry"]["status_text"] and u)
            w.click(*_centre(known["tasks"]["button"]))
            opened = wait_for(lambda: (u := w.ui())["tasks"]["open"] and len(u["tasks"]["rows"]) == 2 and u)
            assert all(row.startswith("command | runs ") and row.endswith(" | wait") for row in opened["tasks"]["rows"]), opened["tasks"]
            assert opened["tasks"]["rect"][3] <= opened["telemetry"]["rect"][1], "the strip stays in sight"
            w.key("Escape")
            assert wait_for(lambda: not (u := w.ui())["tasks"]["open"] and u)["selected"] == s_claude

            # Switch to Codex tab and check critical quota level + M-scale token formatting
            w.click(*_centre(w.tab(s_codex)["rect"]))
            ux = wait_for(
                lambda: (u := w.ui())
                and u["selected"] == s_codex
                and "2.51M" in u["telemetry"]["tokens_text"]
                and u
            )
            assert ux["telemetry"]["tokens_text"] == "Tok: in:2.51M out:4.2k"
            assert (ux["telemetry"]["context_text"], ux["telemetry"]["context_level"]) == ("Ctx:92% (250k/272k)", "critical")
            wait_for(lambda: (p := w.ui()["panel"]) and p["title"] == "Reset session")     # it is over the person's limit: the question comes (M31-P07v)
            w.key("n")
            wait_for(lambda: w.ui()["panel"] is None)
            assert ux["limits"]["text"] == uc["limits"]["text"], "it is about the accounts: another conversation changes nothing"

            # M27-P04: the strip's folder segment is gone (the path bar says the folder); the View menu's `Working directory files` opens the files at `proj`
            assert ux["telemetry"]["cwd_rect"] is None
            menu_click(w, 2, "Working directory files")
            ufiles = wait_for(
                lambda: (u := w.ui())
                and u["panel"]
                and u["panel"]["files"]
                and u["panel"]["files"]["cwd"] == str(proj)
                and u
            )
            assert any(e["name"] == "README.md" for e in ufiles["panel"]["files"]["entries"])

            # Clicking `×` on blank 0-turn Global tab purges it cleanly; clicking `×` on conversation-bearing Codex tab disconnects & hides it
            w.click(*_centre(w.tab(s_global)["close_rect"]))
            wait_for(lambda: all(s["session"] != s_global for s in conn.call(op="status")["sessions"]) or None)

            ui_after_g = wait_for(lambda: (u := w.ui()) and all(t["session"] != s_global for t in u["tabs"]["items"]) and u)
            w.click(*_centre(w.tab(s_codex)["close_rect"]))
            wait_for(lambda: (st := status_of(conn, s_codex))["state"] == "disconnected" and st.get("tab_closed") is True or None)

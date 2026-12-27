"""M09: clean `[call done]` / clipped `[call done` stripping, default-collapsed click-to-expand
tool & command cards with distinct indigo-violet palette, and cross-provider `mcp__lico__create`
(`Claude` <-> `Codex`, optional `prompt`, optional `scope`) opening visible tabs in `lico gui` (`0.2.5`)."""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from tests.account_helpers import account
from tests.adapter_helpers import CLAUDE_FIXTURE, CLAUDE_SIM, records
from tests.adapter_helpers import CODEX_FIXTURE, CODEX_SIM, usual_umask, wait_for
from tests.gui_helpers import PixelReader, last_in


def _centre(rect: list[float]) -> tuple[float, float]:
    return (rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0


def _distinct_bands(u: dict) -> list[list[float]]:
    out: list[list[float]] = []
    for band in u.get("layout", {}).get("lines", []):
        if not out or out[-1][2] != band[2]:
            out.append(band)
    return out


def _dual_args(root: Path, state_dir: Path) -> list[str]:
    claude_rec = root / "claude_received.jsonl"
    codex_rec = root / "codex_received.jsonl"
    return [
        "--claude", sys.executable,
        "--claude-arg", "-I",
        "--claude-arg", str(CLAUDE_SIM),
        "--claude-arg", "--received",
        "--claude-arg", str(claude_rec),
        "--claude-arg", "--fixture",
        "--claude-arg", str(CLAUDE_FIXTURE),
        "--codex", sys.executable,
        "--codex-arg", "-I",
        "--codex-arg", str(CODEX_SIM),
        "--codex-arg", "--received",
        "--codex-arg", str(codex_rec),
        "--codex-arg", "--fixture",
        "--codex-arg", str(CODEX_FIXTURE),
        "--codex-arg", "--lico-mcp",
        "--state-dir", str(state_dir),
        "--log-dir", str(state_dir / "log"),
        "--registry-dir", str(state_dir / "registry"),
        "--accounts-dir", str(state_dir / "accounts"),
    ]


def _marked(lines):
    """The lines that show the marker, without what the test typed itself: a person's text is shown as it was typed (whole since M31-P07q), and there the marker stands inside the JSON of the double's order."""
    return [ln for ln in lines if "[call done" in ln.lower() and not ln.startswith(">> ")]


def test_clean_call_done_collapsible_indigo_tool_cards_and_cross_provider_create_tabs():
    cap_env = os.environ.get("LICO_CAPTURE_M09_DIR", "").strip()
    cap_dir = Path(cap_env) if cap_env else None
    if cap_dir is not None:
        cap_dir.mkdir(mode=0o700, parents=True, exist_ok=True)

    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        state_dir = root / "state"
        log_dir = state_dir / "log"
        work = root / "work"
        work.mkdir(mode=0o700, parents=True, exist_ok=True)
        host_args = _dual_args(root, state_dir)

        with ProductWindow(host_binary=LICO, host_args=host_args, host_sessions=0, before_window=last_in(work)) as w:  # M29-P19: the window of a person who works in `work`
            reader = PixelReader(w.xvfb.display)
            try:
                conn = Conn(w.socket)
                conn.call(op="settings.set", agent_talk=False, call_tab=False)  # the test is about the question, and its four tabs stand side by side
                acc_claude = account(conn, "Claude-Main", "claude")
                acc_codex = account(conn, "Codex-Main", "codex")

                c_made = conn.call(
                    op="session.create", kind="claude", account=acc_claude, mode="auto", cwd=str(work), name="Claude-L"
                )
                assert c_made["ok"] == 1
                s_claude, g_claude = c_made["session"], c_made["generation"]

                x_made = conn.call(
                    op="session.create", kind="codex", account=acc_codex, mode="auto", cwd=str(work), name="Codex-L"
                )
                assert x_made["ok"] == 1
                s_codex, g_codex = x_made["session"], x_made["generation"]

                w.proc.stdin.write("load\n")
                w.proc.stdin.flush()
                u0 = wait_for(lambda: (u := w.ui()) and len(u["tabs"]["items"]) == 2 and u)
                w.click(*w.tab_body(s_claude))
                wait_for(lambda: w.ui()["selected"] == s_claude)

                # 1. Clean `[call done]` and 201-char `LINE_CHARS`-clipped `[call done` stripping:
                #    (a) Authorize Call Room `(Claude-L, Codex-L)` and have `Codex-L` send the 201-char Korean weather
                #        line ending in `[call done]` via `mcp__lico__send`: Call Room settles (`active == False`),
                #        no `[call done` appears in Call Room entries, and `Codex-L` folds `[tool] mcp__lico__send` to `▸ ...`.
                started = conn.call(op="call.start", **{"from": s_claude, "to": s_codex})
                assert started["ok"] == 1
                call_id = started["call"]["call_id"]

                weather_201 = (
                    "오늘 서울 날씨(2026년 11월 13일, 한국시간): 조회 시점 현재 서울 흐림, 약 12°C입니다. "
                    "오늘 낮 예보는 약 14~17°C, 밤에는 약 10~11°C이며 대체로 흐리겠습니다. "
                    "출처: 날씨 조회 도구(web weather)의 서울 실시간/시간별 예보. "
                    "조회 결과에 원문 URL이 제공되지 않아 출처 링크는 첨부할 수 없습니다. [call done]"
                )
                assert len(weather_201) == 201  # (a line was cut at 200 characters until M31-P07q, which left `[call done` at its end)
                send_arg_json = json.dumps({"to": "AT_PLACEHOLDER", "text": weather_201}, ensure_ascii=False).replace(
                    "AT_PLACEHOLDER", r"\u0040Claude-L"
                )
                assert conn.call(
                    op="input",
                    session=s_codex,
                    generation=g_codex,
                    request_id="x-weather",
                    text=f"tool:send {send_arg_json}",
                )["ok"] == 1
                wait_for(lambda: conn.call(op="call.get", call=call_id)["call"]["active"] is False)
                cshow = conn.call(op="call.get", call=call_id)["call"]
                assert not any("[call done" in e["text"].lower() for e in cshow["entries"]), cshow["entries"]

                # Switch to `Codex-L` tab: default `chat` mode hides `[tool] mcp__lico__send`, then clicking `chat_verbosity` reveals `▸ [tool] mcp__lico__send`!
                w.click(*w.tab_body(s_codex))
                u_codex_chat = wait_for(
                    lambda: (u := w.ui())
                    and u["selected"] == s_codex
                    and u["settings"].get("chat_verbosity", "chat") == "chat"
                    and any("오늘 서울 날씨" in ln for ln in u["shown_lines"])
                    and u
                )
                assert not any("[tool]" in ln for ln in u_codex_chat["shown_lines"]), u_codex_chat["shown_lines"]
                assert not _marked(u_codex_chat["shown_lines"]), u_codex_chat["shown_lines"]
                vbtn = next(b for b in u_codex_chat["toolbar"]["buttons"] if b["id"] == "chat_verbosity")
                tbtn = next(b for b in u_codex_chat["toolbar"]["buttons"] if b["id"] == "theme")
                assert vbtn["rect"][2] < tbtn["rect"][0] and vbtn["icon"] == "chat_only"
                w.click((vbtn["rect"][0] + vbtn["rect"][2]) / 2.0, (vbtn["rect"][1] + vbtn["rect"][3]) / 2.0)
                u_codex = wait_for(
                    lambda: (u := w.ui())
                    and u["settings"].get("chat_verbosity") == "detail"
                    and any(ln.startswith("\u25b8 [tool] mcp__lico__send") for ln in u["shown_lines"])
                    and u
                )
                assert not _marked(u_codex["shown_lines"]), u_codex["shown_lines"]

                #    (b) Switch back to `Claude-L` and emit the 201-char line directly (`say:[weather_201]`), and verify GUI hides `[call done]` cleanly!
                w.click(*w.tab_body(s_claude))
                wait_for(lambda: w.ui()["selected"] == s_claude)
                assert conn.call(
                    op="input",
                    session=s_claude,
                    generation=g_claude,
                    request_id="c-weather-201",
                    text=f"say:{json.dumps([weather_201], ensure_ascii=False)}",
                )["ok"] == 1
                u_clean = wait_for(
                    lambda: (u := w.ui())
                    and any("오늘 서울 날씨" in ln for ln in u["shown_lines"])
                    and u
                )
                assert not _marked(u_clean["shown_lines"]), u_clean["shown_lines"]

                # 2. Default-collapsed (`▸ ...`) tool/command cards + distinct indigo-violet palette + click expand/collapse:
                #    Run `fixture` on `Claude-L` (emits `$ ls -la` + output + normal prose).
                assert conn.call(op="input", session=s_claude, generation=g_claude, request_id="c-fix", text="fixture")["ok"] == 1
                u_folded = wait_for(
                    lambda: (u := w.ui())
                    and any(ln.startswith("\u25b8 $ ls -la") for ln in u["shown_lines"])
                    and any("Done" in ln for ln in u["shown_lines"])
                    and len(_distinct_bands(u)) == len(u["shown_lines"])
                    and u
                )
                assert not any("total 8" in ln for ln in u_folded["shown_lines"]), "command output hidden while folded"

                folded_bands = _distinct_bands(u_folded)
                pill_idx = next(i for i, ln in enumerate(u_folded["shown_lines"]) if ln.startswith("\u25b8 $ ls -la"))
                prose_idx = next(i for i, ln in enumerate(u_folded["shown_lines"]) if "I will list the files." in ln)
                pill_band = folded_bands[pill_idx]
                prose_band = folded_bands[prose_idx]
                sample_x = int(u_folded["layout"]["list_w"] + 460)
                pill_rgb = reader.pixel(sample_x, int(pill_band[0] + 2))
                prose_rgb = reader.pixel(sample_x, int(prose_band[0] + 2))
                assert pill_rgb == 0x161426, (hex(pill_rgb), hex(prose_rgb))
                assert pill_rgb != prose_rgb

                if cap_dir is not None:
                    w.png(cap_dir / "01_clean_reply_and_collapsed_tool_pill.png")

                # Click the `▸ $ ls -la` pill to expand it -> `▾ $ ls -la` + distinct indigo-violet body rows!
                click_x = u_folded["layout"]["list_w"] + 90.0
                click_y = (pill_band[0] + pill_band[1]) / 2.0
                w.click(click_x, click_y)
                u_expanded = wait_for(
                    lambda: (u := w.ui())
                    and any(ln.startswith("\u25be $ ls -la") for ln in u["shown_lines"])
                    and len(u["shown_lines"]) > len(u_folded["shown_lines"])
                    and len(_distinct_bands(u)) == len(u["shown_lines"])
                    and u
                )
                exp_bands = _distinct_bands(u_expanded)
                head_idx = next(i for i, ln in enumerate(u_expanded["shown_lines"]) if ln.startswith("\u25be $ ls -la"))
                head_band = exp_bands[head_idx]
                body_band = exp_bands[head_idx + 1]
                assert reader.pixel(sample_x, int(head_band[0] + 2)) == 0x1D1934
                assert reader.pixel(sample_x, int(body_band[0] + 2)) == 0x121020

                if cap_dir is not None:
                    w.png(cap_dir / "02_expanded_indigo_violet_tool_card.png")

                # Click the `▾ $ ls -la` header again -> collapses back to `▸ $ ls -la`!
                w.click(click_x, (head_band[0] + head_band[1]) / 2.0)
                wait_for(
                    lambda: (u := w.ui())
                    and any(ln.startswith("\u25b8 $ ls -la") for ln in u["shown_lines"])
                    and len(u["shown_lines"]) == len(u_folded["shown_lines"])
                    and u
                )

                # Toggle `chat_verbosity` back to `chat` -> `$ ls -la` card hides cleanly while prose stays visible.
                vbtn_detail = next(b for b in w.ui()["toolbar"]["buttons"] if b["id"] == "chat_verbosity")
                assert vbtn_detail["icon"] == "chat_detail" and vbtn_detail["active"] is True
                w.click((vbtn_detail["rect"][0] + vbtn_detail["rect"][2]) / 2.0, (vbtn_detail["rect"][1] + vbtn_detail["rect"][3]) / 2.0)
                wait_for(
                    lambda: (u := w.ui())
                    and u["settings"].get("chat_verbosity") == "chat"
                    and not any("$ ls -la" in ln for ln in u["shown_lines"])
                    and any("Done" in ln for ln in u["shown_lines"])
                )

                # 3. Cross-provider `mcp__lico__create`:
                #    (a) `Claude-L` opens a new empty `Codex` tab (`kind="codex"`, no `prompt`) -> modal -> Allow -> new tab!
                w.proc.stdin.write("clock freeze\n")
                w.proc.stdin.flush()
                assert conn.call(
                    op="input",
                    session=s_claude,
                    generation=g_claude,
                    request_id="c-create-codex",
                    text='tool:create {"kind": "codex", "name": "Codex-New"}',
                )["ok"] == 1
                wait_for(
                    lambda: (u := w.ui())
                    and "create codex session 'Codex-New'" in (u.get("approval_bar") or "")
                    and u["card_seen"] is True
                    and u
                )
                w.proc.stdin.write("clock advance 900\n")
                w.proc.stdin.flush()
                u_modal_c2x = wait_for(lambda: (u := w.ui()) and u["card_ready"] is True and u)
                assert "mode: auto (bypass)" in (u_modal_c2x.get("approval_bar") or "")
                if cap_dir is not None:
                    w.png(cap_dir / "03_cross_provider_create_approval_modal.png")
                w.click(*_centre(u_modal_c2x["layout"]["allow"]))
                w.proc.stdin.write("clock run\n")
                w.proc.stdin.flush()

                u_tabs3 = wait_for(
                    lambda: (u := w.ui())
                    and any("Codex-New" in t["label"] for t in u["tabs"]["items"])
                    and u
                )
                codex_new_row = next(r for r in conn.call(op="status")["sessions"] if "Codex-New" in r.get("name", ""))
                assert codex_new_row["provider"] == "codex" and codex_new_row["account"] == acc_codex
                assert codex_new_row["mode"] == "auto"
                assert "finished_seq" not in codex_new_row, "empty created tab has no completed turn yet"

                #    (a2) Sending a greeting to the empty newly-created tab (`Codex-New`, `finished_seq < 0`)
                #         relays `Codex-New`'s plain assistant reply visibly back into `Claude-L`'s open window!
                w.proc.stdin.write("clock freeze\n")
                w.proc.stdin.flush()
                assert conn.call(
                    op="input",
                    session=s_claude,
                    generation=g_claude,
                    request_id="c-ping-codex-new",
                    text='tool:send {"to": "Codex-New", "text": "수신 확인용 인사입니다. 받았음 답장 부탁합니다."}',
                )["ok"] == 1
                wait_for(
                    lambda: (u := w.ui())
                    and "send to 'Codex-New - made by Claude-L'" in (u.get("approval_bar") or "")
                    and u["card_seen"] is True
                    and u
                )
                w.proc.stdin.write("clock advance 900\n")
                w.proc.stdin.flush()
                u_modal_ping = wait_for(lambda: (u := w.ui()) and u["card_ready"] is True and u)
                w.click(*_centre(u_modal_ping["layout"]["allow"]))
                w.proc.stdin.write("clock run\n")
                w.proc.stdin.flush()

                u_relayed = wait_for(
                    lambda: (u := w.ui())
                    and u["selected"] == s_claude
                    and any(ln.startswith(">> [peer reply from 'Codex-New - made by Claude-L'") for ln in u["shown_lines"])
                    and any("수신 확인용 인사입니다" in ln for ln in u["shown_lines"])
                    and u
                )
                assert any(
                    "Codex-New - made by Claude-L" in c["title"] and c["entry_count"] >= 2
                    for c in conn.call(op="call.list")["calls"]
                ), conn.call(op="call.list")
                assert u_relayed["selected"] == s_claude

                #    (b) `Codex-L` opens a new Global `Claude` tab WITH initial prompt (`kind="claude"`, `scope="global"`)!
                w.proc.stdin.write("clock freeze\n")
                w.proc.stdin.flush()
                assert conn.call(
                    op="input",
                    session=s_codex,
                    generation=g_codex,
                    request_id="x-create-claude",
                    text='tool:create {"kind": "claude", "scope": "global", "name": "Claude-New", "prompt": "새 Claude 글로벌 대화창 시작"}',
                )["ok"] == 1
                wait_for(
                    lambda: (u := w.ui())
                    and "create claude session 'Claude-New' in global scope" in (u.get("approval_bar") or "")
                    and u["card_seen"] is True
                    and u
                )
                w.proc.stdin.write("clock advance 900\n")
                w.proc.stdin.flush()
                u_modal_x2c = wait_for(lambda: (u := w.ui()) and u["card_ready"] is True and u)
                w.click(*_centre(u_modal_x2c["layout"]["allow"]))
                w.proc.stdin.write("clock run\n")
                w.proc.stdin.flush()

                u_tabs4 = wait_for(
                    lambda: (u := w.ui())
                    and any("Claude-New" in t["label"] and t["global"] is True for t in u["tabs"]["items"])
                    and u
                )
                claude_new_tab = next(t for t in u_tabs4["tabs"]["items"] if "Claude-New" in t["label"])
                w.click(*w.tab_body(claude_new_tab["session"]))
                u_claude_new = wait_for(
                    lambda: (u := w.ui())
                    and u["selected"] == claude_new_tab["session"]
                    and any("새 Claude 글로벌 대화창 시작" in ln for ln in u["shown_lines"])
                    and u
                )
                claude_new_row = next(r for r in conn.call(op="status")["sessions"] if "Claude-New" in r.get("name", ""))
                assert claude_new_row["mode"] == "auto"
                assert "mode: auto (permissions skipped)" in u_claude_new["header"]
                assert len(u_claude_new["tabs"]["items"]) == 4

                if cap_dir is not None:
                    w.png(cap_dir / "04_new_codex_and_global_claude_tabs_open.png")
            finally:
                reader.close()

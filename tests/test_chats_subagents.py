"""M25-P27 (the owner's question of 2026-11-28: a Codex card, `codex (01a1c54c)`, would not open: it was a sub-agent thread, and the program refuses to resume one). The sub-agents of a
conversation are not cards of Chats; the conversation says how many it had, in the field `subagents` of every item (the same for every provider), and when its record is gone its helpers
are one card marked `deleted`. The long first lines of a Codex record no longer hide its first question (the title was `codex (id8)` for most ordinary cards of the owner's machine).
Through the real host and its `session.chats`; synthetic homes only, no real home of the owner is read."""

from __future__ import annotations

import json
import os
from pathlib import Path

from lico_protocol import v1
from lico_measure.rig import private_dir
from tests.test_chat_index import _all, _host, _ids
from tests.test_chats_pagination_and_resume import _seed_claude_jsonl
from tests.test_codex_adapter import usual_umask

MAIN = "019a1111-2222-7000-8000-00000000a001"
HELPER_A = "019a1111-2222-7000-8000-00000000a002"      # a helper of MAIN, in another folder
HELPER_B = "019a1111-2222-7000-8000-00000000a003"      # a helper of a helper
GONE = "019a2222-3333-7000-8000-00000000f001"          # a conversation whose record is gone
ORPHAN_1 = "019a2222-3333-7000-8000-00000000f002"
ORPHAN_2 = "019a2222-3333-7000-8000-00000000f003"
LONG = "019a3333-4444-7000-8000-00000000b001"          # an ordinary conversation behind long instructions


def codex_record(home: Path, sid: str, cwd: str, question: str, mtime: int, *, parent: str | None = None, fill_kb: tuple[int, ...] = ()) -> Path:
    folder = home / "sessions" / "2026" / "11" / "12"
    folder.mkdir(mode=0o700, parents=True, exist_ok=True)
    path = folder / f"rollout-2026-11-12T10-00-00-{sid}.jsonl"
    source = {"subagent": {"thread_spawn": {"parent_thread_id": parent, "depth": 1}}} if parent else "cli"
    lines = [json.dumps({"type": "session_meta", "payload": {"id": sid, "cwd": cwd, "source": source}})]
    for kb in fill_kb:
        lines.append(json.dumps({"type": "response_item", "payload": {"type": "message", "role": "developer", "content": [{"type": "input_text", "text": "x" * (kb * 1024)}]}}))
    lines.append(json.dumps({"type": "response_item", "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": question}]}}))
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    os.utime(path, (mtime, mtime))
    return path


def item(reply, sid):
    return next(i for i in reply["items"] if i["provider_session"] == sid)


def test_the_sub_agents_are_no_cards_the_conversation_counts_them_and_the_deleted_ones_are_one_card():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj, other = (root / "proj-main").resolve(), (root / "proj-other").resolve()
        for p in (proj, other):
            p.mkdir(mode=0o700, parents=True)
        host, conn, c_home, x_home, _state = _host(directory, root)
        try:
            base = 1_760_000_000
            codex_record(x_home, MAIN, str(proj), "the main question", base + 10)
            codex_record(x_home, HELPER_A, str(other), "a helper's task", base + 20, parent=MAIN)
            codex_record(x_home, HELPER_B, str(other), "a helper of a helper", base + 30, parent=HELPER_A)
            codex_record(x_home, ORPHAN_1, str(other), "orphan one", base + 40, parent=GONE)
            codex_record(x_home, ORPHAN_2, str(proj), "orphan two", base + 50, parent=GONE)
            codex_record(x_home, LONG, str(proj), "fix the sidebar width", base + 5, fill_kb=(70, 40, 120))
            _seed_claude_jsonl(c_home, "proj-main", "cl-main", str(proj), "claude question", "answer", base + 15)
            sub = c_home / "projects" / "proj-main" / "cl-main" / "subagents"
            sub.mkdir(mode=0o700, parents=True)
            for n in range(3):
                (sub / f"agent-{n}.jsonl").write_text("{}\n", encoding="utf-8")

            everything = _all(conn)
            assert _ids(everything) == [GONE, "cl-main", MAIN, LONG], ("helpers are no cards; the Deleted card is dated by its newest helper", everything)
            main, claude, long, gone = item(everything, MAIN), item(everything, "cl-main"), item(everything, LONG), item(everything, GONE)
            assert (main["subagents"], main["deleted"]) == (2, False), "a helper and the helper of a helper, counted for the conversation they came from (one of them worked in another folder)"
            assert (claude["subagents"], claude["deleted"]) == (3, False), "the same field for Claude: the files of its own folder"
            assert (long["subagents"], long["deleted"]) == (0, False)
            assert long["title"].startswith("fix the sidebar width"), ("the first question stands behind 230 KiB of instructions", long["title"])
            assert (gone["subagents"], gone["deleted"], gone["updated_at"], gone["cwd"]) == (2, True, base + 50, str(proj)), ("two helpers remain; dated and placed by the newest", gone)
            assert gone["title"] == "codex (019a2222)" and gone["open_session"] is None and gone["turns"] is None
            assert v1.validate_response("session.chats", everything) == [], everything

            # a folder: the count is of every helper, wherever it worked; the Deleted card shows in the folder of its newest helper only
            in_proj = conn.call(op="session.chats", cwd=str(proj))
            assert _ids(in_proj) == [GONE, "cl-main", MAIN, LONG] and item(in_proj, MAIN)["subagents"] == 2, in_proj
            in_other = conn.call(op="session.chats", cwd=str(other))
            assert _ids(in_other) == [], ("the helpers that worked in the other folder are no cards of it, and the Deleted card is not there", in_other)
            assert conn.call(op="session.chats", all=True, offset=0, limit=100, recorded=True)["total"] == 3, "the Deleted card is not a recorded chat: it is never the one to resume"
        finally:
            host.stop()


def test_a_home_that_left_older_records_out_makes_no_deleted_card_of_a_parent_that_may_be_among_them():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj-scale").resolve()
        proj.mkdir(mode=0o700, parents=True)
        host, conn, _c_home, x_home, _state = _host(directory, root)
        try:
            base = 1_760_000_000
            codex_record(x_home, MAIN, str(proj), "the oldest conversation", base + 1)   # the one the index leaves out ...
            for n in range(2600):                                                      # ... past its 2,500 newest
                codex_record(x_home, f"019a4444-5555-7000-8000-{n:012d}", str(proj), f"question {n}", base + 200 + n)
            codex_record(x_home, HELPER_A, str(proj), "a helper of the oldest", base + 10_000, parent=MAIN)
            reply = _all(conn)
            assert reply["truncated"] is True, reply["truncated"]
            assert MAIN not in _ids(reply) and HELPER_A not in _ids(reply), "the oldest is left out and its helper is no card"
            assert all(not i["deleted"] for i in reply["items"]), "older records were left out: a parent that is not there may be one of them, so no card says it is deleted"
        finally:
            host.stop()

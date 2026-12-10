"""M25-P34: the Chats list shows the Codex conversations that Codex compressed (`.jsonl.zst`) like the plain ones, and a click on one resumes it.

Codex compresses a record that has been cold for a week, and the list looked at `*.jsonl` only: of the 2,427 records on the machine of the owner it showed 62. The host now lists the compressed
records too (the head of each is read through the decoder of `records/zstd/`, nothing is written or decompressed to the disk), counts their turns, opens a resumed one with the end of what was
said, and never lists a conversation twice when Codex has written a plain file again beside the compressed one. Tried with the double of the program; the frames are made here from raw blocks
(what the format allows) with a skippable frame between two of them. The frames of the real `zstd` program are the Rust tests' (`components/zstd/fixtures/`).
"""

import json
import os
from pathlib import Path

from lico_measure.p02 import ProtoConn as Conn
from lico_measure.rig import private_dir
from lico_protocol import v1

from tests.account_helpers import account
from tests.test_chats_pagination_and_resume import _records
from tests.test_chats_resume_latest import _host
from tests.test_codex_adapter import sent as codex_sent, usual_umask, wait_for
from tests.test_continue_records import write, zstd_frames

PACKED = "019a2222-3333-7000-8000-000000000001"
PLAIN = "019a2222-3333-7000-8000-000000000002"
TWIN = "019a2222-3333-7000-8000-000000000003"
BROKEN = "019a2222-3333-7000-8000-000000000004"


def record(sid, folder, question, answer):
    """A record of Codex as it writes one: the line that names the conversation, then a question and its answer."""
    docs = [
        {"timestamp": "2026-10-01T10:00:00Z", "type": "session_meta", "payload": {"id": sid, "cli_version": "0.167.0", "cwd": str(folder)}},
        {"timestamp": "2026-10-01T10:00:01Z", "type": "response_item", "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": question}]}},
        {"timestamp": "2026-10-01T10:00:09Z", "type": "response_item", "payload": {"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": answer}]}},
    ]
    return "".join(json.dumps(doc) + "\n" for doc in docs).encode()


def put(day, name, data, when):
    write(day / name, data)
    os.utime(day / name, (when, when))


def test_the_list_shows_the_compressed_codex_conversations_once_each_a_broken_one_is_no_card_and_a_click_resumes_one_with_its_end():
    with usual_umask(), private_dir() as directory:
        root = Path(directory)
        proj = (root / "proj").resolve()
        proj.mkdir(mode=0o700)
        host, log, _c, x_rec, _rig = _host(directory, root)
        try:
            conn = Conn(host.socket)
            acc = account(conn, "X", "codex")
            sessions = root / "state" / "accounts" / acc / "codex" / "sessions" / "2026"
            old, middle, new = sessions / "09" / "01", sessions / "10" / "01", sessions / "11" / "01"
            put(old, f"rollout-2026-09-01T10-00-00-{PACKED}.jsonl.zst", zstd_frames(record(PACKED, proj, "the packed question", "the packed answer"), 200), 1_760_000_100)
            put(middle, f"rollout-2026-10-01T10-00-00-{TWIN}.jsonl.zst", zstd_frames(record(TWIN, proj, "the old packed text", "x"), 200), 1_760_000_200)
            put(middle, f"rollout-2026-10-01T10-00-00-{TWIN}.jsonl", record(TWIN, proj, "the plain text that went on", "y"), 1_760_000_300)  # Codex wrote a plain file again
            put(new, f"rollout-2026-11-01T10-00-00-{PLAIN}.jsonl", record(PLAIN, proj, "the plain question", "the plain answer"), 1_760_000_400)
            whole = zstd_frames(record(BROKEN, proj, "never shown", "never"), 200)
            put(new, f"rollout-2026-11-01T10-00-00-{BROKEN}.jsonl.zst", whole[: len(whole) // 2], 1_760_000_500)  # cut off

            reply = conn.call(op="session.chats", cwd=str(proj), account=acc)
            assert reply["ok"] == 1 and v1.validate_response("session.chats", reply) == [], reply
            assert [it["provider_session"] for it in reply["items"]] == [PLAIN, TWIN, PACKED], "newest first, each conversation once, the broken record no card"
            by_id = {it["provider_session"]: it for it in reply["items"]}
            assert by_id[PACKED]["title"].startswith("the packed question") and by_id[PACKED]["turns"] == 2, by_id[PACKED]
            assert by_id[TWIN]["title"].startswith("the plain text that went on"), "the plain record is the one that is listed"
            assert by_id[PLAIN]["turns"] == 2

            made = conn.call(op="session.create", kind="codex", account=acc, cwd=str(proj), mode="auto", resume_id=PACKED)
            assert made["ok"] == 1, made
            sid = made["session"]
            wait_for(lambda: any(m.get("method") == "thread/resume" and m.get("params", {}).get("threadId") == PACKED for m in codex_sent(x_rec)))
            opened = wait_for(lambda: any("the packed answer" in line for line in _records(log, sid)) and _records(log, sid))
            assert any(f"resumed {PACKED}" in line for line in opened), opened
            assert any(">> the packed question" in line for line in opened), opened
        finally:
            host.stop()

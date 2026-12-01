"""Does a program take its conversation with it when the host moves its session into another folder? (M25-P37, step S2, the owner's answer OD-183 = A of 2026-12-01.)

For one program (Codex or agy) this makes ONE new throwaway conversation in the Bots place, says one tiny thing in it, pins the session into a folder (the host ends the
program and brings it back there with the same conversation, as `bot.pin` does), says one more tiny thing that can only be answered by a program that still has the first
turn, and lets the session go back to the Bots place (the program is brought back once more; no turn is said). That is two real turns of the program and nothing else.

What it never does: a turn in any conversation of the owner's, a write into a folder of the owner's (the two folders are made in a private run directory and removed with it),
a read of the program's sign-in (the program finds its own, as when run by hand), or an answer "yes" to anything the program asks (every approval is DENIED and counted).
The two throwaway conversations stay in the programs' own lists, as the card said.

    python -m lico_measure move-measure --accept-billing --provider codex|agy --out DIR

Each turn can be billed to the owner's account; nothing runs unless `--accept-billing` is given. Run by the session that was ordered to by OD-183, with `--out` in `private/scratch`.
"""

from __future__ import annotations

import json
import os
import secrets
import sys
import time
from pathlib import Path

from .p02 import ProtoConn, read_log, start
from .rig import private_dir

FINISHED = ("[turn completed]", "[turn failed]", "[turn interrupted]")
REFUSED = "[input refused]"
TURN_TIMEOUT_S = 180
PROVIDERS = {"codex": {"variable": "CODEX_HOME", "default_home": ".codex"}, "agy": {"variable": None, "default_home": None}}


def _records(log: Path, sid: str) -> list[str]:
    return [payload.decode(errors="replace") for _, payload in read_log(log, sid)]


def _entry(conn: ProtoConn, sid: str) -> dict:
    return next(s for s in conn.call(op="status")["sessions"] if s["session"] == sid)


def _turn(conn: ProtoConn, log: Path, sid: str, text: str, label: str, result: dict) -> dict:
    """One turn: the input, then until the program says the turn is over (an approval it asks for is denied and counted)."""
    entry = _entry(conn, sid)
    before = len(_records(log, sid))
    reply = conn.call(op="input", session=sid, generation=entry["generation"], request_id=f"move-{label}", text=text)
    turn = {"label": label, "accepted": reply.get("ok") == 1, "reply": reply}
    deadline = time.monotonic() + TURN_TIMEOUT_S
    while reply.get("ok") == 1 and time.monotonic() < deadline:
        status = _entry(conn, sid)
        for approval in status.get("approvals", []):
            conn.call(op="approval.answer", session=sid, generation=status["generation"], approval_id=approval["approval_id"], answer="deny")
            result["approvals_denied"] += 1
        records = _records(log, sid)[before:]
        done = [r for r in records if r in FINISHED]
        if done:
            turn["finished"] = done[-1]
            break
        refused = [r for r in records if r.startswith(REFUSED)]
        if refused:
            turn["finished"] = refused[0]
            break
        if status["state"] != "running":
            turn["finished"] = f"session {status['state']}"
            break
        time.sleep(0.5)
    else:
        turn["finished"] = "timeout" if reply.get("ok") == 1 else "refused"
    turn["records"] = _records(log, sid)[before:]
    result["turns"].append(turn)
    return turn


def _provider_session(directory: str, sid: str, seconds: float = 15.0) -> str | None:
    """The program's own id of the conversation, as the host wrote it into its registry (the host writes it a moment after the program has told it)."""
    end = time.monotonic() + seconds
    while True:
        for path in Path(directory).rglob("sessions.json"):
            try:
                for item in json.loads(path.read_text())["sessions"]:
                    if item.get("session") == sid and item.get("provider_session"):
                        return item["provider_session"]
            except (OSError, ValueError, KeyError):
                continue
        if time.monotonic() >= end:
            return None
        time.sleep(0.5)


def _wait_running(conn: ProtoConn, sid: str, seconds: float = 60.0) -> dict:
    end = time.monotonic() + seconds
    entry = _entry(conn, sid)
    while time.monotonic() < end:
        entry = _entry(conn, sid)
        if entry["state"] == "running":
            return entry
        time.sleep(0.3)
    return entry


def run(provider: str, out: Path, provider_bin: str | None = None, program_of=None) -> dict:
    nonce = secrets.token_hex(2)
    result: dict = {"provider": provider, "nonce": nonce, "approvals_denied": 0, "turns": [], "steps": {}, "started": time.strftime("%Y-%m-%dT%H:%M:%S%z")}
    os.umask(0o077)
    out.mkdir(mode=0o700, parents=True, exist_ok=True)
    spec = PROVIDERS[provider]
    with private_dir() as directory:
        a, b = Path(directory) / "folder_a", Path(directory) / "folder_b"
        a.mkdir()
        b.mkdir()
        if spec["variable"]:       # Codex: an empty private HOME and the owner's own provider home (the program finds its sign-in there)
            provider_home = Path(directory) / "provider_home"
            provider_home.mkdir(mode=0o700)
            keep = os.environ.get(spec["variable"]) or str(Path.home() / spec["default_home"])
            overrides = {"HOME": str(provider_home), spec["variable"]: keep}
        else:                      # agy keeps its sign-in under the HOME it is started with
            overrides = {"HOME": str(Path.home())}
        flag = "--" + provider
        if program_of:         # the doubles of the programs (a free dry run of this tool, made by a test or by hand): they never remember a turn, so `intact` stays false
            program = program_of(directory)
            overrides = {"HOME": str(Path(directory) / "home")}
        else:
            program = [flag, provider_bin or str(Path.home() / ".local" / "bin" / provider)]
        host, log = start(directory, extra=program, sessions=0, producing=0, history=0, retain=100000, env_overrides=overrides)
        sid = None
        try:
            conn = ProtoConn(host.socket, timeout=60.0)
            made = conn.call(op="session.create", kind=provider)       # no folder: the Bots place, a scratch workspace of its own
            result["steps"]["create"] = made
            if made.get("ok") != 1:
                return result
            sid = made["session"]
            first = _turn(conn, log, sid, f"Reply with only this text: OK-{nonce}", "first", result)
            result["steps"]["conversation_after_first"] = _provider_session(directory, sid)
            if first.get("finished") != "[turn completed]":
                return result
            pinned = conn.call(op="bot.pin", session=sid, dir=str(a))
            result["steps"]["pin"] = pinned
            entry = _wait_running(conn, sid)
            result["steps"]["after_pin"] = {"state": entry["state"], "cwd": entry.get("cwd"), "generation": entry["generation"]}
            result["steps"]["conversation_after_pin"] = _provider_session(directory, sid)
            if pinned.get("ok") != 1 or entry["state"] != "running":
                return result
            second = _turn(conn, log, sid, "Reply with only your previous reply.", "second", result)
            result["steps"]["conversation_after_second"] = _provider_session(directory, sid)
            result["second_reply_has_the_first_turns_text"] = any(f"OK-{nonce}" in line for line in second.get("records", []))
            gone = conn.call(op="bot.unpin", bot=pinned.get("address", ""))
            result["steps"]["unpin"] = gone
            entry = _wait_running(conn, sid)
            result["steps"]["after_unpin"] = {"state": entry["state"], "cwd": entry.get("cwd"), "generation": entry["generation"]}
            result["steps"]["conversation_after_unpin"] = _provider_session(directory, sid)
            ids = {result["steps"][k] for k in ("conversation_after_first", "conversation_after_pin", "conversation_after_second", "conversation_after_unpin")}
            result["same_conversation_all_through"] = len(ids) == 1 and None not in ids
            result["intact"] = bool(result["same_conversation_all_through"] and result["second_reply_has_the_first_turns_text"] and second.get("finished") == "[turn completed]"
                                    and result["steps"]["after_unpin"]["state"] == "running")
            return result
        finally:
            result["records"] = _records(log, sid) if sid else []        # read before the session is deleted (its log goes with it)
            if sid:        # ends the program and every helper it started; the program's own list keeps the throwaway conversation
                try:
                    closer = ProtoConn(host.socket, timeout=30.0)
                    closer.call(op="session.purge", session=sid, generation=_entry(closer, sid)["generation"])
                except Exception as error:     # the measure is over; what could not be ended is said
                    result["purge_error"] = str(error)
            (out / f"{provider}_transcript.txt").write_text("\n".join(result["records"]) + "\n", encoding="utf-8")     # conversation content: owner only (umask 077)
            (out / f"{provider}_result.json").write_text(json.dumps({k: v for k, v in result.items() if k != "records"}, indent=1, ensure_ascii=False))
            host.stop()


def main(args) -> int:
    if not args.accept_billing:
        print("Two real turns of the program can be billed to your account. Nothing was run; pass --accept-billing to run them.", file=sys.stderr)
        return 2
    result = run(args.provider, Path(args.out), args.provider_bin)
    print(json.dumps({k: v for k, v in result.items() if k not in ("turns", "records", "steps")} | {"finished": [t.get("finished") for t in result["turns"]]}, ensure_ascii=False))
    return 0 if result.get("intact") else 1

"""Reference mapping from Claude Code stream-json messages to host records and approvals.

The specification the owned host's Claude adapter is tested against. The message shapes come from
the Claude Code documentation, not from a recording (see the capability record's unverified list).
A host record is one UTF-8 line; provider output is untrusted display data.
"""

from __future__ import annotations

import json
from collections import Counter
from dataclasses import dataclass, field

from .codex_mapping import MAX_PROMPT, MAX_RECORD, agent_record, sanitize

MAX_RESULT_LINES = 20
ACCOUNT_ISSUES = ("authentication_failed", "oauth_org_not_allowed", "account_on_hold", "billing_error", "rate_limit")   # the api_retry error categories the documentation lists that concern the account
STATUS_ISSUES = {401: "authentication_failed", 403: "authentication_failed", 402: "billing_error", 429: "rate_limit"}   # assumed mapping of a result's api_error_status (unverified)
PERMISSION_SUBTYPE = "can_use_tool"          # assumed, not documented: listed as unverified


@dataclass
class Mapped:
    records: list[str] = field(default_factory=list)
    approvals: list[dict] = field(default_factory=list)          # request_id and prompt, in order
    ignored: Counter = field(default_factory=Counter)


def _emit(out: Mapped, line: str) -> None:
    out.records.append(sanitize(line).encode()[:MAX_RECORD].decode(errors="ignore"))


def _emit_agent(out: Mapped, line: str) -> None:
    out.records.append(agent_record(line))


def approval_prompt(tool: str, tool_input: dict) -> str:
    if tool == "Bash" and isinstance(tool_input.get("command"), str):
        text = "run: " + tool_input["command"]
    else:
        text = f"{tool}: " + json.dumps(tool_input, ensure_ascii=False, separators=(",", ":"), sort_keys=True)
    text = sanitize(text)
    return text if len(text) <= MAX_PROMPT else text[: MAX_PROMPT - 1] + "…"


def _text_of(content) -> str:
    if isinstance(content, str):
        return content
    if isinstance(content, list):
        return "\n".join(b.get("text", "") for b in content if isinstance(b, dict) and b.get("type") == "text")
    return ""


def _failed_word(message: dict, issue: str | None) -> str:
    """The word after `[turn failed]`: the subtype, except that `success` (or nothing) on a failed turn is not a word to give: then the issue, else `error` (M25-P23, measured: a signed-out program's failed turn says `success`)."""
    subtype = message.get("subtype")
    return str(subtype) if isinstance(subtype, str) and subtype not in ("", "success") else (issue or "error")


def map_stream(messages: list[dict]) -> Mapped:
    out = Mapped()
    named = None            # the issue the assistant message of the turn in progress named in its `error` field
    for message in messages:
        kind = message.get("type")
        if kind == "system" and message.get("subtype") == "init":
            _emit(out, "[session started] model=" + str(message.get("model", ""))[:60])
        elif kind == "assistant":
            for block in message.get("message", {}).get("content", []):
                update = block.get("thinking", "").strip() if block.get("type") == "thinking" and message.get("thinking_display") == "updates" else ""    # a word to the person before a tool
                if block.get("type") == "text" or update:
                    for line in (update or block.get("text", "")).split("\n"):
                        _emit_agent(out, line.rstrip("\r"))
                elif block.get("type") == "tool_use":
                    tool_input = block.get("input", {})
                    if block.get("name") == "Bash" and isinstance(tool_input.get("command"), str):
                        _emit(out, "$ " + tool_input["command"])
                    else:
                        name = str(block.get("name", ""))[:60]
                        _emit(out, "[tool] " + name)
                        if block.get("name") == "mcp__lico__send" and isinstance(tool_input, dict):
                            to_val, txt_val = tool_input.get("to"), tool_input.get("text")
                            if isinstance(to_val, str) and isinstance(txt_val, str):
                                first = sanitize(next((ln for ln in txt_val.splitlines() if ln.strip()), ""))
                                if to_val and first:
                                    clipped = first.encode()[:240].decode(errors="ignore")
                                    _emit(out, f"> [to {sanitize(to_val)[:7]}] {clipped}")
            if message.get("error") in ACCOUNT_ISSUES:      # a signed-out program says so in the message itself (measured), and its result has no status
                named = message["error"]
                _emit(out, "[account issue] " + named)
        elif kind == "user":
            for block in message.get("message", {}).get("content", []) if isinstance(message.get("message", {}).get("content"), list) else []:
                if block.get("type") == "tool_result":
                    if block.get("is_error"):
                        _emit(out, "[tool error]")
                    for line in _text_of(block.get("content")).split("\n")[:MAX_RESULT_LINES]:
                        _emit(out, "> " + line.rstrip("\r"))
        elif kind == "result":
            issue = None
            if message.get("is_error"):
                issue = STATUS_ISSUES.get(message.get("api_error_status")) or named
            if issue and issue != named:
                _emit(out, "[account issue] " + issue)
            named = None
            if message.get("is_error") or message.get("subtype") != "success":
                _emit(out, "[turn failed] " + _failed_word(message, issue))
                for error in message.get("errors", []) or []:
                    _emit(out, "[error] " + str(error))
            else:
                _emit(out, "[turn completed]")
        elif kind == "system" and message.get("subtype") == "api_retry":
            if message.get("error") in ACCOUNT_ISSUES:
                _emit(out, "[account issue] " + message["error"])
        elif kind == "control_request":
            request = message.get("request", {})
            if request.get("subtype") == PERMISSION_SUBTYPE:
                out.approvals.append({"request_id": message["request_id"], "prompt": approval_prompt(request.get("tool_name", ""), request.get("input", {}))})
            else:
                out.ignored["control_request:" + str(request.get("subtype"))] += 1
        else:
            out.ignored[str(kind)] += 1
    return out

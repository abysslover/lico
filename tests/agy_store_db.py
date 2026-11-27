"""Builds a store like the one `agy` keeps of a conversation (`~/.gemini/antigravity-cli/conversations/<id>.db`) with the real SQLite library, so that the reader of the host
(`src/host/hostd/src/agy_store/`, written by hand, with no SQLite library of its own) is held to the real format, not to what its author believed of it.
The table is the one `agy` makes (its schema text is copied from a real store: columns, `idx` as the rowid, the key as a table constraint) and the payload of a step is protobuf in the
fields the reader looks at: the type (1), the status (4), the time (5.1.1), the words of the person (19.3.1), the answer of the program (20.8 as it renders it, else 20.1) and, in a tool's
step, a text in 20.1 that must never be returned. Nothing here reads a real conversation."""
import sqlite3

SCHEMA = (
    "CREATE TABLE `steps` (`idx` integer,`step_type` integer NOT NULL DEFAULT 0,`status` integer NOT NULL DEFAULT 0,`has_subtrajectory` numeric NOT NULL DEFAULT false,"
    "`metadata` blob,`error_details` blob,`permissions` blob,`task_details` blob,`render_info` blob,`step_payload` blob,`step_format` integer NOT NULL DEFAULT 0,PRIMARY KEY (`idx`))"
)
USER, AGENT, TOOL = 14, 15, 132


def varint(n):
    out = bytearray()
    while True:
        low = n & 0x7F
        n >>= 7
        if n:
            out.append(low | 0x80)
        else:
            out.append(low)
            return bytes(out)


def f_varint(number, value):
    return varint(number << 3) + varint(value)


def f_bytes(number, data):
    if isinstance(data, str):
        data = data.encode("utf-8")
    return varint(number << 3 | 2) + varint(len(data)) + data


def payload(step_type, seconds, text=None, rendered=None, thinking=None, tool_text=None):
    """The step as protobuf. `text` is the words of the person (type 14) or the plain answer (type 15); `rendered` the answer as the program renders it."""
    parts = [f_varint(1, step_type), f_varint(4, 3)]
    if seconds is not None:
        parts.append(f_bytes(5, f_bytes(1, f_varint(1, seconds) + f_varint(2, 7))))
    if step_type == USER:
        parts.append(f_bytes(19, f_bytes(3, f_bytes(1, text)) + f_varint(9, 1)))
    elif step_type == AGENT:
        body = b""
        if text is not None:
            body += f_bytes(1, text)
        if thinking is not None:
            body += f_bytes(3, thinking)
        if rendered is not None:
            body += f_bytes(8, rendered)
        parts.append(f_bytes(20, body))
    else:
        parts.append(f_bytes(20, f_bytes(1, tool_text or "tool output that is never said")) + f_bytes(23, f_bytes(2, "x" * 40)))
    return b"".join(parts)


def make_store(path, rows, page_size=4096, wal=True):
    """`rows`: (idx, step_type, payload bytes). The file is closed clean: no log is left beside it."""
    db = sqlite3.connect(path)
    db.execute(f"PRAGMA page_size={page_size}")
    if wal:
        db.execute("PRAGMA journal_mode=WAL")
    db.execute(SCHEMA)
    db.execute("CREATE INDEX `idx_steps_step_type` ON `steps`(`step_type`)")
    db.executemany("INSERT INTO steps (idx, step_type, status, step_payload) VALUES (?, ?, 3, ?)", rows)
    db.commit()
    if wal:
        db.execute("PRAGMA wal_checkpoint(TRUNCATE)")
    db.close()

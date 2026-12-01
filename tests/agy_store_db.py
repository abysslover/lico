"""Builds a store like the one `agy` keeps of a conversation (`~/.gemini/antigravity-cli/conversations/<id>.db`) with the real SQLite library, so that the reader of the host
(`src/host/hostd/src/agy_store/`, written by hand, with no SQLite library of its own) is held to the real format, not to what its author believed of it.
The table is the one `agy` makes (its schema text is copied from a real store: columns, `idx` as the rowid, the key as a table constraint) and the payload of a step is protobuf in the
fields the reader looks at: the type (1), the status (4), the time (5.1.1), the words of the person (19.3.1), the answer of the program (20.8 as it renders it, else 20.1) and, in a tool's
step, a text in 20.1 that must never be returned. Nothing here reads a real conversation."""
import os
import shutil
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


def payload(step_type, seconds, text=None, rendered=None, thinking=None, tool_text=None, joined=None, blocks=None):
    """The step as protobuf. `text` is the words of the person (type 14) or the plain answer (type 15); `rendered` the answer as the program renders it. A prompt of several blocks is written as the
    program writes it (measured, 1.5.21, M25-P39): the whole text as field 2 of the step's message `joined` and one part for each block of `blocks` (`text` is the one part when there are no `blocks`, as before)."""
    parts = [f_varint(1, step_type), f_varint(4, 3)]
    if seconds is not None:
        parts.append(f_bytes(5, f_bytes(1, f_varint(1, seconds) + f_varint(2, 7))))
    if step_type == USER:
        whole = f_bytes(2, joined) if joined is not None else b""
        parts.append(f_bytes(19, whole + b"".join(f_bytes(3, f_bytes(1, block)) for block in (blocks if blocks is not None else [text])) + f_varint(9, 1)))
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


def make_store(path, rows, page_size=4096, wal=True, user_version=0):
    """`rows`: (idx, step_type, payload bytes) or (idx, step_type, payload bytes, status), the status being 3 when it is not given. The file is closed clean: no log is left beside it."""
    for name in (path, path + "-wal", path + "-shm"):
        if os.path.exists(name):
            os.remove(name)  # a store is made new, never added to
    db = sqlite3.connect(path)
    db.execute(f"PRAGMA page_size={page_size}")
    if wal:
        db.execute("PRAGMA journal_mode=WAL")
    db.execute(SCHEMA)
    db.execute("CREATE INDEX `idx_steps_step_type` ON `steps`(`step_type`)")
    db.executemany("INSERT INTO steps (idx, step_type, status, step_payload) VALUES (?, ?, ?, ?)", [(r[0], r[1], r[3] if len(r) > 3 else 3, r[2]) for r in rows])
    if user_version:
        db.execute(f"PRAGMA user_version={user_version}")  # the program writes 1 into the header of every store (M25-P20)
    db.commit()
    if wal:
        db.execute("PRAGMA wal_checkpoint(TRUNCATE)")
    db.close()


def make_walled(path, base, late, page_size=4096):
    """A store that a program is writing: `base` rows folded into the file (a checkpoint), then every row of `late` as a transaction of its own, left in the log (`path` + `-wal`) with no
    checkpoint. Both files are copied while the connection that wrote them is still open (the library removes the log when the last connection closes). The salts of the log are random,
    so the bytes differ from run to run; what the test holds the reader to (what was said, in `paged.json`) does not."""
    work = path + ".work"
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    src = os.path.join(work, "a.db")
    make_store(src, base, page_size)
    db = sqlite3.connect(src)
    db.execute("PRAGMA wal_autocheckpoint=0")
    for row in late:
        db.execute("INSERT INTO steps (idx, step_type, status, step_payload) VALUES (?, ?, 3, ?)", row)
        db.commit()
    for name in (path, path + "-wal"):
        if os.path.exists(name):
            os.remove(name)
    shutil.copyfile(src, path)
    shutil.copyfile(src + "-wal", path + "-wal")
    # the oracle: the real library reads the two copies as every row, and the file alone as the base
    check = os.path.join(work, "check")
    os.makedirs(check)
    shutil.copyfile(path, os.path.join(check, "c.db"))
    shutil.copyfile(path + "-wal", os.path.join(check, "c.db-wal"))
    seen = sqlite3.connect(os.path.join(check, "c.db")).execute("SELECT count(*) FROM steps").fetchone()[0]
    assert seen == len(base) + len(late), (seen, len(base), len(late))
    db.close()
    shutil.rmtree(work)

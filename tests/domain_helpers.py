"""Shared non-test domain helpers for chats, tools, continue, and SSH workbench tests."""

from __future__ import annotations

import errno
import json
import os
import shutil
import socket
import stat
import struct
import subprocess
import sys
import threading
from pathlib import Path

from lico_measure.p02 import HOSTD_DIR, ProtoConn as Conn, read_log, start
from lico_measure.rig import REPO
from tests.adapter_helpers import (
    CLAUDE_FIXTURE,
    CLAUDE_SIM,
    CODEX_FIXTURE,
    CODEX_SIM,
    new_claude,
    records,
    usual_umask,
    wait_for,
)

VERSIONS = ["2025-11-25", "2025-06-18", "2025-03-26"]
ADAPTERS = REPO / "src" / "host" / "adapters"
PAIRS = [("claude", "codex"), ("claude", "agy"), ("codex", "claude"), ("codex", "agy"), ("agy", "claude"), ("agy", "codex")]


def _centre(rect: list[float]) -> tuple[float, float]:
    return (rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0


def _records(log_dir: Path, sid: str) -> list[str]:
    return [p.decode("utf-8", errors="replace") for _, p in read_log(log_dir, sid)]


def _status_of(conn: Conn, sid: str) -> dict:
    return [s for s in conn.call(op="status")["sessions"] if s["session"] == sid][0]


def _seed_claude_jsonl(
    provider_home: Path,
    proj_slug: str,
    sid: str,
    cwd: str,
    prompt: str,
    reply: str,
    mtime: int,
) -> Path:
    proj_dir = provider_home / "projects" / proj_slug
    proj_dir.mkdir(mode=0o700, parents=True, exist_ok=True)
    path = proj_dir / f"{sid}.jsonl"
    lines_out = [
        json.dumps({"type": "user", "cwd": cwd, "message": {"role": "user", "content": prompt}}),
        json.dumps(
            {
                "type": "assistant",
                "cwd": cwd,
                "message": {"role": "assistant", "content": [{"type": "text", "text": reply}]},
            }
        ),
    ]
    path.write_text("\n".join(lines_out) + "\n", encoding="utf-8")
    os.chmod(path, 0o600)
    os.utime(path, (mtime, mtime))
    return path


def _seed_codex_jsonl(
    provider_home: Path,
    sid: str,
    cwd: str,
    prompt: str,
    reply: str,
    mtime: int,
) -> Path:
    day_dir = provider_home / "sessions" / "2026" / "11" / "12"
    day_dir.mkdir(mode=0o700, parents=True, exist_ok=True)
    path = day_dir / f"rollout-2026-11-12T10-00-00-{sid}.jsonl"
    lines_out = [
        json.dumps({"type": "session_meta", "payload": {"id": sid, "cwd": cwd}}),
        json.dumps(
            {
                "type": "response_item",
                "payload": {
                    "type": "message",
                    "role": "user",
                    "content": [{"type": "input_text", "text": "<environment_context>\n<cwd>/tmp</cwd>"}],
                },
            }
        ),
        json.dumps(
            {
                "type": "response_item",
                "payload": {
                    "type": "message",
                    "role": "user",
                    "content": [{"type": "input_text", "text": prompt}],
                },
            }
        ),
        json.dumps(
            {
                "type": "response_item",
                "payload": {
                    "type": "message",
                    "role": "assistant",
                    "content": [{"type": "output_text", "text": reply}],
                },
            }
        ),
    ]
    path.write_text("\n".join(lines_out) + "\n", encoding="utf-8")
    os.chmod(path, 0o600)
    os.utime(path, (mtime, mtime))
    return path


def raw(port, method="POST", path="/mcp", headers=None, body=b"", declared=None, host=None):
    """One HTTP request with full control of the head; (status, headers in lower case, body bytes)."""
    sock = socket.create_connection(("127.0.0.1", port), timeout=10)
    given = {"Host": host or f"127.0.0.1:{port}", "Connection": "close", **(headers or {})}
    if body or declared is not None:
        given["Content-Length"] = str(len(body) if declared is None else declared)
    sock.sendall((f"{method} {path} HTTP/1.1\r\n" + "".join(f"{k}: {v}\r\n" for k, v in given.items()) + "\r\n").encode() + body)
    data = b""
    try:
        while chunk := sock.recv(65536):
            data += chunk
    except OSError:
        pass
    sock.close()
    head, _, payload = data.partition(b"\r\n\r\n")
    head_lines = head.decode().split("\r\n")
    status = int(head_lines[0].split(" ")[1]) if head_lines[0].startswith("HTTP/") else 0
    return status, {k.lower(): v for k, v in (line.split(": ", 1) for line in head_lines[1:] if ": " in line)}, payload


def rpc(config, method, params=None, number=1, **more):
    message = {"jsonrpc": "2.0", "method": method, **({"params": params} if params is not None else {}), **({"id": number} if number is not None else {})}
    status, headers, payload = raw(config["port"], headers={"Authorization": config["authorization"], "Content-Type": "application/json"}, body=json.dumps(message).encode(), **more)
    return status, (json.loads(payload) if payload.startswith(b"{") else None)


def config_of(directory, sid):
    """What the program reads from `--mcp-config`: port, the Authorization header and the file."""
    path = Path(directory) / "tools" / f"{sid}.mcp.json"
    server = json.loads(path.read_text())["mcpServers"]["lico"]
    return {"path": path, "port": int(server["url"].split(":")[2].split("/")[0]), "authorization": server["headers"]["Authorization"], "server": server}


def listening_ports(pid):
    """The TCP ports a process listens on, found from its descriptors."""
    inodes = set()
    for fd in Path(f"/proc/{pid}/fd").iterdir():
        target = os.readlink(fd) if fd.is_symlink() else ""
        if target.startswith("socket:["):
            inodes.add(target[8:-1])
    ports = set()
    for line in Path("/proc/net/tcp").read_text().splitlines()[1:]:
        fields = line.split()
        if fields[3] == "0A" and fields[9] in inodes:
            ports.add(int(fields[1].split(":")[1], 16))
    return ports


def another_secret(header):
    """The same header with another secret, by construction: the last hex digit is changed."""
    return header[:-1] + ("1" if header[-1] == "0" else "0")


def refusal_lines(world):
    """The lines the host wrote for the requests its tool listener refused."""
    return [line for line in (Path(world.directory) / "host.err").read_text(errors="replace").splitlines() if "lico-host: tool refused " in line]


class World:
    def __init__(self, directory, host, log, received):
        self.directory, self.host, self.log, self.received = directory, host, log, received
        self.conn = Conn(host.socket)

    def session(self, **extra):
        sid, generation = new_claude(self.conn, **extra)
        return sid, generation

    def session_in_a_folder(self, **extra):
        work = Path(self.directory) / "work"
        work.mkdir(exist_ok=True)
        return self.session(cwd=str(work), **extra)

    def config(self, sid):
        return config_of(self.directory, sid)

    def pid(self, sid):
        return {a["session"]: a["pid"] for a in self.conn.call(op="resources")["agents"]}[sid]

    def first_turn(self, sid, generation):
        reply = self.conn.call(op="input", session=sid, generation=generation, request_id="first", text="hi")
        assert reply["ok"] == 1, reply
        wait_for(lambda: "[turn completed]" in records(self.log, sid))


def program_args(directory, reads="yes"):
    """The arguments that make a host run the doubles as its `claude`, `codex` and `agy`."""
    arguments = []
    for name, fixture in (("claude", CLAUDE_FIXTURE), ("codex", None), ("agy", REPO / "tests" / "fixtures" / "agy_acp" / "turn_with_permission.json")):
        arguments += [f"--{name}", sys.executable, f"--{name}-arg", "-I", f"--{name}-arg", str(ADAPTERS / name / "simulator.py"), f"--{name}-arg", "--received", f"--{name}-arg", str(Path(directory) / f"{name}_received.txt")]
        if fixture:
            arguments += [f"--{name}-arg", "--fixture", f"--{name}-arg", str(fixture)]
        arguments += [f"--{name}-arg", "--reads", f"--{name}-arg", reads]
    return arguments + ["--cred-bin", str(HOSTD_DIR / "lico-cred"), "--cred-dir", str(Path(directory) / "credentials")]


def three_programs(directory, reads="yes", extra=()):
    """A host whose `claude`, `codex` and `agy` are the three doubles."""
    with usual_umask():
        host, log = start(directory, extra=program_args(directory, reads) + list(extra), sessions=0, producing=0, history=0, retain=100000)
    return host, log


def lines(log, sid):
    return [payload.decode(errors="replace") for _, payload in read_log(log, sid)]


def person_says(conn, sid, generation, text):
    reply = conn.call(op="input", session=sid, generation=generation, request_id="r-" + "".join(c if c.isalnum() else "-" for c in text[:8]), text=text)
    assert reply["ok"] == 1, reply
    return reply


def session_with_a_turn(conn, log, folder, kind, name):
    """A session of `kind` that has had one turn."""
    made = conn.call(op="session.create", kind=kind, cwd=str(folder), name=name)
    assert made["ok"] == 1, made
    sid = made["session"]
    person_says(conn, sid, made["generation"], "fix the build")
    wait_for(lambda: any("echo: fix the build" in line for line in lines(log, sid)), timeout=20)
    return sid


def provider_of(conn, sid):
    return [s for s in conn.call(op="status")["sessions"] if s["session"] == sid][0]


def verdict(log, sid, timeout=20):
    """`yes` or `no`: the line the host wrote into the new session's record once it had seen the first answer."""
    wait_for(lambda: any(line.startswith("[continued ") for line in lines(log, sid)), timeout=timeout)
    return [line for line in lines(log, sid) if line.startswith("[continued ")]


def _make_remote_workbench_rig(root: Path) -> tuple[Path, Path, Path]:
    """Creates a synthetic ssh_config (`gpu-box`, `build-srv`), remote project files, and
    remote `~/.local/bin/{claude,codex}` wrappers backed by the protocol simulators."""
    ssh_dir = root / "ssh_cfg"
    ssh_dir.mkdir(mode=0o700, parents=True, exist_ok=True)
    ssh_cfg = ssh_dir / "config"
    ssh_cfg.write_text(
        "Host gpu-box\n"
        "  HostName 10.20.0.11\n"
        "  User researcher\n"
        "\n"
        "Host build-srv\n"
        "  HostName 10.20.0.12\n"
        "  User builder\n"
        "\n"
        "Host offline-box\n"
        "  HostName 10.20.0.98\n"
        "  User ghost\n"
        "\n"
        "Host hang-box\n"
        "  HostName 10.20.0.99\n"
        "  User slow\n",
        encoding="utf-8",
    )
    os.chmod(ssh_cfg, 0o600)

    remote_root = root / "remote_hosts"
    uhome = remote_root / "gpu-box" / "user_home"
    bin_dir = uhome / ".local" / "bin"
    bin_dir.mkdir(mode=0o700, parents=True, exist_ok=True)
    (remote_root / "build-srv" / "user_home" / ".local" / "bin").mkdir(mode=0o700, parents=True, exist_ok=True)

    exp_dir = uhome / "projects" / "experiment"
    (exp_dir / "sub").mkdir(mode=0o755, parents=True, exist_ok=True)
    (exp_dir / "README.md").write_text("# Remote GPU Experiment\nReady on gpu-box.\n", encoding="utf-8")
    (exp_dir / "report.html").write_text("<!doctype html><html><body>Remote Report</body></html>\n", encoding="utf-8")
    (exp_dir / ".env.local").write_text("GPU_SLOT=0\n", encoding="utf-8")
    (exp_dir / "sub" / "notes.txt").write_text("sub-note\n", encoding="utf-8")
    os.symlink("/etc/hosts", exp_dir / "escape_link")
    subprocess.run(["git", "init", "-q"], cwd=str(exp_dir), check=True)

    state_lico = uhome / ".local" / "state" / "lico"
    state_lico.mkdir(mode=0o700, parents=True, exist_ok=True)
    (state_lico / "secret.txt").write_text("do-not-read\n", encoding="utf-8")

    claude_wrapper = bin_dir / "claude"
    claude_wrapper.write_text(
        f"#!{sys.executable}\n"
        "import json, os, sys\n"
        "from pathlib import Path\n"
        f"uhome = Path({str(uhome)!r})\n"
        "args = sys.argv[1:]\n"
        "with open(uhome / 'claude_runs.jsonl', 'a', encoding='utf-8') as fh:\n"
        "    fh.write(json.dumps({\n"
        "        'argv': args,\n"
        "        'cwd': os.getcwd(),\n"
        "        'home': os.environ.get('HOME', ''),\n"
        "        'cfg': os.environ.get('CLAUDE_CONFIG_DIR', ''),\n"
        "        'env_keys': sorted(os.environ.keys()),\n"
        "    }) + '\\n')\n"
        f"os.execv({sys.executable!r}, [{sys.executable!r}, '-I', {str(CLAUDE_SIM)!r},\n"
        "    '--received', str(uhome / 'claude_received.txt'),\n"
        f"    '--fixture', {str(CLAUDE_FIXTURE)!r}, *args])\n",
        encoding="utf-8",
    )
    os.chmod(claude_wrapper, 0o700)

    codex_wrapper = bin_dir / "codex"
    codex_wrapper.write_text(
        f"#!{sys.executable}\n"
        "import json, os, sys\n"
        "from pathlib import Path\n"
        f"uhome = Path({str(uhome)!r})\n"
        "args = sys.argv[1:]\n"
        "assert args == ['app-server'], f'expected app-server, got {args!r}'\n"
        "with open(uhome / 'codex_runs.jsonl', 'a', encoding='utf-8') as fh:\n"
        "    fh.write(json.dumps({\n"
        "        'argv': args,\n"
        "        'cwd': os.getcwd(),\n"
        "        'home': os.environ.get('HOME', ''),\n"
        "        'cfg': os.environ.get('CODEX_HOME', ''),\n"
        "        'env_keys': sorted(os.environ.keys()),\n"
        "    }) + '\\n')\n"
        f"os.execv({sys.executable!r}, [{sys.executable!r}, '-I', {str(CODEX_SIM)!r},\n"
        "    '--received', str(uhome / 'codex_received.jsonl'),\n"
        f"    '--fixture', {str(CODEX_FIXTURE)!r}])\n",
        encoding="utf-8",
    )
    os.chmod(codex_wrapper, 0o700)

    mock_ssh = root / "mock_ssh.py"
    mock_ssh.write_text(
        f"#!{sys.executable}\n"
        "import os, sys, time\n"
        "from pathlib import Path\n"
        "args = sys.argv[1:]\n"
        "assert '-o' in args and 'BatchMode=yes' in args, args\n"
        "sep = args.index('--')\n"
        "host = args[sep + 1]\n"
        "remote_cmd = args[sep + 2]\n"
        f"root_dir = Path({str(root)!r})\n"
        "with open(root_dir / 'ssh_calls.log', 'a', encoding='utf-8') as fh:\n"
        "    fh.write(host + '\\n')\n"
        "if host == 'hang-box':\n"
        "    (root_dir / 'hang_started.txt').write_text('started\\n', encoding='utf-8')\n"
        "    time.sleep(1.8)\n"
        "    sys.stderr.write('ssh: connect to host 10.20.0.99 port 22: Operation timed out\\n')\n"
        "    sys.exit(255)\n"
        f"rroot = Path({str(remote_root)!r})\n"
        "uhome = rroot / host / 'user_home'\n"
        "if not uhome.is_dir():\n"
        "    sys.stderr.write(f'ssh: Could not resolve hostname {host}\\n')\n"
        "    sys.exit(255)\n"
        "os.chdir(str(uhome))\n"
        "tmp = rroot / host / 'tmp'\n"
        "tmp.mkdir(mode=0o700, exist_ok=True)\n"
        "env = {'HOME': str(uhome), 'PATH': '/usr/bin:/bin', 'LANG': 'C.UTF-8', 'TMPDIR': str(tmp)}\n"
        "os.execve('/bin/sh', ['/bin/sh', '-c', remote_cmd], env)\n",
        encoding="utf-8",
    )
    os.chmod(mock_ssh, 0o700)
    return ssh_cfg, mock_ssh, remote_root


FUSE_IN, FUSE_OUT = struct.Struct("<IIQQIIII"), struct.Struct("<IiQ")     # len opcode unique nodeid uid gid pid pad; len error unique
NO_FUSE = shutil.which("fusermount3") is None or not os.access("/dev/fuse", os.R_OK | os.W_OK)


class SilentMount:
    """A network folder whose other side can stop answering (M31-P07w): a file system of a few empty folders on a real mount of this kernel, spoken by hand over `/dev/fuse`. After `stop()` whoever
    looks at it waits, and can be neither woken nor killed, until `go()` or the end; `asked` counts the questions that wait."""

    def __init__(self, at: Path, folders: list[str]) -> None:
        self.at, self.flowing, self.asked = str(at), threading.Event(), 0
        self.flowing.set()
        self.names = {"": 1} | {name: number for number, name in enumerate(folders, 2)}
        self.nodes = {number: name for name, number in self.names.items()}
        ours, theirs = socket.socketpair(socket.AF_UNIX, socket.SOCK_STREAM)
        with ours, theirs:
            subprocess.run(["fusermount3", "-o", "fsname=silent,subtype=silent", "--", self.at], env={**os.environ, "_FUSE_COMMFD": str(theirs.fileno())}, pass_fds=[theirs.fileno()], check=True)
            self.fd = socket.recv_fds(ours, 1, 1)[1][0]
        threading.Thread(target=self._serve, daemon=True).start()

    def __enter__(self) -> "SilentMount":
        return self

    def __exit__(self, *_exc) -> None:
        subprocess.run(["fusermount3", "-u", "-z", "--", self.at], check=False)
        self.flowing.set()

    def stop(self) -> None:
        self.flowing.clear()

    def go(self) -> None:
        self.flowing.set()

    def _serve(self) -> None:
        while True:
            try:
                got = os.read(self.fd, 1 << 20)
            except OSError:                                       # unmounted
                return
            _, code, unique, node, *_ = FUSE_IN.unpack_from(got)
            if code != 26 and not self.flowing.is_set():
                self.asked += 1
                self.flowing.wait()
            error, out = self._answer(code, node, got[FUSE_IN.size:])
            if error is not None:
                try:
                    os.write(self.fd, FUSE_OUT.pack(FUSE_OUT.size + len(out), -error, unique) + out)
                except OSError:                                   # the one who asked has gone
                    pass

    def _attr(self, node: int) -> bytes:
        return struct.pack("<QQQQQQIIIIIIIIII", node, 0, 0, 0, 0, 0, 0, 0, 0, stat.S_IFDIR | 0o755, 2, os.getuid(), os.getgid(), 0, 4096, 0)

    def _answer(self, code: int, node: int, body: bytes) -> tuple[int | None, bytes]:
        if code == 26:                                            # INIT: 7.31
            return 0, struct.pack("<IIIIHHIIHHI28x", 7, 31, 65536, 0, 12, 10, 65536, 1, 0, 0, 0)
        if code in (2, 42):                                       # FORGET, BATCH_FORGET: no answer
            return None, b""
        if code == 1:                                             # LOOKUP; nothing is remembered by the kernel
            number = self.names.get((self.nodes[node] + "/" + body.split(b"\0")[0].decode()).lstrip("/"))
            return (0, struct.pack("<QQQQII", number, 0, 0, 0, 0, 0) + self._attr(number)) if number else (errno.ENOENT, b"")
        if code == 3:                                             # GETATTR
            return 0, struct.pack("<QII", 0, 0, 0) + self._attr(node)
        if code == 27:                                            # OPENDIR
            return 0, struct.pack("<QII", 0, 0, 0)
        if code == 28:                                            # READDIR
            offset, out = struct.unpack_from("<QQ", body)[1], b""
            inside = [n for n in self.names if n and os.path.dirname(n) == self.nodes[node]]
            for at, name in enumerate(inside[offset:], offset + 1):
                raw = os.path.basename(name).encode()
                item = struct.pack("<QQII", self.names[name], at, len(raw), 4) + raw
                out += item + b"\0" * (-len(item) % 8)
            return 0, out
        return (0, b"") if code in (29, 25, 34) else (errno.ENOSYS, b"")   # RELEASEDIR, FLUSH, ACCESS

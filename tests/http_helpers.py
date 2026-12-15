"""Shared non-test HTTP helper functions."""

from __future__ import annotations

import json
import socket
import time


def _http(port: int, method: str, path: str, token: str, body: dict | None = None) -> tuple[int, dict | None]:
    raw = json.dumps(body).encode() if body is not None else b""
    headers = [
        f"{method} {path} HTTP/1.1",
        f"Host: 127.0.0.1:{port}",
        f"Authorization: Bearer {token}",
        "Connection: close",
    ]
    if raw:
        headers.append("Content-Type: application/json")
        headers.append(f"Content-Length: {len(raw)}")
    sock = socket.create_connection(("127.0.0.1", port), timeout=10)
    sock.sendall(("\r\n".join(headers) + "\r\n\r\n").encode() + raw)
    data = b""
    try:
        while chunk := sock.recv(65536):
            data += chunk
    except OSError:
        pass
    sock.close()
    status = int(data.split(b" ", 2)[1]) if data.startswith(b"HTTP/") else 0
    payload = data.split(b"\r\n\r\n", 1)[1] if b"\r\n\r\n" in data else b""
    return status, (json.loads(payload) if payload.startswith(b"{") else None)


def _wait_until(predicate, timeout: float = 5.0) -> None:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if predicate():
            return
        time.sleep(0.05)
    assert predicate()

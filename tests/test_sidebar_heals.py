"""M25-P32 step 0 on a real X server: the left column asks the host again when the host was not there for its first listing.

The owner's report of 2026-11-28: starting `lico gui` showed `(loading...)` above the folders and `Cannot read (host_unreachable)` below them, for good. The same state is made on
purpose here: the host is frozen while the window starts (its connection is accepted by the kernel, the first line of its status is not yet sent), the socket is closed to every
new connection (mode 0), and the host is let go; the window handles its first status line, asks for the listing on a connection of its own, and finds no host. Before the fix that
column stayed so; now it asks again once a second and fills in when the socket opens again. A private Xvfb and the host of the same build; nothing of the real machine is looked at.
"""

from __future__ import annotations

import os
import re
import signal
import time
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO
from lico_protocol import v1
from tests.adapter_helpers import usual_umask, wait_for


def test_the_left_column_whose_first_listing_found_no_host_asks_again_and_fills_in_when_the_host_is_there():
    with usual_umask():
        freeze = lambda w: os.kill(w.old_pid, signal.SIGSTOP)   # noqa: E731 -- before the window starts: the host answers nothing until it is let go
        with ProductWindow(host_binary=LICO, before_window=freeze, answers_folded=True) as w:
            socket = Path(w.socket)
            try:
                assert w.ui()["sidebar"].get("cwd") in (None, ""), "the host has said nothing yet: nothing is listed"
                os.chmod(socket, 0)                                  # no new connection reaches the host, as when it is being replaced
                os.kill(w.old_pid, signal.SIGCONT)
                missed = wait_for(lambda: (sb := w.ui()["sidebar"]) and sb.get("error") == "host_unreachable" and not sb.get("cwd") and sb, timeout=10)
                assert missed["error"] == "host_unreachable", "the first listing found no host: this is what the owner saw"
                time.sleep(2.2)                                      # it keeps asking, and keeps failing, while the socket is closed
                assert not w.ui()["sidebar"].get("cwd")
            finally:
                os.chmod(socket, 0o600)
            filled = wait_for(lambda: (sb := w.ui()["sidebar"]) and sb.get("cwd") and sb, timeout=10)
            assert filled["cwd"] and not filled.get("error"), ("the column asked again and shows its folder", filled.get("cwd"), filled.get("error"))
            assert filled["total_entries"] > 0, "the listing came with the folder: both are set when the answer is handled"
            drawn = wait_for(lambda: (sb := w.ui()["sidebar"]) and sb["entries"] and sb, timeout=10)   # the lines are reported once they are drawn, a frame later
            assert len(drawn["entries"]) > 0 and drawn["cwd"] == filled["cwd"]


def test_every_code_of_the_protocol_has_plain_words_in_the_window():
    """M33-P04, the owner's words of 2026-12-26, "코드를 쉬운말로 수정": a person is not shown `folder_missing`."""
    table = Path("components/gui-primitives/src/words.rs").read_text(encoding="utf-8")
    said = {code: words for codes, words in re.findall(r'^ +("[a-z_" |]+") => "([^"]+)",$', table, re.M) for code in re.findall(r"[a-z_]+", codes)}
    assert not [code for code in v1.ERRORS if code not in said], "a code without words"
    assert not [words for words in said.values() if re.search(r"[a-z]_[a-z]", words)], "words that hold a code"

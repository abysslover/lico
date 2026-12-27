"""M02-P04 S05b: a pasted picture in the product window (XF-05), with a real window on a private display, a real host and the fake Claude program.

`xclip` is the owner of the clipboard and `xdotool` presses the keys. The window reads a PNG only when the clipboard has no text, shows it as a chip under the box,
and Enter sends it: the window asks the host for a place (`picture.slot`), writes the bytes there and sends `input` with the NAME. What Claude got is read from the file
the fake Claude program keeps; what the person sees is read from the window's dump (`editor.picture`, `editor.chip`, `editor.note`). The cases that need many sessions or
a host that answers in a way the real one cannot are unit tests in `gui/picture_tests.rs`.
"""
import base64
import os
import signal
import subprocess
import time
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO, ProtoConn as Conn
from lico_measure.rig import private_dir
from lico_measure.xpixel import PixelReader

from tests.adapter_helpers import new_claude, records, sent_users, status_of, user_text
from tests.test_clipboard_read import forged_head, make_png
from tests.adapter_helpers import wait_for
from tests.adapter_helpers import claude_args as claude_only
from tests.adapter_helpers import codex_args
from tests.gui_helpers import row_centre

MIB3 = 3 * 1024 * 1024
FRAME = 0x56B4FF  # the frame round the chat while something is held over it
SCREENS = Path(os.environ["LICO_P03_SCREENS"]) if os.environ.get("LICO_P03_SCREENS") else None


class Owners:
    """Owners of a selection made with `xclip`; the previous owner of a selection goes first. Ended by their exact pids."""

    def __init__(self, display, directory):
        self.display, self.directory, self.made = display, Path(directory), []

    def own(self, data, selection="clipboard", target=None):
        for old in [o for o in self.made if o[1] == selection]:
            old[0].kill()
            old[0].wait()
            self.made.remove(old)
        file = self.directory / f"owned_{len(self.made)}_{time.monotonic_ns()}"
        file.write_bytes(data)
        env = {"DISPLAY": self.display, "PATH": "/usr/bin:/bin"}
        cmd = ["xclip", "-quiet", "-selection", selection] + (["-t", target] if target else []) + ["-i", str(file)]
        proc = subprocess.Popen(cmd, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.made.append((proc, selection))
        for _ in range(200):
            probe = subprocess.run(["xclip", "-o", "-selection", selection, "-t", "TARGETS"], env=env, capture_output=True)
            if probe.returncode == 0:
                return proc
            time.sleep(0.02)
        raise AssertionError("xclip did not take the selection")

    def png(self, data):
        return self.own(data, target="image/png")

    def nothing(self):
        for proc, _ in self.made:
            proc.kill()
            proc.wait()
        self.made.clear()

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.nothing()


def claude_args(directory):
    """The arguments of a host with the fake Claude and the fake Codex programs; where the first one writes what it received."""
    args, received = claude_only(directory)
    return [*args, *codex_args(directory)[0]], received


def editor(w):
    return w.ui()["editor"]


def shown(w, note):
    """The note under the box is `note` (the dump has it once the window has drawn)."""
    return wait_for(lambda: editor(w)["note"] == note or None) and editor(w)["note"]


def pasted_dir(w):
    return Path(w.directory) / "state" / "lico" / "pasted"


def press_paste(w):
    subprocess.run(["xdotool", "key", "ctrl+v"], env=w.env, check=True)


def fast_type(w, text):
    subprocess.run(["xdotool", "type", "--delay", "2", text], env=w.env, check=True)
    wait_for(lambda: editor(w)["text"] == text or None)


def picture_sent(received):
    return [m for m in sent_users(received) if any(b.get("type") == "image" for b in m["message"]["content"])]


def sessions_two(w_holder, synthetic=False):
    def before(w):
        conn = Conn(w.socket)
        if synthetic:                                        # a synthetic session is not shown in the window, so a Codex session stands for "of another program"
            made = conn.call(op="session.create", kind="codex")
            assert made["ok"] == 1, made
            w_holder["s"] = made["session"]
        w_holder["a"], w_holder["ga"] = new_claude(conn, name="alpha")
        w_holder["b"], w_holder["gb"] = new_claude(conn, name="beta")
        w_holder["c"], w_holder["gc"] = new_claude(conn, name="gamma")
    return before


def menu_paste(w):
    """Paste (M24-P04: the line `Session > Paste` is gone from the menu; its key stays)."""
    w.key("ctrl+v")


def test_ctrl_v_of_a_png_shows_a_chip_enter_sends_it_to_claude_before_the_text_and_the_chip_and_the_file_are_gone():
    png, _ = make_png(40, 30)
    ids = {}
    with private_dir() as directory:
        args, received = claude_args(directory)
        log = Path(directory) / "log"
        with ProductWindow(host_binary=LICO, host_args=[*args, "--log-dir", str(log)], before_window=sessions_two(ids)) as w, Owners(w.xvfb.display, directory) as owners:
            wait_for(lambda: len(w.ui()["rows"]) == 3 or None)
            sid = ids["a"]
            w.click(*row_centre(w, sid))
            assert w.ui()["selected"] == sid
            # text is unchanged: a text on the clipboard pastes as text, and no chip is made
            owners.own(b"plain words")
            press_paste(w)
            wait_for(lambda: editor(w)["text"] == "plain words" or None)
            assert editor(w)["picture"] is None and editor(w)["chip"] is None
            w.key("ctrl+u")
            # Ctrl+V of a PNG: the chip and its line, the box untouched
            owners.png(png)
            fast_type(w, "what is this?")
            press_paste(w)
            state = wait_for(lambda: editor(w) if editor(w)["picture"] else None)
            assert state["picture"] == {"bytes": len(png), "width": 40, "height": 30}, state
            assert state["chip"] == "[picture 1 KiB, 40x30] - Esc removes it" and state["text"] == "what is this?", state
            # Escape removes the chip and the text stays; the second Escape (box not empty) does not leave the session; with an empty box it does
            w.key("Escape")
            state = editor(w)
            assert state["picture"] is None and state["chip"] is None and state["text"] == "what is this?", state
            assert w.ui()["selected"] == sid
            # Shift+Insert reads PRIMARY, which never carries a picture: the PNG on the CLIPBOARD is not taken, and no chip is made
            owners.png(png)
            subprocess.run(["xdotool", "key", "shift+Insert"], env=w.env, check=True)
            assert shown(w, "Nothing to paste.") and editor(w)["picture"] is None and editor(w)["chip"] is None, editor(w)
            w.key("ctrl+u")
            fast_type(w, "what is this?")
            # Ctrl+V with no PNG left has nothing to paste: no chip
            owners.nothing()
            press_paste(w)
            assert shown(w, "Nothing to paste.") and editor(w)["picture"] is None
            # the picture comes back, Enter sends: the slot, the write, the input; Claude gets the image block first
            owners.png(png)
            press_paste(w)
            wait_for(lambda: editor(w)["picture"] or None)
            w.key("Return")
            wait_for(lambda: picture_sent(received) or None)
            message = picture_sent(received)[0]["message"]["content"]
            assert [b["type"] for b in message] == ["image", "text"], message
            assert base64.b64decode(message[0]["source"]["data"], validate=True) == png, "the bytes are the PNG's"
            assert message[1]["text"] == "what is this?"
            wait_for(lambda: any(l == ">> [picture 1 KiB] what is this?" for l in records(log, sid)) or None)
            state = editor(w)
            assert state["picture"] is None and state["chip"] is None and state["text"] == "", state
            wait_for(lambda: not os.listdir(pasted_dir(w)) or None)
            assert os.listdir(pasted_dir(w)) == [], "the host removed the file"
            # Enter with a chip and an empty box sends nothing and the chip stays
            before = len(sent_users(received))
            press_paste(w)
            wait_for(lambda: editor(w)["picture"] or None)
            w.key("Return")
            assert shown(w, "Type a line to go with the picture.") and editor(w)["picture"], editor(w)
            assert len(sent_users(received)) == before and os.listdir(pasted_dir(w)) == []
            # Escape with a selection of lines only drops the selection; the chip stays and the next Escape removes it
            lines = wait_for(lambda: w.ui()["layout"]["lines"] if len(w.ui()["layout"]["lines"]) >= 2 else None)
            y0, y1 = (lines[0][0] + lines[0][1]) / 2, (lines[1][0] + lines[1][1]) / 2
            wid = w.window_id()
            subprocess.run(["xdotool", "mousemove", "--window", wid, "500", str(int(y0)), "mousedown", "1", "mousemove", "--window", wid, "500", str(int(y1)), "mouseup", "1"], env=w.env, check=True)
            wait_for(lambda: w.ui()["selection"] or None)
            w.key("Escape")
            assert w.ui()["selection"] is None and editor(w)["picture"] is not None, "the selection went first, the chip stays"
            # the chip stays with its session: open the other one and come back
            w.click(*row_centre(w, ids["b"]))
            assert w.ui()["selected"] == ids["b"] and editor(w)["picture"] is None and editor(w)["chip"] is None
            w.click(*row_centre(w, sid))
            assert editor(w)["picture"]["bytes"] == len(png)
            # a second picture stands beside the first (M31-P07o), and Escape takes the last one away
            png2, _ = make_png(50, 20)
            owners.png(png2)
            press_paste(w)
            state = wait_for(lambda: editor(w) if editor(w)["picture"] and editor(w)["picture"]["width"] == 50 else None)
            assert state["note"] is None and state["chip"] == "[2 pictures: 1 KiB, 40x30 | 1 KiB, 50x20] - Esc removes the last", state
            w.key("Escape")
            assert editor(w)["picture"]["width"] == 40 and editor(w)["chip"] == "[picture 1 KiB, 40x30] - Esc removes it", editor(w)
            # with the last chip gone and an empty box the next Escape goes to the start screen
            w.key("Escape")
            assert editor(w)["picture"] is None and w.ui()["selected"] == sid
            w.key("Escape")
            wait_for(lambda: w.ui()["selected"] != sid or None)
            # the menu's Paste works the same
            w.click(*row_centre(w, sid))
            wait_for(lambda: w.ui()["selected"] == sid or None)
            owners.png(png)
            menu_paste(w)
            state = wait_for(lambda: editor(w) if editor(w)["picture"] else None)
            assert state["chip"] == "[picture 1 KiB, 40x30] - Esc removes it", state
            # two pictures and a line are one message, the first pasted first, and no file of them stays
            owners.png(png2)
            press_paste(w)
            wait_for(lambda: editor(w) if editor(w)["picture"]["width"] == 50 else None)
            if SCREENS:
                w.png(SCREENS / "two_pictures.png")
            before = len(picture_sent(received))
            fast_type(w, "compare the two")
            w.key("Return")
            sent = wait_for(lambda: (all_of := picture_sent(received)) and len(all_of) > before and all_of[-1])["message"]["content"]
            assert [base64.b64decode(b["source"]["data"]) for b in sent if b["type"] == "image"] == [png, png2] and "compare the two" in sent[-1]["text"], [b["type"] for b in sent]
            wait_for(lambda: editor(w)["picture"] is None or None)
            wait_for(lambda: not list(pasted_dir(w).glob("*.png")) or None)


def test_a_picture_that_cannot_be_taken_gives_its_sentence_and_no_chip_and_the_limits_of_four_and_of_twelve_mib_hold():
    ids = {}
    with private_dir() as directory:
        args, received = claude_args(directory)
        log = Path(directory) / "log"
        with ProductWindow(host_binary=LICO, host_args=[*args, "--log-dir", str(log)], before_window=sessions_two(ids, synthetic=True)) as w, Owners(w.xvfb.display, directory) as owners:
            wait_for(lambda: len(w.ui()["rows"]) == 4 or None)
            synthetic = ids["s"]
            w.click(*row_centre(w, ids["a"]))

            def refused(data, sentence, target="image/png"):
                owners.own(data, target=target)
                press_paste(w)
                assert shown(w, sentence), editor(w)["note"]
                assert editor(w)["picture"] is None and editor(w)["chip"] is None

            # over the limits a picture is made smaller (M29-P16); these two have a header and no pixels, so nothing can be made of them
            refused(forged_head(40, 30) + os.urandom(MIB3 + 1 - len(forged_head(40, 30))), "Paste refused: the picture is too large to make smaller.")
            refused(forged_head(9000, 30) + os.urandom(1200), "Paste refused: the picture is too large to make smaller.")
            # a real picture over 3 MiB, and one over 8000 pixels on a side: a smaller copy is the chip, and the line says so
            for big, size in ((make_png(1300, 1000, noise=True)[0], (1024, 788)), (make_png(9000, 12)[0], (1568, 2))):
                assert len(big) > MIB3 or size[0] == 1568
                owners.png(big)
                press_paste(w)
                state = wait_for(lambda: editor(w) if editor(w)["picture"] else None)
                assert (state["picture"]["width"], state["picture"]["height"]) == size and state["picture"]["bytes"] <= MIB3, state
                assert state["chip"] == f"[picture {(state['picture']['bytes'] + 512) // 1024} KiB, {size[0]}x{size[1]}, made smaller] - Esc removes it" and state["note"] is None, state
                if SCREENS:
                    SCREENS.mkdir(parents=True, exist_ok=True)
                    w.png(SCREENS / f"pasted_smaller_{size[0]}.png")
                w.key("Escape")
                wait_for(lambda: editor(w)["picture"] is None or None)
            refused(b"\xff\xd8\xff\xe0" + os.urandom(100), "Nothing to paste: only text and PNG pictures can be pasted.", target="image/jpeg")
            owners.nothing()
            press_paste(w)
            assert shown(w, "Nothing to paste.")
            # exactly 3 MiB is taken, four times (12 MiB in all): a fifth is one too many for the message, and one of another session too many for the window
            three = forged_head(40, 30) + os.urandom(MIB3 - len(forged_head(40, 30)))
            owners.png(three)
            press_paste(w)
            state = wait_for(lambda: editor(w) if editor(w)["picture"] else None)
            assert state["picture"]["bytes"] == MIB3 and state["chip"] == "[picture 3072 KiB, 40x30] - Esc removes it", state
            for n in (2, 3, 4):
                press_paste(w)
                wait_for(lambda: (editor(w)["chip"] or "").startswith(f"[{n} pictures: ") or None)
            press_paste(w)
            assert shown(w, "A message takes four pictures: send these first, or press Esc to remove the last.")
            w.click(*row_centre(w, synthetic))
            assert w.ui()["selected"] == synthetic
            press_paste(w)
            # another session, whatever its program, cannot add a picture while the first holds 12 MiB
            assert shown(w, "Too many pictures wait in this window: send or remove some first.") and editor(w)["picture"] is None
            w.click(*row_centre(w, ids["c"]))
            owners.png(make_png(40, 30)[0])
            press_paste(w)
            assert shown(w, "Too many pictures wait in this window: send or remove some first.") and editor(w)["picture"] is None
            w.click(*row_centre(w, ids["a"]))
            w.key("Escape")                                                                # the last picture of the first session goes: its 3 MiB are free again
            w.click(*row_centre(w, ids["c"]))
            press_paste(w)
            assert wait_for(lambda: editor(w)["picture"] or None)


def test_a_slot_the_host_refuses_and_an_input_it_refuses_give_the_text_and_the_chip_back():
    ids = {}
    png, _ = make_png(40, 30)
    with private_dir() as directory:
        args, received = claude_args(directory)
        log = Path(directory) / "log"
        with ProductWindow(host_binary=LICO, host_args=[*args, "--log-dir", str(log)], before_window=sessions_two(ids)) as w, Owners(w.xvfb.display, directory) as owners:
            wait_for(lambda: len(w.ui()["rows"]) == 3 or None)
            sid = ids["a"]
            w.click(*row_centre(w, sid))
            conn = Conn(w.socket)
            owners.png(png)
            fast_type(w, "kept text")
            press_paste(w)
            wait_for(lambda: editor(w)["picture"] or None)
            # eight places taken through the socket: the host is busy and the window says so; text and chip are back
            for _ in range(8):
                assert conn.call(op="picture.slot")["ok"] == 1
            subprocess.run(["xdotool", "key", "Return"], env=w.env, check=True)
            assert shown(w, "Too many pictures are waiting, try again in a moment.")
            state = editor(w)
            assert state["text"] == "kept text" and state["picture"]["bytes"] == len(png), state
            assert len(picture_sent(received)) == 0
            for name in os.listdir(pasted_dir(w)):
                os.unlink(pasted_dir(w) / name)
            # the host refuses the input: the window's generation is old (the session was closed and resumed while the window could not see it)
            first = status_of(conn, sid)["generation"]
            assert conn.call(op="input", session=sid, generation=first, request_id="first", text="first")["ok"] == 1
            wait_for(lambda: "[turn completed]" in records(log, sid) or None)                # a session with a conversation can be resumed
            # the window learns a new generation from the host once a second; when the machine is slow it can learn it before it has read the key, and then the
            # input is right and goes (measured: 3 of 200 runs under load, the window's row at generation 2, the picture sent): that attempt proves nothing,
            # so it is told apart by what happened to the picture and made again
            for attempt in range(6):
                sent_before = len(picture_sent(received))
                window_pid = w.proc.pid
                os.kill(window_pid, signal.SIGSTOP)
                try:
                    gen = status_of(conn, sid)["generation"]
                    closed = conn.call(op="session.close", session=sid, generation=gen)
                    assert closed["ok"] == 1, closed
                    wait_for(lambda: status_of(conn, sid)["state"] == "disconnected" or None)
                    again = conn.call(op="session.resume", session=sid, generation=gen)
                    assert again["ok"] == 1, again
                    wait_for(lambda: status_of(conn, sid)["state"] == "running" or None)
                    subprocess.run(["xdotool", "key", "Return"], env=w.env, check=True)
                finally:
                    os.kill(window_pid, signal.SIGCONT)
                try:
                    state = wait_for(lambda: (e := editor(w)) and e["note"] and "Not sent" in e["note"] and e, timeout=5)
                    break
                except AssertionError:
                    assert len(picture_sent(received)) == sent_before + 1 and editor(w)["picture"] is None, "neither refused nor sent"
                    wait_for(lambda: os.listdir(pasted_dir(w)) == [] or None)
                    owners.png(png)
                    fast_type(w, "kept text")
                    press_paste(w)
                    wait_for(lambda: editor(w)["picture"] or None)
            else:
                raise AssertionError("six attempts and the window knew the new generation before the key every time")
            assert state["note"] == "Not sent: the session changed meanwhile; look at it and send again. The text is back in the box.", state["note"]
            assert state["text"] == "kept text" and state["picture"] is not None, state
            assert len(picture_sent(received)) == sent_before and os.listdir(pasted_dir(w)) == []


# A window of another program (GTK, as the file manager is) whose label can be dragged: each argument is TYPE=FILE, the form it offers and the bytes it hands over.
DRAG_SOURCE = """
import sys, gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk, Gdk
forms = dict(a.split("=", 1) for a in sys.argv[1:])
w = Gtk.Window(type=Gtk.WindowType.POPUP)
box = Gtk.EventBox()
box.add(Gtk.Label(label="drag me"))
w.add(box)
w.resize(120, 120)
box.drag_source_set(Gdk.ModifierType.BUTTON1_MASK, [Gtk.TargetEntry.new(t, 0, i) for i, t in enumerate(forms)], Gdk.DragAction.COPY)
box.connect("drag-data-get", lambda _w, _c, sel, _i, _t: sel.set(sel.get_target(), 8, open(forms[sel.get_target().name()], "rb").read()))
box.connect("drag-failed", lambda *_: print("refused", flush=True))
box.connect("drag-end", lambda *_: print("end", flush=True))
w.connect("map-event", lambda *_: print("shown", flush=True))
w.move(0, 0)
w.show_all()
Gtk.main()
"""


def drag_onto(w, forms, to=(700, 400), takes=True, held=None):
    """Drags the label of the other program to `to` and lets go there once the window has seen it (faster than that no hand is, and the source has no answer yet); `takes`:
    whether the window has a chat for it; `held` is called while it is held. What the source was told: ["end"], or ["refused", "end"]."""
    files = []
    for n, (kind, data) in enumerate(forms.items()):
        file = Path(w.directory) / f"dragged_{n}"
        file.write_bytes(data)
        files.append(f"{kind}={file}")
    env = {"DISPLAY": w.xvfb.display, "PATH": "/usr/bin:/bin", "GDK_BACKEND": "x11", "NO_AT_BRIDGE": "1", "HOME": w.env["HOME"]}
    source = subprocess.Popen(["/usr/bin/python3", "-c", DRAG_SOURCE, *files], env=env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    try:
        assert source.stdout.readline() == "shown\n", "the drag source needs python3-gi and GTK 3"
        def pointer(*words):
            subprocess.run(["xdotool", *map(str, words)], env=w.env, check=True)

        pointer("mousemove", 40, 40, "mousedown", 1)
        for step in range(1, 7):
            pointer("mousemove", 40 + 10 * step, 40 + 5 * step)
        pointer("mousemove", *to)
        pointer("mousemove", to[0] + 5, to[1] + 5)
        wait_for(lambda: w.ui()["drag"] == {"over": True, "takes": takes} or None)
        if held:
            held()
        pointer("mouseup", 1)
        said = []
        while not said or said[-1] != "end":
            said.append(source.stdout.readline().strip())
        return said
    finally:
        source.kill()
        source.wait()


def test_a_picture_dragged_onto_the_chat_becomes_the_chip_other_files_their_paths_and_a_place_that_is_no_chat_refuses():
    ids = {}
    with private_dir() as directory:
        args, received = claude_args(directory)
        photo = Path(directory) / "my photo.jpg"
        jpeg = b"\xff\xd8\xff\xe0\x00\x04\x00\x00\xff\xc0\x00\x11\x08" + (90).to_bytes(2, "big") + (160).to_bytes(2, "big") + os.urandom(150_000)
        photo.write_bytes(jpeg)
        uri = f"file://{directory}/my%20photo.jpg\r\n".encode()
        with ProductWindow(host_binary=LICO, host_args=args, before_window=sessions_two(ids, synthetic=True)) as w:
            wait_for(lambda: len(w.ui()["rows"]) == 4 or None)
            # no chat is open: the source is refused, and no frame was shown
            assert drag_onto(w, {"text/uri-list": uri}, takes=False) == ["refused", "end"]
            # a file that is a picture: the frame while it is held, then the chip; Enter sends it as the kind it is
            w.click(*row_centre(w, ids["a"]))
            fast_type(w, "what is this?")

            def held():
                wait_for(lambda: PixelReader(w.xvfb.display).pixel(1198, 400) == FRAME or None)
                if SCREENS:
                    SCREENS.mkdir(parents=True, exist_ok=True)
                    w.png(SCREENS / "drag_over_chat.png")

            assert drag_onto(w, {"text/uri-list": uri}, held=held) == ["end"]
            state = wait_for(lambda: editor(w) if editor(w)["picture"] else None)
            assert state["chip"] == "[picture 147 KiB, 160x90] - Esc removes it" and state["text"] == "what is this?", state
            assert w.ui()["drag"]["over"] is False
            w.key("Return")
            message = wait_for(lambda: picture_sent(received) or None)[0]["message"]["content"]
            assert message[0]["source"]["media_type"] == "image/jpeg" and base64.b64decode(message[0]["source"]["data"], validate=True) == jpeg
            assert message[1]["text"] == "what is this?"
            # a picture of a web page, with the forms Chrome offers: its bytes have no name and no kind, and they arrive in pieces
            png = forged_head(40, 30) + os.urandom(2_000_000)
            web = {"text/x-moz-url": b"x", "text/plain": b"http://x.test/a.png", "text/html": b"<img>", "application/octet-stream": png}
            assert drag_onto(w, web) == ["end"]
            assert wait_for(lambda: editor(w)["picture"]) == {"bytes": len(png), "width": 40, "height": 30}
            w.key("Escape")
            # two files: their paths, quoted, at the cursor; nothing is sent
            sent = len(sent_users(received))
            assert drag_onto(w, {"text/uri-list": uri + b"file:///etc/hostname\r\n"}) == ["end"]
            assert wait_for(lambda: editor(w)["text"] or None) == f"'{photo}' /etc/hostname "
            assert editor(w)["picture"] is None and len(sent_users(received)) == sent
            # a GTK 4 program (the file manager of GNOME) forgets the proxy at its second movement and speaks to the window itself; without the proxy's name every program does
            subprocess.run(["xprop", "-id", w.window_id(), "-remove", "XdndProxy"], env=w.env, check=True)
            assert drag_onto(w, {"text/uri-list": uri}, held=held) == ["end"]
            assert wait_for(lambda: editor(w)["picture"]) == {"bytes": len(jpeg), "width": 160, "height": 90}
            w.key("Escape")
            assert drag_onto(w, {"text/uri-list": uri + b"file:///etc/hostname\r\n"}) == ["end"]
            assert wait_for(lambda: editor(w)["text"].count("hostname") == 2 and editor(w)["text"]) == f"'{photo}' /etc/hostname " * 2
            # a Codex chat takes it as a chip too (M33-P19)
            w.click(*row_centre(w, ids["s"]))
            assert drag_onto(w, {"text/uri-list": uri}) == ["end"]
            assert wait_for(lambda: editor(w)["picture"]) == {"bytes": len(jpeg), "width": 160, "height": 90} and editor(w)["text"] == ""

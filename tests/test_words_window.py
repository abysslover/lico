"""M25-P28e in the real window: the sixth button of the bar (a magnifier) opens the word search of the whole machine; the words are typed on the input line, Enter asks the host (`find.words`, the index of this
machine), and the conversations that hold every word are listed: the title, the folder, and the saying when only a saying holds the words. The arrows and Enter, or a click, open a hit as a click on a card of
Chats does; Esc closes. The conversations are synthetic Claude records in a private HOME and the programs are the doubles of `src/host/adapters/*/simulator.py` (never the real ones). Whether the screen is
pleasant is the owner's gate G3. With `LICO_M25_SCREENS` set the test also saves the screens as pictures there, for the owner's look.
The search of the chats kept on another computer (M30-P03, M30-P09) is tried with a real window in `tests/stage/tests/all/far/words.rs`, with the other tests of what is kept there."""

from __future__ import annotations

import os
import time
from pathlib import Path

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO
from lico_measure.rig import private_dir
from tests.gui_helpers import centre
from tests.test_bot_librarian import IN_ID, OUT_ID
from tests.adapter_helpers import usual_umask, wait_for
from tests.domain_helpers import program_args
from tests.test_find_words import a_world

SCREENS = Path(os.environ["LICO_M25_SCREENS"]) if os.environ.get("LICO_M25_SCREENS") else None


def shot(w: ProductWindow, name: str) -> None:
    if SCREENS:
        SCREENS.mkdir(parents=True, exist_ok=True)
        time.sleep(0.6)  # the picture is of the screen, which repaints a moment after the model changes
        w.png(SCREENS / name)


def old_world(w: ProductWindow) -> tuple[Path, Path]:
    """The records of `a_world` in the window's own HOME, made two hours old: a record that was written a moment ago is a conversation that runs in another terminal, and the host will not resume it."""
    folders = a_world(w.directory)
    then = time.time() - 7200
    for record in (Path(w.directory) / "home").rglob("*.jsonl"):
        os.utime(record, (then, then))
    return folders


def shown(w: ProductWindow) -> dict:
    return w.ui()["panel"]["words"]


def search(w: ProductWindow, text: str) -> dict:
    """The words are typed on the input line and Enter asks; the screen after the host has answered."""
    w.type_text(text)
    wait_for(lambda: w.ui()["panel"]["input"] == text)
    w.key("Return")
    return wait_for(lambda: (s := shown(w)) and s["asked"] == text and not s["pending"] and s)


def open_screen(w: ProductWindow) -> dict:
    buttons = w.ui()["toolbar"]["buttons"]
    words = next(b for b in buttons if b["id"] == "words")  # M27-P04: the magnifier is the fourth icon (the theme is the last one now)
    assert (words["icon"], words["label"]) == ("search", "Search words"), buttons
    w.click(*centre(words["rect"]))
    return wait_for(lambda: (u := w.ui())["panel"] and u["panel"]["title"] == "Search words" and u["panel"]["text_entry"] and u["panel"])


def test_the_sixth_button_opens_the_screen_and_the_words_find_the_title_the_saying_and_the_folder():
    with usual_umask(), private_dir() as directory:
        with ProductWindow(host_binary=LICO, host_args=program_args(directory)) as w:
            a, other = old_world(w)  # the records are where the window's host (its own private HOME) keeps them
            opened = open_screen(w)
            assert any("Type the words you look for" in line for line in opened["body"]), opened["body"]
            shot(w, "words_1_open.png")
            found = search(w, "ferry")
            assert {h["handle"] for h in found["hits"]} == {f"claude:{IN_ID}", f"claude:{OUT_ID}"} and found["matched"] == 2, found
            body = w.ui()["panel"]["body"]
            assert any("Claude" in line and "ferry" in line.lower() for line in body) and any(str(a.resolve()) in line for line in body), body
            shot(w, "words_2_title.png")
            said = search(w, "binder")
            assert [h["handle"] for h in said["hits"]] == [f"claude:{IN_ID}"] and "binder" in said["hits"][0]["said"], said
            assert any('"' in line and "binder" in line for line in w.ui()["panel"]["body"]), "the saying is quoted under the folder"
            path = search(w, "alphabet")
            assert [h["handle"] for h in path["hits"]] == [f"claude:{OUT_ID}"] and path["hits"][0]["said"] is None and path["hits"][0]["folder"] == str(other.resolve()), path
            shot(w, "words_3_path.png")
            nothing = search(w, "ferry lighthouse")
            assert nothing["hits"] == [] and any("Nothing has all of" in line for line in w.ui()["panel"]["body"])
            w.key("Escape")
            wait_for(lambda: w.ui()["panel"] is None)
            assert len(w.ui()["rows"]) == 0, "closing the screen opened nothing"


def test_a_hit_opens_as_a_card_of_chats_does_by_the_arrows_and_enter_or_by_a_click():
    with usual_umask(), private_dir() as directory:
        with ProductWindow(host_binary=LICO, host_args=program_args(directory)) as w:
            old_world(w)
            open_screen(w)
            search(w, "ferry")
            assert shown(w)["focus"] is None, "the keys start on the input line"
            w.key("Down")
            assert wait_for(lambda: (s := shown(w)) and s["focus"] == 0 and s), "Down moves onto the first hit"
            w.key("Up")
            assert wait_for(lambda: shown(w)["focus"] is None), "and Up back to the input line"
            w.key("Down", "Return")
            wait_for(lambda: w.ui()["panel"] is None)
            wait_for(lambda: len(w.ui()["rows"]) == 1)
            assert w.ui()["rows"][0]["provider"] == "claude", w.ui()["rows"]
        with ProductWindow(host_binary=LICO, host_args=program_args(directory)) as w:
            old_world(w)
            open_screen(w)
            found = search(w, "binder")
            assert [h["handle"] for h in found["hits"]] == [f"claude:{IN_ID}"], found
            u = w.ui()
            first = next(i for i, text in enumerate(u["panel"]["body"]) if "Claude" in text)
            y0, y1 = next(line[:2] for line in u["layout"]["lines"] if line[2] == first)
            w.click(u["layout"]["list_w"] + 200, (y0 + y1) / 2)  # a click on the line of the hit opens it
            wait_for(lambda: w.ui()["panel"] is None and len(w.ui()["rows"]) == 1)
            assert w.ui()["rows"][0]["provider"] == "claude", w.ui()["rows"]

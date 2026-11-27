"""M25-P24 (the owner's report of 2026-11-28: "I opened the browser tab in the light theme and the part where the address is typed cannot be seen"): the address bar of the browser tab follows the
theme. In the light look the field is light with dark text, the buttons are light, and the same bar in the dark look is unchanged. The page is the FAKE engine of the system tests (no real site, no
real name lookup); a private Xvfb. A picture of each state is kept for the owner under `LICO_P07_SCREENS` when it is set."""

from __future__ import annotations

from lico_measure.captures import ProductWindow
from lico_measure.p02 import LICO
from tests.test_browser_tab import browser, centre, click_new_tab, fake_engine, shot
from tests.test_codex_adapter import wait_for

ADDRESS = "https://pages.test/start"


def _theme_button(w: ProductWindow) -> dict:
    return next(b for b in w.ui()["toolbar"]["buttons"] if b["id"] == "theme")


def _choose(w: ProductWindow, word: str) -> None:
    """The theme icon goes round dark, light, system; press it until the window says `word`."""
    for _ in range(3):
        if w.ui()["theme"]["choice"] == word:
            break
        w.click(*centre(_theme_button(w)["rect"]))
        wait_for(lambda: w.ui()["theme"]["choice"] != "")
    wait_for(lambda: w.ui()["theme"]["choice"] == word and w.ui()["theme"]["mode"] == word)


def _grays(w: ProductWindow, rect: list[float]) -> list[int]:
    data, width, _ = w.gray()
    x0, y0, x1, y1 = (int(round(v)) for v in rect)
    return [data[y * width + x] for y in range(y0, y1) for x in range(x0, x1)]


def _open_page(w: ProductWindow) -> dict:
    """A tab with a page, the keys on the page: the bar shows the address cut of its https://."""
    click_new_tab(w)
    wait_for(lambda: (b := browser(w)) and b["shown"] and b["prompt"] is False and b["bar"] and b)
    w.type_text(ADDRESS)
    w.key("Return")
    wait_for(lambda: (b := browser(w)) and b["bar"] and b["bar"]["text"] == "pages.test/start" and not b["bar"]["focus"] and b)
    return browser(w)["bar"]


def _measure(w: ProductWindow, bar: dict) -> dict:
    field, back = bar["field"], bar["back"]
    inside = [field[0] + 3, field[1] + 3, field[2] - 3, field[3] - 3]
    g = _grays(w, inside)
    ground = sorted(g)[len(g) // 2]                       # the field is mostly its own ground: the median is its colour
    return {"ground": ground, "ink": max(g, key=lambda v: abs(v - ground)), "button": sorted(_grays(w, back))[len(_grays(w, back)) // 2]}


def test_the_address_bar_is_light_with_dark_text_in_the_light_theme_and_unchanged_in_the_dark_one():
    with ProductWindow(host_binary=LICO, before_window=fake_engine) as w:
        bar = _open_page(w)
        dark = _measure(w, bar)
        shot(w, "p24_1_bar_dark.png")
        assert dark["ground"] < 60 and dark["ink"] > dark["ground"] + 80, f"the dark look is what it was: a dark field with light text: {dark}"

        _choose(w, "light")
        bar = wait_for(lambda: (b := browser(w)["bar"]) and b)
        light = _measure(w, bar)
        shot(w, "p24_2_bar_light.png")
        assert light["ground"] > 190, f"the field is light in the light look (it was painted dark under dark text): {light}"
        assert light["ink"] < light["ground"] - 80, f"the address is dark text on that field, to be read: {light}"
        assert light["button"] > 190, f"the buttons of the bar are light in the light look: {light}"

        # the field with the keys (the address whole, the caret): the same, to be read
        w.click(*centre(bar["field"]))
        wait_for(lambda: browser(w)["bar"]["focus"])
        focused = _measure(w, browser(w)["bar"])
        shot(w, "p24_3_bar_light_focused.png")
        assert focused["ground"] > 190 and focused["ink"] < focused["ground"] - 80, f"the focused field is light with dark text: {focused}"

        _choose(w, "dark")
        back = _measure(w, browser(w)["bar"])
        assert back["ground"] < 60, f"back to dark, the bar is dark again: {back}"


def test_an_empty_bar_says_what_it_is_for_in_a_colour_that_can_be_read_in_the_light_theme():
    with ProductWindow(host_binary=LICO, before_window=fake_engine) as w:
        _choose(w, "light")
        click_new_tab(w)
        bar = wait_for(lambda: (b := browser(w)) and b["shown"] and b["prompt"] is False and b["bar"] and b)["bar"]
        field = bar["field"]
        # the words are to the right of the caret, which stands at the start of the field
        words = _grays(w, [field[0] + 40, field[1] + 4, field[0] + 200, field[3] - 4])
        ground = sorted(words)[len(words) // 2]
        shot(w, "p24_4_bar_light_empty.png")
        assert ground > 190, f"the empty field is light in the light look: {ground}"
        assert min(words) < ground - 40, f"the words that say what the bar is for can be seen on it: {min(words)} on {ground}"

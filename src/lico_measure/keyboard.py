"""Types text into a test display so that a slow window still reads the characters that were typed.

`xdotool type` has no key for a character outside the keyboard of the display (an accent, Hebrew, Korean): it borrows one key and gives it a new meaning for each such character. A window
looks a key up when it reads it, and a window that is late reads the first characters by the meaning of the last one: they are lost or wrong (M29-P13). Here every such character has a key of
its own before the first key is pressed; `xdotool` finds it there and changes nothing while the window reads."""

from __future__ import annotations

import ctypes
import ctypes.util
import subprocess

_X11 = ctypes.CDLL(ctypes.util.find_library("X11") or "libX11.so.6")
_X11.XOpenDisplay.restype = ctypes.c_void_p
_X11.XOpenDisplay.argtypes = [ctypes.c_char_p]
_X11.XCloseDisplay.argtypes = [ctypes.c_void_p]
_X11.XDisplayKeycodes.argtypes = [ctypes.c_void_p, ctypes.POINTER(ctypes.c_int), ctypes.POINTER(ctypes.c_int)]
_X11.XGetKeyboardMapping.restype = ctypes.POINTER(ctypes.c_ulong)
_X11.XGetKeyboardMapping.argtypes = [ctypes.c_void_p, ctypes.c_ubyte, ctypes.c_int, ctypes.POINTER(ctypes.c_int)]
_X11.XChangeKeyboardMapping.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.POINTER(ctypes.c_ulong), ctypes.c_int]
_X11.XSync.argtypes = [ctypes.c_void_p, ctypes.c_int]
_X11.XFree.argtypes = [ctypes.c_void_p]

UNICODE = 0x1000000      # a keysym from here on is a character by its number; the usual keyboard of the display has none, so a key that holds one is a key given here


def _keys(display: int) -> dict[int, set[int]]:
    """What each key of the display means: its keysyms without the empty ones."""
    low, high, width = ctypes.c_int(), ctypes.c_int(), ctypes.c_int()
    _X11.XDisplayKeycodes(display, ctypes.byref(low), ctypes.byref(high))
    count = high.value - low.value + 1
    table = _X11.XGetKeyboardMapping(display, low.value, count, ctypes.byref(width))
    try:
        return {low.value + n: {table[n * width.value + i] for i in range(width.value)} - {0} for n in range(count)}
    finally:
        _X11.XFree(table)


def give_keys(env: dict[str, str], text: str) -> None:
    """Gives each character of `text` that is outside ASCII a key of its own. A key given for an earlier text is given again only when no unused key is left."""
    wanted = {UNICODE | ord(c) for c in text if ord(c) > 0x7E}
    if not wanted:
        return
    display = _X11.XOpenDisplay(env["DISPLAY"].encode())
    if not display:
        raise RuntimeError(f"the display {env['DISPLAY']} cannot be opened")
    try:
        keys = _keys(display)
        given = {code: held for code, held in keys.items() if held and min(held) >= UNICODE}
        missing = sorted(wanted - set().union(*given.values()))
        free = [code for code, held in keys.items() if not held] + [code for code, held in given.items() if not held & wanted]
        if len(missing) > len(free):
            raise ValueError(f"{len(missing)} characters need a key and the display has {len(free)} to give: type the text in parts")
        for code, keysym in zip(free, missing):
            _X11.XChangeKeyboardMapping(display, code, 2, (ctypes.c_ulong * 2)(keysym, keysym), 1)
        _X11.XSync(display, 0)
    finally:
        _X11.XCloseDisplay(display)


def type_text(env: dict[str, str], text: str, delay_ms: int) -> None:
    give_keys(env, text)
    subprocess.run(["xdotool", "type", "--delay", str(delay_ms), text], env=env, check=True)

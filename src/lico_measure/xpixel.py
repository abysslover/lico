"""Read pixels from an X server's root window through libX11 (ctypes).

This observes what the server shows, independently of any client's own report.
"""

from __future__ import annotations

import ctypes
import ctypes.util

_X11 = ctypes.CDLL(ctypes.util.find_library("X11") or "libX11.so.6")
_X11.XOpenDisplay.restype = ctypes.c_void_p
_X11.XOpenDisplay.argtypes = [ctypes.c_char_p]
_X11.XDefaultScreen.restype = ctypes.c_int
_X11.XDefaultScreen.argtypes = [ctypes.c_void_p]
_X11.XDisplayWidth.restype = ctypes.c_int
_X11.XDisplayWidth.argtypes = [ctypes.c_void_p, ctypes.c_int]
_X11.XDisplayHeight.restype = ctypes.c_int
_X11.XDisplayHeight.argtypes = [ctypes.c_void_p, ctypes.c_int]
_X11.XDefaultRootWindow.restype = ctypes.c_ulong
_X11.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
_X11.XGetImage.restype = ctypes.c_void_p
_X11.XGetImage.argtypes = [
    ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_int,
    ctypes.c_uint, ctypes.c_uint, ctypes.c_ulong, ctypes.c_int,
]
_X11.XGetPixel.restype = ctypes.c_ulong
_X11.XGetPixel.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int]
_X11.XDestroyImage.argtypes = [ctypes.c_void_p]
_X11.XCloseDisplay.argtypes = [ctypes.c_void_p]
_X11.XInternAtom.restype = ctypes.c_ulong
_X11.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
_X11.XGetSelectionOwner.restype = ctypes.c_ulong
_X11.XGetSelectionOwner.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
_X11.XSetSelectionOwner.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_ulong, ctypes.c_ulong]
_X11.XCreateSimpleWindow.restype = ctypes.c_ulong
_X11.XCreateSimpleWindow.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_int, ctypes.c_uint, ctypes.c_uint,
                                     ctypes.c_uint, ctypes.c_ulong, ctypes.c_ulong]
_X11.XDestroyWindow.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
_X11.XQueryTree.restype = ctypes.c_int
_X11.XQueryTree.argtypes = [
    ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(ctypes.c_ulong), ctypes.POINTER(ctypes.c_ulong),
    ctypes.POINTER(ctypes.POINTER(ctypes.c_ulong)), ctypes.POINTER(ctypes.c_uint),
]
_X11.XKillClient.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
_X11.XListProperties.restype = ctypes.POINTER(ctypes.c_ulong)
_X11.XListProperties.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(ctypes.c_int)]
_X11.XDeleteProperty.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_ulong]
_X11.XSetInputFocus.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_ulong]
_X11.XWarpPointer.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_ulong, ctypes.c_int, ctypes.c_int, ctypes.c_uint, ctypes.c_uint, ctypes.c_int, ctypes.c_int]
_X11.XClearWindow.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
_X11.XConvertSelection.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_ulong, ctypes.c_ulong, ctypes.c_ulong, ctypes.c_ulong]
_X11.XFlush.argtypes = [ctypes.c_void_p]
_X11.XSync.argtypes = [ctypes.c_void_p, ctypes.c_int]
_X11.XPending.argtypes = [ctypes.c_void_p]
_X11.XNextEvent.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
_X11.XGetWindowProperty.argtypes = [
    ctypes.c_void_p, ctypes.c_ulong, ctypes.c_ulong, ctypes.c_long, ctypes.c_long, ctypes.c_int, ctypes.c_ulong,
    ctypes.POINTER(ctypes.c_ulong), ctypes.POINTER(ctypes.c_int), ctypes.POINTER(ctypes.c_ulong), ctypes.POINTER(ctypes.c_ulong),
    ctypes.POINTER(ctypes.POINTER(ctypes.c_ubyte)),
]
_X11.XFree.argtypes = [ctypes.c_void_p]
_SELECTION_NOTIFY = 31
_ALL_PLANES = 0xFFFFFFFFFFFFFFFF
_ZPIXMAP = 2
_POINTER_ROOT = 1
_REVERT_TO_POINTER_ROOT = 1

# Exact ITU-R BT.709 coefficients matching ImageMagick `gray:-` (13933/65536, 46871/65536, 4732/65536).
_GRAY_R = [13933 * i + 32768 for i in range(256)]
_GRAY_G = [46871 * i for i in range(256)]
_GRAY_B = [4732 * i for i in range(256)]


class _XImage(ctypes.Structure):
    _fields_ = [
        ("width", ctypes.c_int),
        ("height", ctypes.c_int),
        ("xoffset", ctypes.c_int),
        ("format", ctypes.c_int),
        ("data", ctypes.c_void_p),
        ("byte_order", ctypes.c_int),
        ("bitmap_unit", ctypes.c_int),
        ("bitmap_bit_order", ctypes.c_int),
        ("bitmap_pad", ctypes.c_int),
        ("depth", ctypes.c_int),
        ("bytes_per_line", ctypes.c_int),
        ("bits_per_pixel", ctypes.c_int),
        ("red_mask", ctypes.c_ulong),
        ("green_mask", ctypes.c_ulong),
        ("blue_mask", ctypes.c_ulong),
    ]


class PixelReader:
    def __init__(self, display: str) -> None:
        self._display = _X11.XOpenDisplay(display.encode())
        if not self._display:
            raise RuntimeError(f"cannot open display {display}")
        self._screen = _X11.XDefaultScreen(self._display)
        self._root = _X11.XDefaultRootWindow(self._display)

    def root_gray(self) -> tuple[bytes, int, int]:
        """8-bit ITU-R BT.709 grayscale of the whole root window, row-major top-to-bottom."""
        width = _X11.XDisplayWidth(self._display, self._screen)
        height = _X11.XDisplayHeight(self._display, self._screen)
        image = _X11.XGetImage(self._display, self._root, 0, 0, width, height, _ALL_PLANES, _ZPIXMAP)
        if not image:
            raise RuntimeError("XGetImage failed")
        try:
            img = _XImage.from_address(image)
            if (img.bits_per_pixel == 32 and img.byte_order == 0
                    and img.red_mask == 0xFF0000 and img.green_mask == 0x00FF00 and img.blue_mask == 0x0000FF):
                stride = img.bytes_per_line
                raw = ctypes.string_at(img.data, stride * height)
                if stride == width * 4:
                    out = bytes((_GRAY_R[r] + _GRAY_G[g] + _GRAY_B[b]) >> 16 for b, g, r in zip(raw[0::4], raw[1::4], raw[2::4]))
                else:
                    buf = bytearray(width * height)
                    for y in range(height):
                        row = raw[y * stride : y * stride + width * 4]
                        buf[y * width : (y + 1) * width] = (
                            (_GRAY_R[r] + _GRAY_G[g] + _GRAY_B[b]) >> 16 for b, g, r in zip(row[0::4], row[1::4], row[2::4])
                        )
                    out = bytes(buf)
                return out, width, height
            rm, gm, bm = img.red_mask, img.green_mask, img.blue_mask
            rs, gs, bs = (rm & -rm).bit_length() - 1, (gm & -gm).bit_length() - 1, (bm & -bm).bit_length() - 1
            buf = bytearray(width * height)
            for y in range(height):
                base = y * width
                for x in range(width):
                    px = _X11.XGetPixel(image, x, y)
                    buf[base + x] = (_GRAY_R[(px & rm) >> rs] + _GRAY_G[(px & gm) >> gs] + _GRAY_B[(px & bm) >> bs]) >> 16
            return bytes(buf), width, height
        finally:
            _X11.XDestroyImage(image)

    def pixel(self, x: int, y: int) -> int:
        """The 0xRRGGBB value currently shown at (x, y) on the root window."""
        image = _X11.XGetImage(self._display, self._root, x, y, 1, 1, _ALL_PLANES, _ZPIXMAP)
        if not image:
            raise RuntimeError("XGetImage failed")
        try:
            return int(_X11.XGetPixel(image, 0, 0)) & 0xFFFFFF
        finally:
            _X11.XDestroyImage(image)

    def selection_owner(self, name: str) -> int:
        """The window that owns a selection such as CLIPBOARD or PRIMARY (0: nobody)."""
        return int(_X11.XGetSelectionOwner(self._display, _X11.XInternAtom(self._display, name.encode(), 0)))

    def selection_text(self, name: str, timeout: float = 3.0) -> str | None:
        """The text a selection owner hands out as UTF8_STRING, asked for the way any client asks (None: nobody answers)."""
        import time

        display = self._display
        window = _X11.XCreateSimpleWindow(display, self._root, 0, 0, 1, 1, 0, 0, 0)
        selection = _X11.XInternAtom(display, name.encode(), 0)
        target = _X11.XInternAtom(display, b"UTF8_STRING", 0)
        prop = _X11.XInternAtom(display, b"LICO_SELECTION_PROBE", 0)
        try:
            _X11.XConvertSelection(display, selection, target, prop, window, 0)
            _X11.XFlush(display)
            event = ctypes.create_string_buffer(256)
            deadline = time.monotonic() + timeout
            while time.monotonic() < deadline:
                if not _X11.XPending(display):
                    time.sleep(0.02)
                    continue
                _X11.XNextEvent(display, event)
                if ctypes.c_int.from_buffer(event).value != _SELECTION_NOTIFY:
                    continue
                # XSelectionEvent: type, serial, send_event, display, requestor, selection, target, property, time
                answered = ctypes.c_ulong.from_buffer(event, 56).value
                if not answered:
                    return None
                actual, fmt, count, rest = ctypes.c_ulong(), ctypes.c_int(), ctypes.c_ulong(), ctypes.c_ulong()
                data = ctypes.POINTER(ctypes.c_ubyte)()
                _X11.XGetWindowProperty(display, window, prop, 0, 1 << 20, 1, 0, ctypes.byref(actual), ctypes.byref(fmt), ctypes.byref(count),
                                        ctypes.byref(rest), ctypes.byref(data))
                if not data:
                    return None
                try:
                    return bytes(data[: count.value * (fmt.value // 8)]).decode("utf-8", errors="replace")
                finally:
                    _X11.XFree(data)
            return None
        finally:
            _X11.XDestroyWindow(display, window)

    def close(self) -> None:
        if self._display:
            _X11.XCloseDisplay(self._display)
            self._display = None


def cleanup_display(display: str) -> None:
    """Kill lingering clients/windows, clear selections and root properties, and reset focus on a pooled Xvfb."""
    d = _X11.XOpenDisplay(display.encode())
    if not d:
        raise RuntimeError(f"cannot open display {display}")
    try:
        root = _X11.XDefaultRootWindow(d)
        root_ret, parent_ret = ctypes.c_ulong(), ctypes.c_ulong()
        children = ctypes.POINTER(ctypes.c_ulong)()
        n_children = ctypes.c_uint()
        if _X11.XQueryTree(d, root, ctypes.byref(root_ret), ctypes.byref(parent_ret), ctypes.byref(children), ctypes.byref(n_children)):
            try:
                for i in range(n_children.value):
                    _X11.XKillClient(d, children[i])
            finally:
                if children:
                    _X11.XFree(children)
        for name in (b"CLIPBOARD", b"PRIMARY"):
            atom = _X11.XInternAtom(d, name, 1)
            if atom and _X11.XGetSelectionOwner(d, atom):
                _X11.XSetSelectionOwner(d, atom, 0, 0)
        n_props = ctypes.c_int()
        props = _X11.XListProperties(d, root, ctypes.byref(n_props))
        if props:
            try:
                for i in range(n_props.value):
                    _X11.XDeleteProperty(d, root, props[i])
            finally:
                _X11.XFree(props)
        _X11.XSetInputFocus(d, _POINTER_ROOT, _REVERT_TO_POINTER_ROOT, 0)
        _X11.XWarpPointer(d, 0, root, 0, 0, 0, 0, 0, 0)
        _X11.XClearWindow(d, root)
        _X11.XSync(d, 1)
    finally:
        _X11.XCloseDisplay(d)

//! The window's maximized state (`M14-P02`): asking for it at the first start in the way a window manager is bound to read it. On X11 a window that is not mapped yet states what it wants in the
//! `_NET_WM_STATE` property (the standard's way: a window manager reads it when it takes the window); the client message that winit sends right after the map can arrive before the window manager has
//! taken the window and is then lost (the owner's mutter dropped it: no maximized bit, the size as requested). So the window is created hidden, the property is set, and only then is it shown.
//! Afterwards the title bar of the window manager is what makes the window smaller or larger (`M33-P61`: the icon of the menu row that did it too is gone).

use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::Window;

/// The number of the window on an X11 display; none on any other.
pub(super) fn x11_id(window: &Window) -> Option<u32> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(h) => Some(h.window as u32),
        RawWindowHandle::Xcb(h) => Some(h.window.get()),
        _ => None,
    }
}

/// Sets `_NET_WM_STATE` = maximized (both atoms) on a window that is not mapped yet. True when it was set (X11 only: on Wayland the request of the window attributes stands).
pub(super) fn set_initial_maximized(window: &Window) -> bool {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, PropMode};
    use x11rb::wrapper::ConnectionExt as _;
    let Some(id) = x11_id(window) else { return false };
    let Ok((conn, _)) = x11rb::connect(None) else { return false };
    let atom = |name: &[u8]| conn.intern_atom(false, name).ok()?.reply().ok().map(|r| r.atom);
    let (Some(state), Some(vert), Some(horz)) = (atom(b"_NET_WM_STATE"), atom(b"_NET_WM_STATE_MAXIMIZED_VERT"), atom(b"_NET_WM_STATE_MAXIMIZED_HORZ")) else { return false };
    let sent = conn.change_property32(PropMode::REPLACE, id, state, AtomEnum::ATOM, &[vert, horz]).is_ok() && conn.flush().is_ok();
    // a round trip: the server has the property before this returns, and so before the window is shown on the other connection (requests of two connections have no order)
    sent && conn.get_input_focus().ok().and_then(|c| c.reply().ok()).is_some()
}

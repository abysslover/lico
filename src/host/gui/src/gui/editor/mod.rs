//! Thin `App` wiring for `lico-gui-editor`.

mod app;

pub(crate) use lico_gui_editor::{hidden, wide, Move, Parked, Prompt, MAX_ROWS, MAX_TEXT, PASTE_FETCH};
use lico_gui_editor::PictureStore;

use super::picture::Pictures;

pub(crate) type Editor = lico_gui_editor::Editor<Pictures>;

impl PictureStore for Pictures {
    fn forget(&mut self, session: &str) {
        Pictures::forget(self, session);
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/host/gui/unit/gui/editor/read_only_tests.rs"]
mod read_only_tests;

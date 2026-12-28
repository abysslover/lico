//! The program that opens an address in the browser of the person, as a script that notes what it was asked to open.

use crate::Ground;

impl Ground {
    /// The windows opened from here on find a stand-in of `xdg-open` first on their `PATH`.
    #[track_caller]
    pub fn notes_what_is_opened(&self) {
        let folder = self.folder.folder("opener");
        lico_testkit::stand_in(&folder.join("xdg-open"), "#!/bin/sh\necho \"$1\" >> \"$XDG_CALLS\"\n");
        self.path_first(&folder).set("XDG_CALLS", self.folder.join("opened"));
    }

    /// The addresses that were to be opened, in their order.
    pub fn opened(&self) -> Vec<String> {
        std::fs::read_to_string(self.folder.join("opened")).unwrap_or_default().lines().map(str::to_string).collect()
    }
}

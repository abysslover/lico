//! Other programs that own the clipboard or the marked text of a display.

use crate::{wait_for, wait_until, Display, Folder, Proc};
use std::process::{Command, Stdio};

/// The programs that own a selection of a display, one for each; they end with this value.
pub struct Owners<'a> {
    display: &'a Display,
    made: Vec<Owner>,
}

struct Owner {
    program: Proc,
    /// The selection, as X names it.
    of: String,
    window: u32,
    _data: Folder,
}

impl<'a> Owners<'a> {
    pub fn new(display: &'a Display) -> Self {
        Owners { display, made: Vec::new() }
    }

    /// A program owns `selection` (`clipboard`, `primary`) with this data, as text or as `target`, and answers: its process.
    #[track_caller]
    pub fn own(&mut self, data: &[u8], selection: &str, target: Option<&str>) -> i32 {
        let name = selection.to_ascii_uppercase();
        self.end(|one| one.of == name);
        let before = self.display.selection_owner(&name); // the window may own it itself
        let folder = Folder::new();
        std::fs::write(folder.join("data"), data).unwrap();
        let mut command = Command::new("xclip");
        command.args(["-quiet", "-selection", selection]).args(target.into_iter().flat_map(|target| ["-t", target])).arg("-i").arg(folder.join("data"));
        command.env_clear().env("DISPLAY", &self.display.name).env("PATH", std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into()));
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let program = Proc::start(command);
        let pid = program.pid();
        let window = wait_for(|| Some(self.display.selection_owner(&name)).filter(|owner| ![0, before].contains(owner)));
        wait_until(|| self.display.selection(&name, "TARGETS").is_some());
        self.made.push(Owner { program, of: name, window, _data: folder });
        pid
    }

    #[track_caller]
    pub fn png(&mut self, data: &[u8]) {
        self.own(data, "clipboard", Some("image/png"));
    }

    /// Nobody owns anything any more.
    #[track_caller]
    pub fn nothing(&mut self) {
        self.end(|_| true);
    }

    /// The next owner may get the number of the last one, so each is gone from the display before this returns.
    #[track_caller]
    fn end(&mut self, which: impl Fn(&Owner) -> bool) {
        let (ended, kept) = std::mem::take(&mut self.made).into_iter().partition(which);
        self.made = kept;
        for one in Vec::<Owner>::from(ended) {
            drop(one.program);
            wait_until(|| self.display.selection_owner(&one.of) != one.window);
        }
    }
}

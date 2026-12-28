//! The browser tabs and the terminal tabs of the window.

use serde_json::{json, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::Duration;

use crate::{build, centre, wait_upto, Ground, Window};

impl Ground {
    /// Writes the setting file of the browser.
    #[track_caller]
    pub fn browser_setting(&self, setting: Value) {
        let at = self.state().join("browser.json");
        std::fs::create_dir_all(self.state()).unwrap();
        std::fs::write(&at, setting.to_string()).unwrap();
        std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    /// The browser tabs of this desk run the stand-in of the engine (`lico-fake-engine`): no real site and no real name is looked up. The folder it lies in.
    #[track_caller]
    pub fn fake_engine(&self) -> PathBuf {
        let folder = self.folder.join("home/engine");
        crate::seeds::private_folder(&folder);
        lico_testkit::copied(&build().join("lico-fake-engine"), &folder.join("moli"));
        std::fs::set_permissions(folder.join("moli"), std::fs::Permissions::from_mode(0o700)).unwrap(); // the host starts no engine that others may write
        self.browser_setting(json!({"engine_dir": folder}));
        folder
    }

    /// What reached the stand-in of the engine: each method with its parameters, in their order.
    pub fn engine_input(&self) -> Vec<(String, Value)> {
        let mut runs: Vec<PathBuf> = std::fs::read_dir(self.state().join("browser")).into_iter().flatten().flatten().map(|e| e.path()).collect();
        runs.retain(|run| run.file_name().is_some_and(|name| name.to_string_lossy().starts_with("scratch-")));
        runs.sort();
        let text: String = runs.iter().filter_map(|run| std::fs::read_to_string(run.join("input.log")).ok()).collect();
        text.lines()
            .map(|line| {
                let mut words = line.splitn(3, ' ').skip(1);
                (words.next().unwrap().to_string(), serde_json::from_str(words.next().unwrap()).unwrap())
            })
            .collect()
    }

    /// The terminals of this desk run `/bin/sh` with the prompt `lico$ `.
    #[track_caller]
    pub fn plain_shell(&self) {
        let start = self.folder.join("shell_start");
        std::fs::write(&start, "PS1='lico$ '\nPS2='> '\n").unwrap();
        self.set("SHELL", "/bin/sh").set("ENV", start);
    }
}

impl Window {
    /// The place of a button of the toolbar, once it is drawn.
    #[track_caller]
    pub fn tool_button(&self, id: &str) -> (f64, f64) {
        let place = |u: &Value| u["toolbar"]["buttons"].as_array()?.iter().find(|b| b["id"] == id && b["rect"].is_array()).map(|b| b["rect"].clone());
        centre(&self.when(|u| if u["toolbar"]["shown"] == true { place(u) } else { None }))
    }

    pub fn browser(&self) -> Value {
        self.ui()["browser"].take()
    }

    /// Opens an empty browser tab and returns when its address can be typed; `local` is the kind that reaches this machine only and keeps no history.
    #[track_caller]
    pub fn new_browser_tab(&self, local: bool) {
        if local {
            self.menu_click(crate::menus::MORE, "New local browser tab");
        } else {
            self.click(self.tool_button("new_browser"));
        }
        self.until(|u| !u["browser"]["prompt"].is_null() && u["browser"]["shown"] == true);
    }

    /// Opens `address` in a new browser tab: the id of the tab.
    #[track_caller]
    pub fn open_page(&self, address: &str, local: bool) -> String {
        self.new_browser_tab(local);
        self.type_text(address);
        self.key("Return");
        self.when(|u| u["browser"]["active"].as_str().map(str::to_string))
    }

    pub fn terminal(&self) -> Value {
        self.ui()["terminal"].take()
    }

    /// The text the terminal in front shows.
    pub fn terminal_text(&self) -> String {
        self.terminal()["lines"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join("\n")
    }

    /// Opens a terminal with the button of the toolbar, and returns what the window says of it when it is shown.
    #[track_caller]
    pub fn open_terminal(&self) -> Value {
        self.send("load");
        self.click(self.tool_button("new_terminal"));
        let shown = |u: &Value| u["panel"].is_null() && u["terminal"]["shown"] == true && u["terminal"]["tabs"].as_array().is_some_and(|tabs| !tabs.is_empty());
        self.when(|u| shown(u).then(|| u["terminal"].clone()))
    }

    /// The same, once the shell of `plain_shell` has said that it is ready.
    #[track_caller]
    pub fn open_shell(&self) -> Value {
        self.open_terminal();
        self.when(|u| Some(u["terminal"].clone()).filter(|t| t["shown"] == true && t["lines"].to_string().contains("lico$")))
    }

    /// Types a command line and waits until the terminal says `expect`, which must not stand in the line itself: that is on the screen before its answer. The text on the screen.
    #[track_caller]
    pub fn run_in_terminal(&self, line: &str, expect: &str) -> String {
        assert!(!format!("{line}\n").contains(expect), "the command line itself would be taken for its answer");
        self.type_text(line);
        self.key("Return");
        wait_upto(Duration::from_secs(10), || Some(self.terminal_text()).filter(|text| text.contains(expect)))
    }

    /// The middle of a cell of the grid of the terminal.
    #[track_caller]
    pub fn cell(&self, row: usize, column: usize) -> (f64, f64) {
        let terminal = self.terminal();
        let number = |value: &Value| value.as_f64().unwrap_or_else(|| panic!("no terminal is shown: {terminal}"));
        let (rect, cell) = (&terminal["rect"], &terminal["cell"]);
        (number(&rect[0]) + (column as f64 + 0.5) * number(&cell[0]), number(&rect[1]) + (row as f64 + 0.5) * number(&cell[1]))
    }
}

impl Ground {
    /// Puts text on the clipboard of the display, as another program does.
    #[track_caller]
    pub fn put_on_clipboard(&self, text: &str) {
        self.put_on("CLIPBOARD", text);
    }

    /// Puts text on a selection (`CLIPBOARD`, `PRIMARY`) as another program does, and returns when that program holds it.
    #[track_caller]
    pub fn put_on(&self, selection: &str, text: &str) {
        use std::io::Write;
        let before = self.display.selection_owner(selection);
        let mut command = std::process::Command::new("xclip");
        command.args(["-selection", &selection.to_ascii_lowercase()]).env_clear().envs(self.environment()).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::null());
        let mut child = command.spawn().expect("xclip is installed");
        child.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
        assert!(child.wait().unwrap().success());
        // what is left of it in the background may take the selection only after the program itself has ended
        crate::wait_until(|| ![0, before].contains(&self.display.selection_owner(selection)));
    }
}

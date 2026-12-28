//! What a person does in the window with several steps: its menus, its forms, its files.

use serde_json::Value;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::{centre, wait_for, Window};

/// The menus of the bar, by their place.
pub const FILE: usize = 0;
pub const SESSION: usize = 1;
pub const VIEW: usize = 2;
pub const HELP: usize = 3;
pub const MORE: usize = 4;

fn text<'a>(value: &'a Value, name: &str) -> &'a str {
    value[name].as_str().unwrap_or("")
}

impl Window {
    /// Opens the one-page form of a new session and returns its panel.
    #[track_caller]
    pub fn open_form(&self) -> Value {
        self.key("ctrl+shift+o");
        self.when(|u| Some(u["panel"].clone()).filter(|p| p["form"].is_object() && p["form"]["wizard"].is_null()))
    }

    /// The open menu, once every entry of it is drawn.
    pub fn open_menu(&self, which: usize) -> Option<Value> {
        let menu = self.ui()["menu"].clone();
        let items = menu["items"].as_array()?;
        (menu["open"] == which && !items.is_empty() && items.iter().all(|i| i["rect"].is_array())).then_some(menu)
    }

    /// The entry of the open menu whose label fits; its group is opened when it lies in one. `None` when the menu has no such entry.
    #[track_caller]
    pub fn menu_reveal(&self, which: usize, fits: &dyn Fn(&str) -> bool) -> Option<Value> {
        let entry = |menu: &Value| menu["items"].as_array().unwrap().iter().find(|i| i["kind"] == "entry" && fits(text(i, "label"))).cloned();
        let menu = wait_for(|| self.open_menu(which));
        if let Some(found) = entry(&menu) {
            return Some(found);
        }
        let holds = |g: &&Value| g["entries"].as_array().is_some_and(|all| all.iter().any(|l| fits(l.as_str().unwrap_or(""))));
        let group = menu["groups"].as_array()?.iter().find(holds)?["label"].clone();
        let row = menu["items"].as_array()?.iter().find(|i| i["kind"] == "group" && i["label"] == group)?.clone();
        self.click(centre(&row["rect"]));
        Some(wait_for(|| self.open_menu(which).and_then(|menu| entry(&menu))))
    }

    /// Closes the open menu.
    #[track_caller]
    pub fn close_menu(&self) {
        self.key("Escape");
        self.until(|u| u["menu"]["open"].is_null());
    }

    /// Clicks the title of a menu.
    #[track_caller]
    pub fn click_menu_title(&self, which: usize) {
        self.click(centre(&self.ui()["menu"]["titles"][which]["rect"]));
    }

    /// Opens a menu and returns the entry whose label begins with `start`, with the menu left open. An entry that is not there is looked for under `More`.
    #[track_caller]
    pub fn menu_entry(&self, which: usize, start: &str) -> Value {
        for menu in if which == MORE { vec![MORE] } else { vec![which, MORE] } {
            self.click_menu_title(menu);
            if let Some(entry) = self.menu_reveal(menu, &|label| label.starts_with(start)) {
                return entry;
            }
            self.close_menu();
        }
        panic!("no menu entry begins with {start:?}");
    }

    /// Clicks the entry of a menu that begins with `start`, as soon as it can be used.
    #[track_caller]
    pub fn menu_click(&self, which: usize, start: &str) {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            let entry = self.menu_entry(which, start);
            if entry["enabled"] != false {
                return self.click(centre(&entry["rect"]));
            }
            self.close_menu();
            assert!(Instant::now() < end, "the menu entry {start:?} never could be used");
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// The middle of a place of the files window (`back`, `up`, `crumb`, `heading`, `entry`, `ground`; of a file `back`, `shape`, `link`), as it was drawn last.
    #[track_caller]
    pub fn files_spot(&self, what: &str, name: &str) -> (f64, f64) {
        let spot = |u: &Value| u["panel"]["files"]["spots"].as_array()?.iter().find(|s| s["what"] == what && s["name"] == name).map(|s| s["rect"].clone());
        centre(&self.when(spot))
    }

    /// Opens an entry of the files window with two clicks.
    #[track_caller]
    pub fn open_entry(&self, name: &str) {
        self.clicks(self.files_spot("entry", name), 1, 2);
    }

    /// The left side once it has listed `folder`, or any folder.
    #[track_caller]
    pub fn side(&self, folder: Option<&Path>) -> Value {
        self.when(|u| Some(u["sidebar"].clone()).filter(|s| s.is_object() && s["loading"].is_null() && folder.is_none_or(|f| s["cwd"] == f.to_str().unwrap())))
    }

    /// Goes about in Directories: `..` is the line of the folder above, any other name a folder of the list.
    #[track_caller]
    pub fn walk(&self, names: &[&str]) -> Value {
        for name in names {
            let was = self.side(None);
            let rect = match *name {
                ".." => was["parent_rect"].clone(),
                name => self.when(|u| u["sidebar"]["entries"].as_array()?.iter().find(|e| e["name"] == name && e["rect"].is_array()).map(|e| e["rect"].clone())),
            };
            self.click(centre(&rect));
            self.until(|u| u["sidebar"]["loading"].is_null() && u["sidebar"]["cwd"].is_string() && u["sidebar"]["cwd"] != was["cwd"]);
        }
        self.side(None)
    }
}

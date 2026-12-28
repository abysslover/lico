//! The panels of the window (accounts, sign-ins, the form of a new session), the session in front, and rectangles.

use serde_json::Value;

use crate::Window;

fn side(rect: &Value, n: usize) -> f64 {
    rect[n].as_f64().unwrap_or_else(|| panic!("no rectangle: {rect}"))
}

/// The width and the height of a rectangle, in whole points.
#[track_caller]
pub fn size(rect: &Value) -> (i64, i64) {
    ((side(rect, 2) - side(rect, 0)).round() as i64, (side(rect, 3) - side(rect, 1)).round() as i64)
}

/// Whether a rectangle was drawn, and whether it lies in `outer`.
#[track_caller]
pub fn inside(rect: &Value, outer: &Value) -> bool {
    side(rect, 2) > side(rect, 0) && side(rect, 3) > side(rect, 1) && side(rect, 0) >= side(outer, 0) && side(rect, 2) <= side(outer, 2) && side(rect, 1) >= side(outer, 1) && side(rect, 3) <= side(outer, 3)
}

/// The lines of a panel as one text.
pub fn body(panel: &Value) -> String {
    panel["body"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join("\n")
}

/// What `field` says of every one of `list`.
#[track_caller]
pub fn each(list: &Value, field: &str) -> Vec<Value> {
    list.as_array().unwrap_or_else(|| panic!("no list: {list}")).iter().map(|one| one[field].clone()).collect()
}

/// Whether `list` has things and every one of them is drawn.
pub fn all_drawn(list: &Value) -> bool {
    list.as_array().is_some_and(|all| !all.is_empty() && all.iter().all(|one| one["rect"].is_array()))
}

impl Window {
    /// The panel, once `check` holds for it.
    #[track_caller]
    pub fn panel(&self, check: impl Fn(&Value) -> bool) -> Value {
        self.when(|u| Some(u["panel"].clone()).filter(|p| p.is_object() && check(p)))
    }

    /// The panel with this title.
    #[track_caller]
    pub fn titled(&self, title: &str) -> Value {
        self.panel(|p| p["title"] == title)
    }

    /// No panel is open any more; what the window says then.
    #[track_caller]
    pub fn closed(&self) -> Value {
        self.until(|u| u["panel"].is_null())
    }

    /// Clicks the tab of a session: it is the one in front, with no panel over it.
    #[track_caller]
    pub fn to_front(&self, session: &str) -> Value {
        self.click(self.tab_body(session));
        self.until(|u| u["selected"] == session && u["panel"].is_null())
    }
}

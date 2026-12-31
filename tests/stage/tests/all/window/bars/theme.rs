//! M24-P11d in the window: the theme button cycles dark, light, and system; the window is painted in the active look; the host persists the choice for later windows; and `system` probes the
//! desktop via `gsettings` on `PATH`.

use lico_stage::{centre, wait_until, Conn, Desk, Window};
use serde_json::{json, Value};

const FAKE_GSETTINGS: &str = r#"#!/bin/sh
want="$(head -n 1 "$FAKE_DESKTOP" 2>/dev/null)"
case "$3" in
  color-scheme) echo "'$want'" ;;
  gtk-theme) echo "'Adwaita'" ;;
esac
"#;

fn rect(value: &Value) -> [f64; 4] {
    [0, 1, 2, 3].map(|i| value[i].as_f64().unwrap_or_else(|| panic!("no rect: {value}")))
}

fn button(window: &Window, id: &str) -> Value {
    window.ui()["toolbar"]["buttons"].as_array().unwrap().iter().find(|b| b["id"] == id).cloned().unwrap_or_else(|| panic!("no toolbar button {id}"))
}

fn ready(window: &Window) -> Value {
    window.send("load");
    window.until(|x| x["toolbar"]["shown"] == true && x["sidebar"]["shown"] == true && x["toolbar"]["buttons"][0]["rect"].is_array())
}

fn grey_at(window: &Window, at: (f64, f64)) -> u8 {
    window.shot().gray(at.0 as usize, at.1 as usize)
}

fn grey_mean(window: &Window, r: [f64; 4]) -> f64 {
    let shot = window.shot();
    let (mut sum, mut count) = (0u64, 0u64);
    for y in r[1] as usize..r[3] as usize {
        for x in r[0] as usize..r[2] as usize {
            sum += u64::from(shot.gray(x, y));
            count += 1;
        }
    }
    sum as f64 / count as f64
}

fn settings(conn: &mut Conn) -> Value {
    conn.call(json!({"op": "status"}))["settings"].take()
}

fn theme_without_asked(u: &Value) -> Value {
    let mut map = u["theme"].as_object().unwrap().clone();
    map.remove("asked");
    Value::Object(map)
}

fn press_theme(window: &Window, mut then: impl FnMut(&Value) -> bool) -> Value {
    let r = button(window, "theme")["rect"].take();
    window.click(centre(&r));
    window.until(|u| then(u))
}

#[test]
fn the_theme_button_cycles_dark_light_system_paints_the_window_and_the_host_keeps_it() {
    let desk = Desk::new();
    let bin_dir = desk.folder.join("bin");
    std::fs::create_dir_all(&bin_dir).unwrap();
    let fake = bin_dir.join("gsettings");
    lico_testkit::stand_in(&fake, FAKE_GSETTINGS);
    let desktop = desk.folder.join("desktop");
    std::fs::write(&desktop, "prefer-light\n").unwrap();
    desk.path_first(&bin_dir).set("FAKE_DESKTOP", desktop.as_path());
    desk.host(0, &["--log-dir".into(), desk.folder.join("logs").into()]);

    let mut conn = desk.conn();
    let window = desk.open();
    let u = ready(&window);

    let buttons = u["toolbar"]["buttons"].as_array().unwrap();
    let ids: Vec<&str> = buttons.iter().map(|b| b["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["accounts", "new_session", "new_browser", "new_terminal", "dashboard", "ncue", "dcue", "words", "call_tab", "voice", "fold_answers", "chat_verbosity", "theme"]);
    let btn = button(&window, "theme");
    assert!(btn["icon"] == "moon" && btn["label"] == "Theme: dark" && btn["enabled"] == true && btn["active"] == false, "{btn}");
    assert_eq!(theme_without_asked(&u), json!({"choice": "dark", "mode": "dark", "system": "unknown"}));
    assert_eq!(u["theme"]["asked"], 0);

    let browser_r = rect(&button(&window, "new_browser")["rect"]);
    let dashboard_r = rect(&button(&window, "dashboard")["rect"]);
    let theme_r = rect(&btn["rect"]);
    assert!(dashboard_r[2] < theme_r[0] && buttons.last().unwrap()["id"] == "theme", "theme stands apart at the right");
    let side = theme_r[3] - theme_r[1];
    assert!(((browser_r[3] - browser_r[1]) - side).abs() <= 1.0 && ((theme_r[2] - theme_r[0]) - side).abs() <= 1.0, "theme icon is square and same size as others");
    let main = (u["layout"]["list_w"].as_f64().unwrap() + 300.0, 500.0);
    assert!(grey_at(&window, main) < 60, "window starts dark");
    assert!(settings(&mut conn).get("theme").is_none(), "dark is the default: host keeps no theme field");

    // First press: light. Window is pale, ink is dark, host persists "light", and desktop is not probed.
    let u = press_theme(&window, |s| s["theme"]["choice"] == "light");
    assert_eq!(theme_without_asked(&u), json!({"choice": "light", "mode": "light", "system": "unknown"}));
    assert_eq!(u["theme"]["asked"], 0);
    let btn = button(&window, "theme");
    assert!(btn["icon"] == "sun" && btn["label"] == "Theme: light", "{btn}");
    wait_until(|| grey_at(&window, main) > 190);
    let menu0 = rect(&u["menu"]["titles"][0]["rect"]);
    let shot = &window.shot();
    let bar: Vec<u8> = (menu0[1] as usize..menu0[3] as usize).flat_map(|y| (40..300).map(move |x| shot.gray(x, y))).collect();
    assert!(bar.iter().filter(|&&g| g < 110).count() >= 20 && bar.iter().filter(|&&g| g > 190).count() > bar.len() / 2, "dark letters on a pale bar");
    assert_eq!(settings(&mut conn)["theme"], "light");
    let sun_mean = grey_mean(&window, rect(&btn["rect"]));

    // Second press: system, desktop says prefer-light.
    let u = press_theme(&window, |s| s["theme"]["choice"] == "system" && s["theme"]["system"] == "light");
    assert_eq!(theme_without_asked(&u), json!({"choice": "system", "mode": "light", "system": "light"}));
    assert_eq!(u["theme"]["asked"], 1);
    let btn = button(&window, "theme");
    assert!(btn["icon"] == "auto" && btn["label"] == "Theme: system (now light)", "{btn}");
    assert!(grey_at(&window, main) > 190, "light while desktop says light");
    assert_eq!(settings(&mut conn)["theme"], "system");

    // Desktop switches to prefer-dark; cycling dark -> light -> system picks up dark.
    std::fs::write(&desktop, "prefer-dark\n").unwrap();
    press_theme(&window, |s| s["theme"]["choice"] == "dark");
    assert_eq!(button(&window, "theme")["icon"], "moon");
    wait_until(|| grey_at(&window, main) < 60);
    assert!(settings(&mut conn).get("theme").is_none(), "back to dark: field is gone again");
    press_theme(&window, |s| s["theme"]["choice"] == "light");
    let u = press_theme(&window, |s| s["theme"]["choice"] == "system" && s["theme"]["system"] == "dark");
    assert!(u["theme"]["mode"] == "dark" && button(&window, "theme")["label"] == "Theme: system (now dark)", "{u}");
    wait_until(|| grey_at(&window, main) < 60);
    let auto_mean = grey_mean(&window, rect(&button(&window, "theme")["rect"]));
    assert!((auto_mean - sun_mean).abs() > 1e-6, "auto icon differs from sun icon: auto={auto_mean} sun={sun_mean}");

    // Panels stay open across theme clicks and repaint in the active look.
    window.click(window.tool_button("accounts"));
    window.until(|x| x["panel"].is_object());
    press_theme(&window, |s| s["theme"]["choice"] == "dark");
    assert!(window.ui()["panel"].is_object(), "pressing theme does not close Accounts panel");
    press_theme(&window, |s| s["theme"]["choice"] == "light");
    wait_until(|| grey_at(&window, main) > 190);
    assert!(window.ui()["panel"].is_object());
}

#[test]
fn a_window_that_starts_later_takes_the_theme_the_host_keeps() {
    let desk = Desk::new();
    desk.host(0, &["--log-dir".into(), desk.folder.join("logs").into()]);
    let mut conn = desk.conn();
    conn.ok(json!({"op": "settings.set", "theme": "light"}));

    let window = desk.open();
    let u = ready(&window);
    window.until(|x| x["theme"]["choice"] == "light");
    let btn = button(&window, "theme");
    assert!(btn["icon"] == "sun" && btn["label"] == "Theme: light", "{btn}");
    let main = (u["layout"]["list_w"].as_f64().unwrap() + 300.0, 500.0);
    wait_until(|| grey_at(&window, main) > 190);
    assert_ne!(conn.call(json!({"op": "settings.set", "theme": "blue"}))["ok"], 1, "host accepts only dark/light/system");
    assert_eq!(settings(&mut conn)["theme"], "light");
}

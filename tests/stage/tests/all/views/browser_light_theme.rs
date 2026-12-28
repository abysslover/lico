//! M25-P24: the browser tab's address bar follows the window theme. In light theme the field is light with dark text and light buttons; in dark theme it stays dark with light text; and an
//! empty bar's placeholder remains legible in light theme.

use lico_stage::{centre, Desk, Window};
use serde_json::Value;

const ADDRESS: &str = "https://pages.test/start";

fn rect(value: &Value) -> [f64; 4] {
    [0, 1, 2, 3].map(|i| value[i].as_f64().unwrap_or_else(|| panic!("no rect: {value}")))
}

fn choose_theme(window: &Window, word: &str) {
    for _ in 0..3 {
        if window.ui()["theme"]["choice"] == word {
            break;
        }
        window.click(window.tool_button("theme"));
        window.until(|u| u["theme"]["choice"].as_str().is_some_and(|s| !s.is_empty()));
    }
    window.until(|u| u["theme"]["choice"] == word && u["theme"]["mode"] == word);
}

fn grays(window: &Window, r: [f64; 4]) -> Vec<u8> {
    let shot = &window.shot();
    let [x0, y0, x1, y1] = r.map(|v| v.round() as usize);
    (y0..y1).flat_map(|y| (x0..x1).map(move |x| shot.gray(x, y))).collect()
}

fn median(values: &[u8]) -> u8 {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    sorted[sorted.len() / 2]
}

fn open_page(window: &Window) -> Value {
    window.click(window.tool_button("new_browser"));
    window.until(|u| u["browser"]["shown"] == true && u["browser"]["prompt"] == false && u["browser"]["bar"].is_object());
    window.type_text(ADDRESS);
    window.key("Return");
    window.when(|u| Some(&u["browser"]["bar"]).filter(|b| b["text"] == "pages.test/start" && b["focus"] == false).cloned())
}

fn measure(window: &Window, bar: &Value) -> (u8, u8, usize, u8) {
    window.point((700.0, 500.0)); // move pointer off toolbar so no hover tooltip covers the address bar
    let field = rect(&bar["field"]);
    let back = rect(&bar["back"]);
    let inside = [field[0] + 3.0, field[1] + 3.0, field[2] - 3.0, field[3] - 3.0];
    let g = grays(window, inside);
    let ground = median(&g);
    let ink = *g.iter().max_by_key(|&&v| v.abs_diff(ground)).unwrap();
    let ink_px = g.iter().filter(|&&v| v.abs_diff(ground) > 40).count();
    let button = median(&grays(window, back));
    (ground, ink, ink_px, button)
}

#[test]
fn the_address_bar_is_light_with_dark_text_in_the_light_theme_and_unchanged_in_the_dark_one() {
    let desk = Desk::new();
    desk.fake_engine();
    desk.host(0, &[]);
    let window = desk.open();

    let bar = open_page(&window);
    let (dark_ground, dark_ink, dark_px, _) = measure(&window, &bar);
    assert!(dark_ground < 60 && i16::from(dark_ink) > i16::from(dark_ground) + 80 && dark_px > 40, "dark look: ground={dark_ground} ink={dark_ink} px={dark_px}");

    choose_theme(&window, "light");
    let bar = window.when(|u| Some(&u["browser"]["bar"]).filter(|b| b.is_object()).cloned());
    let (light_ground, light_ink, light_px, light_btn) = measure(&window, &bar);
    assert!(light_ground > 190, "light field ground: {light_ground}");
    assert!(i16::from(light_ink) < i16::from(light_ground) - 80 && light_px > 40, "dark text on light field: ink={light_ink} ground={light_ground} px={light_px}");
    assert!(light_btn > 190, "light bar buttons: {light_btn}");

    // Focused field (full address + caret): still light with dark text (clear select-all so we measure text ink, not selection fill).
    window.click(centre(&bar["field"]));
    let focused_bar = window.when(|u| Some(&u["browser"]["bar"]).filter(|b| b["focus"] == true).cloned());
    window.key("Right");
    let (foc_ground, foc_ink, foc_px, _) = measure(&window, &focused_bar);
    assert!(foc_ground > 190 && i16::from(foc_ink) < i16::from(foc_ground) - 80 && foc_px > 40, "focused light field: ground={foc_ground} ink={foc_ink} px={foc_px}");

    choose_theme(&window, "dark");
    let (back_ground, _, _, _) = measure(&window, &window.browser()["bar"]);
    assert!(back_ground < 60, "back to dark: ground={back_ground}");
}

#[test]
fn an_empty_bar_says_what_it_is_for_in_a_colour_that_can_be_read_in_the_light_theme() {
    let desk = Desk::new();
    desk.fake_engine();
    desk.host(0, &[]);
    let window = desk.open();

    choose_theme(&window, "light");
    window.click(window.tool_button("new_browser"));
    let bar = window.when(|u| Some(&u["browser"]["bar"]).filter(|b| u["browser"]["shown"] == true && u["browser"]["prompt"] == false && b.is_object()).cloned());
    window.point((700.0, 500.0)); // move pointer off new_browser so no hover tooltip covers the placeholder
    let field = rect(&bar["field"]);
    // Placeholder text sits to the right of the caret at the start of the field.
    let words = grays(&window, [field[0] + 40.0, field[1] + 4.0, field[0] + 200.0, field[3] - 4.0]);
    let ground = median(&words);
    let darkest = *words.iter().min().unwrap();
    assert!(ground > 190, "empty field is light: {ground}");
    assert!(i16::from(darkest) < i16::from(ground) - 40, "placeholder text is visible: darkest={darkest} ground={ground}");
}

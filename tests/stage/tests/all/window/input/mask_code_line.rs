//! The sign-in code line is masked as stars (at most 64), absent from dumps, and painted with identical ink regardless of character widths.

use lico_stage::accounts::{account, login_args};
use lico_stage::{host, Desk, Folder, Host, Programs, Start, Window};
use std::time::Duration;

const CANARY: &str = "CANARYCODE9";
const URL: &str = "https://login.example.invalid/authorize?state=CANARYURLSTATE7";

fn panel_host(folder: &Folder) -> Host {
    let codex = Programs::new().with(folder, "codex", &[]).args(folder);
    host(folder, Start::default().args(codex).args(login_args(&["login", "code"])))
}

fn sign_in_panel(client: &Window) {
    client.key("ctrl+a");
    client.until(|u| u["panel"]["title"] == "Accounts");
    client.key("1");
    client.until(|u| u["panel"]["body"].as_array().is_some_and(|b| b.iter().any(|l| l == "S  sign in")));
    client.key("s");
}

/// Wait for the frame after the last edit to settle, then count light pixels in the main area (`TEXT_X..width`).
fn settled_ink(client: &Window) -> usize {
    client.quiet(Duration::from_millis(250));
    client.ink()
}

#[test]
fn the_sign_in_code_is_drawn_as_stars_and_is_in_no_dump_notice_or_output() {
    let folder = Folder::new();
    let host = panel_host(&folder);
    account(&mut host.conn(), "codex", "Work");

    let fake = folder.folder("fakebin");
    let script = fake.join("xdg-open");
    lico_testkit::stand_in(&script, "#!/bin/sh\nexit 0\n");

    let desk = Desk::beside(&host);
    desk.path_first(&fake);
    let client = desk.candidate(&["--ui"]);
    client.until(|u| u["frame"]["frames"].as_u64() >= Some(1));
    client.focus();
    client.quiet(Duration::from_millis(50));

    sign_in_panel(&client);
    client.until(|u| {
        u["panel"]["text_entry"] == true
            && u["panel"]["body"].as_array().is_some_and(|b| b.iter().any(|l| l == URL))
    });
    let empty = settled_ink(&client);

    desk.put_on_clipboard(CANARY);
    client.key("ctrl+v");
    let state = client.until(|u| u["panel"]["input_len"] == CANARY.len());
    assert!(state["panel"]["input"] == "*".repeat(CANARY.len()) && !state.to_string().contains(CANARY), "model holds stars, not the code: {state}");
    let pasted = settled_ink(&client);

    client.key("ctrl+u");
    client.until(|u| u["panel"]["input_len"] == 0);
    client.type_text(&"W".repeat(CANARY.len())); // widest ASCII letter: unmasked glyphs would change the ink count
    client.until(|u| u["panel"]["input_len"] == CANARY.len());
    let typed = settled_ink(&client);
    assert!(typed == pasted && pasted > empty, "same pixels as eleven characters of anything else: empty={empty} pasted={pasted} typed={typed}");

    client.key("ctrl+u");
    client.until(|u| u["panel"]["input_len"] == 0);
    desk.put_on_clipboard(&"S".repeat(80));
    client.key("ctrl+v");
    let state = client.until(|u| u["panel"]["input_len"] == 80);
    assert_eq!(state["panel"]["input"], "*".repeat(64), "at most 64 stars are drawn");
}

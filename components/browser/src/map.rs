//! The pure mappings between the tab model and the engine's protocol: what an effect of the model becomes as a call, what an event of the engine becomes for the model, the
//! honest user-agent, the base64 of a frame, and where a refusal the fetch guard saw is shown.

use lico_browser_view::{Button as VButton, Effect, EngineEvent, KeyKind as VKey, MouseKind as VMouse};
use lico_cdp::{cmd, method, Button, Event, ImageFormat, KeyKind, MouseKind};
use serde_json::{json, Value};
use std::time::Duration;

/// The user-agent a page is told: Lico and the engine with its version, claiming no Chrome version (mail 147 item 5). `engine` is the pinned release's number, or `unpinned`.
pub fn user_agent(lico_version: &str, engine: &str) -> String {
    format!("Mozilla/5.0 (X11; Linux x86_64) Lico/{lico_version} Moli/{engine}")
}

/// The most of the discovery page's answer that is read.
pub const DISCOVERY_MAX: usize = 16 << 10;

/// The path of the engine's browser socket from the answer of its discovery page (`GET /json/version`): a whole HTTP response whose status is 200 and whose JSON body (sent whole or in one
/// chunk) holds `webSocketDebuggerUrl` as `ws://HOST/devtools/browser/ID`, ID being letters, digits and hyphens. Only the path is taken: the host connects to the loopback port it told
/// the engine to bind, whatever host the page names. Anything else is `None`.
pub fn socket_path(response: &str) -> Option<String> {
    let (head, body) = response.split_once("\r\n\r\n")?;
    if !(head.starts_with("HTTP/1.1 200") || head.starts_with("HTTP/1.0 200")) {
        return None;
    }
    let (open, close) = (body.find('{')?, body.rfind('}')?);
    let v: Value = serde_json::from_str(body.get(open..=close)?).ok()?;
    let rest = v.get("webSocketDebuggerUrl")?.as_str()?.strip_prefix("ws://")?;
    let path = &rest[rest.find('/')?..];
    let id = path.strip_prefix("/devtools/browser/")?;
    (!id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')).then(|| path.to_string())
}

pub struct Wire {
    pub method: &'static str,
    pub params: Value,
    pub timeout: Duration,
}

const SHORT: Duration = Duration::from_secs(5);
/// The quality of the frames and shots asked of the engine, which sends JPEG (M20-P02): Moli's PNG frames are 20 to 30 times larger (3.8 MB for a 1920 x 1200 page, against the 4 MiB cap of a frame) and slow to decode; at 90 the encoder keeps all the chroma (4:4:4), so thin coloured text stays sharp, and the same page is 132 KB.
pub const JPEG_QUALITY: u32 = 90;
/// A navigation may take as long as the engine allows itself (its own deadline is 30 s); the call gives up a little sooner so that one slow page does not hold the tabs of an engine.
const NAVIGATION: Duration = Duration::from_secs(20);

/// What an effect of the model is to the engine. `viewport` is the tab's current size (the screencast is asked not to be larger).
pub fn wire_of(effect: &Effect, viewport: (u32, u32)) -> Wire {
    let (method, params, timeout) = match effect {
        Effect::SetViewport { width, height } => (method::SET_VIEWPORT, cmd::set_viewport(*width, *height, 1.0), SHORT),
        Effect::StartScreencast => (method::START_SCREENCAST, cmd::start_screencast(ImageFormat::Jpeg, JPEG_QUALITY, viewport.0, viewport.1, 1), SHORT),
        Effect::StopScreencast => ("Page.stopScreencast", json!({}), SHORT),
        Effect::Ack(id) => (method::SCREENCAST_ACK, cmd::screencast_ack(*id), SHORT),
        Effect::CaptureScreenshot => (method::CAPTURE_SCREENSHOT, cmd::capture_screenshot(ImageFormat::Jpeg, JPEG_QUALITY), SHORT),
        Effect::Navigate(url) => (method::NAVIGATE, cmd::navigate(url), NAVIGATION),
        Effect::Reload => ("Page.reload", json!({}), NAVIGATION),
        Effect::Mouse { kind, x, y, button, clicks, delta } => (method::MOUSE, cmd::mouse(mouse_kind(*kind), *x, *y, button_of(*button), *clicks, *delta), SHORT),
        Effect::Key { kind, key, code, text } => (method::KEY, cmd::key(key_kind(*kind), key, code, text), SHORT),
        Effect::InsertText(text) => (method::INSERT_TEXT, cmd::insert_text(text), SHORT),
    };
    Wire { method, params, timeout }
}

fn mouse_kind(k: VMouse) -> MouseKind {
    match k {
        VMouse::Pressed => MouseKind::Pressed,
        VMouse::Released => MouseKind::Released,
        VMouse::Moved => MouseKind::Moved,
        VMouse::Wheel => MouseKind::Wheel,
    }
}

fn button_of(b: VButton) -> Button {
    match b {
        VButton::None => Button::None,
        VButton::Left => Button::Left,
        VButton::Middle => Button::Middle,
        VButton::Right => Button::Right,
    }
}

fn key_kind(k: VKey) -> KeyKind {
    match k {
        VKey::Down => KeyKind::Down,
        VKey::Up => KeyKind::Up,
        VKey::Char => KeyKind::Char,
    }
}

use lico_util::base64::base64_decode;

/// What an event of the engine means for the tab of its session (the host picks the tab by `event.session_id`). A frame whose data is not base64 is an empty frame: it is still
/// acknowledged (the engine waits for that) and counted as a decode error when it is about to be painted.
pub fn engine_events(event: &Event) -> Vec<EngineEvent> {
    let p = &event.params;
    match event.method.as_str() {
        "Page.screencastFrame" => {
            let id = p.get("sessionId").and_then(Value::as_u64).unwrap_or(0);
            let png = p.get("data").and_then(Value::as_str).and_then(base64_decode).unwrap_or_default();
            vec![EngineEvent::Frame { id, png }]
        }
        "Page.frameNavigated" => {
            let frame = &p["frame"];
            match (frame.get("parentId"), frame.get("url").and_then(Value::as_str)) {
                (None, Some(url)) => vec![EngineEvent::Navigated(url.to_string())],
                _ => Vec::new(),
            }
        }
        "Page.navigatedWithinDocument" => p.get("url").and_then(Value::as_str).map(|u| vec![EngineEvent::Navigated(u.to_string())]).unwrap_or_default(),
        "Page.frameStartedLoading" => vec![EngineEvent::LoadStarted],
        "Page.loadEventFired" => vec![EngineEvent::LoadFinished],
        "Target.targetInfoChanged" => p["targetInfo"].get("title").and_then(Value::as_str).map(|t| vec![EngineEvent::Title(t.to_string())]).unwrap_or_default(),
        "Target.targetCrashed" => vec![EngineEvent::Crashed],
        "Target.targetDestroyed" | "Inspector.detached" => vec![EngineEvent::TargetGone],
        _ => Vec::new(),
    }
}

/// The text of the engine's own refusal of an address on this computer or a private network (MEASURED, P05 for a number, P06 for the name `localhost`): matched here once; if
/// the engine's wording changes the person only loses the nicer note.
pub fn is_local_refusal(message: &str) -> bool {
    message.contains("private/internal IP address") || message.contains("localhost domain")
}

/// The host of an address as the guard names it: between `://` and the next `/`, `:`, `?` or `#`, in lowercase. An address with no scheme gives an empty host.
pub fn host_of(url: &str) -> String {
    let Some((_, rest)) = url.split_once("://") else { return String::new() };
    let rest = rest.rsplit_once('@').map_or(rest, |(_, h)| h);
    if let Some(inner) = rest.strip_prefix('[') {
        return inner.split(']').next().unwrap_or("").to_ascii_lowercase();
    }
    rest.split(['/', ':', '?', '#']).next().unwrap_or("").to_ascii_lowercase()
}

pub struct TabView<'a> {
    pub id: &'a str,
    pub loading: bool,
    pub url: &'a str,
}

/// Which tabs a refusal of the fetch guard is told to: the loading tabs whose address has that host, else every loading tab (the guard does not know the tab: a limitation, said
/// in the SPEC). Not a tab that is not loading.
pub fn refusal_targets(tabs: &[TabView<'_>], host: &str) -> Vec<String> {
    let loading: Vec<&TabView<'_>> = tabs.iter().filter(|t| t.loading).collect();
    let same: Vec<&&TabView<'_>> = loading.iter().filter(|t| host_of(t.url) == host.to_ascii_lowercase()).collect();
    if same.is_empty() {
        loading.iter().map(|t| t.id.to_string()).collect()
    } else {
        same.iter().map(|t| t.id.to_string()).collect()
    }
}

#[cfg(test)]
#[path = "../../../tests/components/browser/unit/map__tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../tests/components/browser/unit/map__encode_tests.rs"]
mod encode_tests;

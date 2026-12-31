//! M31-P09: a web address in a conversation is a link (`http://`, `https://`, and `localhost:8888/...` as a server says it), alone in the text or behind a title (`[title](address)`, also with a
//! space between the two). A click, left or right, asks where (M31-P18): `Open in Lico` (a browser tab of the window, which the sessions can read), `Open in your own browser`, or `Copy address`. An
//! address that the browser of Lico does not load (a computer of the local network, an unusual port) has only the other two. The address is data an agent wrote: nothing loads before the person clicks it.

use std::net::IpAddr;

use super::super::super::chatmenu::{ChatMenu, Item, Kind as Line};
use super::super::super::App;
use super::{particle, Kind};

/// The ports the browser of Lico loads from other computers (the guard of `components/proxy`).
const PORTS: [u16; 4] = [80, 443, 8080, 8443];
/// The particles that follow a slash at the end of an address: `http://localhost:8888/에서`.
const PARTICLES: [&str; 12] = ["에서", "으로", "에는", "로", "를", "을", "에", "은", "는", "이", "가", "의"];
/// The longest address the browser takes.
const LONGEST: usize = 2048;

/// An address in a text: its bytes there, and the address to open.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Address {
    pub start: usize,
    pub end: usize,
    pub url: String,
}

/// Where an address opens.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Place {
    /// A tab of Lico; `local`: one for the services of this machine.
    Here { local: bool },
    /// The person's own browser: Lico's does not load it.
    Outside,
}

/// The host and the port of an address, without the brackets of an IPv6 one; none for one with a user name in it, which hides where it goes.
fn host_of(url: &str) -> Option<(&str, Option<u16>)> {
    let rest = url.split_once("://")?.1;
    let whole = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    if whole.contains('@') {
        return None;
    }
    let (host, port) = match whole.strip_prefix('[') {
        Some(v6) => v6.split_once(']')?,
        None => whole.find(':').map_or((whole, ""), |at| whole.split_at(at)),
    };
    let port = match port.strip_prefix(':') {
        Some(digits) => Some(digits.parse().ok()?),
        None => port.is_empty().then_some(None)?,
    };
    (!host.is_empty()).then_some((host, port))
}

fn is_here(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    host == "localhost" || host.ends_with(".localhost") || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

pub(crate) fn place(url: &str) -> Place {
    match host_of(url) {
        Some((host, _)) if is_here(host) => Place::Here { local: true },
        Some((host, port)) => {
            let public = match host.parse::<IpAddr>() {
                Ok(IpAddr::V4(ip)) => !(ip.is_private() || ip.is_link_local() || ip.is_unspecified()),
                Ok(IpAddr::V6(_)) => false,
                Err(_) => host.contains('.') && !host.ends_with(".local"),
            };
            if public && port.is_none_or(|p| PORTS.contains(&p)) { Place::Here { local: false } } else { Place::Outside }
        }
        None => Place::Outside,
    }
}

/// The address in `text`, which begins with it, and how long it is there: to the first space or quote, or to a bracket that closes one before the address.
fn address_at(text: &str) -> Option<(usize, String)> {
    let mut open: Vec<char> = Vec::new();
    let mut end = text.len();
    for (i, c) in text.char_indices() {
        let over = match c {
            '(' | '[' => {
                open.push(if c == '(' { ')' } else { ']' });
                false
            }
            ')' | ']' => open.pop() != Some(c),
            _ => c.is_whitespace() || c.is_control() || "\"'`<>{}|\\".contains(c),
        };
        if over {
            end = i;
            break;
        }
    }
    let mut word = particle(text[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', '*']));
    if let Some(cut) = word.rsplit_once('/').filter(|(_, last)| PARTICLES.contains(last)).map(|(head, _)| head.len() + 1) {
        word = &word[..cut];
    }
    let url = if word.contains("://") { word.to_string() } else { format!("http://{word}") };
    let (host, _) = host_of(&url)?;
    let url = if host == "0.0.0.0" { url.replacen("0.0.0.0", "127.0.0.1", 1) } else { url }; // (what a server that listens everywhere says of itself)
    (url.len() <= LONGEST).then_some((word.len(), url))
}

/// The addresses in a text, in order.
pub(crate) fn addresses(text: &str) -> Vec<Address> {
    let mut found: Vec<Address> = Vec::new();
    let mut from = 0;
    while let Some(start) = ["http://", "https://", "localhost:", "127.0.0.1:"].iter().filter_map(|head| text[from..].find(head)).min().map(|at| from + at) {
        let rest = &text[start..];
        let begins = !text[..start].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric() || "/.-_@".contains(c));
        let whole = rest.starts_with("http") || rest.split_once(':').is_some_and(|(_, port)| port.starts_with(|c: char| c.is_ascii_digit()));
        match (begins && whole).then(|| address_at(rest)).flatten() {
            Some((len, url)) => {
                found.push(Address { start, end: start + len, url });
                from = start + len;
            }
            None => from = start + 4, // (every one of the beginnings is longer, and of one byte a letter)
        }
    }
    found
}

/// The titles with something in brackets behind them, `[title](target)` and `[title] (target)`: the bytes of the whole and of the target.
pub(crate) fn titled(text: &str) -> Vec<((usize, usize), (usize, usize))> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find(']').map(|i| from + i) {
        from = at + 1;
        let gap = usize::from(text[from..].starts_with(" ("));
        if !text[from + gap..].starts_with('(') {
            continue;
        }
        let (mut deep, mut begin) = (0, None);
        for (i, c) in text[..at].char_indices().rev() {
            match c {
                ']' => deep += 1,
                '[' if deep == 0 => {
                    begin = Some(i);
                    break;
                }
                '[' => deep -= 1,
                _ => {}
            }
        }
        let start = from + gap + 1;
        let mut deep = 0;
        let close = text[start..].char_indices().find(|(_, c)| {
            deep += i32::from(*c == '(') - i32::from(*c == ')');
            deep < 0
        });
        if let (Some(begin), Some((len, _))) = (begin, close) {
            let target = text[start..start + len].trim_matches(['<', '>']);
            let at = start + usize::from(text[start..].starts_with('<'));
            found.push(((begin, start + len + 1), (at, at + target.len())));
            from = start + len + 1;
        }
    }
    found
}

impl App {
    /// Opens an address: Lico's own browser when it loads it, else the person's.
    fn web_link_open(&mut self, url: &str) {
        match place(url) {
            Place::Here { local } if !self.socket.is_empty() => self.browser_open_address(url, local),
            _ => self.sidebar_open_external(url, url),
        }
        self.dirty = true;
    }

    /// A right click on a link of the conversation or an editor image token: the menu of an address, a folder, or a file's name. False when no link is under the pointer.
    pub(crate) fn link_menu(&mut self) -> bool {
        let _ = self.file_link_moved();
        if let Some(hover) = self.ui.links.hover.clone() {
            match hover.kind {
                Kind::Call => return false,
                Kind::Folder => self.folder_menu_open(hover.path),
                Kind::File => self.file_menu_open(hover.path, hover.line),
                Kind::Web => self.web_menu_open(hover.name),
            }
            return true;
        }
        let _ = self.editor_token_moved();
        if let Some((_, path, _)) = self.ui.peek.editor_hover.clone() {
            self.file_menu_open(path, None);
            return true;
        }
        false
    }

    /// The menu of an address, where the pointer is.
    pub(crate) fn web_menu_open(&mut self, url: String) {
        let line = |kind, label: &str| Item { kind, label: label.into() };
        let mut items = vec![line(Line::OpenOutside, "Open in your own browser"), line(Line::CopyAddress, "Copy address")];
        if place(&url) != Place::Outside {
            items.insert(0, line(Line::OpenHere, "Open in Lico"));
        }
        let at = (self.ui.mouse.0 as f32, self.ui.mouse.1 as f32);
        self.ui.sel = None; // (the press selected the line the address is on)
        self.ui.tx_sel = None;
        self.ui.tx_drag_anchor = None;
        self.ui.chatmenu = Some(ChatMenu { at, items, web: Some(url), ..ChatMenu::default() });
        self.dirty = true;
    }

    /// A line of the menu of an address.
    pub(crate) fn web_menu_run(&mut self, kind: Line, url: &str) {
        match kind {
            Line::OpenHere => self.web_link_open(url),
            Line::CopyAddress => {
                self.copy_text(url.to_string());
                self.ui.flash = Some("Address copied.".into());
            }
            _ => self.sidebar_open_external(url, url),
        }
        self.dirty = true;
    }
}

#[cfg(test)]
#[path = "../../../../../tests/host/gui/unit/gui/weblink_tests.rs"]
mod tests;

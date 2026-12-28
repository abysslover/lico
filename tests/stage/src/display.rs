//! A private X server without a window manager: what it shows, read from its root window and not from what a program says of itself, and the keys and the pointer of a person (XTEST).

use std::cell::RefCell;
use std::io::{BufRead, BufReader};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{self, AtomEnum, AutoRepeatMode, ChangeKeyboardControlAux, ConnectionExt as _, ImageFormat, InputFocus, Window as Id};
use x11rb::protocol::{xtest::ConnectionExt as _, Event};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use crate::Proc;

/// A keysym from here on is a character by its number. The usual keyboard of the display has none, so a key that holds one is a key given here.
const UNICODE: u32 = 0x0100_0000;

pub struct Display {
    /// `:7`
    pub name: String,
    pub width: u16,
    pub height: u16,
    pub(crate) conn: RustConnection,
    pub(crate) root: Id,
    /// What each key means, as the server says it: read again when a key is given.
    keys: RefCell<Keys>,
    server: Proc,
}

struct Keys {
    low: u8,
    width: usize,
    syms: Vec<u32>,
}

/// What the display showed at one moment.
#[derive(Clone, PartialEq)]
pub struct Shot {
    pub width: usize,
    pub height: usize,
    /// 0xRRGGBB, row after row from the top.
    pub pixels: Vec<u32>,
}

impl Drop for Display {
    /// Asked to end, the server takes its lock and its socket away with it; a killed one leaves them in the folder for temporary files.
    fn drop(&mut self) {
        crate::proc::signal(self.server.pid(), libc::SIGTERM);
        let _ = self.server.ends_within(Duration::from_secs(5));
    }
}

impl Display {
    #[allow(clippy::new_without_default)]
    #[track_caller]
    pub fn new() -> Display {
        Display::sized(1200, 800)
    }

    #[track_caller]
    pub fn sized(width: u16, height: u16) -> Display {
        Display::with_depth(width, height, 24)
    }

    /// One with so many bits a point; only one of 24 is read by `shot` and `pixel`.
    #[track_caller]
    pub fn with_depth(width: u16, height: u16, depth: u8) -> Display {
        let mut ends = [0; 2];
        // SAFETY: `ends` has room for the two descriptors, and each is owned by one value from here on.
        let (read, write) = unsafe {
            assert_eq!(libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC), 0);
            (OwnedFd::from_raw_fd(ends[0]), OwnedFd::from_raw_fd(ends[1]))
        };
        let mut server = Command::new("Xvfb");
        server.args(["-displayfd", "1", "-screen", "0", &format!("{width}x{height}x{depth}"), "-nolisten", "tcp", "-noreset"]);
        server.stdin(Stdio::null()).stdout(Stdio::from(write)).stderr(Stdio::null());
        let server = Proc::start(server);
        let mut said = String::new();
        BufReader::new(std::fs::File::from(read)).read_line(&mut said).unwrap();
        let name = format!(":{}", said.trim());
        let (conn, _) = RustConnection::connect(Some(&name)).unwrap_or_else(|cause| panic!("the display {name}: {cause}"));
        let _ = conn.stream().as_raw_fd();
        let root = conn.setup().roots[0].root;
        let display = Display { name, width, height, conn, root, keys: RefCell::new(Keys { low: 0, width: 1, syms: Vec::new() }), server };
        display.read_keys();
        display.key_repeats(false);
        display
    }

    pub fn server_pid(&self) -> i32 {
        self.server.pid()
    }

    /// Waits until the server has done what was asked of it.
    pub fn sync(&self) {
        self.conn.sync().unwrap();
    }

    pub fn atom(&self, name: &str) -> u32 {
        self.conn.intern_atom(false, name.as_bytes()).unwrap().reply().unwrap().atom
    }

    // ---- what it shows

    pub fn shot(&self) -> Shot {
        let image = self.conn.get_image(ImageFormat::Z_PIXMAP, self.root, 0, 0, self.width, self.height, !0).unwrap().reply().unwrap();
        let pixels = image.data.chunks_exact(4).map(|p| u32::from_le_bytes([p[0], p[1], p[2], 0])).collect();
        Shot { width: self.width.into(), height: self.height.into(), pixels }
    }

    /// Paints the ground so that no two parts of it are alike.
    pub fn paint(&self) {
        let gc = self.conn.generate_id().unwrap();
        self.conn.create_gc(gc, self.root, &xproto::CreateGCAux::new()).unwrap();
        for y in 0..self.height {
            let row: Vec<u8> = (0..u32::from(self.width)).flat_map(|x| (x.wrapping_mul(0x9e37_79b1) ^ u32::from(y).wrapping_mul(0x85eb_ca77)).rotate_left(11).to_le_bytes()).collect();
            self.conn.put_image(ImageFormat::Z_PIXMAP, self.root, gc, self.width, 1, 0, y as i16, 0, 24, &row).unwrap();
        }
        self.sync();
    }

    /// The 0xRRGGBB at a point of the screen.
    pub fn pixel(&self, x: i16, y: i16) -> u32 {
        let image = self.conn.get_image(ImageFormat::Z_PIXMAP, self.root, x, y, 1, 1, !0).unwrap().reply().unwrap();
        u32::from_le_bytes([image.data[0], image.data[1], image.data[2], 0])
    }

    // ---- its windows

    fn text(&self, window: Id, property: u32) -> Option<String> {
        let got = self.conn.get_property(false, window, property, AtomEnum::ANY, 0, 1 << 16).ok()?.reply().ok()?;
        (got.format == 8).then(|| String::from_utf8_lossy(&got.value).into_owned())
    }

    /// The title of a window.
    pub fn title(&self, window: Id) -> String {
        self.text(window, self.atom("_NET_WM_NAME")).filter(|t| !t.is_empty()).or_else(|| self.text(window, AtomEnum::WM_NAME.into())).unwrap_or_default()
    }

    /// The atoms a property of a window holds, by their names.
    pub fn atoms_of(&self, window: Id, property: &str) -> Vec<String> {
        let got = self.conn.get_property(false, window, self.atom(property), AtomEnum::ATOM, 0, 64).ok().and_then(|asked| asked.reply().ok());
        let atoms: Vec<u32> = got.iter().filter_map(|r| r.value32()).flatten().collect();
        let named = |atom| self.conn.get_atom_name(atom).ok()?.reply().ok().map(|r| String::from_utf8_lossy(&r.name).into_owned());
        atoms.into_iter().filter_map(named).collect()
    }

    /// The windows whose title `fits`, the one made last at the end, whether they are shown yet or not.
    pub fn windows(&self, fits: impl Fn(&str) -> bool) -> Vec<Id> {
        let (mut all, mut at) = (vec![self.root], 0);
        while at < all.len() {
            all.extend(self.conn.query_tree(all[at]).unwrap().reply().map(|r| r.children).unwrap_or_default());
            at += 1;
        }
        all.retain(|w| fits(&self.title(*w)));
        all
    }

    /// The process a window says it belongs to.
    pub fn pid_of(&self, window: Id) -> Option<i32> {
        let got = self.conn.get_property(false, window, self.atom("_NET_WM_PID"), AtomEnum::CARDINAL, 0, 1).ok()?.reply().ok()?;
        let pid = got.value32()?.next();
        pid.map(|pid| pid as i32)
    }

    /// Whether a window can be seen.
    pub fn is_shown(&self, window: Id) -> bool {
        self.conn.get_window_attributes(window).unwrap().reply().is_ok_and(|a| a.map_state == xproto::MapState::VIEWABLE)
    }

    /// The place and the size of a window: x, y, width, height.
    pub fn place(&self, window: Id) -> (i16, i16, u16, u16) {
        let size = self.conn.get_geometry(window).unwrap().reply().unwrap();
        let at = self.conn.translate_coordinates(window, self.root, 0, 0).unwrap().reply().unwrap();
        (at.dst_x, at.dst_y, size.width, size.height)
    }

    /// Gives the keyboard to a window: there is no window manager that would. `false` when it is not shown yet.
    pub fn focus(&self, window: Id) -> bool {
        if !self.is_shown(window) || self.conn.set_input_focus(InputFocus::PARENT, window, x11rb::CURRENT_TIME).unwrap().check().is_err() {
            return false;
        }
        self.conn.get_input_focus().unwrap().reply().unwrap().focus == window
    }

    pub fn resize(&self, window: Id, width: u32, height: u32) {
        self.conn.configure_window(window, &xproto::ConfigureWindowAux::new().width(width).height(height)).unwrap().check().unwrap();
    }

    // ---- the pointer

    fn fake(&self, kind: u8, detail: u8, x: i16, y: i16) {
        self.conn.xtest_fake_input(kind, detail, x11rb::CURRENT_TIME, self.root, x, y, 0).unwrap().check().unwrap();
    }

    /// Puts the pointer at a point of the screen.
    pub fn point(&self, x: f64, y: f64) {
        self.fake(xproto::MOTION_NOTIFY_EVENT, 0, x as i16, y as i16);
        self.sync();
    }

    pub fn button(&self, button: u8, down: bool) {
        self.fake(if down { xproto::BUTTON_PRESS_EVENT } else { xproto::BUTTON_RELEASE_EVENT }, button, 0, 0);
        self.sync();
    }

    /// Presses a button where the pointer is, `times` times. Buttons 4 and 5 are the wheel, up and down.
    pub fn press(&self, button: u8, times: u32) {
        for time in 0..times {
            if time > 0 {
                sleep(80);
            }
            self.button(button, true);
            sleep(2);
            self.button(button, false);
        }
    }

    // ---- the keyboard

    fn read_keys(&self) {
        let (low, high) = (self.conn.setup().min_keycode, self.conn.setup().max_keycode);
        let table = self.conn.get_keyboard_mapping(low, high - low + 1).unwrap().reply().unwrap();
        *self.keys.borrow_mut() = Keys { low, width: table.keysyms_per_keycode.into(), syms: table.keysyms };
    }

    /// The key of a keysym, and whether it needs Shift.
    fn key_of(&self, sym: u32) -> Option<(u8, bool)> {
        let keys = self.keys.borrow();
        let on = |column: usize| (column < keys.width).then(|| keys.syms.iter().skip(column).step_by(keys.width).position(|s| *s == sym)).flatten().map(|n| keys.low + n as u8);
        on(0).map(|key| (key, false)).or_else(|| on(1).map(|key| (key, true)))
    }

    /// Whether a key that stays down is pressed again and again. Off from the start: on a busy machine the release of a key comes so late that the server repeats a letter that was typed once.
    pub fn key_repeats(&self, on: bool) {
        let mode = if on { AutoRepeatMode::ON } else { AutoRepeatMode::OFF };
        self.conn.change_keyboard_control(&ChangeKeyboardControlAux::new().auto_repeat_mode(mode)).unwrap().check().unwrap();
    }

    fn one_key(&self, code: u8, down: bool) {
        self.fake(if down { xproto::KEY_PRESS_EVENT } else { xproto::KEY_RELEASE_EVENT }, code, 0, 0);
    }

    /// The keys of a word such as `ctrl+shift+Return`, in the order they go down.
    #[track_caller]
    fn chord(&self, word: &str) -> Vec<u8> {
        let mut codes = Vec::new();
        for part in word.split('+') {
            let (code, shift) = keysym(part).and_then(|sym| self.key_of(sym)).unwrap_or_else(|| panic!("no key {part:?} (of {word:?})"));
            if shift {
                codes.push(self.key_of(keysym("shift").unwrap()).unwrap().0);
            }
            codes.push(code);
        }
        codes
    }

    #[track_caller]
    pub fn key_down(&self, word: &str) {
        self.chord(word).into_iter().for_each(|code| self.one_key(code, true));
        self.sync();
    }

    #[track_caller]
    pub fn key_up(&self, word: &str) {
        self.chord(word).into_iter().rev().for_each(|code| self.one_key(code, false));
        self.sync();
    }

    /// Presses keys one after the other, each named as `Return`, `a` or `ctrl+shift+o`, with `pause` between them.
    #[track_caller]
    pub fn keys(&self, words: &[&str], pause: Duration) {
        for word in words {
            self.key_down(word);
            std::thread::sleep(pause / 2);
            self.key_up(word);
            std::thread::sleep(pause / 2);
        }
    }

    /// Types a text. Each character the keyboard has no key for gets one of its own before the first is pressed: a window that is late looks a key up when it reads it, and one key that is given
    /// a new meaning for every character would be read by the meaning of the last.
    #[track_caller]
    pub fn type_text(&self, text: &str, pause: Duration) {
        self.give_keys(text);
        let shift = self.key_of(keysym("shift").unwrap()).unwrap().0;
        for c in text.chars() {
            let (code, shifted) = self.key_of(sym_of(c)).unwrap_or_else(|| panic!("no key for {c:?}"));
            if shifted {
                self.one_key(shift, true);
            }
            self.one_key(code, true);
            std::thread::sleep(pause / 2);
            self.one_key(code, false);
            if shifted {
                self.one_key(shift, false);
            }
            std::thread::sleep(pause / 2);
        }
        self.sync();
    }

    fn give_keys(&self, text: &str) {
        let mut missing: Vec<u32> = text.chars().map(sym_of).filter(|sym| *sym >= UNICODE && self.key_of(*sym).is_none()).collect();
        missing.sort();
        missing.dedup();
        if missing.is_empty() {
            return;
        }
        let wanted: Vec<u32> = text.chars().map(sym_of).collect();
        let free: Vec<u8> = {
            let keys = self.keys.borrow();
            let held: Vec<(u8, Vec<u32>)> = keys.syms.chunks(keys.width).enumerate().map(|(n, syms)| (keys.low + n as u8, syms.iter().copied().filter(|s| *s != 0).collect())).collect();
            let unused = held.iter().filter(|(_, syms)| syms.is_empty());
            // a key given for an earlier text is given again only when no unused one is left
            let earlier = held.iter().filter(|(_, syms)| !syms.is_empty() && syms.iter().all(|s| *s >= UNICODE && !wanted.contains(s)));
            unused.chain(earlier).map(|(code, _)| *code).collect()
        };
        assert!(missing.len() <= free.len(), "{} characters need a key and the display has {} to give: type the text in parts", missing.len(), free.len());
        for (code, sym) in free.into_iter().zip(missing) {
            self.conn.change_keyboard_mapping(1, code, 2, &[sym, sym]).unwrap().check().unwrap();
        }
        self.read_keys();
    }

    // ---- the selections

    /// The window that owns a selection such as `CLIPBOARD` or `PRIMARY`; 0 when nobody does.
    pub fn selection_owner(&self, name: &str) -> Id {
        self.conn.get_selection_owner(self.atom(name)).unwrap().reply().unwrap().owner
    }

    /// What the owner of a selection hands out as `target`, asked for the way any program asks; `None` when nobody answers.
    pub fn selection(&self, name: &str, target: &str) -> Option<Vec<u8>> {
        let window = self.conn.generate_id().unwrap();
        self.conn.create_window(0, window, self.root, 0, 0, 1, 1, 0, xproto::WindowClass::INPUT_ONLY, 0, &xproto::CreateWindowAux::new()).unwrap().check().unwrap();
        let property = self.atom("LICO_SELECTION_PROBE");
        self.conn.convert_selection(window, self.atom(name), self.atom(target), property, x11rb::CURRENT_TIME).unwrap().check().unwrap();
        let end = Instant::now() + Duration::from_secs(3);
        let mut found = None;
        while Instant::now() < end {
            match self.conn.poll_for_event().unwrap() {
                Some(Event::SelectionNotify(told)) if told.requestor == window => {
                    if told.property != 0 {
                        found = self.conn.get_property(true, window, property, AtomEnum::ANY, 0, 1 << 24).unwrap().reply().ok().map(|got| got.value);
                    }
                    break;
                }
                Some(_) => {}
                None => sleep(10),
            }
        }
        self.conn.destroy_window(window).unwrap().check().unwrap();
        found
    }

    /// The text a selection holds.
    pub fn selection_text(&self, name: &str) -> Option<String> {
        self.selection(name, "UTF8_STRING").map(|data| String::from_utf8_lossy(&data).into_owned())
    }
}

fn sleep(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

fn sym_of(c: char) -> u32 {
    match c {
        '\n' => 0xff0d,
        '\t' => 0xff09,
        ' '..='~' => c as u32,
        _ => UNICODE | c as u32,
    }
}

/// The number of a key's name.
fn keysym(name: &str) -> Option<u32> {
    let mut letters = name.chars();
    if let (Some(only), None) = (letters.next(), letters.next()) {
        return Some(sym_of(only));
    }
    if let Some(number) = name.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=12).contains(n)) {
        return Some(0xffbd + number);
    }
    Some(match name {
        "ctrl" => 0xffe3,
        "shift" => 0xffe1,
        "alt" => 0xffe9,
        "super" => 0xffeb,
        "Return" => 0xff0d,
        "Escape" => 0xff1b,
        "Tab" => 0xff09,
        "BackSpace" => 0xff08,
        "Delete" => 0xffff,
        "Insert" => 0xff63,
        "Home" => 0xff50,
        "Left" => 0xff51,
        "Up" => 0xff52,
        "Right" => 0xff53,
        "Down" => 0xff54,
        "Prior" | "Page_Up" => 0xff55,
        "Next" | "Page_Down" => 0xff56,
        "End" => 0xff57,
        "space" => 0x20,
        "plus" => 0x2b,
        "comma" => 0x2c,
        "minus" => 0x2d,
        "period" => 0x2e,
        "slash" => 0x2f,
        "equal" => 0x3d,
        _ => return None,
    })
}

/// Text is light on a dark ground: a gray of more than this is text.
pub const LIGHT: u8 = 140;

impl Shot {
    pub fn at(&self, x: usize, y: usize) -> u32 {
        self.pixels[y * self.width + x]
    }

    /// The gray of a point by the weights of BT.709.
    pub fn gray(&self, x: usize, y: usize) -> u8 {
        let p = self.at(x, y);
        ((13933 * (p >> 16 & 255) + 46871 * (p >> 8 & 255) + 4732 * (p & 255) + 32768) >> 16) as u8
    }

    /// How many points of a part (left, top, right, bottom) are lighter than `than`.
    pub fn bright(&self, part: (usize, usize, usize, usize), than: u8) -> usize {
        let (left, top, right, bottom) = part;
        (top..bottom.min(self.height)).map(|y| (left..right.min(self.width)).filter(|x| self.gray(*x, y) > than).count()).sum()
    }

    /// The picture with the corner under the session list blanked (three rows of 18 px): the memory of all sessions stands there and changes by itself.
    pub fn without_total_line(&self) -> Shot {
        let mut out = self.clone();
        let list = (crate::TEXT_X - 4).min(out.width);
        for y in out.height.saturating_sub(3 * 18)..out.height {
            out.pixels[y * out.width..y * out.width + list].fill(0);
        }
        out
    }

    /// The rows in which two pictures of the same size differ.
    pub fn differing_rows(&self, other: &Shot) -> Vec<usize> {
        assert_eq!((self.width, self.height), (other.width, other.height));
        (0..self.height).filter(|y| self.pixels[y * self.width..][..self.width] != other.pixels[y * self.width..][..self.width]).collect()
    }

    /// The colours of a part and how often each is there, the commonest first.
    pub fn colours(&self, part: (usize, usize, usize, usize)) -> Vec<(u32, usize)> {
        let mut found = std::collections::HashMap::new();
        for y in part.1..part.3.min(self.height) {
            for x in part.0..part.2.min(self.width) {
                *found.entry(self.at(x, y)).or_insert(0) += 1;
            }
        }
        let mut all: Vec<_> = found.into_iter().collect();
        all.sort_by_key(|(colour, count)| (std::cmp::Reverse(*count), *colour));
        all
    }

    /// Writes it as a picture, for a person who looks at what a test saw.
    pub fn png(&self, path: &std::path::Path) {
        let mut out = lico_png::PngEncoder::new(std::fs::File::create(path).unwrap(), self.width as u32, self.height as u32).unwrap();
        for row in self.pixels.chunks(self.width) {
            let bytes: Vec<u8> = row.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
            out.push_row(&bytes).unwrap();
        }
        out.finish().unwrap();
    }
}

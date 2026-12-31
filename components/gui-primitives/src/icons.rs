//! The icons of the window (`M22-P04`, `M22-P04b`, `M23-P03`): a plus, a robot's head (New session), a browser window (Open browser), a person (Accounts), the three things a session
//! can be (Claude, Codex, Local LLM) and a screen with a prompt (Terminal), drawn by the window itself from rectangles, so that no font glyph has to be checked and each icon is the same pixels in every font. Each is drawn
//! inside a rectangle, centred, in one colour; the caller draws the button's own fill (and the colour that says it is hovered or greyed). Nothing is drawn outside the rectangle.

use crate::controls::{fill, Rect};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Plus,
    Bot,
    Browser,
    /// A person: a head over shoulders (the Accounts screen).
    Account,
    /// A spark of rays (a Claude session): no vendor logo, a shape of our own.
    Claude,
    /// The code brackets `</>` (a Codex session).
    Codex,
    /// A chip with pins (a Local LLM session).
    Local,
    /// A screen with the prompt `>_` cut out of it (a terminal).
    Terminal,
    /// An upward chevron over a dot (an `agy` session or the program `agy` in a terminal tab, `M23-P04a`): a shape of our own, like the others.
    Agy,
    /// A chevron pointing left, a chevron pointing right and an arc with an arrowhead (the browser bar's back, forward and reload, `M22-P05a`).
    Back,
    Forward,
    Reload,
    /// A key (sign in, `M24-P03`), a pencil (rename), a star (the default), a bin (remove) and a bin with a cross on it (remove and end its sessions): the five pictures of an account's page.
    Key,
    Pencil,
    Star,
    Trash,
    TrashX,
    /// A crescent (the theme is dark), a sun (light) and a disc that is solid on its left half and a ring on its right (system): the three states of the theme button (`M24-P11d`).
    Moon,
    Sun,
    Auto,
    /// A tick (a step of the sign-in is done), a cross (it failed), two sheets (copy the address) and a clipboard with a line of text on it (paste the code): the four pictures of the sign-in screen (`M25-P13`).
    Check,
    Cross,
    Copy,
    Paste,
    /// Bars that grow from the left (`.0` of `.1` filled, the others hollow): an effort of the model, from the lowest to the highest (`M25-P14b`).
    Level(u8, u8),
    /// A lens with a handle, a magnifier: the word search of the whole machine, the sixth button of the bar (`M25-P28e`).
    Search,
    /// A page with four bars of different heights: the Dashboard of the work directory (`M27-P04`).
    Dashboard,
    /// Speech bubble outline for chat-only transcript mode (`M29-P08`).
    ChatOnly,
    /// Speech bubble with interior detail lines for detailed transcript mode (`M29-P08`).
    ChatDetail,
    /// A solid speech bubble with a line in square brackets cut out of it, as `[turn completed]`: the internal events are shown (`M33-P60`).
    ChatEvents,
    /// Top/bottom bars with inward chevrons for folded answers (default, `M29-P10`).
    Fold,
    /// Center bar with outward chevrons for expanded answers (`M29-P10`).
    Unfold,
    /// The pictures of the files window (`M32`): a chevron pointing up (the folder above), a folder, a sheet with a turned corner, the same with lines of text, a framed hill (a picture), a play
    /// triangle in a frame (a film), a note (a sound) and a box with a lid (an archive).
    Up,
    Folder,
    Sheet,
    TextSheet,
    Picture,
    Film,
    Sound,
    Box,
    /// The receiver of a telephone: live voice STT dictation toggle (`M33-P87`).
    Phone,
    /// A framed node/activity monitor with a pulse line across it: opens `ncue` (`M33-P87`).
    Ncue,
    /// Three stacked storage/catalog tier layers: opens `dcue` beside `ncue` (`M33-P93`).
    Dcue,
    /// A folder-tab frame with bidirectional horizontal arrows inside it: the Relay tab (`M33-P87`).
    Relay,
    /// A tick inside a ring whose end is an arrowhead: decisions that are made by themselves (`M33-P48`).
    Decides,
}

impl Icon {
    /// The name the window state gives it.
    pub fn name(self) -> &'static str {
        match self {
            Icon::Plus => "plus",
            Icon::Bot => "bot",
            Icon::Browser => "browser",
            Icon::Account => "account",
            Icon::Claude => "claude",
            Icon::Codex => "codex",
            Icon::Local => "local",
            Icon::Terminal => "terminal",
            Icon::Agy => "agy",
            Icon::Back => "back",
            Icon::Forward => "forward",
            Icon::Reload => "reload",
            Icon::Key => "key",
            Icon::Pencil => "pencil",
            Icon::Star => "star",
            Icon::Trash => "trash",
            Icon::TrashX => "trash_x",
            Icon::Moon => "moon",
            Icon::Sun => "sun",
            Icon::Auto => "auto",
            Icon::Check => "check",
            Icon::Cross => "cross",
            Icon::Copy => "copy",
            Icon::Paste => "paste",
            Icon::Level(..) => "level",
            Icon::Search => "search",
            Icon::Dashboard => "dashboard",
            Icon::ChatOnly => "chat_only",
            Icon::ChatDetail => "chat_detail",
            Icon::ChatEvents => "chat_events",
            Icon::Fold => "fold",
            Icon::Unfold => "unfold",
            Icon::Up => "up",
            Icon::Folder => "folder",
            Icon::Sheet => "sheet",
            Icon::TextSheet => "text_sheet",
            Icon::Picture => "picture",
            Icon::Film => "film",
            Icon::Sound => "sound",
            Icon::Box => "box",
            Icon::Phone => "phone",
            Icon::Ncue => "ncue",
            Icon::Dcue => "dcue",
            Icon::Relay => "relay",
            Icon::Decides => "decides",
        }
    }

    /// The picture of a program the host names in a terminal (`claude`, `codex`, `agy`); none for any other word.
    pub fn of_agent(word: &str) -> Option<Icon> {
        match word {
            "claude" => Some(Icon::Claude),
            "codex" => Some(Icon::Codex),
            "agy" => Some(Icon::Agy),
            _ => None,
        }
    }

    pub const ALL: [Icon; 45] = [Icon::Phone, Icon::Ncue, Icon::Dcue, Icon::Relay, Icon::Decides, Icon::Up, Icon::Folder, Icon::Sheet, Icon::TextSheet, Icon::Picture, Icon::Film, Icon::Sound, Icon::Box, Icon::Plus, Icon::Bot, Icon::Browser, Icon::Account, Icon::Claude, Icon::Codex, Icon::Local, Icon::Terminal, Icon::Agy, Icon::Key, Icon::Pencil, Icon::Star, Icon::Trash, Icon::TrashX, Icon::Back, Icon::Forward, Icon::Reload, Icon::Moon, Icon::Sun, Icon::Auto, Icon::Check, Icon::Cross, Icon::Copy, Icon::Paste, Icon::Level(2, 4), Icon::Search, Icon::Dashboard, Icon::ChatOnly, Icon::ChatDetail, Icon::ChatEvents, Icon::Fold, Icon::Unfold];
}

type Put<'a> = dyn FnMut(f32, f32, f32, f32, u32) + 'a;

/// A line from `a` to `b` of squares `t` wide, one step along its longer side at a time.
fn stroke(put: &mut Put, a: (f32, f32), b: (f32, f32), t: f32, col: u32) {
    let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()).ceil().max(1.0) as usize;
    for i in 0..=n {
        let k = i as f32 / n as f32;
        let (x, y) = (((a.0 + (b.0 - a.0) * k) - t * 0.5).round(), ((a.1 + (b.1 - a.1) * k) - t * 0.5).round());
        put(x, y, x + t, y + t, col);
    }
}

/// A disc of radius `r` at `c`, one row of pixels at a time.
fn disc(put: &mut Put, c: (f32, f32), r: f32, col: u32) {
    for i in 0..(2.0 * r).ceil() as usize {
        let y = (c.1 - r).round() + i as f32;
        let dy = y + 0.5 - c.1;
        let half = (r * r - dy * dy).max(0.0).sqrt();
        put((c.0 - half).round(), y, (c.0 + half).round(), y + 1.0, col);
    }
}

fn draw_chat_bubble(put: &mut Put, x0: f32, y0: f32, x1: f32, y1: f32, side: f32, ink: u32, ground: u32, detail: bool) {
    let bt = (side * 0.13).round().max(2.0);
    let tail_h = (side * 0.18).round().max(2.0);
    let by1 = (y1 - tail_h).round();
    put(x0, y0, x1, by1, ink);
    put(x0 + bt, y0 + bt, x1 - bt, by1 - bt, ground);
    polygon(put, &[(x0 + side * 0.18, by1 - 1.0), (x0 + side * 0.46, by1 - 1.0), (x0 + side * 0.18, y1)], ink);
    if detail {
        let pad = (side * 0.12).round().max(1.0);
        let ix0 = (x0 + bt + pad).round();
        let ix1 = (x1 - bt - pad).round();
        let iy0 = y0 + bt;
        let ih = (by1 - bt - iy0).max(1.0);
        let lt = (side * 0.09).round().max(2.0);
        let l1 = (iy0 + ih * 0.30 - lt * 0.5).round().max(iy0 + 1.0);
        let l2 = (iy0 + ih * 0.72 - lt * 0.5).round().min(by1 - bt - lt - 1.0);
        if ix1 > ix0 && l2 > l1 + lt {
            put(ix0, l1, ix1, l1 + lt, ink);
            put(ix0, l2, (ix0 + (ix1 - ix0) * 0.72).round().max(ix0 + lt), l2 + lt, ink);
        }
    }
}

/// The speech bubble of the internal events: solid where the two of the chat view are an outline, so that it is told from them at the size of a button, with `[-]` cut out of it.
fn draw_events_bubble(put: &mut Put, (x0, y0, x1, y1): (f32, f32, f32, f32), side: f32, ink: u32, ground: u32) {
    let by1 = (y1 - (side * 0.18).round().max(2.0)).round();
    put(x0, y0, x1, by1, ink);
    polygon(put, &[(x0 + side * 0.18, by1 - 1.0), (x0 + side * 0.46, by1 - 1.0), (x0 + side * 0.18, y1)], ink);
    let (t, arm, pad) = ((side * 0.09).round().max(1.0), (side * 0.16).round().max(2.0), (side * 0.21).round().max(1.0));
    let (left, right, top, bottom) = (x0 + pad, x1 - pad, y0 + pad - t * 0.5, by1 - pad + t * 0.5); // a wide rim: the bubble is to look solid, not like a frame
    put(left, top, left + t, bottom, ground);
    put(right - t, top, right, bottom, ground);
    for y in [top, bottom - t] {
        put(left, y, left + arm, y + t, ground);
        put(right - arm, y, right, y + t, ground);
    }
    let middle = ((top + bottom - t) * 0.5).round();
    put(left + arm, middle, right - arm, middle + t, ground); // (as far as the arms reach: any shorter it is a dot at the size of a button)
}

/// A sheet of paper that is taller than wide, its upper right corner turned down; `lines` for one with writing on it.
fn draw_sheet(put: &mut Put, (x0, y0, x1, y1): (f32, f32, f32, f32), side: f32, ink: u32, ground: u32, lines: bool) {
    let (left, right, fold) = ((x0 + side * 0.12).round(), (x1 - side * 0.12).round(), side * 0.28);
    polygon(put, &[(left, y0), (right - fold, y0), (right, y0 + fold), (right, y1), (left, y1)], ink);
    if lines {
        let (h, pad) = ((side * 0.08).round().max(1.0), side * 0.14);
        for k in 0..3 {
            let y = (y0 + side * (0.40 + 0.18 * k as f32)).round();
            put((left + pad).round(), y, (right - pad).round(), y + h, ground);
        }
    } else {
        let edge = (side * 0.10).round().max(1.0);
        polygon(put, &[(left + edge, y0 + edge), (right - fold - edge * 0.5, y0 + edge), (right - edge, y0 + fold + edge * 0.5), (right - edge, y1 - edge), (left + edge, y1 - edge)], ground);
    }
}

fn draw_fold_toggle(put: &mut Put, x0: f32, y0: f32, x1: f32, y1: f32, cx: f32, cy: f32, side: f32, ink: u32, expanded: bool) {
    let bar = (side * 0.10).round().max(2.0);
    let tc = (side * 0.11).round().max(2.0);
    let reach = side * 0.28;
    if !expanded {
        put(x0, y0, x1, y0 + bar, ink);
        put(x0, y1 - bar, x1, y1, ink);
        let top_y = y0 + side * 0.24;
        let top_tip = cy - side * 0.08;
        stroke(put, (cx - reach, top_y), (cx, top_tip), tc, ink);
        stroke(put, (cx, top_tip), (cx + reach, top_y), tc, ink);
        let bot_y = y1 - side * 0.24;
        let bot_tip = cy + side * 0.08;
        stroke(put, (cx - reach, bot_y), (cx, bot_tip), tc, ink);
        stroke(put, (cx, bot_tip), (cx + reach, bot_y), tc, ink);
    } else {
        let my = (cy - bar * 0.5).round();
        put(x0, my, x1, my + bar, ink);
        let up_base = cy - side * 0.18;
        let up_tip = y0 + tc * 0.5;
        stroke(put, (cx - reach, up_base), (cx, up_tip), tc, ink);
        stroke(put, (cx, up_tip), (cx + reach, up_base), tc, ink);
        let dn_base = cy + side * 0.18;
        let dn_tip = y1 - tc * 0.5;
        stroke(put, (cx - reach, dn_base), (cx, dn_tip), tc, ink);
        stroke(put, (cx, dn_tip), (cx + reach, dn_base), tc, ink);
    }
}

/// The inside of a polygon (even-odd), one row of pixels at a time.
fn polygon(put: &mut Put, pts: &[(f32, f32)], col: u32) {
    let (top, bottom) = pts.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
    for y in (top.floor() as i32)..(bottom.ceil() as i32) {
        let yc = y as f32 + 0.5;
        let mut xs: Vec<f32> = (0..pts.len())
            .filter_map(|i| {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                ((a.1 <= yc && b.1 > yc) || (b.1 <= yc && a.1 > yc)).then(|| a.0 + (yc - a.1) / (b.1 - a.1) * (b.0 - a.0))
            })
            .collect();
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        for pair in xs.chunks(2) {
            if let [from, to] = pair {
                put(from.round(), y as f32, to.round(), y as f32 + 1.0, col);
            }
        }
    }
}

/// Draws `icon` centred in `r` in `ink`; `ground` is the colour of the button under it (the eyes and the mouth of the bot and the inside of the browser window are that colour).
pub fn draw(buf: &mut [u32], width: usize, height: usize, icon: Icon, r: Rect, ink: u32, ground: u32) {
    let (w, h) = (r[2] - r[0], r[3] - r[1]);
    let size = w.min(h);
    if size < 8.0 {
        return;
    }
    let (cx, cy) = ((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5);
    let side = (size * 0.56).round().max(8.0);
    let (x0, y0) = ((cx - side * 0.5).round(), (cy - side * 0.5).round());
    let (x1, y1) = (x0 + side, y0 + side);
    let t = (side * 0.16).round().max(2.0); // the stroke
    let mut put = |a: f32, b: f32, c: f32, d: f32, col: u32| {
        // every rectangle is clipped to the button's, so that nothing is ever drawn outside it
        let q = [a.max(r[0]), b.max(r[1]), c.min(r[2]), d.min(r[3])];
        if q[2] > q[0] && q[3] > q[1] {
            fill(buf, width, height, q, col);
        }
    };
    match icon {
        Icon::Plus => {
            let (mx, my) = (cx.round(), cy.round());
            put(x0, my - t * 0.5, x1, my - t * 0.5 + t, ink);
            put(mx - t * 0.5, y0, mx - t * 0.5 + t, y1, ink);
        }
        Icon::Bot => {
            // a robot's head (`M25-P10`): an antenna with a ball on it, a box with an ear on each side, and two square eyes and a mouth cut out of the box in the button's colour
            let ear = (side * 0.10).round().max(2.0);
            let (hx0, hx1) = (x0 + ear, x1 - ear);
            let (hy0, hy1) = ((y0 + side * 0.24).round(), y1);
            let (head_w, head_h) = (hx1 - hx0, hy1 - hy0);
            put(hx0, hy0, hx1, hy1, ink);
            let (ey0, ey1) = ((hy0 + head_h * 0.28).round(), (hy0 + head_h * 0.68).round());
            put(x0, ey0, hx0, ey1, ink);
            put(hx1, ey0, x1, ey1, ink);
            let stem = (side * 0.10).round().max(2.0);
            put((cx - stem * 0.5).round(), (y0 + side * 0.10).round(), (cx - stem * 0.5).round() + stem, hy0 + 1.0, ink); // whole pixels, and one row into the head, so that no row is lost between them
            disc(&mut put, (cx, y0 + side * 0.09), side * 0.09, ink);
            let eye = (side * 0.13).round().max(2.0);
            let eye_top = (hy0 + head_h * 0.24).round();
            for centre in [hx0 + head_w * 0.28, hx0 + head_w * 0.72] {
                put((centre - eye * 0.5).round(), eye_top, (centre - eye * 0.5).round() + eye, eye_top + eye, ground);
            }
            let (mouth_h, mouth_w) = ((side * 0.08).round().max(2.0), (head_w * 0.46).round());
            let mouth_top = (hy0 + head_h * 0.66).round();
            put((cx - mouth_w * 0.5).round(), mouth_top, (cx - mouth_w * 0.5).round() + mouth_w, mouth_top + mouth_h, ground);
        }
        Icon::Browser => {
            // a window: a frame, a title band across the top and a line for the address in it
            let (fy0, fy1) = ((y0 + side * 0.08).round(), (y1 - side * 0.08).round());
            put(x0, fy0, x1, fy1, ink);
            put(x0 + t, fy0 + (side * 0.30).round(), x1 - t, fy1 - t, ground);
            let ay = (fy0 + (side * 0.09).round()).max(fy0 + 1.0);
            put(x0 + (side * 0.30).round(), ay, x1 - t - 1.0, ay + (side * 0.10).round().max(1.0), ground);
        }
        Icon::Account => {
            // a head, and under it the top half of a wider disc for the shoulders, with a gap of the button's colour between them
            disc(&mut put, (cx, y0 + side * 0.24), side * 0.22, ink);
            let (rad, base) = (side * 0.46, y1);
            for i in 0..rad.ceil() as usize {
                let y = (base - rad).round() + i as f32;
                let half = (rad * rad - (base - y - 0.5).powi(2)).max(0.0).sqrt();
                put((cx - half).round(), y, (cx + half).round(), y + 1.0, ink);
            }
        }
        Icon::Claude => {
            // a spark: a hub, long rays up, down, left and right, short ones between
            let (mx, my, d) = (cx.round(), cy.round(), side * 0.36);
            put(x0, my - t * 0.5, x1, my - t * 0.5 + t, ink);
            put(mx - t * 0.5, y0, mx - t * 0.5 + t, y1, ink);
            stroke(&mut put, (cx - d, cy - d), (cx + d, cy + d), t, ink);
            stroke(&mut put, (cx - d, cy + d), (cx + d, cy - d), t, ink);
            disc(&mut put, (cx, cy), side * 0.15, ink);
        }
        Icon::Codex => {
            // `</>`: two chevrons and a slash between them, in a thinner stroke so that the three stay three pieces
            let (tc, a, vh, s, sv) = ((side * 0.10).round().max(2.0), side * 0.20, side * 0.30, side * 0.08, side * 0.40);
            let h = tc * 0.5;
            stroke(&mut put, (x0 + h + a, cy - vh), (x0 + h, cy), tc, ink);
            stroke(&mut put, (x0 + h, cy), (x0 + h + a, cy + vh), tc, ink);
            stroke(&mut put, (x1 - h - a, cy - vh), (x1 - h, cy), tc, ink);
            stroke(&mut put, (x1 - h, cy), (x1 - h - a, cy + vh), tc, ink);
            stroke(&mut put, (cx + s, cy - sv), (cx - s, cy + sv), tc, ink);
        }
        Icon::Local => {
            // a chip: a body with a hollow in it and three pins on each of its four sides
            let inset = (side * 0.20).round();
            let (b0, b1) = ((x0 + inset, y0 + inset), (x1 - inset, y1 - inset));
            put(b0.0, b0.1, b1.0, b1.1, ink);
            put(b0.0 + t, b0.1 + t, b1.0 - t, b1.1 - t, ground);
            let pin = (t * 0.5).round().max(1.0);
            for k in 0..3 {
                let f = (k as f32 + 0.5) / 3.0;
                let (px, py) = ((b0.0 + (b1.0 - b0.0) * f - pin * 0.5).round(), (b0.1 + (b1.1 - b0.1) * f - pin * 0.5).round());
                put(px, y0, px + pin, b0.1, ink);
                put(px, b1.1, px + pin, y1, ink);
                put(x0, py, b0.0, py + pin, ink);
                put(b1.0, py, x1, py + pin, ink);
            }
        }
        Icon::Terminal => {
            // a screen: a body, with the prompt `>_` cut out of it in the button's colour (one piece of ink, as the browser window is)
            let (fy0, fy1) = ((y0 + side * 0.10).round(), (y1 - side * 0.10).round());
            put(x0, fy0, x1, fy1, ink);
            let (mid, tc, ah) = ((fy0 + fy1) * 0.5, (side * 0.10).round().max(2.0), side * 0.17);
            let ax = x0 + side * 0.20;
            stroke(&mut put, (ax, mid - ah), (ax + ah, mid), tc, ground);
            stroke(&mut put, (ax + ah, mid), (ax, mid + ah), tc, ground);
            let uy = (mid + ah - tc * 0.5).round();
            put((x0 + side * 0.50).round(), uy, (x0 + side * 0.80).round(), uy + tc, ground);
        }
        Icon::Agy => {
            // an upward chevron (an apex in the middle, an arm down to each side) with a dot under the apex: the picture is as wide and as tall as the others' box
            let foot_y = y0 + side * 0.62;
            stroke(&mut put, (cx, y0 + t * 0.5), (x0 + t * 0.5, foot_y), t, ink);
            stroke(&mut put, (cx, y0 + t * 0.5), (x1 - t * 0.5, foot_y), t, ink);
            disc(&mut put, (cx, y1 - side * 0.11), side * 0.10, ink);
        }
        Icon::Back | Icon::Forward => {
            // a chevron: two strokes meeting at a tip on the middle row, as wide as it is tall (a `<` or a `>`)
            let (reach, vh) = (side * 0.24, side * 0.44);
            let dir = if icon == Icon::Back { -1.0 } else { 1.0 };
            let (tip, tail) = (cx + dir * reach, cx - dir * reach);
            stroke(&mut put, (tail, cy - vh), (tip, cy), t, ink);
            stroke(&mut put, (tip, cy), (tail, cy + vh), t, ink);
        }
        Icon::Reload => {
            // an arc round the centre from just above the right side, over the top, down the left and under, to just below the right side (the gap is on the right), and an arrowhead at its
            // end pointing up into the gap
            let r = side * 0.40;
            let at = |deg: f32| {
                let a = deg.to_radians();
                (cx + r * a.cos(), cy - r * a.sin())
            };
            let steps = 24;
            for i in 0..steps {
                stroke(&mut put, at(45.0 + 270.0 * i as f32 / steps as f32), at(45.0 + 270.0 * (i + 1) as f32 / steps as f32), t, ink);
            }
            let end = at(315.0);
            let (tip, wing) = ((end.0 + side * 0.04, end.1 - side * 0.34), side * 0.26);
            stroke(&mut put, tip, (end.0 - wing, end.1 - side * 0.04), t, ink);
            stroke(&mut put, tip, (end.0 + wing, end.1 - side * 0.04), t, ink);
        }
        Icon::Check => {
            // a tick: a short stroke down to the bottom, then a long one up to the top right
            stroke(&mut put, (x0 + side * 0.06, y0 + side * 0.54), (x0 + side * 0.38, y0 + side * 0.86), t, ink);
            stroke(&mut put, (x0 + side * 0.38, y0 + side * 0.86), (x1 - side * 0.04, y0 + side * 0.18), t, ink);
        }
        Icon::Cross => {
            // two strokes across the square
            stroke(&mut put, (x0 + side * 0.12, y0 + side * 0.12), (x1 - side * 0.12, y1 - side * 0.12), t, ink);
            stroke(&mut put, (x1 - side * 0.12, y0 + side * 0.12), (x0 + side * 0.12, y1 - side * 0.12), t, ink);
        }
        Icon::Copy => {
            // two sheets, one behind the other: the back one only as an L (its top and left edges), the front one a frame with a hole of the button's colour
            let (w, h) = (side * 0.62, side * 0.74);
            put(x1 - w, y0, x1, y0 + t, ink);
            put(x1 - w, y0, x1 - w + t, y0 + side * 0.22, ink);
            put(x1 - t, y0, x1, y0 + side * 0.22, ink);
            let (fx0, fy0) = (x0, y1 - h);
            put(fx0, fy0, fx0 + w, y1, ink);
            put(fx0 + t, fy0 + t, fx0 + w - t, y1 - t, ground);
        }
        Icon::Paste => {
            // a clipboard: a board with a clip on its top edge, and two lines of text on it in the button's colour
            let top = y0 + side * 0.12;
            put(x0 + side * 0.08, top, x1 - side * 0.08, y1, ink);
            put(cx - side * 0.20, y0, cx + side * 0.20, top + side * 0.14, ink);
            put(cx - side * 0.20 + t * 0.7, y0 + t * 0.7, cx + side * 0.20 - t * 0.7, top + side * 0.14 - t * 0.5, ground);
            let (lx0, lx1) = (x0 + side * 0.24, x1 - side * 0.24);
            for k in 0..2 {
                let ly = (top + side * 0.34 + side * 0.22 * k as f32).round();
                put(lx0, ly, lx1, ly + t * 0.7, ground);
            }
        }
        Icon::Level(lit, of) => {
            // bars on one baseline, each taller than the one before it (the last is the whole box): the first `lit` are solid, the others are a frame of the button's colour inside a frame of ink
            let n = of.clamp(1, 8) as usize;
            let gap = (side * 0.08).round().max(2.0);
            let bar = ((side - gap * (n as f32 - 1.0)) / n as f32).floor().max(2.0);
            let left = (cx - (bar * n as f32 + gap * (n as f32 - 1.0)) * 0.5).round();
            let edge = (bar * 0.28).round().clamp(1.0, t);
            for i in 0..n {
                let (x, top) = (left + i as f32 * (bar + gap), (y1 - (side * (i + 1) as f32 / n as f32).round()).max(y0));
                put(x, top, x + bar, y1, ink);
                if i >= lit as usize {
                    put(x + edge, top + edge, x + bar - edge, y1 - edge, ground);
                }
            }
        }
        Icon::Key => {
            // a ring with a hole of the button's colour at the left, a shaft to the right and two teeth hanging from the shaft's end
            let (rr, ring) = (side * 0.27, (x0 + side * 0.27, cy));
            disc(&mut put, ring, rr, ink);
            disc(&mut put, ring, side * 0.11, ground);
            put(ring.0 + rr * 0.7, cy - t * 0.5, x1, cy - t * 0.5 + t, ink);
            put(x1 - t, cy, x1, cy + side * 0.24, ink);
            put(x1 - side * 0.26 - t, cy, x1 - side * 0.26, cy + side * 0.17, ink);
        }
        Icon::Pencil => {
            // a slanted body from the top right, a point at the bottom left and a line under the point to write on
            let w = side * 0.24;
            stroke(&mut put, (x1 - side * 0.12, y0 + side * 0.12), (x0 + side * 0.36, y1 - side * 0.36), w, ink);
            polygon(&mut put, &[(x0 + side * 0.22, y1 - side * 0.44), (x0 + side * 0.44, y1 - side * 0.22), (x0, y1 - t - 1.0)], ink);
            put(x0 + side * 0.34, y1 - t * 0.8, x1, y1, ink);
        }
        Icon::Star => {
            let (outer, c) = (side * 0.52, (cx, cy + side * 0.05));
            let inner = outer * 0.42;
            let pts: Vec<(f32, f32)> = (0..10)
                .map(|i| {
                    let (a, r) = ((-90.0 + 36.0 * i as f32).to_radians(), if i % 2 == 0 { outer } else { inner });
                    (c.0 + r * a.cos(), c.1 + r * a.sin())
                })
                .collect();
            polygon(&mut put, &pts, ink);
        }
        Icon::Trash | Icon::TrashX => {
            // a lid with a handle over a bin that narrows towards the bottom; the bin has two grooves, or a cross when it also ends the sessions
            let lid_y = y0 + side * 0.16;
            put(x0 + side * 0.04, lid_y, x1 - side * 0.04, lid_y + t, ink);
            put(cx - side * 0.15, y0, cx + side * 0.15, lid_y, ink);
            put(cx - side * 0.15 + t, y0 + t, cx + side * 0.15 - t, lid_y, ground);
            let top = lid_y + t + 1.0;
            polygon(&mut put, &[(x0 + side * 0.12, top), (x1 - side * 0.12, top), (x1 - side * 0.20, y1), (x0 + side * 0.20, y1)], ink);
            let (a, b) = (top + side * 0.14, y1 - side * 0.12);
            if icon == Icon::TrashX {
                stroke(&mut put, (cx - side * 0.15, a), (cx + side * 0.15, b), t * 0.8, ground);
                stroke(&mut put, (cx + side * 0.15, a), (cx - side * 0.15, b), t * 0.8, ground);
            } else {
                put(cx - side * 0.15 - 1.0, a, cx - side * 0.15 + 1.0, b, ground);
                put(cx + side * 0.15 - 1.0, a, cx + side * 0.15 + 1.0, b, ground);
            }
        }
        Icon::Moon => {
            // a crescent: a disc of ink with a second disc of the button's colour taken out of its upper right (the tips are at the top and at the bottom; the whole is nudged right so that it is centred)
            let (c, r1) = ((cx + side * 0.035, cy), side * 0.46);
            disc(&mut put, c, r1, ink);
            disc(&mut put, (c.0 + side * 0.26, c.1 - side * 0.14), side * 0.40, ground);
        }
        Icon::Sun => {
            // a disc and eight rays round it, thinner than the stroke of the others so that the nine pieces stay nine
            let tc = (side * 0.09).round().max(2.0);
            disc(&mut put, (cx, cy), side * 0.20, ink);
            for k in 0..8 {
                let a = (k as f32 * 45.0).to_radians();
                let at = |d: f32| (cx + d * a.cos(), cy - d * a.sin());
                stroke(&mut put, at(side * 0.32), at(side * 0.5 - tc * 0.5), tc, ink);
            }
        }
        Icon::Search => {
            // a lens (a ring with a hole of the button's colour) at the upper left and a handle that runs from it to the lower right
            let (rr, lens) = (side * 0.34, (x0 + side * 0.34, y0 + side * 0.34));
            disc(&mut put, lens, rr, ink);
            disc(&mut put, lens, (rr - t).max(1.0), ground);
            stroke(&mut put, (lens.0 + rr * 0.72, lens.1 + rr * 0.72), (x1 - t * 0.5, y1 - t * 0.5), t * 1.1, ink);
        }
        Icon::Dashboard => {
            // a page (a frame of the button's stroke) with four bars that stand on its floor, each taller than the one before: the counts of the work directory
            put(x0, y0, x1, y0 + t, ink);
            put(x0, y1 - t, x1, y1, ink);
            put(x0, y0, x0 + t, y1, ink);
            put(x1 - t, y0, x1, y1, ink);
            let inner = side - 2.0 * t;
            let bar = ((inner - 5.0) / 4.0).floor().max(1.0);
            for k in 0..4 {
                let bx = (x0 + t + 1.0 + k as f32 * (bar + 1.0)).round();
                let top = (y1 - t - 1.0 - (inner - 2.0) * (0.3 + 0.2 * k as f32)).round();
                put(bx, top, bx + bar, y1 - t - 1.0, ink);
            }
        }
        Icon::Auto => {
            // a disc whose left half is solid and whose right half is a ring: the dark and the light of the desktop in one picture
            let (rad, ring) = (side * 0.46, (side * 0.16).round().max(2.0));
            let inner = rad - ring;
            for i in 0..(2.0 * rad).ceil() as usize {
                let y = (cy - rad).round() + i as f32;
                let dy = y + 0.5 - cy;
                let outer = (rad * rad - dy * dy).max(0.0).sqrt();
                put((cx - outer).round(), y, cx.round(), y + 1.0, ink);
                if dy.abs() < inner {
                    put((cx + (inner * inner - dy * dy).sqrt()).round(), y, (cx + outer).round(), y + 1.0, ink);
                } else {
                    put(cx.round(), y, (cx + outer).round(), y + 1.0, ink);
                }
            }
        }
        Icon::ChatOnly => draw_chat_bubble(&mut put, x0, y0, x1, y1, side, ink, ground, false),
        Icon::ChatDetail => draw_chat_bubble(&mut put, x0, y0, x1, y1, side, ink, ground, true),
        Icon::ChatEvents => draw_events_bubble(&mut put, (x0, y0, x1, y1), side, ink, ground),
        Icon::Fold => draw_fold_toggle(&mut put, x0, y0, x1, y1, cx, cy, side, ink, false),
        Icon::Unfold => draw_fold_toggle(&mut put, x0, y0, x1, y1, cx, cy, side, ink, true),
        Icon::Phone => {
            // the receiver of a telephone, held aslant: the ear and the mouth piece at two corners and the grip bent between them
            let at = |fx: f32, fy: f32| (x0 + side * fx, y0 + side * fy);
            let grip = [at(0.20, 0.24), at(0.27, 0.46), at(0.39, 0.61), at(0.54, 0.73), at(0.76, 0.80)];
            for pair in grip.windows(2) {
                stroke(&mut put, pair[0], pair[1], side * 0.17, ink);
            }
            polygon(&mut put, &[at(0.04, 0.16), at(0.26, 0.02), at(0.44, 0.28), at(0.24, 0.42)], ink);
            polygon(&mut put, &[at(0.58, 0.76), at(0.72, 0.56), at(0.98, 0.74), at(0.84, 0.96)], ink);
        }
        Icon::Ncue => {
            // a framed monitor tile with a crisp ECG/pulse waveform running across its interior
            let (fy0, fy1) = ((y0 + side * 0.08).round(), (y1 - side * 0.08).round());
            let ft = (side * 0.11).round().max(2.0);
            put(x0, fy0, x1, fy1, ink);
            put(x0 + ft, fy0 + ft, x1 - ft, fy1 - ft, ground);
            let (ix0, ix1) = (x0 + ft, x1 - ft);
            let (iy0, iy1) = (fy0 + ft, fy1 - ft);
            let mid = (iy0 + iy1) * 0.5;
            let amp = (iy1 - iy0) * 0.36;
            let pt = (side * 0.09).round().max(1.5);
            let ix = |f: f32| ix0 + (ix1 - ix0) * f;
            let pts = [
                (ix(0.0), mid),
                (ix(0.22), mid),
                (ix(0.33), mid + amp * 0.42),
                (ix(0.48), mid - amp),
                (ix(0.64), mid + amp * 0.82),
                (ix(0.76), mid),
                (ix(1.0), mid),
            ];
            for pair in pts.windows(2) {
                stroke(&mut put, pair[0], pair[1], pt, ink);
            }
        }
        Icon::Dcue => {
            // three stacked storage/catalog tier layers (hot top tier + warm/cold hollow tiers below)
            let (lx, rx) = ((x0 + side * 0.06).round(), (x1 - side * 0.06).round());
            let th = (side * 0.22).round().max(3.0);
            let t = (side * 0.08).round().max(1.0);
            let y_top = (y0 + side * 0.08).round();
            let y_mid = (y0 + side * 0.39).round();
            let y_bot = (y1 - side * 0.08 - th).round();
            // Top tier: solid bar with an indicator notch cut on the right
            put(lx, y_top, rx, y_top + th, ink);
            let dot = (th * 0.42).round().max(1.0);
            let dy = (y_top + (th - dot) * 0.5).round();
            put((rx - th * 0.85).round(), dy, (rx - th * 0.85 + dot).round(), dy + dot, ground);
            // Middle and bottom tiers: framed hollow storage layers
            for ty in [y_mid, y_bot] {
                put(lx, ty, rx, ty + th, ink);
                if th > 2.0 * t {
                    put(lx + t, ty + t, rx - t, ty + th - t, ground);
                }
            }
        }
        Icon::Relay => {
            // a folder-tab frame with bidirectional horizontal arrows going back and forth inside it
            let (ty, by) = ((y0 + side * 0.08).round(), (y1 - side * 0.08).round());
            let tab_h = (side * 0.16).round().max(2.0);
            let ft = (side * 0.10).round().max(2.0);
            put(x0, ty, (x0 + side * 0.44).round(), ty + tab_h, ink);
            let body_top = ty + tab_h - 1.0;
            put(x0, body_top, x1, by, ink);
            let (ix0, iy0, ix1, iy1) = (x0 + ft, body_top + ft, x1 - ft, by - ft);
            put(ix0, iy0, ix1, iy1, ground);
            let ih = (iy1 - iy0).max(1.0);
            let iw = (ix1 - ix0).max(1.0);
            let pad = (iw * 0.16).max(2.0);
            let st = (side * 0.08).round().max(1.5);
            let at_l = ix0 + pad;
            let at_r = ix1 - pad;
            let head = (ih * 0.16).max(2.0);
            let top_y = (iy0 + ih * 0.28).round();
            let bot_y = (iy0 + ih * 0.72).round();
            stroke(&mut put, (at_l, top_y), (at_r, top_y), st, ink);
            stroke(&mut put, (at_r - head, top_y - head * 0.8), (at_r, top_y), st, ink);
            stroke(&mut put, (at_r - head, top_y + head * 0.8), (at_r, top_y), st, ink);
            stroke(&mut put, (at_l, bot_y), (at_r, bot_y), st, ink);
            stroke(&mut put, (at_l + head, bot_y - head * 0.8), (at_l, bot_y), st, ink);
            stroke(&mut put, (at_l + head, bot_y + head * 0.8), (at_l, bot_y), st, ink);
        }
        Icon::Decides => {
            // the ring is open at its upper right, where the arrowhead stands; the tick is thinner than the one of `Check`, which stands alone
            let (r, turn) = (side * 0.42, side * 0.10);
            let on = |deg: f32| (cx + r * deg.to_radians().cos(), cy + r * deg.to_radians().sin());
            for k in 0..28 {
                stroke(&mut put, on(10.0 + 10.0 * k as f32), on(20.0 + 10.0 * k as f32), turn.round().max(1.0), ink);
            }
            let tip = on(-34.0);
            polygon(&mut put, &[(tip.0 - side * 0.27, tip.1 - side * 0.20), (tip.0 + side * 0.10, tip.1 - side * 0.12), (tip.0 - side * 0.16, tip.1 + side * 0.14)], ink);
            stroke(&mut put, (cx - side * 0.20, cy + side * 0.02), (cx - side * 0.05, cy + side * 0.17), t * 0.8, ink);
            stroke(&mut put, (cx - side * 0.05, cy + side * 0.17), (cx + side * 0.20, cy - side * 0.12), t * 0.8, ink);
        }
        Icon::Up => {
            let (reach, vh) = (side * 0.44, side * 0.24);
            stroke(&mut put, (cx - reach, cy + vh), (cx, cy - vh), t, ink);
            stroke(&mut put, (cx, cy - vh), (cx + reach, cy + vh), t, ink);
        }
        Icon::Folder => {
            // a body with a tab on its left shoulder, and a line of the ground's colour where the front begins
            let (top, tab) = ((y0 + side * 0.12).round(), (side * 0.16).round().max(2.0));
            put(x0, top, (x0 + side * 0.42).round(), top + tab, ink);
            put(x0, top + tab, x1, (y1 - side * 0.10).round(), ink);
            let line = (side * 0.07).round().max(1.0);
            put(x0, (top + tab * 2.0).round(), x1, (top + tab * 2.0).round() + line, ground);
        }
        Icon::Sheet | Icon::TextSheet => draw_sheet(&mut put, (x0, y0, x1, y1), side, ink, ground, icon == Icon::TextSheet),
        Icon::Picture | Icon::Film => {
            let (top, end, edge) = ((y0 + side * 0.10).round(), (y1 - side * 0.10).round(), (side * 0.11).round().max(1.0));
            put(x0, top, x1, end, ink);
            put(x0 + edge, top + edge, x1 - edge, end - edge, ground);
            if icon == Icon::Film {
                polygon(&mut put, &[(cx - side * 0.14, cy - side * 0.20), (cx + side * 0.22, cy), (cx - side * 0.14, cy + side * 0.20)], ink);
            } else {
                let foot = end - edge;
                polygon(&mut put, &[(x0 + edge, foot), (x0 + side * 0.40, cy - side * 0.04), (x0 + side * 0.60, cy + side * 0.16), (x0 + side * 0.70, cy + side * 0.08), (x1 - edge, foot)], ink);
                disc(&mut put, (x0 + side * 0.68, top + side * 0.27), side * 0.08, ink);
            }
        }
        Icon::Sound => {
            // two heads joined by a beam over two stems
            let (r, stem) = (side * 0.15, (side * 0.09).round().max(1.0));
            let (left, right) = ((x0 + side * 0.32).round(), x1 - stem);
            let foot = y1 - r;
            for x in [left, right] {
                disc(&mut put, (x + stem - r, foot), r, ink);
                put(x, y0, x + stem, foot, ink);
            }
            put(left, y0, x1, (y0 + side * 0.18).round(), ink);
        }
        Icon::Box => {
            // a lid that is wider than the box under it, and a label on the front
            let (lid, gap) = ((side * 0.26).round(), (side * 0.07).round().max(1.0));
            let (top, end) = ((y0 + side * 0.06).round(), (y1 - side * 0.06).round());
            put(x0, top, x1, top + lid, ink);
            put((x0 + side * 0.07).round(), top + lid + gap, (x1 - side * 0.07).round(), end, ink);
            put((cx - side * 0.16).round(), top + lid + gap * 2.0, (cx + side * 0.16).round(), top + lid + gap * 2.0 + (side * 0.12).round().max(1.0), ground);
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/components/gui-primitives/unit/icons_tests.rs"]
mod tests;

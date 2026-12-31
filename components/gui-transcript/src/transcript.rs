//! Conversation view classification, role coloring, and default control-event filtering (`M04-P02`).
//!
//! Keeps internal host lifecycle records (`[session started]`, `[turn completed]`, `[provider reconnected]`, etc.)
//! intact in durable `.seg` logs and protocol streams while hiding them by default in `lico gui` (`!show_events`),
//! keeping error/warning notes visible, and differentiating human prompts (`>> `), agent responses, tool/command
//! lines (`$ `, `> `, `[tool]`), and errors by ink color and subtle user-row background tinting.

use std::collections::VecDeque;

use cosmic_text::{AttrsList, Color};
use lico_gui_primitives::theme::{tone, ALIKE};

use crate::blocks::{kind_of, Kind};
pub use crate::header::{header_look, HeaderLook};
use crate::TranscriptHost;

// Who speaks to whom, by the colour (the owner's words of 2026-12-27): the agent to the person on the plain ground; another session to this one teal; this session to another one
// pale yellow; the person pale orange, which stands out most. The light look mirrors the lightness and keeps the hue.
pub const USER_INK: Color = Color::rgb(0xFF, 0xD2, 0xAA);
pub const USER_BG: u32 = 0xFF46_260F;
pub const VOICE_INK: Color = Color::rgb(0xFF, 0xC8, 0xE2);
pub const VOICE_LEAD_INK: Color = Color::rgb(0xE8, 0x6C, 0xA8);
pub const VOICE_BG: u32 = 0xFF3A_1A2E;
pub const VOICE_BORDER: u32 = 0xFF6B_3054;
pub const VOICE_RAIL: u32 = 0xFFE8_6CA8;
pub const SENT_INK: Color = Color::rgb(0xF3, 0xE4, 0xA6);
pub const SENT_LEAD_INK: Color = Color::rgb(0xC9, 0xA2, 0x27);
pub const SENT_BG: u32 = 0xFF2E_280A;
pub const SENT_BORDER: u32 = 0xFF5A_4E1A;
pub const SENT_RAIL: u32 = 0xFFC9_A227;
pub const PEER_INK: Color = Color::rgb(0xA7, 0xF3, 0xD0);
pub const PEER_LEAD_INK: Color = Color::rgb(0x38, 0xB2, 0xAC);
pub const PEER_BG: u32 = 0xFF11_292B;
pub const PEER_BORDER: u32 = 0xFF24_5256;
pub const PEER_RAIL: u32 = 0xFF38_B2AC;
pub const AGENT_INK: Color = Color::rgb(0xEA, 0xEE, 0xF5);
pub const TOOL_INK: Color = Color::rgb(0xA5, 0xAE, 0xD4);
pub const TOOL_FOLD_INK: Color = Color::rgb(0xB6, 0xAE, 0xE8);
pub const TOOL_HEAD_INK: Color = Color::rgb(0xDB, 0xD4, 0xFF);
pub const TOOL_BADGE_INK: Color = Color::rgb(0xA7, 0x8B, 0xFA);
pub const CMD_BADGE_INK: Color = Color::rgb(0x5E, 0xEA, 0xD4);
pub const CMD_TEXT_INK: Color = Color::rgb(0xCA, 0xD4, 0xF5);
pub const CMD_OUT_INK: Color = Color::rgb(0xB0, 0xB9, 0xDC);
pub const EXIT_ERR_INK: Color = Color::rgb(0xFF, 0x94, 0x66);
/// Dark on a light green band, in both themes: where Lico let the conversation go on with an empty context (the owner's words of 2026-12-27).
pub const WENT_ON_BG: u32 = ALIKE[0];
pub const WENT_ON_INK: Color = Color::rgb((ALIKE[1] >> 16) as u8, (ALIKE[1] >> 8) as u8, ALIKE[1] as u8);
/// Dark on a sky blue band, in both themes: where the program itself shortened the conversation (the owner's question of 2026-12-28: the two were one colour).
pub const COMPACTED_BG: u32 = ALIKE[2];
pub const COMPACTED_INK: Color = Color::rgb((ALIKE[3] >> 16) as u8, (ALIKE[3] >> 8) as u8, ALIKE[3] as u8);
pub const ERROR_INK: Color = Color::rgb(0xF4, 0x8C, 0x6C);
pub const TOOL_FOLD_BG: u32 = 0xFF16_1426;
pub const TOOL_HEAD_BG: u32 = 0xFF1D_1934;
pub const TOOL_HEAD_RAIL: u32 = 0xFF9B_8AFB;
pub const CMD_BG: u32 = 0xFF12_1020;
pub const CMD_BORDER: u32 = 0xFF2E_2852;
pub const CMD_RAIL: u32 = 0xFF7C_6CF6;
pub const CMD_ERR_BG: u32 = 0xFF25_1517;
pub const CMD_ERR_BORDER: u32 = 0xFF4C_262A;
pub const CMD_ERR_RAIL: u32 = 0xFFE5_6B55;
pub const RESPONSE_BG: u32 = 0xFF17_1A1A;

pub const STYLE_MASK: u16 = 0x000F;
pub const STYLE_AGENT: u16 = 0;
pub const STYLE_USER: u16 = 1;
pub const STYLE_CMD: u16 = 2;
pub const STYLE_TOOL: u16 = 3;
pub const STYLE_CMD_OUT: u16 = 4;
pub const STYLE_EXIT_ERR: u16 = 5;
pub const STYLE_ERROR: u16 = 6;
pub const STYLE_TOOL_FOLD: u16 = 7;
pub const STYLE_TOOL_HEAD: u16 = 8;
pub const STYLE_COMPACTED: u16 = 9;
pub const STYLE_WENT_ON: u16 = 10;
pub const STYLE_VOICE: u16 = 11;

pub const ROLE_USER_BG: u16 = 1 << 4;
pub const ROLE_PEER_BG: u16 = 1 << 5;
pub const ROLE_BOX: u16 = 1 << 6;
pub const ROLE_BOX_TOP: u16 = 1 << 7;
pub const ROLE_BOX_BOT: u16 = 1 << 8;
pub const ROLE_ERR_ROW: u16 = 1 << 9;
pub const ROLE_TOOL_FOLDED: u16 = 1 << 10;
pub const ROLE_TOOL_HEAD: u16 = 1 << 11;
/// The line of a block of the person, a peer or the agent that the person folded (`M24-P11c`): it keeps the role of the block's first line.
pub const ROLE_BLOCK_FOLDED: u16 = 1 << 12;
/// A line of what this session sent to another one (M33-P14).
pub const ROLE_SENT_BG: u16 = 1 << 13;
/// A line of what the person dictated by voice (`[voice]`).
pub const ROLE_VOICE_BG: u16 = 1 << 14;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LineKind {
    ControlEvent,
    ErrorNote,
    /// The conversation was shortened, or goes on with an empty context.
    Compacted,
    WentOn,
    User,
    Sent,
    Tool,
    Agent,
}

fn fold_marker(note: &str) -> bool {
    let digits = note.chars().take_while(char::is_ascii_digit).count();
    note.starts_with("a long line is cut") || (digits > 0 && note[digits..].starts_with(" more line"))
}

/// Classify a transcript record. Lines forged by an agent (`[agent] ...`) are always `LineKind::Agent`.
pub fn classify(text: &str) -> LineKind {
    if text.starts_with(lico_text::leads::TAG) {
        return LineKind::Agent;
    }
    if let Some((note, after)) = text.strip_prefix('[').and_then(|s| s.split_once(']')) {
        if after.is_empty() || after.starts_with(' ') {
            if matches!(
                note,
                "session started"
                    | "session closed"
                    | "provider reconnected"
                    | "provider disconnected"
                    | "turn started"
                    | "turn completed"
                    | "waiting for the person"
                    | "exit 0"
                    | "account changed"
                    | "peer turn started"
                    | "peer reply"
                    | "host notice"
                    | "person"
                    | "voice"
                    | "call summary"
                    | "continued yes"
                    | "continued no"
            ) {
                return LineKind::ControlEvent;
            }
            match note {
                "compacted" => return LineKind::Compacted,
                "new context" => return LineKind::WentOn,
                _ => {}
            }
            if matches!(note, "error" | "tool error" | "not compacted" | "input refused" | "account issue" | "turn interrupted" | "turn stopped")
                || note.starts_with("turn failed")
                || note.starts_with("log recovered:")
                || note.starts_with("exit ")
            {
                return LineKind::ErrorNote;
            }
            if matches!(note, "tool" | "patch" | "auto-allowed") || is_named_tool_note(note) || fold_marker(note) {
                return LineKind::Tool;
            }
        }
    }
    if text == ">>" || text.starts_with(">> ") {
        LineKind::User
    } else if text == "<<" || text.starts_with("<< ") {
        LineKind::Sent
    } else if text == "$" || text.starts_with("$ ") || text == ">" || text.starts_with("> ") {
        LineKind::Tool
    } else {
        LineKind::Agent
    }
}

pub fn is_hidden_control(text: &str) -> bool {
    classify(text) == LineKind::ControlEvent
}

pub fn is_user_prompt(text: &str) -> bool {
    classify(text) == LineKind::User && header_look(text).is_none()
}

fn ends_turn(text: &str) -> bool {
    matches!(text, "[turn completed]" | "[turn interrupted]" | "[turn stopped]" | "[session closed]" | "[provider disconnected]" | "[turn failed]") || text.starts_with("[turn failed] ") || text.starts_with("[turn failed ")
}

fn is_exit_note(text: &str) -> bool {
    if let Some((note, after)) = text.strip_prefix('[').and_then(|s| s.split_once(']')) {
        (after.is_empty() || after.starts_with(' ')) && (note == "exit 0" || note.starts_with("exit "))
    } else {
        false
    }
}

fn is_named_tool_note(note: &str) -> bool {
    note.starts_with("tool ") && note != "tool error" && !note[5..].trim().is_empty()
}

fn named_tool_bracket_end(text: &str) -> Option<usize> {
    let rest = text.strip_prefix("[tool ")?;
    let close = rest.find(']')?;
    let name = &rest[..close];
    let after = &rest[close + 1..];
    if name == "error" || name.trim().is_empty() || !(after.is_empty() || after.starts_with(' ')) {
        return None;
    }
    Some(6 + close + 1)
}

fn is_named_tool_refused(text: &str) -> bool {
    named_tool_bracket_end(text)
        .is_some_and(|end| &text[end..] == " refused" || text[end..].starts_with(" refused "))
}

fn pill_named_tool_badge_end(text: &str) -> Option<usize> {
    let rest = text.strip_prefix("\u{25b8} ").or_else(|| text.strip_prefix("\u{25be} "))?;
    let prefix_len = text.len() - rest.len();
    Some(prefix_len + named_tool_bracket_end(rest)?)
}

fn is_tool_error_note(text: &str) -> bool {
    text == "[tool error]" || text.starts_with("[tool error] ")
}

/// A line that begins a step of the agent's work: a command, a tool, a change of a file.
pub fn starts_new_card(text: &str) -> bool {
    text == "$"
        || text.starts_with("$ ")
        || text == "[tool]"
        || text.starts_with("[tool] ")
        || named_tool_bracket_end(text).is_some()
        || text == "[patch]"
        || text.starts_with("[patch] ")
        || text.starts_with("[auto-allowed] ") // what the host allowed the program of itself (agy, M31-P07s): a step of its work, as the tool line that follows it
}

pub fn default_role(text: &str) -> u16 {
    if is_exit_note(text) {
        if classify(text) == LineKind::ErrorNote {
            STYLE_EXIT_ERR | ROLE_BOX | ROLE_ERR_ROW
        } else {
            STYLE_TOOL | ROLE_BOX
        }
    } else if is_tool_error_note(text) || is_named_tool_refused(text) {
        STYLE_EXIT_ERR | ROLE_BOX | ROLE_ERR_ROW
    } else if text == "$" || text.starts_with("$ ") {
        STYLE_CMD | ROLE_BOX
    } else {
        match classify(text) {
            LineKind::User => {
                if matches!(header_look(text), Some(HeaderLook::Session(_))) {
                    STYLE_USER | ROLE_PEER_BG
                } else if is_user_prompt(text) {
                    STYLE_USER | ROLE_USER_BG
                } else {
                    STYLE_USER
                }
            }
            LineKind::Sent => STYLE_AGENT | ROLE_SENT_BG,
            LineKind::Tool => STYLE_TOOL | ROLE_BOX,
            LineKind::ControlEvent => STYLE_TOOL,
            LineKind::ErrorNote => STYLE_ERROR,
            LineKind::Compacted => STYLE_COMPACTED,
            LineKind::WentOn => STYLE_WENT_ON,
            LineKind::Agent => STYLE_AGENT,
        }
    }
}

/// Where the paragraph `@NAME text` that begins at line `at` ends, when it was sent to that session as a message: the lines of it that was delivered follow as a block of their own, and the same
/// words twice would leave the person to guess which of the two is for them. One that was not sent (no such session, or the turn still runs) stays the agent's words.
fn sent_mention_end(view_lines: &VecDeque<(i64, String)>, at: usize, raw_end: usize) -> Option<usize> {
    let named = view_lines[at].1.strip_prefix('@')?.trim_start_matches(['"', '\'']);
    let rest = || view_lines.iter().enumerate().take(raw_end.min(at + 2000)).skip(at + 1).map(|(i, (_, text))| (i, text.as_str()));
    let begins_input = |t: &str| matches!(t, "[turn started]" | "[peer turn started]" | "[peer reply]" | "[host notice]" | "[person]" | "[voice]") || is_user_prompt(t);
    rest().take_while(|(_, t)| !begins_input(t)).find(|(_, t)| matches!(header_look(t), Some(HeaderLook::Sent(name)) if named.starts_with(&t[name.clone()])))?;
    let ends = |t: &str| t.trim().is_empty() || t.starts_with('@') || t.starts_with("```") || t.starts_with("~~~") || classify(t) != LineKind::Agent;
    rest().find(|(_, t)| ends(t)).map(|(i, _)| i)
}

/// Scan `view_lines[..raw_end]` in raw order (so hidden `[exit 0]` still closes an open `$ <cmd>` output span) and return
/// visible transcript entries `(raw_idx, seq, text, role)` with contiguous per-invocation command/tool card borders (`ROLE_BOX_*`).
pub fn compute_visible_transcript(
    view_lines: &VecDeque<(i64, String)>,
    raw_end: usize,
    show_events: bool,
) -> Vec<(usize, i64, String, u16)> {
    compute_visible_transcript_with(view_lines, raw_end, show_events, &())
}

/// Same as `compute_visible_transcript`, delegating host-side `[call done]` marker stripping to `host`.
pub fn compute_visible_transcript_with(
    view_lines: &VecDeque<(i64, String)>,
    raw_end: usize,
    show_events: bool,
    host: &dyn TranscriptHost,
) -> Vec<(usize, i64, String, u16)> {
    let mut out: Vec<(usize, i64, String, u16)> = Vec::new();
    let mut in_cmd = false;
    // The open `$` card's output is of one of two shapes: plain lines closed by an `[exit N]` note (Codex), or result lines that all begin with `> ` and no exit note (Claude, agy).
    // The first line after the command tells which; after result lines a plain line is the agent's own, not the command's.
    let mut cmd_results: Option<bool> = None;
    let mut in_peer_turn = false;
    let mut in_peer_echo = false;
    let mut in_host_notice = false;
    let mut in_peer_card = false;
    let mut in_voice = false;
    let mut persons_turn = false; // the turn that runs answers the person, whoever writes into it: what is said in it stays seen
    let starts_peer_card = |t: &str| matches!(header_look(t), Some(HeaderLook::Session(_)));
    let is_echo_line = |t: &str| {
        !t.starts_with(lico_text::leads::TAG)
            && (t == ">>"
                || t.starts_with(">> ")
                || t.strip_prefix('[')
                    .and_then(|s| s.split_once(']'))
                    .is_some_and(|(note, after)| (after.is_empty() || after.starts_with(' ')) && fold_marker(note)))
    };
    let mut skip_to = 0;
    for (i, (seq, text)) in view_lines.iter().take(raw_end).enumerate() {
        if i < skip_to {
            continue;
        }
        if matches!(classify(text), LineKind::Sent | LineKind::Compacted | LineKind::WentOn) {
            // also in the turn of a peer, whose own lines are hidden: to whom the session wrote, and that it was shortened, is always seen
            (in_cmd, in_peer_card, in_peer_echo, in_host_notice, in_voice) = (false, false, false, false, false);
            in_peer_turn &= !persons_turn;
            out.push((i, *seq, text.clone(), default_role(text)));
            continue;
        }
        if !text.starts_with(lico_text::leads::TAG) {
            if text == "[peer turn started]" {
                in_peer_turn = true;
                in_peer_echo = true;
                in_host_notice = false;
                in_peer_card = false;
                in_cmd = false;
                in_voice = false;
                if !show_events {
                    continue;
                }
            } else if text == "[person]" {
                // the words of the person come next, right after those of another session or of the host
                (in_peer_turn, in_peer_echo, in_host_notice, in_peer_card, in_cmd, in_voice) = (false, false, false, false, false, false);
                if !show_events {
                    continue;
                }
            } else if text == "[voice]" {
                // voice-dictated words of the person come next, with their own durable transcript class
                (in_peer_turn, in_peer_echo, in_host_notice, in_peer_card, in_cmd, in_voice) = (false, false, false, false, false, true);
                if !show_events {
                    continue;
                }
            } else if text == "[host notice]" {
                in_host_notice = true;
                in_peer_card = false;
                in_cmd = false;
                in_voice = false;
                if !show_events {
                    continue;
                }
            } else if text == "[peer reply]" {
                in_host_notice = false;
                in_peer_card = false;
                in_cmd = false;
                in_voice = false;
                if !show_events {
                    continue;
                }
            }
        }
        if in_host_notice {
            if is_echo_line(text) {
                if !show_events {
                    continue;
                }
            } else {
                in_host_notice = false;
            }
        }
        let ends_turn = ends_turn(text);
        if ends_turn {
            persons_turn = false;
            in_voice = false;
        }
        if in_peer_turn {
            if in_peer_echo && !is_echo_line(text) {
                in_peer_echo = false;
                in_peer_turn = !persons_turn;
            }
        }
        if in_peer_turn {
            if !in_peer_echo && is_user_prompt(text) {
                in_peer_turn = false;
            } else {
                if ends_turn {
                    in_peer_turn = false;
                    in_peer_echo = false;
                    in_cmd = false;
                    if !show_events {
                        continue;
                    }
                } else if !show_events {
                    if in_peer_echo && starts_peer_card(text) {
                        out.push((i, *seq, text.clone(), STYLE_USER | ROLE_PEER_BG)); // who wrote, and when: what was written and what is done for it are in the Call Room
                    }
                    continue;
                }
            }
        }
        let kind = classify(text);
        persons_turn |= kind == LineKind::User && !in_peer_card && !in_host_notice && header_look(text).is_none();
        if is_exit_note(text) {
            in_cmd = false;
            in_peer_card = false;
            in_voice = false;
            if !show_events && kind == LineKind::ControlEvent {
                continue;
            }
            let role = if kind == LineKind::ErrorNote {
                STYLE_EXIT_ERR | ROLE_BOX | ROLE_ERR_ROW
            } else {
                STYLE_TOOL | ROLE_BOX
            };
            out.push((i, *seq, text.clone(), role));
            continue;
        }
        if !show_events && kind == LineKind::ControlEvent {
            in_cmd = false;
            in_peer_card = false;
            in_voice = false;
            continue;
        }
        if starts_peer_card(text) {
            in_cmd = false;
            in_peer_card = true;
            in_voice = false;
            out.push((i, *seq, text.clone(), STYLE_USER | ROLE_PEER_BG));
            continue;
        }
        if in_peer_card {
            if is_echo_line(text) && header_look(text).is_none() {
                let shown_text = if !show_events && kind != LineKind::Tool {
                    let Some(cleaned) = host.strip_call_done_display_line(text) else { continue };
                    cleaned
                } else {
                    text.clone()
                };
                let style = if kind == LineKind::Tool { STYLE_TOOL } else { STYLE_USER };
                out.push((i, *seq, shown_text, style | ROLE_PEER_BG));
                continue;
            }
            in_peer_card = false;
        }
        if !show_events && !in_cmd && text.starts_with('@') {
            if let Some(end) = sent_mention_end(view_lines, i, raw_end) {
                skip_to = end;
                continue;
            }
        }
        let mut display_text = text.clone();
        if !show_events && !in_cmd && kind == LineKind::Agent && !text.starts_with(lico_text::leads::TAG) {
            let Some(cleaned) = host.strip_call_done_display_line(text) else { continue };
            display_text = cleaned;
        }
        let role = if text == "$" || text.starts_with("$ ") {
            in_cmd = true;
            cmd_results = None;
            in_voice = false;
            STYLE_CMD | ROLE_BOX
        } else if is_named_tool_refused(text) {
            in_cmd = false;
            in_voice = false;
            STYLE_EXIT_ERR | ROLE_BOX | ROLE_ERR_ROW
        } else if kind == LineKind::Tool {
            if starts_new_card(text) {
                in_cmd = false;
            } else if in_cmd && cmd_results.is_none() {
                cmd_results = Some(text == ">" || text.starts_with("> "));
            }
            in_voice = false;
            STYLE_TOOL | ROLE_BOX
        } else if is_tool_error_note(text) {
            in_cmd = false;
            in_voice = false;
            STYLE_EXIT_ERR | ROLE_BOX | ROLE_ERR_ROW
        } else if in_cmd && kind == LineKind::Agent && cmd_results != Some(true) {
            cmd_results = Some(false);
            in_voice = false;
            STYLE_CMD_OUT | ROLE_BOX
        } else if in_voice && is_user_prompt(text) {
            in_cmd = false;
            STYLE_VOICE | ROLE_VOICE_BG
        } else {
            in_cmd = false;
            if text != "[voice]" {
                in_voice = false;
            }
            default_role(text)
        };
        out.push((i, *seq, display_text, role));
    }
    assign_card_borders(&mut out, starts_peer_card);
    out
}

fn assign_card_borders(out: &mut [(usize, i64, String, u16)], starts_peer_card: impl Fn(&str) -> bool) {
    for idx in 0..out.len() {
        if out[idx].3 & ROLE_BOX != 0 {
            let prev_same = idx > 0 && (out[idx - 1].3 & ROLE_BOX != 0) && !starts_new_card(&out[idx].2);
            let next_same = idx + 1 < out.len() && (out[idx + 1].3 & ROLE_BOX != 0) && !starts_new_card(&out[idx + 1].2);
            set_border_bits(&mut out[idx].3, !prev_same, !next_same);
        } else if out[idx].3 & ROLE_PEER_BG != 0 {
            let prev_same = idx > 0 && (out[idx - 1].3 & ROLE_PEER_BG != 0) && !starts_peer_card(&out[idx].2);
            let next_same = idx + 1 < out.len() && (out[idx + 1].3 & ROLE_PEER_BG != 0) && !starts_peer_card(&out[idx + 1].2);
            set_border_bits(&mut out[idx].3, !prev_same, !next_same);
        } else if out[idx].3 & ROLE_SENT_BG != 0 {
            let starts = |t: &str| header_look(t).is_some();
            let prev_same = idx > 0 && (out[idx - 1].3 & ROLE_SENT_BG != 0) && !starts(&out[idx].2);
            let next_same = idx + 1 < out.len() && (out[idx + 1].3 & ROLE_SENT_BG != 0) && !starts(&out[idx + 1].2);
            set_border_bits(&mut out[idx].3, !prev_same, !next_same);
        } else if out[idx].3 & ROLE_VOICE_BG != 0 {
            let prev_same = idx > 0 && (out[idx - 1].3 & ROLE_VOICE_BG != 0);
            let next_same = idx + 1 < out.len() && (out[idx + 1].3 & ROLE_VOICE_BG != 0);
            set_border_bits(&mut out[idx].3, !prev_same, !next_same);
        }
    }
}

fn set_border_bits(role: &mut u16, top: bool, bot: bool) {
    if top {
        *role |= ROLE_BOX_TOP;
    } else {
        *role &= !ROLE_BOX_TOP;
    }
    if bot {
        *role |= ROLE_BOX_BOT;
    } else {
        *role &= !ROLE_BOX_BOT;
    }
}

/// Keeps only conversation lines (human prompts, peer cards, assistant replies, and non-tool error notes),
/// hiding all tool, shell command, patch, and pane execution cards (`ROLE_BOX`).
pub fn filter_chat_only(entries: Vec<(usize, i64, String, u16)>) -> Vec<(usize, i64, String, u16)> {
    entries.into_iter().filter(|e| e.3 & ROLE_BOX == 0).collect()
}

/// What the look of a line has besides its style: the same words of another session, or sent to one, have their own colours (M33-P14).
pub fn whose(role: u16) -> u8 {
    match kind_of(role) {
        crate::blocks::Kind::Peer => 64,
        crate::blocks::Kind::Sent => 128,
        _ => 0,
    }
}

/// Apply role-specific ink color to a shaped `AttrsList` while keeping every per-character font span intact.
pub fn tint(list: AttrsList, text: &str) -> AttrsList {
    tint_role(list, text, default_role(text))
}

fn badge_span(style: u16, is_peer: bool, text: &str) -> Option<(usize, Color)> {
    match style {
        STYLE_USER if is_peer && (text.starts_with(">> ") || text == ">>") => Some((2, PEER_LEAD_INK)),
        STYLE_VOICE if text.starts_with(">> ") || text == ">>" => Some((2, VOICE_LEAD_INK)),
        STYLE_CMD if text.starts_with("$ ") || text == "$" => Some((1, CMD_BADGE_INK)),
        STYLE_TOOL if text.starts_with("[tool]") => Some((6, TOOL_BADGE_INK)),
        STYLE_TOOL if text.starts_with("[patch]") => Some((7, TOOL_BADGE_INK)),
        STYLE_TOOL if text.starts_with("[auto-allowed]") => Some((14, TOOL_BADGE_INK)),
        STYLE_TOOL if text.starts_with("> ") || text == ">" => Some((1, TOOL_BADGE_INK)),
        STYLE_TOOL => named_tool_bracket_end(text).map(|end| (end, TOOL_BADGE_INK)),
        STYLE_TOOL_FOLD | STYLE_TOOL_HEAD | STYLE_EXIT_ERR
            if text.starts_with("\u{25b8} [tool]") || text.starts_with("\u{25be} [tool]") =>
        {
            Some((10, TOOL_BADGE_INK))
        }
        STYLE_TOOL_FOLD | STYLE_TOOL_HEAD | STYLE_EXIT_ERR
            if text.starts_with("\u{25b8} [patch]") || text.starts_with("\u{25be} [patch]") =>
        {
            Some((11, TOOL_BADGE_INK))
        }
        STYLE_TOOL_FOLD | STYLE_TOOL_HEAD | STYLE_EXIT_ERR
            if text.starts_with("\u{25b8} $") || text.starts_with("\u{25be} $") =>
        {
            Some((5, CMD_BADGE_INK))
        }
        STYLE_TOOL_FOLD | STYLE_TOOL_HEAD | STYLE_EXIT_ERR => {
            if let Some(end) = pill_named_tool_badge_end(text) {
                Some((end, TOOL_BADGE_INK))
            } else if text.starts_with("\u{25b8} ") || text.starts_with("\u{25be} ") {
                Some((3, TOOL_BADGE_INK))
            } else {
                None
            }
        }
        _ => None,
    }
}

pub fn tint_role(list: AttrsList, text: &str, role: u16) -> AttrsList {
    if header_look(text).is_some() {
        return list; // transfer headers keep their dimmed + lit-sender look from `sendto::tint`
    }
    let style = role & STYLE_MASK;
    let is_peer = role & ROLE_PEER_BG != 0;
    let col = match style {
        _ if role & ROLE_BLOCK_FOLDED != 0 => TOOL_FOLD_INK,
        _ if role & ROLE_SENT_BG != 0 => SENT_INK,
        STYLE_USER if is_peer => PEER_INK,
        STYLE_USER => USER_INK,
        STYLE_VOICE => VOICE_INK,
        STYLE_CMD => CMD_TEXT_INK,
        STYLE_TOOL => TOOL_INK,
        STYLE_CMD_OUT => CMD_OUT_INK,
        STYLE_EXIT_ERR => EXIT_ERR_INK,
        STYLE_ERROR => ERROR_INK,
        STYLE_COMPACTED => COMPACTED_INK,
        STYLE_WENT_ON => WENT_ON_INK,
        STYLE_TOOL_FOLD => TOOL_FOLD_INK,
        STYLE_TOOL_HEAD => TOOL_HEAD_INK,
        _ => AGENT_INK,
    };
    let badge = if role & ROLE_SENT_BG != 0 { text.starts_with("<<").then_some((2, SENT_LEAD_INK)) } else { badge_span(style, is_peer, text) };
    let mut out = AttrsList::new(&list.defaults().color(col));
    for (range, attrs) in list.spans_iter() {
        out.add_span(range.clone(), &attrs.as_attrs().color(col));
    }
    if let Some((end, bcol)) = badge.filter(|&(e, _)| e <= text.len()) {
        out.add_span(0..end, &list.defaults().color(bcol));
    }
    out
}

/// What the decorations leave room for and add (`M24-P11b`): the width of the gutter at the right (the blocks end where it begins) and whether the agent's own text has a band.
#[derive(Clone, Copy, Default)]
pub struct Look {
    pub gutter: usize,
    pub response: bool,
}

/// Target pixel buffer and layout bounds for `paint_transcript_decorations`.
pub struct Canvas<'a> {
    pub buf: &'a mut [u32],
    pub width: usize,
    pub height: usize,
    pub list_w: usize,
    pub scale: f32,
    pub top_y: i32,
    pub hint_y: i32,
}

/// Paint user prompt backgrounds (`USER_BG`), voice-dictated prompt cards (`VOICE_BG`), what another session wrote (`PEER_BG`) and what was sent to one (`SENT_BG`), and bordered command/tool execution cards (`CMD_BG`).
/// During `scroll::Shift` (`cleared == Some(rows)`), only newly cleared pixel rows are painted and card borders test unclipped `raw_r0`/`raw_r1`
/// so shifted pixels match full repaints pixel-for-pixel.
pub fn paint_transcript_decorations(
    canvas: Canvas<'_>,
    hit_lines: &[(f32, f32, usize, u16)],
    cleared: Option<&[(i32, i32)]>,
    look: Look,
) {
    let Canvas { buf, width, height, list_w, scale, top_y, hint_y } = canvas;
    let x0 = list_w.min(width);
    if x0 >= width {
        return;
    }
    let s = scale.max(1.0);
    let pad_l = (1.0 * s).round() as usize;
    let pad_r = (2.0 * s).round() as usize;
    let rail_w = (2.0 * s).round().max(2.0) as usize;
    let edge = width.saturating_sub(look.gutter).max(x0); // what the blocks cover ends where the gutter begins
    let bx0 = (x0 + pad_l).min(width);
    let bx1 = edge.saturating_sub(pad_r).max(bx0);
    for &(y0, y1, _raw_idx, role) in hit_lines {
        let reply = look.response && kind_of(role) == Kind::Response;
        let shorter = match role & (STYLE_MASK | ROLE_BLOCK_FOLDED) {
            STYLE_COMPACTED => Some(COMPACTED_BG),
            STYLE_WENT_ON => Some(WENT_ON_BG),
            _ => None,
        };
        if role & (ROLE_USER_BG | ROLE_VOICE_BG | ROLE_PEER_BG | ROLE_SENT_BG | ROLE_BOX) == 0 && !reply && shorter.is_none() {
            continue;
        }
        let raw_r0 = y0.floor() as i32;
        let raw_r1 = y1.floor() as i32;
        let r0 = raw_r0.max(top_y).max(0);
        let r1 = raw_r1.min(hint_y).min(height as i32);
        for py in r0..r1 {
            if let Some(ranges) = cleared {
                if !ranges.iter().any(|&(a, b)| py >= a && py < b) {
                    continue;
                }
            }
            let row_start = py as usize * width;
            if role & ROLE_USER_BG != 0 {
                buf[row_start + x0..row_start + edge].fill(tone(USER_BG));
            } else if let Some(ground) = shorter {
                buf[row_start + x0..row_start + edge].fill(tone(ground));
            } else if reply {
                buf[row_start + x0..row_start + edge].fill(tone(RESPONSE_BG));
            } else if role & (ROLE_PEER_BG | ROLE_SENT_BG | ROLE_VOICE_BG) != 0 {
                let (ground, border, rail) = if role & ROLE_SENT_BG != 0 {
                    (SENT_BG, SENT_BORDER, SENT_RAIL)
                } else if role & ROLE_VOICE_BG != 0 {
                    (VOICE_BG, VOICE_BORDER, VOICE_RAIL)
                } else {
                    (PEER_BG, PEER_BORDER, PEER_RAIL)
                };
                if bx0 < bx1 {
                    let top_edge = (role & ROLE_BOX_TOP != 0) && py == raw_r0;
                    let bot_edge = (role & ROLE_BOX_BOT != 0) && py == raw_r1 - 1;
                    buf[row_start + bx0..row_start + bx1].fill(tone(if top_edge || bot_edge { border } else { ground }));
                    let rx1 = (bx0 + rail_w).min(bx1);
                    buf[row_start + bx0..row_start + rx1].fill(tone(rail));
                    if bx1 > bx0 + 1 {
                        buf[row_start + bx1 - 1] = tone(border);
                    }
                }
            } else if role & ROLE_BOX != 0 && bx0 < bx1 {
                let err_row = role & ROLE_ERR_ROW != 0;
                let head_row = role & ROLE_TOOL_HEAD != 0;
                let folded_row = role & ROLE_TOOL_FOLDED != 0;
                let top_edge = (role & ROLE_BOX_TOP != 0) && py == raw_r0;
                let bot_edge = (role & ROLE_BOX_BOT != 0) && py == raw_r1 - 1;
                let bdr = if err_row { CMD_ERR_BORDER } else { CMD_BORDER };
                let fill_col = if top_edge || bot_edge {
                    bdr
                } else if err_row {
                    CMD_ERR_BG
                } else if head_row {
                    TOOL_HEAD_BG
                } else if folded_row {
                    TOOL_FOLD_BG
                } else {
                    CMD_BG
                };
                buf[row_start + bx0..row_start + bx1].fill(tone(fill_col));
                let rx1 = (bx0 + rail_w).min(bx1);
                let rail_col = if err_row {
                    CMD_ERR_RAIL
                } else if head_row {
                    TOOL_HEAD_RAIL
                } else {
                    CMD_RAIL
                };
                buf[row_start + bx0..row_start + rx1].fill(tone(rail_col));
                if bx1 > bx0 + 1 {
                    buf[row_start + bx1 - 1] = tone(bdr);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/components/gui-transcript/unit/transcript_look_tests.rs"]
mod look_tests;

#[cfg(test)]
#[path = "../../../tests/components/gui-transcript/unit/transcript_tests.rs"]
mod tests;

//! Text a person did not type (M24-P08). A chat's records keep more than the person's words: Claude Code stores a slash command as markup
//! (`<command-name>/model</command-name>`) and its output as another record, background tasks and teammates leave notices, and Orca types a wake-up
//! sentence into an agent's terminal (`You have 1 orchestration message. Run `orca orchestration check`.`), which the agent's own record then keeps as a prompt.
//! None of that is a message of the chat: it is not the title of a card, not a turn of its count and not a line of the transcript shown when it is resumed.
//! This module only judges text; it reads no file and knows no other module, so every reader of a chat can use the same rule.

/// Records that begin like this were written by a program, not typed: a command's output, error and caveat, a background task's notice, a relay from a teammate.
const MARKUP: &[&str] = &["<local-command-", "<task-notification>", "<teammate-message"];

/// Orca's wake-up sentence: `You have`, a number, ` orchestration message` (also `messages`), and whatever follows it (a preview of the message, written by someone else).
pub fn orchestration_wakeup(text: &str) -> bool {
    let Some(rest) = text.trim_start().strip_prefix("You have ") else { return false };
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    digits > 0 && rest[digits..].starts_with(" orchestration message")
}

/// Whether a line begins the record of a slash command (`<command-name>`, `<command-message>`, `<command-args>`).
fn command_markup(text: &str) -> bool {
    text.trim_start().starts_with("<command-")
}

/// What is between `open` and `close` in `text`, the first time.
fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let from = text.find(open)? + open.len();
    let len = text[from..].find(close)?;
    Some(&text[from..from + len])
}

/// Whether a user record was written by a program whatever follows its beginning: Orca's wake-up sentence, or the markup of a program. The beginning of the
/// record is enough to say so, which is what a reader has that got only a part of a long record (the word search on another computer).
pub fn written_by_a_program(text: &str) -> bool {
    let head = text.trim_start();
    orchestration_wakeup(head) || MARKUP.iter().any(|m| head.starts_with(m))
}

/// The words of a user record that stand for the person, or `None` when there are none: markup and the wake-up sentence are not words, a command with words after
/// its name is the line the person typed (`/orchestration fix the bug`), a command without words (`/model`) is a control and says nothing. Any other text is kept as it is.
pub fn person_text(text: &str) -> Option<String> {
    let head = text.trim_start();
    if written_by_a_program(head) {
        return None;
    }
    if command_markup(head) {
        let args = between(head, "<command-args>", "</command-args>")?.trim();
        let name = between(head, "<command-name>", "</command-name>")?.trim();
        if args.is_empty() || name.is_empty() {
            return None;
        }
        return Some(format!("{}{name} {args}", if name.starts_with('/') { "" } else { "/" }));
    }
    Some(text.to_string())
}

/// Whether a line of a prompt can never be the title of a chat: a slash command (`/model sonnet`), a line the host wrote (`[from session …]`, `[a long line …]`),
/// the markup of a program, Orca's wake-up sentence. The line is trimmed.
pub fn not_a_title_line(line: &str) -> bool {
    line.starts_with('/')
        || line.starts_with("[from session ")
        || line.starts_with("[a long line ")
        || command_markup(line)
        || MARKUP.iter().any(|m| line.starts_with(m))
        || orchestration_wakeup(line)
}

#[cfg(test)]
#[path = "../../../tests/components/sayings/unit/injected__tests.rs"]
mod tests;

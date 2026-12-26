//! The commands that Codex leaves running when it ends its turn (M31-P10). Measured with 0.180.0: a command that outlives the first wait of its call goes on after the turn, and its end is told to
//! the client alone (`item/completed`): the model is not called again, so an agent that waits for its own command waits for ever, or asks again and again. Here the host counts them, and tells the
//! agent the end of a command that it cannot have heard. Pure: what is told, and when, is decided from the messages of the program; nothing here waits or reads a clock.

use std::collections::HashMap;

use serde_json::{json, Value};

/// The most commands followed at once, and the most ends told in one message.
const MOST: usize = 64;
/// The end of a command's output that is told: the last lines, up to these many characters.
const TAIL: usize = 1_500;
const COMMAND: usize = 300;

struct Open {
    command: String,
    /// It still ran when the answer that called it was complete: the call came back without its end.
    outlived: bool,
    /// A turn ended while it ran.
    left: bool,
    /// The person stopped the turn that started it: its end is not told.
    quiet: bool,
}

struct End {
    text: String,
    /// The answers of the model that ended since. The first may have been asked for before the command ended; the second was told of the end by the program itself.
    answers: u32,
}

#[derive(Default)]
pub(super) struct Commands {
    open: HashMap<String, Open>,
    ended: Vec<End>,
    tell: Vec<String>,
}

impl Commands {
    /// All of it as words, for the host that goes on with the program (M31-P12).
    pub(super) fn said(&self) -> Value {
        json!({
            "open": self.open.iter().map(|(id, o)| (id, &o.command, o.outlived, o.left, o.quiet)).collect::<Vec<_>>(),
            "ended": self.ended.iter().map(|end| (&end.text, end.answers)).collect::<Vec<_>>(),
            "tell": self.tell,
        })
    }

    pub(super) fn of(said: &Value) -> Option<Commands> {
        let open: Vec<(String, String, bool, bool, bool)> = serde_json::from_value(said["open"].clone()).ok()?;
        let ended: Vec<(String, u32)> = serde_json::from_value(said["ended"].clone()).ok()?;
        Some(Commands {
            open: open.into_iter().map(|(id, command, outlived, left, quiet)| (id, Open { command, outlived, left, quiet })).collect(),
            ended: ended.into_iter().map(|(text, answers)| End { text, answers }).collect(),
            tell: serde_json::from_value(said["tell"].clone()).ok()?,
        })
    }

    pub(super) fn started(&mut self, id: &str, command: &str) {
        if self.open.len() < MOST {
            self.open.insert(id.to_string(), Open { command: command.to_string(), outlived: false, left: false, quiet: false });
        }
    }

    /// A command ended; `turn`: a turn runs.
    pub(super) fn ended(&mut self, id: &str, exit: Option<i64>, output: &str, turn: bool) {
        let Some(open) = self.open.remove(id) else { return };
        if open.quiet || (turn && !open.outlived) {
            return; // (one that ended within its call: the call's own answer says so)
        }
        let text = words(&open.command, exit, output);
        if turn {
            self.ended.push(End { text, answers: 0 });
        } else {
            self.tell.push(text);
        }
    }

    /// An answer of the model is complete, with the tools it called.
    pub(super) fn answered(&mut self) {
        self.open.values_mut().for_each(|open| open.outlived = true);
        for end in &mut self.ended {
            end.answers += 1;
        }
        self.ended.retain(|end| end.answers < 2);
    }

    /// The turn is over; `whole`: it came to its own end.
    pub(super) fn turn_over(&mut self, whole: bool) {
        for open in self.open.values_mut() {
            open.left = true;
            open.quiet |= !whole;
        }
        let ended = std::mem::take(&mut self.ended);
        if whole {
            self.tell.extend(ended.into_iter().map(|end| end.text));
        }
    }

    /// How many run beside the turns.
    pub(super) fn left(&self) -> u32 {
        self.open.values().filter(|open| open.left).count() as u32
    }

    /// What the agent is to be told now, once.
    pub(super) fn to_tell(&mut self) -> Option<String> {
        let mut told = std::mem::take(&mut self.tell);
        let more = told.len().saturating_sub(MOST);
        told.truncate(MOST);
        if more > 0 {
            told.push(format!("({more} more ended.)"));
        }
        (!told.is_empty()).then(|| told.join("\n"))
    }
}

/// `The command you left running has ended: exit 0.`, the command, and the end of what it printed, each line set in as its text.
fn words(command: &str, exit: Option<i64>, output: &str) -> String {
    let exit = exit.map_or("its exit is not known".to_string(), |code| format!("exit {code}"));
    let mut text = format!("The command you left running has ended: {exit}.\nCommand: {}", lico_text::clip(&lico_text::sanitize(command), COMMAND));
    let output = output.trim_end();
    let start = output.char_indices().rev().nth(TAIL).map_or(0, |(at, _)| output[at..].find('\n').map_or(at, |line| at + line + 1));
    if start > 0 {
        text.push_str("\nThe end of its output:");
    } else if !output.is_empty() {
        text.push_str("\nIts output:");
    }
    for line in output[start..].lines() {
        text.push_str("\n    ");
        text.push_str(&lico_text::sanitize(line));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_that_ends_after_the_turn_is_told_once_and_counted_until_then() {
        let mut c = Commands::default();
        c.started("c0", "sleep 5; echo DONE");
        assert_eq!(c.left(), 0, "the turn that started it still runs");
        c.answered();
        c.answered();
        c.turn_over(true);
        assert_eq!((c.left(), c.to_tell()), (1, None));
        c.ended("c0", Some(4), "BEGIN\nDONE\n", false);
        assert_eq!(c.left(), 0);
        assert_eq!(c.to_tell().as_deref(), Some("The command you left running has ended: exit 4.\nCommand: sleep 5; echo DONE\nIts output:\n    BEGIN\n    DONE"));
        assert_eq!(c.to_tell(), None);
        c.ended("c0", Some(0), "", false);
        assert_eq!(c.to_tell(), None, "an end that has no beginning");
    }

    #[test]
    fn an_end_in_the_turn_is_told_only_when_no_later_answer_of_the_model_can_know_it() {
        // the order of the real program: a call's own answer is counted after its command, and the next answer knows the result
        let mut c = Commands::default();
        c.started("c0", "ls");
        c.ended("c0", Some(0), "a", true);
        c.answered();
        c.turn_over(true);
        assert_eq!(c.to_tell(), None, "it ended within its call, however often the program counts");
        c.started("c0", "make");
        c.answered();
        c.ended("c0", Some(0), "a", true);
        c.answered();
        c.answered();
        c.turn_over(true);
        assert_eq!(c.to_tell(), None, "the agent asked for it once more and was told");
        // it ended while the last answer was on its way
        c.started("c1", "make");
        c.answered();
        c.ended("c1", Some(0), "", true);
        c.answered();
        c.turn_over(true);
        assert!(c.to_tell().is_some_and(|t| t.contains("Command: make")));
        // a program that counts no tokens says nothing of it: no guess
        c.started("c2", "ls");
        c.ended("c2", Some(0), "", true);
        c.turn_over(true);
        assert_eq!(c.to_tell(), None);
    }

    #[test]
    fn what_a_stopped_turn_left_running_is_counted_and_wakes_nobody() {
        let mut c = Commands::default();
        c.started("c0", "sleep 9");
        c.started("c1", "true");
        c.answered();
        c.ended("c1", Some(0), "", true);
        c.turn_over(false);
        assert_eq!((c.left(), c.to_tell()), (1, None));
        c.ended("c0", Some(0), "", false);
        assert_eq!((c.left(), c.to_tell()), (0, None));
    }

    #[test]
    fn a_long_output_is_told_from_its_end_in_whole_lines() {
        let output: String = (0..2_000).map(|n| format!("줄 {n}\n")).collect();
        let text = words("run", None, &output);
        assert!(text.starts_with("The command you left running has ended: its exit is not known.\nCommand: run\nThe end of its output:\n    줄 "), "{text}");
        assert!(text.ends_with("    줄 1999") && text.chars().count() < 2 * TAIL, "{}", text.len());
        assert!(words("run", Some(0), &"x".repeat(9_000)).len() < TAIL + 200, "one long line is cut");
    }
}

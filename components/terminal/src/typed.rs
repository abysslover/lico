//! Words that a program sends to a terminal in which an agent (`claude`, `codex`, `agy`) waits for them (M31-P13). Letters that arrive faster than a hand types them are a paste to these programs,
//! and the Enter behind them is then a new line in their box: the text stands there and nobody sends it (measured with Codex 0.180 and Claude Code 2.1: none of five was sent). In the brackets
//! of a paste, which these programs ask for, the end of the text is said, and the Enter behind it is an Enter (each of five was sent).

use lico_vt::Modes;

/// How many letters of the end of a text are looked for on the screen.
const TAIL: usize = 10;

pub struct Typed {
    /// The text in the brackets of a paste.
    pub paste: Vec<u8>,
    /// The text ended with an Enter, which goes to the program once the text stands in its box.
    pub enter: bool,
    tail: String,
}

/// `text` for the box of an agent, or none when it is to go as it is: the program did not ask for the brackets, the text is one key (an answer to a menu), or it holds keys (control characters).
pub fn for_agent(text: &str, modes: &Modes) -> Option<Typed> {
    let body = text.trim_end_matches(['\r', '\n']);
    let keys = |c: char| c.is_control() && !matches!(c, '\n' | '\r' | '\t');
    if !modes.bracketed_paste || body.chars().nth(1).is_none() || body.chars().any(keys) {
        return None;
    }
    let letters: Vec<char> = body.chars().filter(|c| c.is_alphanumeric()).collect();
    Some(Typed { paste: lico_vt::encode_paste(body, modes), enter: body.len() < text.len(), tail: letters[letters.len().saturating_sub(TAIL)..].iter().collect() })
}

impl Typed {
    /// Whether the text stands in the box, by the words of the screen: its last letters are there (however the box breaks its lines), or the word both programs put in place of a long paste. An Enter
    /// is not given before: a program that shows a question takes no text, and an Enter would answer the question.
    pub fn stands(&self, screen: &str) -> bool {
        let letters: String = screen.chars().filter(|c| c.is_alphanumeric()).collect();
        letters.contains(&self.tail) || screen.contains("[Pasted ")
    }
}

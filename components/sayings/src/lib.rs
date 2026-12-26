//! What is said in a record of Claude Code or Codex (the interface is `SPEC.md`). One place decides, for the Chats list, the opening of a tab, the follower, the hand-over and the adapters
//! of the readers of records, what a saying is: whose it is, what it says and when it was said. It reads one parsed line at a time and holds no file, session, account or socket.

pub mod injected;
mod messages;
mod said;

pub use messages::{claude_msg_text, claude_update, codex_msg_text, is_codex_system_text};
pub use said::{read_turns, Sayings, Turn};

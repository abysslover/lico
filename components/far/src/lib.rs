//! What Lico does on another computer (`lico-far`): the program `lico-far` is sent there once over SSH and run for one question at a time. Its answers are lines that
//! begin with a word of their own (`LICO_ERR=`, `LICO_JSON=`, `LICO_OK=`, `LICO_KEPT `, `LICO_REC `), because a login script there may print something before them.
//! The search for model servers (`llm`) is the same code on this computer and on that one.

pub mod llm;
#[cfg(target_os = "linux")]
mod there;

/// Runs the program `lico-far` with the words after its name, and gives its exit code: 0 when it answered (a refusal is an answer too), 2 when it knows no such question.
#[cfg(target_os = "linux")]
pub fn run(args: &[String]) -> i32 {
    there::run(args)
}

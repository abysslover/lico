//! The words of the pure parts: how a turn ended, what is said of a record that cannot be opened, and which choices of the person make a session. The wiring of a session (the
//! server, the record, the tools) is in `tests/contract.rs`, through the public names only.

use super::*;
use lico_driver::Api;
use lico_llm_wire::{Failure, FailureKind};

fn target() -> Target {
    Target::simple("127.0.0.1:11434".parse().unwrap(), Api::OpenAi, "gemma")
}

#[test]
fn a_tunneled_target_reports_its_ssh_host_and_rejects_keyed_remote_servers() {
    let remote = Target { ssh_host: Some("gpu-box".into()), ..target() };
    let key_err = end_lines(&TurnEnd::Failed(Failed::Model(failure(FailureKind::KeyNeeded, ""))), &remote);
    assert_eq!(key_err, ["[turn failed]", "[error] the remote server wants a key; only keyless remote servers are supported over SSH"]);
    let gone_err = end_lines(&TurnEnd::Failed(Failed::Port(ModelError::Gone)), &remote);
    assert_eq!(gone_err, ["[turn failed]", "[error] no server at gpu-box (127.0.0.1:11434); the next message tries again"]);
}

fn failure(kind: FailureKind, message: &str) -> Failure {
    Failure { kind, message: message.into() }
}

fn lines(end: TurnEnd) -> Vec<String> {
    end_lines(&end, &target())
}

#[test]
fn a_turn_that_ended_well_or_is_waiting_or_was_stopped_is_said_in_one_plain_line() {
    assert_eq!(lines(TurnEnd::Finished(StopReason::Stop)), ["[turn completed]"]);
    assert_eq!(lines(TurnEnd::Finished(StopReason::ToolCalls)), ["[turn completed]"]);
    assert_eq!(lines(TurnEnd::Finished(StopReason::Length)), ["[turn completed] the answer reached the length the server allows"]);
    assert_eq!(lines(TurnEnd::Waiting), ["[waiting for the person]"]);
    assert_eq!(lines(TurnEnd::Cancelled), ["[turn stopped]"]);
    assert_eq!(lines(TurnEnd::Failed(Failed::Port(ModelError::Cancelled))), ["[turn stopped]"], "a cancel that the model port saw is a stop as well");
}

#[test]
fn each_limit_says_which_it_was() {
    let said = |kind| lines(TurnEnd::Limit(kind));
    assert_eq!(said(LimitKind::Rounds), ["[turn stopped] the limit of 8 rounds for one message was reached"]);
    assert_eq!(said(LimitKind::CallsPerTurn), ["[turn stopped] the limit of 16 tool calls for one message was reached"]);
    assert_eq!(said(LimitKind::Time), ["[turn stopped] the limit of 10 minutes for one message was reached"]);
    assert_eq!(said(LimitKind::AnswerSize), ["[turn stopped] the answer was longer than 256 KiB"]);
}

#[test]
fn a_failure_of_the_server_says_what_the_person_can_do_and_then_what_the_server_said() {
    let said = |kind, message| lines(TurnEnd::Failed(Failed::Model(failure(kind, message))));
    assert_eq!(said(FailureKind::KeyNeeded, ""), ["[turn failed]", "[error] the server wants a key; store one with: lico local-key set 127.0.0.1:11434"]);
    assert_eq!(said(FailureKind::ModelMissing, ""), ["[turn failed]", "[error] the server has no model gemma; make a new session with another model"]);
    assert_eq!(said(FailureKind::ContextTooLong, ""), ["[turn failed]", "[error] the conversation is longer than the model's window; start a new session or choose a larger window"]);
    assert_eq!(said(FailureKind::Busy, ""), ["[turn failed]", "[error] the server is busy; send the message again in a moment"]);
    for other in [FailureKind::ToolsUnsupported, FailureKind::BadRequest, FailureKind::ServerError, FailureKind::Unknown] {
        assert_eq!(said(other, "boom"), ["[turn failed]", "[error] the server refused the request", "[server] boom"], "{other:?}");
    }
    // the same words whichever way the failure reached the loop
    let through_the_stream = lines(TurnEnd::Failed(Failed::Stream(StreamError::Server(failure(FailureKind::Busy, "")))));
    let through_the_port = lines(TurnEnd::Failed(Failed::Port(ModelError::Failure(failure(FailureKind::Busy, "")))));
    assert_eq!(through_the_stream, said(FailureKind::Busy, ""));
    assert_eq!(through_the_port, through_the_stream);
}

#[test]
fn a_failure_of_the_stream_the_port_or_the_record_says_that_nothing_was_run_or_what_to_do() {
    let stream = |e| lines(TurnEnd::Failed(Failed::Stream(e)));
    assert_eq!(stream(StreamError::Truncated), ["[turn failed]", "[error] the answer was cut; nothing was run"]);
    assert_eq!(stream(StreamError::Malformed("x".into())), ["[turn failed]", "[error] the server's answer was not understood; nothing was run"]);
    assert_eq!(stream(StreamError::TooLarge), ["[turn failed]", "[error] the server's answer was too large; nothing was run"]);
    let port = |e| lines(TurnEnd::Failed(Failed::Port(e)));
    assert_eq!(port(ModelError::Gone), ["[turn failed]", "[error] no server at 127.0.0.1:11434; the next message tries again"]);
    assert_eq!(port(ModelError::Timeout), ["[turn failed]", "[error] the server did not answer in time"]);
    assert_eq!(port(ModelError::TooBig { needed: 9000, window: 8192 }), ["[turn failed]", "[error] this message needs about 9000 tokens and the window is 8192; send a shorter one"]);
    assert_eq!(port(ModelError::Other("odd".into())), ["[turn failed]", "[error] odd"]);
    assert_eq!(lines(TurnEnd::Failed(Failed::Record("disk full".into()))), ["[turn failed]", "[error] the conversation record could not be written: disk full"]);
}

#[test]
fn a_record_that_cannot_be_opened_is_described_in_words_the_person_can_act_on() {
    use lico_convo::Error;
    assert_eq!(describe(&Error::Corrupt { line: 7 }), "line 7 is damaged");
    assert_eq!(describe(&Error::NotOwnerOnly), "the file can be read by others");
    assert_eq!(describe(&Error::NotARegularFile), "it is not a regular file");
    assert_eq!(describe(&Error::Full), "it is full");
    assert_eq!(describe(&Error::Held), "another Lico has this conversation open, or the connection to it was just lost (try again in a minute)");
    assert_eq!(describe(&Error::Away), "the computer it is kept on does not answer");
    assert_eq!(describe(&Error::Changed), "another Lico wrote to it since (close this conversation and open it again)");
    assert_eq!(describe(&Error::NoRoom), "the disk it is kept on is full");
    assert_eq!(describe(&Error::TooLarge), "TooLarge", "what has no words of its own is its name");
}

#[test]
fn a_session_needs_a_target_with_a_model() {
    struct NoKeys;
    impl Keys for NoKeys {
        fn get(&self, _addr: SocketAddr) -> Option<String> {
            None
        }
    }
    let local = Local::new(Arc::new(NoKeys));
    assert_eq!(local.accepts(Some(&target())), Ok(()));
    assert_eq!(local.accepts(None), Err("bad_request"));
    assert_eq!(local.accepts(Some(&Target { model: String::new(), ..target() })), Err("bad_request"));
}

#[test]
fn a_prompt_counts_as_new_only_where_it_goes_past_the_last_answer() {
    assert_eq!(crate::model::new_and_again(500, 0), (500, 0), "the first request");
    assert_eq!(crate::model::new_and_again(640, 600), (40, 600));
    assert_eq!(crate::model::new_and_again(300, 600), (300, 0), "the oldest turns were left out: the server reads it anew");
}

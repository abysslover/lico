//! What the host's own call sites ask of the program of a session (M28-P07a): the input, the answer, the deferred reply, the start, the return and the close go to the program that
//! holds the link, with the words the host means, and to no other. The programs here only record what they were asked (`with_programs` gives them to this thread alone), so no process
//! is started; what each real adapter does with a session is tested by the host's tests that run the simulators and by the tests that run the executable (`tests/stage`).

use crate::program::*;
use crate::session::Session;
use crate::program::Reply;
use lico_driver::Opaque;
use std::sync::{Arc, Mutex};
use crate::core;
use crate::session::{Origin, State};
use crate::test_shared::{world, World, ONE};
use std::sync::Mutex as StdMutex;

pub(crate) type Calls = Arc<StdMutex<Vec<String>>>;

pub(crate) struct Fake {
    kind: &'static str,
    calls: Calls,
}

impl Fake {
    fn said(&self, what: String) {
        self.calls.lock().unwrap().push(format!("{} {what}", self.kind));
    }
}

impl Program for Fake {
    fn kind(&self) -> &'static str {
        self.kind
    }
    fn note(&self, _: &mut Session, line: &str) {
        self.said(format!("note {line}"));
    }
    fn send_input(&self, _: &mut Session, request_id: &str, text: &str, pictures: Vec<Picture>) -> Reply {
        self.said(format!("send {request_id} {text} picture={}", !pictures.is_empty()));
        Ok(())
    }
    fn answer(&self, _: &mut Session, number: i64, allow: bool) -> Reply {
        self.said(format!("answer {number} {allow}"));
        Ok(())
    }
    fn start(&self, _: &Opaque, session: &Arc<Mutex<Session>>, resume: Option<String>) -> Reply {
        session.lock().unwrap().set_state(State::Running);
        self.said(format!("start {resume:?}"));
        Ok(())
    }
    fn resume(&self, _: &Opaque, session: &Arc<Mutex<Session>>) -> Reply {
        session.lock().unwrap().set_state(State::Running);
        self.said("resume".into());
        Ok(())
    }
    fn control(&self, _: &mut Session, _: &str, what: &str, value: &str) -> Reply {
        self.said(format!("control {what} {value}"));
        Err("busy")
    }
    fn restart_after_change(&self, _: &Opaque, session: &Arc<Mutex<Session>>) -> Reply {
        session.lock().unwrap().set_state(State::Running);
        self.said("restart".into());
        Ok(())
    }
}

/// `body` with the two fake programs in the place of the adapters (for this thread only); what they were asked is the answer.
pub(crate) fn asked<R>(body: impl FnOnce(&Calls) -> R) -> (R, Vec<String>) {
    let calls: Calls = Arc::default();
    let both: Vec<Arc<dyn Program>> = vec![Arc::new(Fake { kind: "claude", calls: calls.clone() }), Arc::new(Fake { kind: "codex", calls: calls.clone() })];
    let result = with_programs(both, || body(&calls));
    let said = calls.lock().unwrap().clone();
    (result, said)
}

fn running(w: &World, provider: &'static str, linked: &str) -> i64 {
    w.with(ONE, |s| {
        s.provider = provider;
        s.state = State::Running;
        s.codex_thread = Some("thread-1".into());
        match linked {
            "codex" => s.codex = Some(Box::new(0u8)),
            "claude" => s.claude = Some(Box::new(0u8)),
            _ => {}
        }
        s.generation as i64
    })
}

#[test]
fn an_input_goes_to_the_program_that_holds_the_link_and_is_recorded_as_typed() {
    for (provider, linked) in [("codex", "codex"), ("claude", "claude")] {
        let w = world(&[ONE]);
        let (reply, said) = asked(|_| {
            running(&w, provider, linked);
            crate::input::send(&w.shared, ONE, None, "r1", "hello", Origin::Person, None)
        });
        assert_eq!(reply.unwrap()["duplicate"], false, "{provider}");
        assert_eq!(said, [format!("{linked} send r1 hello picture=false")]);
        assert!(w.with(ONE, |s| s.input_state("r1")).is_some(), "the input is recorded");
    }
}

#[test]
fn an_approval_answer_goes_to_the_program_with_the_word_of_the_person() {
    for linked in ["codex", "claude"] {
        for (word, allow) in [("allow", true), ("deny", false)] {
            let w = world(&[ONE]);
            let (reply, said) = asked(|_| {
                let generation = running(&w, linked, linked);
                w.with(ONE, |s| s.approvals.push((7, "may it?".into())));
                crate::input::approval_answer(&w.shared, ONE, generation, 7, word, false)
            });
            assert!(reply.is_ok(), "{linked} {word}: {reply:?}");
            assert_eq!(said, [format!("{linked} answer 7 {allow}")]);
        }
    }
}

#[test]
fn a_deferred_reply_goes_to_the_program_and_only_a_codex_turn_is_marked_busy_here() {
    for linked in ["codex", "claude"] {
        let w = world(&[ONE]);
        let (busy, said) = asked(|_| {
            running(&w, linked, linked);
            w.with(ONE, |s| {
                s.peer_turn.deferred_replies.push_back(crate::peer_turn::DeferredReply { request_id: "p1".into(), send_text: "later".into(), shown_text: "later".into(), reply_slot: None });
                s.set_busy(false);
                crate::calls::flush_deferred(s);
                assert!(s.peer_turn.deferred_replies.is_empty());
                s.busy
            })
        });
        assert_eq!(said, [format!("{linked} send p1 later picture=false")]);
        assert_eq!(busy, linked == "codex", "{linked}: the Codex adapter does not mark the turn, the host does; the Claude adapter does it itself");
    }
}

#[test]
fn a_new_session_starts_the_program_of_its_kind_with_the_conversation_it_was_asked_to_resume() {
    for (kind, program) in [("claude", "claude"), ("codex", "codex"), ("anything else", "codex")] {
        let w = world(&[]);
        let settings = crate::kept::Settings { resume_id: Some("thread-9".into()), ..Default::default() };
        let (made, said) = asked(|_| crate::new_session::start_provider_session(&w.shared, kind, None, "auto", settings));
        let session = made.unwrap_or_else(|code| panic!("{kind}: {code}"));
        assert_eq!(said, [format!("{program} start Some(\"thread-9\")")]);
        {
            let s = session.lock().unwrap();
            assert!(s.text_mode, "{kind}: provider sessions run in text mode");
            assert_eq!(s.provider, if kind == "claude" { "claude" } else { "codex" });
            assert_eq!(s.codex_thread.as_deref(), Some("thread-9"));
        }
        assert_eq!(w.shared.sessions.read().unwrap().len(), 1, "{kind}: session registered");
        assert_eq!(crate::folders::stored(&w.shared).1.get("kind").and_then(|v| v.as_str()), Some(program), "{kind}: last session remembered");
    }
}

#[test]
fn a_failed_provider_start_purges_the_session_and_removes_its_scratch_workspace() {
    struct Fail(Arc<core::Shared>);
    impl Program for Fail {
        fn kind(&self) -> &'static str { "claude" }
        fn note(&self, _: &mut Session, _: &str) {}
        fn send_input(&self, _: &mut Session, _: &str, _: &str, _: Vec<Picture>) -> Reply { Ok(()) }
        fn answer(&self, _: &mut Session, _: i64, _: bool) -> Reply { Ok(()) }
        fn start(&self, _: &Opaque, session: &Arc<Mutex<Session>>, _: Option<String>) -> Reply {
            let sid = session.lock().unwrap().id.clone();
            std::fs::create_dir_all(self.0.cfg.workspace_root.join(sid)).unwrap();
            Err("engine_failed")
        }
        fn resume(&self, _: &Opaque, _: &Arc<Mutex<Session>>) -> Reply { Ok(()) }
        fn control(&self, _: &mut Session, _: &str, _: &str, _: &str) -> Reply { Ok(()) }
        fn restart_after_change(&self, _: &Opaque, _: &Arc<Mutex<Session>>) -> Reply { Ok(()) }
    }
    let w = world(&[]);
    let res = with_programs(vec![Arc::new(Fail(w.shared.clone()))], || {
        crate::new_session::start_provider_session(&w.shared, "claude", None, "auto", crate::kept::Settings::default())
    });
    assert_eq!(res.err(), Some("engine_failed"));
    assert!(w.shared.sessions.read().unwrap().is_empty(), "a failed start registers no session");
    let entries: Vec<_> = std::fs::read_dir(&w.shared.cfg.workspace_root).unwrap().collect();
    assert!(entries.is_empty(), "a failed start removes its scratch workspace");
}

#[test]
fn a_disconnected_session_comes_back_through_the_program_of_its_provider() {
    for provider in ["claude", "codex"] {
        let w = world(&[ONE]);
        let (reply, said) = asked(|_| {
            let generation = running(&w, provider, "");
            w.with(ONE, |s| s.state = State::Disconnected);
            core::session_resume(&w.shared, ONE, generation)
        });
        assert!(reply.is_ok(), "{provider}: {reply:?}");
        assert_eq!(said, [format!("{provider} resume")]);
    }
}

#[test]
fn closing_a_running_session_says_so_in_its_record_through_its_program() {
    for provider in ["claude", "codex"] {
        let w = world(&[ONE]);
        let (reply, said) = asked(|_| {
            let generation = running(&w, provider, provider);
            crate::lifecycle::session_close_opts(&w.shared, ONE, generation, None, false, false)
        });
        assert!(reply.is_ok(), "{provider}: {reply:?}");
        assert_eq!(said, [format!("{provider} note [session closed]")]);
    }
}

#[test]
fn a_line_of_the_host_goes_only_to_a_session_of_a_provider_kind() {
    let w = world(&[ONE]);
    let ((), said) = asked(|_| {
        for provider in ["claude", "codex", "agy", "local", ""] {
            w.with(ONE, |s| {
                s.provider = provider;
                note_provider(s, "a line");
            });
        }
    });
    assert_eq!(said, ["claude note a line", "codex note a line"], "a session of a driver kind or of no program gets no word of a provider");
}

#[test]
fn the_adapters_take_the_handle_of_the_host_only_and_never_restart_a_session_that_is_running() {
    let w = world(&[ONE]);
    let found = core::find(&w.shared, ONE).unwrap();
    let foreign: Opaque = Arc::new(0u8);
    let host = handle(&w.shared);
    for program in [Arc::new(crate::claude::Claude) as Arc<dyn Program>, Arc::new(crate::codex::Codex)] {
        let kind = program.kind();
        found.lock().unwrap().state = State::Running;
        assert_eq!(program.restart_after_change(&host, &found), Err("busy"), "{kind}: a session that runs is not started again");
        assert_eq!(program.resume(&host, &found), Err("busy"), "{kind}");
        if kind == "codex" {
            assert_eq!(program.restart_after_change(&foreign, &found), Err("busy"), "codex looks at the state before it looks at the handle: nothing is started");
        }
        found.lock().unwrap().state = State::Disconnected;
        assert_eq!(program.restart_after_change(&foreign, &found), Err("engine_failed"), "{kind}: a handle that is not the host's");
        assert_eq!(program.resume(&foreign, &found), Err("engine_failed"), "{kind}");
        assert_eq!(program.start(&foreign, &found, None), Err("engine_failed"), "{kind}");
    }
}

#[test]
fn the_host_registers_the_claude_and_the_codex_programs_and_any_other_provider_kind_is_codexs() {
    crate::seed_for_tests();
    assert_eq!(crate::program::of_kind("claude").kind(), "claude");
    assert_eq!(crate::program::of_kind("codex").kind(), "codex");
    assert_eq!(crate::program::of_kind("agy").kind(), "codex");
}

//! The threads that serve a Codex program, and how the program goes on when the host becomes another build of itself (M31-P12): the link as words, and a link made of them. The process, its
//! pipes, its thread and its key of the tool connection stay what they are.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use lico_procs::{Input, Output, Pipes};
use lico_text::lines::{self, Line};
use serde_json::{json, Value};

use super::messages::{handle_message, omitted};
use super::{anew, codex_ref, goal, kill, left_running, record, threads, Link, Pending, MAX_PROVIDER_LINE};
use crate::core::Shared;
use crate::program::{hand_over_link, taken_pipes, write_out, Out};
use crate::session::{Session, State};

/// The lines that may wait for the program.
pub(super) const QUEUE: usize = 1024;

/// The link of a program that was just started.
pub(super) fn link(tx: SyncSender<Out>, pipes: Pipes, key: Option<String>, cwd: String) -> Link {
    Link {
        tx,
        pipes,
        key,
        cwd,
        active_turn: None,
        shorten: Vec::new(),
        compacting: false,
        held: Vec::new(),
        held_pictures: HashMap::new(),
        steered: Vec::new(),
        next_rpc: 0,
        pending: HashMap::new(),
        approval_map: HashMap::new(),
        buffers: HashMap::new(),
        streamed: HashSet::new(),
        commands: left_running::Commands::default(),
        threads: threads::Threads::default(),
        ready: false,
        goal_waits: false,
        refused: false,
    }
}

/// The two threads of a program whose link is in the session: one writes what it is given, one reads what it says until its output ends, and then lets go of all that was its own.
pub(super) fn serve(shared: &Arc<Shared>, session: &Arc<Mutex<Session>>, pid: u32, key: Option<String>, cwd: String, rx: Receiver<Out>, input: Input, output: Output) {
    let writer = session.clone();
    thread::spawn(move || write_out(writer, rx, input));
    let (shared, session) = (shared.clone(), session.clone());
    thread::spawn(move || {
        for line in lines::lines(output, MAX_PROVIDER_LINE) {
            match line {
                Line::Text { text, bytes } => match serde_json::from_str::<Value>(&text) {
                    Ok(message) => handle_message(&shared, &session, pid, &message, &cwd),
                    Err(_) if bytes > MAX_PROVIDER_LINE => omitted(&session, pid, bytes), // too long to hold, and what was held is not a whole message
                    Err(_) => {}
                },
                Line::Skipped { bytes } => omitted(&session, pid, bytes),
            }
        }
        unsafe { kill(-(pid as i32), 9) }; // its output ended: nothing of it, helpers included, is kept alive
        lico_procs::reap(pid);
        if let Some(k) = &key {
            crate::tools::release(k);
        }
        let mut s = session.lock().unwrap();
        let mine = s.agent_pid == pid; // a close or a purge zeroed it, and a resume may have put its own process there
        if mine {
            s.agent_pid = 0; // reaped: the number may now belong to another process
        }
        if mine && s.state == State::Running && s.codex.is_some() {
            s.set_state(State::Disconnected);
            s.set_busy(false);
            s.codex = None; // its approvals and unanswered requests are stale now
            s.drop_program_approvals();
            record(&mut s, "[provider disconnected]");
        }
    });
}

pub(super) fn hand_over(session: &Arc<Mutex<Session>>, until: Instant) -> Option<lico_driver::Given> {
    // one that has not opened its thread is still waited for by the call that started it: it begins anew
    if !codex_ref(&session.lock().unwrap().codex).is_some_and(|link| link.ready) {
        return None;
    }
    hand_over_link(session, until, |s| codex_ref(&s.codex).map(|link| link.pipes.clone()), |s| {
        let said = codex_ref(&s.codex).map(said)?;
        let link = s.codex.take()?.downcast::<Link>().ok()?;
        Some((link.tx, said))
    })
}

fn said(link: &Link) -> Value {
    json!({
        "key": link.key, "cwd": link.cwd, "turn": link.active_turn, "shorten": link.shorten, "compacting": link.compacting, "held": link.held, "held_pictures": link.held_pictures, "next": link.next_rpc,
        "pending": link.pending.iter().map(|(id, asked)| (id, words(asked))).collect::<Vec<_>>(),
        "approvals": link.approval_map.iter().collect::<Vec<_>>(), "buffers": link.buffers, "streamed": link.streamed, "commands": link.commands.said(), "goal_waits": link.goal_waits, "threads": link.threads.said(), "steered": link.steered,
    })
}

fn words(asked: &Pending) -> Vec<&str> {
    match asked {
        Pending::Init => vec!["init"],
        Pending::ThreadStart => vec!["start"],
        Pending::ThreadResume => vec!["resume"],
        Pending::RateLimits => vec!["limits"],
        Pending::Models => vec!["models"],
        Pending::Skills => vec!["skills"],
        Pending::Turn(request) => vec!["turn", request],
        Pending::Compact(requests) => std::iter::once("compact").chain(requests.iter().map(String::as_str)).collect(),
        Pending::Interrupt => vec!["interrupt"],
        Pending::Steer(request, text, pictures) => ["steer", request, text].into_iter().chain(pictures.iter().map(String::as_str)).collect(),
        Pending::Anew(_) => vec!["anew"], // (what this host wanted to do then ends with it; the opening waits in its file for the next message)
        Pending::Goal(step) => step.words(),
    }
}

fn asked(words: &[String]) -> Option<Pending> {
    let (kind, rest) = words.split_first()?;
    Some(match (kind.as_str(), rest) {
        ("init", []) => Pending::Init,
        ("start", []) => Pending::ThreadStart,
        ("resume", []) => Pending::ThreadResume,
        ("limits", []) => Pending::RateLimits,
        ("models", []) => Pending::Models,
        ("skills", []) => Pending::Skills,
        ("turn", [request]) => Pending::Turn(request.clone()),
        ("compact", requests) => Pending::Compact(requests.to_vec()),
        ("interrupt", []) => Pending::Interrupt,
        ("anew", []) => Pending::Anew(anew::Asked::of_another_host()),
        ("goal", step) => Pending::Goal(goal::Step::of(step)?),
        ("steer", [request, text, pictures @ ..]) => Pending::Steer(request.clone(), text.clone(), pictures.to_vec()),
        _ => return None,
    })
}

fn of(said: &Value, tx: SyncSender<Out>, pipes: Pipes) -> Option<Link> {
    let mut link = link(tx, pipes, said["key"].as_str().map(str::to_string), said["cwd"].as_str()?.to_string());
    link.active_turn = said["turn"].as_str().map(str::to_string);
    link.shorten = serde_json::from_value(said["shorten"].clone()).ok()?;
    link.compacting = said["compacting"].as_bool()?;
    link.held = serde_json::from_value(said["held"].clone()).ok()?;
    link.held_pictures = serde_json::from_value(said["held_pictures"].clone()).unwrap_or_default(); // a build before 0.10.94 does not say them
    link.next_rpc = said["next"].as_i64()?;
    let pending: Vec<(i64, Vec<String>)> = serde_json::from_value(said["pending"].clone()).ok()?;
    link.pending = pending.into_iter().map(|(id, words)| Some((id, asked(&words)?))).collect::<Option<_>>()?;
    let approvals: Vec<(i64, Value)> = serde_json::from_value(said["approvals"].clone()).ok()?;
    link.approval_map = approvals.into_iter().collect();
    link.buffers = serde_json::from_value(said["buffers"].clone()).ok()?;
    link.streamed = serde_json::from_value(said["streamed"].clone()).unwrap_or_default(); // a build before M33-P80 does not say it
    link.commands = left_running::Commands::of(&said["commands"])?;
    link.threads = threads::Threads::of(&said["threads"]); // (nor a build before M36-P05 this)
    link.steered = serde_json::from_value(said["steered"].clone()).unwrap_or_default(); // (nor this)
    link.goal_waits = said["goal_waits"].as_bool().unwrap_or(false); // a build before 0.10.68 does not say it
    link.ready = true;
    Some(link)
}

pub(super) fn take_over(shared: &Arc<Shared>, session: &Arc<Mutex<Session>>, pid: u32, said: &Value, input: File, output: File) -> Result<(), &'static str> {
    let (pipes, input, output) = taken_pipes(input, output);
    let (tx, rx) = mpsc::sync_channel(QUEUE);
    let link = of(said, tx, pipes).ok_or("busy")?;
    let (key, cwd) = (link.key.clone(), link.cwd.clone());
    {
        let mut s = session.lock().unwrap();
        (s.agent_pid, s.process_group, s.provider) = (pid, true, "codex");
        s.codex = Some(Box::new(link));
        s.set_state(State::Running);
    }
    serve(shared, session, pid, key, cwd, rx, input, output);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_said_in_words_is_the_same_link_again() {
        let pipes = || {
            let (a, b) = std::io::pipe().unwrap();
            lico_procs::pipes(b, a).0
        };
        let mut one = link(mpsc::sync_channel(1).0, pipes(), Some("k".into()), "/w".into());
        (one.active_turn, one.compacting, one.next_rpc, one.ready, one.goal_waits) = (Some("t1".into()), true, 9, true, true);
        one.shorten = vec!["r1".into()];
        one.held = vec![("r2".into(), "words".into())];
        one.pending = [(1, Pending::RateLimits), (2, Pending::Turn("r3".into())), (3, Pending::Compact(vec!["r4".into(), "r5".into()])), (4, Pending::Steer("r6".into(), "more".into(), vec!["data:image/png;base64,QQ==".into()])), (5, Pending::Interrupt), (6, Pending::Goal(goal::Step::On)), (8, Pending::Goal(goal::Step::Asked("r7".into(), true))), (9, Pending::Goal(goal::Step::Settings(Some("r8".into()), "a line".into())))].into();
        one.approval_map.insert(7, json!({"id": 3}));
        one.buffers.insert("i".into(), "half a li".into());
        one.streamed.insert("c1".into());
        one.commands.started("c", "sleep 100", 5);
        one.commands.answered();
        one.commands.turn_over(true);
        one.steered = vec![("r9".into(), "words on their way".into())];
        one.threads.names(Some("main"), |_| false, &json!({"threadId": "main", "item": {"type": "subAgentActivity", "agentThreadId": "one", "agentPath": "/root/one"}}), 5);
        one.threads.hears("turn/started", &json!({"threadId": "one", "turn": {"id": "t2"}}), Some("main"), 6);
        let words = said(&one);
        let two = of(&words, mpsc::sync_channel(1).0, pipes()).unwrap();
        let sorted = |mut v: Value| {
            v["pending"].as_array_mut().unwrap().sort_by_key(|p| p[0].as_i64());
            v
        };
        assert_eq!(sorted(said(&two)), sorted(words.clone()));
        assert!(two.streamed.contains("c1"));
        assert_eq!((two.ready, two.commands.left().len(), two.goal_waits, two.threads.at_work().len()), (true, 1, true, 1));
        let mut before = words.clone();
        before.as_object_mut().unwrap().remove("threads");
        before.as_object_mut().unwrap().remove("streamed");
        let old = of(&before, mpsc::sync_channel(1).0, pipes()).unwrap();
        assert!(old.threads.at_work().is_empty() && old.streamed.is_empty(), "a build that knew no agents or streamed set is gone on with");
        let mut unknown = words;
        unknown["pending"] = json!([[1, ["other"]]]);
        assert!(of(&unknown, mpsc::sync_channel(1).0, pipes()).is_none(), "a request this build does not know is not taken for another");
    }
}

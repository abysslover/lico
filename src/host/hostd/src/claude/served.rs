//! The threads that serve a Claude program, and how the program goes on when the host becomes another build of itself (M31-P12): the link as words, and a link made of them. The process, its
//! pipes, its key of the tool connection and the name of its key broker stay what they are.

use std::collections::HashMap;
use std::fs::File;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

use lico_procs::{Input, Output};
use lico_text::lines::{self, Line};
use serde_json::{json, Value};

use super::{claude_ref, context, handle, kill, omitted, record, Link, MAX_LINE};
use crate::core::Shared;
use crate::program::{hand_over_link, taken_pipes, write_out, Out};
use crate::session::{Session, State};

/// The lines that may wait for the program.
pub(super) const QUEUE: usize = 1024;

/// The settings file of the home the program runs in, on this computer.
pub(super) fn settings_file(shared: &Arc<Shared>, account: Option<&str>) -> Option<PathBuf> {
    crate::claude_home::home_of(shared, account, &crate::chats_port::HostAccountsPort).map(|home| home.join("settings.json"))
}

/// The two threads of a program whose link is in the session: one writes what it is given, one reads what it says until its output ends, and then lets go of all that was its own.
pub(super) fn serve(shared: &Arc<Shared>, session: &Arc<Mutex<Session>>, pid: u32, key: Option<String>, rx: Receiver<Out>, input: Input, output: Output) {
    let writer = session.clone();
    thread::spawn(move || write_out(writer, rx, input));
    let (shared, session) = (shared.clone(), session.clone());
    thread::spawn(move || {
        for line in lines::lines(output, MAX_LINE) {
            match line {
                Line::Text { text, bytes } => match serde_json::from_str::<Value>(&text) {
                    Ok(message) => handle(&shared, &session, pid, &message),
                    Err(_) if bytes > MAX_LINE => omitted(&session, pid, bytes), // too long to hold, and what was held is not a whole message
                    Err(_) => {}
                },
                Line::Skipped { bytes } => omitted(&session, pid, bytes),
            }
        }
        unsafe { kill(-(pid as i32), 9) }; // its output ended: nothing of it, helpers included, is kept alive
        lico_procs::reap(pid);
        if let Some(key) = &key {
            crate::tools::release(key); // only its own key: what a resume made after it stays
        }
        let mut s = session.lock().unwrap();
        let mine = s.agent_pid == pid; // a close or a purge zeroed it, and a resume may have put its own process there
        if mine {
            s.agent_pid = 0; // reaped: the number may now belong to another process
        }
        if mine && s.state == State::Running && s.claude.is_some() {
            s.set_state(State::Disconnected);
            s.set_busy(false);
            s.stop_broker();
            s.claude = None; // its approvals and unanswered requests are stale now
            s.drop_program_approvals();
            record(&mut s, "[provider disconnected]");
        }
    });
}

pub(super) fn hand_over(session: &Arc<Mutex<Session>>, until: Instant) -> Option<lico_driver::Given> {
    hand_over_link(session, until, |s| claude_ref(&s.claude).map(|link| link.pipes.clone()), |s| {
        let said = claude_ref(&s.claude).map(said)?;
        let link = s.claude.take()?.downcast::<Link>().ok()?;
        Some((link.tx, said))
    })
}

fn said(link: &Link) -> Value {
    json!({
        "inputs": link.pending_inputs, "approvals": link.approvals.iter().map(|(n, (id, input))| (n, id, input)).collect::<Vec<_>>(), "usage_seq": link.usage_seq,
        "words_wait": link.words_wait, "turn_issue": link.turn_issue, "key": link.key, "broker": link.broker,
        "anew": link.anew.as_ref().map(super::anew::Anew::said), "held": link.held.said(),
    })
}

pub(super) fn take_over(shared: &Arc<Shared>, session: &Arc<Mutex<Session>>, pid: u32, said: &Value, input: File, output: File) -> Result<(), &'static str> {
    let account = session.lock().unwrap().account.clone();
    let there = account.as_deref().is_some_and(|id| crate::accounts::of(shared).lock().unwrap().ssh_host(id).is_some());
    let approvals: Vec<(i64, String, Value)> = serde_json::from_value(said["approvals"].clone()).map_err(|_| "busy")?;
    let inputs: HashMap<String, String> = serde_json::from_value(said["inputs"].clone()).map_err(|_| "busy")?;
    let broker: Option<(String, String)> = serde_json::from_value(said["broker"].clone()).map_err(|_| "busy")?;
    let stop = match &broker {
        Some((name, reference)) => Some(crate::broker::serve(shared.cfg.cred_bin.clone(), shared.cfg.cred_args.clone(), shared.cfg.cred_dir.clone(), name.clone(), reference.clone()).map_err(|_| "busy")?),
        None => None,
    };
    let (pipes, input, output) = taken_pipes(input, output);
    let (tx, rx) = mpsc::sync_channel(QUEUE);
    let key = said["key"].as_str().map(str::to_string);
    let mut link = Link {
        tx,
        pipes,
        key: key.clone(),
        broker,
        pending_inputs: inputs,
        approvals: approvals.into_iter().map(|(n, id, input)| (n, (id, input))).collect(),
        usage_seq: said["usage_seq"].as_u64().unwrap_or(0),
        context: context::Context::new((!there).then(|| settings_file(shared, account.as_deref())).flatten()),
        words_wait: said["words_wait"] == true,
        step: Default::default(),
        anew: super::anew::Anew::of(&said["anew"]), // (its sign comes to this build, M36-P02)
        held: super::held::Held::of(&said["held"]),
        turn_issue: crate::account_issue::named(&json!({"error": said["turn_issue"]})),
    };
    super::request_usage(&mut link); // the figures of the account are in no file: a quiet session would show none until its next turn
    {
        let mut s = session.lock().unwrap();
        (s.agent_pid, s.process_group, s.broker_stop) = (pid, true, stop);
        s.claude = Some(Box::new(link));
        s.set_state(State::Running);
    }
    serve(shared, session, pid, key, rx, input, output);
    Ok(())
}

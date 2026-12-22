//! The contract of `lico-local` for a record that is no file of this computer (M30-P01): the host gives a place (`RecordAt::Place`), as it does for a session that works
//! on another computer. The place here is in memory; the model server is the fake one on loopback.

use lico_convo::{Error, Store};
use lico_driver::{Api, Link, Target};
use lico_llm_fake::*;
use lico_llm_wire::ToolDef;
use lico_local::{Answer, Begin, Keys, Local, RecordAt, Surface};
use serde_json::{Map, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const CHAT: &str = "/v1/chat/completions";

struct NoKeys;

impl Keys for NoKeys {
    fn get(&self, _addr: SocketAddr) -> Option<String> {
        None
    }
}

/// What the host keeps on the other computer, here in memory.
#[derive(Clone, Default)]
struct Place {
    bytes: Arc<Mutex<Vec<u8>>>,
    away: Arc<AtomicBool>,
    held: Arc<AtomicBool>,
}

impl Store for Place {
    fn load(&mut self) -> Result<(Vec<u8>, bool), Error> {
        if self.held.load(Ordering::SeqCst) {
            return Err(Error::Held);
        }
        let bytes = self.bytes.lock().unwrap().clone();
        Ok((bytes.clone(), bytes.is_empty()))
    }
    fn cut(&mut self, len: u64) -> Result<(), Error> {
        self.bytes.lock().unwrap().truncate(len as usize);
        Ok(())
    }
    fn add(&mut self, bytes: &[u8]) -> Result<(), Error> {
        if self.away.load(Ordering::SeqCst) {
            return Err(Error::Away);
        }
        self.bytes.lock().unwrap().extend_from_slice(bytes);
        Ok(())
    }
}

struct Host {
    target: Target,
    place: Place,
    notes: Mutex<Vec<String>>,
    finished: Mutex<Vec<(bool, Vec<String>)>>,
    turn_done: Condvar,
}

impl Surface for Host {
    fn begin(&self) -> Result<Begin, &'static str> {
        Ok(Begin { target: self.target.clone(), connect_addr: None, record: RecordAt::Place(Box::new(self.place.clone())), cwd: None })
    }
    fn turn_start(&self) {}
    fn note(&self, text: &str) {
        self.notes.lock().unwrap().push(text.to_string());
    }
    fn agent_line(&self, _line: &str) {}
    fn tools(&self, _vision: bool) -> Vec<ToolDef> {
        Vec::new()
    }
    fn call(&self, _name: &str, _arguments: &Map<String, Value>, _vision: bool) -> Result<Answer, String> {
        Err("no tool here".into())
    }
    fn finish(&self, ok: bool, lines: &[String]) {
        self.finished.lock().unwrap().push((ok, lines.to_vec()));
        self.turn_done.notify_all();
    }
}

impl Host {
    fn new(addr: SocketAddr) -> Arc<Host> {
        Arc::new(Host { target: Target::simple(addr, Api::OpenAi, "fake"), place: Place::default(), notes: Mutex::default(), finished: Mutex::default(), turn_done: Condvar::new() })
    }

    fn wait_turns(&self, n: usize) -> (bool, Vec<String>) {
        let end = Instant::now() + Duration::from_secs(10);
        let mut finished = self.finished.lock().unwrap();
        while finished.len() < n {
            let left = end.checked_duration_since(Instant::now()).expect("the turn did not end");
            finished = self.turn_done.wait_timeout(finished, left).unwrap().0;
        }
        finished[n - 1].clone()
    }

    fn lines(&self) -> Vec<String> {
        String::from_utf8(self.place.bytes.lock().unwrap().clone()).unwrap().lines().map(str::to_string).collect()
    }
}

fn says(word: &str) -> Script {
    Script::new().on("POST", CHAT, Behaviour::Answer(Reply::sse(openai_sse(&[Piece::Text(word.into()), Piece::Finish("stop".into()), Piece::End]))))
}

fn start(host: &Arc<Host>) -> Result<Box<dyn Link>, &'static str> {
    Local::new(Arc::new(NoKeys)).start(host.clone())
}

#[test]
fn the_turns_go_into_the_place_a_new_start_goes_on_with_them_and_a_purge_leaves_the_place_to_the_host() {
    let fake = Fake::start(says("noted")).unwrap();
    let host = Host::new(fake.addr());
    let mut link = start(&host).unwrap();
    link.send_input("r1", "remember the number 42").unwrap();
    assert!(host.wait_turns(1).0);
    assert_eq!(host.lines(), [r#"{"t":"user","text":"remember the number 42","v":1}"#, r#"{"t":"assistant","text":"noted","v":1}"#]);
    link.stop();
    let mut again = start(&host).unwrap();
    again.send_input("r2", "what was the number").unwrap();
    assert!(host.wait_turns(2).0);
    let asked: Vec<Value> = fake.requests().into_iter().filter(|r| r.path == CHAT).map(|r| serde_json::from_slice(&r.body).unwrap()).collect();
    let roles: Vec<&str> = asked[1]["messages"].as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap()).collect();
    assert_eq!((roles, &asked[1]["messages"][1]["content"]), (vec!["system", "user", "assistant", "user"], &Value::from("remember the number 42")));
    assert_eq!(host.lines().len(), 4);
    again.stop();
    again.purge();
    assert_eq!(host.lines().len(), 4, "the host that gave the place removes it; the component removes only a file of this computer");
}

#[test]
fn a_place_that_stops_answering_fails_the_turn_in_plain_words_and_one_that_another_holds_does_not_start() {
    let fake = Fake::start(says("an answer that cannot be kept")).unwrap();
    let host = Host::new(fake.addr());
    let mut link = start(&host).unwrap();
    host.place.away.store(true, Ordering::SeqCst);
    link.send_input("r1", "hello").unwrap();
    let (ok, lines) = host.wait_turns(1);
    assert!(!ok && lines == ["[turn failed]", "[error] the conversation record could not be written: the computer it is kept on does not answer"], "{lines:?}");
    assert!(host.lines().is_empty(), "nothing half written is left there");
    link.stop();
    host.place.held.store(true, Ordering::SeqCst);
    assert_eq!(start(&host).map(|_| ()).unwrap_err(), "bad_request");
    assert_eq!(host.notes.lock().unwrap().last().map(String::as_str), Some("[the conversation record cannot be opened: another Lico has this conversation open, or the connection to it was just lost (try again in a minute)]"));
}
